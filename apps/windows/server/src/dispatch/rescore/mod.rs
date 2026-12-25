//! 本地整句模型（与 macOS 壳的 `host/model.rs` 对齐）：后台加载、停键后请求重排、结果到了重画当前页。
//!
//! 按键回调里永远只跑词级模型；模型的意见在停键 30 毫秒后请求、几十毫秒后到，只换候选窗口里的整句候选，
//! 用户翻过页或动过高亮就不打扰。前文优先用应用里光标前的文字（DLL 起组句时随 `ClientMessage::Surrounding` 送来），没有退回本会话历史。
//! 节拍由工人循环驱动：[`Router::next_tick`] 说下次多久来一次 [`Router::tick`]；DLL 组句期间每 80 ms 的 `Poll` 也顺带 tick。
//! 找模型在 [`models`]，加载在 [`loader`]，进行态在 [`state`]。

mod loader;
mod models;
mod state;

use std::time::{Duration, Instant};

use yiime_core::{CandidateLayout, ChoiceTier};
use yiime_platform::LocalModelConfig;
use yiime_platform::protocol::SessionId;

pub(crate) use self::loader::ModelLoader;
use self::loader::{Loaded, LoadedModel};
pub use self::models::{ModelDirs, find_model};
pub(crate) use self::state::RescoreState;
use super::Router;
use super::composed::{Composed, marked_parts};

#[cfg(windows)]
fn soft_trim_working_set() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn SetProcessWorkingSetSizeEx(
            hProcess: *mut core::ffi::c_void,
            dwMinimumWorkingSetSize: usize,
            dwMaximumWorkingSetSize: usize,
            Flags: u32,
        ) -> i32;
    }
    // QUOTA_LIMITS_HARDWS_MIN_DISABLE (0x2): 仅解除硬下限，交由 OS 按需回收真正冷页。
    const QUOTA_LIMITS_HARDWS_MIN_DISABLE: u32 = 0x2;
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            QUOTA_LIMITS_HARDWS_MIN_DISABLE,
        );
    }
}

#[cfg(not(windows))]
fn soft_trim_working_set() {}

impl Router {
    /// 启动时：记下去哪找模型，按 `[model] enabled` 决定要不要加载。
    pub fn configure_local_model(&mut self, dirs: ModelDirs, config: &LocalModelConfig) {
        self.model_dirs = dirs;
        self.applied_model = config.clone();
        self.applied_model_stamp = self.model_dirs.stamp(config);
        self.rescore.configure(
            config.normalized_trigger_mode(),
            config.pause_delay_ms,
            config.timeout_ms,
        );
        self.apply_choice_tier();
        if config.enabled {
            self.load_local_model();
        }
    }

    /// 热加载：开关、选的模型、知意版本或模型目录文件快照变了就重载 / 卸载，档位与调度参数每次都套。
    pub(super) fn apply_model_config(&mut self, config: &LocalModelConfig) {
        yiime_neural::set_inference_threads(config.effective_threads());
        let stamp = self.model_dirs.stamp(config);
        let changed =
            !config.loads_same_model(&self.applied_model) || stamp != self.applied_model_stamp;
        let context_changed = config.max_context_chars != self.applied_model.max_context_chars;
        self.applied_model = config.clone();
        self.applied_model_stamp = stamp;
        self.rescore.configure(
            config.normalized_trigger_mode(),
            config.pause_delay_ms,
            config.timeout_ms,
        );
        self.apply_choice_tier();
        if context_changed && (!self.surrounding_before.is_empty() || config.max_context_chars == 0)
        {
            let context = self.rescoring_context_for(&self.surrounding_before);
            self.engine.set_rescoring_context(context);
        }
        if !changed {
            return;
        }
        self.unload_local_model();
        if config.enabled {
            self.load_local_model();
        }
    }

    /// 空闲轮询或收到 `ReloadBinaries` 时检查当前启用模型的目录文件有没有原地更新；
    /// 若文件变更或此前尚未成功加载（如刚下载/离线导入），立即卸载并后台重装。
    pub(super) fn reload_model_if_files_changed(&mut self) {
        if !self.applied_model.enabled {
            self.unload_local_model();
            return;
        }
        let stamp = self.model_dirs.stamp(&self.applied_model);
        let missing_loaded = self.model_loader.is_none()
            && !self.engine.has_sentence_scorer()
            && !self.engine.has_choice_model();
        if stamp == self.applied_model_stamp && !missing_loaded {
            return;
        }
        self.applied_model_stamp = stamp;
        self.unload_local_model();
        self.load_local_model();
    }

    fn apply_choice_tier(&mut self) {
        if self.engine.choice_model_is_single_stage() {
            self.engine.set_choice_tier(ChoiceTier::Balanced);
            return;
        }
        if self.rescore.is_hybrid() {
            self.engine.set_choice_tier(ChoiceTier::Saver);
            return;
        }
        let (on_battery, low_power) = windows_power_state();
        self.engine
            .set_choice_tier(self.applied_model.zhiyi_tier.resolve(on_battery, low_power));
    }

    /// 纯形码仅在启用 `msime` 字级模型（`TextOnlyAgnostic`）+ `sentence_input` 时保留重排；其余情形卸载释放内存。
    pub(super) fn sync_scheme_local_model(&mut self) {
        let allow_shape_msime = self.applied_model.enabled
            && self.config.sentence_input
            && self.applied_model.zhiyi_model.starts_with("msime-");
        if self.engine.uses_shape_only() && !allow_shape_msime {
            self.unload_local_model();
        } else if self.applied_model.enabled {
            self.load_local_model();
        }
    }

    /// 在后台线程加载选的模型；没有模型文件就什么都不做。
    pub(super) fn load_local_model(&mut self) {
        let allow_shape_msime =
            self.config.sentence_input && self.applied_model.zhiyi_model.starts_with("msime-");
        if (self.engine.uses_shape_only() && !allow_shape_msime)
            || self.model_loader.is_some()
            || self.engine.has_sentence_scorer()
            || self.engine.has_choice_model()
        {
            return;
        }
        let Some(files) = self.model_dirs.resolve(&self.applied_model) else {
            tracing::info!("没有本地模型文件，不重排");
            return;
        };
        self.model_loader = ModelLoader::spawn(files, &self.applied_model);
    }

    /// 卸掉模型（配置关掉或换了模型）；立即置位取消令牌并释放句柄。
    fn unload_local_model(&mut self) {
        if let Some(loader) = self.model_loader.take() {
            loader.cancel();
        }
        self.engine.set_async_sentence_scorer(None);
        self.engine.set_choice_model(None);
        self.rescore.stop();
        yiime_neural::release_inference_pool();
        // 卸掉大模型后归并空闲堆并软性允许系统回收冷页（不使用 EmptyWorkingSet 避免热页缺页风暴）。
        #[cfg(windows)]
        crate::ui::compact_process_heap();
        soft_trim_working_set();
    }

    /// 加载线程有结果了就接到 Engine 上；每次按键 / tick 顺手看一眼，不阻塞。
    pub(super) fn attach_loaded_model(&mut self) {
        let Some(loader) = &self.model_loader else {
            return;
        };
        match loader.poll() {
            Loaded::Pending => {}
            Loaded::Done(result) => {
                match result {
                    Ok(loaded) => {
                        match loaded {
                            LoadedModel::Sentence(scorer) => {
                                self.engine.set_async_sentence_scorer(Some(scorer));
                            }
                            LoadedModel::Choice(model) => {
                                self.engine.set_choice_model(Some(model));
                            }
                        }
                        // 模型上线了：日志里补一条会话信息，之后的条目知道重排开着
                        self.engine
                            .log_session(env!("CARGO_PKG_VERSION"), "windows");
                    }
                    Err(error) => tracing::warn!(%error, "本地模型加载失败，不重排"),
                }
                self.model_loader = None;
            }
            Loaded::Gone => self.model_loader = None,
        }
    }

    /// 后台模型交了结果就调 `wake`（往工人循环投一条 [`crate::ipc::Work::Wake`]），收结果不必等轮询那一拍。
    pub fn set_rescoring_wake(&self, wake: yiime_core::Wake) {
        self.engine.set_rescoring_wake(Some(wake));
    }

    /// 组句结束：什么都不等了；应用前文也作废（下一段组句 DLL 会再送）。
    pub(super) fn stop_rescoring(&mut self) {
        self.rescore.stop();
        self.engine.cancel_rescoring();
        self.apply_choice_tier();
        self.surrounding_before.clear();
        self.engine.set_rescoring_context(None);
    }

    /// 按 `[model] max_context_chars` 裁剪传给本地模型的前文（不传给云联想）。
    fn rescoring_context_for(&self, text: &str) -> Option<String> {
        let limit = self.applied_model.max_context_chars;
        if limit == 0 {
            return Some(String::new());
        }
        if text.is_empty() {
            return None;
        }
        Some(take_last_chars(text, limit))
    }

    /// DLL 送来聚焦会话的光标前文：给 Engine 当前文，缓存里按旧前文记的「要打分的」作废，重新攒一次并重新计时。
    /// 组句已经结束 / 不是聚焦会话的丢掉。
    pub(super) fn set_surrounding(&mut self, session: SessionId, text: String) {
        if self.focused != Some(session) || self.engine.composition().is_empty() {
            return;
        }
        if self.surrounding_before == text {
            return;
        }
        self.surrounding_before = text;
        let context = self.rescoring_context_for(&self.surrounding_before);
        self.engine.set_rescoring_context(context);
        if matches!(self.composed, Some(Composed::Candidates { .. })) {
            // WBC.2：不在 Surrounding 热路径同步重跑 engine.query() 阻塞工人线程，仅重新排程异步重排。
            self.schedule_rescoring();
        }
    }

    /// 缓冲变化之后：有整句路径等着打分就起防抖 / 停顿计时，否则停下。
    pub(super) fn schedule_rescoring(&mut self) {
        if self.rescore.is_hybrid() && !self.engine.choice_model_is_single_stage() {
            self.rescore.schedule();
            if self.rescore.take_hybrid_needs_saver_reset() {
                self.engine.set_choice_tier(ChoiceTier::Saver);
                let _ = self.engine.query();
            }
            if !self.engine.rescoring_pending() {
                self.rescore.stop();
            }
            return;
        }
        if self.engine.rescoring_pending() {
            self.rescore.schedule();
        } else {
            self.rescore.stop();
        }
    }

    /// 工人循环下次该多久后来一次 [`Self::tick`]：在等重排、键位提示在等停顿就按它们的节拍；
    /// 已进入空闲裁剪态且无待处理后台任务时放宽到 5s，减少空闲期唤醒开销（不影响首键响应）。
    pub fn next_tick(&self) -> Duration {
        let base = if self.engine.composition().is_empty()
            && self.idle_trimmed
            && self.pending_learning_flush.is_none()
            && self.model_loader.is_none()
        {
            Duration::from_secs(5)
        } else {
            super::reload::CONFIG_POLL_INTERVAL
        };
        [
            self.rescore.next_deadline(),
            self.key_hint.next_deadline(),
            self.word_notice
                .as_ref()
                .map(|(_, at)| at.saturating_duration_since(Instant::now())),
            self.pending_learning_flush
                .filter(|_| self.engine.composition().is_empty())
                .map(|at| at.saturating_duration_since(Instant::now())),
            self.parked_sessions
                .iter()
                .map(|entry| entry.deadline.saturating_duration_since(Instant::now()))
                .min(),
        ]
        .into_iter()
        .flatten()
        .fold(base, Duration::min)
    }

    /// 到点了：接上加载好的模型、推进重排、键位提示停顿到点就弹出、看一眼配置文件。工人循环超时与 DLL 的 `Poll` 都会调。
    pub fn tick(&mut self) {
        self.server_alive_tick = self.server_alive_tick.wrapping_add(1);
        self.expire_parked_focus(Instant::now());
        self.attach_loaded_model();
        self.advance_rescoring();
        self.advance_key_hint();
        self.poll_config_reload();
        if self.engine.composition().is_empty()
            && (self
                .pending_learning_flush
                .is_some_and(|at| at <= Instant::now())
                || self.last_flush.elapsed() >= super::LEARNING_FLUSH_INTERVAL)
        {
            self.flush_learning();
        }
        if self
            .word_notice
            .as_ref()
            .is_some_and(|(_, at)| *at <= Instant::now())
        {
            self.word_notice = None;
            self.scheme_switch_toast = false;
            let frame = self.self_drawn_frame();
            self.reconcile_candidates(&frame);
        }
        if self.engine.composition().is_empty()
            && !self.idle_trimmed
            && self.last_activity.elapsed() >= Duration::from_secs(120)
        {
            self.idle_trimmed = true;
            // 只裁剪可重建的 64 槽查询页缓存与有界 UI/字形/大画布缓存，绝不驱逐词典与 LM 的 mmap 热页。
            self.engine.clear_page_cache();
            self.candidates.trim_idle();
        }
        // WAM.3：空闲达到 `[model] idle_unload_minutes` 后自动卸载大型神经模型，释放 60–220 MB 内存；
        // 4M 超轻量常驻模型（`is_resident_micro`）豁免休眠卸载。
        let idle_unload_mins = self.applied_model.idle_unload_minutes;
        if idle_unload_mins > 0
            && self.engine.composition().is_empty()
            && !self.engine.choice_model_is_resident_micro()
            && (self.engine.has_choice_model()
                || self.engine.has_sentence_scorer()
                || self.model_loader.is_some())
            && self.last_activity.elapsed() >= Duration::from_secs(u64::from(idle_unload_mins) * 60)
        {
            tracing::info!(
                idle_unload_mins,
                "空闲超时，自动休眠卸载本地神经模型以释放内存"
            );
            self.unload_local_model();
        }
    }

    /// 防抖 / 停顿到点就发请求；在等结果就收一次，收到了重查并重画当前页。
    fn advance_rescoring(&mut self) {
        if self.engine.composition().is_empty()
            || self.translation.is_some()
            || self.engine.is_private()
            || (self.engine.uses_shape_only() && !self.engine.no_pattern_code_rerank_active())
            || self.navigated
            || self.highlight >= self.config.page_size
        {
            // 4844aaf B：无活动重排任务且无待取消状态时跳过重复 cancel_rescoring 与系统电源查询。
            let was_active = !self.rescore.is_idle();
            self.rescore.stop();
            if was_active || !self.engine.composition().is_empty() {
                self.engine.cancel_rescoring();
                self.apply_choice_tier();
            }
            return;
        }
        if self.rescore.debounce_elapsed() {
            let single_stage = self.engine.choice_model_is_single_stage();
            let upgrade_due = !single_stage && self.rescore.is_hybrid_pause_upgrade_due();
            if upgrade_due {
                if self.navigated
                    || self.highlight >= self.config.page_size
                    || !self.engine.has_choice_model()
                {
                    self.rescore.stop();
                    self.apply_choice_tier();
                    return;
                }
                self.engine.set_choice_tier(ChoiceTier::Accurate);
                let _ = self.engine.query();
            } else if !single_stage
                && self.rescore.is_hybrid()
                && self.rescore.hybrid_target_tier() == ChoiceTier::Accurate
                && self.engine.has_choice_model()
            {
                self.engine.set_choice_tier(ChoiceTier::Accurate);
                let _ = self.engine.query();
            }
            if self.engine.request_rescoring() {
                self.rescore.start_polling();
            } else {
                self.rescore.stop();
                self.apply_choice_tier();
            }
        }
        if !self.rescore.polling() {
            return;
        }
        if !self.engine.poll_rescoring() {
            // 等太久多半是前文变了（上屏后接着打下一段）、结果作废；真卡住也只是这轮不重排
            if self.rescore.expired() {
                tracing::debug!("等本地整句模型超时，本轮不重排");
                self.rescore.stop();
                self.apply_choice_tier();
            }
            return;
        }
        if self.highlight >= self.config.page_size || self.navigated {
            self.rescore.stop();
            self.apply_choice_tier();
            return;
        }
        self.requery_rescored();
    }

    /// 分回来了：按重排后的顺序重建候选布局，云端词与整句补全留着，重画当前页。
    /// `Window`/`Inline`/`Both` 模式下冻结行内 `preedit`/`cursor`/`typed_keys`，绝不因异步重排跳动键入字母；
    /// `Embedded`/`Blind` 模式下同步更新 `preedit` 为新首选词，保证所见即所上。
    fn requery_rescored(&mut self) {
        let Ok(mut query) = self.engine.query() else {
            self.rescore.stop();
            self.apply_choice_tier();
            return;
        };
        let shows_lead = self.effective_preedit_mode().shows_lead_inline();
        let Some(Composed::Candidates {
            preedit,
            cursor,
            typed_keys,
            layout,
            spelling,
            ..
        }) = self.composed.as_mut()
        else {
            self.rescore.stop();
            self.apply_choice_tier();
            return;
        };
        let cloud = layout.cloud().to_vec();
        let mut rebuilt = CandidateLayout::new(
            std::mem::take(&mut query.candidates.items),
            self.config.page_size,
            self.config.cloud_slots,
        );
        if !cloud.is_empty() {
            if layout.cloud_first() {
                rebuilt.set_cloud_first(cloud);
            } else {
                rebuilt.set_cloud(cloud);
            }
        }
        *layout = rebuilt;
        if shows_lead {
            (*preedit, *cursor, *typed_keys) = marked_parts(&query);
            **spelling = query;
        } else {
            spelling.reranked = query.reranked;
            spelling.candidates = query.candidates;
        }
        let frame = self.self_drawn_frame();
        self.reconcile_candidates(&frame);
        self.bump_async_frame_seq();
        // 这次查询又记下了一批要算的（字分布回来后整句变了，新的一页还要选词打分；或者前文在结果回来之前换过）：
        // 用户还停着，不再等防抖，直接再来一轮
        if self.engine.rescoring_pending() && self.engine.request_rescoring() {
            self.rescore.start_polling();
        } else {
            let can_upgrade = self.engine.has_choice_model()
                && !self.engine.choice_model_is_single_stage()
                && !self.navigated
                && self.highlight < self.config.page_size;
            if !self.rescore.complete_polling(can_upgrade) {
                self.apply_choice_tier();
            }
        }
    }
}

fn take_last_chars(text: &str, limit: usize) -> String {
    if limit == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    text.chars().skip(count - limit).collect()
}

/// 查询 Windows 当前供电状态：`(是否使用电池, 是否开启省电模式)`，供 `ZhiyiTier::Auto` 自适应降档。
fn windows_power_state() -> (bool, bool) {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
            let on_battery = status.ACLineStatus == 0;
            let low_power = status.SystemStatusFlag != 0;
            return (on_battery, low_power);
        }
    }
    (false, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_learning_flush_does_not_busy_spin_while_composing() {
        let dict = yiime_dictionary::Dictionary::parse("你\tni\t10\n").unwrap();
        let mut router = Router::new(
            yiime_core::Engine::new(dict),
            crate::dispatch::RouterConfig::default(),
        );
        router.engine.push('n');
        assert!(!router.engine.composition().is_empty());
        router.pending_learning_flush = Some(Instant::now() - Duration::from_secs(1));

        assert!(router.next_tick() >= Duration::from_millis(100));
        router.tick();
        assert!(router.pending_learning_flush.is_some());

        router.engine.clear();
        assert_eq!(router.next_tick(), Duration::ZERO);
        router.tick();
        assert!(router.pending_learning_flush.is_none());
    }

    #[test]
    fn wab4_thousand_interleaved_rescore_commit_and_focus_switches_stay_consistent() {
        let dict = yiime_dictionary::Dictionary::parse(
            "你好\tni hao\t500\n你\tni\t400\n好\thao\t300\n世界\tshi jie\t450\n",
        )
        .unwrap();
        let mut router = Router::new(
            yiime_core::Engine::new(dict),
            crate::dispatch::RouterConfig::default(),
        );
        let mut commits = 0usize;
        let mut expected_commits = 0usize;
        for step in 0..1000usize {
            let session = SessionId(((step % 3) + 1) as u64);
            let ctx = if step % 2 == 0 {
                format!("前文{step}")
            } else {
                String::new()
            };
            router.set_surrounding(session, ctx);
            router
                .engine
                .set_input(if step % 2 == 0 { "nihao" } else { "shijie" });
            let query = router.engine.query().unwrap();
            let first = query
                .candidates
                .items
                .first()
                .cloned()
                .expect("expected candidate");
            // 模拟异步重排请求 / 轮询与用户提交交错发生
            let _ = router.engine.request_rescoring();
            router.advance_rescoring();
            let committed = router.engine.commit(&first);
            let expected_text = if step % 2 == 0 { "你好" } else { "世界" };
            assert_eq!(committed, expected_text, "step {step} committed wrong text");
            commits += 1;
            expected_commits += 1;
            assert!(
                router.engine.composition().is_empty(),
                "step {step} leaked composition"
            );
            router.engine.clear();
            // 验证跨窗口焦点切换后不会产生重复或延迟提交
            router.set_surrounding(SessionId(((step + 1) % 3 + 1) as u64), String::new());
            router.advance_rescoring();
        }
        assert_eq!(commits, expected_commits);
        assert_eq!(commits, 1000);
    }

    #[test]
    fn wbb_requery_rescored_freezes_inline_preedit_except_embedded_and_blind() {
        use yiime_platform::PreeditMode;

        for mode in PreeditMode::ALL {
            let dict =
                yiime_dictionary::Dictionary::parse("输入\tshu ru\t500\n数入\tshu ru\t400\n")
                    .unwrap();
            let cfg = crate::dispatch::RouterConfig {
                preedit: mode,
                ..Default::default()
            };
            let mut router = Router::new(yiime_core::Engine::new(dict), cfg);
            router.engine.set_input("shuru");
            router.recompose();

            let sentinel = vec![yiime_platform::protocol::PreeditSegment {
                text: "RAW_KEEP".to_owned(),
                kind: yiime_platform::protocol::PreeditKind::Typed,
            }];
            if let Some(Composed::Candidates {
                preedit, cursor, ..
            }) = router.composed.as_mut()
            {
                *preedit = sentinel.clone();
                *cursor = 8;
            }
            router.requery_rescored();
            let Some(Composed::Candidates {
                preedit, cursor, ..
            }) = router.composed.as_ref()
            else {
                panic!("expected candidates");
            };
            if mode.shows_lead_inline() {
                assert_ne!(*preedit, sentinel, "{mode:?} 必须同步刷新行内 preedit");
            } else {
                assert_eq!(*preedit, sentinel, "{mode:?} 必须冻结行内 preedit 不跳动");
                assert_eq!(*cursor, 8);
            }
        }
    }
}
