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
}
