//! `Wave BW` 配置热加载同步（从 `reload/mod.rs` 抽离以保持基线行数）。

use yiime_core::{AutocorrectFlags, ContextRecommendConfig, Engine, SentenceWindowConfig};
use yiime_platform::WaveBwConfig;

pub(super) fn apply_wave_bw(engine: &mut Engine, cfg: &WaveBwConfig) {
    engine.set_sentence_window_config(SentenceWindowConfig {
        unfinished_gap: cfg.unfinished_sentence_gap,
        long_input_syllables: cfg.long_input_syllables,
        shown_sentences: cfg.shown_sentences,
    });
    engine.set_context_recommend_config(ContextRecommendConfig {
        rank: cfg.context_rank,
        compose: cfg.context_compose,
        predict: cfg.context_predict,
        rank_position: cfg.context_rank_position,
    });
    engine.set_autocorrect_flags(AutocorrectFlags {
        deletion: cfg.autocorrect_deletion,
        insertion: cfg.autocorrect_insertion,
    });
    engine.set_direct_aux_first(cfg.direct_aux_first);
    engine.set_mispronunciation_tolerance(cfg.mispronunciation_tolerance);
    engine.set_commit_sentence_on_switch(cfg.commit_sentence_on_switch);
    engine.set_input_graph_decoder_enabled(cfg.input_graph_decoder);
    engine.set_trellis_aux_lock_enabled(cfg.trellis_aux_lock);
    engine.set_step_trace_enabled(cfg.step_trace);
}
