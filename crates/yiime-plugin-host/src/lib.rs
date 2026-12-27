//! JSON-RPC 2.0 多进程模型插件沙箱宿主（净室实现）。
//!
//! 统一覆盖五种扩展能力：`rank`（选词重排）、`compose`（整句组句）、`next`（提交后联想）、
//! `translate`（候选释义翻译）、`voice`（整段/流式语音识别）。
//!
//! 安全与稳定性边界：
//! - **全目录哈希授权**：`plugin_consent.json` 钉死整个插件目录摘要（拒绝对 symlink/junction 授权，排除 `__pycache__`）；
//! - **数据目录隔离**：插件日志与缓存写入独立 `data_dir`（`plugin-data/<id>/`），不污染包目录以免触发重确认；
//! - **隐私零外发**：密码框 / 无痕框场景下严格禁止向插件发送上下文、候选或音频；
//! - **协议与熔断边界**：单行上限 1 MiB、JSON 嵌套上限 64 层、空闲 10 分钟回收、10 分钟内连续出错 3 次熔断。

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod manifest_v2;
pub mod rpc;
pub use manifest_v2::{
    ActivationMode, MAX_NETWORK_HOSTS, NetworkAllowlist, PLUGIN_INDEX_V2_PATH,
    PLUGIN_INDEX_V2_SCHEMA_VERSION, PLUGIN_PROTOCOL_V2, PluginActivation, PluginIndexV2,
    PluginIndexV2Entry, PluginPlatform, validate_host_pattern, validate_v2_extensions,
};
pub use rpc::{RpcRequest, RpcResponse, StdioPluginClient, read_bounded_line};

/// 当前支持的插件协议版本。
pub const PLUGIN_PROTOCOL_VERSION: u32 = 0;

/// 单条 JSON-RPC 消息行最大字节数（1 MiB）。
pub const MAX_RPC_LINE_BYTES: usize = 1024 * 1024;

/// JSON 嵌套深度上限（防递归解析栈溢出）。
pub const MAX_JSON_DEPTH: usize = 64;

/// `plugin.json` 文件大小上限（64 KiB）。
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

/// 命令行与环境变量展示总长度上限（避免授权对话框截断隐藏参数）。
pub const MAX_COMMAND_DISPLAY_CHARS: usize = 2000;

/// 空闲自动回收阈值（10 分钟）。
pub const IDLE_RECLAIM_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// 熔断窗口（10 分钟内失败达到 3 次停用，直到用户显式重载）。
pub const CIRCUIT_BREAKER_WINDOW: Duration = Duration::from_secs(10 * 60);
pub const CIRCUIT_BREAKER_THRESHOLD: usize = 3;

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid manifest: {0}")]
    InvalidManifest(String),
    #[error("plugin folder contains symlink or junction: {0}")]
    UnsafeLink(PathBuf),
    #[error("plugin consent required or revoked for `{0}`")]
    ConsentRequired(String),
    #[error("voice cloud plugin requires secondary confirmation for `{0}`")]
    VoiceCloudConfirmationRequired(String),
    #[error("json-rpc message exceeds {MAX_RPC_LINE_BYTES} bytes")]
    LineTooLarge,
    #[error("json-rpc nesting exceeds {MAX_JSON_DEPTH} levels")]
    DepthExceeded,
    #[error("plugin circuit breaker open for `{0}`")]
    CircuitOpen(String),
}

/// 插件声明的能力。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginCapability {
    Next,
    Rank,
    Compose,
    Translate,
    Voice,
}

/// 语音插件模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceMode {
    Final,
    Stream,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpec {
    pub mode: VoiceMode,
    #[serde(default)]
    pub cloud: bool,
    #[serde(default)]
    pub languages: Vec<String>,
}

/// `plugin.json` 清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub protocol: u32,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub command: Vec<String>,
    pub capabilities: Vec<PluginCapability>,
    #[serde(default)]
    pub generate: bool,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub voice: Option<VoiceSpec>,
    #[serde(default)]
    pub activation: Option<PluginActivation>,
    #[serde(default)]
    pub platforms: Vec<PluginPlatform>,
    #[serde(default)]
    pub network: NetworkAllowlist,
}

impl PluginManifest {
    /// 判断清单是否允许在给定平台运行（空 `platforms` 视作全平台兼容）。
    pub fn supports_platform(&self, platform: PluginPlatform) -> bool {
        self.platforms.is_empty() || self.platforms.contains(&platform)
    }

    /// 读取并严格校验 `plugin.json`。
    pub fn load(plugin_dir: &Path) -> Result<Self, PluginError> {
        let path = plugin_dir.join("plugin.json");
        let meta = fs::metadata(&path)?;
        if meta.len() > MAX_MANIFEST_BYTES {
            return Err(PluginError::InvalidManifest(
                "manifest exceeds 64 KiB".into(),
            ));
        }
        let raw = fs::read_to_string(&path)?;
        let manifest: Self =
            serde_json::from_str(&raw).map_err(|e| PluginError::InvalidManifest(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), PluginError> {
        if self.protocol != PLUGIN_PROTOCOL_VERSION && self.protocol != PLUGIN_PROTOCOL_V2 {
            return Err(PluginError::InvalidManifest(format!(
                "unsupported protocol {}",
                self.protocol
            )));
        }
        if self.name.trim().is_empty() || self.name.len() > 256 {
            return Err(PluginError::InvalidManifest("invalid name".into()));
        }
        if self.version.trim().is_empty() || self.version.len() > 64 {
            return Err(PluginError::InvalidManifest("invalid version".into()));
        }
        if self.description.len() > 2048 {
            return Err(PluginError::InvalidManifest("description too long".into()));
        }
        if self.command.is_empty() || self.command.len() > 64 {
            return Err(PluginError::InvalidManifest("invalid command list".into()));
        }
        let lower_cmd = self.command[0].to_ascii_lowercase();
        if lower_cmd.ends_with(".bat") || lower_cmd.ends_with(".cmd") || lower_cmd.ends_with(".ps1")
        {
            return Err(PluginError::InvalidManifest(
                "script wrappers (.bat/.cmd/.ps1) are forbidden; specify interpreter executable"
                    .into(),
            ));
        }
        if self.capabilities.is_empty() {
            return Err(PluginError::InvalidManifest(
                "capabilities cannot be empty".into(),
            ));
        }
        if self.capabilities.contains(&PluginCapability::Voice) && self.voice.is_none() {
            return Err(PluginError::InvalidManifest(
                "voice capability requires a `voice` spec object".into(),
            ));
        }
        let display_len: usize = self.command.iter().map(|s| s.len() + 1).sum::<usize>()
            + self
                .env
                .iter()
                .map(|(k, v)| k.len() + v.len() + 2)
                .sum::<usize>();
        if display_len > MAX_COMMAND_DISPLAY_CHARS {
            return Err(PluginError::InvalidManifest(
                "command and env too long to show whole in consent dialog".into(),
            ));
        }
        validate_v2_extensions(self)?;
        Ok(())
    }
}

/// 校验插件 ID 安全性（仅允许 `[a-z0-9._-]`，以字母或数字开头，长度 1..=64）。
pub fn is_valid_plugin_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    id.len() <= 64
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// 计算整个插件目录的确定性 SHA-256 摘要（跳过 `__pycache__`，发现 symlink/junction 立即拒绝）。
pub fn hash_plugin_dir(dir: &Path) -> Result<String, PluginError> {
    let mut files = Vec::new();
    collect_files_checked(dir, dir, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    for (rel, full) in files {
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        let mut f = fs::File::open(&full)?;
        let len = f.metadata()?.len();
        hasher.update(len.to_le_bytes());
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        hasher.update([0xffu8]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn collect_files_checked(
    root: &Path,
    current: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), PluginError> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            return Err(PluginError::UnsafeLink(path));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(PluginError::UnsafeLink(path));
            }
        }
        if meta.is_dir() {
            if entry.file_name().eq_ignore_ascii_case("__pycache__") {
                continue;
            }
            collect_files_checked(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Ok(())
}

/// 单条插件授权记录（保存于 `plugin_consent.json`，仅本机有效，不进备份）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentRecord {
    pub plugin_id: String,
    pub dir_sha256: String,
    pub command: Vec<String>,
    pub voice_cloud_confirmed: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ConsentStore {
    pub records: BTreeMap<String, ConsentRecord>,
}

impl ConsentStore {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), PluginError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_vec_pretty(self)
            .map_err(|e| PluginError::InvalidManifest(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn verify(
        &self,
        plugin_id: &str,
        dir_sha256: &str,
        manifest: &PluginManifest,
    ) -> Result<(), PluginError> {
        let Some(rec) = self.records.get(plugin_id) else {
            return Err(PluginError::ConsentRequired(plugin_id.into()));
        };
        if rec.dir_sha256 != dir_sha256 || rec.command != manifest.command {
            return Err(PluginError::ConsentRequired(plugin_id.into()));
        }
        if manifest.voice.as_ref().is_some_and(|v| v.cloud) && !rec.voice_cloud_confirmed {
            return Err(PluginError::VoiceCloudConfirmationRequired(
                plugin_id.into(),
            ));
        }
        Ok(())
    }
}

/// 校验 JSON-RPC 消息行长度与嵌套深度。
pub fn validate_rpc_line(line: &[u8]) -> Result<(), PluginError> {
    if line.len() > MAX_RPC_LINE_BYTES {
        return Err(PluginError::LineTooLarge);
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for &b in line {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_JSON_DEPTH {
                    return Err(PluginError::DepthExceeded);
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

/// 崩溃熔断器：10 分钟内累计出错达到 3 次即开启熔断。
#[derive(Debug, Default)]
pub struct CircuitBreaker {
    failures: Vec<Instant>,
}

impl CircuitBreaker {
    pub fn record_failure(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.failures.push(now);
        self.failures.len() >= CIRCUIT_BREAKER_THRESHOLD
    }

    pub fn is_open(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.failures.len() >= CIRCUIT_BREAKER_THRESHOLD
    }

    pub fn reset(&mut self) {
        self.failures.clear();
    }

    fn prune(&mut self, now: Instant) {
        self.failures
            .retain(|&t| now.saturating_duration_since(t) <= CIRCUIT_BREAKER_WINDOW);
    }
}

/// 隐私发送闸门：密码框与无痕框严禁向插件外发任何内容。
#[inline]
pub fn allows_plugin_dispatch(is_private_or_password: bool) -> bool {
    !is_private_or_password
}

/// 零文本 `host_takeover` 诊断环形快照容量。
pub const HOST_TAKEOVER_RING_CAP: usize = 64;

/// 单条零文本诊断事件（仅记录状态码、耗时与计数，严禁落盘输入正文/上下文/候选词）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostTakeoverEvent {
    pub seq: u64,
    pub subsystem: String,
    pub code: String,
    pub elapsed_us: u64,
    pub input_len: usize,
    pub candidate_count: usize,
}

/// 固定容量环形诊断缓冲区，供 `host_takeover` 导出排障快照。
#[derive(Debug, Default, Clone)]
pub struct HostTakeoverRing {
    next_seq: u64,
    events: Vec<HostTakeoverEvent>,
}

impl HostTakeoverRing {
    pub fn record(
        &mut self,
        subsystem: impl Into<String>,
        code: impl Into<String>,
        elapsed_us: u64,
        input_len: usize,
        candidate_count: usize,
    ) {
        self.next_seq = self.next_seq.saturating_add(1);
        if self.events.len() >= HOST_TAKEOVER_RING_CAP {
            self.events.remove(0);
        }
        self.events.push(HostTakeoverEvent {
            seq: self.next_seq,
            subsystem: subsystem.into(),
            code: code.into(),
            elapsed_us,
            input_len,
            candidate_count,
        });
    }

    pub fn snapshot(&self) -> &[HostTakeoverEvent] {
        &self.events
    }

    pub fn export_json(&self) -> Result<String, PluginError> {
        serde_json::to_string_pretty(&self.events)
            .map_err(|e| PluginError::InvalidManifest(e.to_string()))
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yiime-plugin-host-{}-{}-{}",
            name,
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn manifest_rejects_script_wrappers_and_requires_voice_spec() {
        let bad_bat = PluginManifest {
            protocol: 0,
            name: "test".into(),
            version: "0.1.0".into(),
            description: String::new(),
            command: vec!["run.bat".into()],
            capabilities: vec![PluginCapability::Rank],
            generate: false,
            env: BTreeMap::new(),
            voice: None,
            activation: None,
            platforms: Vec::new(),
            network: NetworkAllowlist::default(),
        };
        assert!(bad_bat.validate().is_err());

        let missing_voice = PluginManifest {
            command: vec!["worker.exe".into()],
            capabilities: vec![PluginCapability::Voice],
            ..bad_bat
        };
        assert!(missing_voice.validate().is_err());
    }

    #[test]
    fn consent_pins_entire_dir_and_skips_pycache() {
        let dir = temp_dir("consent");
        fs::write(dir.join("main.py"), "print('ok')").unwrap();
        fs::create_dir_all(dir.join("__pycache__")).unwrap();
        fs::write(dir.join("__pycache__/main.pyc"), "cache").unwrap();
        let h1 = hash_plugin_dir(&dir).unwrap();
        fs::write(dir.join("__pycache__/main.pyc"), "cache2").unwrap();
        assert_eq!(h1, hash_plugin_dir(&dir).unwrap());
        fs::write(dir.join("main.py"), "print('tampered')").unwrap();
        assert_ne!(h1, hash_plugin_dir(&dir).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rpc_limits_and_circuit_breaker_work() {
        let deep = format!("{}{}", "[".repeat(65), "]".repeat(65));
        assert!(matches!(
            validate_rpc_line(deep.as_bytes()),
            Err(PluginError::DepthExceeded)
        ));
        assert!(validate_rpc_line(br#"{"jsonrpc":"2.0","id":1}"#).is_ok());

        let mut cb = CircuitBreaker::default();
        let t0 = Instant::now();
        assert!(!cb.record_failure(t0));
        assert!(!cb.record_failure(t0 + Duration::from_secs(10)));
        assert!(cb.record_failure(t0 + Duration::from_secs(20)));
        assert!(cb.is_open(t0 + Duration::from_secs(30)));
        assert!(!cb.is_open(t0 + CIRCUIT_BREAKER_WINDOW + Duration::from_secs(25)));
        assert!(!allows_plugin_dispatch(true));
        assert!(allows_plugin_dispatch(false));
        assert!(is_valid_plugin_id("my-plugin_1.0"));
        assert!(!is_valid_plugin_id("../evil"));

        let mut ring = HostTakeoverRing::default();
        for i in 0..(HOST_TAKEOVER_RING_CAP + 3) {
            ring.record("tsf", format!("e{i}"), i as u64, 4, 5);
        }
        assert_eq!(ring.snapshot().len(), HOST_TAKEOVER_RING_CAP);
        assert_eq!(ring.snapshot()[0].code, "e3");
        assert!(ring.export_json().unwrap().contains("\"elapsed_us\""));
    }
}
