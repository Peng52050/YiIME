//! 侧栏的各页，顺序与名字见 docs/design/settings.md。

use crate::i18n::tr;
use crate::support::Feature;
use crate::view::icons::Glyph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageId {
    Input,
    Candidates,
    Language,
    Appearance,
    Shortcuts,
    Phrases,
    Dictionaries,
    Model,
    Cloud,
    Stats,
    Vocabulary,
    Advanced,
    Experimental,
    About,
}

impl PageId {
    pub const ALL: [Self; 14] = [
        Self::Input,
        Self::Candidates,
        Self::Language,
        Self::Appearance,
        Self::Shortcuts,
        Self::Phrases,
        Self::Dictionaries,
        Self::Model,
        Self::Cloud,
        Self::Stats,
        Self::Vocabulary,
        Self::Advanced,
        Self::Experimental,
        Self::About,
    ];

    /// 侧栏 4 分组视图（将低频与关联子页收拢为页内 TabBar，保留完整 `PageId` 枚举兼容搜索/帮助直达）。
    /// 标题字段存储 i18n 键名，渲染时经 `tr(title)` 本地化。
    pub const SIDEBAR_GROUPS: [(&'static str, &'static [Self]); 4] = [
        (
            "sidebar_groups.core",
            &[Self::Input, Self::Candidates, Self::Shortcuts],
        ),
        ("sidebar_groups.dicts", &[Self::Dictionaries, Self::Phrases]),
        ("sidebar_groups.appearance", &[Self::Appearance]),
        ("sidebar_groups.system", &[Self::Model, Self::Advanced]),
    ];

    /// 当前页所属的侧栏父入口（用于分组高亮）。
    pub const fn sidebar_owner(self) -> Self {
        match self {
            Self::Language => Self::Candidates,
            Self::Cloud | Self::Experimental => Self::Model,
            Self::Stats | Self::Vocabulary => Self::Advanced,
            other => other,
        }
    }

    /// 多合一页的页内分段 Tab 列表（单页返回空切片）。
    pub fn tab_group(self) -> &'static [Self] {
        match self {
            Self::Candidates | Self::Language => &[Self::Candidates, Self::Language],
            Self::Model | Self::Cloud | Self::Experimental => {
                &[Self::Model, Self::Cloud, Self::Experimental]
            }
            Self::Advanced | Self::Stats | Self::Vocabulary => {
                &[Self::Advanced, Self::Stats, Self::Vocabulary]
            }
            _ => &[],
        }
    }

    /// 侧栏显示的精简标题（合页入口使用聚合名称）。
    pub fn sidebar_label(self) -> &'static str {
        match self {
            Self::Candidates => tr("sidebar_groups.candidates_interaction"),
            Self::Dictionaries => tr("sidebar_groups.dict_center"),
            Self::Phrases => tr("sidebar_groups.phrases_symbols"),
            Self::Model => tr("sidebar_groups.ai_extensions"),
            Self::Advanced => tr("sidebar_groups.data_maintenance"),
            other => other.label(),
        }
    }

    /// 这个平台的侧栏有这一页（语言模型 / 剪贴板仅在对应平台显示）。
    pub fn shown(self) -> bool {
        match self {
            Self::Model => Feature::ExperimentalModels.here(),
            Self::Experimental => Feature::Clipboard.here(),
            _ => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Input => tr("page.input"),
            Self::Candidates => tr("page.candidates"),
            Self::Language => tr("page.language"),
            Self::Appearance => tr("page.appearance"),
            Self::Shortcuts => tr("page.shortcuts"),
            Self::Phrases => tr("page.phrases"),
            Self::Dictionaries => tr("page.dictionaries"),
            Self::Model => tr("page.model"),
            Self::Cloud => tr("page.cloud"),
            Self::Stats => tr("page.stats"),
            Self::Vocabulary => tr("page.vocabulary"),
            Self::Advanced => tr("page.advanced"),
            Self::Experimental => tr("page.experimental"),
            Self::About => tr("page.about"),
        }
    }

    pub fn glyph(self) -> Glyph {
        match self {
            Self::Input => Glyph::Keyboard,
            Self::Candidates => Glyph::Candidates,
            Self::Language => Glyph::Language,
            Self::Appearance => Glyph::Appearance,
            Self::Shortcuts => Glyph::Command,
            Self::Phrases => Glyph::Phrases,
            Self::Dictionaries => Glyph::Dictionary,
            Self::Model => Glyph::Experimental,
            Self::Cloud => Glyph::Cloud,
            Self::Stats => Glyph::Stats,
            Self::Vocabulary => Glyph::Vocabulary,
            Self::Advanced => Glyph::Advanced,
            Self::Experimental => Glyph::Advanced,
            Self::About => Glyph::About,
        }
    }
}
