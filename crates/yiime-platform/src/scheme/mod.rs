//! 形码与双拼方案共用的部分：`scheme.toml` 的元信息，与壳手里「现在装着哪套方案」。

mod boot_guard;
mod catalog;
mod meta;
mod prepared;
mod priority;
mod slot;

pub use boot_guard::{
    BOOT_GUARD_FILE, BootGuardRecord, CrashRecord, LAST_CRASH_FILE, SchemeBootGuard,
};
pub use catalog::{SchemeCatalogItem, SchemeCatalogKind, build_scheme_catalog};
pub use meta::SchemeMeta;
pub use prepared::PreparedScheme;
pub use priority::{
    SourcePriorityTier, apply_active_scheme_overlays, apply_overlay_to_engine,
    resolve_source_priority,
};
pub use slot::SchemeSlot;

/// 快捷轮切的结果。失败时旧方案与当前输入保持不变。
pub fn scheme_switch_notice(label: Option<&str>) -> String {
    match label {
        Some(label) => crate::i18n::tr_args("scheme.switch_committed", &[("label", &label)]),
        None => crate::i18n::tr("scheme.switch_not_committed").to_owned(),
    }
}
