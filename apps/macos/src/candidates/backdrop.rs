//! 候选窗口画布与系统材质层：透明留边画布（点击穿透 + GPU 双层镂空阴影）、动态形变玻璃/毛玻璃、
//! 连续圆角裁剪容器（`contentClipView`）、贴光标边钉住的内容舞台（`contentStageView`）与旧帧残影视图。
//!
//! 阴影用 `CALayer` 镂空遮罩直接画在透明画布底层，面板关闭 `setHasShadow`：
//! 1. 避免 macOS 27 下 `NSGlassEffectView` 外圈出现 1 px 黑边；
//! 2. 120 Hz 形变期间 WindowServer 无需每帧重算窗口投影；
//! 3. 玻璃材质下保持 `AppearanceProbe` 探针，文字依然随背后画面自动反色。

use std::cell::{Cell, RefCell};
use std::ptr;

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyClass;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSColor, NSGlassEffectView, NSGlassEffectViewStyle, NSImage, NSImageScaling, NSImageView,
    NSScreen, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSPoint, NSRect};
use objc2_quartz_core::{CALayer, CAShapeLayer, kCACornerCurveContinuous, kCAFillRuleEvenOdd};
use yiime_render::{Material, MaterialBacking};

use super::bounds::ViewBounds;
use super::spring::{GhostFade, GhostMode, VerticalAnchor};
use super::view::CandidateView;

/// 透明画布相对可见卡片的最小留边（点），保证模糊半径 15、下偏 6 的双层投影不被裁切。
pub const SHADOW_PAD_LEFT: f64 = 32.0;
pub const SHADOW_PAD_RIGHT: f64 = 32.0;
pub const SHADOW_PAD_TOP: f64 = 26.0;
pub const SHADOW_PAD_BOTTOM: f64 = 40.0;

pub struct FlippedIvars;

define_class!(
    // SAFETY: NSView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = FlippedIvars]
    pub(super) struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(FlippedIvars);
        // SAFETY: NSView 的指定初始化方法。
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        view
    }
}

pub struct NonInteractiveImageIvars;

define_class!(
    // SAFETY: NSImageView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSImageView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = NonInteractiveImageIvars]
    pub(super) struct NonInteractiveImageView;

    impl NonInteractiveImageView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            ptr::null_mut()
        }
    }
);

impl NonInteractiveImageView {
    pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NonInteractiveImageIvars);
        // SAFETY: NSImageView 的指定初始化方法。
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        view
    }
}

pub struct ProbeIvars {
    candidate: RefCell<Weak<CandidateView>>,
}

define_class!(
    // SAFETY: NSView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ProbeIvars]
    struct AppearanceProbe;

    impl AppearanceProbe {
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: 调父类的同名方法，无参数。
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            let dark = self.effectiveAppearance().name().to_string().contains("Dark");
            tracing::debug!(dark, "glass appearance changed behind panel");
            if let Some(candidate) = self.ivars().candidate.borrow().load() {
                candidate.refresh_appearance();
            }
        }
    }
);

impl AppearanceProbe {
    fn new(mtm: MainThreadMarker, candidate: &CandidateView) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ProbeIvars {
            candidate: RefCell::new(Weak::from(candidate)),
        });
        // SAFETY: NSView 的指定初始化方法。
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

pub struct CanvasIvars {
    hit_rect: Cell<NSRect>,
    shadow_container: Retained<CALayer>,
    shadow_cutout: Retained<CAShapeLayer>,
    ambient_shadow: Retained<CALayer>,
    key_shadow: Retained<CALayer>,
    soft_shadow: Cell<bool>,
}

define_class!(
    // SAFETY: NSView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CanvasIvars]
    pub struct CandidateCanvasView;

    impl CandidateCanvasView {
        /// 卡片矩形之外的透明投影区全部穿透点击，不抢底层应用的鼠标事件。
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: hitTest: 在主线程视图树查询期间调用，父视图引用在本次回调内有效。
            let local = match unsafe { self.superview() } {
                Some(superview) => self.convertPoint_fromView(point, Some(&superview)),
                None => point,
            };
            let hit = self.ivars().hit_rect.get();
            let inside = local.x >= hit.origin.x
                && local.x <= hit.origin.x + hit.size.width
                && local.y >= hit.origin.y
                && local.y <= hit.origin.y + hit.size.height;
            if !inside {
                return ptr::null_mut();
            }
            // SAFETY: 转发给父类 NSView::hitTest:。
            unsafe { msg_send![super(self), hitTest: point] }
        }

        #[unsafe(method(didAddSubview:))]
        fn did_add_subview(&self, subview: &NSView) {
            // SAFETY: 调父类同名方法。
            let _: () = unsafe { msg_send![super(self), didAddSubview: subview] };
            if let Some(root) = self.layer() {
                let container = &self.ivars().shadow_container;
                if container.superlayer().is_some() {
                    root.insertSublayer_atIndex(container, 0);
                }
            }
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn view_did_change_effective_appearance(&self) {
            // SAFETY: 调父类同名方法。
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.refresh_shadow_colors(self.ivars().soft_shadow.get());
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: 调父类同名方法。
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.update_scale();
        }
    }
);

impl CandidateCanvasView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let shadow_container = CALayer::new();
        shadow_container.setZPosition(-1.0);
        shadow_container.setHidden(true);

        let shadow_cutout = CAShapeLayer::new();
        // SAFETY: CoreAnimation 导出的填充规则常量。
        unsafe { shadow_cutout.setFillRule(kCAFillRuleEvenOdd) };
        let black = NSColor::blackColor().CGColor();
        shadow_cutout.setFillColor(Some(&black));

        let ambient_shadow = CALayer::new();
        ambient_shadow.setShadowColor(Some(&black));
        ambient_shadow.setMasksToBounds(false);

        let key_shadow = CALayer::new();
        key_shadow.setShadowColor(Some(&black));
        key_shadow.setMasksToBounds(false);

        // SAFETY: shadow_cutout 属于 shadow_container 的遮罩，不会被加作子层。
        unsafe { shadow_container.setMask(Some(&shadow_cutout)) };
        shadow_container.addSublayer(&ambient_shadow);
        shadow_container.addSublayer(&key_shadow);

        let this = Self::alloc(mtm).set_ivars(CanvasIvars {
            hit_rect: Cell::new(NSRect::ZERO),
            shadow_container,
            shadow_cutout,
            ambient_shadow,
            key_shadow,
            soft_shadow: Cell::new(false),
        });
        // SAFETY: NSView 的指定初始化方法。
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        if let Some(root) = view.layer() {
            root.insertSublayer_atIndex(&view.ivars().shadow_container, 0);
        }
        view.update_scale();
        view.refresh_shadow_colors(false);
        view
    }

    fn set_hit_rect(&self, rect: NSRect) {
        self.ivars().hit_rect.set(rect);
    }

    fn update_shadow(&self, card_rect: NSRect, corner_radius: f64, visible: bool, soft: bool) {
        let ivars = self.ivars();
        if !visible || card_rect.size.width <= 0.0 || card_rect.size.height <= 0.0 {
            ivars.shadow_container.setHidden(true);
            return;
        }
        if ivars.soft_shadow.get() != soft {
            ivars.soft_shadow.set(soft);
            self.refresh_shadow_colors(soft);
        }
        ivars.shadow_container.setHidden(false);
        let bounds = self.bounds();
        let canvas_cg = to_cg_rect(bounds);
        ivars.shadow_container.setFrame(canvas_cg);
        ivars.shadow_cutout.setFrame(canvas_cg);
        ivars.ambient_shadow.setFrame(canvas_cg);
        ivars.key_shadow.setFrame(canvas_cg);

        let card_cg = to_cg_rect(card_rect);
        let r = corner_radius.clamp(0.0, card_rect.size.width.min(card_rect.size.height) * 0.5);
        // SAFETY: r 已被限制在宽高一半以内，满足 CGPathCreateWithRoundedRect 的前置条件。
        let card_path = unsafe { CGPath::with_rounded_rect(card_cg, r, r, ptr::null()) };
        ivars.ambient_shadow.setShadowPath(Some(&card_path));
        ivars.key_shadow.setShadowPath(Some(&card_path));

        let cutout = CGMutablePath::new();
        // SAFETY: 合法 CGRect 与 CGPath，无变换矩阵。
        unsafe {
            CGMutablePath::add_rect(Some(&cutout), ptr::null(), canvas_cg);
            CGMutablePath::add_path(Some(&cutout), ptr::null(), Some(&card_path));
        }
        ivars.shadow_cutout.setPath(Some(&cutout));
    }

    fn refresh_shadow_colors(&self, soft: bool) {
        let dark = is_dark(&self.effectiveAppearance());
        let ivars = self.ivars();
        if soft {
            // 不透明卡片（如知意主题）形变期间的柔和投影，收敛回位图自带投影时无跳变。
            if dark {
                ivars.ambient_shadow.setShadowOpacity(0.28);
                ivars.ambient_shadow.setShadowRadius(10.0);
                ivars.ambient_shadow.setShadowOffset(CGSize::new(0.0, -3.0));
                ivars.key_shadow.setShadowOpacity(0.14);
                ivars.key_shadow.setShadowRadius(4.0);
                ivars.key_shadow.setShadowOffset(CGSize::new(0.0, -2.0));
            } else {
                ivars.ambient_shadow.setShadowOpacity(0.14);
                ivars.ambient_shadow.setShadowRadius(8.0);
                ivars.ambient_shadow.setShadowOffset(CGSize::new(0.0, -3.0));
                ivars.key_shadow.setShadowOpacity(0.06);
                ivars.key_shadow.setShadowRadius(3.0);
                ivars.key_shadow.setShadowOffset(CGSize::new(0.0, -2.0));
            }
            return;
        }
        // 系统材质（Liquid Glass / Vibrancy）的双层悬浮投影（与 Hime 调色一致）。
        if dark {
            ivars.ambient_shadow.setShadowOpacity(0.36);
            ivars.ambient_shadow.setShadowRadius(15.0);
            ivars.ambient_shadow.setShadowOffset(CGSize::new(0.0, -3.0));
            ivars.key_shadow.setShadowOpacity(0.22);
            ivars.key_shadow.setShadowRadius(6.0);
            ivars.key_shadow.setShadowOffset(CGSize::new(0.0, -6.0));
        } else {
            ivars.ambient_shadow.setShadowOpacity(0.12);
            ivars.ambient_shadow.setShadowRadius(14.0);
            ivars.ambient_shadow.setShadowOffset(CGSize::new(0.0, -2.0));
            ivars.key_shadow.setShadowOpacity(0.08);
            ivars.key_shadow.setShadowRadius(5.0);
            ivars.key_shadow.setShadowOffset(CGSize::new(0.0, -5.0));
        }
    }

    fn update_scale(&self) {
        let scale = self
            .window()
            .map(|w| w.backingScaleFactor())
            .or_else(|| NSScreen::mainScreen(self.mtm()).map(|s| s.backingScaleFactor()))
            .unwrap_or(2.0);
        let ivars = self.ivars();
        ivars.shadow_container.setContentsScale(scale);
        ivars.shadow_cutout.setContentsScale(scale);
    }
}

pub struct Backdrop {
    /// 面板的内容视图：透明留边画布，承载阴影、材质面与裁剪容器。
    canvas: Retained<CandidateCanvasView>,

    /// 连续圆角裁剪容器：大小与圆角随 120 Hz 弹簧卡片同步形变。
    content_clip: Retained<FlippedView>,

    /// 内容舞台：钉在靠近光标的顶边或底边，卡片形变期间候选文本不会整体滑动抖动。
    content_stage: Retained<FlippedView>,

    /// 候选视图。
    candidate: Retained<CandidateView>,

    /// 尺寸形变期间的旧帧残影视图。
    ghost: Option<Retained<NonInteractiveImageView>>,

    /// 当前挂载的系统材质面（Liquid Glass 或 Vibrancy）。
    installed: Option<Installed>,
}

struct Installed {
    material: Material,
    probe: Option<Retained<AppearanceProbe>>,
    view: MaterialView,
}

enum MaterialView {
    Glass(Retained<NSGlassEffectView>),
    Blur(Retained<NSVisualEffectView>),
}

impl MaterialView {
    fn as_view(&self) -> &NSView {
        match self {
            Self::Glass(view) => view,
            Self::Blur(view) => view,
        }
    }
}

impl Backdrop {
    pub fn new(mtm: MainThreadMarker, candidate: &Retained<CandidateView>) -> Self {
        let canvas = CandidateCanvasView::new(mtm);
        let content_clip = FlippedView::new(mtm);
        if let Some(layer) = content_clip.layer() {
            // SAFETY: CoreAnimation 导出的连续圆角常量。
            unsafe { layer.setCornerCurve(kCACornerCurveContinuous) };
        }
        let content_stage = FlippedView::new(mtm);
        content_stage.addSubview(candidate);
        content_clip.addSubview(&content_stage);
        canvas.addSubview(&content_clip);
        Self {
            canvas,
            content_clip,
            content_stage,
            candidate: candidate.clone(),
            ghost: None,
            installed: None,
        }
    }

    /// 装进面板的内容视图。
    pub fn container(&self) -> &NSView {
        &self.canvas
    }

    /// 刷新阴影与材质的深浅色。
    pub fn refresh_appearance(&self, soft_shadow: bool) {
        self.canvas.refresh_shadow_colors(soft_shadow);
        self.canvas.update_scale();
    }

    /// 按当前主题材质挂载或撤掉系统材质面（不改尺寸，尺寸由 [`Self::apply_presentation`] 统一在事务内设置）。
    pub fn sync_material(&mut self, material: Option<MaterialBacking>) {
        let Some(mut backing) = material else {
            if let Some(installed) = self.installed.take() {
                installed.view.as_view().removeFromSuperview();
                self.candidate.set_appearance_source(None);
            }
            return;
        };
        if backing.kind == Material::Glass && !backing.follows_backdrop {
            backing.kind = Material::Blur;
        }
        let reusable = self
            .installed
            .as_ref()
            .is_some_and(|installed| installed.material == backing.kind);
        if !reusable {
            if let Some(installed) = self.installed.take() {
                installed.view.as_view().removeFromSuperview();
            }
            let view = build_material(self.canvas.mtm(), backing.kind);
            self.canvas.addSubview_positioned_relativeTo(
                view.as_view(),
                NSWindowOrderingMode::Below,
                Some(&self.content_clip),
            );
            self.installed = Some(Installed {
                material: backing.kind,
                probe: None,
                view,
            });
        }
        let Some(installed) = &mut self.installed else {
            return;
        };
        match (&installed.view, backing.follows_backdrop) {
            (MaterialView::Glass(glass), true) => {
                if installed.probe.is_none() {
                    let probe = AppearanceProbe::new(self.canvas.mtm(), &self.candidate);
                    glass.setContentView(Some(&probe));
                    self.candidate
                        .set_appearance_source(Some(Retained::into_super(probe.clone())));
                    installed.probe = Some(probe);
                }
                glass.setAppearance(None);
            }
            _ => {
                if installed.probe.take().is_some() {
                    if let MaterialView::Glass(glass) = &installed.view {
                        glass.setContentView(None);
                    }
                    self.candidate.set_appearance_source(None);
                }
                let dark = backing
                    .locked_dark
                    .unwrap_or_else(|| is_dark(&self.canvas.effectiveAppearance()));
                installed
                    .view
                    .as_view()
                    .setAppearance(named(dark).as_deref());
            }
        }
    }

    /// 把卡片当前的局部矩形、圆角、锚边、内容尺寸与残影位置一次性应用到 GPU 图层。
    /// 调用方应包在 `CATransaction::begin(); CATransaction::setDisableActions(true); ...` 内。
    #[allow(clippy::too_many_arguments)]
    pub fn apply_presentation(
        &mut self,
        local_card_rect: NSRect,
        corner_radius: f64,
        anchor: VerticalAnchor,
        bounds: ViewBounds,
        has_material: bool,
        clip_morph: bool,
        ghost_fade: Option<GhostFade>,
    ) {
        let clamped_radius = corner_radius.clamp(
            0.0,
            local_card_rect.size.width.min(local_card_rect.size.height) * 0.5,
        );
        self.canvas.set_hit_rect(local_card_rect);

        if let Some(installed) = &self.installed {
            installed.view.as_view().setFrame(local_card_rect);
            match &installed.view {
                MaterialView::Glass(glass) => {
                    glass.setCornerRadius(clamped_radius);
                    glass.layoutSubtreeIfNeeded();
                }
                MaterialView::Blur(blur) => {
                    if let Some(layer) = blur.layer() {
                        layer.setCornerRadius(clamped_radius);
                    }
                }
            }
        }

        self.content_clip.setFrame(local_card_rect);
        if let Some(layer) = self.content_clip.layer() {
            let clip_active = has_material || clip_morph;
            layer.setMasksToBounds(clip_active);
            if clip_active {
                layer.setCornerRadius(clamped_radius);
            }
        }

        let stage_size = bounds.content.size;
        let stage_y = match anchor {
            VerticalAnchor::Top => 0.0,
            VerticalAnchor::Bottom => local_card_rect.size.height - stage_size.height,
        };
        self.content_stage
            .setFrame(NSRect::new(NSPoint::new(0.0, stage_y), stage_size));
        let pad_left = bounds.content.origin.x;
        let pad_top =
            (bounds.size.height - (bounds.content.origin.y + bounds.content.size.height)).max(0.0);
        self.candidate
            .setFrame(NSRect::new(NSPoint::new(-pad_left, -pad_top), bounds.size));

        if let (Some(ghost_view), Some(ghost)) = (&self.ghost, ghost_fade) {
            let ghost_y = match ghost.anchor {
                VerticalAnchor::Top => 0.0,
                VerticalAnchor::Bottom => local_card_rect.size.height - ghost.content_size.height,
            };
            ghost_view.setFrame(NSRect::new(
                NSPoint::new(-ghost.pad_left, ghost_y - ghost.pad_top),
                ghost.view_size,
            ));
        }

        // 系统材质常驻 GPU 双层投影；不透明主题仅在形变裁剪期间启用柔和 GPU 投影以衔接位图投影。
        self.canvas.update_shadow(
            local_card_rect,
            clamped_radius,
            has_material || clip_morph,
            !has_material,
        );
    }

    /// 挂载旧帧残影快照：放大/玻璃模式叠在前景渐隐，不透明缩小模式垫底由前景渐显。
    pub fn show_ghost(&mut self, image: &NSImage, fade: GhostFade) {
        self.clear_ghost();
        let ghost_view = NonInteractiveImageView::new(self.canvas.mtm());
        ghost_view.setImage(Some(image));
        ghost_view.setAlphaValue(1.0);
        match fade.mode {
            GhostMode::GhostOverFadeOut => {
                self.content_stage.setAlphaValue(1.0);
                self.content_clip.addSubview_positioned_relativeTo(
                    &ghost_view,
                    NSWindowOrderingMode::Above,
                    Some(&self.content_stage),
                );
            }
            GhostMode::StageOverFadeIn => {
                self.content_stage.setAlphaValue(0.0);
                self.content_clip.addSubview_positioned_relativeTo(
                    &ghost_view,
                    NSWindowOrderingMode::Below,
                    Some(&self.content_stage),
                );
            }
        }
        self.ghost = Some(ghost_view);
    }

    /// 更新残影交叉淡化进度（`eased` 范围 `0..=1`）。
    pub fn set_ghost_progress(&self, mode: GhostMode, eased: f64) {
        match mode {
            GhostMode::GhostOverFadeOut => {
                if let Some(ghost_view) = &self.ghost {
                    ghost_view.setAlphaValue((1.0 - eased).clamp(0.0, 1.0));
                }
            }
            GhostMode::StageOverFadeIn => {
                self.content_stage.setAlphaValue(eased.clamp(0.0, 1.0));
            }
        }
    }

    /// 撤掉残影并恢复内容舞台不透明度。
    pub fn clear_ghost(&mut self) {
        if let Some(ghost_view) = self.ghost.take() {
            ghost_view.removeFromSuperview();
        }
        self.content_stage.setAlphaValue(1.0);
    }
}

/// 卡片相对画布四周所需的最小留边（同时覆盖 GPU 投影空间与位图自身外延）。
pub fn padding_for(bounds: ViewBounds) -> (f64, f64, f64, f64) {
    let bm_left = bounds.content.origin.x.max(0.0);
    let bm_bottom = bounds.content.origin.y.max(0.0);
    let bm_right =
        (bounds.size.width - (bounds.content.origin.x + bounds.content.size.width)).max(0.0);
    let bm_top =
        (bounds.size.height - (bounds.content.origin.y + bounds.content.size.height)).max(0.0);
    (
        SHADOW_PAD_LEFT.max(bm_left),
        SHADOW_PAD_RIGHT.max(bm_right),
        SHADOW_PAD_TOP.max(bm_top),
        SHADOW_PAD_BOTTOM.max(bm_bottom),
    )
}

/// 判断不透明主题是否带大尺寸装饰性外延（如二次元角色贴纸超出卡片 > 22 pt），这类主题形变时不硬裁边缘。
pub fn has_decorative_overhang(bounds: ViewBounds) -> bool {
    let left = bounds.content.origin.x.max(0.0);
    let bottom = bounds.content.origin.y.max(0.0);
    let right =
        (bounds.size.width - (bounds.content.origin.x + bounds.content.size.width)).max(0.0);
    let top =
        (bounds.size.height - (bounds.content.origin.y + bounds.content.size.height)).max(0.0);
    left > 22.0 || right > 22.0 || top > 22.0 || bottom > 22.0
}

fn to_cg_rect(rect: NSRect) -> CGRect {
    CGRect::new(
        CGPoint::new(rect.origin.x, rect.origin.y),
        CGSize::new(rect.size.width.max(0.0), rect.size.height.max(0.0)),
    )
}

fn is_dark(appearance: &NSAppearance) -> bool {
    // SAFETY: 只读 AppKit 导出的常量名。
    let names = unsafe { NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) };
    let matched = appearance.bestMatchFromAppearancesWithNames(&names);
    // SAFETY: 同上。
    matched.is_some_and(|name| unsafe { name.isEqualToString(NSAppearanceNameDarkAqua) })
}

fn named(dark: bool) -> Option<Retained<NSAppearance>> {
    // SAFETY: 只读 AppKit 导出的常量名。
    let name = unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    NSAppearance::appearanceNamed(name)
}

fn build_material(mtm: MainThreadMarker, material: Material) -> MaterialView {
    let frame = NSRect::ZERO;
    if material == Material::Glass && AnyClass::get(c"NSGlassEffectView").is_some() {
        let view = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
        view.setStyle(NSGlassEffectViewStyle::Regular);
        return MaterialView::Glass(view);
    }
    let view = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
    view.setMaterial(NSVisualEffectMaterial::Menu);
    view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    // 输入法进程从不在前台，必须锁定 Active 状态以免材质灰掉。
    view.setState(NSVisualEffectState::Active);
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        layer.setMasksToBounds(true);
        // SAFETY: CoreAnimation 导出的连续圆角常量。
        unsafe { layer.setCornerCurve(kCACornerCurveContinuous) };
    }
    MaterialView::Blur(view)
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::{
        SHADOW_PAD_BOTTOM, SHADOW_PAD_LEFT, SHADOW_PAD_RIGHT, SHADOW_PAD_TOP, ViewBounds,
        has_decorative_overhang, padding_for,
    };

    #[test]
    fn padding_covers_shadow_and_overhang() {
        let normal = ViewBounds {
            size: NSSize::new(220.0, 140.0),
            content: NSRect::new(NSPoint::new(10.0, 12.0), NSSize::new(200.0, 120.0)),
        };
        assert_eq!(
            padding_for(normal),
            (
                SHADOW_PAD_LEFT,
                SHADOW_PAD_RIGHT,
                SHADOW_PAD_TOP,
                SHADOW_PAD_BOTTOM
            )
        );
        assert!(!has_decorative_overhang(normal));

        let sticker = ViewBounds {
            size: NSSize::new(300.0, 200.0),
            content: NSRect::new(NSPoint::new(50.0, 10.0), NSSize::new(220.0, 140.0)),
        };
        assert!(has_decorative_overhang(sticker));
        assert_eq!(padding_for(sticker).0, 50.0);
    }
}
