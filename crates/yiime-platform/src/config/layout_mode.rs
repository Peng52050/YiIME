use crate::i18n::tr;
pub use yiime_ipc::{LayoutMode, PanelDensity};

pub fn layout_mode_label(layout: LayoutMode) -> &'static str {
    tr(layout.label_key())
}
