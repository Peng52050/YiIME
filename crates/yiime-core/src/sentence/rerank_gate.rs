//! 200 样本影子质量闸（`WAO.5`，吸收自 `ClaudyFlow/librime-next/src/gear/neural/rerank_head.rs`）：
//!
//! 前 200 次整句提交仅在影子模式下记账而不改变候选顺序；
//! 只有当在线融合头在真实历史样本上的 Top-1 命中率较默认固定权重净高出至少 `+5%`（`+10/200`）时，
//! 质量闸才放行生效，从机制上杜绝噪声标签导致“越学越歪”。

/// 影子观察期最小样本数。
pub const SHADOW_MIN_SAMPLES: u64 = 200;

/// 放行所需的最小 Top-1 净胜次数（`200` 样本里 `+10` ≈ `+5%`）。
pub const MIN_TOP1_GAIN: u64 = 10;

/// 在线融合头影子质量闸统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RerankQualityGate {
    pub samples: u64,
    pub baseline_top1: u64,
    pub head_top1: u64,
}

impl RerankQualityGate {
    /// 记录一次可比较的整句提交（`baseline_hit` / `head_hit` 为该策略是否把用户实际选择排在第 1 位）。
    pub fn observe(&mut self, baseline_hit: bool, head_hit: bool) {
        self.samples = self.samples.saturating_add(1);
        if baseline_hit {
            self.baseline_top1 = self.baseline_top1.saturating_add(1);
        }
        if head_hit {
            self.head_top1 = self.head_top1.saturating_add(1);
        }
    }

    /// 质量闸是否允许在线融合权重接管排序。
    pub fn allowed(&self) -> bool {
        self.samples >= SHADOW_MIN_SAMPLES
            && self.head_top1 >= self.baseline_top1.saturating_add(MIN_TOP1_GAIN)
    }

    /// 当前与基线的 Top-1 命中净差（可为负）。
    pub fn gain(&self) -> i64 {
        (self.head_top1 as i128 - self.baseline_top1 as i128) as i64
    }
}

/// 在线 3 维线性融合头（`WAO.5`）：`[静态词图分, 神经模型分, 个人词频分]`。
///
/// 严格受 [`RerankQualityGate`] 约束：观察期未满 200 样本或净胜不足 `+10` 时，
/// [`Self::score`] 始终退回固定基线权重，避免噪声标签污染排序。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnlineRerankHead {
    pub baseline: [f64; 3],
    pub learned: [f64; 3],
}

impl Default for OnlineRerankHead {
    fn default() -> Self {
        Self {
            baseline: [1.0, 0.75, 0.5],
            learned: [1.0, 0.75, 0.5],
        }
    }
}

impl OnlineRerankHead {
    /// 结合影子质量闸打分：闸门关闭时严格使用 `baseline` 固定权重。
    pub fn score(&self, features: [f64; 3], gate: &RerankQualityGate) -> f64 {
        let w = if gate.allowed() {
            self.learned
        } else {
            self.baseline
        };
        w[0] * features[0] + w[1] * features[1] + w[2] * features[2]
    }

    /// 根据用户实际选择（`winner`）与原首选（`runner_up`）做有界感知机步进更新。
    pub fn update(&mut self, winner: [f64; 3], runner_up: [f64; 3], lr: f64) {
        let lr = lr.clamp(0.0, 0.25);
        for i in 0..3 {
            let delta = (winner[i] - runner_up[i]).clamp(-4.0, 4.0);
            self.learned[i] = (self.learned[i] + lr * delta).clamp(0.0, 3.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_stays_closed_until_samples_and_margin_are_both_met() {
        let mut gate = RerankQualityGate::default();
        for _ in 0..199 {
            gate.observe(false, true);
        }
        assert!(!gate.allowed(), "不足 200 样本不可放行");
        gate.observe(false, true);
        assert!(gate.allowed());
        assert_eq!(gate.gain(), 200);

        let mut noisy = RerankQualityGate::default();
        for i in 0..200 {
            noisy.observe(i % 2 == 0, i < 109);
        }
        assert_eq!(noisy.gain(), 9);
        assert!(!noisy.allowed(), "净胜不足 +10 不可放行");
    }

    #[test]
    fn wao5_online_rerank_head_respects_shadow_gate_and_updates_bounded() {
        let mut head = OnlineRerankHead::default();
        let mut gate = RerankQualityGate::default();
        let feat = [1.0, 2.0, 0.5];
        let base_score = head.score(feat, &gate);

        // 在线学习提高神经分权重，但闸门未放行前必须返回基线分。
        for _ in 0..50 {
            head.update([1.0, 3.0, 0.5], [1.0, 0.0, 0.5], 0.1);
        }
        assert_eq!(head.learned[1], 3.0);
        assert_eq!(head.score(feat, &gate), base_score);

        // 达到 200 样本且净胜 >= +10 后，新权重生效。
        for _ in 0..200 {
            gate.observe(false, true);
        }
        assert!(gate.allowed());
        assert!(head.score(feat, &gate) > base_score);
    }
}
