//! 真·前瞻引导状态机与反查路由冲突判定（`WBI.5` / `WBI.8`）：
//! 1. 解除对小写前缀的一刀切封杀与强制小写死锁，支持区分大小写（如 `Y` / `Z`）与 25 键形码闲置单字母反查；
//! 2. 落地 30 键扩展编码键（如 `` ` ``）与多字符反查前缀（如 `` `y `` / `` `b `` / `` `x ``）的 1 键前瞻无损分流；
//! 3. 统一 `` `y `` 与 `z` 的 `pinyin_scheme`（全拼/双拼）解码逻辑；
//! 4. 统一输出已启用的 5 路反查前缀供 `CompiledKeymap` / `EatBitmap` 复用，杜绝开关失灵泄漏。

use super::Engine;
use super::reverse::{ReverseCategory, ReverseSettings};

impl ReverseSettings {
    /// 返回当前真正启用且非空的全部 5 路反查前缀（供键位编译与共享内存 `EatBitmap` 同源复用）。
    pub fn active_prefixes(&self) -> Vec<&str> {
        if !self.enabled {
            return Vec::new();
        }
        [
            self.chaizi_prefix.as_str(),
            self.stroke_prefix.as_str(),
            self.shape_prefix.as_str(),
            self.standalone_pinyin_prefix.as_str(),
            self.pinyin_prefix.as_str(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
    }
}

impl Engine {
    /// 判定反查前缀 `pfx` 是否与当前激活方案的核心首码存在真实冲突（替代一刀切 `avoid_lowercase`）。
    /// - 大写字母与符号前缀：默认不与普通小写编码键冲突；
    /// - 纯形码下小写前缀：仅当码表真实存在以该前缀起头的编码时才视为冲突；
    /// - 音码 / 双拼 / 混输下小写前缀：仅当首字符是当前音码合法字母（`a-z`）时视为冲突。
    pub(in crate::engine) fn reverse_prefix_conflicts(&self, pfx: &str) -> bool {
        let Some(first) = pfx.chars().next() else {
            return true;
        };
        if !first.is_ascii_lowercase() {
            return false;
        }
        if self.code_only() {
            return self
                .code
                .as_ref()
                .is_some_and(|scheme| !scheme.table.lookup(pfx, 1).is_empty());
        }
        // 纯音码、双拼或音形混输：小写字母均为音节/编码键
        true
    }

    /// 当前空闲态敲字符 `c` 是否可作为某条已启用、无首码冲突的反查前缀起手（含大写 `Y`/`Z` 与 25 键闲置单字母）。
    pub fn reverse_starts_with_key(&self, c: char) -> bool {
        if !self.reverse_cfg.enabled || self.zhuyin || self.has_custom_phrase() {
            return false;
        }
        self.reverse_routes().into_iter().any(|(pfx, cat)| {
            self.route_usable(pfx, cat) && pfx.starts_with(c) && !self.reverse_prefix_conflicts(pfx)
        }) || (self.code_only()
            && !self.reverse_cfg.pinyin_prefix.is_empty()
            && self.reverse_cfg.pinyin_prefix.starts_with(c)
            && !self.reverse_prefix_conflicts(&self.reverse_cfg.pinyin_prefix))
    }

    /// 判断单字符 `c` 是否是纯形码下无冲突且已启用的单字母临时拼音反查前缀（豁免 `standard_yima_passes_key`）。
    pub(in crate::engine) fn is_idle_single_reverse_key(&self, c: char) -> bool {
        if !self.reverse_cfg.enabled || !self.code_only() || self.zhuyin {
            return false;
        }
        let mut utf8 = [0u8; 4];
        let target: &str = c.encode_utf8(&mut utf8);
        let hit_multi = self.reverse_routes().into_iter().any(|(pfx, cat)| {
            self.route_usable(pfx, cat) && pfx == target && !self.reverse_prefix_conflicts(pfx)
        });
        let hit_temp_py = !self.reverse_cfg.pinyin_prefix.is_empty()
            && self.reverse_cfg.pinyin_prefix == target
            && !self.reverse_prefix_conflicts(&self.reverse_cfg.pinyin_prefix);
        hit_multi || hit_temp_py
    }

    /// 1 键前瞻无损分流（`WBI.5`）：当 30 键扩展编码键（如 `` ` ``）与多字符反查前缀（如 `` `y `` / `` `b `` / `` `x ``）
    /// 首字符重叠且缓冲刚敲下首键时，下一键 `c` 若拼出已启用的多字符反查前缀且形码表中无该双键编码前缀，
    /// 返回 `true` 通知分发层跳过形码顶字并直接切入反查模式。
    pub fn reverse_lookahead_switches(&self, c: char) -> bool {
        if !self.reverse_cfg.enabled
            || self.zhuyin
            || self.english_mode
            || self.composition.is_empty()
        {
            return false;
        }
        let scope = self.composition.scope();
        if scope.chars().count() != 1 || !c.is_ascii_alphabetic() {
            return false;
        }
        let candidate = format!("{scope}{c}");
        let matches_route = self
            .reverse_routes()
            .into_iter()
            .any(|(pfx, cat)| self.route_usable(pfx, cat) && pfx.len() >= 2 && pfx == candidate);
        if !matches_route {
            return false;
        }
        self.code
            .as_ref()
            .is_none_or(|scheme| scheme.table.lookup(&candidate, 1).is_empty())
    }

    /// 统一双拼/全拼反查解码：让 `` `y ``（独立拼音反查）与 `z`（形码临时拼音）共享 `[reverse_lookup] pinyin_scheme`。
    pub(in crate::engine) fn decode_reverse_pinyin<'a>(
        &'a self,
        raw: &'a str,
        buf: &'a mut String,
    ) -> &'a str {
        let scheme = self.reverse_cfg.pinyin_scheme.trim();
        if scheme.is_empty() || scheme == "pinyin" {
            return raw;
        }
        if let Ok(sp) = scheme.parse::<crate::shuangpin::Scheme>() {
            let dec = sp.decode(raw);
            let decoded = dec.pinyin();
            if !decoded.is_empty() {
                buf.clear();
                buf.push_str(decoded);
                return buf.as_str();
            }
        }
        raw
    }

    /// 反查引导态占位候选文本（当仅输入反查前缀尚未敲正文时展示，防止误上屏原始引导符）。
    pub(in crate::engine) fn reverse_guide_hint(category: ReverseCategory) -> &'static str {
        match category {
            ReverseCategory::Chaizi => "反查：字母查全拼/部件/笔画，数字查四角号码…",
            ReverseCategory::Stroke => "笔画反查：请输入 h/p/s/n/z 笔画…",
            ReverseCategory::ShapeCode => "形码反查：请输入形码编码…",
            ReverseCategory::StandalonePinyin => "反查：字母查全拼/部件/笔画…",
            ReverseCategory::FourCorner => "四角号码反查：请输入 0–9 数字编码…",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_scheme::{CodeInputMode, CodeScheme};
    use yiime_dictionary::{CodeTable, Dictionary};

    fn engine_with_code(tsv: &str) -> Engine {
        let dict = Dictionary::parse("一\tyi\t5000\n中\tzhong\t4000\n人\tren\t3000\n").unwrap();
        let mut engine = Engine::new(dict);
        let mut scheme = CodeScheme::new("custom25", CodeTable::parse(tsv).unwrap());
        scheme.input_mode = CodeInputMode::DingSet;
        scheme.ding_rule.major_keys = "abcdfghjklmnpqstvwxz".into();
        scheme.ding_rule.minor_keys = "eruio".into();
        scheme.ding_rule.pattern = "AUB*".into();
        scheme.ding_rule.forbid_minor_start = true;
        engine.set_code_scheme(Some(scheme));
        engine.set_phonetic(false);
        engine
    }

    #[test]
    fn active_prefixes_respects_master_and_sub_toggles() {
        let cfg = ReverseSettings::default();
        // WCL.4: 默认仅留统一总入口 ` 与临时音码 z。
        assert_eq!(cfg.active_prefixes(), vec!["`", "z"]);
        let off = ReverseSettings {
            enabled: false,
            ..cfg.clone()
        };
        assert!(off.active_prefixes().is_empty());
        let custom = ReverseSettings {
            stroke_prefix: "`b".to_owned(),
            standalone_pinyin_prefix: "`y".to_owned(),
            ..cfg
        };
        assert_eq!(custom.active_prefixes(), vec!["`", "`b", "`y", "z"]);
    }

    #[test]
    fn idle_lowercase_y_and_uppercase_y_route_without_conflict() {
        let mut engine = engine_with_code("中\tkh\t100\n人\trr\t100\n");
        engine.set_reverse_settings(ReverseSettings {
            standalone_pinyin_prefix: "y".to_owned(),
            ..ReverseSettings::default()
        });
        assert!(engine.reverse_starts_with_key('y'));
        assert!(engine.is_idle_single_reverse_key('y'));
        assert!(!engine.standard_yima_passes_key('y'));
        assert_eq!(
            engine.custom_reverse_route("yyi"),
            Some((ReverseCategory::StandalonePinyin, "yi"))
        );

        // 大写 Y 在纯音码 / 双拼下也不冲突
        engine.set_phonetic(true);
        engine.set_reverse_settings(ReverseSettings {
            standalone_pinyin_prefix: "Y".to_owned(),
            ..ReverseSettings::default()
        });
        assert!(engine.reverse_starts_with_key('Y'));
        assert_eq!(
            engine.custom_reverse_route("Yyi"),
            Some((ReverseCategory::StandalonePinyin, "yi"))
        );
    }

    #[test]
    fn thirty_key_backtick_lookahead_switches_to_reverse_on_y() {
        let mut engine = engine_with_code("一\t`\t100\n中\t`a\t100\n");
        engine.set_reverse_settings(ReverseSettings {
            stroke_prefix: "`b".to_owned(),
            shape_prefix: "`x".to_owned(),
            standalone_pinyin_prefix: "`y".to_owned(),
            ..ReverseSettings::default()
        });
        engine.push('`');
        assert!(engine.reverse_lookahead_switches('y'));
        assert!(engine.reverse_lookahead_switches('b'));
        assert!(engine.reverse_lookahead_switches('x'));
        // `a 已在码表中存在，不强行切反查
        assert!(!engine.reverse_lookahead_switches('a'));
    }

    #[test]
    fn runv_guide_preserves_english_word_rust() {
        let items = super::super::slash_symbols::query_runv("Rust").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "Rust");
    }

    #[test]
    fn standalone_pinyin_reverse_decodes_configured_shuangpin_scheme() {
        let dict = Dictionary::parse("一\tyi\t5000\n中\tzhong\t4000\n").unwrap();
        let mut engine = Engine::new(dict);
        engine.set_reverse_settings(ReverseSettings {
            pinyin_scheme: "xiaohe".to_owned(),
            ..ReverseSettings::default()
        });
        let mut buf = String::new();
        // 小鹤双拼 `vs` -> `zhong`
        assert_eq!(engine.decode_reverse_pinyin("vs", &mut buf), "zhong");
    }
}
