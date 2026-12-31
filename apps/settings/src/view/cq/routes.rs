//! `WCA.6` / `WCB.3`: 澄青 `10 组 × 60 子视图` 路由目录真源（对齐 `YiIME-澄青-全模块预览.html`）。
//!
//! 每条路由映射到真实 `PageId`（不引入假页面或模拟数据），供侧栏、面包屑与全局搜索直达复用。

use crate::page_id::PageId;

/// 澄青 HTML 60 视图路由元数据。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CqRoute {
    pub index: u8,
    pub group: &'static str,
    pub title: &'static str,
    pub page: PageId,
    pub illustration: &'static str,
}

/// 10 大分组 × 60 视图完整路由表（与 `config/pages/01–60.json` 顺序一致）。
#[allow(dead_code)]
pub const CQ_ROUTES: &[CqRoute] = &[
    CqRoute {
        index: 1,
        group: "输入",
        title: "音码主方案",
        page: PageId::Input,
        illustration: "candidate",
    },
    CqRoute {
        index: 2,
        group: "输入",
        title: "双拼键位",
        page: PageId::Input,
        illustration: "keyboard",
    },
    CqRoute {
        index: 3,
        group: "输入",
        title: "模糊音与纠错",
        page: PageId::Input,
        illustration: "scheme",
    },
    CqRoute {
        index: 4,
        group: "输入",
        title: "定长形码",
        page: PageId::Input,
        illustration: "scheme",
    },
    CqRoute {
        index: 5,
        group: "输入",
        title: "顶功方案",
        page: PageId::Input,
        illustration: "keyboard",
    },
    CqRoute {
        index: 6,
        group: "输入",
        title: "顶功预设模板",
        page: PageId::Input,
        illustration: "scheme",
    },
    CqRoute {
        index: 7,
        group: "输入",
        title: "形码辅码",
        page: PageId::Input,
        illustration: "candidate",
    },
    CqRoute {
        index: 8,
        group: "输入",
        title: "反查引导总控",
        page: PageId::Input,
        illustration: "keyboard",
    },
    CqRoute {
        index: 9,
        group: "输入",
        title: "管理方案 · 类型与标签",
        page: PageId::Input,
        illustration: "scheme",
    },
    CqRoute {
        index: 10,
        group: "输入",
        title: "音形混输",
        page: PageId::Input,
        illustration: "scheme",
    },
    CqRoute {
        index: 11,
        group: "输入",
        title: "方案切换检查",
        page: PageId::Input,
        illustration: "health",
    },
    CqRoute {
        index: 12,
        group: "候选",
        title: "候选数量与排序",
        page: PageId::Candidates,
        illustration: "candidate",
    },
    CqRoute {
        index: 13,
        group: "候选",
        title: "简码与用户词优先级",
        page: PageId::Candidates,
        illustration: "candidate",
    },
    CqRoute {
        index: 14,
        group: "候选",
        title: "译文与音标显示",
        page: PageId::Candidates,
        illustration: "candidate",
    },
    CqRoute {
        index: 15,
        group: "候选",
        title: "表情与颜文字",
        page: PageId::Candidates,
        illustration: "candidate",
    },
    CqRoute {
        index: 16,
        group: "候选",
        title: "标点配对规则",
        page: PageId::Candidates,
        illustration: "keyboard",
    },
    CqRoute {
        index: 17,
        group: "候选",
        title: "英文混输",
        page: PageId::Candidates,
        illustration: "candidate",
    },
    CqRoute {
        index: 18,
        group: "外观",
        title: "设置窗口玻璃态",
        page: PageId::Appearance,
        illustration: "material",
    },
    CqRoute {
        index: 19,
        group: "外观",
        title: "候选主题",
        page: PageId::Appearance,
        illustration: "material",
    },
    CqRoute {
        index: 20,
        group: "外观",
        title: "布局与展开",
        page: PageId::Appearance,
        illustration: "candidate",
    },
    CqRoute {
        index: 21,
        group: "外观",
        title: "字体与材质",
        page: PageId::Appearance,
        illustration: "material",
    },
    CqRoute {
        index: 22,
        group: "外观",
        title: "主题配色微调",
        page: PageId::Appearance,
        illustration: "material",
    },
    CqRoute {
        index: 23,
        group: "外观",
        title: "主题工坊",
        page: PageId::Appearance,
        illustration: "material",
    },
    CqRoute {
        index: 24,
        group: "快捷键",
        title: "中英切换键",
        page: PageId::Shortcuts,
        illustration: "keyboard",
    },
    CqRoute {
        index: 25,
        group: "快捷键",
        title: "翻页与选词",
        page: PageId::Shortcuts,
        illustration: "keyboard",
    },
    CqRoute {
        index: 26,
        group: "快捷键",
        title: "方案轮切与闪切",
        page: PageId::Shortcuts,
        illustration: "keyboard",
    },
    CqRoute {
        index: 27,
        group: "快捷键",
        title: "方案直达快捷键",
        page: PageId::Shortcuts,
        illustration: "keyboard",
    },
    CqRoute {
        index: 28,
        group: "快捷键",
        title: "简繁/标点/状态条",
        page: PageId::Shortcuts,
        illustration: "keyboard",
    },
    CqRoute {
        index: 29,
        group: "快捷键",
        title: "冲突诊断",
        page: PageId::Shortcuts,
        illustration: "health",
    },
    CqRoute {
        index: 30,
        group: "词库",
        title: "全局个人词库",
        page: PageId::Dictionaries,
        illustration: "health",
    },
    CqRoute {
        index: 31,
        group: "词库",
        title: "方案词库健康账单",
        page: PageId::Dictionaries,
        illustration: "health",
    },
    CqRoute {
        index: 32,
        group: "词库",
        title: "通用与扩展词库",
        page: PageId::Dictionaries,
        illustration: "health",
    },
    CqRoute {
        index: 33,
        group: "词库",
        title: "反查与辅助码表",
        page: PageId::Dictionaries,
        illustration: "health",
    },
    CqRoute {
        index: 34,
        group: "词库",
        title: "译文词典下载",
        page: PageId::Dictionaries,
        illustration: "health",
    },
    CqRoute {
        index: 35,
        group: "词库",
        title: "导入与导出",
        page: PageId::Dictionaries,
        illustration: "health",
    },
    CqRoute {
        index: 36,
        group: "短语",
        title: "自定义短语",
        page: PageId::Phrases,
        illustration: "candidate",
    },
    CqRoute {
        index: 37,
        group: "短语",
        title: "分号符号表",
        page: PageId::Phrases,
        illustration: "candidate",
    },
    CqRoute {
        index: 38,
        group: "短语",
        title: "方案简码",
        page: PageId::Phrases,
        illustration: "scheme",
    },
    CqRoute {
        index: 39,
        group: "短语",
        title: "符号面板分类",
        page: PageId::Phrases,
        illustration: "candidate",
    },
    CqRoute {
        index: 40,
        group: "短语",
        title: "屏蔽词表",
        page: PageId::Phrases,
        illustration: "health",
    },
    CqRoute {
        index: 41,
        group: "语言",
        title: "鼠标旁切换提示",
        page: PageId::Language,
        illustration: "scheme",
    },
    CqRoute {
        index: 42,
        group: "语言",
        title: "多语言轮换队列",
        page: PageId::Language,
        illustration: "scheme",
    },
    CqRoute {
        index: 43,
        group: "语言",
        title: "简繁输出字形",
        page: PageId::Language,
        illustration: "candidate",
    },
    CqRoute {
        index: 44,
        group: "语言",
        title: "界面语言",
        page: PageId::Language,
        illustration: "material",
    },
    CqRoute {
        index: 45,
        group: "语言",
        title: "外语学习",
        page: PageId::Vocabulary,
        illustration: "health",
    },
    CqRoute {
        index: 46,
        group: "模型",
        title: "章句静态模型",
        page: PageId::Model,
        illustration: "health",
    },
    CqRoute {
        index: 47,
        group: "模型",
        title: "知意神经模型",
        page: PageId::Model,
        illustration: "health",
    },
    CqRoute {
        index: 48,
        group: "模型",
        title: "重排触发与延时",
        page: PageId::Model,
        illustration: "health",
    },
    CqRoute {
        index: 49,
        group: "模型",
        title: "设备与性能预算",
        page: PageId::Model,
        illustration: "health",
    },
    CqRoute {
        index: 50,
        group: "模型",
        title: "云端联想与翻译",
        page: PageId::Cloud,
        illustration: "health",
    },
    CqRoute {
        index: 51,
        group: "模型",
        title: "外部 AI 插件",
        page: PageId::Cloud,
        illustration: "health",
    },
    CqRoute {
        index: 52,
        group: "高级",
        title: "状态栏与托盘",
        page: PageId::Advanced,
        illustration: "scheme",
    },
    CqRoute {
        index: 53,
        group: "高级",
        title: "应用记忆与排除",
        page: PageId::Advanced,
        illustration: "health",
    },
    CqRoute {
        index: 54,
        group: "高级",
        title: "剪贴板历史",
        page: PageId::Advanced,
        illustration: "health",
    },
    CqRoute {
        index: 55,
        group: "高级",
        title: "备份与 WebDAV",
        page: PageId::Advanced,
        illustration: "health",
    },
    CqRoute {
        index: 56,
        group: "高级",
        title: "日志与诊断",
        page: PageId::Advanced,
        illustration: "health",
    },
    CqRoute {
        index: 57,
        group: "高级",
        title: "实验功能",
        page: PageId::Experimental,
        illustration: "health",
    },
    CqRoute {
        index: 58,
        group: "全局",
        title: "全局搜索直达",
        page: PageId::Input,
        illustration: "keyboard",
    },
    CqRoute {
        index: 59,
        group: "全局",
        title: "确认与回滚弹层",
        page: PageId::Advanced,
        illustration: "health",
    },
    CqRoute {
        index: 60,
        group: "关于",
        title: "版本与更新检查",
        page: PageId::About,
        illustration: "material",
    },
];

#[allow(dead_code)]
pub fn routes_for_page(page: PageId) -> impl Iterator<Item = &'static CqRoute> {
    CQ_ROUTES.iter().filter(move |r| r.page == page)
}

/// 稳定语义功能路由条目（合一自原 `route_registry.rs`，单一真源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticRoute {
    pub id: &'static str,
    pub group: &'static str,
    pub page: PageId,
}

pub const SEMANTIC_ROUTES: &[SemanticRoute] = &[
    SemanticRoute {
        id: "scheme.switch",
        group: "core_input",
        page: PageId::Input,
    },
    SemanticRoute {
        id: "scheme.manage",
        group: "core_input",
        page: PageId::Input,
    },
    SemanticRoute {
        id: "scheme.mixed",
        group: "core_input",
        page: PageId::Input,
    },
    SemanticRoute {
        id: "scheme.health",
        group: "core_input",
        page: PageId::Input,
    },
    SemanticRoute {
        id: "candidates.display",
        group: "candidates",
        page: PageId::Candidates,
    },
    SemanticRoute {
        id: "candidates.density",
        group: "candidates",
        page: PageId::Appearance,
    },
    SemanticRoute {
        id: "language.punctuation",
        group: "language",
        page: PageId::Language,
    },
    SemanticRoute {
        id: "shortcuts.conflicts",
        group: "shortcuts",
        page: PageId::Shortcuts,
    },
    SemanticRoute {
        id: "lexicon.center",
        group: "lexicon",
        page: PageId::Dictionaries,
    },
    SemanticRoute {
        id: "phrases.symbols",
        group: "lexicon",
        page: PageId::Phrases,
    },
    SemanticRoute {
        id: "appearance.window",
        group: "appearance",
        page: PageId::Appearance,
    },
    SemanticRoute {
        id: "appearance.themes",
        group: "appearance",
        page: PageId::Appearance,
    },
    SemanticRoute {
        id: "appearance.layout",
        group: "appearance",
        page: PageId::Appearance,
    },
    SemanticRoute {
        id: "appearance.studio",
        group: "appearance",
        page: PageId::Appearance,
    },
    SemanticRoute {
        id: "ai.models",
        group: "system",
        page: PageId::Model,
    },
    SemanticRoute {
        id: "ai.cloud",
        group: "system",
        page: PageId::Cloud,
    },
    SemanticRoute {
        id: "system.experimental",
        group: "system",
        page: PageId::Experimental,
    },
    SemanticRoute {
        id: "system.advanced",
        group: "system",
        page: PageId::Advanced,
    },
    SemanticRoute {
        id: "system.about",
        group: "system",
        page: PageId::About,
    },
];

/// 按稳定语义键查找所属逻辑页面。
#[allow(dead_code)]
pub fn resolve_semantic_route(id: &str) -> Option<PageId> {
    SEMANTIC_ROUTES.iter().find(|r| r.id == id).map(|r| r.page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_routes_have_unique_ids_and_resolve_pages() {
        let mut seen = std::collections::HashSet::new();
        for route in SEMANTIC_ROUTES {
            assert!(seen.insert(route.id), "duplicate route id: {}", route.id);
            assert_eq!(resolve_semantic_route(route.id), Some(route.page));
        }
        assert_eq!(resolve_semantic_route("nonexistent.route"), None);
    }
}
