//! 统一输入方案目录：供设置页、任务栏右键菜单与快捷键轮切（`Ctrl+Shift+H`）共用同一份真源。

use std::path::Path;

use crate::{Scheme, aux_schemes, code_schemes, shuangpin_schemes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeCatalogKind {
    /// 内置全拼、9 套内置双拼与大千注音。
    BuiltinPhonetic,
    /// 随包内置形码方案。
    BuiltinCode,
    /// 用户自定义或外部挂载形码方案。
    CustomCode,
    /// 用户自定义或外部挂载双拼方案。
    CustomShuangpin,
    /// 用户自定义或外部挂载 Rime 拼音/辅码方案。
    CustomAux,
}

impl SchemeCatalogKind {
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::BuiltinPhonetic => "内置拼音/双拼",
            Self::BuiltinCode => "内置形码",
            Self::CustomCode => "自定义形码",
            Self::CustomShuangpin => "自定义双拼",
            Self::CustomAux => "自定义辅码方案",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeCatalogItem {
    /// 统一标识：拼音/双拼/注音用 `scheme.key()`，形码统一加 `code:` 前缀。
    pub id: String,
    pub label: String,
    pub kind: SchemeCatalogKind,
    pub is_code: bool,
}

/// 构造统一方案目录：涵盖 `Scheme::ALL`（除 `Off`/`Custom`）、形码方案与自定义双拼方案。
pub fn build_scheme_catalog(
    local_root: Option<&Path>,
    ext_schemes_dir: Option<&Path>,
    bundled_schemes: Option<&Path>,
) -> Vec<SchemeCatalogItem> {
    let mut items = Vec::new();
    for scheme in Scheme::ALL {
        if matches!(scheme, Scheme::Off | Scheme::Custom) {
            continue;
        }
        items.push(SchemeCatalogItem {
            id: scheme.key().to_owned(),
            label: scheme.label().to_owned(),
            kind: SchemeCatalogKind::BuiltinPhonetic,
            is_code: false,
        });
    }
    for entry in code_schemes::list_in(local_root, ext_schemes_dir, bundled_schemes) {
        items.push(SchemeCatalogItem {
            id: format!("code:{}", entry.id),
            label: entry.label,
            kind: if entry.bundled {
                SchemeCatalogKind::BuiltinCode
            } else {
                SchemeCatalogKind::CustomCode
            },
            is_code: true,
        });
    }
    for entry in shuangpin_schemes::list_in(local_root, ext_schemes_dir, bundled_schemes) {
        if !items.iter().any(|item| item.id == entry.id) {
            items.push(SchemeCatalogItem {
                id: entry.id,
                label: entry.label,
                kind: SchemeCatalogKind::CustomShuangpin,
                is_code: false,
            });
        }
    }
    for entry in aux_schemes::list_in(local_root, ext_schemes_dir, bundled_schemes) {
        if !entry.bundled && !items.iter().any(|item| item.id == entry.id) {
            items.push(SchemeCatalogItem {
                id: entry.id,
                label: entry.label,
                kind: SchemeCatalogKind::CustomAux,
                is_code: false,
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_includes_pinyin_all_builtin_shuangpin_and_zhuyin() {
        let items = build_scheme_catalog(None, None, None);
        assert!(items.iter().any(|i| i.id == "pinyin" && !i.is_code));
        assert!(items.iter().any(|i| i.id == "xiaohe" && !i.is_code));
        assert!(items.iter().any(|i| i.id == "ziranma" && !i.is_code));
        assert!(items.iter().any(|i| i.id == "ziguang" && !i.is_code));
        assert!(items.iter().any(|i| i.id == "zhuyin" && !i.is_code));
        assert!(!items.iter().any(|i| i.id == "none" || i.id == "custom"));
        assert_eq!(items.len(), 11);
    }
}
