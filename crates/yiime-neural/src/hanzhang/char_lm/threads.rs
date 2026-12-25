//! 模型推理专用的线程池：Q8 矩阵乘与 candle 的 CPU 算子都走 rayon，缺省的全局池有几个逻辑核开几个线程，
//! 一次只算一两百毫秒的小模型摊到二十个线程上并不更快，多出来的 CPU 几乎全是线程空转等活。

use std::sync::{
    Arc, RwLock,
    atomic::{AtomicUsize, Ordering},
};

use rayon::{ThreadPool, ThreadPoolBuilder};

static OVERRIDE_THREADS: AtomicUsize = AtomicUsize::new(0);
static POOL: RwLock<Option<(usize, Arc<ThreadPool>)>> = RwLock::new(None);

/// 设置本地神经模型推理线程数（`None` 恢复自动 / `YIMA_NEURAL_THREADS`）。
pub fn set_inference_threads(threads: Option<usize>) {
    OVERRIDE_THREADS.store(threads.map_or(0, |n| n.clamp(1, 8)), Ordering::Relaxed);
}

fn default_max_threads(available: usize) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        // WBC.3: 预留至少 1 个物理核给 Router 按键主线程与宿主 UI 线程，自动上限收紧为 1..=3，
        // 避免后台神经推理抢占 CPU 导致 TSF 轮询/击键超时。
        let physical = if available >= 4 {
            (available / 2).max(1)
        } else {
            available.max(1)
        };
        physical.saturating_sub(1).clamp(1, 3).min(available.max(1))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        // Apple Silicon 等大核同样预留主线程核心，最多 3 线程。
        available
            .saturating_sub(1)
            .clamp(1, 3)
            .min(available.max(1))
    }
}

#[cfg(windows)]
fn lower_current_thread_priority() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut core::ffi::c_void;
        fn SetThreadPriority(hThread: *mut core::ffi::c_void, nPriority: i32) -> i32;
    }
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
    // SAFETY: SetThreadPriority on the current thread handle is always safe.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(not(windows))]
fn lower_current_thread_priority() {}

fn target_threads(available: usize) -> usize {
    let configured = OVERRIDE_THREADS.load(Ordering::Relaxed);
    if configured >= 1 {
        return configured.min(available);
    }
    if let Ok(val) = std::env::var("YIMA_NEURAL_THREADS")
        && let Ok(n) = val.parse::<usize>()
        && n >= 1
    {
        return n.min(available);
    }
    default_max_threads(available)
}

/// 释放模型推理线程池（在模型关闭或卸载时回收线程与栈内存）。
pub fn release_inference_pool() {
    if let Ok(mut guard) = POOL.write() {
        *guard = None;
    }
}

/// 在推理线程池里跑 `work`（并将当前请求的取消令牌透传到池线程）；池建不起来就在当前线程跑。
pub(crate) fn install<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    let wanted = target_threads(available).max(1);
    let cancel = yiime_core::sentence::current_cancel_token();
    let run = move || {
        let _guard = yiime_core::sentence::install_cancel_token(cancel);
        work()
    };
    if let Ok(guard) = POOL.read()
        && let Some((n, pool)) = guard.as_ref()
        && *n == wanted
    {
        let pool = Arc::clone(pool);
        drop(guard);
        return pool.install(run);
    }
    let pool = if let Ok(mut guard) = POOL.write() {
        if let Some((n, existing)) = guard.as_ref()
            && *n == wanted
        {
            Some(Arc::clone(existing))
        } else {
            ThreadPoolBuilder::new()
                .num_threads(wanted)
                .thread_name(|index| format!("neural-{index}"))
                .start_handler(|_| lower_current_thread_priority())
                .build()
                .ok()
                .map(|built| {
                    let arc = Arc::new(built);
                    *guard = Some((wanted, Arc::clone(&arc)));
                    arc
                })
        }
    } else {
        None
    };
    match pool {
        Some(pool) => pool.install(run),
        None => run(),
    }
}
