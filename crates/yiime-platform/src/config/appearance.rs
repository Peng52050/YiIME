use crate::i18n::tr;
pub use yiime_ipc::Appearance;

pub fn appearance_label(appearance: Appearance) -> &'static str {
    tr(appearance.label_key())
}
