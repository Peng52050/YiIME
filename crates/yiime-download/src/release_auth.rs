//! 可选模型的签名版本索引。签名绑定具体模型、标签、清单与整包，当前已签安装不能退回未签通道。

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::DownloadError;

pub(crate) const PROOF_FILE: &str = ".yima-release-proof-v1.json";
const PUBLIC_KEY: &str = include_str!("../../../assets/security/release-ed25519.pub");
const DOMAIN: &str = "yima-model-release-v1";
const MAX_PROOF_BYTES: u64 = 16 * 1024;

#[derive(Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelRelease {
    format: String,
    pub model_id: String,
    pub tag: String,
    pub manifest_sha256: String,
    pub archive_sha256: String,
    min_engine: String,
    issued_at: u64,
    expires_at: u64,
    sequence: u64,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Proof {
    payload: String,
    signature: String,
}

fn bad(message: &str) -> DownloadError {
    DownloadError::BadManifest(message.to_owned())
}

#[derive(Debug, Eq, PartialEq)]
struct SemVer {
    core: [u32; 3],
    pre: Option<String>,
}

fn version(text: &str) -> Option<SemVer> {
    let base = text.split('+').next()?;
    let (core_str, pre) = match base.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p.to_owned())),
        Some(_) => return None,
        None => (base, None),
    };
    let mut pieces = core_str.split('.');
    let number = |s: &str| {
        if !s.is_empty() && s.bytes().all(|ch| ch.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    let core = [
        number(pieces.next()?)?,
        number(pieces.next()?)?,
        number(pieces.next()?)?,
    ];
    pieces.next().is_none().then_some(SemVer { core, pre })
}

fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    for (pa, pb) in a.split('.').zip(b.split('.')) {
        let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => pa.cmp(pb),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.split('.').count().cmp(&b.split('.').count())
}

fn cmp_version(a: &SemVer, b: &SemVer) -> std::cmp::Ordering {
    a.core.cmp(&b.core).then_with(|| match (&a.pre, &b.pre) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(pa), Some(pb)) => cmp_prerelease(pa, pb),
    })
}

pub(crate) fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Proof {
    pub(crate) fn parse(payload: &[u8], sig: &[u8]) -> Result<Self, DownloadError> {
        if payload.len().saturating_add(sig.len()) > MAX_PROOF_BYTES as usize {
            return Err(bad("signed model metadata is too large"));
        }
        Ok(Self {
            payload: std::str::from_utf8(payload)
                .map_err(|_| bad("model metadata is not UTF-8"))?
                .into(),
            signature: std::str::from_utf8(sig)
                .map_err(|_| bad("invalid model signature encoding"))?
                .trim()
                .into(),
        })
    }

    pub(crate) fn verify(&self) -> Result<ModelRelease, DownloadError> {
        self.verify_with(PUBLIC_KEY)
    }

    fn verify_with(&self, key: &str) -> Result<ModelRelease, DownloadError> {
        let key: [u8; 32] = STANDARD
            .decode(key.trim())
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or_else(|| bad("invalid trusted model public key"))?;
        let signature = STANDARD
            .decode(&self.signature)
            .ok()
            .and_then(|bytes| Signature::from_slice(&bytes).ok())
            .ok_or_else(|| bad("malformed model signature"))?;
        let key = VerifyingKey::from_bytes(&key).map_err(|_| bad("invalid model public key"))?;
        let mut signed_msg = Vec::with_capacity(DOMAIN.len() + 1 + self.payload.len());
        signed_msg.extend_from_slice(DOMAIN.as_bytes());
        signed_msg.push(0);
        signed_msg.extend_from_slice(self.payload.as_bytes());
        key.verify_strict(&signed_msg, &signature)
            .map_err(|_| bad("untrusted model signature"))?;
        let meta: ModelRelease = serde_json::from_str(&self.payload)
            .map_err(|_| bad("signed model metadata malformed"))?;
        if meta.format != DOMAIN
            || !crate::is_safe_name(&meta.model_id)
            || !crate::is_safe_name(&meta.tag)
            || !is_digest(&meta.manifest_sha256)
            || !is_digest(&meta.archive_sha256)
            || version(&meta.min_engine).is_none()
            || meta.sequence == 0
            || meta.issued_at >= meta.expires_at
        {
            return Err(bad("unsupported signed model metadata"));
        }
        Ok(meta)
    }

    pub(crate) fn to_record(&self) -> Result<Vec<u8>, DownloadError> {
        serde_json::to_vec(self).map_err(|_| bad("could not record signed model metadata"))
    }
}

impl ModelRelease {
    pub(crate) fn check(
        &self,
        model_id: &str,
        tag: &str,
        installed: Option<&Self>,
    ) -> Result<(), DownloadError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| bad("system clock is invalid"))?
            .as_secs();
        self.check_at(model_id, tag, env!("CARGO_PKG_VERSION"), now, installed)
    }

    fn check_at(
        &self,
        model: &str,
        tag: &str,
        engine: &str,
        now: u64,
        installed: Option<&Self>,
    ) -> Result<(), DownloadError> {
        if self.model_id != model || self.tag != tag {
            return Err(bad("signature names another model or tag"));
        }
        if now < self.issued_at || now >= self.expires_at {
            return Err(bad("signed model metadata is expired or not yet valid"));
        }
        let current = version(engine).ok_or_else(|| bad("engine version cannot be checked"))?;
        let minimum = version(&self.min_engine)
            .ok_or_else(|| bad("model minimum engine version is invalid"))?;
        if cmp_version(&current, &minimum) == std::cmp::Ordering::Less {
            return Err(bad("model requires a newer engine"));
        }
        if installed.is_some_and(|old| {
            self.sequence < old.sequence
                || (self.sequence == old.sequence
                    && (self.tag != old.tag
                        || self.manifest_sha256 != old.manifest_sha256
                        || self.archive_sha256 != old.archive_sha256))
        }) {
            return Err(bad("model rollback or conflicting version rejected"));
        }
        Ok(())
    }

    pub(crate) fn binds(&self, manifest: &[u8], archive: &str) -> bool {
        self.archive_sha256 == archive
            && crate::fetch::hex(&Sha256::digest(manifest)) == self.manifest_sha256
    }
}

/// 校验远程目录清单 `index.json` 的伴生 Ed25519 签名（`<url>.sig`，base64 或原始 64 字节签名文本）。
pub(crate) fn verify_catalog_signature(payload: &[u8], sig: &[u8]) -> Result<(), DownloadError> {
    verify_catalog_signature_with(payload, sig, PUBLIC_KEY)
}

pub(crate) fn verify_catalog_signature_with(
    payload: &[u8],
    sig: &[u8],
    public_key: &str,
) -> Result<(), DownloadError> {
    let key: [u8; 32] = STANDARD
        .decode(public_key.trim())
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| bad("invalid trusted catalog public key"))?;
    let sig_text = std::str::from_utf8(sig)
        .map_err(|_| bad("invalid catalog signature encoding"))?
        .trim();
    let signature = STANDARD
        .decode(sig_text)
        .ok()
        .and_then(|bytes| Signature::from_slice(&bytes).ok())
        .ok_or_else(|| bad("malformed catalog signature"))?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| bad("invalid catalog public key"))?;
    key.verify_strict(payload, &signature)
        .map_err(|_| bad("untrusted catalog signature"))
}

pub(crate) fn installed(path: &Path) -> Result<Option<ModelRelease>, DownloadError> {
    let record = path.join(PROOF_FILE);
    match std::fs::symlink_metadata(&record) {
        Ok(meta) if meta.file_type().is_file() => {}
        Ok(_) => return Err(bad("installed model proof must be a regular file")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(bad("could not inspect installed model proof")),
    }
    let file = match std::fs::File::open(&record) {
        Ok(file) => file,
        Err(_) => return Err(bad("could not read installed model proof")),
    };
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(MAX_PROOF_BYTES * 2 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| bad("could not read installed model proof"))?;
    if bytes.len() as u64 > MAX_PROOF_BYTES * 2 {
        return Err(bad("installed model proof is too large"));
    }
    let record: Proof =
        serde_json::from_slice(&bytes).map_err(|_| bad("installed model proof is malformed"))?;
    // 旧签名的到期只影响使用该元数据进行新安装，不丢弃用于防降级的历史版本号。
    let meta = record.verify()?;
    if path.file_name().and_then(|name| name.to_str()) != Some(&meta.model_id) {
        return Err(bad("installed model proof does not match its directory"));
    }
    Ok(Some(meta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn rejects_tampering_expiry_wrong_target_minimum_version_and_rollback() {
        let signer = SigningKey::from_bytes(&[42; 32]);
        let public = STANDARD.encode(signer.verifying_key().to_bytes());
        let manifest = b"frozen manifest";
        let payload = serde_json::json!({
            "format": DOMAIN, "model_id": "test", "tag": "test-v2",
            "manifest_sha256": crate::fetch::hex(&Sha256::digest(manifest)),
            "archive_sha256": "a".repeat(64), "min_engine": "0.2.1",
            "issued_at": 20, "expires_at": 30, "sequence": 2
        })
        .to_string();
        let mut signed_msg = Vec::with_capacity(DOMAIN.len() + 1 + payload.len());
        signed_msg.extend_from_slice(DOMAIN.as_bytes());
        signed_msg.push(0);
        signed_msg.extend_from_slice(payload.as_bytes());
        let signature = STANDARD.encode(signer.sign(&signed_msg).to_bytes());
        let signed = Proof::parse(payload.as_bytes(), signature.as_bytes()).unwrap();
        let verified = signed.verify_with(&public).unwrap();
        // Bare payload signature without DOMAIN separator must be rejected.
        let bare_sig = STANDARD.encode(signer.sign(payload.as_bytes()).to_bytes());
        let bare_proof = Proof::parse(payload.as_bytes(), bare_sig.as_bytes()).unwrap();
        assert!(bare_proof.verify_with(&public).is_err());
        assert!(verified.binds(manifest, &"a".repeat(64)));
        assert!(!verified.binds(b"another manifest", &"a".repeat(64)));
        assert!(
            verified
                .check_at("test", "test-v2", "0.2.1", 21, None)
                .is_ok()
        );
        assert!(
            verified
                .check_at("test", "test-v2", "1.6.1-beta.1", 21, None)
                .is_ok()
        );
        assert!(
            verified
                .check_at("test", "test-v2", "0.2.1-beta.1", 21, None)
                .is_err()
        );
        assert!(
            verified
                .check_at("test", "test-v2", "0.2.0", 21, None)
                .is_err()
        );
        assert!(
            verified
                .check_at("test", "test-v2", "0.2.1", 30, None)
                .is_err()
        );
        assert!(
            verified
                .check_at("another", "test-v2", "0.2.1", 21, None)
                .is_err()
        );
        let mut later = signed.verify_with(&public).unwrap();
        later.sequence += 1;
        assert!(
            verified
                .check_at("test", "test-v2", "0.2.1", 21, Some(&later))
                .is_err()
        );
        let tampered =
            Proof::parse(format!("{payload} ").as_bytes(), signature.as_bytes()).unwrap();
        assert!(tampered.verify_with(&public).is_err());
    }

    #[test]
    fn catalog_signature_verification_rejects_tampered_payload_or_sig() {
        let signer = SigningKey::from_bytes(&[7; 32]);
        let public = STANDARD.encode(signer.verifying_key().to_bytes());
        let payload = br#"{"items":[]}"#;
        let sig = STANDARD.encode(signer.sign(payload).to_bytes());
        assert!(verify_catalog_signature_with(payload, sig.as_bytes(), &public).is_ok());
        assert!(
            verify_catalog_signature_with(br#"{"items":[1]}"#, sig.as_bytes(), &public).is_err()
        );
        assert!(verify_catalog_signature_with(payload, b"bad-sig", &public).is_err());
    }
}
