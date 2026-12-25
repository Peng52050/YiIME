//! 本地模型后台加载器：支持取消令牌、串行加载门闩（防止切模型时双份内存重叠）与微擎/知意/含章三类模型预热。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use yiime_core::ChoiceModel;
use yiime_core::sentence::SentenceScorer;
use yiime_neural::zhiyi::ChoiceScorer;
use yiime_neural::{CharScorer, NeuralError, P2cScorer};
use yiime_platform::LocalModelConfig;

use super::files::ModelFiles;
use super::loaded::LoadedModel;

/// 进行中的模型加载任务。
pub struct ModelLoader {
    result: Receiver<Result<LoadedModel, NeuralError>>,
    cancelled: Arc<AtomicBool>,
}

/// 轮询结果。
pub enum PollLoaded {
    Pending,
    Done(Result<LoadedModel, NeuralError>),
    Gone,
}

impl ModelLoader {
    pub fn spawn(files: ModelFiles, config: &LocalModelConfig) -> Option<Self> {
        yiime_neural::set_inference_threads(config.effective_threads());
        Self::spawn_with_token(files, Arc::new(AtomicBool::new(false)))
    }

    pub fn spawn_with_token(files: ModelFiles, cancelled: Arc<AtomicBool>) -> Option<Self> {
        let (tx, result) = channel();
        let cancel = Arc::clone(&cancelled);
        let spawned = std::thread::Builder::new()
            .name("yima-model-load".to_owned())
            .spawn(move || {
                static LOAD_GATE: Mutex<()> = Mutex::new(());
                let _guard = LOAD_GATE
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                let Some(outcome) = load_with_cancel(&files, &cancel) else {
                    return;
                };
                if cancel.load(Ordering::Acquire) {
                    drop(outcome);
                    return;
                }
                let _ = tx.send(outcome);
            });
        match spawned {
            Ok(_) => Some(Self { result, cancelled }),
            Err(error) => {
                tracing::warn!(%error, "failed to spawn local model loader thread");
                None
            }
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn poll(&self) -> PollLoaded {
        if self.cancelled.load(Ordering::Acquire) {
            return PollLoaded::Gone;
        }
        match self.result.try_recv() {
            Ok(result) => PollLoaded::Done(result),
            Err(TryRecvError::Empty) => PollLoaded::Pending,
            Err(TryRecvError::Disconnected) => PollLoaded::Gone,
        }
    }
}

impl Drop for ModelLoader {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn load_with_cancel(
    files: &ModelFiles,
    cancel: &AtomicBool,
) -> Option<Result<LoadedModel, NeuralError>> {
    if cancel.load(Ordering::Acquire) {
        return None;
    }
    let started = std::time::Instant::now();
    let loaded = match files {
        ModelFiles::Sentence(path) => load_sentence(path, cancel),
        ModelFiles::Msime { file } => load_msime(file, cancel),
        ModelFiles::Zhiyi { dir } => load_zhiyi(dir, cancel),
    }?;
    if let Ok((_, kind)) = &loaded {
        let path = match files {
            ModelFiles::Sentence(path) => path,
            ModelFiles::Msime { file } => file,
            ModelFiles::Zhiyi { dir } => dir,
        };
        tracing::info!(
            path = %path.display(),
            kind,
            total_ms = started.elapsed().as_millis(),
            "local neural model loaded and warmed up"
        );
    }
    Some(loaded.map(|(model, _)| model))
}

fn load_sentence(
    path: &std::path::Path,
    cancel: &AtomicBool,
) -> Option<Result<(LoadedModel, &'static str), NeuralError>> {
    let scorer = match CharScorer::load(path) {
        Ok(scorer) => scorer,
        Err(error) => return Some(Err(error)),
    };
    if cancel.load(Ordering::Acquire) {
        return None;
    }
    if scorer.vocab().sep().is_some() {
        let p2c = P2cScorer::new(scorer).expect("P2C vocab checked above");
        if let Err(error) = p2c.0.score_p2c("ni", &["你"]) {
            return Some(Err(error));
        }
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        Some(Ok((
            LoadedModel::Sentence(Box::new(p2c) as Box<dyn SentenceScorer>),
            "hanzhang-tongbian",
        )))
    } else {
        if let Err(error) = scorer.score("", &["的"]) {
            return Some(Err(error));
        }
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        Some(Ok((
            LoadedModel::Sentence(Box::new(scorer) as Box<dyn SentenceScorer>),
            "hanzhang-zhiwei",
        )))
    }
}

fn load_msime(
    file: &std::path::Path,
    cancel: &AtomicBool,
) -> Option<Result<(LoadedModel, &'static str), NeuralError>> {
    let reranker = match yiime_neural::msime::MsimeReranker::open(file) {
        Ok(reranker) => reranker,
        Err(error) => return Some(Err(error)),
    };
    if cancel.load(Ordering::Acquire) {
        return None;
    }
    let _ = reranker.score("", &[0], &["你好", "拟好"]);
    if cancel.load(Ordering::Acquire) {
        return None;
    }
    Some(Ok((
        LoadedModel::Choice(Arc::new(reranker) as Arc<dyn ChoiceModel>),
        "msime",
    )))
}

fn load_zhiyi(
    dir: &std::path::Path,
    cancel: &AtomicBool,
) -> Option<Result<(LoadedModel, &'static str), NeuralError>> {
    let scorer = match ChoiceScorer::load(dir) {
        Ok(scorer) => scorer,
        Err(error) => return Some(Err(error)),
    };
    if cancel.load(Ordering::Acquire) {
        return None;
    }
    let typed = scorer.letter_units("ni");
    if let Err(error) = scorer.score("", &typed, &["ni", "nin"]) {
        return Some(Err(error));
    }
    if cancel.load(Ordering::Acquire) {
        return None;
    }
    Some(Ok((
        LoadedModel::Choice(Arc::new(scorer) as Arc<dyn ChoiceModel>),
        "zhiyi",
    )))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::{ModelLoader, PollLoaded};
    use crate::host::model::files::ModelFiles;

    #[test]
    fn cancellation_stops_loader_immediately() {
        let cancel = Arc::new(AtomicBool::new(true));
        let loader = ModelLoader::spawn_with_token(
            ModelFiles::Zhiyi {
                dir: std::env::temp_dir().join("yiime-macos-loader-missing"),
            },
            Arc::clone(&cancel),
        )
        .expect("spawn loader");
        assert!(matches!(loader.poll(), PollLoaded::Gone));
        assert!(cancel.load(Ordering::Acquire));
    }
}
