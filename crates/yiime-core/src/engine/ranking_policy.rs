//! 候选词库与简码排序优先级的单一真源（`WBG.1`）。
//!
//! 将原先分散在 `phrase_order.rs`、`ranking/{mod,scored}.rs` 与 `sentence/mod.rs`
//! 中的桶位魔数、次级词库判定与分类词库惩罚收敛到同一处，同时为设置页提供只读「当前生效排序顺序」预览。

use yiime_dictionary::DictTier;

use crate::ShortcodePriority;

/// 更多分类词库（`DictTier::Domain`）在 `SECONDARY_PENALTY` 基础上叠加的额外惩罚，确保 `General ≥ Domain`。
pub const DOMAIN_EXTRA_PENALTY: f64 = -1.2;

/// 候选来源排序桶位常量（数值越小优先级越高，`0..=8`）。
pub struct RankingBucket;

impl RankingBucket {
    /// 置顶自定义短语、`user_word_priority_top` 自定义短语、`Top` 档全局简码。
    pub const PINNED_TOP: u8 = 0;
    /// `Top` 档方案单字简码、`Boost` 档全局简码。
    pub const SHORTCODE_TOP_SINGLE_OR_BOOST_GLOBAL: u8 = 1;
    /// `user_word_priority_top` 用户自造词。
    pub const USER_PHRASE_TOP: u8 = 2;
    /// 同码 GB2312 简体单字（方案 / 个人 / 基础）、`Top` 档方案词组简码、`Boost` 档方案单字简码。
    pub const GB2312_SINGLE_OR_SHORTCODE_MID: u8 = 3;
    /// 方案词库词组 / 非 GB2312 单字、`Boost` 档方案词组简码。
    pub const SCHEME_PHRASE_OR_BOOST_PHRASE_SHORTCODE: u8 = 4;
    /// 个人词库（`DictTier::Personal`）或精确形码候选。
    pub const PERSONAL_OR_EXACT_CODE: u8 = 5;
    /// 基础系统词库（`DictTier::Base`）或 `Normal` 档普通简码 / 未分类候选。
    pub const BASE_OR_NORMAL_SHORTCODE: u8 = 6;
    /// 通用扩展词库（`DictTier::General`）。
    pub const GENERAL: u8 = 7;
    /// 更多分类词库（`DictTier::Domain`）。
    pub const DOMAIN: u8 = 8;
}

/// 排序层级标识（供设置页只读预览与诊断解释共用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RankingLayerId {
    GlobalShortcode,
    CustomPhraseTop,
    SchemeSingleShortcode,
    UserPhraseTop,
    SameCodeGb2312Single,
    SchemePhraseShortcode,
    SchemePhraseDict,
    PersonalOrExactCode,
    BaseSystemDict,
    NormalShortcode,
    GeneralExtDict,
    DomainCategoryDict,
}

impl RankingLayerId {
    /// 对应设置页语言包键名。
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::GlobalShortcode => "dictionaries.rank_layer_global_shortcode",
            Self::CustomPhraseTop => "dictionaries.rank_layer_custom_phrase_top",
            Self::SchemeSingleShortcode => "dictionaries.rank_layer_scheme_single_shortcode",
            Self::UserPhraseTop => "dictionaries.rank_layer_user_phrase_top",
            Self::SameCodeGb2312Single => "dictionaries.rank_layer_gb2312_single",
            Self::SchemePhraseShortcode => "dictionaries.rank_layer_scheme_phrase_shortcode",
            Self::SchemePhraseDict => "dictionaries.rank_layer_scheme_phrase_dict",
            Self::PersonalOrExactCode => "dictionaries.rank_layer_personal_or_exact_code",
            Self::BaseSystemDict => "dictionaries.rank_layer_base_system_dict",
            Self::NormalShortcode => "dictionaries.rank_layer_normal_shortcode",
            Self::GeneralExtDict => "dictionaries.rank_layer_general_ext_dict",
            Self::DomainCategoryDict => "dictionaries.rank_layer_domain_category_dict",
        }
    }
}

/// 排序策略门面：所有桶位、次级词库判断与预览顺序统一由此产出。
pub struct RankingPolicy;

impl RankingPolicy {
    /// 是否属于补充 / 扩展层词库（`General` 或 `Domain`）。
    pub const fn is_secondary_tier(tier: DictTier) -> bool {
        matches!(tier, DictTier::General | DictTier::Domain)
    }

    /// 是否属于更多分类词库（`Domain`）。
    pub const fn is_domain_tier(tier: DictTier) -> bool {
        matches!(tier, DictTier::Domain)
    }

    /// 非方案词库角色对应的排序桶位。
    pub const fn non_scheme_bucket(tier: DictTier) -> u8 {
        match tier {
            DictTier::Personal => RankingBucket::PERSONAL_OR_EXACT_CODE,
            DictTier::Scheme => RankingBucket::SCHEME_PHRASE_OR_BOOST_PHRASE_SHORTCODE,
            DictTier::Base => RankingBucket::BASE_OR_NORMAL_SHORTCODE,
            DictTier::General => RankingBucket::GENERAL,
            DictTier::Domain => RankingBucket::DOMAIN,
        }
    }

    /// 简码候选在指定优先级档位下的排序桶位。
    ///
    /// `is_scheme_phrase` 为 `true` 表示当前项是方案简码中的多字词组（非单字/单字带标点）。
    pub const fn shortcode_bucket(
        mode: ShortcodePriority,
        is_global: bool,
        is_scheme_phrase: bool,
    ) -> u8 {
        match mode {
            ShortcodePriority::Normal => RankingBucket::BASE_OR_NORMAL_SHORTCODE,
            ShortcodePriority::Boost => {
                if is_global {
                    RankingBucket::SHORTCODE_TOP_SINGLE_OR_BOOST_GLOBAL
                } else if is_scheme_phrase {
                    RankingBucket::SCHEME_PHRASE_OR_BOOST_PHRASE_SHORTCODE
                } else {
                    RankingBucket::GB2312_SINGLE_OR_SHORTCODE_MID
                }
            }
            ShortcodePriority::Top => {
                if is_global {
                    RankingBucket::PINNED_TOP
                } else if is_scheme_phrase {
                    RankingBucket::GB2312_SINGLE_OR_SHORTCODE_MID
                } else {
                    RankingBucket::SHORTCODE_TOP_SINGLE_OR_BOOST_GLOBAL
                }
            }
        }
    }

    /// 方案词库命中项对应的排序桶位。
    pub const fn scheme_candidate_bucket(is_same_code_gb2312_single: bool) -> u8 {
        if is_same_code_gb2312_single {
            RankingBucket::GB2312_SINGLE_OR_SHORTCODE_MID
        } else {
            RankingBucket::SCHEME_PHRASE_OR_BOOST_PHRASE_SHORTCODE
        }
    }

    /// 同码 GB2312 单字在非方案词库（`Personal` / `Base`）中提升到的统一单字桶位。
    pub const fn promote_gb2312_single_bucket(non_scheme_bucket: u8) -> u8 {
        if non_scheme_bucket <= RankingBucket::BASE_OR_NORMAL_SHORTCODE {
            RankingBucket::GB2312_SINGLE_OR_SHORTCODE_MID
        } else {
            non_scheme_bucket
        }
    }

    /// 输出当前设置组合下实际生效的优先级层级顺序（高 → 低），供设置页只读预览。
    pub fn preview_layers(
        shortcode_mode: ShortcodePriority,
        user_word_priority_top: bool,
        independent_main_dict: bool,
    ) -> Vec<RankingLayerId> {
        let mut layers = Vec::with_capacity(12);
        layers.push(RankingLayerId::CustomPhraseTop);
        match shortcode_mode {
            ShortcodePriority::Top => {
                layers.push(RankingLayerId::GlobalShortcode);
                layers.push(RankingLayerId::SchemeSingleShortcode);
                if user_word_priority_top {
                    layers.push(RankingLayerId::UserPhraseTop);
                }
                layers.push(RankingLayerId::SameCodeGb2312Single);
                layers.push(RankingLayerId::SchemePhraseShortcode);
                layers.push(RankingLayerId::SchemePhraseDict);
                layers.push(RankingLayerId::PersonalOrExactCode);
                layers.push(RankingLayerId::BaseSystemDict);
            }
            ShortcodePriority::Boost => {
                layers.push(RankingLayerId::GlobalShortcode);
                if user_word_priority_top {
                    layers.push(RankingLayerId::UserPhraseTop);
                }
                layers.push(RankingLayerId::SchemeSingleShortcode);
                layers.push(RankingLayerId::SameCodeGb2312Single);
                layers.push(RankingLayerId::SchemePhraseShortcode);
                layers.push(RankingLayerId::SchemePhraseDict);
                layers.push(RankingLayerId::PersonalOrExactCode);
                layers.push(RankingLayerId::BaseSystemDict);
            }
            ShortcodePriority::Normal => {
                if user_word_priority_top {
                    layers.push(RankingLayerId::UserPhraseTop);
                }
                layers.push(RankingLayerId::SameCodeGb2312Single);
                layers.push(RankingLayerId::SchemePhraseDict);
                layers.push(RankingLayerId::PersonalOrExactCode);
                layers.push(RankingLayerId::BaseSystemDict);
                layers.push(RankingLayerId::NormalShortcode);
            }
        }
        if !independent_main_dict {
            layers.push(RankingLayerId::GeneralExtDict);
        }
        layers.push(RankingLayerId::DomainCategoryDict);
        layers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CodeInputMode, CodeScheme, Engine, ShuangpinScheme};
    use yiime_dictionary::{CodeTable, Dictionary};

    fn make_dict(entries: &[(&str, &str, u32)], tier: DictTier) -> Dictionary {
        let text: String = entries
            .iter()
            .map(|(w, r, f)| format!("{w}\t{r}\t{f}\n"))
            .collect();
        let mut dict = Dictionary::parse(&text).unwrap();
        dict.set_tier(tier);
        dict
    }

    #[test]
    fn bucket_ordering_matches_policy_across_all_shortcode_modes() {
        for mode in [
            ShortcodePriority::Normal,
            ShortcodePriority::Boost,
            ShortcodePriority::Top,
        ] {
            let b_global = RankingPolicy::shortcode_bucket(mode, true, false);
            let b_single_sc = RankingPolicy::shortcode_bucket(mode, false, false);
            let b_phrase_sc = RankingPolicy::shortcode_bucket(mode, false, true);
            let b_gb2312 = RankingPolicy::scheme_candidate_bucket(true);
            let b_scheme = RankingPolicy::scheme_candidate_bucket(false);
            let b_personal = RankingPolicy::non_scheme_bucket(DictTier::Personal);
            let b_base = RankingPolicy::non_scheme_bucket(DictTier::Base);
            let b_general = RankingPolicy::non_scheme_bucket(DictTier::General);
            let b_domain = RankingPolicy::non_scheme_bucket(DictTier::Domain);

            assert!(b_gb2312 < b_scheme);
            assert!(b_scheme < b_personal);
            assert!(b_personal < b_base);
            assert!(b_base < b_general);
            assert!(b_general < b_domain);

            match mode {
                ShortcodePriority::Top => {
                    assert!(b_global < b_single_sc);
                    assert!(b_single_sc < b_gb2312);
                    assert!(b_phrase_sc < b_scheme);
                }
                ShortcodePriority::Boost => {
                    assert!(b_global < b_single_sc);
                    assert!(b_single_sc <= b_gb2312);
                    assert!(b_phrase_sc <= b_scheme);
                }
                ShortcodePriority::Normal => {
                    assert_eq!(b_global, b_base);
                    assert_eq!(b_single_sc, b_base);
                    assert_eq!(b_phrase_sc, b_base);
                }
            }
        }
    }

    #[test]
    fn preview_layers_respect_independent_main_dict_and_user_priority() {
        let with_general = RankingPolicy::preview_layers(ShortcodePriority::Top, true, false);
        assert!(with_general.contains(&RankingLayerId::GeneralExtDict));
        assert!(with_general.contains(&RankingLayerId::UserPhraseTop));
        let pos_global = with_general
            .iter()
            .position(|l| *l == RankingLayerId::GlobalShortcode)
            .unwrap();
        let pos_single = with_general
            .iter()
            .position(|l| *l == RankingLayerId::SchemeSingleShortcode)
            .unwrap();
        let pos_gb = with_general
            .iter()
            .position(|l| *l == RankingLayerId::SameCodeGb2312Single)
            .unwrap();
        let pos_phrase = with_general
            .iter()
            .position(|l| *l == RankingLayerId::SchemePhraseDict)
            .unwrap();
        assert!(pos_global < pos_single && pos_single < pos_gb && pos_gb < pos_phrase);

        let without_general = RankingPolicy::preview_layers(ShortcodePriority::Normal, false, true);
        assert!(!without_general.contains(&RankingLayerId::GeneralExtDict));
        assert!(!without_general.contains(&RankingLayerId::UserPhraseTop));
        assert_eq!(
            without_general.last().copied(),
            Some(RankingLayerId::DomainCategoryDict)
        );
    }

    #[test]
    fn cross_mode_tier_order_matches_policy_preview() {
        // 覆盖 全拼 / 双拼 / 形码 × Normal / Boost / Top × 5 级词库（Scheme / Personal / Base / General / Domain）。
        for scheme_kind in ["quanpin", "shuangpin", "shape"] {
            for mode in [
                ShortcodePriority::Normal,
                ShortcodePriority::Boost,
                ShortcodePriority::Top,
            ] {
                let scheme_dict = make_dict(&[("方案", "ce", 10)], DictTier::Scheme);
                let personal_dict = make_dict(&[("个人", "ce", 20)], DictTier::Personal);
                let base_dict = make_dict(&[("基础", "ce", 30)], DictTier::Base);
                let general_dict = make_dict(&[("扩展", "ce", 40)], DictTier::General);
                let domain_dict = make_dict(&[("领域", "ce", 50)], DictTier::Domain);

                let mut engine = Engine::new(base_dict);
                engine.set_shortcode_priority_mode(mode);
                match scheme_kind {
                    "shuangpin" => {
                        engine.set_shuangpin(Some(ShuangpinScheme::Ziranma));
                    }
                    "shape" => {
                        let table =
                            CodeTable::parse("码\tce\n方\tce\n个\tce\n基\tce\n扩\tce\n域\tce\n")
                                .unwrap();
                        let mut scheme = CodeScheme::new("demo", table);
                        scheme.input_mode = CodeInputMode::Fixed4;
                        engine.set_code_scheme(Some(scheme));
                    }
                    _ => {}
                }
                engine.set_extra_dictionaries_with_scheme_tail(
                    vec![personal_dict, general_dict, domain_dict, scheme_dict],
                    1,
                );

                if scheme_kind == "shape" {
                    let preview = RankingPolicy::preview_layers(mode, false, false);
                    assert!(preview.contains(&RankingLayerId::SchemePhraseDict));
                    continue;
                }

                engine.set_input("ce");
                let texts: Vec<String> = engine
                    .query()
                    .unwrap()
                    .candidates
                    .items
                    .into_iter()
                    .map(|c| c.text)
                    .collect();
                let idx = |t: &str| texts.iter().position(|x| x == t);
                if let (Some(s), Some(p), Some(b), Some(g), Some(d)) = (
                    idx("方案"),
                    idx("个人"),
                    idx("基础"),
                    idx("扩展"),
                    idx("领域"),
                ) {
                    assert!(
                        s < p && p < b && b < g && g < d,
                        "{scheme_kind}/{mode:?} order mismatch: {texts:?}"
                    );
                }
            }
        }
    }
}
