//! Windows Server 运行日志控制：支持 `off | error | info | debug` 四档与运行期 `reload::Layer` 热切换。
//!
//! 启动时为 `off` 且未设 `RUST_LOG` 时，不建 `logs/` 目录、不打开滚动文件、不启动 `non_blocking` 写线程；
//! 若运行中从 `info`/`debug`/`error` 切到 `off`，立即通过 `reload::Layer` 停写。

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::reload;
use yiime_core::QueryTrace;
use yiime_core::TraceMode;
use yiime_core::TracePolicy;
use yiime_platform::LogLevel;

static ENV_OVERRIDE: AtomicBool = AtomicBool::new(false);
static FILTER_HANDLE: OnceLock<reload::Handle<EnvFilter, tracing_subscriber::Registry>> =
    OnceLock::new();

fn log_dir() -> Option<std::path::PathBuf> {
    let dir = yiime_platform::dirs::log_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// 初始化服务端日志。返回值需保留到进程退出以冲刷缓冲。
pub fn init(level: LogLevel) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    use tracing_subscriber::prelude::*;

    let env_filter = EnvFilter::try_from_default_env().ok();
    let has_env =
        env_filter.is_some() && std::env::var_os("RUST_LOG").is_some_and(|v| !v.is_empty());
    ENV_OVERRIDE.store(has_env, Ordering::Relaxed);

    // 关键保障：`off` 且未设 RUST_LOG 时零目录、零文件、零后台写线程。
    if !has_env && level.is_off() {
        return None;
    }

    let initial = env_filter.unwrap_or_else(|| EnvFilter::new(level.filter_expr()));
    let (filter_layer, handle) = reload::Layer::new(initial);
    let _ = FILTER_HANDLE.set(handle);

    match log_dir() {
        Some(dir) => {
            let built = tracing_appender::rolling::RollingFileAppender::builder()
                .rotation(tracing_appender::rolling::Rotation::DAILY)
                .filename_prefix("server")
                .filename_suffix("log")
                .max_log_files(7)
                .build(&dir)
                .or_else(|_| {
                    let fallback = std::env::temp_dir().join("yima-logs");
                    let _ = std::fs::create_dir_all(&fallback);
                    tracing_appender::rolling::RollingFileAppender::builder()
                        .rotation(tracing_appender::rolling::Rotation::DAILY)
                        .filename_prefix("server")
                        .filename_suffix("log")
                        .max_log_files(7)
                        .build(&fallback)
                });
            match built {
                Ok(appender) => {
                    let (writer, guard) = tracing_appender::non_blocking(
                        yiime_platform::logs::secrets::MaskingWriter::new(appender),
                    );
                    let fmt_layer = tracing_subscriber::fmt::layer()
                        .with_ansi(false)
                        .with_writer(writer.and(std::io::stderr));
                    let _ = tracing_subscriber::registry()
                        .with(filter_layer)
                        .with(fmt_layer)
                        .try_init();
                    Some(guard)
                }
                Err(_) => {
                    let fmt_layer = tracing_subscriber::fmt::layer();
                    let _ = tracing_subscriber::registry()
                        .with(filter_layer)
                        .with(fmt_layer)
                        .try_init();
                    None
                }
            }
        }
        None => {
            let fmt_layer = tracing_subscriber::fmt::layer();
            let _ = tracing_subscriber::registry()
                .with(filter_layer)
                .with(fmt_layer)
                .try_init();
            None
        }
    }
}

/// 运行期热切换日志级别（`RUST_LOG` 覆盖时不改动）。
pub fn set_level(level: LogLevel) {
    if ENV_OVERRIDE.load(Ordering::Relaxed) {
        return;
    }
    if let Some(handle) = FILTER_HANDLE.get()
        && let Err(error) = handle.reload(EnvFilter::new(level.filter_expr()))
    {
        tracing::warn!(%error, ?level, "切换运行日志级别失败");
    }
}

/// 将 `LogLevel` 映射为 `QueryTrace` 采样模式。
pub fn trace_policy(level: LogLevel) -> TracePolicy {
    let mode = match level {
        LogLevel::Off => TraceMode::Off,
        LogLevel::Error => TraceMode::Error,
        LogLevel::Info => TraceMode::Normal,
        LogLevel::Debug => TraceMode::Verbose,
    };
    TracePolicy {
        mode,
        ..TracePolicy::default()
    }
}

/// 服务端唯一日志出口：按四档策略与 `mix64` 采样记录 `QueryTrace`。
pub fn log_query_trace(level: LogLevel, trace: &QueryTrace) {
    let policy = trace_policy(level);
    if !trace.should_log(policy) {
        return;
    }
    if trace.error || trace.deadline_exceeded {
        tracing::warn!(
            query_id = trace.query_id,
            input_len = trace.input_len,
            total_us = trace.total_us,
            parse_us = trace.parse_us,
            lookup_us = trace.lookup_us,
            rank_us = trace.rank_us,
            post_us = trace.post_us,
            paths = trace.path_count,
            exact_scans = trace.exact_scans,
            prefix_scans = trace.prefix_scans,
            cands = trace.candidate_count,
            cache_hit = trace.cache_hit,
            deadline = trace.deadline_exceeded,
            truncated = trace.truncated(),
            "query trace"
        );
    } else {
        tracing::info!(
            query_id = trace.query_id,
            input_len = trace.input_len,
            total_us = trace.total_us,
            parse_us = trace.parse_us,
            lookup_us = trace.lookup_us,
            rank_us = trace.rank_us,
            post_us = trace.post_us,
            paths = trace.path_count,
            exact_scans = trace.exact_scans,
            prefix_scans = trace.prefix_scans,
            cands = trace.candidate_count,
            cache_hit = trace.cache_hit,
            fast_path = trace.fast_path,
            truncated = trace.truncated(),
            "query trace"
        );
    }
}
