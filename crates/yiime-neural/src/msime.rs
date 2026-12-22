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
}

impl MsimeReranker {
    /// 从磁盘 `sentence-model.safetensors` 加载模型。
    pub fn open(path: &Path) -> Result<Self, NeuralError> {
        let bytes = std::fs::read(path).map_err(|source| NeuralError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_bytes(&bytes)
    }

    /// 从内存字节切片加载模型。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, NeuralError> {
        let model = SentenceModel::load(bytes)
            .map_err(|error| NeuralError::Onnx(format!("chinese-ime-lm: {error}")))?;
        Ok(Self {
            reranker: Mutex::new(Reranker::new(Arc::new(model))),
        })
    }
}

impl ChoiceModel for MsimeReranker {
    /// 字级模型不依赖拼音 token 对齐；只要当前候选覆盖有效输入即可进入重排比较。
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (!keys.is_empty() && !syllables.is_empty()).then(|| vec![0])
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
}
