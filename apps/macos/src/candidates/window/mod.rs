//! 候选窗口：非激活的浮动 NSPanel，在 120 Hz ProMotion VSync 驱动下完成淡入淡出、
//! 解析阻尼弹簧形变/滑行、旧帧残影交叉淡化与 `yiime-render` 内部高亮滑动过渡。
//!
//! 关键零抖动设计（对标 Hime）：
//! 1. 自定义 `CandidatePanel` 覆写 `constrainFrameRect:toScreen:`，允许透明投影留边贴近屏幕边缘而不挤偏卡片；
//! 2. 卡片尺寸形变前一次性把透明画布扩到起止两帧并集，120 Hz 动画期间零 WindowServer backing store 重分配；
//! 3. 所有图层与尺寸写入都包在 `CATransaction::setDisableActions(true)` 内，消除隐式动画拖尾；
//! 4. 全部动画收敛后暂停 `CADisplayLink`，空闲 350 ms 后回收透明画布，日常零额外 CPU。

mod motion;
mod panel;
mod place;

use std::time::Duration;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
};
use objc2_foundation::NSRect;
use objc2_quartz_core::CATransaction;
use yiime_platform::{Appearance, CandidateRenderer, LayoutMode};

use super::backdrop::{self, Backdrop};
use super::bounds::ViewBounds;
use super::caret_follow::{CanvasShrinkTimer, CaretFollowTimer};
use super::display_link::DisplayLinkDriver;
use super::frame::Frame;
use super::key_hint::KeyHintPanel;
use super::spring::{
    AlphaFade, CardMotion, FADE_OUT_DURATION, GHOST_FADE_DURATION, GhostFade, GhostMode,
    VerticalAnchor,
};
use super::theme::Theme;
use super::view::{CandidateView, ClickHandler, MenuHandlers, PanelMouseHandler};

use motion::reduce_motion;
use panel::{CandidatePanel, build_panel};
use place::{screen_containing, should_reverse_above};

pub(super) use panel::{POPUP_MENU_LEVEL, collection_behavior};

/// 光标移动容差（点），小于该值不重复重排。
const FOLLOW_TOLERANCE: f64 = 0.5;

/// 淡出中途重新输入时，若新光标距旧卡片超过该距离，直接定位淡入而不是飞跃屏幕。
const REOPEN_SNAP_DISTANCE: f64 = 160.0;

/// 仅高亮/节点过渡（<= 20 ms 间隔）每帧跟 120 Hz VSync 推进；循环动画按自身节奏节流。
const TRANSITION_INTERVAL_THRESHOLD: Duration = Duration::from_millis(20);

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
    pub fn set_menu_handlers(&self, handlers: MenuHandlers) {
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
}
