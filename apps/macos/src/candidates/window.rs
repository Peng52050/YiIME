//! 候选窗口：非激活的浮动 NSPanel，在 120 Hz ProMotion VSync 驱动下完成淡入淡出、
//! 解析阻尼弹簧形变/滑行、旧帧残影交叉淡化与 `yiime-render` 内部高亮滑动过渡。
//!
//! 关键零抖动设计（对标 Hime）：
//! 1. 自定义 [`CandidatePanel`] 覆写 `constrainFrameRect:toScreen:`，允许透明投影留边贴近屏幕边缘而不挤偏卡片；
//! 2. 卡片尺寸形变前一次性把透明画布扩到起止两帧并集，120 Hz 动画期间零 WindowServer backing store 重分配；
//! 3. 所有图层与尺寸写入都包在 `CATransaction::setDisableActions(true)` 内，消除隐式动画拖尾；
//! 4. 全部动画收敛后暂停 `CADisplayLink`，空闲 350 ms 后回收透明画布，日常零额外 CPU。

use std::time::Duration;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSColor, NSEvent, NSPanel, NSScreen, NSView, NSWindowCollectionBehavior,
    NSWindowLevel, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CATransaction;
use yiime_platform::{Appearance, CandidateRenderer, LayoutMode};

use super::backdrop::{self, Backdrop};
use super::bounds::ViewBounds;
use super::caret_follow::{CanvasShrinkTimer, CaretFollowTimer};
use super::display_link::DisplayLinkDriver;
use super::frame::Frame;
use super::key_hint::KeyHintPanel;
use super::spring::{
    AlphaFade, CardMotion, FADE_IN_DURATION, FADE_OUT_DURATION, GHOST_FADE_DURATION,
    GLIDE_RESPONSE, GhostFade, GhostMode, RESIZE_RESPONSE, VerticalAnchor,
};
use super::theme::Theme;
use super::view::{CandidateView, ClickHandler, PanelMouseHandler};

/// `kCGPopUpMenuWindowLevel`：浮在普通窗口和浮动面板之上，与系统输入法候选框同级。
pub(super) const POPUP_MENU_LEVEL: NSWindowLevel = 101;

/// 候选窗口与光标行之间的间隙。
const CARET_GAP: f64 = 4.0;

/// 应用给不出光标位置时，拿鼠标位置当光标，按这个高度算一行。
const FALLBACK_LINE_HEIGHT: f64 = 16.0;

/// 透明扩容画布单边上限（点），防止跨屏大幅跳转时分配过大 backing store。
const MAX_CANVAS_DIMENSION: f64 = 1400.0;

/// 光标移动容差（点），小于该值不重复重排。
const FOLLOW_TOLERANCE: f64 = 0.5;

/// 淡出中途重新输入时，若新光标距旧卡片超过该距离，直接定位淡入而不是飞跃屏幕。
const REOPEN_SNAP_DISTANCE: f64 = 160.0;

/// 仅高亮/节点过渡（<= 20 ms 间隔）每帧跟 120 Hz VSync 推进；循环动画按自身节奏节流。
const TRANSITION_INTERVAL_THRESHOLD: Duration = Duration::from_millis(20);

pub struct CandidatePanelIvars;

define_class!(
    // SAFETY: NSPanel 允许子类化；没有实现 Drop。
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CandidatePanelIvars]
    struct CandidatePanel;

    impl CandidatePanel {
        /// 保留透明投影留边，即使可见卡片紧贴菜单栏、Dock 或屏幕边缘也不被系统强行推离光标；
        /// 可见卡片矩形已由 [`place_in_screen`] 严格约束在屏幕可见区内。
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain_frame_rect_to_screen(
            &self,
            frame_rect: NSRect,
            _screen: Option<&NSScreen>,
        ) -> NSRect {
            frame_rect
        }

        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

pub struct CandidateWindow {
    /// 面板本体。不在当前 Space 时会整个换新（见 [`Self::order_front_on_active_space`]）。
    panel: Retained<CandidatePanel>,

    /// 候选视图。
    view: Retained<CandidateView>,

    /// 面板的内容视图：透明留边画布，内含 GPU 投影、系统材质面、连续圆角裁剪容器与残影视图。
    backdrop: Backdrop,

    /// 当前外观（跟随系统时为 `None`）；换面板时要重设。
    appearance: Option<Retained<NSAppearance>>,

    /// 双拼键位提示，跟着候选窗显示与收起。
    key_hint: KeyHintPanel,

    /// 这一段（候选窗从显示到收起）用过的光标行：应用中途给不出光标时沿用它，不追着鼠标走（#167）。
    last_anchor: Option<NSRect>,

    /// 竖排窗口在光标上方时倒着排（配置 `[general] vertical_reverse_above`）。
    reverse_above: bool,

    /// 当前这一帧是否正按倒排显示在光标上方，供方向键翻转与下一帧复用。
    reversed: bool,

    /// 最近一次绘制的内容区与留边，供形变、残影与 30 Hz 光标跟随复用。
    last_bounds: Option<ViewBounds>,

    /// 当前可见卡片在全局屏幕坐标系下的矩形（动画过程中每帧更新）。
    current_card_rect: NSRect,

    /// 当前卡片外圆角（点，动画过程中每帧更新）。
    current_corner_radius: f64,

    /// 当前卡片靠近光标的锚边（下方卡片钉顶边，上方卡片钉底边）。
    current_anchor: VerticalAnchor,

    /// 当前主题是否启用了系统材质（玻璃 / 毛玻璃）。
    has_material: bool,

    /// 不透明主题处于尺寸形变期间：临时开启圆角裁剪与柔和 GPU 投影，收敛后交回位图自带投影。
    clip_morph: bool,

    /// 是否正处于淡出收起动画中。
    is_fading_out: bool,

    /// 卡片几何弹簧动画。
    card_motion: Option<CardMotion>,

    /// 整体淡入/淡出动画。
    alpha_fade: Option<AlphaFade>,

    /// 尺寸形变期间旧帧快照交叉淡化状态。
    ghost_fade: Option<GhostFade>,

    /// 120 Hz ProMotion VSync 驱动器（统一驱动窗口过渡与 `yiime-render` 高亮滑动）。
    display_link: DisplayLinkDriver,

    /// 上一帧 VSync 时间戳（秒）。
    last_frame_timestamp: Option<f64>,

    /// 上次推进 30 Hz 循环动画的时间戳（秒）。
    last_loop_tick: Option<f64>,

    /// 可见期间的 30 Hz 光标跟随定时器，隐藏时立即停止。
    caret_follow: CaretFollowTimer,

    /// 动画静止后延迟回收扩容透明画布的定时器。
    canvas_shrink: CanvasShrinkTimer,

    /// 用来取屏幕尺寸。
    mtm: MainThreadMarker,
}

impl CandidateWindow {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let view = CandidateView::new(mtm, Theme::system_default());
        let backdrop = Backdrop::new(mtm, &view);
        let panel = build_panel(mtm, backdrop.container());
        Self {
            panel,
            view,
            backdrop,
            appearance: None,
            key_hint: KeyHintPanel::new(mtm),
            last_anchor: None,
            reverse_above: false,
            reversed: false,
            last_bounds: None,
            current_card_rect: NSRect::ZERO,
            current_corner_radius: 0.0,
            current_anchor: VerticalAnchor::Top,
            has_material: false,
            clip_morph: false,
            is_fading_out: false,
            card_motion: None,
            alpha_fade: None,
            ghost_fade: None,
            display_link: DisplayLinkDriver::default(),
            last_frame_timestamp: None,
            last_loop_tick: None,
            caret_follow: CaretFollowTimer::default(),
            canvas_shrink: CanvasShrinkTimer::default(),
            mtm,
        }
    }

    /// 显示一帧。`anchor` 是光标行的屏幕矩形，窗口贴在它下方，放不下就放上方。
    pub fn show(&mut self, mut frame: Frame, anchor: NSRect) {
        self.view.close_menu();
        if frame.is_empty() {
            self.hide();
            return;
        }
        let was_visible = self.panel.isVisible();
        let was_fading_out = self.is_fading_out;
        self.cancel_fade_out_if_needed();

        let previous_bounds = self.last_bounds;
        let previous_card_rect = self.current_card_rect;
        // 在替换内容前先 O(1) 克隆旧帧位图，供尺寸形变交叉淡化使用。
        let outgoing_snapshot = (was_visible && !was_fading_out)
            .then(|| self.view.snapshot_image())
            .flatten();

        if !was_visible || was_fading_out {
            // 新一轮输入或刚取消淡出，忘掉上一词的高亮位置，不让高亮跨词滑行。
            self.view.stop_animation();
        }

        let anchor = self.steady_anchor(anchor);
        // 倒着排不改窗口大小，按画出来的尺寸定位就知道该不该倒；只有换了边才重画。
        let guess = should_reverse_above(
            self.reverse_above,
            self.view.layout(),
            frame.is_panel(),
            self.reversed,
        );
        frame.reversed = guess;
        let mut bounds = self.view.set_frame(&frame);
        let (content, above) = self.place(bounds.content.size, anchor);
        let reversed = should_reverse_above(
            self.reverse_above,
            self.view.layout(),
            frame.is_panel(),
            above,
        );
        self.reversed = reversed;
        if reversed != guess {
            if !was_visible || was_fading_out {
                self.view.stop_animation();
            }
            frame.reversed = reversed;
            bounds = self.view.set_frame(&frame);
        }

        let keyboard = frame.keyboard;
        let material = self.view.material();
        let has_material = material.is_some();
        let target_card_rect = NSRect::new(content, bounds.content.size);
        let target_anchor = if above {
            VerticalAnchor::Bottom
        } else {
            VerticalAnchor::Top
        };
        let target_radius = self.view.card_corner_radius();
        let no_motion = reduce_motion();

        let jumped_far = was_fading_out
            && ((target_card_rect.origin.x - previous_card_rect.origin.x).abs()
                > REOPEN_SNAP_DISTANCE
                || (target_card_rect.origin.y - previous_card_rect.origin.y).abs()
                    > REOPEN_SNAP_DISTANCE);
        let fresh_appear = !was_visible || jumped_far;
        let size_changed = previous_bounds.is_some_and(|prev| {
            (prev.content.size.width - bounds.content.size.width).abs() > FOLLOW_TOLERANCE
                || (prev.content.size.height - bounds.content.size.height).abs() > FOLLOW_TOLERANCE
        });

        CATransaction::begin();
        CATransaction::setDisableActions(true);

        self.backdrop.sync_material(material);
        self.backdrop.refresh_appearance(!has_material);
        self.last_bounds = Some(bounds);
        self.has_material = has_material;
        self.current_anchor = target_anchor;

        if fresh_appear || no_motion {
            self.snap_card(target_card_rect, target_radius, target_anchor);
            if !was_visible && !no_motion {
                self.panel.setAlphaValue(0.0);
            } else {
                self.alpha_fade = None;
                self.panel.setAlphaValue(1.0);
            }
            self.order_front_on_active_space();
            self.apply_chrome();
            if !no_motion && (!was_visible || was_fading_out) {
                self.start_fade_in();
            }
        } else if size_changed {
            let can_clip_morph = has_material || !backdrop::has_decorative_overhang(bounds);
            if let (Some(ghost_img), Some(prev_bounds)) = (outgoing_snapshot, previous_bounds)
                && self.view.uses_bitmap()
            {
                let growing = bounds.content.size.width >= prev_bounds.content.size.width
                    && bounds.content.size.height >= prev_bounds.content.size.height;
                let mode = if has_material || growing {
                    GhostMode::GhostOverFadeOut
                } else {
                    GhostMode::StageOverFadeIn
                };
                let keep_larger_underlay = mode == GhostMode::StageOverFadeIn
                    && self.ghost_fade.is_some_and(|existing| {
                        existing.mode == GhostMode::StageOverFadeIn
                            && existing.content_size.width >= self.current_card_rect.size.width
                            && existing.content_size.height >= self.current_card_rect.size.height
                            && (existing.content_size.width > prev_bounds.content.size.width
                                || existing.content_size.height > prev_bounds.content.size.height)
                    });
                self.clip_morph = !has_material && can_clip_morph;
                if keep_larger_underlay {
                    if let Some(existing) = &mut self.ghost_fade {
                        existing.anchor = target_anchor;
                    }
                } else {
                    let pad_left = prev_bounds.content.origin.x.max(0.0);
                    let pad_top = (prev_bounds.size.height
                        - (prev_bounds.content.origin.y + prev_bounds.content.size.height))
                        .max(0.0);
                    let ghost = GhostFade {
                        start: DisplayLinkDriver::now(),
                        duration: GHOST_FADE_DURATION,
                        content_size: prev_bounds.content.size,
                        view_size: prev_bounds.size,
                        pad_left,
                        pad_top,
                        anchor: target_anchor,
                        mode,
                    };
                    self.backdrop.show_ghost(&ghost_img, ghost);
                    self.ghost_fade = Some(ghost);
                }
                self.retarget_card(target_card_rect, target_radius, target_anchor, true);
                self.apply_current_presentation();
            } else {
                self.snap_card(target_card_rect, target_radius, target_anchor);
            }
            if was_fading_out {
                self.start_fade_in();
            }
            self.order_front_on_active_space();
            self.apply_chrome();
        } else {
            self.retarget_card(target_card_rect, target_radius, target_anchor, false);
            self.apply_current_presentation();
            if was_fading_out {
                self.start_fade_in();
            }
            self.order_front_on_active_space();
            self.apply_chrome();
        }

        CATransaction::commit();

        self.caret_follow.start(self.mtm);
        self.sync_animation_loop();

        match keyboard {
            Some(keyboard) => {
                let (caret, screen) = self.caret(anchor);
                let candidate = NSRect::new(content, bounds.content.size);
                self.key_hint.show(&keyboard, candidate, caret, screen);
            }
            None => self.key_hint.hide(),
        }
        if !self.panel.isVisible() {
            tracing::warn!(?anchor, rect = ?target_card_rect, "candidate window still invisible after orderFront");
        } else {
            tracing::debug!(
                ?anchor,
                rect = ?target_card_rect,
                on_active_space = self.panel.isOnActiveSpace(),
                "candidate window shown"
            );
        }
    }

    /// 阴影与鼠标：逸码渲染器由画布 GPU 镂空投影或位图自身投影负责，面板关掉系统阴影（避免 macOS 27
    /// 在 `NSGlassEffectView` 外圈叠出 1 px 黑边，且 120 Hz 形变时零窗口投影重算）；仅系统绘制退路开系统阴影。
    fn apply_chrome(&self) {
        self.panel.setHasShadow(!self.view.uses_bitmap());
        self.panel.setIgnoresMouseEvents(false);
    }

    /// 平滑淡出并收起候选窗口；淡出中途若用户再次击键会无缝取消并淡回。
    pub fn hide(&mut self) {
        self.caret_follow.stop();
        self.canvas_shrink.cancel();
        self.last_anchor = None;
        self.reversed = false;
        self.view.close_menu();
        self.key_hint.hide();
        self.clear_ghost();

        if !self.panel.isVisible() {
            self.finish_hide();
            return;
        }
        if self.is_fading_out {
            return;
        }
        if reduce_motion() || !self.display_link.can_drive(&self.panel) {
            self.finish_hide();
            return;
        }
        self.is_fading_out = true;
        self.alpha_fade = Some(AlphaFade {
            from: self.panel.alphaValue(),
            to: 0.0,
            start: DisplayLinkDriver::now(),
            duration: FADE_OUT_DURATION,
            ease_in: true,
            order_out_on_finish: true,
        });
        self.sync_animation_loop();
    }

    /// 窗口可见期间由 30 Hz 光标轮询触发：宿主滚动或拖动窗口后启动 120 Hz 弹簧平滑滑行，不重绘位图。
    pub fn reposition_if_moved(&mut self, anchor: NSRect) {
        if !self.panel.isVisible() || self.is_fading_out {
            self.caret_follow.stop();
            return;
        }
        if !crate::imk::is_usable_caret_rect(anchor)
            || screen_containing(self.mtm, anchor.origin).is_none()
        {
            return;
        }
        let Some(bounds) = self.last_bounds else {
            return;
        };
        let (content, above) = self.place(bounds.content.size, anchor);
        let target_card_rect = NSRect::new(content, bounds.content.size);
        let target_anchor = if above {
            VerticalAnchor::Bottom
        } else {
            VerticalAnchor::Top
        };
        let reference = self.target_card_rect();
        let moved = (reference.origin.x - target_card_rect.origin.x).abs() >= FOLLOW_TOLERANCE
            || (reference.origin.y - target_card_rect.origin.y).abs() >= FOLLOW_TOLERANCE
            || target_anchor != self.current_anchor;
        if !moved {
            return;
        }
        self.last_anchor = Some(anchor);
        self.current_anchor = target_anchor;
        let radius = self.target_corner_radius();
        if reduce_motion() {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.snap_card(target_card_rect, radius, target_anchor);
            CATransaction::commit();
            return;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.retarget_card(target_card_rect, radius, target_anchor, false);
        CATransaction::commit();
        self.sync_animation_loop();
    }

    /// 120 Hz ProMotion VSync 每帧回调：在单个 `CATransaction` 内步进淡入淡出、弹簧形变/滑行、
    /// 残影淡化与 `yiime-render` 内部高亮滑动。
    pub fn step_frame(&mut self, now: f64) {
        let dt = match self.last_frame_timestamp {
            Some(last) => {
                let delta = (now - last).clamp(0.0, 0.05);
                self.last_frame_timestamp = Some(now.max(last));
                delta
            }
            None => {
                self.last_frame_timestamp = Some(now);
                1.0 / 120.0
            }
        };

        CATransaction::begin();
        CATransaction::setDisableActions(true);

        if let Some(fade) = self.alpha_fade {
            let (alpha, done) = fade.sample(now);
            self.panel.setAlphaValue(alpha);
            if done {
                self.alpha_fade = None;
                if fade.order_out_on_finish {
                    CATransaction::commit();
                    self.finish_hide();
                    return;
                }
            }
        }

        if let Some(mut motion) = self.card_motion {
            motion.step(dt);
            if motion.is_settled() {
                motion.snap_to_targets();
                let final_rect = motion.current_rect();
                let final_radius = motion.corner_radius.value;
                let was_pure = motion.pure_translation;
                self.card_motion = None;
                let unmask_opaque = self.clip_morph;
                if unmask_opaque {
                    self.clip_morph = false;
                }
                if unmask_opaque {
                    self.current_card_rect = final_rect;
                    self.current_corner_radius = final_radius;
                    self.apply_current_presentation();
                } else {
                    self.apply_card_step(final_rect, final_radius, was_pure);
                }
            } else {
                let cur_rect = motion.current_rect();
                let cur_radius = motion.corner_radius.value;
                let pure = motion.pure_translation;
                self.card_motion = Some(motion);
                self.apply_card_step(cur_rect, cur_radius, pure);
            }
        }

        if let Some(ghost) = self.ghost_fade {
            let (eased, done) = ghost.progress(now);
            self.backdrop.set_ghost_progress(ghost.mode, eased);
            let keep_underlay =
                ghost.mode == GhostMode::StageOverFadeIn && self.card_motion.is_some();
            if done && !keep_underlay {
                self.clear_ghost();
            }
        }

        if let Some(interval) = self.view.bitmap_next_frame() {
            if interval <= TRANSITION_INTERVAL_THRESHOLD {
                // 高亮滑动等过渡每帧按 120 Hz VSync 连续插值，杜绝 60 Hz 抖动。
                self.view.tick_bitmap_animation();
                self.last_loop_tick = None;
            } else {
                let due = self
                    .last_loop_tick
                    .is_none_or(|last| now - last >= interval.as_secs_f64());
                if due {
                    self.view.tick_bitmap_animation();
                    self.last_loop_tick = Some(now);
                }
            }
        } else {
            self.last_loop_tick = None;
        }

        CATransaction::commit();

        if !self.has_active_animations() {
            self.display_link.pause();
            self.last_frame_timestamp = None;
            self.last_loop_tick = None;
            self.schedule_canvas_shrink_if_needed();
        }
    }

    /// 所有动画静止 350 ms 后，把扩容过的透明画布收紧回当前卡片所需尺寸，屏幕可见位置零位移。
    pub fn collapse_canvas_to_card(&mut self) {
        self.canvas_shrink.cancel();
        if !self.panel.isVisible() || self.is_fading_out || self.has_active_animations() {
            return;
        }
        let tight = self.padded_window_frame(self.current_card_rect);
        let cur = self.panel.frame();
        if (cur.origin.x - tight.origin.x).abs() <= 1.0
            && (cur.origin.y - tight.origin.y).abs() <= 1.0
            && (cur.size.width - tight.size.width).abs() <= 1.0
            && (cur.size.height - tight.size.height).abs() <= 1.0
        {
            return;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.panel.setFrame_display(tight, false);
        self.apply_current_presentation();
        CATransaction::commit();
    }

    /// 开关系统材质支持（`[general] glass_backdrop`）。
    pub fn set_material_support(&self, supported: bool) {
        self.view.set_material_support(supported);
    }

    /// 玻璃态材质底色不透明度百分比（`[general] glass_opacity`）。
    pub fn set_material_tint_opacity(&self, opacity: Option<u8>) {
        self.view.set_material_tint_opacity(opacity);
    }

    /// 排到最前，并确认真在当前 Space 上；不在就换一块新面板。
    fn order_front_on_active_space(&mut self) {
        self.panel.orderFrontRegardless();
        if self.panel.isOnActiveSpace() {
            return;
        }
        let frame = self.panel.frame();
        let alpha = self.panel.alphaValue();
        self.panel.orderOut(None);
        let panel = build_panel(self.mtm, self.backdrop.container());
        panel.setAppearance(self.appearance.as_deref());
        panel.setHasShadow(!self.view.uses_bitmap());
        panel.setIgnoresMouseEvents(false);
        panel.setFrame_display(frame, false);
        panel.setAlphaValue(alpha);
        panel.orderFrontRegardless();
        self.panel = panel;
        self.display_link.rebind(self.mtm, &self.panel);
        tracing::warn!(
            recovered = self.panel.isOnActiveSpace(),
            "candidate window not on active Space; rebuilt panel"
        );
    }

    /// 外观：跟随系统时不指定，否则强制浅色 / 深色。
    pub fn set_appearance(&mut self, mode: Appearance) {
        // SAFETY: 只读 AppKit 导出的常量名。
        let name = unsafe {
            match mode {
                Appearance::System => None,
                Appearance::Light => Some(NSAppearanceNameAqua),
                Appearance::Dark => Some(NSAppearanceNameDarkAqua),
            }
        };
        let appearance = name.and_then(NSAppearance::appearanceNamed);
        self.panel.setAppearance(appearance.as_deref());
        self.key_hint.set_appearance(appearance.clone());
        self.appearance = appearance;
    }

    /// 键位提示窗口的不透明度（0–1）。
    pub fn set_key_hint_opacity(&mut self, opacity: f32) {
        self.key_hint.set_opacity(opacity);
    }

    /// 键位提示键盘的大小（1 为原大）。
    pub fn set_key_hint_size(&mut self, zoom: f32) {
        self.key_hint.set_zoom(zoom);
    }

    /// 竖排 / 横排。下一帧生效。
    pub fn set_layout(&self, layout: LayoutMode) {
        self.view.set_layout(layout);
    }

    /// 竖排窗口在光标上方时是否倒着排（配置 `[general] vertical_reverse_above`）。下一帧生效。
    pub fn set_reverse_above(&mut self, reverse: bool) {
        self.reverse_above = reverse;
        if !reverse {
            self.reversed = false;
        }
    }

    /// 候选窗口当前是否倒着排在光标上方（1 在最底）。
    pub fn reversed(&self) -> bool {
        self.reversed
    }

    /// 逸码渲染器 / 系统绘制。下一帧生效。
    pub fn set_renderer(&self, renderer: CandidateRenderer) {
        self.view.set_renderer(renderer);
        self.panel.setHasShadow(!self.view.uses_bitmap());
        self.panel.setIgnoresMouseEvents(false);
    }

    /// 点中候选或译词时调谁。
    pub fn set_click_handler(&self, handler: ClickHandler) {
        self.view.set_click_handler(handler);
    }

    /// 右键菜单开着（敲 Esc 先关它，不清输入）。
    pub fn menu_open(&self) -> bool {
        self.view.menu_open()
    }

    pub fn close_menu(&self) {
        self.view.close_menu();
    }

    /// 右键候选时问谁给菜单项、点中的项交给谁。
    pub fn set_menu_handlers(&self, handlers: super::view::MenuHandlers) {
        self.view.set_menu_handlers(handlers);
    }

    /// 符号面板里点中格子或标签时调谁。
    pub fn set_panel_mouse_handler(&self, handler: PanelMouseHandler) {
        self.view.set_panel_mouse_handler(handler);
    }

    /// 渲染器主题（按 `[general] theme` 从主题库取出的），只对逸码渲染器生效。
    pub fn set_render_theme(&mut self, theme: yiime_render::Theme) {
        self.key_hint.set_theme(theme.clone());
        self.view.set_render_theme(theme);
    }

    /// 候选窗字体（字族名，空为系统字体），只对逸码渲染器生效。
    pub fn set_font(&self, font: &str) {
        self.view.set_font(font);
    }

    pub fn max_rows(&self) -> usize {
        self.view.theme().max_rows
    }

    fn has_active_animations(&self) -> bool {
        self.card_motion.is_some()
            || self.alpha_fade.is_some()
            || self.ghost_fade.is_some()
            || self.view.bitmap_next_frame().is_some()
    }

    fn target_card_rect(&self) -> NSRect {
        self.card_motion
            .map_or(self.current_card_rect, |mut motion| {
                motion.snap_to_targets();
                motion.current_rect()
            })
    }

    fn target_corner_radius(&self) -> f64 {
        self.card_motion
            .map_or(self.current_corner_radius, |motion| {
                motion.corner_radius.target
            })
    }

    fn padded_window_frame(&self, card_rect: NSRect) -> NSRect {
        let (left, right, top, bottom) = self.last_bounds.map_or(
            (
                backdrop::SHADOW_PAD_LEFT,
                backdrop::SHADOW_PAD_RIGHT,
                backdrop::SHADOW_PAD_TOP,
                backdrop::SHADOW_PAD_BOTTOM,
            ),
            backdrop::padding_for,
        );
        NSRect::new(
            NSPoint::new(card_rect.origin.x - left, card_rect.origin.y - bottom),
            NSSize::new(
                card_rect.size.width + left + right,
                card_rect.size.height + top + bottom,
            ),
        )
    }

    fn apply_current_presentation(&mut self) {
        let Some(bounds) = self.last_bounds else {
            return;
        };
        let panel_frame = self.panel.frame();
        let local_card_rect = NSRect::new(
            NSPoint::new(
                self.current_card_rect.origin.x - panel_frame.origin.x,
                self.current_card_rect.origin.y - panel_frame.origin.y,
            ),
            NSSize::new(
                self.current_card_rect.size.width.max(1.0),
                self.current_card_rect.size.height.max(1.0),
            ),
        );
        self.backdrop.apply_presentation(
            local_card_rect,
            self.current_corner_radius,
            self.current_anchor,
            bounds,
            self.has_material,
            self.clip_morph,
            self.ghost_fade,
        );
    }

    fn apply_card_step(&mut self, rect: NSRect, corner_radius: f64, pure_translation: bool) {
        if pure_translation {
            let panel_frame = self.panel.frame();
            let local_x = self.current_card_rect.origin.x - panel_frame.origin.x;
            let local_y = self.current_card_rect.origin.y - panel_frame.origin.y;
            let desired = NSPoint::new(rect.origin.x - local_x, rect.origin.y - local_y);
            if desired != panel_frame.origin {
                self.panel.setFrameOrigin(desired);
            }
            self.current_card_rect = rect;
            self.current_corner_radius = corner_radius;
            return;
        }
        let needed = self.padded_window_frame(rect);
        let cur_frame = self.panel.frame();
        if !rect_contains(cur_frame, needed) {
            self.panel
                .setFrame_display(rect_union(cur_frame, needed), false);
        }
        self.current_card_rect = rect;
        self.current_corner_radius = corner_radius;
        self.apply_current_presentation();
    }

    fn snap_card(&mut self, target_card_rect: NSRect, corner_radius: f64, anchor: VerticalAnchor) {
        self.card_motion = None;
        self.clip_morph = false;
        self.clear_ghost();
        self.canvas_shrink.cancel();
        self.current_card_rect = target_card_rect;
        self.current_corner_radius = corner_radius;
        self.current_anchor = anchor;
        let tight = self.padded_window_frame(target_card_rect);
        self.panel.setFrame_display(tight, false);
        self.apply_current_presentation();
    }

    fn retarget_card(
        &mut self,
        target_card_rect: NSRect,
        corner_radius: f64,
        anchor: VerticalAnchor,
        is_resize: bool,
    ) {
        self.canvas_shrink.cancel();
        if self.card_motion.is_none()
            && (target_card_rect.origin.x - self.current_card_rect.origin.x).abs() <= 0.1
            && (target_card_rect.origin.y - self.current_card_rect.origin.y).abs() <= 0.1
            && (target_card_rect.size.width - self.current_card_rect.size.width).abs() <= 0.1
            && (target_card_rect.size.height - self.current_card_rect.size.height).abs() <= 0.1
            && (corner_radius - self.current_corner_radius).abs() <= 0.1
        {
            return;
        }

        let changing_shape = is_resize
            || (target_card_rect.size.width - self.current_card_rect.size.width).abs() > 0.1
            || (target_card_rect.size.height - self.current_card_rect.size.height).abs() > 0.1
            || (corner_radius - self.current_corner_radius).abs() > 0.1
            || self
                .card_motion
                .is_some_and(|motion| !motion.pure_translation);

        if changing_shape {
            // 一次性将透明画布扩至起止卡片并集，整个 120 Hz 形变期间不再重建 WindowServer backing store。
            let union_card = rect_union(self.current_card_rect, target_card_rect);
            let needed = self.padded_window_frame(union_card);
            let cur_frame = self.panel.frame();
            if !rect_contains(cur_frame, needed) {
                let expanded = rect_union(cur_frame, needed);
                let chosen = if expanded.size.width <= MAX_CANVAS_DIMENSION
                    && expanded.size.height <= MAX_CANVAS_DIMENSION
                {
                    expanded
                } else {
                    needed
                };
                if chosen.size.width > MAX_CANVAS_DIMENSION
                    || chosen.size.height > MAX_CANVAS_DIMENSION
                {
                    self.snap_card(target_card_rect, corner_radius, anchor);
                    return;
                }
                self.panel.setFrame_display(chosen, false);
                self.apply_current_presentation();
            }
        }

        let response = if changing_shape {
            RESIZE_RESPONSE
        } else {
            GLIDE_RESPONSE
        };
        if let Some(mut existing) = self.card_motion {
            existing.retarget(
                target_card_rect,
                corner_radius,
                anchor,
                response,
                !changing_shape,
            );
            self.card_motion = Some(existing);
        } else {
            let mut created = CardMotion::new(
                self.current_card_rect,
                self.current_corner_radius,
                anchor,
                response,
                !changing_shape,
            );
            created.retarget(
                target_card_rect,
                corner_radius,
                anchor,
                response,
                !changing_shape,
            );
            self.card_motion = Some(created);
        }
    }

    fn sync_animation_loop(&mut self) {
        if !self.has_active_animations() {
            self.display_link.pause();
            self.last_frame_timestamp = None;
            self.last_loop_tick = None;
            self.schedule_canvas_shrink_if_needed();
            return;
        }
        if !self.display_link.can_drive(&self.panel) {
            self.snap_active_animations_offscreen();
            return;
        }
        self.canvas_shrink.cancel();
        if !self.display_link.is_active() {
            self.last_frame_timestamp = Some(DisplayLinkDriver::now());
            self.display_link.start(self.mtm, &self.panel);
        }
    }

    fn snap_active_animations_offscreen(&mut self) {
        if let Some(fade) = self.alpha_fade.take() {
            if fade.order_out_on_finish {
                self.finish_hide();
                return;
            }
            self.panel.setAlphaValue(fade.to);
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if let Some(mut motion) = self.card_motion.take() {
            motion.snap_to_targets();
            self.snap_card(
                motion.current_rect(),
                motion.corner_radius.value,
                motion.anchor,
            );
        }
        self.clear_ghost();
        CATransaction::commit();
        self.display_link.pause();
        self.last_frame_timestamp = None;
    }

    fn schedule_canvas_shrink_if_needed(&mut self) {
        if !self.panel.isVisible() || self.is_fading_out || self.has_active_animations() {
            return;
        }
        let tight = self.padded_window_frame(self.current_card_rect);
        let cur = self.panel.frame();
        if (cur.origin.x - tight.origin.x).abs() > 1.0
            || (cur.origin.y - tight.origin.y).abs() > 1.0
            || (cur.size.width - tight.size.width).abs() > 1.0
            || (cur.size.height - tight.size.height).abs() > 1.0
        {
            self.canvas_shrink.schedule(self.mtm);
        }
    }

    fn start_fade_in(&mut self) {
        if !self.display_link.can_drive(&self.panel) {
            self.alpha_fade = None;
            self.panel.setAlphaValue(1.0);
            return;
        }
        let current = self.panel.alphaValue();
        let remaining = (1.0 - current).max(0.25);
        self.alpha_fade = Some(AlphaFade {
            from: current,
            to: 1.0,
            start: DisplayLinkDriver::now(),
            duration: FADE_IN_DURATION * remaining,
            ease_in: false,
            order_out_on_finish: false,
        });
    }

    fn cancel_fade_out_if_needed(&mut self) {
        if self.is_fading_out {
            self.is_fading_out = false;
            self.alpha_fade = None;
        }
    }

    fn clear_ghost(&mut self) {
        self.ghost_fade = None;
        self.backdrop.clear_ghost();
    }

    fn finish_hide(&mut self) {
        self.is_fading_out = false;
        self.alpha_fade = None;
        self.card_motion = None;
        self.clip_morph = false;
        self.last_bounds = None;
        self.last_frame_timestamp = None;
        self.last_loop_tick = None;
        self.canvas_shrink.cancel();
        self.clear_ghost();
        self.display_link.invalidate();
        self.panel.orderOut(None);
        self.panel.setAlphaValue(1.0);
        self.view.stop_animation();
    }

    /// 内容区左下角坐标与是否落在了光标上方：贴在光标行下方；下方放不下放上方；不出光标所在的那块屏幕。
    fn place(&self, size: NSSize, anchor: NSRect) -> (NSPoint, bool) {
        let (anchor, screen) = self.caret(anchor);
        place_in_screen(size, anchor, screen)
    }

    /// 应用给得出光标就用它并记下；给不出时沿用这一段记下的，一段里第一次就给不出才用鼠标位置，同样记下。
    fn steady_anchor(&mut self, anchor: NSRect) -> NSRect {
        let known = !(anchor.size.height == 0.0 && anchor.origin == NSPoint::ZERO)
            && screen_containing(self.mtm, anchor.origin).is_some();
        let anchor = match (known, self.last_anchor) {
            (true, _) => anchor,
            (false, Some(last)) => last,
            (false, None) => NSRect::new(
                NSEvent::mouseLocation(),
                NSSize::new(0.0, FALLBACK_LINE_HEIGHT),
            ),
        };
        self.last_anchor = Some(anchor);
        anchor
    }

    /// 光标行与它所在屏幕的可见区域。光标矩形是零或落在所有屏幕之外时以鼠标位置为准。
    fn caret(&self, anchor: NSRect) -> (NSRect, NSRect) {
        match screen_containing(self.mtm, anchor.origin) {
            Some(screen) if !(anchor.size.height == 0.0 && anchor.origin == NSPoint::ZERO) => {
                (anchor, screen)
            }
            _ => {
                let mouse = NSEvent::mouseLocation();
                let anchor = NSRect::new(mouse, NSSize::new(0.0, FALLBACK_LINE_HEIGHT));
                (
                    anchor,
                    screen_containing(self.mtm, mouse)
                        .unwrap_or_else(|| main_screen_or_anywhere(self.mtm)),
                )
            }
        }
    }
}

/// 建一块自定义非激活面板并装入透明画布视图。
fn build_panel(mtm: MainThreadMarker, view: &NSView) -> Retained<CandidatePanel> {
    let this = mtm.alloc::<CandidatePanel>().set_ivars(CandidatePanelIvars);
    let rect = NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 100.0));
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    // SAFETY: 调用父类 NSPanel 的指定初始化方法。
    let panel: Retained<CandidatePanel> = unsafe {
        msg_send![
            super(this),
            initWithContentRect: rect,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false,
        ]
    };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(false);
    panel.setHidesOnDeactivate(false);
    panel.setMovable(false);
    panel.setCollectionBehavior(collection_behavior());
    // 不要 setFloatingPanel(true)：它会把层级降回 NSFloatingWindowLevel（3），全屏 Space 里会看不见；层级最后设。
    panel.setLevel(POPUP_MENU_LEVEL);
    panel.setContentView(Some(view));
    panel
}

fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn rect_contains(outer: NSRect, inner: NSRect) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
}

fn rect_union(a: NSRect, b: NSRect) -> NSRect {
    if a.size.width <= 0.0 || a.size.height <= 0.0 {
        return b;
    }
    if b.size.width <= 0.0 || b.size.height <= 0.0 {
        return a;
    }
    let min_x = a.origin.x.min(b.origin.x);
    let min_y = a.origin.y.min(b.origin.y);
    let max_x = (a.origin.x + a.size.width).max(b.origin.x + b.size.width);
    let max_y = (a.origin.y + a.size.height).max(b.origin.y + b.size.height);
    NSRect::new(
        NSPoint::new(min_x, min_y),
        NSSize::new(max_x - min_x, max_y - min_y),
    )
}

/// 面板的 Space 归属：出现在所有 Space 上、能与全屏应用同处一个 Space、Mission Control 里不动。
pub(super) fn collection_behavior() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
}

/// 包含 `point` 的那块屏幕的可见区域；哪块都不包含返回 `None`。
fn screen_containing(mtm: MainThreadMarker, point: NSPoint) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    let hit = screens.iter().find(|screen| {
        let frame = screen.frame();
        point.x >= frame.origin.x
            && point.x < frame.origin.x + frame.size.width
            && point.y >= frame.origin.y
            && point.y < frame.origin.y + frame.size.height
    });
    hit.map(|screen| screen.visibleFrame())
}

/// 主屏的可见区域；连主屏都没有时不限制。
fn main_screen_or_anywhere(mtm: MainThreadMarker) -> NSRect {
    NSScreen::mainScreen(mtm)
        .map(|s| s.visibleFrame())
        .unwrap_or_else(|| {
            NSRect::new(
                NSPoint::new(f64::MIN / 2.0, f64::MIN / 2.0),
                NSSize::new(f64::MAX, f64::MAX),
            )
        })
}

/// 在给定屏幕可见区域内放置内容区，返回左下角坐标及窗口是否位于光标上方。
fn place_in_screen(size: NSSize, anchor: NSRect, screen: NSRect) -> (NSPoint, bool) {
    let min_x = screen.origin.x;
    let max_x = (screen.origin.x + screen.size.width - size.width).max(min_x);
    let x = anchor.origin.x.clamp(min_x, max_x);
    let below = anchor.origin.y - CARET_GAP - size.height;
    let above = anchor.origin.y + anchor.size.height + CARET_GAP;
    let top = screen.origin.y + screen.size.height;
    let y = if below >= screen.origin.y {
        below
    } else if above + size.height <= top {
        above
    } else {
        // 上下都放不下（屏幕很矮或窗口很高）：贴屏幕底边，宁可盖住光标也别出屏
        screen.origin.y
    };
    let max_y = (top - size.height).max(screen.origin.y);
    let y = y.clamp(screen.origin.y, max_y);
    let placed_above = y >= anchor.origin.y + anchor.size.height;
    (NSPoint::new(x, y), placed_above)
}

/// 只有在开关启用、竖排、不是符号面板、且窗口放到了光标上方时，候选才倒着排（#293）。
fn should_reverse_above(
    enabled: bool,
    layout: LayoutMode,
    is_panel: bool,
    placed_above: bool,
) -> bool {
    enabled && layout == LayoutMode::Vertical && !is_panel && placed_above
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use yiime_platform::LayoutMode;

    use super::{CARET_GAP, place_in_screen, rect_contains, rect_union, should_reverse_above};

    #[test]
    fn places_below_when_space_allows_and_above_near_bottom() {
        let screen = NSRect::new(NSPoint::new(0.0, 40.0), NSSize::new(1440.0, 860.0));
        let size = NSSize::new(220.0, 200.0);

        let high_anchor = NSRect::new(NSPoint::new(300.0, 500.0), NSSize::new(2.0, 20.0));
        let (below_pos, below_above) = place_in_screen(size, high_anchor, screen);
        assert!(!below_above);
        assert_eq!(below_pos.y, 500.0 - CARET_GAP - 200.0);

        let low_anchor = NSRect::new(NSPoint::new(300.0, 100.0), NSSize::new(2.0, 20.0));
        let (above_pos, is_above) = place_in_screen(size, low_anchor, screen);
        assert!(is_above);
        assert_eq!(above_pos.y, 100.0 + 20.0 + CARET_GAP);
    }

    #[test]
    fn tight_screen_fallback_is_not_treated_as_above_cursor() {
        let screen = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(800.0, 260.0));
        let size = NSSize::new(220.0, 200.0);
        let anchor = NSRect::new(NSPoint::new(100.0, 120.0), NSSize::new(2.0, 20.0));
        let (pos, is_above) = place_in_screen(size, anchor, screen);
        assert_eq!(pos.y, 0.0);
        assert!(!is_above);
    }

    #[test]
    fn reverse_above_requires_enabled_vertical_candidate_list_above_cursor() {
        assert!(should_reverse_above(
            true,
            LayoutMode::Vertical,
            false,
            true
        ));
        assert!(!should_reverse_above(
            false,
            LayoutMode::Vertical,
            false,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Horizontal,
            false,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Vertical,
            true,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Vertical,
            false,
            false
        ));
    }

    #[test]
    fn rect_union_and_contains_cover_both_cards() {
        let a = NSRect::new(NSPoint::new(100.0, 200.0), NSSize::new(200.0, 120.0));
        let b = NSRect::new(NSPoint::new(140.0, 160.0), NSSize::new(260.0, 160.0));
        let u = rect_union(a, b);
        assert!(rect_contains(u, a));
        assert!(rect_contains(u, b));
        assert_eq!(u.origin.x, 100.0);
        assert_eq!(u.origin.y, 160.0);
        assert_eq!(u.size.width, 300.0);
        assert_eq!(u.size.height, 160.0);
    }
}
