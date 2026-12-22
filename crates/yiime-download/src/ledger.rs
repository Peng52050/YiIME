//! SHA-256 事务安装台账（`WAM.5`，吸收自 `ClaudyFlow/plum-next/src/install.rs`）：
//!
//! - 写前留底并记录内容 SHA-256；目标未变直接跳过（免刷盘、免重编译）；
//! - 检测用户是否手动修改过目标文件，防止静默覆盖用户微调；
//! - 任一步失败按写前快照原子回滚，确保方案/配置目录始终处于一致状态。

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 持久化台账文件名。
pub const LEDGER_FILE: &str = ".yiime-ledger.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallLedger {
    /// 相对路径 → 安装后内容的 SHA-256（小写十六进制）。
    pub hashes: BTreeMap<String, String>,
}

impl InstallLedger {
    pub fn load(root: &Path) -> Self {
        let path = root.join(LEDGER_FILE);
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        let path = root.join(LEDGER_FILE);
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, text)
    }

    /// 以流式 64 KB 缓冲区计算已安装文件 SHA-256 并登记入 `<root>/.yiime-ledger.json`。
    pub fn record_file(root: &Path, rel: &str, file: &Path) -> Result<String, String> {
        let hash = sha256_file_hex(file).map_err(|e| e.to_string())?;
        let mut ledger = Self::load(root);
        ledger.hashes.insert(rel.replace('\\', "/"), hash.clone());
        ledger.save(root).map_err(|e| e.to_string())?;
        Ok(hash)
    }

    /// 判断 `rel` 是否曾由安装器写入且当前未被用户手工改动。
    pub fn is_pristine(&self, root: &Path, rel: &str) -> bool {
        let Some(recorded) = self.hashes.get(rel) else {
            return true;
        };
        let target = root.join(rel);
        let Ok(bytes) = std::fs::read(target) else {
            return true;
        };
        sha256_hex(&bytes) == *recorded
    }
}

/// 一次原子写入事务；未调用 `commit` 即丢弃时自动回滚所有已写文件。
pub struct Transaction<'a> {
    root: &'a Path,
    ledger: &'a mut InstallLedger,
    backups: Vec<(PathBuf, Option<Vec<u8>>)>,
    staged_hashes: Vec<(String, String)>,
    committed: bool,
}

impl<'a> Transaction<'a> {
    pub fn begin(root: &'a Path, ledger: &'a mut InstallLedger) -> Self {
        Self {
            root,
            ledger,
            backups: Vec::new(),
            staged_hashes: Vec::new(),
            committed: false,
        }
    }

    /// 写入相对路径 `rel`；返回 `Ok(true)` 表示实际写入、`Ok(false)` 表示内容相同跳过。
    /// 若 `protect_user_edits` 为真且目标被用户改过，返回错误拒绝覆盖。
    pub fn write_file(
        &mut self,
        rel: &str,
        bytes: &[u8],
        protect_user_edits: bool,
    ) -> Result<bool, String> {
        let new_hash = sha256_hex(bytes);
        let target = self.root.join(rel);
        let old_bytes = std::fs::read(&target).ok();
        if let Some(old) = &old_bytes {
            let old_hash = sha256_hex(old);
            if old_hash == new_hash {
                return Ok(false);
            }
            if protect_user_edits && !self.ledger.is_pristine(self.root, rel) {
                return Err(format!("文件已被用户手工修改，跳过覆盖：{rel}"));
            }
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        self.backups.push((target, old_bytes));
        self.staged_hashes.push((rel.to_owned(), new_hash));
        Ok(true)
    }

    pub fn commit(mut self) -> Result<(), String> {
        for (rel, hash) in self.staged_hashes.drain(..) {
            self.ledger.hashes.insert(rel, hash);
        }
        self.ledger.save(self.root).map_err(|e| e.to_string())?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for (path, old) in self.backups.drain(..).rev() {
            match old {
                Some(bytes) => {
                    let _ = std::fs::write(path, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn sha256_file_hex(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_unchanged_protects_edits_and_rolls_back_on_drop() {
        let dir = std::env::temp_dir().join(format!("yiime-ledger-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut ledger = InstallLedger::default();
        {
            let mut tx = Transaction::begin(&dir, &mut ledger);
            assert!(tx.write_file("a.yaml", b"v1", true).unwrap());
            assert!(!tx.write_file("a.yaml", b"v1", true).unwrap());
            tx.commit().unwrap();
        }
        // User modifies a.yaml
        std::fs::write(dir.join("a.yaml"), b"user-custom").unwrap();
        {
            let mut tx = Transaction::begin(&dir, &mut ledger);
            assert!(tx.write_file("b.yaml", b"new", true).unwrap());
            assert!(tx.write_file("a.yaml", b"v2", true).is_err());
            // Dropped without commit -> b.yaml must be rolled back!
        }
        assert!(!dir.join("b.yaml").exists());
        assert_eq!(std::fs::read(dir.join("a.yaml")).unwrap(), b"user-custom");
        assert!(!ledger.is_pristine(&dir, "a.yaml"));

        let recorded = InstallLedger::record_file(&dir, "c.yi", &dir.join("a.yaml")).unwrap();
        assert_eq!(recorded, sha256_hex(b"user-custom"));
        assert_eq!(
            InstallLedger::load(&dir)
                .hashes
                .get("c.yi")
                .map(String::as_str),
            Some(recorded.as_str())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
