//! `Wave BW` 净室增量特性聚合模块（青简 `v0.4.2` / 知意 `v1.9.4` / 水杉 `v0.16.0`）：
//! - `WBW.1`：长句首屏防拥挤排版（`SentenceWindowConfig`）
//! - `WBW.2`：「上文推荐」三开关独立解耦 + 推荐位次可选（`ContextRecommendConfig`）
//! - `WBW.3`：全拼纠错拆分（`AutocorrectFlags`）+ 大写开头英文词自动置顶原文
//! - `WBW.4`：屏蔽词 `blocked-words.tsv` 读写与 ASCII 英文精确整词拦截
//! - `WBW.7`：常见错音容错映射与正音标注（默认上屏仅保留词本身）
//! - `WBW.8`：数字后量词提权与 V 模式 `^`/`%`/`￥` 金额大写辅助

use crate::{Candidate, CandidateKind, Engine, correction::Edit};

pub const BLOCKED_WORDS_TSV: &str = "blocked-words.tsv";
pub const DEFAULT_UNFINISHED_SENTENCE_GAP: f64 = 1.5;
pub const DEFAULT_LONG_INPUT_SYLLABLES: usize = 4;
pub const DEFAULT_SHOWN_SENTENCES: usize = 2;

/// `WBW.1`：长句首屏防拥挤参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SentenceWindowConfig {
    /// 末音节未打完时，第 2 条整句与第 1 条整句的最大允许分差。
    pub unfinished_gap: f64,
    /// ≥ 多少音节视为长句（设为 `0` 关闭限流）。
    pub long_input_syllables: usize,
    /// 长句首屏最多展示多少条整句。
    pub shown_sentences: usize,
}

impl Default for SentenceWindowConfig {
    fn default() -> Self {
        Self {
            unfinished_gap: DEFAULT_UNFINISHED_SENTENCE_GAP,
            long_input_syllables: DEFAULT_LONG_INPUT_SYLLABLES,
            shown_sentences: DEFAULT_SHOWN_SENTENCES,
        }
    }
}

/// `WBW.2`：「上文推荐」三开关独立与推荐位次配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextRecommendConfig {
    /// 按上文选词（候选重排）。
    pub rank: bool,
    /// 按上文组长句（生成整句）。
    pub compose: bool,
    /// 打完一个词后显示联想。
    pub predict: bool,
    /// 模型推荐词放置位次（`1` 或 `2`）。
    pub rank_position: usize,
}

impl Default for ContextRecommendConfig {
    fn default() -> Self {
        Self {
            rank: true,
            compose: true,
            predict: true,
            rank_position: 1,
        }
    }
}

impl ContextRecommendConfig {
    pub fn clamped_position(self) -> usize {
        if self.rank_position >= 2 { 2 } else { 1 }
    }
}

/// `WBW.3`：全拼纠错细粒度独立开关。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutocorrectFlags {
    /// 漏键纠错（`Edit::Insert` 补回漏按的字母）。
    pub deletion: bool,
    /// 多键误触纠错（`Edit::Delete` 删掉多按的字母）。
    pub insertion: bool,
}

impl Default for AutocorrectFlags {
    fn default() -> Self {
        Self {
            deletion: true,
            insertion: true,
        }
    }
}

impl AutocorrectFlags {
    pub fn allows(self, edit: &Edit) -> bool {
        match edit {
            Edit::Insert { .. } => self.deletion,
            Edit::Delete { .. } => self.insertion,
            _ => true,
        }
    }
}

/// `Engine` 内聚的 `Wave BW` 与 `Trellis` 轻量运行时状态包（单字段挂载，零膨胀）。
#[derive(Debug, Clone)]
pub(in crate::engine) struct WaveBwState {
    pub sentence_window: SentenceWindowConfig,
    pub context_recommend: ContextRecommendConfig,
    pub autocorrect: AutocorrectFlags,
    pub direct_aux_first: bool,
    pub mispronunciation_tolerance: bool,
    pub commit_sentence_on_switch: bool,
    /// 当前生效每页候选数（供长句首屏限流使用，默认 `9`）。
    pub page_size: usize,
    /// `WBW.5`：句中单个词原地修改光标（`Some(word_idx)` 表示正标记某词段）。
    pub sentence_word_cursor: Option<usize>,
    /// `Trellis Stage 3`：直接辅码独立字位锁定表（由 `[wave_bw] trellis_aux_lock` 实验开关控制）。
    pub aux_lock: super::aux_lock::AuxLockState,
    /// `Trellis Stage 4`：词库排序策略兼容开关（`L01–L03` 默认全 `false`）。
    pub lexicon_rank_policy: super::lexicon_role::LexiconRankPolicy,
    /// `Trellis` 实验开关（默认全 `false`，可一键回退旧版）。
    pub input_graph_decoder: bool,
    pub trellis_aux_lock: bool,
    /// `Trellis StepTrace`：可选 7 站脱敏耗时追踪开关（关闭时零分配）。
    pub step_trace_enabled: bool,
    /// `WCL.1`：4 槽可调权威排序（默认 `T1 ≥ T2 ≥ CustomPhrase ≥ TtlPin`）。
    pub top_rank_order: [super::ranking_policy::TopRankLayer; 4],
    pub shuangpin_display_mode: super::query::ShuangpinDisplayMode,
    pub last_step_trace: std::cell::RefCell<Option<super::step_trace::PipelineStepTrace>>,
}

impl WaveBwState {
    /// 组句清空/重置时同步回收瞬态光标与辅码字位锁（`CA-01`）。
    pub(in crate::engine) fn clear_transient(&mut self) {
        self.sentence_word_cursor = None;
        self.aux_lock.clear();
    }
}

impl Default for WaveBwState {
    fn default() -> Self {
        Self {
            sentence_window: SentenceWindowConfig::default(),
            context_recommend: ContextRecommendConfig::default(),
            autocorrect: AutocorrectFlags::default(),
            direct_aux_first: false,
            mispronunciation_tolerance: false,
            commit_sentence_on_switch: false,
            page_size: 9,
            sentence_word_cursor: None,
            aux_lock: super::aux_lock::AuxLockState::default(),
            lexicon_rank_policy: super::lexicon_role::LexiconRankPolicy::default(),
            input_graph_decoder: true,
            trellis_aux_lock: false,
            step_trace_enabled: false,
            top_rank_order: super::ranking_policy::DEFAULT_TOP_RANK_ORDER,
            shuangpin_display_mode: super::query::ShuangpinDisplayMode::Expanded,
            last_step_trace: std::cell::RefCell::new(None),
        }
    }
}

/// `WBW.1`：将首屏超出限额的整句移至第 2 页开头（保留全部整句不丢弃）。
pub fn apply_sentence_window(
    items: &mut Vec<Candidate>,
    page_size: usize,
    unfinished: bool,
    syllables_count: usize,
    second_score_gap: Option<f64>,
    cfg: SentenceWindowConfig,
) {
    if cfg.long_input_syllables == 0 || page_size == 0 || items.len() <= 1 {
        return;
    }
    let page_limit = if unfinished {
        let keep_second = second_score_gap.is_some_and(|gap| gap <= cfg.unfinished_gap);
        if keep_second { 2 } else { 1 }
    } else if syllables_count >= cfg.long_input_syllables {
        cfg.shown_sentences.max(1)
    } else {
        return;
    };
    let sent_count = items
        .iter()
        .take(page_size)
        .filter(|c| matches!(c.kind, CandidateKind::Sentence | CandidateKind::Generated))
        .count();
    if sent_count <= page_limit {
        return;
    }
    let mut kept_sentences = 0usize;
    let mut page1 = Vec::with_capacity(items.len());
    let mut overflow = Vec::new();
    for cand in items.drain(..) {
        let is_sentence = matches!(
            cand.kind,
            CandidateKind::Sentence | CandidateKind::Generated
        );
        if is_sentence && page1.len() < page_size {
            if kept_sentences < page_limit {
                kept_sentences += 1;
                page1.push(cand);
            } else {
                overflow.push(cand);
            }
        } else {
            page1.push(cand);
        }
    }
    if overflow.is_empty() {
        *items = page1;
        return;
    }
    let insert_at = page_size.min(page1.len());
    let tail = page1.split_off(insert_at);
    page1.extend(overflow);
    page1.extend(tail);
    *items = page1;
}

/// `WBW.2`：当推荐位次设为 `2` 时，保持原第 1 槽位（码表/词库首选）不动，将模型赢家放到第 2 槽位。
pub fn apply_rank_position_order(ordered: &mut [usize], rank_position: usize) {
    if rank_position >= 2
        && ordered.len() >= 2
        && ordered[0] != 0
        && let Some(orig_pos) = ordered.iter().position(|&idx| idx == 0)
    {
        ordered.remove_at_zero_swap(orig_pos);
    }
}

trait SliceSwapInsert {
    fn remove_at_zero_swap(&mut self, orig_pos: usize);
}

impl SliceSwapInsert for [usize] {
    fn remove_at_zero_swap(&mut self, orig_pos: usize) {
        let winner = self[0];
        let orig = self[orig_pos];
        self[0] = orig;
        self[orig_pos] = winner;
        // 尽量把模型赢家紧贴放在索引 1。
        if orig_pos != 1 {
            self.swap(1, orig_pos);
        }
    }
}

/// `WBW.3`：判断原始输入是否为大写字母开头的英文词（如 `New` / `Rust`），若是则将原文置顶。
pub fn is_leading_capital_english(raw: &str) -> bool {
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_uppercase()
        && bytes.any(|b| b.is_ascii_lowercase())
        && raw.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn promote_leading_capital_word(items: &mut Vec<Candidate>, raw: &str) -> bool {
    if !is_leading_capital_english(raw) {
        return false;
    }
    if let Some(pos) = items.iter().position(|c| c.text == raw) {
        if pos == 0 {
            return true;
        }
        let cand = items.remove(pos);
        items.insert(0, cand);
        return true;
    }
    items.insert(
        0,
        Candidate {
            text: raw.to_owned(),
            kind: CandidateKind::English,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
        },
    );
    true
}

/// `WBW.4`：屏蔽词匹配——纯 ASCII 英文词按大小写不敏感整词精确拦截（`"ai"` 不误伤 `"main"`），
/// 非 ASCII 词维持中文子串拦截语义（兼容既有中文单字/多字词测试）。
pub fn is_candidate_blocked(blocked: &[String], candidate_text: &str) -> bool {
    blocked.iter().any(|word| {
        if word.is_ascii() {
            candidate_text.eq_ignore_ascii_case(word)
        } else {
            candidate_text.contains(word.as_str())
        }
    })
}

/// `WBW.4`：解析 `blocked-words.tsv`（忽略空行与 `#` 注释，首列为屏蔽词，保序去重）。
pub fn parse_blocked_words_tsv(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let word = trimmed.split('\t').next().unwrap_or(trimmed).trim();
        if !word.is_empty() && !out.iter().any(|w: &String| w == word) {
            out.push(word.to_owned());
        }
    }
    out
}

pub fn format_blocked_words_tsv(words: &[String]) -> String {
    let mut out = String::from("# YiIME blocked words (word\\toptional-note)\n");
    for word in words {
        let w = word.trim();
        if !w.is_empty() {
            out.push_str(w);
            out.push('\n');
        }
    }
    out
}

/// `WBW.7`：内置高频常见错音映射表（`误读拼音`, `正词`, `标准读音`）；上屏仅写正词。
const COMMON_MISPRONUNCIATIONS: &[(&str, &str, &str)] = &[
    ("tengman", "藤蔓", "wàn"),
    ("guilie", "龟裂", "jūn"),
    ("cuzao", "粗糙", "cāo"),
    ("paoxiao", "咆哮", "xiào"),
    ("juni", "拘泥", "nì"),
    ("zhashe", "咋舌", "zé"),
    ("chongchuang", "重创", "chuāng"),
    ("xuebo", "血泊", "pō"),
    ("fenbi", "分泌", "mì"),
    ("quezuo", "确凿", "záo"),
    ("shuifu", "说服", "shuō"),
    ("youshuo", "游说", "shuì"),
    ("fupi", "复辟", "bì"),
    ("jiaose", "角色", "jué"),
    ("aiban", "呆板", "dāi"),
    ("shunxi", "吮吸", "shǔn"),
    ("piaohan", "剽悍", "piāo"),
    ("jieju", "拮据", "jū"),
];

pub fn lookup_mispronunciation(pinyin_key: &str) -> Vec<(&'static str, &'static str)> {
    COMMON_MISPRONUNCIATIONS
        .iter()
        .filter(|(mis, _, _)| *mis == pinyin_key)
        .map(|(_, word, reading)| (*word, *reading))
        .collect()
}

pub fn insert_mispronunciation_candidates(items: &mut Vec<Candidate>, key: &str) {
    for (word, reading) in lookup_mispronunciation(key) {
        if items.iter().any(|c| c.text == word) {
            continue;
        }
        items.push(Candidate {
            text: word.to_owned(),
            kind: CandidateKind::Chinese,
            syllables: Vec::new(),
            reading: Some(reading.to_owned()),
            translation: None,
            aux_code: None,
        });
    }
}

pub fn promote_aux_matched_first(items: &mut Vec<Candidate>) {
    let mut matched = Vec::new();
    let mut rest = Vec::new();
    for item in items.drain(..) {
        if item.kind == CandidateKind::Chinese
            && item.aux_code.as_deref().is_some_and(|s| !s.is_empty())
        {
            matched.push(item);
        } else {
            rest.push(item);
        }
    }
    matched.extend(rest);
    *items = matched;
}

/// `WBW.8`：V 模式轻量扩展计算（支持 `^` 乘方、`%` 取余、`￥` 开头金额大写）。
pub fn eval_v_mode_extra(expr: &str) -> Option<String> {
    if let Some(amount) = expr.strip_prefix('￥').or_else(|| expr.strip_prefix('¥')) {
        let val: f64 = amount.trim().parse().ok()?;
        return Some(format_rmb_upper(val));
    }
    if let Some((a, b)) = expr.split_once('^') {
        let base: f64 = a.trim().parse().ok()?;
        let exp: f64 = b.trim().parse().ok()?;
        let res = base.powf(exp);
        if res.is_finite() {
            return Some(trim_float(res));
        }
    }
    if let Some((a, b)) = expr.split_once('%') {
        let left: f64 = a.trim().parse().ok()?;
        let right: f64 = b.trim().parse().ok()?;
        if right != 0.0 {
            let res = left % right;
            if res.is_finite() {
                return Some(trim_float(res));
            }
        }
    }
    None
}

fn trim_float(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v:.6}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn format_rmb_upper(amount: f64) -> String {
    const DIGITS: [&str; 10] = ["零", "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"];
    const UNITS: [&str; 4] = ["", "拾", "佰", "仟"];
    if !amount.is_finite() || amount < 0.0 || amount >= 1e12 {
        return String::new();
    }
    let cents = (amount * 100.0).round() as u64;
    let yuan = cents / 100;
    let jiao = (cents % 100) / 10;
    let fen = cents % 10;
    let mut out = String::new();
    if yuan == 0 {
        out.push_str("零元");
    } else {
        let mut num = yuan;
        let mut pos = 0usize;
        let mut zero_pending = false;
        let mut parts = Vec::new();
        while num > 0 {
            let d = (num % 10) as usize;
            let u = pos % 4;
            if pos == 4 {
                parts.push("万");
            } else if pos == 8 {
                parts.push("亿");
            }
            if d == 0 {
                zero_pending = !parts.is_empty();
            } else {
                if zero_pending {
                    parts.push("零");
                    zero_pending = false;
                }
                parts.push(UNITS[u]);
                parts.push(DIGITS[d]);
            }
            num /= 10;
            pos += 1;
        }
        for p in parts.into_iter().rev() {
            out.push_str(p);
        }
        out.push('元');
    }
    if jiao == 0 && fen == 0 {
        out.push('整');
    } else {
        if jiao > 0 {
            out.push_str(DIGITS[jiao as usize]);
            out.push('角');
        }
        if fen > 0 {
            out.push_str(DIGITS[fen as usize]);
            out.push('分');
        }
    }
    out
}

/// `WBW.8`：英文候选上屏后紧跟中文标点自动转为半角英文标点。
pub fn map_english_auto_punct(ch: char) -> char {
    match ch {
        '，' => ',',
        '。' => '.',
        '；' => ';',
        '：' => ':',
        '？' => '?',
        '！' => '!',
        other => other,
    }
}

/// `WBW.8`：语音流式预编辑 2 分钟倒计时剩余秒数。
pub const VOICE_STREAMING_MAX_SECS: u64 = 120;
pub fn voice_streaming_remaining_secs(elapsed_secs: u64) -> u64 {
    VOICE_STREAMING_MAX_SECS.saturating_sub(elapsed_secs)
}

/// `WBW.8`：数字后常见量词判定。
pub fn is_common_classifier(text: &str) -> bool {
    matches!(
        text,
        "个" | "只"
            | "条"
            | "张"
            | "件"
            | "台"
            | "本"
            | "套"
            | "次"
            | "遍"
            | "天"
            | "年"
            | "月"
            | "日"
            | "时"
            | "分"
            | "秒"
            | "元"
            | "块"
            | "米"
            | "厘米"
            | "公里"
            | "克"
            | "千克"
            | "斤"
            | "升"
            | "毫升"
            | "页"
            | "行"
            | "列"
            | "字"
            | "句"
            | "人"
            | "位"
    )
}

pub fn boost_classifiers_after_digit(items: &mut Vec<Candidate>, prev_char: Option<char>) {
    if !prev_char.is_some_and(|c| c.is_ascii_digit()) {
        return;
    }
    let mut head = Vec::new();
    let mut rest = Vec::new();
    for item in items.drain(..) {
        if is_common_classifier(&item.text) {
            head.push(item);
        } else {
            rest.push(item);
        }
    }
    head.extend(rest);
    *items = head;
}

impl Engine {
    pub fn set_sentence_window_config(&mut self, cfg: SentenceWindowConfig) {
        self.wave_bw.sentence_window = cfg;
        self.invalidate_choice_snapshot();
    }

    pub fn set_page_size(&mut self, size: usize) {
        let clamped = size.max(1);
        if self.wave_bw.page_size != clamped {
            self.wave_bw.page_size = clamped;
            self.invalidate_choice_snapshot();
        }
    }

    pub fn page_size(&self) -> usize {
        self.wave_bw.page_size.max(1)
    }

    pub fn set_context_recommend_config(&mut self, cfg: ContextRecommendConfig) {
        self.wave_bw.context_recommend = cfg;
        self.invalidate_choice_snapshot();
    }

    pub fn context_recommend_config(&self) -> ContextRecommendConfig {
        self.wave_bw.context_recommend
    }

    pub fn set_autocorrect_flags(&mut self, flags: AutocorrectFlags) {
        self.wave_bw.autocorrect = flags;
        self.invalidate_choice_snapshot();
    }

    pub fn set_direct_aux_first(&mut self, first: bool) {
        self.wave_bw.direct_aux_first = first;
        self.invalidate_choice_snapshot();
    }

    pub fn set_mispronunciation_tolerance(&mut self, enabled: bool) {
        self.wave_bw.mispronunciation_tolerance = enabled;
        self.invalidate_choice_snapshot();
    }
    pub fn set_commit_sentence_on_switch(&mut self, enabled: bool) {
        self.wave_bw.commit_sentence_on_switch = enabled;
    }

    pub fn set_top_rank_order(&mut self, order: [super::ranking_policy::TopRankLayer; 4]) {
        if self.wave_bw.top_rank_order != order {
            self.wave_bw.top_rank_order = order;
            self.invalidate_choice_snapshot();
        }
    }
    pub fn top_rank_order(&self) -> [super::ranking_policy::TopRankLayer; 4] {
        self.wave_bw.top_rank_order
    }
    pub fn set_shuangpin_display_mode(&mut self, mode: super::query::ShuangpinDisplayMode) {
        if self.wave_bw.shuangpin_display_mode != mode {
            self.wave_bw.shuangpin_display_mode = mode;
            self.invalidate_choice_snapshot();
        }
    }
    pub fn shuangpin_display_mode(&self) -> super::query::ShuangpinDisplayMode {
        self.wave_bw.shuangpin_display_mode
    }
    pub fn commit_sentence_on_switch(&self) -> bool {
        self.wave_bw.commit_sentence_on_switch
    }

    /// `WBW.5`：句中单个词原地修改光标控制（`↑` 标词 → `←`/`→` 定位 → `↓` 展开更换）。
    pub fn enter_sentence_word_edit(&mut self, word_count: usize) -> Option<usize> {
        if word_count == 0 {
            return None;
        }
        let idx = self
            .wave_bw
            .sentence_word_cursor
            .unwrap_or(0)
            .min(word_count - 1);
        self.wave_bw.sentence_word_cursor = Some(idx);
        Some(idx)
    }

    pub fn move_sentence_word_cursor(&mut self, delta: isize, word_count: usize) -> Option<usize> {
        if word_count == 0 {
            self.wave_bw.sentence_word_cursor = None;
            return None;
        }
        let cur = self.wave_bw.sentence_word_cursor? as isize;
        let next = (cur + delta).clamp(0, word_count.saturating_sub(1) as isize) as usize;
        self.wave_bw.sentence_word_cursor = Some(next);
        Some(next)
    }

    pub fn clear_sentence_word_cursor(&mut self) {
        self.wave_bw.sentence_word_cursor = None;
    }

    pub fn sentence_word_cursor(&self) -> Option<usize> {
        self.wave_bw.sentence_word_cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(text: &str, kind: CandidateKind) -> Candidate {
        Candidate {
            text: text.to_owned(),
            kind,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
        }
    }

    #[test]
    fn wbw1_sentence_window_limits_page1_and_moves_overflow_to_page2() {
        let mut items = vec![
            cand("整句一", CandidateKind::Sentence),
            cand("整句二", CandidateKind::Sentence),
            cand("整句三", CandidateKind::Sentence),
            cand("词一", CandidateKind::Chinese),
            cand("词二", CandidateKind::Chinese),
        ];
        // 未完成音节且分差大于阈值：第 1 页仅留 1 条整句，整句二/三移至第 2 页开头
        apply_sentence_window(
            &mut items,
            3,
            true,
            4,
            Some(3.0),
            SentenceWindowConfig::default(),
        );
        let texts: Vec<&str> = items.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["整句一", "词一", "词二", "整句二", "整句三"]);
    }

    #[test]
    fn wbw2_rank_position_two_preserves_slot_zero() {
        let mut order = vec![2, 0, 1];
        apply_rank_position_order(&mut order, 2);
        assert_eq!(order[0], 0);
        assert_eq!(order[1], 2);
    }

    #[test]
    fn wbw3_leading_capital_word_promotes_exact_raw() {
        let mut items = vec![
            cand("牛", CandidateKind::Chinese),
            cand("New", CandidateKind::English),
        ];
        assert!(promote_leading_capital_word(&mut items, "New"));
        assert_eq!(items[0].text, "New");
        assert_eq!(items[1].text, "牛");
    }

    #[test]
    fn wbw4_blocked_ascii_matches_exact_word_and_tsv_roundtrips() {
        let blocked = parse_blocked_words_tsv("# comment\nai\t术语\n方案\nai\n");
        assert_eq!(blocked, vec!["ai", "方案"]);
        assert!(is_candidate_blocked(&blocked, "AI"));
        assert!(is_candidate_blocked(&blocked, "ai"));
        assert!(!is_candidate_blocked(&blocked, "main"));
        assert!(!is_candidate_blocked(&blocked, "email"));
        assert!(is_candidate_blocked(&blocked, "方案"));
        let formatted = format_blocked_words_tsv(&blocked);
        assert_eq!(parse_blocked_words_tsv(&formatted), blocked);
    }

    #[test]
    fn wbw7_mispronunciation_adds_word_with_standard_reading() {
        let mut items = Vec::new();
        insert_mispronunciation_candidates(&mut items, "tengman");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "藤蔓");
        assert_eq!(items[0].reading.as_deref(), Some("wàn"));
    }

    #[test]
    fn wbw8_v_mode_extra_and_classifier_boost() {
        assert_eq!(eval_v_mode_extra("2^10").as_deref(), Some("1024"));
        assert_eq!(eval_v_mode_extra("10%3").as_deref(), Some("1"));
        assert_eq!(
            eval_v_mode_extra("￥102.5").as_deref(),
            Some("壹佰零贰元伍角")
        );

        let mut items = vec![
            cand("哥", CandidateKind::Chinese),
            cand("个", CandidateKind::Chinese),
        ];
        boost_classifiers_after_digit(&mut items, Some('3'));
        assert_eq!(items[0].text, "个");
        assert_eq!(map_english_auto_punct('，'), ',');
        assert_eq!(map_english_auto_punct('。'), '.');
        assert_eq!(map_english_auto_punct('？'), '?');
        assert_eq!(voice_streaming_remaining_secs(35), 85);
        assert_eq!(voice_streaming_remaining_secs(999), 0);
    }

    #[test]
    fn wbw4_blocked_words_tsv_disk_roundtrip() {
        let dir = std::env::temp_dir().join(format!("yiime_bw_blocked_{}", std::process::id()));
        let path = dir.join(BLOCKED_WORDS_TSV);
        let mut engine = Engine::new(yiime_dictionary::Dictionary::parse("").unwrap());
        engine.add_blocked_word("AI");
        engine.add_blocked_word("违禁词");
        engine.save_blocked_words_tsv(&path).unwrap();
        let mut engine2 = Engine::new(yiime_dictionary::Dictionary::parse("").unwrap());
        assert_eq!(engine2.load_blocked_words_tsv(&path).unwrap(), 2);
        assert_eq!(
            engine2.blocked_words(),
            &["AI".to_owned(), "违禁词".to_owned()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wbw5_sentence_word_cursor_transitions() {
        let dict = yiime_dictionary::Dictionary::parse("").unwrap();
        let mut engine = Engine::new(dict);
        assert_eq!(engine.sentence_word_cursor(), None);
        assert_eq!(engine.enter_sentence_word_edit(0), None);
        assert_eq!(engine.enter_sentence_word_edit(3), Some(0));
        assert_eq!(engine.move_sentence_word_cursor(1, 3), Some(1));
        assert_eq!(engine.move_sentence_word_cursor(99, 3), Some(2));
        assert_eq!(engine.move_sentence_word_cursor(-5, 3), Some(0));
        engine.clear_sentence_word_cursor();
        assert_eq!(engine.sentence_word_cursor(), None);
    }

    #[test]
    fn wbw6_direct_aux_first_promotes_aux_candidates() {
        let mut plain = cand("词一", CandidateKind::Chinese);
        plain.aux_code = None;
        let mut with_aux = cand("词二", CandidateKind::Chinese);
        with_aux.aux_code = Some("ab".to_owned());
        let mut items = vec![plain, with_aux];
        promote_aux_matched_first(&mut items);
        assert_eq!(items[0].text, "词二");
        assert_eq!(items[1].text, "词一");
    }

    #[test]
    fn wbw8_shift_capital_english_keeps_candidates_non_empty() {
        let mut items = vec![cand("牛", CandidateKind::Chinese)];
        assert!(promote_leading_capital_word(&mut items, "New"));
        assert!(!items.is_empty());
        assert_eq!(items[0].text, "New");
        assert_eq!(items[1].text, "牛");
    }

    #[test]
    fn wbw8_temp_pinyin_traditional_conversion_preserves_traditional() {
        use crate::{Traditional, TraditionalVariant};
        let conv = Traditional::new(TraditionalVariant::Taiwan);
        assert!(conv.is_on());
        let out = conv.convert_remember("中文输入法");
        assert_eq!(out, "中文輸入法");
        assert!(!out.contains('输'));
    }
}
