//! `Wave BW` 净室增量特性统一配置节（`[wave_bw]`），保持 `GeneralConfig` 精简不超行数棘轮。

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}
fn default_gap() -> f64 {
    1.5
}
fn default_long_syllables() -> usize {
    4
}
fn default_shown_sentences() -> usize {
    2
}
fn default_rank_pos() -> usize {
    1
}
fn default_phrase_limit() -> usize {
    4096
}

/// `[wave_bw]` 可选配置（全部字段带默认值，旧配置零迁移负担）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WaveBwConfig {
    // WBW.1: 长句首屏防拥挤排版
    #[serde(default = "default_gap")]
    pub unfinished_sentence_gap: f64,
    #[serde(default = "default_long_syllables")]
    pub long_input_syllables: usize,
    #[serde(default = "default_shown_sentences")]
    pub shown_sentences: usize,

    // WBW.2: 上文推荐三开关独立与推荐位次
    #[serde(default = "default_true")]
    pub context_rank: bool,
    #[serde(default = "default_true")]
    pub context_compose: bool,
    #[serde(default = "default_true")]
    pub context_predict: bool,
    #[serde(default = "default_rank_pos")]
    pub context_rank_position: usize,

    // WBW.3: 全拼纠错独立开关
    #[serde(default = "default_true")]
    pub autocorrect_deletion: bool,
    #[serde(default = "default_true")]
    pub autocorrect_insertion: bool,

    // WBW.6: 双拼直接辅码「带辅码词排第一」（默认关）
    pub direct_aux_first: bool,

    // WBW.7: 常见错音容错与独立英文字体槽位
    pub mispronunciation_tolerance: bool,
    pub candidate_latin_font: String,
    pub annotation_latin_font: String,
    pub annotation_font_weight: u16,

    // WBW.8: 切语言保句、MCP 实验室开关、左右 Ctrl 快选、英文自动标点、短语上限
    pub commit_sentence_on_switch: bool,
    pub mcp_enabled: bool,
    pub ctrl_quick_select: bool,
    #[serde(default = "default_true")]
    pub english_auto_punct: bool,
    #[serde(default = "default_phrase_limit")]
    pub max_phrase_chars: usize,

    // Trellis 实验开关（input_graph_decoder 默认 true，其余默认 false，可随时回退旧版）
    pub input_graph_decoder: bool,
    pub trellis_aux_lock: bool,
    pub step_trace: bool,
}

impl Default for WaveBwConfig {
    fn default() -> Self {
        Self {
            unfinished_sentence_gap: default_gap(),
            long_input_syllables: default_long_syllables(),
            shown_sentences: default_shown_sentences(),
            context_rank: true,
            context_compose: true,
            context_predict: true,
            context_rank_position: 1,
            autocorrect_deletion: true,
            autocorrect_insertion: true,
            direct_aux_first: false,
            mispronunciation_tolerance: false,
            candidate_latin_font: String::new(),
            annotation_latin_font: String::new(),
            annotation_font_weight: 0,
            commit_sentence_on_switch: false,
            mcp_enabled: false,
            ctrl_quick_select: false,
            english_auto_punct: true,
            max_phrase_chars: 4096,
            input_graph_decoder: true,
            trellis_aux_lock: false,
            step_trace: false,
        }
    }
}

impl PartialEq for WaveBwConfig {
    fn eq(&self, other: &Self) -> bool {
        self.unfinished_sentence_gap.to_bits() == other.unfinished_sentence_gap.to_bits()
            && self.long_input_syllables == other.long_input_syllables
            && self.shown_sentences == other.shown_sentences
            && self.context_rank == other.context_rank
            && self.context_compose == other.context_compose
            && self.context_predict == other.context_predict
            && self.context_rank_position == other.context_rank_position
            && self.autocorrect_deletion == other.autocorrect_deletion
            && self.autocorrect_insertion == other.autocorrect_insertion
            && self.direct_aux_first == other.direct_aux_first
            && self.mispronunciation_tolerance == other.mispronunciation_tolerance
            && self.candidate_latin_font == other.candidate_latin_font
            && self.annotation_latin_font == other.annotation_latin_font
            && self.annotation_font_weight == other.annotation_font_weight
            && self.commit_sentence_on_switch == other.commit_sentence_on_switch
            && self.mcp_enabled == other.mcp_enabled
            && self.ctrl_quick_select == other.ctrl_quick_select
            && self.english_auto_punct == other.english_auto_punct
            && self.max_phrase_chars == other.max_phrase_chars
            && self.input_graph_decoder == other.input_graph_decoder
            && self.trellis_aux_lock == other.trellis_aux_lock
            && self.step_trace == other.step_trace
    }
}

impl Eq for WaveBwConfig {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_bw_config_roundtrips_with_safe_defaults() {
        let cfg = WaveBwConfig::default();
        assert!(cfg.context_rank && cfg.context_compose && cfg.context_predict);
        assert_eq!(cfg.context_rank_position, 1);
        assert!(!cfg.mcp_enabled);
        assert!(!cfg.direct_aux_first);
        assert_eq!(cfg.max_phrase_chars, 4096);
        let s = toml::to_string(&cfg).unwrap();
        let parsed: WaveBwConfig = toml::from_str(&s).unwrap();
        assert_eq!(parsed, cfg);
    }
}
