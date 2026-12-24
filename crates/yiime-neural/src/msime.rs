//! 水杉输入法 `chinese-ime-lm` 单文件 INT8 字级重排模型适配（支持 4M / 25M）。
//!
//! 权重格式为自描述 `sentence-model.safetensors`（Apache-2.0，零附属文件、零 `onnxruntime.dll`），
//! 通过 [`yiime_core::ChoiceModel`] 接入输入法异步重排通道。

use std::path::Path;
use std::sync::{Arc, Mutex};

use chinese_ime_lm::{Reranker, SentenceModel};
use yiime_core::ChoiceModel;

use crate::NeuralError;

/// 水杉单文件字级重排器：内部复用 `Reranker` 前缀 KV 缓存与暂存缓冲。
pub struct MsimeReranker {
    reranker: Mutex<Reranker>,
    resident_micro: bool,
}

impl MsimeReranker {
    /// 从磁盘 `sentence-model.safetensors` 加载模型（使用只读 mmap 降低加载期私有堆峰值，`WAZ.6`）。
    pub fn open(path: &Path) -> Result<Self, NeuralError> {
        let file = std::fs::File::open(path).map_err(|source| NeuralError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let is_micro = file
            .metadata()
            .map(|m| m.len() <= 10 * 1024 * 1024)
            .unwrap_or(false);
        // SAFETY: Read-only mapping of a local immutable safetensors file; model parses/owns its weights.
        let mmap = unsafe {
            memmap2::Mmap::map(&file).map_err(|source| NeuralError::Io {
                path: path.to_path_buf(),
                source,
            })?
        };
        let mut this = Self::from_bytes(&mmap)?;
        this.resident_micro = is_micro;
        Ok(this)
    }

    /// 从内存字节切片加载模型。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, NeuralError> {
        let resident_micro = bytes.len() <= 10 * 1024 * 1024;
        let model = SentenceModel::load(bytes)
            .map_err(|error| NeuralError::Onnx(format!("chinese-ime-lm: {error}")))?;
        Ok(Self {
            reranker: Mutex::new(Reranker::new(Arc::new(model))),
            resident_micro,
        })
    }
}

impl ChoiceModel for MsimeReranker {
    fn supports_code_candidates(&self) -> bool {
        true
    }

    fn is_resident_micro(&self) -> bool {
        self.resident_micro
    }

    fn is_single_stage(&self) -> bool {
        true
    }

    /// 字级模型不依赖拼音 token 对齐，但必须严格校验候选音节完整覆盖用户输入串，
    /// 杜绝只覆盖首音节的部分前缀单字/短词混入重排池。
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        yiime_core::syllables_cover_keys(keys, syllables).then(|| vec![0])
    }

    /// 不对英文补全做字符级重排。
    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        Vec::new()
    }

    /// 返回每条候选的逐字平均对数概率（越大越符合上文语境）。
    fn score(&self, context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        if texts.is_empty() {
            return Vec::new();
        }
        let Ok(mut reranker) = self.reranker.lock() else {
            return Vec::new();
        };
        reranker.log_probabilities(context, texts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_safetensors_bytes() {
        let err = MsimeReranker::from_bytes(b"not-a-valid-safetensors-model");
        assert!(err.is_err());
    }

    #[test]
    fn syllables_cover_keys_rejects_partial_prefix_and_accepts_full_or_abbrev() {
        assert!(!yiime_core::syllables_cover_keys(
            "shuru",
            &["shu".to_owned()]
        ));
        assert!(yiime_core::syllables_cover_keys(
            "shuru",
            &["shu".to_owned(), "ru".to_owned()]
        ));
        assert!(yiime_core::syllables_cover_keys(
            "shur",
            &["shu".to_owned(), "ru".to_owned()]
        ));
        assert!(yiime_core::syllables_cover_keys(
            "sr",
            &["shu".to_owned(), "ru".to_owned()]
        ));
        assert!(yiime_core::syllables_cover_keys(
            "shu'ru",
            &["shu".to_owned(), "ru".to_owned()]
        ));
        assert!(!yiime_core::syllables_cover_keys(
            "shuru",
            &["shu".to_owned(), "ri".to_owned()]
        ));
    }
}
