//! 使用现有 server tracing 输出记录 panic 位置，不记录 payload，并同步写入脱敏 `last-crash.txt`（`WBX.6`）。

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

struct CrashContext {
    logs_dir: Option<PathBuf>,
    phase: String,
    active_scheme_key: String,
    scheme_epoch: u64,
}

fn crash_context() -> &'static Mutex<CrashContext> {
    static CTX: OnceLock<Mutex<CrashContext>> = OnceLock::new();
    CTX.get_or_init(|| {
        Mutex::new(CrashContext {
            logs_dir: None,
            phase: "startup".to_owned(),
            active_scheme_key: "none".to_owned(),
            scheme_epoch: 0,
        })
    })
}

/// 更新崩溃现场上下文（绝不包含用户输入文本）。
pub(super) fn set_context(
    logs_dir: Option<PathBuf>,
    phase: &str,
    active_scheme_key: &str,
    scheme_epoch: u64,
) {
    if let Ok(mut ctx) = crash_context().lock() {
        if logs_dir.is_some() {
            ctx.logs_dir = logs_dir;
        }
        ctx.phase = phase.to_owned();
        ctx.active_scheme_key = active_scheme_key.to_owned();
        ctx.scheme_epoch = scheme_epoch;
    }
}

pub(super) fn install() {
    std::panic::set_hook(Box::new(|info| {
        let location = info.location();
        let detail = match location {
            Some(loc) => format!("{}:{} (payload omitted)", loc.file(), loc.line()),
            None => "unknown location (payload omitted)".to_owned(),
        };
        tracing::error!(
            pid = std::process::id(),
            file = location.map(|location| location.file()),
            line = location.map(|location| location.line()),
            backtrace = %std::backtrace::Backtrace::force_capture(),
            "Server thread panicked; payload omitted"
        );
        let snapshot = crash_context().lock().ok().map(|ctx| {
            (
                ctx.logs_dir.clone(),
                ctx.phase.clone(),
                ctx.active_scheme_key.clone(),
                ctx.scheme_epoch,
            )
        });
        if let Some((Some(logs_dir), phase, active_scheme_key, scheme_epoch)) = snapshot {
            let primary = yiime_platform::PrimarySchemeId::from_catalog_id(&active_scheme_key);
            let record = yiime_platform::CrashRecord::now(
                phase,
                primary,
                scheme_epoch,
                Some("panic".to_owned()),
                detail,
            );
            yiime_platform::SchemeBootGuard::write_last_crash_best_effort(&logs_dir, &record);
        }
    }));
}

#[cfg(test)]
mod tests {
    #[test]
    fn existing_log_omits_panic_payload() {
        let path = std::env::temp_dir().join(format!("yima-panic-{}.log", std::process::id()));
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(std::fs::File::create(&path).unwrap())
            .finish();
        let previous = std::panic::take_hook();
        super::install();
        tracing::subscriber::with_default(subscriber, || {
            let _ = std::panic::catch_unwind(|| panic!("PRIVATE_PAYLOAD_913478"));
        });
        std::panic::set_hook(previous);
        let log = std::fs::read_to_string(&path).unwrap();
        assert!(log.contains("payload omitted"));
        assert!(!log.contains("PRIVATE_PAYLOAD_913478"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn panic_writes_redacted_last_crash_txt() {
        let dir = std::env::temp_dir().join(format!("yima-crash-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        super::set_context(Some(dir.clone()), "scheme_boot", "code:yima_yi", 3);
        let previous = std::panic::take_hook();
        super::install();
        let _ = std::panic::catch_unwind(|| panic!("SECRET_USER_TEXT_99999"));
        std::panic::set_hook(previous);
        let crash = yiime_platform::SchemeBootGuard::read_last_crash(&dir)
            .expect("last-crash.txt should be written");
        assert!(crash.contains("phase=scheme_boot"));
        assert!(crash.contains("active_scheme=code:yima_yi"));
        assert!(crash.contains("scheme_epoch=3"));
        assert!(crash.contains("payload omitted"));
        assert!(!crash.contains("SECRET_USER_TEXT_99999"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
