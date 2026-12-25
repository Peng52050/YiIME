//! 候选窗动画状态机：透明扩容画布管理、弹簧重定向、淡入淡出、残影清理与 `CADisplayLink` 启停。

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CATransaction;

use super::CandidateWindow;
use crate::candidates::backdrop;
use crate::candidates::display_link::DisplayLinkDriver;
use crate::candidates::spring::{
    AlphaFade, CardMotion, FADE_IN_DURATION, GLIDE_RESPONSE, RESIZE_RESPONSE, VerticalAnchor,
};

/// 透明扩容画布单边上限（点），防止跨屏大幅跳转时分配过大 backing store。
const MAX_CANVAS_DIMENSION: f64 = 1400.0;

impl CandidateWindow {
    pub(super) fn has_active_animations(&self) -> bool {
        self.card_motion.is_some()
            || self.alpha_fade.is_some()
            || self.ghost_fade.is_some()
            || self.view.bitmap_next_frame().is_some()
    }

    pub(super) fn target_card_rect(&self) -> NSRect {
        self.card_motion
            .map_or(self.current_card_rect, |mut motion| {
                motion.snap_to_targets();
                motion.current_rect()
            })
    }

    pub(super) fn target_corner_radius(&self) -> f64 {
        self.card_motion
            .map_or(self.current_corner_radius, |motion| {
                motion.corner_radius.target
            })
    }

    pub(super) fn padded_window_frame(&self, card_rect: NSRect) -> NSRect {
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

    pub(super) fn apply_current_presentation(&mut self) {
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

    pub(super) fn apply_card_step(
        &mut self,
        rect: NSRect,
        corner_radius: f64,
        pure_translation: bool,
    ) {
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

    pub(super) fn snap_card(
        &mut self,
        target_card_rect: NSRect,
        corner_radius: f64,
        anchor: VerticalAnchor,
    ) {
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

    pub(super) fn retarget_card(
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

    pub(super) fn sync_animation_loop(&mut self) {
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

    pub(super) fn schedule_canvas_shrink_if_needed(&mut self) {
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

    pub(super) fn start_fade_in(&mut self) {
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

    pub(super) fn cancel_fade_out_if_needed(&mut self) {
        if self.is_fading_out {
            self.is_fading_out = false;
            self.alpha_fade = None;
        }
    }

    pub(super) fn clear_ghost(&mut self) {
        self.ghost_fade = None;
        self.backdrop.clear_ghost();
    }

    pub(super) fn finish_hide(&mut self) {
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
}

pub(super) fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub(super) fn rect_contains(outer: NSRect, inner: NSRect) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
}

pub(super) fn rect_union(a: NSRect, b: NSRect) -> NSRect {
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

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::{rect_contains, rect_union};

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
