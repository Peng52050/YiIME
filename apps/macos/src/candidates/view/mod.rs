//! 候选窗口的内容视图：自绘顶部拼音行与若干候选，竖排一行一个、横排排成一行，一项高亮。
//!
//! 有两条画法：缺省交给 `yiime-render` 出位图再贴（[`BitmapPainter`]），配置 `[general] renderer = "system"`
//! 走下面用 AppKit 逐项绘制的旧路径（过渡期的退路，渲染器稳定一个版本后删）。

mod click;
mod context_menu;
mod draw;
mod matrix;
mod panel;
mod size;

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSEvent,
    NSEventModifierFlags, NSImage, NSView,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};
use objc2_quartz_core::CATransaction;
use yiime_platform::{CandidateRenderer, LayoutMode};

use super::backdrop::NonInteractiveImageView;
use super::bitmap::{BitmapPainter, PanelPainter};
use super::bounds::ViewBounds;
use super::cloud_icon::CloudIcon;
use super::frame::Frame;
use super::theme::Theme;

pub use click::{ClickHandler, PanelMouseHandler};
pub use context_menu::MenuHandlers;

/// 视图状态。
pub struct Ivars {
    /// 当前显示的一帧。
    frame: RefCell<Frame>,

    /// 深浅看谁的外观：垫着会随背后内容变深变浅的系统玻璃时是玻璃里的探针，否则看自己。
    appearance_source: RefCell<Option<Retained<NSView>>>,

    /// 竖排 / 横排。
    layout: Cell<LayoutMode>,

    /// 云联想的小云朵。
    cloud: CloudIcon,

    /// 主题。
    theme: Theme,

    /// 位图渲染器；`None` 走 AppKit 逐项绘制。按配置建或丢。
    bitmap: RefCell<Option<BitmapPainter>>,

    /// 符号面板的位图；第一次打开面板时建，建不起来留空（面板不显示）。
    panel: RefCell<Option<PanelPainter>>,

    /// 用户选的字族名（空为系统字体），换了要重建渲染器。
    font: RefCell<String>,

    /// 渲染器用的主题（浅色那一份），重建渲染器时要带上。
    render_theme: RefCell<yiime_render::Theme>,

    /// 是否允许系统材质（`[general] glass_backdrop`）。
    material_support: Cell<bool>,

    /// GPU 图层直出位图承载视图：位图模式绕过 AppKit `drawRect:`，120 Hz 更新零重绘开销。
    image_view: Retained<NonInteractiveImageView>,

    /// 玻璃态材质底色不透明度（`[general] glass_opacity`）。
    material_tint_opacity: Cell<Option<u8>>,

    /// 点中候选或译词时交给谁（host 注册）。
    on_click: RefCell<Option<ClickHandler>>,

    /// 符号面板里点中格子或标签时交给谁（host 注册）。
    on_panel_mouse: RefCell<Option<PanelMouseHandler>>,

    /// 触控板滚动攒下还不够一行的距离（点）。
    scroll_rest: Cell<f64>,

    /// 正在翻译框里拖选：上一次报出去的光标位置，没动就不再报。
    drag: Cell<Option<usize>>,

    /// 右键菜单的两头（host 注册）。
    on_menu: RefCell<Option<MenuHandlers>>,

    /// 右键菜单的面板，第一次右键时建。
    menu: RefCell<Option<super::menu::MenuPanel>>,
}

/// preedit 光标的宽度。
const CARET_WIDTH: f64 = 1.5;

/// 云朵图标边长。
const CLOUD_SIZE: f64 = 13.0;

/// 云朵与后面文字的间距。
const CLOUD_GAP: f64 = 4.0;

/// 拿不到 SF Symbol 时的文字云朵。
const CLOUD_FALLBACK: &str = "☁︎";

/// preedit 与右侧整句补全之间的间距。
const SENTENCE_GAP: f64 = 16.0;

/// 横排时序号与候选词之间的间距。
const INDEX_GAP: f64 = 3.0;

/// 横排时高亮底色在候选两侧多出的宽度。
const HIGHLIGHT_INSET: f64 = 5.0;

/// 竖排的列宽与行高。
pub(super) struct Columns {
    pub(super) index_width: f64,
    pub(super) text_width: f64,
    pub(super) annotation_width: f64,
    pub(super) row_height: f64,
}

/// 横排时每一项的尺寸。
pub(super) struct Item {
    pub(super) index_width: f64,
    pub(super) text_width: f64,
}

define_class!(
    // SAFETY: NSView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct CandidateView;

    impl CandidateView {
        /// 用左上角为原点的坐标系，行从上往下画。
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// 面板不激活，第一下点击就要算数（否则先被当成「激活窗口」吃掉）。
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if event.modifierFlags().contains(NSEventModifierFlags::Control) {
                self.right_clicked(event);
            } else {
                self.close_menu();
                self.clicked(event);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.panel_dragged(event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.ivars().drag.set(None);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.right_clicked(event);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.scrolled(event);
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn view_did_change_effective_appearance(&self) {
            // SAFETY: 调父类同名方法。
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.refresh_appearance();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: 调父类同名方法。
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.refresh_appearance();
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            // 位图与符号面板由 GPU 图层（`image_view`）直出，仅系统绘制退路走 AppKit `drawRect:`。
            if self.uses_bitmap() {
                return;
            }
            self.draw();
        }
    }
);

impl CandidateView {
    pub fn new(mtm: MainThreadMarker, theme: Theme) -> Retained<Self> {
        let cloud = CloudIcon::new(&theme.cloud_color, CLOUD_SIZE);
        let image_view = NonInteractiveImageView::new(mtm);
        image_view.setHidden(true);
        let this = mtm.alloc::<Self>().set_ivars(Ivars {
            frame: RefCell::new(Frame::default()),
            appearance_source: RefCell::new(None),
            layout: Cell::new(LayoutMode::default()),
            cloud,
            theme,
            bitmap: RefCell::new(None),
            panel: RefCell::new(None),
            font: RefCell::new(String::new()),
            render_theme: RefCell::new(yiime_render::Theme::light()),
            material_support: Cell::new(true),
            image_view: image_view.clone(),
            material_tint_opacity: Cell::new(Some(yiime_platform::DEFAULT_GLASS_OPACITY)),
            on_click: RefCell::new(None),
            on_panel_mouse: RefCell::new(None),
            scroll_rest: Cell::new(0.0),
            drag: Cell::new(None),
            on_menu: RefCell::new(None),
            menu: RefCell::new(None),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        view.addSubview(&image_view);
        view
    }

    /// 候选窗字体（字族名，空为系统字体）。渲染器在用就当场重建。
    pub fn set_font(&self, font: &str) {
        if *self.ivars().font.borrow() == font {
            return;
        }
        *self.ivars().font.borrow_mut() = font.to_owned();
        let mut bitmap = self.ivars().bitmap.borrow_mut();
        if bitmap.is_some() {
            *bitmap = self.new_bitmap();
            drop(bitmap);
            self.sync_bitmap_layer();
        }
    }

    /// 渲染器主题，只对逸码渲染器生效。配置或主题文件变了才会调，每次都当场重画。
    pub fn set_render_theme(&self, theme: yiime_render::Theme) {
        *self.ivars().render_theme.borrow_mut() = theme.clone();
        if let Some(panel) = &mut *self.ivars().panel.borrow_mut() {
            panel.set_theme(theme.clone());
        }
        if let Some(bitmap) = &mut *self.ivars().bitmap.borrow_mut() {
            bitmap.set_theme(theme);
        }
        self.sync_bitmap_layer();
    }

    /// 开关系统材质支持（`[general] glass_backdrop`）。
    pub fn set_material_support(&self, supported: bool) {
        if self.ivars().material_support.get() == supported {
            return;
        }
        self.ivars().material_support.set(supported);
        if let Some(bitmap) = &mut *self.ivars().bitmap.borrow_mut() {
            bitmap.set_material_support(supported);
        }
        self.sync_bitmap_layer();
    }

    /// 玻璃态材质底色不透明度百分比（`[general] glass_opacity`）。
    pub fn set_material_tint_opacity(&self, opacity: Option<u8>) {
        if self.ivars().material_tint_opacity.get() == opacity {
            return;
        }
        self.ivars().material_tint_opacity.set(opacity);
        if let Some(bitmap) = &mut *self.ivars().bitmap.borrow_mut() {
            bitmap.set_material_tint_opacity(opacity);
        }
        self.sync_bitmap_layer();
    }

    /// 新建位图渲染器并带上当前主题。
    fn new_bitmap(&self) -> Option<BitmapPainter> {
        let mut bitmap = BitmapPainter::new(&self.ivars().font.borrow())?;
        bitmap.set_material_support(self.ivars().material_support.get());
        bitmap.set_material_tint_opacity(self.ivars().material_tint_opacity.get());
        bitmap.set_theme(self.ivars().render_theme.borrow().clone());
        Some(bitmap)
    }

    /// 逸码渲染器 / 系统绘制。渲染器字体库加载失败就留在系统绘制。
    pub fn set_renderer(&self, renderer: CandidateRenderer) {
        let mut bitmap = self.ivars().bitmap.borrow_mut();
        match renderer {
            CandidateRenderer::Yima if bitmap.is_none() => {
                *bitmap = self.new_bitmap();
            }
            CandidateRenderer::System if bitmap.is_some() => {
                tracing::info!("候选窗切回 AppKit 绘制");
                *bitmap = None;
            }
            _ => return,
        }
        drop(bitmap);
        self.sync_bitmap_layer();
    }

    /// 深浅改看这个视图的外观（`None` 看自己）；外观变了立即刷新。
    pub fn set_appearance_source(&self, source: Option<Retained<NSView>>) {
        *self.ivars().appearance_source.borrow_mut() = source;
        self.refresh_appearance();
    }

    /// 外观或屏幕缩放变化时重画当前位图并提交到 GPU 图层（玻璃探针也会调它）。
    pub fn refresh_appearance(&self) {
        let (dark, scale) = (self.is_dark(), self.backing_scale());
        if self.ivars().frame.borrow().is_panel() {
            let changed = self
                .ivars()
                .panel
                .borrow_mut()
                .as_mut()
                .is_some_and(|panel| panel.refresh_if_needed(dark, scale));
            if changed {
                self.sync_bitmap_layer();
            }
            return;
        }
        let changed = self
            .ivars()
            .bitmap
            .borrow_mut()
            .as_mut()
            .is_some_and(|bitmap| bitmap.refresh_if_needed(dark, scale));
        if changed {
            self.sync_bitmap_layer();
        } else if !self.uses_bitmap() {
            self.setNeedsDisplay(true);
        }
    }

    /// 当前生效的外观是不是深色。
    fn is_dark(&self) -> bool {
        // SAFETY: 只读 AppKit 导出的常量名
        let names =
            unsafe { NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) };
        let appearance = match &*self.ivars().appearance_source.borrow() {
            Some(source) => source.effectiveAppearance(),
            None => self.effectiveAppearance(),
        };
        let matched = appearance.bestMatchFromAppearancesWithNames(&names);
        // SAFETY: 同上
        matched.is_some_and(|name| unsafe { name.isEqualToString(NSAppearanceNameDarkAqua) })
    }

    /// 所在屏幕的倍数；还没进窗口时按 Retina 算。
    fn backing_scale(&self) -> f32 {
        self.window()
            .map_or(2.0, |window| window.backingScaleFactor() as f32)
    }

    pub fn theme(&self) -> &Theme {
        &self.ivars().theme
    }

    pub fn set_layout(&self, layout: LayoutMode) {
        self.ivars().layout.set(layout);
    }

    pub fn layout(&self) -> LayoutMode {
        self.ivars().layout.get()
    }

    /// 更新内容并返回视图该有的尺寸与内容区。
    pub fn set_frame(&self, frame: &Frame) -> ViewBounds {
        *self.ivars().frame.borrow_mut() = frame.clone();
        if let Some(panel) = &frame.panel {
            self.stop_animation();
            let bounds = self
                .set_panel_frame(panel)
                .unwrap_or_else(|| ViewBounds::filled(objc2_foundation::NSSize::ZERO));
            self.sync_bitmap_layer_sized(bounds.size);
            return bounds;
        }
        let bounds = self.ivars().bitmap.borrow_mut().as_mut().map(|bitmap| {
            bitmap.set_frame(
                frame,
                self.ivars().layout.get(),
                self.is_dark(),
                self.backing_scale(),
            )
        });
        match bounds {
            Some(bounds) => {
                self.sync_bitmap_layer_sized(bounds.size);
                bounds
            }
            None => {
                self.ivars().image_view.setHidden(true);
                self.ivars().image_view.setImage(None);
                self.setNeedsDisplay(true);
                ViewBounds::filled(self.preferred_size())
            }
        }
    }

    /// 当前位图渲染器是否还有高亮过渡或循环动画在播（交由 `CandidateWindow` 统一 120 Hz `CADisplayLink` 驱动）。
    pub fn bitmap_next_frame(&self) -> Option<std::time::Duration> {
        if self.ivars().frame.borrow().is_panel() {
            return None;
        }
        self.ivars()
            .bitmap
            .borrow()
            .as_ref()
            .and_then(BitmapPainter::next_frame)
    }

    /// 由统一 120 Hz VSync 循环调用：推进一步 `yiime-render` 内部高亮滑动/循环动画并更新 GPU 图层。
    pub fn tick_bitmap_animation(&self) -> Option<std::time::Duration> {
        let next = self
            .ivars()
            .bitmap
            .borrow_mut()
            .as_mut()
            .and_then(BitmapPainter::tick);
        self.sync_bitmap_layer();
        next
    }

    /// 窗口收起或重新开始输入：忘掉上一帧，下次显示不从旧高亮位置滑过来。
    pub fn stop_animation(&self) {
        if let Some(bitmap) = &mut *self.ivars().bitmap.borrow_mut() {
            bitmap.forget();
        }
    }

    /// 当前已渲染位图的零拷贝引用计数快照，供尺寸形变时的残影交叉淡化使用。
    pub fn snapshot_image(&self) -> Option<Retained<NSImage>> {
        if self.ivars().frame.borrow().is_panel() {
            return self
                .ivars()
                .panel
                .borrow()
                .as_ref()
                .and_then(PanelPainter::current_image);
        }
        self.ivars()
            .bitmap
            .borrow()
            .as_ref()
            .and_then(BitmapPainter::current_image)
    }

    /// 当前卡片外圆角（点），用于 120 Hz 弹簧形变裁剪与投影轮廓。
    pub fn card_corner_radius(&self) -> f64 {
        if self.ivars().frame.borrow().is_panel() {
            return self
                .ivars()
                .panel
                .borrow()
                .as_ref()
                .map_or(self.theme().corner_radius, PanelPainter::card_corner_radius);
        }
        self.ivars().bitmap.borrow().as_ref().map_or(
            self.theme().corner_radius,
            BitmapPainter::card_corner_radius,
        )
    }

    /// 把当前渲染好的位图同步到 GPU 图层视图（不触发 AppKit `drawRect:` 与隐式动画）。
    fn sync_bitmap_layer(&self) {
        if !self.uses_bitmap() {
            self.ivars().image_view.setHidden(true);
            self.ivars().image_view.setImage(None);
            self.setNeedsDisplay(true);
            return;
        }
        let image = self.snapshot_image();
        let size = image
            .as_ref()
            .map_or_else(|| self.bounds().size, |img| img.size());
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.ivars()
            .image_view
            .setFrame(NSRect::new(NSPoint::ZERO, size));
        self.ivars().image_view.setImage(image.as_deref());
        self.ivars().image_view.setHidden(image.is_none());
        CATransaction::commit();
    }

    fn sync_bitmap_layer_sized(&self, size: NSSize) {
        let image = self.snapshot_image();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.ivars()
            .image_view
            .setFrame(NSRect::new(NSPoint::ZERO, size));
        self.ivars().image_view.setImage(image.as_deref());
        self.ivars().image_view.setHidden(image.is_none());
        CATransaction::commit();
    }

    /// 这一帧要在内容区底下垫的系统材质（圆角已换成点）；符号面板与 AppKit 逐项绘制都不垫。
    pub fn material(&self) -> Option<yiime_render::MaterialBacking> {
        if self.ivars().frame.borrow().is_panel() {
            return None;
        }
        self.ivars()
            .bitmap
            .borrow()
            .as_ref()
            .and_then(BitmapPainter::material)
    }

    /// 这一帧是位图（阴影画在位图里）：逸码渲染器画的候选窗与符号面板；否则是 AppKit 逐项绘制，要系统阴影。
    pub fn uses_bitmap(&self) -> bool {
        self.ivars().frame.borrow().is_panel() || self.ivars().bitmap.borrow().is_some()
    }
}
