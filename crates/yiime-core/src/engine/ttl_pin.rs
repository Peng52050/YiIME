use super::{Engine, ShortcodePriority, extras};

impl Engine {
    /// 记录用户主动改选后的 30 分钟 TTL 同串短期置顶（上限 128 条，先清过期再淘汰最早）。
    pub(crate) fn record_ttl_pin(&mut self, scope: &str, text: &str) {
        self.record_ttl_pin_at(scope, text, Self::current_unix_secs());
    }

    pub(crate) fn record_ttl_pin_at(&mut self, scope: &str, text: &str, now_ts: i64) {
        if scope.is_empty() || text.is_empty() || self.private {
            return;
        }
        self.ttl_pins.retain(|_, pin| pin.active_at(now_ts));
        if self.ttl_pins.len() >= 128
            && !self.ttl_pins.contains_key(scope)
            && let Some(oldest) = self
                .ttl_pins
                .iter()
                .min_by_key(|(_, pin)| pin.ts)
                .map(|(k, _)| k.clone())
        {
            self.ttl_pins.remove(&oldest);
        }
        self.ttl_pins.insert(
            scope.to_owned(),
            crate::sentence::TtlPin {
                text: text.to_owned(),
                ts: now_ts,
            },
        );
        self.invalidate_choice_snapshot();
    }

    /// 若当前 `scope` 命中未过期的 30 分钟 `TtlPin`，将该候选柔和提至自定义短语之后、常规候选之前。
    pub(crate) fn apply_ttl_pin(&self, items: &mut [crate::Candidate]) {
        self.apply_ttl_pin_at(items, Self::current_unix_secs());
    }

    pub(crate) fn apply_ttl_pin_at(&self, items: &mut [crate::Candidate], now_ts: i64) {
        if self.ttl_pins.is_empty() || self.english_mode || self.aux_filter().is_some() {
            return;
        }
        let scope = self.composition.scope();
        let Some(pin) = self.ttl_pins.get(scope).filter(|p| p.active_at(now_ts)) else {
            return;
        };
        let Some(pos) = items.iter().position(|c| c.text == pin.text) else {
            return;
        };
        // WCL.1：动态跳过在 top_rank_order 中排在 TtlPin 之前的层。
        let order = self.top_rank_order();
        let ttl_pos = order
            .iter()
            .position(|&l| l == super::ranking_policy::TopRankLayer::TtlPin)
            .unwrap_or(3);
        let rank_before_ttl = |layer: super::ranking_policy::TopRankLayer| {
            order
                .iter()
                .position(|&l| l == layer)
                .is_some_and(|p| p < ttl_pos)
        };
        let insert_at = items
            .iter()
            .take_while(|c| {
                if matches!(c.kind, crate::CandidateKind::Custom(n) if n > 0) {
                    return rank_before_ttl(super::ranking_policy::TopRankLayer::CustomPhrase);
                }
                if !matches!(c.kind, crate::CandidateKind::Custom(0)) {
                    return false;
                }
                let restored = self.traditional.restore(&c.text);
                let sc_key = restored.as_deref().unwrap_or(&c.text);
                match self.shortcode_priority {
                    ShortcodePriority::Top => {
                        (self.global_shortcodes.contains(scope, sc_key)
                            && rank_before_ttl(super::ranking_policy::TopRankLayer::T1Global))
                            || (self.shortcodes.contains(scope, sc_key)
                                && extras::is_single_or_single_with_symbols(sc_key)
                                && rank_before_ttl(
                                    super::ranking_policy::TopRankLayer::T2SchemeSingle,
                                ))
                    }
                    ShortcodePriority::Boost => {
                        self.global_shortcodes.contains(scope, sc_key)
                            && rank_before_ttl(super::ranking_policy::TopRankLayer::T1Global)
                    }
                    ShortcodePriority::Normal => false,
                }
            })
            .count();
        if pos > insert_at {
            let item = items[pos].clone();
            items[insert_at..=pos].rotate_right(1);
            items[insert_at] = item;
        }
    }
}
