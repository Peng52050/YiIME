//! `Trellis` 7 站可选零分配脱敏追踪（`StepTrace`｜严禁记录用户输入原文）。

/// 7 站输入管线固定站点编号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum StepStage {
    InputAtom = 1,
    PatternGrammar = 2,
    Projection = 3,
    GraphSearch = 4,
    HardFilter = 5,
    RankMerge = 6,
    CommitPlan = 7,
}

/// 单站耗时与规模摘要（不含任何明文输入/候选内容）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepRecord {
    pub stage: StepStage,
    pub elapsed_us: u32,
    pub items_in: u32,
    pub items_out: u32,
}

/// 一拍请求的 7 站真值快照。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipelineStepTrace {
    pub request_id: u64,
    pub records: Vec<StepRecord>,
}

/// 零热路径开销采集器：关闭时不分配任何 `Vec`。
#[derive(Debug, Default)]
pub struct TraceCollector {
    enabled: bool,
    current: Option<PipelineStepTrace>,
}

impl TraceCollector {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            current: None,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn begin(&mut self, request_id: u64) {
        if self.enabled {
            self.current = Some(PipelineStepTrace {
                request_id,
                records: Vec::with_capacity(7),
            });
        }
    }

    pub fn record(&mut self, stage: StepStage, elapsed_us: u32, items_in: u32, items_out: u32) {
        if let Some(trace) = &mut self.current {
            trace.records.push(StepRecord {
                stage,
                elapsed_us,
                items_in,
                items_out,
            });
        }
    }

    pub fn finish(&mut self) -> Option<PipelineStepTrace> {
        self.current.take()
    }
}

impl crate::Engine {
    pub fn aux_lock(&self) -> &super::aux_lock::AuxLockState {
        &self.wave_bw.aux_lock
    }

    pub fn aux_lock_mut(&mut self) -> &mut super::aux_lock::AuxLockState {
        &mut self.wave_bw.aux_lock
    }

    pub fn lexicon_rank_policy(&self) -> super::lexicon_role::LexiconRankPolicy {
        self.wave_bw.lexicon_rank_policy
    }

    pub fn set_lexicon_rank_policy(&mut self, policy: super::lexicon_role::LexiconRankPolicy) {
        self.wave_bw.lexicon_rank_policy = policy;
    }

    /// 兼容保留的配置镜像字段：`setup/mod.rs` 已将 `InputGraph` 设为双拼唯一解码主干（`WCL.8`）。
    pub fn set_input_graph_decoder_enabled(&mut self, enabled: bool) {
        self.wave_bw.input_graph_decoder = enabled;
    }

    pub fn input_graph_decoder_enabled(&self) -> bool {
        self.wave_bw.input_graph_decoder
    }

    pub fn set_trellis_aux_lock_enabled(&mut self, enabled: bool) {
        self.wave_bw.trellis_aux_lock = enabled;
        if !enabled {
            self.wave_bw.aux_lock.clear();
        }
    }

    pub fn trellis_aux_lock_enabled(&self) -> bool {
        self.wave_bw.trellis_aux_lock
    }

    pub fn set_step_trace_enabled(&mut self, enabled: bool) {
        self.wave_bw.step_trace_enabled = enabled;
        if !enabled {
            self.wave_bw.last_step_trace.borrow_mut().take();
        }
    }

    pub fn step_trace_enabled(&self) -> bool {
        self.wave_bw.step_trace_enabled
    }

    pub fn last_step_trace(&self) -> Option<PipelineStepTrace> {
        self.wave_bw.last_step_trace.borrow().clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::engine) fn record_step_trace_if_enabled(
        &self,
        request_id: u64,
        input_len: usize,
        candidate_count: usize,
        path_count: usize,
        parse_us: u64,
        lookup_us: u64,
        rank_us: u64,
        post_us: u64,
    ) {
        if !self.wave_bw.step_trace_enabled {
            return;
        }
        let mut c = TraceCollector::new(true);
        c.begin(request_id);
        let in_n = input_len.min(u32::MAX as usize) as u32;
        let out_n = candidate_count.min(u32::MAX as usize) as u32;
        let p_n = path_count.min(u32::MAX as usize) as u32;
        c.record(StepStage::InputAtom, 0, in_n, in_n);
        c.record(StepStage::PatternGrammar, 0, in_n, in_n);
        c.record(StepStage::Projection, 0, in_n, p_n);
        c.record(
            StepStage::GraphSearch,
            parse_us.min(u32::MAX as u64) as u32,
            in_n,
            p_n,
        );
        c.record(
            StepStage::HardFilter,
            lookup_us.min(u32::MAX as u64) as u32,
            p_n,
            out_n,
        );
        c.record(
            StepStage::RankMerge,
            rank_us.min(u32::MAX as u64) as u32,
            out_n,
            out_n,
        );
        c.record(
            StepStage::CommitPlan,
            post_us.min(u32::MAX as u64) as u32,
            out_n,
            out_n,
        );
        *self.wave_bw.last_step_trace.borrow_mut() = c.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_trace_collector_records_nothing() {
        let mut c = TraceCollector::new(false);
        c.begin(1);
        c.record(StepStage::Projection, 10, 2, 4);
        assert!(c.finish().is_none());

        let mut on = TraceCollector::new(true);
        on.begin(42);
        on.record(StepStage::GraphSearch, 120, 10, 32);
        let t = on.finish().unwrap();
        assert_eq!(t.request_id, 42);
        assert_eq!(t.records.len(), 1);
    }

    #[test]
    fn trellis_runtime_state_resets_transient_and_records_opt_in_trace() {
        let dict = yiime_dictionary::Dictionary::parse("").unwrap();
        let mut engine = crate::Engine::new(dict);
        engine.enter_sentence_word_edit(3);
        engine
            .aux_lock_mut()
            .confirm_slot(crate::engine::aux_lock::LockedSlot {
                atom_id: 0,
                span_start: 0,
                span_end: 2,
                ch: '你',
                reading: "ni".to_owned(),
                table_ver: 1,
            });
        assert!(!engine.aux_lock().is_empty());
        engine.clear();
        assert_eq!(engine.sentence_word_cursor(), None);
        assert!(engine.aux_lock().is_empty());

        engine.record_step_trace_if_enabled(1, 2, 5, 1, 10, 20, 30, 5);
        assert!(engine.last_step_trace().is_none());

        engine.set_step_trace_enabled(true);
        engine.record_step_trace_if_enabled(7, 4, 9, 2, 12, 24, 36, 8);
        let trace = engine.last_step_trace().expect("step trace recorded");
        assert_eq!(trace.request_id, 7);
        assert_eq!(trace.records.len(), 7);
        assert_eq!(
            engine.lexicon_rank_policy(),
            crate::engine::lexicon_role::LexiconRankPolicy::default()
        );
        assert!(engine.input_graph_decoder_enabled());
        assert!(!engine.trellis_aux_lock_enabled());
        engine.set_input_graph_decoder_enabled(false);
        assert!(!engine.input_graph_decoder_enabled());
        engine.set_input_graph_decoder_enabled(true);
        assert!(engine.input_graph_decoder_enabled());
        engine.set_trellis_aux_lock_enabled(true);
        assert!(engine.trellis_aux_lock_enabled());
        engine.set_step_trace_enabled(false);
        assert!(engine.last_step_trace().is_none());
    }
}
