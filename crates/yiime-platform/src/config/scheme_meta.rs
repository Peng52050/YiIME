//! 自定义方案类型与标签元数据（`[scheme_meta.<id>]`，对齐 `04/05` 类型与标签工作台）
//! 及 `ShapePrimary` 三档对称混输策略（`WBX.7`）。

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// `ShapePrimary` 三档对称形音混输模式（`WBX.7`）。
/// 与 `yiime_core::ShapeMixTier` 对齐，额外保留 `Auto` 供配置层按方案默认推导。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeMixTier {
    /// 自动按当前形码方案特征推导。
    #[default]
    Auto,
    /// 显式关闭形主音辅混输。
    Off,
    /// 五笔免引导直混。
    #[serde(alias = "wubi_direct")]
    Wubi,
    /// 逸码 / 奕码顶功保真双通道混输。
    #[serde(alias = "ding_dual_channel")]
    YimaDing,
    /// 共生过渡直混。
    CoEvolving,
}

impl ShapeMixTier {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Off,
        Self::Wubi,
        Self::YimaDing,
        Self::CoEvolving,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Off => "off",
            Self::Wubi => "wubi",
            Self::YimaDing => "yima_ding",
            Self::CoEvolving => "co_evolving",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Self::Off,
            "wubi" | "wubi_direct" => Self::Wubi,
            "yima_ding" | "ding_dual_channel" | "ding" => Self::YimaDing,
            "co_evolving" | "coevolving" => Self::CoEvolving,
            _ => Self::Auto,
        }
    }

    /// 转换为内核 [`yiime_core::ShapeMixTier`]；`Auto` 返回 `None` 由调用方按方案特征推导。
    pub const fn to_core(self) -> Option<yiime_core::ShapeMixTier> {
        match self {
            Self::Auto => None,
            Self::Off => Some(yiime_core::ShapeMixTier::Off),
            Self::Wubi => Some(yiime_core::ShapeMixTier::Wubi),
            Self::YimaDing => Some(yiime_core::ShapeMixTier::YimaDing),
            Self::CoEvolving => Some(yiime_core::ShapeMixTier::CoEvolving),
        }
    }
}

/// 用户指定的方案分类覆盖（`04/05` 右栏「方案类型」）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemeTypeOverride {
    /// 自动识别（缺省）。
    #[default]
    Auto,
    Phonetic,
    Shape,
    Mixed,
    Aux,
}

impl SchemeTypeOverride {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Phonetic,
        Self::Shape,
        Self::Mixed,
        Self::Aux,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Phonetic => "phonetic",
            Self::Shape => "shape",
            Self::Mixed => "mixed",
            Self::Aux => "aux",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "phonetic" => Self::Phonetic,
            "shape" => Self::Shape,
            "mixed" => Self::Mixed,
            "aux" => Self::Aux,
            _ => Self::Auto,
        }
    }

    /// 是否已显式选定 4 类目录之一（非 `Auto`）。
    pub const fn is_explicit(self) -> bool {
        !matches!(self, Self::Auto)
    }

    /// 根据方案标签智能推断既有 4 类逻辑目录（优先级：`混输 > 辅码 > 形码 > 音码`）。
    /// 仅作为自动建议/逻辑归类依据，绝不移动磁盘目录，也不覆盖用户手动选定的分类。
    pub fn infer_from_tags(tags: &[String]) -> Option<Self> {
        let has_any = |kws: &[&str]| {
            tags.iter().any(|t| {
                let norm = t.trim().to_ascii_lowercase();
                !norm.is_empty() && kws.iter().any(|kw| norm.contains(kw))
            })
        };
        if has_any(&["混输", "音形", "mixed", "hybrid"]) {
            Some(Self::Mixed)
        } else if has_any(&["辅码", "辅助码", "直辅", "aux", "reverse", "反查"]) {
            Some(Self::Aux)
        } else if has_any(&[
            "形码",
            "五笔",
            "逸码",
            "奕码",
            "仓颉",
            "郑码",
            "虎码",
            "顶功",
            "定长",
            "三定",
            "四二顶",
            "shape",
            "wubi",
            "yima",
            "fixed3",
            "ding",
        ]) {
            Some(Self::Shape)
        } else if has_any(&[
            "音码",
            "拼音",
            "全拼",
            "双拼",
            "注音",
            "简拼",
            "phonetic",
            "pinyin",
            "shuangpin",
            "zhuyin",
        ]) {
            Some(Self::Phonetic)
        } else {
            None
        }
    }
}

/// 用户对单个方案的展示与准入元数据（`[scheme_meta.<id>]`）。
/// 不修改底层编码与顶功规则，仅控制搜索、分组、切换提示与准入门禁。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchemeUserMeta {
    pub type_override: SchemeTypeOverride,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub personal_tags: Vec<String>,
    #[serde(default = "default_true")]
    pub show_type_on_switch: bool,
    /// `待确认` 阻断标志：自动识别不可靠的自定义方案默认阻断进入轮切环，待用户确认后解除。
    #[serde(default)]
    pub needs_confirm: bool,
}

impl Default for SchemeUserMeta {
    fn default() -> Self {
        Self {
            type_override: SchemeTypeOverride::Auto,
            display_label: String::new(),
            personal_tags: Vec::new(),
            show_type_on_switch: true,
            needs_confirm: false,
        }
    }
}

impl SchemeUserMeta {
    pub fn is_default(&self) -> bool {
        self.type_override == SchemeTypeOverride::Auto
            && self.display_label.trim().is_empty()
            && self.personal_tags.is_empty()
            && self.show_type_on_switch
            && !self.needs_confirm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_mix_tier_and_scheme_user_meta_roundtrip() {
        for tier in ShapeMixTier::ALL {
            assert_eq!(ShapeMixTier::from_key(tier.key()), tier);
        }
        assert_eq!(ShapeMixTier::from_key("wubi_direct"), ShapeMixTier::Wubi);
        assert_eq!(
            ShapeMixTier::from_key("ding_dual_channel"),
            ShapeMixTier::YimaDing
        );
        assert_eq!(ShapeMixTier::from_key("unknown"), ShapeMixTier::Auto);

        let meta = SchemeUserMeta {
            type_override: SchemeTypeOverride::Shape,
            display_label: "形·42顶".into(),
            personal_tags: vec!["主力".into(), "顶功".into()],
            show_type_on_switch: true,
            needs_confirm: true,
        };
        let s = toml::to_string(&meta).unwrap();
        let parsed: SchemeUserMeta = toml::from_str(&s).unwrap();
        assert_eq!(parsed, meta);

        // 方案 1：标签智能推断既有 4 类逻辑目录（混输 > 辅码 > 形码 > 音码；纯自由标签返回 None）
        assert_eq!(
            SchemeTypeOverride::infer_from_tags(&["音形混输".into()]),
            Some(SchemeTypeOverride::Mixed)
        );
        assert_eq!(
            SchemeTypeOverride::infer_from_tags(&["辅助码".into(), "办公".into()]),
            Some(SchemeTypeOverride::Aux)
        );
        assert_eq!(
            SchemeTypeOverride::infer_from_tags(&["五笔".into(), "主力".into()]),
            Some(SchemeTypeOverride::Shape)
        );
        assert_eq!(
            SchemeTypeOverride::infer_from_tags(&["双拼".into()]),
            Some(SchemeTypeOverride::Phonetic)
        );
        assert_eq!(
            SchemeTypeOverride::infer_from_tags(&["办公".into(), "自用".into()]),
            None
        );
    }
}
