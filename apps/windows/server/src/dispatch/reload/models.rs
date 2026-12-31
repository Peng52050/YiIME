use super::{Config, Router, assembly};

impl Router {
    /// 按 `user/models > downloads/models > data/generated` 三级目录热重装静态语言模型与 Octagram。
    pub(super) fn reload_static_language_models(&mut self, config: &Config) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        let next_static_lm = if config.general.sentence_input {
            config.model.normalized_static_lm()
        } else {
            "off"
        };
        let next_octagram_dir = config.model.octagram_dir.trim();
        reload.applied_static_lm = next_static_lm.to_owned();
        reload.applied_octagram_dir = next_octagram_dir.to_owned();
        let user_models = reload.dirs.user.as_ref().map(|u| u.models());
        let dl_models = reload.dirs.downloads().map(|d| d.join("models"));
        let lm_files = user_models
            .as_deref()
            .and_then(assembly::LanguageModelFiles::find)
            .or_else(|| {
                dl_models
                    .as_deref()
                    .and_then(assembly::LanguageModelFiles::find)
            })
            .or_else(|| assembly::LanguageModelFiles::find(&reload.root.join("data/generated")));
        let oct_dir = assembly::resolve_octagram_dir(next_octagram_dir, user_models.as_deref());
        assembly::install_language_models(
            &mut self.engine,
            lm_files.as_ref(),
            next_static_lm,
            oct_dir.as_deref(),
            user_models.as_deref(),
        );
    }
}
