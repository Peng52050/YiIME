//! `WBX.6`: 后台异步模型与推理线程池回收器（`ModelReaper`）。
//!
//! 避免在主路由（Router）线程的方案切换热路径上同步释放 Rayon 线程池、
//! 触发 `HeapCompact` 或 `SetProcessWorkingSetSizeEx(..., usize::MAX, usize::MAX, ...)` 造成抖动与卡顿。
//! 携带单调代际号 `generation`：若在卸载后立刻又发起了新模型加载，队列中过期的线程池释放任务会被自动跳过。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};

use super::ModelLoader;

enum ReapJob {
    ReleaseInferencePool {
        epoch: u64,
    },
    DropLoader(ModelLoader),
    #[cfg(test)]
    Callback(Box<dyn FnOnce() + Send + 'static>),
}

/// 进程/路由级后台模型资源异步回收句柄（按需懒启动单线程 `yiime-model-reaper`）。
#[derive(Default)]
pub(crate) struct ModelReaper {
    generation: Arc<AtomicU64>,
    tx: Option<Sender<ReapJob>>,
}

impl ModelReaper {
    /// 递增代际号，使所有尚未执行的过期线程池回收任务自动失效。
    pub(super) fn cancel_pending_pool_release(&self) -> u64 {
        self.generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    /// 排程异步释放 `yiime-neural` 推理线程池（不阻塞 Router 线程）。
    pub(super) fn schedule_pool_release(&mut self) {
        let epoch = self.cancel_pending_pool_release();
        self.send(ReapJob::ReleaseInferencePool { epoch });
    }

    /// 将已取消的 `ModelLoader` 移交后台线程析构。
    pub(super) fn reap_loader(&mut self, loader: ModelLoader) {
        self.send(ReapJob::DropLoader(loader));
    }

    #[cfg(test)]
    pub(super) fn enqueue_for_test(&mut self, f: impl FnOnce() + Send + 'static) {
        self.send(ReapJob::Callback(Box::new(f)));
    }

    #[cfg(test)]
    pub(super) fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    fn send(&mut self, job: ReapJob) {
        let pending = if let Some(tx) = &self.tx {
            match tx.send(job) {
                Ok(()) => return,
                Err(err) => err.0,
            }
        } else {
            job
        };
        // 线程尚未启动或已退出：重新懒启动单槽回收线程。
        let (tx, rx) = channel::<ReapJob>();
        let generation = Arc::clone(&self.generation);
        let spawned = std::thread::Builder::new()
            .name("yiime-model-reaper".to_owned())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match job {
                        ReapJob::ReleaseInferencePool { epoch } => {
                            if generation.load(Ordering::Acquire) == epoch {
                                yiime_neural::release_inference_pool();
                            } else {
                                tracing::debug!(
                                    epoch,
                                    current = generation.load(Ordering::Acquire),
                                    "跳过已过期的推理线程池异步释放任务"
                                );
                            }
                        }
                        ReapJob::DropLoader(loader) => drop(loader),
                        #[cfg(test)]
                        ReapJob::Callback(f) => f(),
                    }));
                }
            });
        match spawned {
            Ok(_) => {
                let _ = tx.send(pending);
                self.tx = Some(tx);
            }
            Err(error) => {
                // 极端资源耗尽无法起线程时直接丢弃（仅记录警告，不触发 HeapCompact / WorkingSet 抖动）。
                tracing::warn!(%error, "启动 yiime-model-reaper 线程失败，退化为就地回收");
                self.tx = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn reaper_runs_jobs_on_background_thread_and_bumps_generation() {
        let mut reaper = ModelReaper::default();
        let (done_tx, done_rx) = mpsc::channel();
        let caller_id = std::thread::current().id();
        reaper.enqueue_for_test(move || {
            let name = std::thread::current().name().unwrap_or("").to_owned();
            let worker_id = std::thread::current().id();
            let _ = done_tx.send((name, worker_id));
        });
        let (name, worker_id) = done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("reaper job should execute");
        assert_eq!(name, "yiime-model-reaper");
        assert_ne!(worker_id, caller_id);

        let g0 = reaper.current_generation();
        reaper.schedule_pool_release();
        let g1 = reaper.current_generation();
        assert!(g1 > g0);
        let g2 = reaper.cancel_pending_pool_release();
        assert!(g2 > g1);
    }
}
