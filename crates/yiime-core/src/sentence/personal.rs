use super::{Context, Interpolation, UserNgram};

/// 整句转换与词级排序用到的个人部分：个人 n-gram（没有就是 `None`）与它同静态模型插值的参数。
/// 打包成一个值往 Viterbi 里传，免得每层签名都多一个参数。
#[derive(Debug, Clone, Copy)]
pub struct Personal<'a> {
    /// 个人 n-gram；没学习数据时为 `None`，打分原样用静态模型。
    pub ngram: Option<&'a UserNgram>,

    /// 插值参数。
    pub interpolation: Interpolation,
}

impl<'a> Personal<'a> {
    /// 没有个人数据。
    pub const NONE: Personal<'static> = Personal {
        ngram: None,
        interpolation: Interpolation::DEFAULT,
    };

    /// 用缺省插值参数包一个个人 n-gram。
    pub fn new(ngram: Option<&'a UserNgram>) -> Self {
        Self {
            ngram,
            interpolation: Interpolation::DEFAULT,
        }
    }

    /// `word` 在个人数据里出现过几次；没有个人数据就是 0。
    pub fn count(&self, word: &str) -> u32 {
        self.ngram.map_or(0, |ngram| ngram.count(word))
    }

    /// 把静态模型给出的 `log P(word | previous)` 与个人概率插值；没有个人数据原样返回。
    pub fn blend(&self, context: Context<'_>, word: &str, base_log_prob: f64) -> f64 {
        self.ngram.map_or(base_log_prob, |ngram| {
            ngram.blend(context, word, base_log_prob, &self.interpolation)
        })
    }
}

/// `WAN.3`：个人词频读时指数衰减半衰期（天）：30 天未再选权重自然减半，无需后台定时重写文件。
pub const HALF_LIFE_DAYS: f64 = 30.0;

/// `WAN.3`：短期会话同串置顶有效期（秒）：约 30 分钟，临时误选不会永久污染词库。
pub const PIN_TTL_SECS: i64 = 1800;

/// 按天数计算读时指数衰减后的有效频次。
pub fn decayed_count(count: f64, last_ts: i64, now_ts: i64) -> f64 {
    if count <= 0.0 {
        return 0.0;
    }
    let elapsed_days = ((now_ts - last_ts).max(0) as f64) / 86_400.0;
    count * 0.5_f64.powf(elapsed_days / HALF_LIFE_DAYS)
}

/// 30 分钟 TTL 同输入串短记忆置顶记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtlPin {
    pub text: String,
    pub ts: i64,
}

impl TtlPin {
    /// 判断置顶在 `now_ts` 时刻是否仍有效。
    pub fn active_at(&self, now_ts: i64) -> bool {
        now_ts >= self.ts && (now_ts - self.ts) <= PIN_TTL_SECS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decay_halves_every_30_days_and_pin_expires_after_ttl() {
        let now = 1_700_000_000i64;
        assert!((decayed_count(10.0, now, now) - 10.0).abs() < 1e-9);
        assert!((decayed_count(10.0, now, now + 30 * 86_400) - 5.0).abs() < 1e-6);
        assert!((decayed_count(10.0, now, now + 60 * 86_400) - 2.5).abs() < 1e-6);

        let pin = TtlPin {
            text: "逸输入法".to_owned(),
            ts: now,
        };
        assert!(pin.active_at(now + PIN_TTL_SECS));
        assert!(!pin.active_at(now + PIN_TTL_SECS + 1));
    }
}
