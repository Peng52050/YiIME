//! 跨端 `user/` 同步包与冲突安全合并清单（`WBO.8` 净室实现）：
//! 面向 Windows ↔ macOS ↔ Android 同步词频/学习记录、自定义方案与主题覆写，
//! 描述 `LanP2p`（`pair_secret` 指纹配对直传）与 `WebDavFallback`（离网兜底）双通道传输元数据。
//! 清单中**绝不**持久化明文 `pair_secret`，仅存储 `SHA-256` 指纹。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// 当前同步清单格式版本。
pub const USER_SYNC_SCHEMA_VERSION: u32 = 1;

/// 单条同步文件大小上限（16 MiB），防止恶意/损坏包撑爆内存。
pub const MAX_SYNC_ENTRY_BYTES: usize = 16 * 1024 * 1024;

/// 单包最大条目数。
pub const MAX_SYNC_ENTRIES: usize = 2048;

/// `user/` 同步内容分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncCategory {
    /// 个人词频与学习增量记录。
    VocabFreq,
    /// 自定义方案配置 / 码表增量。
    CustomScheme,
    /// 主题覆写（稀疏差分 JSON/TOML）。
    ThemeOverrides,
}

/// 跨端同步双通道传输描述符。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "channel", rename_all = "snake_case")]
pub enum SyncTransportDescriptor {
    /// 局域网端到端配对直传（Noise XX + SPAKE2 通道承载；清单只存 `pair_secret` 的 SHA-256 指纹）。
    LanP2p {
        pair_secret_sha256: String,
        host: String,
        port: u16,
    },
    /// 离网 WebDAV 快照兜底。
    WebDavFallback {
        endpoint_url: String,
        namespace: String,
    },
}

impl SyncTransportDescriptor {
    /// 从明文 `pair_secret` 构造只含摘要指纹的 `LanP2p` 描述符，避免泄露配对密钥。
    pub fn lan_p2p(pair_secret: &str, host: impl Into<String>, port: u16) -> Self {
        Self::LanP2p {
            pair_secret_sha256: pair_secret_fingerprint(pair_secret),
            host: host.into(),
            port,
        }
    }
}

/// 计算配对口令的小写 `SHA-256` 指纹。
pub fn pair_secret_fingerprint(pair_secret: &str) -> String {
    hex_sha256(pair_secret.as_bytes())
}

/// 同步清单中的单文件元数据条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub category: SyncCategory,
    /// 使用 `/` 分隔的相对路径（禁止 `..`、盘符、前导 `/` 与 NUL）。
    pub relative_path: String,
    /// 删除墓碑时为空串；普通文件为 64 位小写 `SHA-256`。
    pub sha256: String,
    pub size_bytes: u64,
    pub modified_epoch_ms: u64,
    pub device_id: String,
    #[serde(default)]
    pub deleted: bool,
}

/// 跨端 `user/` 同步清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSyncManifest {
    pub schema_version: u32,
    pub origin_device: String,
    pub created_epoch_ms: u64,
    pub transport: SyncTransportDescriptor,
    pub entries: Vec<SyncEntry>,
}

/// 自包含的 JSON 同步包（清单 + 各路径原始字节；后续可由宿主封装为加密帧或 WebDAV 对象）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncBundle {
    pub manifest: UserSyncManifest,
    pub payloads: BTreeMap<String, Vec<u8>>,
}

/// 合并决策动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeAction {
    /// 两端内容及墓碑状态一致，无需写入。
    SkipIdentical,
    /// 保留本端版本。
    KeepLocal,
    /// 应用远端版本覆盖本端。
    ApplyRemote,
    /// 应用远端删除墓碑。
    ApplyDelete,
    /// 两端均独立修改且为方案/主题等人类可编辑配置，保留本端并把远端另存冲突副本。
    KeepBothConflict { conflict_path: String },
}

/// 同步包校验错误。
#[derive(Debug, Error)]
pub enum UserSyncError {
    #[error("unsupported user sync schema version {0}")]
    UnsupportedSchema(u32),
    #[error("too many sync entries: {0} > {MAX_SYNC_ENTRIES}")]
    TooManyEntries(usize),
    #[error("invalid relative sync path: '{0}'")]
    InvalidPath(String),
    #[error("sync entry '{0}' exceeds max size {MAX_SYNC_ENTRY_BYTES} bytes")]
    EntryTooLarge(String),
    #[error("missing payload for sync entry '{0}'")]
    MissingPayload(String),
    #[error("unexpected orphan payload '{0}' not listed in manifest")]
    UnexpectedPayload(String),
    #[error("duplicate sync entry path '{0}'")]
    DuplicateEntry(String),
    #[error("size mismatch for '{path}': expected {expected}, got {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    #[error("sha256 mismatch for '{path}': expected {expected}, got {actual}")]
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

/// 严格校验同步相对路径，阻止目录穿越、绝对路径、盘符前缀、反斜杠与空段。
pub fn validate_relative_path(path: &str) -> Result<(), UserSyncError> {
    if path.is_empty()
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains('\\')
        || path.contains('\0')
        || path.contains(':')
    {
        return Err(UserSyncError::InvalidPath(path.to_owned()));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(UserSyncError::InvalidPath(path.to_owned()));
        }
    }
    Ok(())
}

impl SyncBundle {
    /// 打包一组 `user/` 相对文件条目（可选删除墓碑），自动计算 `SHA-256` 并执行路径与大小校验。
    pub fn pack(
        origin_device: impl Into<String>,
        created_epoch_ms: u64,
        transport: SyncTransportDescriptor,
        files: Vec<(SyncCategory, String, u64, Option<Vec<u8>>)>,
    ) -> Result<Self, UserSyncError> {
        if files.len() > MAX_SYNC_ENTRIES {
            return Err(UserSyncError::TooManyEntries(files.len()));
        }
        let origin_device = origin_device.into();
        let mut seen = BTreeSet::new();
        let mut entries = Vec::with_capacity(files.len());
        let mut payloads = BTreeMap::new();
        for (category, relative_path, modified_epoch_ms, body) in files {
            validate_relative_path(&relative_path)?;
            if !seen.insert(relative_path.clone()) {
                return Err(UserSyncError::DuplicateEntry(relative_path));
            }
            match body {
                Some(bytes) => {
                    if bytes.len() > MAX_SYNC_ENTRY_BYTES {
                        return Err(UserSyncError::EntryTooLarge(relative_path));
                    }
                    let sha256 = hex_sha256(&bytes);
                    let size_bytes = bytes.len() as u64;
                    payloads.insert(relative_path.clone(), bytes);
                    entries.push(SyncEntry {
                        category,
                        relative_path,
                        sha256,
                        size_bytes,
                        modified_epoch_ms,
                        device_id: origin_device.clone(),
                        deleted: false,
                    });
                }
                None => entries.push(SyncEntry {
                    category,
                    relative_path,
                    sha256: String::new(),
                    size_bytes: 0,
                    modified_epoch_ms,
                    device_id: origin_device.clone(),
                    deleted: true,
                }),
            }
        }
        Ok(Self {
            manifest: UserSyncManifest {
                schema_version: USER_SYNC_SCHEMA_VERSION,
                origin_device,
                created_epoch_ms,
                transport,
                entries,
            },
            payloads,
        })
    }

    /// 序列化为 UTF-8 JSON 字节。
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, UserSyncError> {
        Ok(serde_json::to_vec(self)?)
    }

    /// 反序列化并完整校验版本、路径安全、无孤儿载荷、字节长度与 `SHA-256`。
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, UserSyncError> {
        let bundle: Self = serde_json::from_slice(bytes)?;
        bundle.verify()?;
        Ok(bundle)
    }

    /// 校验清单与全部载荷的一致性与安全性。
    pub fn verify(&self) -> Result<(), UserSyncError> {
        if self.manifest.schema_version != USER_SYNC_SCHEMA_VERSION {
            return Err(UserSyncError::UnsupportedSchema(
                self.manifest.schema_version,
            ));
        }
        if self.manifest.entries.len() > MAX_SYNC_ENTRIES {
            return Err(UserSyncError::TooManyEntries(self.manifest.entries.len()));
        }
        let mut seen = BTreeSet::new();
        for entry in &self.manifest.entries {
            validate_relative_path(&entry.relative_path)?;
            if !seen.insert(entry.relative_path.as_str()) {
                return Err(UserSyncError::DuplicateEntry(entry.relative_path.clone()));
            }
            if entry.deleted {
                continue;
            }
            let payload = self
                .payloads
                .get(&entry.relative_path)
                .ok_or_else(|| UserSyncError::MissingPayload(entry.relative_path.clone()))?;
            if payload.len() > MAX_SYNC_ENTRY_BYTES {
                return Err(UserSyncError::EntryTooLarge(entry.relative_path.clone()));
            }
            let actual_size = payload.len() as u64;
            if actual_size != entry.size_bytes {
                return Err(UserSyncError::SizeMismatch {
                    path: entry.relative_path.clone(),
                    expected: entry.size_bytes,
                    actual: actual_size,
                });
            }
            let actual_hash = hex_sha256(payload);
            if !entry.sha256.eq_ignore_ascii_case(&actual_hash) {
                return Err(UserSyncError::HashMismatch {
                    path: entry.relative_path.clone(),
                    expected: entry.sha256.clone(),
                    actual: actual_hash,
                });
            }
        }
        for key in self.payloads.keys() {
            if !seen.contains(key.as_str()) {
                return Err(UserSyncError::UnexpectedPayload(key.clone()));
            }
        }
        Ok(())
    }
}

/// 生成确定性冲突安全合并计划：
/// - 相同摘要与删除态：`SkipIdentical`；
/// - 仅一端存在：`ApplyRemote`/`ApplyDelete` 或 `KeepLocal`；
/// - 双方均存在且内容不同：对 `CustomScheme` / `ThemeOverrides` 且时间差 `<= conflict_window_ms`
///   时保留双副本（避免静默丢弃手写方案/主题），其余按 LWW（同秒删除优先，再按 `device_id` 字典序稳定决胜）。
pub fn plan_merge(
    local: &[SyncEntry],
    remote: &[SyncEntry],
    conflict_window_ms: u64,
) -> Vec<(String, MergeAction)> {
    let local_map: BTreeMap<&str, &SyncEntry> = local
        .iter()
        .map(|e| (e.relative_path.as_str(), e))
        .collect();
    let remote_map: BTreeMap<&str, &SyncEntry> = remote
        .iter()
        .map(|e| (e.relative_path.as_str(), e))
        .collect();
    let mut keys: BTreeSet<&str> = local_map.keys().copied().collect();
    keys.extend(remote_map.keys().copied());

    keys.into_iter()
        .map(|path| {
            let action = match (local_map.get(path), remote_map.get(path)) {
                (Some(loc), Some(rem)) => resolve_both(loc, rem, conflict_window_ms),
                (None, Some(rem)) if rem.deleted => MergeAction::SkipIdentical,
                (None, Some(_)) => MergeAction::ApplyRemote,
                (Some(_), None) => MergeAction::KeepLocal,
                (None, None) => unreachable!(),
            };
            (path.to_owned(), action)
        })
        .collect()
}

fn resolve_both(local: &SyncEntry, remote: &SyncEntry, conflict_window_ms: u64) -> MergeAction {
    if local.deleted == remote.deleted
        && (local.deleted || local.sha256.eq_ignore_ascii_case(&remote.sha256))
    {
        return MergeAction::SkipIdentical;
    }
    let delta = local.modified_epoch_ms.abs_diff(remote.modified_epoch_ms);
    if !local.deleted
        && !remote.deleted
        && delta <= conflict_window_ms
        && matches!(
            remote.category,
            SyncCategory::CustomScheme | SyncCategory::ThemeOverrides
        )
    {
        return MergeAction::KeepBothConflict {
            conflict_path: format!("{}.conflict-{}", remote.relative_path, remote.device_id),
        };
    }
    let remote_wins = match remote.modified_epoch_ms.cmp(&local.modified_epoch_ms) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (remote.deleted, local.deleted) {
            (true, false) => true,
            (false, true) => false,
            _ => remote.device_id > local.device_id,
        },
    };
    if !remote_wins {
        MergeAction::KeepLocal
    } else if remote.deleted {
        MergeAction::ApplyDelete
    } else {
        MergeAction::ApplyRemote
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_bundle_and_never_serializes_raw_pair_secret() {
        let secret = "top-secret-pairing-code-928374";
        let transport = SyncTransportDescriptor::lan_p2p(secret, "192.168.1.20", 48201);
        let bundle = SyncBundle::pack(
            "win-desktop",
            1_700_000_000_000,
            transport,
            vec![
                (
                    SyncCategory::VocabFreq,
                    "learning/user_freq.tsv".to_owned(),
                    1000,
                    Some(b"nihao\t10\n".to_vec()),
                ),
                (
                    SyncCategory::ThemeOverrides,
                    "themes/custom.toml".to_owned(),
                    2000,
                    None,
                ),
            ],
        )
        .unwrap();
        let raw = bundle.to_json_bytes().unwrap();
        let text = String::from_utf8(raw.clone()).unwrap();
        assert!(!text.contains(secret));
        assert!(text.contains(&pair_secret_fingerprint(secret)));

        let decoded = SyncBundle::from_json_bytes(&raw).unwrap();
        assert_eq!(decoded, bundle);
    }

    #[test]
    fn rejects_traversal_tampering_and_orphan_payloads() {
        let webdav = SyncTransportDescriptor::WebDavFallback {
            endpoint_url: "https://dav.example.invalid/yiime".to_owned(),
            namespace: "default".to_owned(),
        };
        for bad in ["../escape", "/abs/path", "C:/win", "a\\b", "a//b", "a\0b"] {
            assert!(matches!(
                SyncBundle::pack(
                    "mac",
                    1,
                    webdav.clone(),
                    vec![(
                        SyncCategory::CustomScheme,
                        bad.to_owned(),
                        1,
                        Some(b"x".to_vec())
                    )]
                ),
                Err(UserSyncError::InvalidPath(_))
            ));
        }

        let mut bundle = SyncBundle::pack(
            "mac",
            1,
            webdav,
            vec![(
                SyncCategory::VocabFreq,
                "vocab.tsv".to_owned(),
                10,
                Some(b"abc".to_vec()),
            )],
        )
        .unwrap();
        bundle.payloads.get_mut("vocab.tsv").unwrap()[0] ^= 0xFF;
        assert!(matches!(
            bundle.verify(),
            Err(UserSyncError::HashMismatch { .. })
        ));

        bundle.payloads.get_mut("vocab.tsv").unwrap()[0] ^= 0xFF;
        bundle
            .payloads
            .insert("orphan.txt".to_owned(), b"z".to_vec());
        assert!(matches!(
            bundle.verify(),
            Err(UserSyncError::UnexpectedPayload(_))
        ));
    }

    #[test]
    fn merge_plan_handles_lww_delete_tie_break_and_human_config_conflict() {
        let entry = |cat, path: &str, hash: &str, ts, dev: &str, deleted| SyncEntry {
            category: cat,
            relative_path: path.to_owned(),
            sha256: hash.to_owned(),
            size_bytes: 1,
            modified_epoch_ms: ts,
            device_id: dev.to_owned(),
            deleted,
        };
        let local = vec![
            entry(SyncCategory::VocabFreq, "same.tsv", "aa", 10, "a", false),
            entry(SyncCategory::VocabFreq, "tie.tsv", "bb", 20, "a", false),
            entry(SyncCategory::CustomScheme, "s.toml", "11", 100, "a", false),
            entry(SyncCategory::VocabFreq, "only_loc.tsv", "cc", 1, "a", false),
        ];
        let remote = vec![
            entry(SyncCategory::VocabFreq, "same.tsv", "aa", 10, "b", false),
            entry(SyncCategory::VocabFreq, "tie.tsv", "", 20, "b", true),
            entry(SyncCategory::CustomScheme, "s.toml", "22", 105, "b", false),
            entry(SyncCategory::VocabFreq, "only_rem.tsv", "dd", 2, "b", false),
        ];
        let plan = plan_merge(&local, &remote, 30);
        assert_eq!(
            plan,
            vec![
                ("only_loc.tsv".to_owned(), MergeAction::KeepLocal),
                ("only_rem.tsv".to_owned(), MergeAction::ApplyRemote),
                (
                    "s.toml".to_owned(),
                    MergeAction::KeepBothConflict {
                        conflict_path: "s.toml.conflict-b".to_owned(),
                    }
                ),
                ("same.tsv".to_owned(), MergeAction::SkipIdentical),
                ("tie.tsv".to_owned(), MergeAction::ApplyDelete),
            ]
        );
    }
}
