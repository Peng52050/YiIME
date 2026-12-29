//! 启动与方案切换防崩熔断守卫（`SchemeBootGuard`）与 `last-crash.txt` 辅助（`WBX.4`）。
//!
//! 特点：
//! - 目录不可写时安全降级为 no-op，绝不在受限沙箱或只读目录上 panic；
//! - 写入 `last-crash.txt` 前统一经 [`crate::privacy_redact::redact_for_cloud`] 脱敏，避免泄露用户输入文本；
//! - 只记录异常阶段、活跃 [`PrimarySchemeId`]、`scheme_epoch` 与 Unix 时间戳。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use yiime_ipc::protocol::PrimarySchemeId;

use crate::privacy_redact::redact_for_cloud;

pub const BOOT_GUARD_FILE: &str = "scheme-boot-guard.json";
pub const LAST_CRASH_FILE: &str = "last-crash.txt";
const MAX_DETAIL_CHARS: usize = 512;

/// 进行中的启动/切换记录，供下次启动检测异常中断。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootGuardRecord {
    pub phase: String,
    pub active_scheme: PrimarySchemeId,
    pub scheme_epoch: u64,
    pub timestamp_unix_secs: u64,
}

/// 崩溃 / 严重异常现场记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashRecord {
    pub phase: String,
    pub active_scheme: PrimarySchemeId,
    pub scheme_epoch: u64,
    pub timestamp_unix_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default)]
    pub detail: String,
}

impl CrashRecord {
    pub fn now(
        phase: impl Into<String>,
        active_scheme: PrimarySchemeId,
        scheme_epoch: u64,
        error_code: Option<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            phase: phase.into(),
            active_scheme,
            scheme_epoch,
            timestamp_unix_secs: unix_now_secs(),
            error_code,
            detail: detail.into(),
        }
    }

    /// 格式化为脱敏后的 `last-crash.txt` 文本。
    pub fn format_redacted(&self) -> String {
        let phase = sanitize_detail(&self.phase);
        let detail = sanitize_detail(&self.detail);
        let code = self.error_code.as_deref().unwrap_or("none");
        format!(
            "timestamp_unix_secs={}\nphase={phase}\nactive_scheme={}\nscheme_epoch={}\nerror_code={code}\ndetail={detail}\n",
            self.timestamp_unix_secs,
            self.active_scheme.canonical_key(),
            self.scheme_epoch,
        )
    }
}

/// 作用域守卫：进入启动或方案切换时落盘标记；调用 [`Self::commit`] 成功后清除。
/// 若在 `commit` 前发生 panic 或强杀，标记保留在磁盘上供下次启动识别。
pub struct SchemeBootGuard {
    marker_path: PathBuf,
    committed: bool,
}

impl SchemeBootGuard {
    /// 开始保护某个启动或方案切换阶段；目录不可写时静默降级为 no-op。
    pub fn begin(
        logs_dir: &Path,
        active_scheme: &PrimarySchemeId,
        scheme_epoch: u64,
        phase: &str,
    ) -> Self {
        let marker_path = logs_dir.join(BOOT_GUARD_FILE);
        let record = BootGuardRecord {
            phase: sanitize_detail(phase),
            active_scheme: active_scheme.clone(),
            scheme_epoch,
            timestamp_unix_secs: unix_now_secs(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&record)
            && std::fs::create_dir_all(logs_dir).is_ok()
        {
            let _ = yiime_core::storage::write_atomic_str(&marker_path, &json);
        }
        Self {
            marker_path,
            committed: false,
        }
    }

    /// 标记本次启动/方案切换成功完成并移除守卫文件（失败时安全忽略）。
    pub fn commit(&mut self) {
        self.committed = true;
        let _ = std::fs::remove_file(&self.marker_path);
    }

    /// 检查上次运行是否在启动/切换阶段异常中断。
    pub fn previous_interrupted(logs_dir: &Path) -> Option<BootGuardRecord> {
        let path = logs_dir.join(BOOT_GUARD_FILE);
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// 清除残留中断标记（仅在完成恢复或安全回退后调用）。
    pub fn clear_interrupted(logs_dir: &Path) {
        let _ = std::fs::remove_file(logs_dir.join(BOOT_GUARD_FILE));
    }

    /// 写入脱敏后的 `last-crash.txt`（返回 IO 错误供调用方决定日志等级）。
    pub fn write_last_crash(logs_dir: &Path, record: &CrashRecord) -> std::io::Result<()> {
        std::fs::create_dir_all(logs_dir)?;
        let path = logs_dir.join(LAST_CRASH_FILE);
        yiime_core::storage::write_atomic_str(&path, &record.format_redacted())
    }

    /// 尽力写入 `last-crash.txt`；目录不可写时安全 no-op。
    pub fn write_last_crash_best_effort(logs_dir: &Path, record: &CrashRecord) {
        let _ = Self::write_last_crash(logs_dir, record);
    }

    /// 读取最近一次记录的 `last-crash.txt`。
    pub fn read_last_crash(logs_dir: &Path) -> Option<String> {
        std::fs::read_to_string(logs_dir.join(LAST_CRASH_FILE)).ok()
    }
}

impl Drop for SchemeBootGuard {
    fn drop(&mut self) {
        // 未 commit 时保留 marker 文件，以便下次启动识别异常中断。
        let _ = self.committed;
    }
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sanitize_detail(raw: &str) -> String {
    let redacted = redact_for_cloud(raw).sanitized;
    let single_line: String = redacted
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .take(MAX_DETAIL_CHARS)
        .collect();
    single_line.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    #[test]
    fn guard_marks_interrupted_on_drop_and_clears_on_commit() {
        let scratch = Scratch::new("boot-guard");
        let scheme = PrimarySchemeId::Shape("yima_yi".into());
        {
            let _uncommitted = SchemeBootGuard::begin(&scratch.0, &scheme, 5, "switch_prepare");
        }
        let prev = SchemeBootGuard::previous_interrupted(&scratch.0).expect("marker must persist");
        assert_eq!(prev.active_scheme, scheme);
        assert_eq!(prev.scheme_epoch, 5);
        assert_eq!(prev.phase, "switch_prepare");

        {
            let mut committed = SchemeBootGuard::begin(&scratch.0, &scheme, 6, "switch_commit");
            committed.commit();
        }
        assert!(SchemeBootGuard::previous_interrupted(&scratch.0).is_none());
    }

    #[test]
    fn last_crash_redacts_secrets_paths_and_handles_unwritable_dir() {
        let scratch = Scratch::new("last-crash");
        let record = CrashRecord::now(
            "load_code_table",
            PrimarySchemeId::Shape("yima".into()),
            12,
            Some("0xC00000FD".into()),
            "panic with C:\\Users\\Alice\\secret.txt and sk-1234567890abcdef",
        );
        SchemeBootGuard::write_last_crash(&scratch.0, &record).unwrap();
        let text = SchemeBootGuard::read_last_crash(&scratch.0).unwrap();
        assert!(text.contains("phase=load_code_table"));
        assert!(text.contains("active_scheme=code:yima"));
        assert!(text.contains("scheme_epoch=12"));
        assert!(text.contains("error_code=0xC00000FD"));
        assert!(!text.contains("Alice\\secret.txt"));
        assert!(!text.contains("sk-1234567890abcdef"));

        // 目录位置是一个普通文件时，必须安全 no-op 不 panic
        let file_as_dir = scratch.0.join("not-a-dir");
        std::fs::write(&file_as_dir, "x").unwrap();
        let mut guard = SchemeBootGuard::begin(&file_as_dir, &PrimarySchemeId::None, 0, "boot");
        guard.commit();
        SchemeBootGuard::write_last_crash_best_effort(&file_as_dir, &record);
    }
}
