//! 候选窗口过渡物理模型：闭式解析阻尼弹簧、卡片形变/平移状态、淡入淡出与旧帧残影交叉淡化。
//!
//! 采用解析解而非离散欧拉步进，在 60 Hz、120 Hz ProMotion 与变频休眠间切换步长时不会漂移或发散；
//! 纯数学实现不依赖 AppKit，可在单元测试中直接验证收敛性、无过冲与锚点翻转连续性。

use std::f64::consts::PI;

use objc2_foundation::{NSPoint, NSRect, NSSize};

/// 尺寸变化形变的弹簧响应周期（秒），临界阻尼无过冲。
pub const RESIZE_RESPONSE: f64 = 0.16;

/// 纯位移跟随光标的弹簧响应周期（秒），更轻快跟手。
pub const GLIDE_RESPONSE: f64 = 0.13;

/// 首次弹出淡入时长（秒，三次缓出）。
pub const FADE_IN_DURATION: f64 = 0.13;

/// 收起淡出时长（秒，三次缓入）。
pub const FADE_OUT_DURATION: f64 = 0.12;

/// 尺寸形变时旧内容快照交叉淡化时长（秒，三次缓出）。
pub const GHOST_FADE_DURATION: f64 = 0.15;

/// 卡片竖向锚边：位于光标下方时钉住顶边，翻转到光标上方（或贴底边）时钉住底边。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAnchor {
    Top,
    Bottom,
}

/// 一维闭式解析阻尼谐振子，按帧精确求值。
#[derive(Debug, Clone, Copy)]
pub struct AnalyticSpring1D {
    pub value: f64,
    pub velocity: f64,
    pub target: f64,
    pub response: f64,
    pub damping_ratio: f64,
}

impl AnalyticSpring1D {
    pub fn new(value: f64, response: f64, damping_ratio: f64) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            response,
            damping_ratio,
        }
    }

    pub fn omega(&self) -> f64 {
        2.0 * PI / self.response.max(0.001)
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.15 && self.velocity.abs() < 0.5
    }

    pub fn snap(&mut self, new_value: f64) {
        self.value = new_value;
        self.target = new_value;
        self.velocity = 0.0;
    }

    /// 调整目标值；开启 `clamp_no_overshoot` 时限制初速度，确保临界阻尼下绝不越过新目标。
    pub fn retarget(
        &mut self,
        new_target: f64,
        response: f64,
        damping_ratio: f64,
        clamp_no_overshoot: bool,
    ) {
        self.target = new_target;
        self.response = response;
        self.damping_ratio = damping_ratio;
        if clamp_no_overshoot {
            let delta = new_target - self.value;
            if delta == 0.0 || self.velocity * delta < 0.0 {
                self.velocity = 0.0;
            } else {
                let max_speed = self.omega() * delta.abs();
                if self.velocity.abs() > max_speed {
                    self.velocity = if self.velocity >= 0.0 {
                        max_speed
                    } else {
                        -max_speed
                    };
                }
            }
        }
    }

    pub fn step(&mut self, dt: f64) {
        if dt <= 0.0 {
            return;
        }
        let d0 = self.value - self.target;
        let v0 = self.velocity;
        let w = self.omega();
        if self.damping_ratio >= 1.0 {
            let c1 = d0;
            let c2 = v0 + w * d0;
            let e = (-w * dt).exp();
            let d = (c1 + c2 * dt) * e;
            self.value = self.target + d;
            self.velocity = (c2 - w * (c1 + c2 * dt)) * e;
        } else {
            let zeta = self.damping_ratio.max(0.01);
            let wd = w * (1.0 - zeta * zeta).sqrt();
            let a = d0;
            let b = (v0 + zeta * w * d0) / wd;
            let e = (-zeta * w * dt).exp();
            let c = (wd * dt).cos();
            let s = (wd * dt).sin();
            self.value = self.target + e * (a * c + b * s);
            self.velocity = e * ((b * wd - zeta * w * a) * c - (a * wd + zeta * w * b) * s);
        }
    }
}

/// 候选卡片整体几何动画（屏幕坐标下的可见卡片矩形 + 外圆角）。
#[derive(Debug, Clone, Copy)]
pub struct CardMotion {
    pub anchor_x: AnalyticSpring1D,
    pub anchor_y: AnalyticSpring1D,
    pub width: AnalyticSpring1D,
    pub height: AnalyticSpring1D,
    pub corner_radius: AnalyticSpring1D,
    pub anchor: VerticalAnchor,
    pub pure_translation: bool,
}

impl CardMotion {
    pub fn new(
        rect: NSRect,
        corner_radius: f64,
        anchor: VerticalAnchor,
        response: f64,
        pure_translation: bool,
    ) -> Self {
        let y = match anchor {
            VerticalAnchor::Bottom => rect.origin.y,
            VerticalAnchor::Top => rect.origin.y + rect.size.height,
        };
        Self {
            anchor_x: AnalyticSpring1D::new(rect.origin.x, response, 1.0),
            anchor_y: AnalyticSpring1D::new(y, response, 1.0),
            width: AnalyticSpring1D::new(rect.size.width.max(1.0), response, 1.0),
            height: AnalyticSpring1D::new(rect.size.height.max(1.0), response, 1.0),
            corner_radius: AnalyticSpring1D::new(corner_radius.max(0.0), response, 1.0),
            anchor,
            pure_translation,
        }
    }

    pub fn current_rect(&self) -> NSRect {
        let w = self.width.value.max(1.0);
        let h = self.height.value.max(1.0);
        let y = match self.anchor {
            VerticalAnchor::Bottom => self.anchor_y.value,
            VerticalAnchor::Top => self.anchor_y.value - h,
        };
        NSRect::new(NSPoint::new(self.anchor_x.value, y), NSSize::new(w, h))
    }

    pub fn is_settled(&self) -> bool {
        self.anchor_x.is_settled()
            && self.anchor_y.is_settled()
            && self.width.is_settled()
            && self.height.is_settled()
            && self.corner_radius.is_settled()
    }

    pub fn step(&mut self, dt: f64) {
        self.anchor_x.step(dt);
        self.anchor_y.step(dt);
        self.width.step(dt);
        self.height.step(dt);
        self.corner_radius.step(dt);
    }

    pub fn snap_to_targets(&mut self) {
        self.anchor_x.snap(self.anchor_x.target);
        self.anchor_y.snap(self.anchor_y.target);
        self.width.snap(self.width.target);
        self.height.snap(self.height.target);
        self.corner_radius.snap(self.corner_radius.target);
    }

    /// 切换顶边/底边锚点时同步换算位置、目标与速度，保证切换瞬间画面与趋势连续。
    pub fn reanchor(&mut self, new_anchor: VerticalAnchor) {
        if self.anchor == new_anchor {
            return;
        }
        match new_anchor {
            VerticalAnchor::Bottom => {
                self.anchor_y.value -= self.height.value;
                self.anchor_y.target -= self.height.target;
                self.anchor_y.velocity -= self.height.velocity;
            }
            VerticalAnchor::Top => {
                self.anchor_y.value += self.height.value;
                self.anchor_y.target += self.height.target;
                self.anchor_y.velocity += self.height.velocity;
            }
        }
        self.anchor = new_anchor;
    }

    pub fn retarget(
        &mut self,
        rect: NSRect,
        target_radius: f64,
        new_anchor: VerticalAnchor,
        response: f64,
        pure_translation: bool,
    ) {
        self.reanchor(new_anchor);
        let target_y = match new_anchor {
            VerticalAnchor::Bottom => rect.origin.y,
            VerticalAnchor::Top => rect.origin.y + rect.size.height,
        };
        self.anchor_x.retarget(rect.origin.x, response, 1.0, true);
        self.anchor_y.retarget(target_y, response, 1.0, true);
        self.width
            .retarget(rect.size.width.max(1.0), response, 1.0, true);
        self.height
            .retarget(rect.size.height.max(1.0), response, 1.0, true);
        self.corner_radius
            .retarget(target_radius.max(0.0), response, 1.0, true);
        self.pure_translation = pure_translation;
    }
}

/// 面板整体不透明度淡入/淡出。
#[derive(Debug, Clone, Copy)]
pub struct AlphaFade {
    pub from: f64,
    pub to: f64,
    pub start: f64,
    pub duration: f64,
    pub ease_in: bool,
    pub order_out_on_finish: bool,
}

impl AlphaFade {
    /// 返回 `(当前不透明度, 是否结束)`。
    pub fn sample(&self, now: f64) -> (f64, bool) {
        let raw = if self.duration > 0.0 {
            ((now - self.start) / self.duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eased = if self.ease_in {
            raw * raw * raw
        } else {
            1.0 - (1.0 - raw).powi(3)
        };
        let alpha = if raw >= 1.0 {
            self.to
        } else {
            self.from + (self.to - self.from) * eased
        };
        (alpha, raw >= 1.0)
    }
}

/// 残影叠层模式：
/// - `GhostOverFadeOut`：旧帧叠在新帧之上渐隐（适用于系统材质玻璃或卡片放大场景）；
/// - `StageOverFadeIn`：旧帧垫底保底、新帧在上渐显（适用于不透明主题卡片缩小时，收缩尾巴不露空）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhostMode {
    GhostOverFadeOut,
    StageOverFadeIn,
}

/// 尺寸形变期间的旧内容快照淡化状态。
#[derive(Debug, Clone, Copy)]
pub struct GhostFade {
    pub start: f64,
    pub duration: f64,
    /// 旧内容区域（点），用于按锚边定位快照。
    pub content_size: NSSize,
    /// 旧位图完整尺寸（点）。
    pub view_size: NSSize,
    /// 旧位图内容区左上相对视图左上的留边（点，flipped 坐标）。
    pub pad_left: f64,
    pub pad_top: f64,
    pub anchor: VerticalAnchor,
    pub mode: GhostMode,
}

impl GhostFade {
    /// 返回 `(缓动进度 0..=1, 是否结束)`。
    pub fn progress(&self, now: f64) -> (f64, bool) {
        let raw = if self.duration > 0.0 {
            ((now - self.start) / self.duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eased = 1.0 - (1.0 - raw).powi(3);
        (eased, raw >= 1.0)
    }
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::{AlphaFade, AnalyticSpring1D, CardMotion, VerticalAnchor};

    #[test]
    fn critically_damped_spring_converges_without_overshoot_and_is_rate_independent() {
        let mut s60 = AnalyticSpring1D::new(100.0, 0.16, 1.0);
        s60.retarget(260.0, 0.16, 1.0, true);
        let mut s120 = s60;

        for _ in 0..30 {
            s60.step(1.0 / 60.0);
            assert!(s60.value <= 260.001, "overshot: {}", s60.value);
        }
        for _ in 0..60 {
            s120.step(1.0 / 120.0);
            assert!(s120.value <= 260.001, "overshot: {}", s120.value);
        }
        assert!((s60.value - s120.value).abs() < 1e-6);
        assert!(s120.is_settled());
    }

    #[test]
    fn retarget_with_clamp_never_overshoots_when_reversing_mid_flight() {
        let mut spring = AnalyticSpring1D::new(0.0, 0.16, 1.0);
        spring.retarget(300.0, 0.16, 1.0, true);
        spring.step(0.04);
        let mid = spring.value;
        // 突然换小目标（仅比当前位置略大一点），夹紧初速度后不应冲过目标
        spring.retarget(mid + 10.0, 0.16, 1.0, true);
        for _ in 0..40 {
            spring.step(1.0 / 120.0);
            assert!(
                spring.value <= mid + 10.001,
                "clamped retarget overshot: {} > {}",
                spring.value,
                mid + 10.0
            );
        }
    }

    #[test]
    fn card_motion_reanchor_preserves_geometry_across_flip() {
        let rect = NSRect::new(NSPoint::new(120.0, 300.0), NSSize::new(240.0, 180.0));
        let mut motion = CardMotion::new(rect, 10.0, VerticalAnchor::Top, 0.16, false);
        motion.retarget(
            NSRect::new(NSPoint::new(120.0, 260.0), NSSize::new(300.0, 220.0)),
            12.0,
            VerticalAnchor::Top,
            0.16,
            false,
        );
        motion.step(0.05);
        let before = motion.current_rect();
        motion.reanchor(VerticalAnchor::Bottom);
        let after = motion.current_rect();
        assert!((before.origin.x - after.origin.x).abs() < 1e-6);
        assert!((before.origin.y - after.origin.y).abs() < 1e-6);
        assert!((before.size.width - after.size.width).abs() < 1e-6);
        assert!((before.size.height - after.size.height).abs() < 1e-6);
    }

    #[test]
    fn alpha_fade_curves_are_monotonic_within_bounds() {
        let fade_in = AlphaFade {
            from: 0.0,
            to: 1.0,
            start: 10.0,
            duration: 0.13,
            ease_in: false,
            order_out_on_finish: false,
        };
        let (mid, done) = fade_in.sample(10.065);
        assert!(!done);
        assert!(mid > 0.5 && mid < 1.0);
        let (end, done) = fade_in.sample(10.2);
        assert!(done);
        assert_eq!(end, 1.0);

        let fade_out = AlphaFade {
            from: 1.0,
            to: 0.0,
            start: 20.0,
            duration: 0.12,
            ease_in: true,
            order_out_on_finish: true,
        };
        let (mid_out, done_out) = fade_out.sample(20.06);
        assert!(!done_out);
        assert!(mid_out > 0.5 && mid_out < 1.0);
        let (end_out, done_out) = fade_out.sample(20.2);
        assert!(done_out);
        assert_eq!(end_out, 0.0);
    }
}
