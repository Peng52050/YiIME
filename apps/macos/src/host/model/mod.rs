//! 本地整句与选词重排模型：后台加载（支持微擎 4M/25M、知意、含章·通变）、空闲休眠与恢复热唤醒、停顿重排。
//!
//! 按键回调里永远只跑词级模型；模型的意见在停键后请求、二三十毫秒后到，只换候选窗口里的整句候选，
//! 用户翻过页或动过高亮就不打扰。前文优先用应用里光标前的文字，应用给不出退回本会话历史。

mod files;
mod loaded;
mod loader;
mod power;
mod rescore_monitor;

use std::time::{Duration, Instant};

use yiime_core::ChoiceTier;
use yiime_platform::{LocalModelConfig, ZhiyiTier};

pub(super) use files::ModelDirs;
pub(super) use loader::{ModelLoader, PollLoaded};
pub(super) use power::PowerObserver;
pub(super) use rescore_monitor::RescoreMonitor;

use super::*;

impl Host {
    /// 构建三级模型搜索目录（`user/models > downloads/models > Resources/models`）。
    pub(super) fn build_model_dirs() -> ModelDirs {
        ModelDirs {
            user_models: paths::user_models_dir(),
            downloaded: paths::downloaded_models_dir(),
            bundled: paths::bundled_models_dir(),
        }
    }

    /// 纯形码仅在启用 `msime` 字级模型 + `sentence_input` 时允许保留重排。
    pub(super) fn allows_local_model_for_scheme(&self, wanted: &LocalModelConfig) -> bool {
        if !self.engine.uses_shape_only() {
            return true;
        }
        self.settings.config().general.sentence_input && wanted.zhiyi_model.starts_with("msime-")
    }

    /// 在后台线程加载选的模型并预热，加载完由 [`Self::attach_loaded_model`] 接上。
    pub(super) fn load_local_model(&mut self, wanted: &LocalModelConfig) {
        if !self.allows_local_model_for_scheme(wanted)
            || self.model_loader.is_some()
            || self.engine.has_sentence_scorer()
            || self.engine.has_choice_model()
        {
            return;
        }
        let Some(files) = self.model_dirs.resolve(wanted) else {
            return;
        };
        if let Some(loader) = ModelLoader::spawn(files, wanted) {
            self.model_loader = Some(loader);
            self.model_hibernated = false;
            self.rescore.watch_loading();
        }
    }

    /// 击键活跃时刷新活动时间；若此前因空闲休眠卸载了模型，异步热唤醒。
    pub fn note_activity(&mut self) {
        self.last_activity = Instant::now();
        if self.model_hibernated {
            self.model_hibernated = false;
            if let Some(model) = self.applied_model.clone()
                && model.enabled
            {
                tracing::info!("waking hibernated local neural model on keystroke");
                self.load_local_model(&model);
            }
        }
    }

    /// 空闲超过 `[model] idle_unload_minutes` 且未组句时休眠卸载神经模型释放内存。
    pub(super) fn maybe_hibernate_local_model(&mut self) {
        if !self.engine.composition().is_empty() || self.model_hibernated {
            return;
        }
        let Some(model) = self.applied_model.as_ref() else {
            return;
        };
        if !model.enabled || model.idle_unload_minutes == 0 {
            return;
        }
        // 微擎 4M 极轻，常驻免休眠（对齐 Windows v1.2.2）
        if model.zhiyi_model == "msime-4m" {
            return;
        }
        let idle = Duration::from_secs(u64::from(model.idle_unload_minutes) * 60);
        if self.last_activity.elapsed() >= idle
            && (self.engine.has_sentence_scorer()
                || self.engine.has_choice_model()
                || self.model_loader.is_some())
        {
            tracing::info!(
                idle_minutes = model.idle_unload_minutes,
                "hibernating local neural model after idle timeout"
            );
            self.unload_local_model();
            self.model_hibernated = true;
        }
    }

    /// 加载线程有结果了就接到 Engine 上；每次查询和加载定时器都会看一眼，不阻塞。
    pub fn attach_loaded_model(&mut self) {
        let Some(loader) = &self.model_loader else {
            self.rescore.stop_watching();
            return;
        };
        match loader.poll() {
            PollLoaded::Pending => {}
            PollLoaded::Done(Ok(loaded)) => {
                match loaded {
                    loaded::LoadedModel::Sentence(scorer) => {
                        self.engine.set_async_sentence_scorer(Some(scorer))
                    }
                    loaded::LoadedModel::Choice(model) => self.engine.set_choice_model(Some(model)),
                }
                self.model_loader = None;
                self.rescore.stop_watching();
                self.refresh_choice_tier();
                let version = self.version.clone();
                self.engine.log_session(&version, "macos");
                self.rescore_current_round();
            }
            PollLoaded::Done(Err(error)) => {
                tracing::warn!(%error, "local neural model load failed; running without reranking");
                self.model_loader = None;
                self.rescore.stop_watching();
            }
            PollLoaded::Gone => {
                self.model_loader = None;
                self.rescore.stop_watching();
            }
        }
    }

    /// 模型接上时用户正在组句：补一轮重排。
    fn rescore_current_round(&mut self) {
        if self.engine.composition().is_empty()
            || self.translation.is_some()
            || self.session.page != 0
            || self.session.navigated
        {
            return;
        }
        if self.engine.query().is_ok() {
            tracing::info!("model attached during active composition; scheduling rescore");
            self.schedule_rescoring();
        }
    }

    /// 模型还在后台加载。
    pub fn model_loading(&self) -> bool {
        self.model_loader.is_some()
    }

    /// 卸掉模型（配置关掉或休眠）；立即置位取消令牌释放句柄。
    pub(super) fn unload_local_model(&mut self) {
        if let Some(loader) = self.model_loader.take() {
            loader.cancel();
        }
        self.engine.set_async_sentence_scorer(None);
        self.engine.set_choice_model(None);
        self.rescore.stop_watching();
        self.rescore.stop();
        yiime_neural::release_inference_pool();
    }

    /// 每次查询之后：有整句路径等着打分就起防抖计时。
    pub fn schedule_rescoring(&mut self) {
        if self.engine.rescoring_pending() {
            self.rescore.schedule();
        }
    }

    /// 按当前配置与 macOS 电源 / 低电量状态刷新知意实际档位（单阶段模型固定均衡档）。
    pub fn refresh_choice_tier(&mut self) {
        if self.engine.choice_model_is_single_stage() {
            self.last_resolved_tier = None;
            self.engine.set_choice_tier(ChoiceTier::Balanced);
            return;
        }
        let Some(model) = self.applied_model.as_ref() else {
            return;
        };
        if model.zhiyi_tier != ZhiyiTier::Auto {
            self.last_resolved_tier = None;
            self.engine.set_choice_tier(model.zhiyi_tier.choice_tier());
            return;
        }
        let on_battery = power::on_battery();
        let low_power = power::low_power_mode();
        let resolved = ZhiyiTier::Auto.resolve(on_battery, low_power);
        self.engine.set_choice_tier(resolved);
        if self.last_resolved_tier != Some(resolved) {
            self.last_resolved_tier = Some(resolved);
            tracing::info!(
                ?resolved,
                on_battery,
                low_power,
                "zhiyi auto tier updated from power state"
            );
        }
    }

    /// 按 `[model] max_context_chars` 裁剪传给本地模型的前文。
    pub fn trim_rescoring_context(&self, text: Option<String>) -> Option<String> {
        let limit = self
            .applied_model
            .as_ref()
            .map_or(192, |model| model.max_context_chars);
        if limit == 0 {
            return Some(String::new());
        }
        let text = text?;
        if text.is_empty() {
            return None;
        }
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= limit {
            Some(text)
        } else {
            Some(chars[chars.len() - limit..].iter().collect())
        }
    }

    /// 防抖到点：把攒着的整句路径送去后台，开始轮询。
    pub fn start_rescoring(&mut self) {
        if self.engine.composition().is_empty() {
            self.rescore.stop();
            return;
        }
        if self.engine.request_rescoring() {
            self.rescore.start_polling();
        }
    }

    /// 轮询到点：分回来了就重查一次、重画当前页；用户已翻页或动过高亮就只留着分不动画面。
    pub fn poll_rescoring(&mut self) {
        if self.engine.composition().is_empty() || self.translation.is_some() {
            self.rescore.stop();
            return;
        }
        if !self.engine.poll_rescoring() {
            if self.rescore.expired() {
                tracing::debug!("local model rescoring timed out for this round");
                self.rescore.stop();
            }
            return;
        }
        self.rescore.stop();
        if self.session.page != 0 || self.session.navigated || self.engine.symbol_panel().is_some()
        {
            return;
        }
        let Ok(mut query) = self.engine.query() else {
            return;
        };
        self.engine.annotate(&mut query.candidates);
        let preedit = Preedit::from_marked(&query.marked_segments(), query.segments_cursor());
        let cloud = self.session.layout.cloud().to_vec();
        let candidates = std::mem::take(&mut query.candidates.items);
        self.reset_session(preedit, candidates);
        self.session.spelling = Some(query);
        // 高亮回到首选，切法不变；非内嵌模式下冻结行内 preedit，只刷新窗口与带调拼音（Wave BB）。
        self.follow_highlight();
        if !cloud.is_empty() {
            self.session.layout.set_cloud(cloud);
        }
        self.render();
        self.schedule_rescoring();
    }
}
