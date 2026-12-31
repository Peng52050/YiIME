//! Engine：Core 对外唯一门面，平台层仅经此喂按键、取候选与上屏（默认空实现便于单测与 CLI）。

mod alignment;
mod annotation;
mod aux_code;
pub mod aux_lock;
mod backspace;
mod candidate_menu;
mod caret;
mod charset;
mod choice;
mod code_keys;
pub(crate) mod commit;
mod composing;
mod contacts;
mod correcting;
mod decoded;
mod dictionaries;
mod ding_42_selection;
mod extras;
mod follow_up;
mod gb2312;
mod gloss;
mod held;
mod input_log;
mod key_hint;
mod keymap;
pub mod lexicon_role;
pub mod step_trace;
pub use dictionaries::LexiconSlotSummary;
pub use keymap::{
    CompiledKeymap, KeyAction, KeyClassifyContext, KeyIntent, KeyLayer, KeyPhase, KeymapSpec,
    PunctCommitPolicy, is_explicit_ascii_token, is_explicit_ascii_token_for,
};
mod keys;
mod learning;
mod marked;
mod mode_keys;
mod pairing;
mod panel;
mod phrase_aux;
pub(crate) mod prediction;
mod privacy;
pub use privacy::InputPrivacy;
pub(crate) mod query;
pub use query::next_words::{NextWordCandidate, filter_next_words, to_half_width_mark};
pub use query::page_cache::{PAGE_CACHE_SLOTS, PageCacheKey, VersionedPageCache, combine_versions};
pub use query::paging_pool::{LINEAR_DEDUP_THRESHOLD, PagingKey, PagingPool, QueryScratch};
pub use query::reading_match::{
    ReadingMatch, check_shuangpin_boundary, is_letter_word_fully_typed, keep_shuangpin_candidate,
    keep_shuangpin_for_decoded,
};
pub mod ranking_policy;
mod raw;
mod reading;
mod rescoring;
mod reverse;
mod reverse_guide;
pub use reverse::{
    ReverseCategory, ReverseSettings, ReverseTable, compile_reverse_to_bin, load_or_compile_reverse,
};
mod sequence;
mod session;
mod setup;
mod shortcodes;
mod slash_symbols;
mod symbol_files;
pub mod trace;
pub mod typo_suppressions;
pub use query::CandidateRankTrace;
pub use slash_symbols::SYMBOLS_BIN_FILE;
pub use symbol_files::{
    PreparedSymbolGuide, SEMICOLON_PHRASE_FILE, SYMBOLS_SHARED_DIR, SemicolonSplitPreview,
    SemicolonStatus, SharedPunctuationWatcher, SharedSymbolRecompiler, SymbolFileIssue,
    SymbolFileIssueKind, SymbolFileSnapshot, SymbolGuideStatus, USE_SYMBOLS_BIN_FILE,
    clear_semicolon_phrases, compile_symbols_to_bin, direct_punctuation_status,
    import_scheme_symbols, import_semicolon_phrases, import_shared_symbols,
    migrate_legacy_scheme_files, restore_semicolon_phrases, restore_symbols_backup,
    scheme_symbol_directory, semicolon_file_snapshot, semicolon_status,
    split_semicolon_and_shortcodes, symbol_file_digest_short, symbol_file_issues,
    symbol_file_snapshot, symbol_files_for_scheme, symbol_guide_status, symbol_shortcut_conflicts,
};
pub use trace::{
    QueryBudget, QueryTrace, TopKCollector, TraceMode, TracePolicy, mix64, should_sample,
};
pub use typo_suppressions::{MAX_TYPO_SUPPRESSIONS, TypoSuppressions};
mod spacing;
mod statistics;
mod timings;
mod tips;
pub use tips::{TIPS_BIN_FILE, TipsTable, compile_tips_to_bin};
mod translator;
mod user_code_edit;
mod user_words_yaml;
mod vocabulary;
mod voice;
pub mod wave_bw;
pub use wave_bw::{
    AutocorrectFlags, BLOCKED_WORDS_TSV, ContextRecommendConfig, SentenceWindowConfig,
    format_blocked_words_tsv, is_candidate_blocked, parse_blocked_words_tsv,
};

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use yiime_dictionary::{AuxCodeLookup, Dictionary, WordList};

pub use alignment::Alignment;
pub use annotation::AnnotationReport;
pub use aux_code::{AuxCodeMode, DelimiterSingleCharMode, is_valid_aux_code_key};
pub use backspace::Backspace;
pub use choice::{
    CharTable, ChoiceModel, ChoiceProfile, ChoiceScore, ChoiceTier, syllables_cover_keys,
};
pub use commit::{AutoWordMode, ExplicitWordError, LastCommit, Transition};
pub use gloss::{FilledGloss, GlossFiller, NoGlossFiller};
pub use input_log::{
    ChoiceNote, CommitEntry, INPUT_LOG_VERSION, InputLogEntry, InputLogger, InputSource,
    LOGGED_CANDIDATES, NoInputLogger,
};
pub use learning::{AppProfile, CandidateOrigin, Forgotten, Learner, NoLearner};
pub use marked::{AuxSegment, MarkedKind, MarkedSegment};
pub use mode_keys::{ModeKeys, QUESTION_PREFIX};
pub use prediction::{
    CloudWord, NoPredictor, Prediction, PredictionKind, PredictionPolicy, PredictionRequest,
    Predictor, SurroundingText,
};
pub use sequence::SequenceAction;
pub use shortcodes::{
    ImportPreview, ShortcodeColumns, ShortcodePriority, ShortcodeStamp, ShortcodeTable,
    ShortcodeUndoGeneration,
};
pub use user_code_edit::CodeWordUndo;
pub use user_words_yaml::{
    MadeWord, UserWordCodeRule, append_user_word_yaml, export_words_with_codes,
    is_user_words_yaml_name, load_user_code_words_yaml, remove_user_code_word_yaml,
    remove_user_word_yaml, scheme_from_user_words_yaml_name, user_words_yaml_path,
};

pub use query::{L1Debounce, Query};
pub use raw::RawPreedit;
pub use rescoring::Wake;
pub use session::EngineSession;
pub use statistics::{BOOKS, Book, NoUsageMeter, Usage, UsageMeter, UsageSummary, book_scale};
pub use timings::Timings;
pub use translator::{NoTranslator, Translator};
pub use vocabulary::{
    Encounter, FRESH_UNTIL, LevelCount, NoVocabularyTracker, VocabularySummary, VocabularyTracker,
};

use crate::candidate::Language;
use crate::code_scheme::CodeScheme;
use crate::composition::Composition;
use crate::correction::{Correction, TypoCosts};
use crate::emoji::EmojiTable;
use crate::fuzzy::FuzzyRules;
use crate::history::InputHistory;
use crate::nine_key::Keypad;
use crate::panel::{NoPanelHistory, PanelGroup, PanelHistory, SymbolPanel, TranslationCache};
use crate::punctuation::Punctuation;
use crate::sentence::{self, Interpolation, LanguageModel, NoLanguageModel, SentenceScorer};
use crate::shuangpin::Layout;
use crate::traditional::Traditional;

use commit::CommitChain;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeProfile {
    PhoneticOnly,
    ShapeOnly,
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeSubMode {
    Normal,
    AuxFilter,
    ReverseLookup,
    SymbolGuide,
    SemicolonPhrase,
    Raw,
    Expression,
    Question,
}

pub struct Engine {
    /// 译文提供方，缺省为 [`NoTranslator`]。
    translator: Box<dyn Translator>,

    /// 前缀模式键（表达式 / 问字）。
    modes: ModeKeys,

    /// 辅码态是否「只调顺序、不筛候选」（配置 `[general] aux_code_weighting`，缺省关）。
    aux_weighting: bool,

    /// v 模式参数位置上打 `cb` 时是否换成剪贴板内容（配置 `[general] v_mode_clipboard_cb`，缺省关）。
    v_clipboard_cb: bool,

    /// 剪贴板文本的来源；壳注入，Core 不碰系统接口。缺省什么也读不到。
    clipboard: std::sync::Arc<dyn crate::shortcut::clipboard::Source>,

    /// 单打日历缩写时整组是否压到词前面（配置 `[general] calendar_shortcuts_first`，缺省不压）。
    calendar_group_first: bool,
    /// `u` 模式候选旁看不看那行笔顺 / 读音小字（配置 `[general] u_mode_stroke_hint`，缺省看）。
    u_stroke_hint: bool,

    /// 强类型 5 槽分层词库容器（`WAZ.12`：主单字、基础词组、通用大词库、个人/分类、方案词库）。
    lexicon: dictionaries::LayeredLexicon,

    /// 内置的符号、emoji 名字（尖括号、笑死），带上 emoji 表时启用：词库里没有它们，不收就打不出这个词、也就配不上符号。
    companion_words: Option<&'static Dictionary>,

    /// 英文候选的释义（英→中），缺省为 [`NoTranslator`]。英文候选的辅助语言是主语言中文，
    /// 与中文候选查学习语言的表分开，仍是「一个候选只显示一种辅助语言」。
    english_translator: Box<dyn Translator>,

    /// 用户词频，缺省为 [`NoLearner`]；私密输入期间只读不写（[`learning::MutedLearner`]）。
    learner: learning::MutedLearner,

    /// 当前拼音缓冲区。
    composition: Composition,

    /// 英文词表，中英混输用；没有就不出英文候选。
    english: Option<WordList>,

    /// 英文模式（壳里 Caps Lock 亮着）：缓冲区里的字母不当拼音，候选来自英文词表的补全与纠正。
    english_mode: bool,

    /// 全角标点与引号配对状态。
    punctuation: Punctuation,

    /// 中文标点转换开关。
    full_width_punctuation: bool,

    /// 英文／数字后使用英文标点（配置 `[general] english_punct_after_alnum`）：
    /// 中文标点下紧跟字母/数字的首个可纠正标点以半角暂存为 Marked Text，同一键紧接着再按一次纠正为中文标点。
    english_punct_after_alnum: bool,

    /// 当前正以半角暂存在 Marked Text 中的标点键。
    pending_alnum_punct: Option<char>,

    /// 光标前一个字符（由最近上屏/透传自动更新，空闲态可由壳通过 `set_context_char` 同步宿主上下文）。
    context_char: Option<char>,

    /// 宿主明确确认光标位于文首或无上文（如 Cmd 快捷键后），避免 `previous_char` 回退读到旧上屏记录。
    context_known_empty: bool,

    /// 中文标点开着也保持半角的符号（`[general] half_width_symbols`，#893）。
    half_width_symbols: Vec<char>,

    /// 成对符号开关：中文与日文模式一份、英文模式一份（见 [`Self::pair_punctuation`]）。
    pair_punctuation: (bool, bool),
    rime_punctuation: crate::punctuation::RimePunctuation,
    rime_punctuation_file: crate::punctuation::RimePunctuation,
    active_rime_choices: Option<(char, bool, bool)>,

    /// 用户定义的短语，按输入码精确匹配、按权重排在最前。
    custom_phrases: Vec<crate::CustomPhrase>,
    /// 当前活跃方案作用域 ID（供短语作用域筛选）。
    scheme_scope: String,

    /// 屏蔽词：候选文本里含有其中任何一个就整条丢掉。自定义短语不过这一关。
    blocked: Vec<String>,

    /// 通讯录（壳读系统通讯录交来，用户在设置里开了才有）：名字并进查词，见 [`Self::set_contacts`]。
    contacts: Option<crate::ContactBook>,

    /// 中文模式下整段是英文词（或像英文词的开头）时给不给英文候选与补全（配置 `[general] english_in_chinese`，缺省开）。
    english_in_chinese: bool,

    /// 中英混输时中文候选总在英文词前面（缺省关：拼音不像话的输入英文词排第一，常在中文模式里打英文词的人靠它）。
    chinese_first: bool,

    /// 拼写纠错（整段一处编辑的纠正与整句里的敲错边，含个人敲错表）开不开，配置 `[general] spelling_correction`，缺省开。
    spelling_correction: bool,

    /// 整句输入双栖总控（配置 `[general] sentence_input`，缺省开）：
    /// 关闭时音码仅匹配单段词组，形码保持定长/顶功即时流。
    pub(crate) sentence_input: bool,

    /// 用户自定义的全拼整段误拼提示，按原始键串查已验证的目标。
    spelling_rules: std::collections::HashMap<String, String>,

    /// 中文模式下英文候选（精确词 + 补全）最多几个（配置 `[general] english_max_in_chinese`，缺省 4）。
    english_max_in_chinese: usize,

    /// 英文候选旁显示音标（配置 `[general] show_english_pronunciation`，缺省关）。
    /// 开着时把音标填进 `Candidate::reading`，平台层的 annotation 会画在候选词后面。
    show_english_pronunciation: bool,

    /// 英文音标表（随包 `english-ipa.qj`），键是小写词、值是 `/ˈkɑrɡoʊ/`。没有就一律不显示音标。
    english_pronunciations: Option<WordList>,

    /// 有中文候选时英文最高排到第几位（配置 `[general] english_min_position`，缺省 1 即不限制）。
    english_min_position: usize,

    /// 中西文混排自动补空格（配置 `[general] auto_space`，缺省关）。见 [`crate::spacing`]。
    auto_space: bool,

    /// 中文模式下 Shift+字母进组句缓冲区（配置 `[general] shift_letter = "compose"`，缺省关）。
    /// 关着由壳直接把大写字母交给应用，Core 这一路就不该收——否则 `Cpan` 这种会被当成拼音。
    pub(crate) shift_letter_compose: bool,

    /// 最近一次查询的轻量栈上追踪记录（由 Server 唯一出口决定是否采样记录）。
    last_trace: std::cell::Cell<trace::QueryTrace>,
    /// 本次查询实时累加的词库扫描计数（query 开始时归零，结束时写入 `last_trace`）。
    trace_exact_scans: std::cell::Cell<u32>,
    trace_prefix_scans: std::cell::Cell<u32>,
    trace_user_scans: std::cell::Cell<u32>,
    trace_scan_truncated: std::cell::Cell<bool>,
    /// 64 槽多版本查询页缓存（对齐 `WR.3`；所有变更点经 `invalidate_choice_snapshot` 递增 `page_cache_epoch`）。
    page_cache: std::cell::RefCell<query::page_cache::VersionedPageCache<query::CachedQuery>>,
    page_cache_epoch: std::cell::Cell<u64>,
    /// 查询复用去重缓冲池（对齐 `WR.2`；首屏 `<= 128` 线性扫描，避免稳态击键反复分配）。
    query_scratch: std::cell::RefCell<query::paging_pool::QueryScratch>,

    /// 联想提供方，缺省为 [`NoPredictor`]。
    predictor: Box<dyn Predictor>,

    /// 显式选区翻译的独立提供方；未设置时沿用联想服务。
    translation_predictor: Option<Box<dyn Predictor>>,

    /// 整句转换的语言模型，缺省为 [`NoLanguageModel`]（退化成一元词频）。
    language_model: Box<dyn LanguageModel>,

    /// 整句路径的同步神经重打分器（字级 Transformer，查询里当场打分；CLI 评测用）。
    sentence_scorer: Option<Box<dyn SentenceScorer>>,

    /// 异步重打分：后台线程里的打分器，壳在停顿后送任务、轮询结果（见 [`rescoring`]）。
    rescorer: Option<rescoring::RescoreWorker>,

    /// 接的打分器是生成器（[`SentenceScorer::generates`]，含章·通变）：整句以生成为主、不重排词图路径。
    generative: bool,

    /// 「前文 + 整句文本 → 神经分」缓存，同步与异步打分共用。
    neural_cache: std::cell::RefCell<rescoring::NeuralCache>,

    /// 后台模型交结果时叫醒壳（[`Engine::set_rescoring_wake`]），两个后台线程共用。
    wake: rescoring::WakeSlot,

    /// 选词模型（试验）：候选窗前几条交给它重排一次，见 [`choice`]。
    choice: Option<choice::ChoiceRanker>,

    /// 选词模型比几条、看多长前文。
    choice_tier: choice::ChoiceTier,

    /// 知意每页最多预测的上下文标点数（`[model] next_marks_per_page`，`0` 为关闭）。
    next_marks_per_page: usize,

    /// L1 置信度短路门控阈值（`[model] confidence_gate`，`<= 0.0` 关闭）。
    choice_confidence_gate: f64,

    /// 壳给的应用里光标前的文本；`None` 时前文用本会话历史。
    rescoring_before: Option<String>,

    /// 重打分时神经得分的权重 λ：最终分 = 路径分 + λ·(神经分 − 静态分)。
    neural_weight: f64,

    /// 只有路径分与最优路径差距在这么多 nat 以内的路径才参与重排：差距大的多半是个人 n-gram 拉开的，通用模型不该翻盘。
    neural_margin: f64,

    /// 重打分给模型看的前文长度（本会话最近上屏的字符数），0 为不给前文。
    neural_context: usize,

    /// 个人 n-gram 与静态模型插值的参数；只有回放调参会改（`set_interpolation`），壳用缺省值。
    interpolation: Interpolation,

    /// 整句转换的搜索规模；同上，只有回放调参会改（`set_search_limits`）。见 [`sentence::SearchLimits`]。
    search_limits: sentence::SearchLimits,

    /// 敲错纠正的代价；同上，只有回放调参会改（`set_typo_costs`）。
    typo_costs: TypoCosts,

    /// 最近几次上屏各记了哪些学习、之后退格了几个字；用户把它们删掉重选时把学习退回去（见 [`Self::note_backspace`]）。
    /// 最新的在末尾，最多留 [`RECENT_COMMITS`] 条。
    recent_commits: Vec<LastCommit>,

    /// 按输入串记的最近几次纠正选出的单字，给没接选词模型时的调序用（[`choice::RecentPicks`]）。
    recent_picks: choice::RecentPicks,

    /// 本次 commit 里记下的词转移，commit 结束时搬进 `last_commit`。
    recording: Vec<Transition>,

    /// 输入日志的落盘方；缺省不记，私密输入期间一律不记（[`input_log::MutedLogger`]）。
    logger: input_log::MutedLogger,

    /// 私密分级与后台静音标志（`private = privacy != Standard`）。
    privacy: InputPrivacy,
    private: bool,
    /// `/` 引导是否附加默认动态时间与日期候选（导入自定义条目始终优先于默认）。
    slash_dynamic_time: bool,

    /// 输入日志条目的序号。
    log_sequence: u64,

    /// 最近一次查询的候选顺序是否经过神经重排（`rescore_paths` 置位，`query` 开头清零），写进输入日志。
    last_rescored: std::cell::Cell<bool>,

    /// 最近一次查询里选词模型排过这页的记录（`rerank_choices` 写，`query` 开头清零），写进输入日志。
    last_choice: std::cell::Cell<Option<input_log::ChoiceNote>>,

    /// 最近一次查询里选词模型给各候选的分（`rerank_choices` 写，`query` 开头清空），给评测看。
    last_choice_scores: std::cell::RefCell<Vec<choice::ChoiceScore>>,

    /// 30 分钟 TTL 同输入串短期置顶缓存（`WP.4` / `WAN.3`，上限 128 条）。
    ttl_pins: HashMap<String, crate::sentence::TtlPin>,

    /// 在线重排 200 样本影子质量闸统计（`WP.9` / `WAO.5`）。
    rerank_gate: std::cell::Cell<crate::sentence::RerankQualityGate>,
    rerank_head: std::cell::Cell<crate::sentence::OnlineRerankHead>,

    /// 本次查询中被本地神经模型重排置顶的候选文本（`rescore_paths` / `rerank_choices` 写，`query` 开头清空）。
    last_reranked: std::cell::RefCell<Vec<String>>,

    /// 这次查询里敲错边读出、当备选插进来的整句（[`Engine::plain_sentence`]）：选词重排不拿它们比。
    corrected_alternates: std::cell::RefCell<Vec<String>>,

    /// 这段组句里第一次退格前的缓冲区：上屏时与最终键串不同就记一条 `retype`。
    retype_snapshot: Option<String>,

    /// 前面选好、还没交给应用的词（见 `held` 模块）。
    held: Vec<held::HeldSelection>,

    /// 选词后剩下拼音时先不上屏（[`Self::set_hold_selections`]，缺省开）。
    hold_selections: bool,

    /// 组句外直通给应用的字符，攒到下一次上屏或上文断开时写成一条 `passthrough`。
    passthrough_pending: String,

    /// 这段组句翻了几页候选。
    page_turns: u32,

    /// 这段组句第一键的时刻（算首键到上屏的毫秒）。
    composition_started: Option<Instant>,

    /// 上一记退格是不是正好把组句删空了：下一记如果是自动重复就吞掉，
    /// 别让它接着删应用里已经上屏的字。
    backspace_emptied: bool,

    /// 紧跟着的这一次 `commit` 是「只上屏第几个字」挑出来的（见 [`Self::pick_char`]）。
    /// 挑字是用户明确的意图声明：上屏的那个字要算选过一次，整段拼音选完时合成词也算数，
    /// 但**不从原候选继承译词**——用户没选那个词，不该顺带记它的词汇。
    picked_char: bool,

    /// 这一笔挑的那个字的**自己的**音节（「交易中心」挑「易」是 `yi`）：学习按它记，
    /// 不吃整段前缀。吃掉多少拼音另按候选带的前缀算，见 `Engine::pick_char`。
    picked_syllable: Option<String>,

    /// 输入统计用的键数与打字时长。
    typing: statistics::Typing,

    /// 正在输入的应用标识，壳在焦点变化时给；写进输入日志。
    application: Option<String>,

    /// 上次记 `break` 之后有没有上屏过：没有就不再记，免得失焦一次记一条。
    committed_since_break: bool,

    /// 输入统计的累计方（打了多少字）；缺省不记。
    meter: Box<dyn UsageMeter>,

    /// 上屏记不记进输入统计（见 [`Self::set_metered`]）；壳的工具框（快捷翻译的原文、常用语编辑）里关掉。
    metered: bool,

    /// 用户级统计总开关（配置 `[general] stats_enabled`，缺省开）。
    stats_enabled: bool,

    /// 学习语言的词汇记录（见过 / 上屏过哪些译词）；缺省不记也不标生词。
    vocabulary: Box<dyn VocabularyTracker>,

    /// 释义兜底：释义表里没有的词上屏后问云端；缺省不问。
    gloss_filler: Box<dyn GlossFiller>,

    /// 候选窗口当前页上的译词（壳每次画完告知），上屏时记成「看到过」。
    displayed: Vec<(Language, String)>,

    /// 上屏过带译词的词、等那句话写完当例句。
    examples: vocabulary::ExampleCollector,

    /// 上一次查询的摘要，上屏时写进输入日志。
    last_query: std::cell::RefCell<Option<query::QuerySnapshot>>,

    /// 这段组句生成过的 UUID / 时间戳：(关键字, 各写法)。壳每次刷新都重查候选，同一段组句里得是同一组值；新一段组句的第一键清掉。
    generated_forms: std::cell::RefCell<Option<(String, Vec<String>)>>,

    /// 上一次算过的拼写纠正：(作用域, 结果)。query 算一次，commit / take_raw 复用，别再跑一遍变体枚举。
    correction_cache: std::cell::RefCell<Option<(String, Option<Correction>)>>,

    /// 整句转换的格子候选缓存：跨按键复用，学习数据一变就清（见 [`Self::forget_span_cache`]）。
    span_cache: std::cell::RefCell<sentence::SpanCache>,

    /// 无格式顶功 DP 最近 2 键缓存 `(keys, epoch, paths)`（`WBU.4`：将单键 3 遍 DP 压为 1 遍）。
    no_pattern_dp_cache: std::cell::RefCell<Vec<(String, u64, Vec<query::NoPatternPath>)>>,

    /// 供回归单测验证 `no_pattern_dp` 记忆化命中次数。
    #[cfg(test)]
    no_pattern_dp_calls: std::cell::Cell<usize>,

    /// 抢占式查询取消令牌（`WBU.4`）：外部每来新键递增 `token`，引擎每 128 步轮询短路。
    cancel_token: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    active_cancel_gen: u64,

    /// 短语级语言模型（知意的三元 n-gram）：选词重排里给整段候选打 ln P，没接时用二元模型逐词累加。
    phrase_model: Option<std::sync::Arc<dyn sentence::PhraseModel>>,

    /// 本次会话经我们上屏的文本，按应用分开记；应用不给光标前文时给模型当前文。
    history: InputHistory,

    /// 最近一次联想请求的序号，0 表示还没发过。
    prediction_sequence: u64,

    /// 尚未返回的请求。组句联想与整句候选翻译可同时在飞，不能只记最后一条。
    pending_predictions: HashMap<u64, prediction::PendingPrediction>,

    /// 连续上屏的链，个人 n-gram 与自动造词靠它。
    chain: CommitChain,
    /// 是否学习连续上屏的五笔新词；不控制拼音、双拼学习或已有词的词频。
    auto_phrase: bool,
    /// 五笔连续组词窗口最多容纳的汉字数，范围为 2～10。
    auto_phrase_max_chars: usize,

    /// 模糊音与超级简拼规则，缺省全关。
    /// 全拼的长简拼歧义、u/v 键盘别名和非规范韵母分别控制。
    super_abbreviation: bool,
    super_abbrev: crate::correction::SuperAbbrevProfile,
    uv_equivalence: bool,
    tolerant_spelling: bool,
    tolerant_spelling_aliases: HashMap<String, String>,

    fuzzy: FuzzyRules,

    /// 模糊音规则补全出的补充音节表，随 [`Self::fuzzy`] 更新；未开任何规则时为 `None`。
    fuzzy_trie: Option<crate::parser::SyllableTrie>,

    /// 双拼方案，`None` 为全拼。开着时缓冲区里是双拼键，查词前先解成全拼（见 [`crate::shuangpin`]）。
    shuangpin: Option<Arc<Layout>>,

    /// 双拼方案下 preedit 显示原始按键（如 `ljse`）还是展开成全拼（`lan'se`）。
    shuangpin_raw_preedit: bool,

    /// 双拼方案下候选窗口的拼音行显示原始按键还是全拼，与 [`Self::shuangpin_raw_preedit`] 各管各的。
    shuangpin_raw_window: bool,

    /// 双拼方案下同时接受全拼（以及同一输入里两种打法的混用），见 [`crate::shuangpin`] 的混输一节。
    shuangpin_full_pinyin: bool,

    /// 注音模式开关，開著時緩衝區裡是注音大千鍵位，查詞前先解成拼音（見 [`crate::zhuyin`]）。
    zhuyin: bool,

    /// 九宫格 / 十四键方案：缓冲区里是键码（可混着已选定的字母），见 [`crate::nine_key`]。
    nine_key: bool,

    /// 开着 `nine_key` 时是哪种键盘。
    keypad: Keypad,

    /// 九宫格 / 十四键含模糊音补充音节的码表；未开模糊音或无补充音节时为 `None`（复用静态码表）。
    nine_key_fuzzy_table: Option<crate::nine_key::CodeTable>,

    /// 九宫格 / 十四键英文词表键码索引（惰性构建，换键盘或换英文词表时失效）。
    nine_key_english_index: std::cell::RefCell<Option<(Keypad, query::KeypadWordIndex)>>,

    /// 九宫格要保住的读法：(当时的缓冲区, 各音节在缓冲区里的起点与写法)。退格把选定的音节退回成数字、
    /// 点拼音行把光标挪进中间时记下；之后只删键或挪光标时候选与拼音行仍按这些写法排
    /// （`ni` 退回成 `64` 还读 ni，不换成默认的 mi），见 `unpin_nine_key`、`keep_nine_key_reading`。
    nine_key_unpinned: Option<(String, Vec<(usize, String)>)>,

    /// 形码方案（五笔或用户导入的）。`Some` 时编码参与查询，按前缀查表（见 [`Engine::query_code`]）。
    /// 以 `Arc` 存储以便切方案快照与回滚时做 O(1) 引用计数替换，零深拷贝 `CodeTable`。
    code: Option<Arc<CodeScheme>>,

    /// 形主音辅（`ShapePrimary`）三档对称形音混输模式（`WBX.7`）。
    shape_mix_tier: crate::code_scheme::ShapeMixTier,

    ding_42_selection: Option<ding_42_selection::Ding42Selection>,

    /// 拼音侧（全拼 / 双拼 / 注音）参不参与查询，缺省参与。
    ///
    /// 与 `code` 组合出三种情形：只有拼音（形码关）、只有形码（拼音关，`[general] scheme = "none"`）、
    /// **两边都开 = 混输**（编码打全的形码候选在前，见 [`Engine::query_mixed`]）。两个都关着时按拼音走。
    phonetic: bool,

    /// emoji 表，没有就不出 emoji 候选。
    emoji: Option<EmojiTable>,

    /// 每次查询最多插几个 emoji（配置 `[general] emoji`，缺省 3）；0 不出 emoji，表照样加载。
    emoji_limit: usize,

    /// 内置的颜文字表，带上 emoji 表时一起启用。
    kaomoji: Option<&'static EmojiTable>,

    /// 每次查询最多插几个颜文字（配置 `[general] kaomoji`，缺省 1）。
    kaomoji_limit: usize,

    /// 内置的符号表，带上 emoji 表时一起启用。
    symbols: Option<&'static EmojiTable>,

    /// 每次查询最多插几个符号（配置 `[general] symbols`，缺省 1）。
    symbol_limit: usize,

    /// 打开着的符号面板；`None` 是没开。上屏与清空时关掉。
    panel: Option<SymbolPanel>,

    /// 面板条目的使用记录：打开面板时排「常用」，从面板上屏时记一次；缺省不记。
    panel_history: Box<dyn PanelHistory>,

    /// 面板上次关掉时停在哪组：没在组句时打开就回到那组。
    panel_group: Option<PanelGroup>,

    /// 翻译组上次选的目标语言；没选过跟学习语言走。
    panel_language: Option<Language>,

    /// 翻译组的译文缓存，换联想提供方时清空。
    panel_translations: TranslationCache,

    /// 辅码态：`None` 是拼音态，`Some` 是辅码态（空串 = 刚敲下触发键、码段还没开始）。
    /// 码段不进 `composition`：它与拼音分段记账、分段画（见 [`AuxSegment`]）。
    aux_code: Option<String>,
    phrase_aux_enabled: bool,
    phrase_aux: Option<phrase_aux::PhraseAux>,

    /// 辅码总开关（配置项 `[aux_code] enabled`，缺省关）：关着时触发键不进辅码态、纯拼音态也不挂码。
    aux_enabled: bool,

    /// 候选上是否显示码（配置项 `[general] aux_code_show`，缺省关）：纯拼音态逐候查首条码的短路开关，
    /// 由壳装配时告知（辅码态不受它管，看码有引导意义）。
    aux_show: bool,

    /// 拼音行按高亮候选显示带调拼音（配置项 `[general] show_tones`，缺省关），见 [`Self::toned_syllables`]。
    show_tones: bool,

    /// 进辅码态的触发键，配置项 `[general] aux_code_key`，缺省 [`DEFAULT_AUX_CODE_KEY`]。
    aux_code_key: char,

    /// 辅码输入模式（配置项 `[general] aux_code_mode`，缺省 [`AuxCodeMode::Trigger`]）。
    aux_mode: AuxCodeMode,

    /// 双拼直接辅码下将前 4 码锁定为「2 码双拼 + 2 码辅码」单字的聚拢键
    /// （配置项 `[general] aux_code_gather_key`，缺省 `Some(DEFAULT_AUX_GATHER_KEY)`，`None` 关闭）。
    aux_gather_key: Option<char>,

    /// 最近一次直接辅码查询里每个候选对应的作用域字节消费量，供上屏精确消耗缓冲区。
    direct_aux_consumptions: std::cell::RefCell<query::DirectAuxSnapshot>,

    /// 码段删空后是否留在辅码态（配置项 `[general] aux_code_keep_empty`，缺省开）：开 = 删空停在
    /// 辅码态（`;` 仍在、候选全回），空码段再按一次退格才退出；关 = 删空即回拼音态。
    aux_keep_empty: bool,

    /// 自定义辅码有效键集（`[aux_code] alphabet`，如 `"aeiuvo"`；空串表示不限制）。
    aux_alphabet: String,

    /// 辅码码表，壳按用户目录 `codes/` 与配置装配；空表示没装码表（辅码态筛不出任何词）。
    aux_codes: Vec<Arc<dyn AuxCodeLookup>>,

    /// 繁体输出：候选出 Core 时换成繁体、上屏时换回简体，缺省不转（见 [`crate::traditional`]）。
    traditional: Traditional,

    /// 手动排序（Super Sequence）：按 `(编码, 词)` 持久化用户微调的候选顺序。
    sequences: sequence::ManualSequence,

    /// 分号 `;` 词库引导表（从 `user/schemes/pinyin_phrase.txt` 加载）。
    semicolon_phrases: slash_symbols::SemicolonPhrases,
    symbol_guide: slash_symbols::SymbolGuide,

    /// 小字集过滤开关（`true` 过滤 CJK 扩充区生僻字，`false` 大字集）。
    charset_filter: bool,

    /// 持久「仅输入单字」开关（`true` 仅单字，`false` 单字+词组混合）。
    single_char_lock: bool,

    /// 万象 `R/U/N/V` 大写字母引导开关。
    letter_guide_runv: bool,

    /// 自定义 `R/U/N/V` 四键引导符（顺序：金额 / Unicode / 日期 / 计算器，默认 `['R','U','N','V']`）。
    letter_guide_runv_keys: [char; 4],

    /// 主动造词标记（反引号 `` ` `` 触发）：本次整段上屏立即按阈值 1 合成用户词并落盘。
    making_word: bool,

    /// 连续输入间隔符后单字优先模式。
    delimiter_single_char_first: DelimiterSingleCharMode,

    /// 非辅码态下由间隔符（如 `;`）触发的临时单字优先态。
    delimiter_single_first: bool,

    /// 造词收录策略（默认由配置下发 `ExplicitOnly`：仅 `Shift+Space` 收录）。
    auto_word_mode: AutoWordMode,

    /// 显式造词编码格式规则（默认 `PerChar` 逐字音节+单字辅码）。
    user_word_code_rule: UserWordCodeRule,

    /// 自造词与个人词库词条是否优先排在系统词前面。
    user_word_priority_top: bool,

    /// 全局简码与方案简码（Tier 1 `public/` ≥ Tier 2 `<id>/build/`，支持置前/加权/默认三档）。
    global_shortcodes: ShortcodeTable,
    shortcodes: ShortcodeTable,
    shortcode_priority: ShortcodePriority,

    /// 显式造词持久化 YAML 词库文件路径（`user/learning/user_words.dict.yaml`）。
    user_words_yaml_dir: Option<std::path::PathBuf>,
    user_words_yaml: Option<std::path::PathBuf>,
    /// 自动造词待批写 YAML 队列（上屏热路径零同步磁盘重写，随 `flush_learning` 统一落盘）。
    pending_auto_words: std::cell::RefCell<Vec<(std::path::PathBuf, String, String)>>,

    /// 超级 Tips 表与开关。
    tips: tips::TipsTable,
    tips_enabled: bool,

    /// 运行时多路反查配置（`[reverse_lookup]`）。
    reverse_cfg: ReverseSettings,

    /// 挂载的反查索引表列表（来自 `user/reverse/*.ymrev` 或方案 `reverse` 引用）。
    reverse_tables: Vec<Arc<ReverseTable>>,
    /// 引用计数词库资产注册表（同内容底表跨方案零重复拷贝，保护延迟回收）。
    lexicon_registry: lexicon_role::LexiconRegistry,
    /// L1 重计算防抖器（快打 25ms 窗口内推迟全量拼写纠错/重排）。
    l1_debounce: query::L1Debounce,
    wave_bw: wave_bw::WaveBwState,
}

/// 英文补全最多几条（`compa` → company / compare / …）。
const ENGLISH_COMPLETIONS: usize = 3;

/// 中文模式下英文候选的缺省上限：1 条精确词 + 3 条补全，与以前的行为一致。
pub const ENGLISH_CANDIDATES_MAX: usize = ENGLISH_COMPLETIONS + 1;

/// 原样上屏的字母串至少几个字母才当英文词学：单字母（`a`、`I`）不值得记。
const MIN_ENGLISH_WORD_LETTERS: usize = 2;

/// 原样上屏的字母串最多几个字母才当英文词学：再长的多半不是一个词，是一整句打不出来的输入
/// （`yongdockerbushuhenfangbian`），学进去会反过来堵住混输那条路。
/// 15 是 2026-09-25 按数据定的：用户个人表 1102 条里超过 15 个字母的 9 条全是失败的拼音、无一真词；
/// 随包英文词表 94568 条里超过 15 个字母的只占 0.69%，而那些词基本都已经在随包表里、不靠学。
/// 英文模式下不设这个上限：那时敲的本来就是英文。
const MAX_ENGLISH_WORD_LETTERS: usize = 15;

/// 英文模式一次最多给几条候选：两页足够，再往后没人翻。
const ENGLISH_MODE_CANDIDATES: usize = 18;

/// 英文补全至少要几个字母：太短的前缀谁都像。
const MIN_COMPLETION_LETTERS: usize = 3;

/// 中文模式下随包英文词表补全的最低词频（Zipf × 1000，对应 Zipf 3.0 即百万分之一）：
/// 滤掉 `WSMan` / `Shijiazhuang` / `Wodehouse` / `danseuse` 这类冷门专名与生僻词对简拼和半打拼音的干扰；
/// 个人英文词表（用户用过的词）不受此门槛限制。
const MIN_COMPLETION_FREQUENCY: u32 = 3000;

/// 整段末尾当英文词的尾段至少几个字母，前面的拼音头至少几个字母（见 `query::EnglishTail`）。
const MIN_ENGLISH_TAIL_LETTERS: usize = 2;
const MIN_ENGLISH_TAIL_HEAD_LETTERS: usize = 2;

/// 尾段自己也是合法拼音时（`fan`、`database`）至少几个字母才考虑英文读法：三个字母的拼音音节太多。
const MIN_PINYIN_LIKE_TAIL_LETTERS: usize = 4;

/// 句中切到英文的代价（log 概率）：尾段像拼音时英文读法要比拼音读法高出这么多才胜出。拍的，攒够日志后用 `--replay` 调。
const ENGLISH_SWITCH_PENALTY: f64 = 3.0;

/// 英文词频的下限（Zipf）：没有词频的词按百万分之一算。
const ENGLISH_ZIPF_FLOOR: f64 = 3.0;

/// emoji、颜文字、符号只配给前几个候选，每个词最多几个、每样一次最多几个。
/// 颜文字宽，一个词只跟一个，免得把横排撑长。
const EMOJI_SCAN: usize = 5;
const EMOJI_PER_WORD: usize = 2;
const KAOMOJI_PER_WORD: usize = 1;
const EMOJI_TOTAL: usize = 3;

/// 「日期 / 时间 / 星期」这几个词排在前几条里才跟快捷写法（同 emoji 配词的范围；九宫格 7474 的日期常排第四）：再往后多半是长输入的前缀词。
const KEYWORD_SCAN: usize = 5;

/// 快捷写法最多几条紧跟第一个词（sj 的十五条全插在前面，会把简拼原来第一页的
/// 词——世纪、时间——整片推到后面去）。其余垫到候选末尾。
const INLINE_SHORTCUTS: usize = 3;

/// 自动造词：用户连着选出的两个词，合起来不在词库里、且这条接续已记过这么多次，就记成用户词。
/// 同一段拼音里连着选出来的（`yima` 选 青 再选 简）是「用户把它当一个词打」的强信号，一次就造：
/// 下次整段与简拼都排在前面，不用逐字再选；选错造出的词只在敲同样的音时出现，可以删掉。
const AUTO_WORD_THRESHOLD_SAME_BUFFER: u32 = 1;

/// 分两段打的（`qing` 选 青、再打 `jian` 选 简）信号弱一些，要三次，免得 了我 这类虚词接续也成词。
const AUTO_WORD_THRESHOLD: u32 = 2;

/// 退格撤销最多回看几次上屏：删掉「沃德 书」两个词再重打时，要能找到两个词之前的那一次。
const RECENT_COMMITS: usize = 4;

/// 全拼选过的词按简拼另记一份选择时键的前缀（`^ss`）：与真在那串键下的选择分开，排序时排在它们后面，
/// 中英文谁在前也不看它。真的键只有小写字母，不会撞上。
const ABBREVIATION_CHOICE_PREFIX: char = '^';

/// 前后两个词自动合成的词最多几个字：再长就不是词而是短语了。
const AUTO_WORD_MAX_CHARS: usize = 4;

/// 一次选中的整句（几个多字词拼成，交易 + 中心）记成用户词的最多几个字：一次接受的长句多半是模型给的首选，
/// 下次一字不差再打的机会也小（分几次选完的见 [`BUFFER_PHRASE_MAX_CHARS`]）。冻结回放里 4 字与 6 字逐条相同，取宽的。
const SENTENCE_WORD_MAX_CHARS: usize = 6;

/// 一段拼音分几次选完、合起来记成用户词的最多几个字（整句记忆）：用户逐字纠正过的整句，下次同样的全拼或简拼直接出。
/// 再长的多半是一大段话，下次一字不差再打一遍的机会很小。
const BUFFER_PHRASE_MAX_CHARS: usize = 20;

/// 用户自己点选的词，转移记几份；整句路径里顺带的记一份。
/// 整句是模型自己算出来的，按空格接受它会把这条路径喂回模型，形成自我强化；用户明确改选的词要能压过这种回声。
pub const EXPLICIT_TRANSITION_WEIGHT: u32 = 2;

/// 拼音短于这个字母数不联想：一两个字母的意图太模糊，白花一次请求。
const MIN_PREDICTION_LETTERS: usize = 2;

/// 辅码触发键的缺省值（`[general] aux_code_key`）。
pub const DEFAULT_AUX_CODE_KEY: char = ';';

/// 双拼直接辅码聚拢键的缺省值（`[general] aux_code_gather_key`）。
pub const DEFAULT_AUX_GATHER_KEY: char = '/';

/// 随联想请求附带的本地候选条数。
const PREDICTION_CANDIDATE_HINTS: usize = 5;

/// 一次查询最多给壳多少条候选。同音字最多的音节也不到这个数，再往后都是长词，没人会翻到。
const MAX_CANDIDATES: usize = 500;

/// 神经重打分看 Viterbi 的前几条路径：束宽是 8，再多也没有。
const RESCORE_PATHS: usize = 6;

/// 长输入最多给几条整句候选（重排后的前几条路径）：一条不够用，长句错一个字就得拆开重打。
const SENTENCE_CANDIDATES: usize = 3;

/// 接了选词模型时长输入给几条整句候选：词图交出前这么多条不同的整句，由选词模型带上文整句重排，
/// 重排后只显示前 [`SENTENCE_CANDIDATES`] 条（`trim_sentence_alternates`）。
const CHOICE_SENTENCE_CANDIDATES: usize = 16;

/// 结构上打平的切分（`shang ou` / `shan gou`）最多比几种，见 [`Engine::sentence_segmentation`]。
const TIED_SEGMENTATIONS: usize = 3;

/// 短于这么多音节的不给备选整句：那时候选表里的词级候选比另一种读法有用。
const ALTERNATE_MIN_SYLLABLES: usize = 4;

/// 短于这么多字母的不让模型直接生成整句：那么短的输入词级候选够用，生成的几十毫秒不值。
const MIN_GENERATED_LETTERS: usize = 6;

/// 接了生成器时，拼音干净且至少这么多音节，生成的整句才排在词图前面；更短的词图在前（带着个人习惯），生成的排第二。
/// 短输入上生成器不懂个人习惯，会盖掉用户常打的词；门槛怎么定的见 `docs/notes/crate-notes.md`（yiime-neural「生成器」）。
const GENERATED_LEAD_MIN_SYLLABLES: usize = 6;

/// 神经重打分的缺省权重 λ（见 `Engine::neural_weight`）：整句评测集上 0.5 到 1.0 一样好、0.75 最高（见 docs/notes/neural-rescoring.md），
/// 取 0.5 给个人 n-gram 留余量；回放里看到的「λ 大整句掉」是那把尺子的偏差。
pub const NEURAL_WEIGHT: f64 = 0.5;

/// 神经重打分的缺省门槛（nat）：路径分落后最优路径超过这么多的不参与重排。缺省不设（4 nat 试过没帮助），留作调参的旋钮。
pub const NEURAL_MARGIN: f64 = f64::INFINITY;

/// 重打分给模型看的前文：本次会话最近上屏的这么多个字符。
pub const RESCORE_CONTEXT_CHARS: usize = 64;

impl Engine {
    /// 零声母简写开关（`[general] zero_initial_abbreviation`，缺省关）。
    ///
    /// 关着时切分与不带这个功能完全一致；打开后 `aquan` 才出「安全」、`e'liao` 才出「饵料」。
    pub fn set_zero_initial_abbreviation(&mut self, on: bool) {
        crate::parser::set_zero_initial_abbreviation(on);
    }

    /// 绑定抢占取消令牌与当前代次（`WBU.4`）；当令牌值偏离 `expected_gen` 时长查询主动短路。
    pub fn set_cancel_token(
        &mut self,
        token: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
        expected_gen: u64,
    ) {
        self.cancel_token = token;
        self.active_cancel_gen = expected_gen;
    }

    /// 当前查询是否已被新键抢占取消（未绑定令牌时零原子读取，恒返回 `false`）。
    #[inline]
    pub(in crate::engine) fn is_query_cancelled(&self) -> bool {
        self.cancel_token
            .as_ref()
            .is_some_and(|t| t.load(std::sync::atomic::Ordering::Acquire) != self.active_cancel_gen)
    }

    pub fn new(dictionary: Dictionary) -> Self {
        Self {
            lexicon: dictionaries::LayeredLexicon::new(dictionary),
            u_stroke_hint: true,
            companion_words: None,
            translator: Box::new(NoTranslator),
            english_translator: Box::new(NoTranslator),
            modes: ModeKeys::default(),
            aux_weighting: false,
            v_clipboard_cb: false,
            clipboard: std::sync::Arc::new(crate::shortcut::clipboard::NoClipboard),
            calendar_group_first: false,
            learner: learning::MutedLearner::new(Box::new(NoLearner)),
            composition: Composition::default(),
            english: None,
            english_mode: false,
            punctuation: Punctuation::default(),
            full_width_punctuation: true,
            english_punct_after_alnum: false,
            pending_alnum_punct: None,
            context_char: None,
            context_known_empty: false,
            half_width_symbols: Vec::new(),
            pair_punctuation: (true, false),
            rime_punctuation: crate::punctuation::RimePunctuation::default(),
            rime_punctuation_file: crate::punctuation::RimePunctuation::default(),
            active_rime_choices: None,
            custom_phrases: Vec::new(),
            scheme_scope: String::new(),
            blocked: Vec::new(),
            contacts: None,
            english_in_chinese: true,
            chinese_first: false,
            spelling_correction: true,
            sentence_input: true,
            spelling_rules: std::collections::HashMap::new(),
            english_max_in_chinese: ENGLISH_CANDIDATES_MAX,
            english_min_position: 1,
            show_english_pronunciation: false,
            english_pronunciations: None,
            auto_space: false,
            shift_letter_compose: false,
            last_trace: std::cell::Cell::new(trace::QueryTrace::default()),
            trace_exact_scans: std::cell::Cell::new(0),
            trace_prefix_scans: std::cell::Cell::new(0),
            trace_user_scans: std::cell::Cell::new(0),
            trace_scan_truncated: std::cell::Cell::new(false),
            page_cache: std::cell::RefCell::default(),
            page_cache_epoch: std::cell::Cell::new(0),
            query_scratch: std::cell::RefCell::default(),
            predictor: Box::new(NoPredictor),
            translation_predictor: None,
            language_model: Box::new(NoLanguageModel),
            sentence_scorer: None,
            rescorer: None,
            generative: false,
            wake: rescoring::WakeSlot::default(),
            neural_cache: std::cell::RefCell::new(rescoring::NeuralCache::default()),
            choice: None,
            choice_tier: choice::ChoiceTier::default(),
            next_marks_per_page: 1,
            choice_confidence_gate: 0.0,
            rescoring_before: None,
            neural_weight: NEURAL_WEIGHT,
            neural_margin: NEURAL_MARGIN,
            interpolation: Interpolation::DEFAULT,
            typo_costs: TypoCosts::DEFAULT,
            search_limits: sentence::SearchLimits::DEFAULT,
            neural_context: RESCORE_CONTEXT_CHARS,
            correction_cache: std::cell::RefCell::new(None),
            span_cache: std::cell::RefCell::new(sentence::SpanCache::default()),
            no_pattern_dp_cache: std::cell::RefCell::new(Vec::new()),
            #[cfg(test)]
            no_pattern_dp_calls: std::cell::Cell::new(0),
            cancel_token: None,
            active_cancel_gen: 0,
            phrase_model: None,
            recent_commits: Vec::new(),
            recent_picks: choice::RecentPicks::default(),
            logger: input_log::MutedLogger::new(Box::new(NoInputLogger)),
            privacy: InputPrivacy::Standard,
            private: false,
            slash_dynamic_time: true,
            log_sequence: 0,
            last_rescored: std::cell::Cell::new(false),
            last_choice: std::cell::Cell::new(None),
            last_choice_scores: std::cell::RefCell::default(),
            ttl_pins: HashMap::new(),
            rerank_gate: std::cell::Cell::new(crate::sentence::RerankQualityGate::default()),
            rerank_head: std::cell::Cell::new(crate::sentence::OnlineRerankHead::default()),
            last_reranked: std::cell::RefCell::default(),
            corrected_alternates: std::cell::RefCell::default(),
            retype_snapshot: None,
            held: Vec::new(),
            hold_selections: true,
            passthrough_pending: String::new(),
            page_turns: 0,
            composition_started: None,
            backspace_emptied: false,
            picked_char: false,
            picked_syllable: None,
            typing: statistics::Typing::default(),
            application: None,
            committed_since_break: false,
            meter: Box::new(NoUsageMeter),
            metered: true,
            stats_enabled: true,
            vocabulary: Box::new(NoVocabularyTracker),
            gloss_filler: Box::new(NoGlossFiller),
            displayed: Vec::new(),
            examples: vocabulary::ExampleCollector::default(),
            last_query: std::cell::RefCell::new(None),
            generated_forms: std::cell::RefCell::new(None),
            recording: Vec::new(),
            history: InputHistory::default(),
            prediction_sequence: 0,
            pending_predictions: HashMap::new(),
            chain: CommitChain::default(),
            auto_phrase: true,
            auto_phrase_max_chars: 4,
            super_abbreviation: true,
            super_abbrev: crate::correction::SuperAbbrevProfile::default(),
            uv_equivalence: true,
            tolerant_spelling: false,
            tolerant_spelling_aliases: HashMap::new(),
            fuzzy: FuzzyRules::default(),
            fuzzy_trie: None,
            shuangpin: None,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            shuangpin_full_pinyin: false,
            zhuyin: false,
            nine_key: false,
            keypad: Keypad::Nine,
            nine_key_fuzzy_table: None,
            nine_key_english_index: std::cell::RefCell::new(None),
            nine_key_unpinned: None,
            code: None,
            shape_mix_tier: crate::code_scheme::ShapeMixTier::Off,
            ding_42_selection: None,
            phonetic: true,
            emoji: None,
            emoji_limit: EMOJI_TOTAL,
            kaomoji: None,
            kaomoji_limit: 1,
            symbols: None,
            symbol_limit: 1,
            panel: None,
            panel_history: Box::new(NoPanelHistory),
            panel_group: None,
            panel_language: None,
            panel_translations: TranslationCache::default(),
            aux_code: None,
            phrase_aux_enabled: false,
            phrase_aux: None,
            aux_enabled: false,
            aux_show: false,
            show_tones: false,
            aux_code_key: DEFAULT_AUX_CODE_KEY,
            aux_mode: AuxCodeMode::default(),
            aux_gather_key: Some(DEFAULT_AUX_GATHER_KEY),
            direct_aux_consumptions: std::cell::RefCell::default(),
            aux_keep_empty: true,
            aux_alphabet: String::new(),
            aux_codes: Vec::new(),
            traditional: Traditional::default(),
            sequences: sequence::ManualSequence::default(),
            semicolon_phrases: slash_symbols::SemicolonPhrases::default(),
            symbol_guide: slash_symbols::SymbolGuide::default(),
            charset_filter: false,
            single_char_lock: false,
            letter_guide_runv: true,
            letter_guide_runv_keys: ['R', 'U', 'N', 'V'],
            making_word: false,
            delimiter_single_char_first: DelimiterSingleCharMode::Off,
            delimiter_single_first: false,
            auto_word_mode: AutoWordMode::Auto,
            user_word_code_rule: UserWordCodeRule::PerChar,
            user_word_priority_top: false,
            global_shortcodes: ShortcodeTable::default(),
            shortcodes: ShortcodeTable::default(),
            shortcode_priority: ShortcodePriority::Top,
            user_words_yaml_dir: None,
            user_words_yaml: None,
            pending_auto_words: std::cell::RefCell::new(Vec::new()),
            tips: tips::TipsTable::default(),
            tips_enabled: true,
            reverse_cfg: ReverseSettings::default(),
            reverse_tables: Vec::new(),
            lexicon_registry: lexicon_role::LexiconRegistry::default(),
            l1_debounce: query::L1Debounce::default(),
            wave_bw: wave_bw::WaveBwState::default(),
        }
    }

    /// 当前输入停顿是否已过 L1 防抖窗口（25ms），供服务端按需节流重计算。
    pub fn is_l1_ready(&self, now: std::time::Instant) -> bool {
        self.l1_debounce.is_ready(now)
    }

    /// 只读访问引擎的引用计数词库资产注册表。
    pub fn lexicon_registry(&self) -> &lexicon_role::LexiconRegistry {
        &self.lexicon_registry
    }

    /// 可变访问引擎的引用计数词库资产注册表（停用/热切/延迟回收）。
    pub fn lexicon_registry_mut(&mut self) -> &mut lexicon_role::LexiconRegistry {
        &mut self.lexicon_registry
    }

    /// 供部分上屏路径在消费 `consumed_atoms` 个音节、`consumed_bytes` 原键后平移已锁定辅码字位。
    pub fn shift_aux_lock_after_partial_commit(
        &mut self,
        consumed_atoms: usize,
        consumed_bytes: usize,
    ) {
        if self.wave_bw.trellis_aux_lock && !self.wave_bw.aux_lock.is_empty() {
            self.wave_bw
                .aux_lock
                .shift_after_partial_commit(consumed_atoms, consumed_bytes);
        }
    }

    /// 返回当前在线重排 200 样本影子质量闸累计统计（`WP.9` / `WAO.5`）。
    pub fn rerank_quality_gate(&self) -> crate::sentence::RerankQualityGate {
        self.rerank_gate.get()
    }

    /// 返回在线 3 维线性融合头快照（`WAO.5`）。
    pub fn rerank_head(&self) -> crate::sentence::OnlineRerankHead {
        self.rerank_head.get()
    }

    fn current_unix_secs() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
    }

    /// 记录用户主动改选后的 30 分钟 TTL 同串短期置顶（上限 128 条，先清过期再淘汰最早）。
    pub(crate) fn record_ttl_pin(&mut self, scope: &str, text: &str) {
        self.record_ttl_pin_at(scope, text, Self::current_unix_secs());
    }

    pub(crate) fn record_ttl_pin_at(&mut self, scope: &str, text: &str, now_ts: i64) {
        if scope.is_empty() || text.is_empty() || self.private {
            return;
        }
        self.ttl_pins.retain(|_, pin| pin.active_at(now_ts));
        if self.ttl_pins.len() >= 128
            && !self.ttl_pins.contains_key(scope)
            && let Some(oldest) = self
                .ttl_pins
                .iter()
                .min_by_key(|(_, pin)| pin.ts)
                .map(|(k, _)| k.clone())
        {
            self.ttl_pins.remove(&oldest);
        }
        self.ttl_pins.insert(
            scope.to_owned(),
            crate::sentence::TtlPin {
                text: text.to_owned(),
                ts: now_ts,
            },
        );
        self.invalidate_choice_snapshot();
    }

    /// 若当前 `scope` 命中未过期的 30 分钟 `TtlPin`，将该候选柔和提至自定义短语之后、常规候选之前。
    pub(crate) fn apply_ttl_pin(&self, items: &mut [crate::Candidate]) {
        self.apply_ttl_pin_at(items, Self::current_unix_secs());
    }

    pub(crate) fn apply_ttl_pin_at(&self, items: &mut [crate::Candidate], now_ts: i64) {
        if self.ttl_pins.is_empty() || self.english_mode || self.aux_filter().is_some() {
            return;
        }
        let scope = self.composition.scope();
        let Some(pin) = self.ttl_pins.get(scope).filter(|p| p.active_at(now_ts)) else {
            return;
        };
        let Some(pos) = items.iter().position(|c| c.text == pin.text) else {
            return;
        };
        let insert_at = items
            .iter()
            .take_while(|c| matches!(c.kind, crate::CandidateKind::Custom(n) if n > 0))
            .count();
        if pos > insert_at {
            let item = items[pos].clone();
            items[insert_at..=pos].rotate_right(1);
            items[insert_at] = item;
        }
    }

    /// 在用户提交候选时，用上一轮 `last_choice_scores` 对照原首位与重排首位更新影子质量闸。
    pub(crate) fn observe_rerank_gate(&self, committed: &str) {
        let scores = self.last_choice_scores.borrow();
        if scores.len() < 2 {
            return;
        }
        let total = |s: &choice::ChoiceScore| s.model + s.language_model + s.prior;
        let baseline_hit = scores[0].text == committed;
        let head_hit = scores
            .iter()
            .max_by(|a, b| total(a).total_cmp(&total(b)))
            .is_some_and(|best| best.text == committed);
        let mut gate = self.rerank_gate.get();
        gate.observe(baseline_hit, head_hit);
        self.rerank_gate.set(gate);
    }

    /// 方案组合正交分类：避免外部重复手写 `(self.phonetic, self.code.is_some())` 分支。
    pub fn scheme_profile(&self) -> SchemeProfile {
        match (self.phonetic, self.code.is_some()) {
            (false, true) => SchemeProfile::ShapeOnly,
            (true, true) => SchemeProfile::Mixed,
            _ => SchemeProfile::PhoneticOnly,
        }
    }

    /// 当前组句所处的唯一瞬态子模式；形码规则仅在 [`ComposeSubMode::Normal`] 下生效。
    pub fn compose_sub_mode(&self) -> ComposeSubMode {
        if self.in_aux() {
            return ComposeSubMode::AuxFilter;
        }
        if self.expression_mode() {
            return ComposeSubMode::Expression;
        }
        if self.question_mode() {
            return ComposeSubMode::Question;
        }
        if self.raw_mode() {
            return ComposeSubMode::Raw;
        }
        if self.in_symbol_guide() {
            return ComposeSubMode::SymbolGuide;
        }
        if self.in_semicolon_phrase() {
            return ComposeSubMode::SemicolonPhrase;
        }
        let text = self.composition.text();
        if self.wubi_temp_pinyin(text).is_some() || self.custom_reverse_route(text).is_some() {
            return ComposeSubMode::ReverseLookup;
        }
        ComposeSubMode::Normal
    }

    /// 统一清理瞬态子模式状态，确保方案切换 / 清空缓冲 / 轴切换不残留辅码或分段选择态。
    pub(in crate::engine) fn reset_transient_submode(&mut self) {
        self.active_rime_choices = None;
        self.ding_42_selection = None;
        self.delimiter_single_first = false;
        self.clear_aux();
    }

    /// 混输拼音保护（Mixed Pinyin Guard）：当前缓冲区是合法拼音/双拼前缀时，
    /// 禁止形码 `mixed_top` / `mixed_auto_commit` 误判截断或抢先顶出（如 `jianma` → `jianm`）。
    pub(in crate::engine) fn is_valid_pinyin_prefix(&self, scope: &str) -> bool {
        if scope.is_empty() || self.zhuyin {
            return false;
        }
        if self.shuangpin.is_some() {
            return self
                .decode(scope)
                .is_some_and(|decoded| decoded.tail().is_empty() && !decoded.pinyin().is_empty());
        }
        if let Ok((segs, tail)) = self.segment_longest_prefix(scope) {
            let tail_ok = tail.is_empty() || crate::parser::is_syllable_prefix(tail);
            if !tail_ok {
                return false;
            }
            if segs.is_empty() {
                return crate::parser::is_syllable_prefix(tail);
            }
            crate::parser::is_syllable_prefix(scope)
                || segs
                    .iter()
                    .any(|seg| seg.syllables.iter().any(|s| s.complete))
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests;
