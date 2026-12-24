//! 模型预打包只读映射缓存键（FNV-1a）：
//! 将 `(模型文件大小/mtime + 运行库版本 + 本机 SIMD 指令集特征)` 编成稳定哈希目录名，
//! 供 ORT `prepacked` 与纯 Rust `.ymq8` 只读 mmap 缓存共用，确保跨机/升级自动失效重建。

use std::fs;
use std::path::{Path, PathBuf};

/// 计算 64 位 FNV-1a 十六进制摘要（16 字符小写）。
pub fn fnv1a_64_hex(parts: &[&[u8]]) -> String {
    let mut h: u64 = 14_695_981_039_346_656_037;
    for part in parts {
        for &b in *part {
            h ^= u64::from(b);
            h = h.wrapping_mul(1_099_511_628_211);
        }
        h ^= 0xff;
        h = h.wrapping_mul(1_099_511_628_211);
    }
    format!("{h:016x}")
}

/// 探测当前 CPU 向量指令特征标签（用于区分预打包权重矩阵布局）。
pub fn cpu_feature_tag() -> String {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        let mut tags = Vec::new();
        if std::arch::is_x86_feature_detected!("avx2") {
            tags.push("avx2");
        }
        if std::arch::is_x86_feature_detected!("avx512vnni") {
            tags.push("avx512vnni");
        } else if std::arch::is_x86_feature_detected!("avx512f") {
            tags.push("avx512f");
        }
        if tags.is_empty() {
            "x86-base".to_owned()
        } else {
            tags.join("+")
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        "aarch64-neon".to_owned()
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
    {
        std::env::consts::ARCH.to_owned()
    }
}

/// 根据模型文件、分词器、运行库版本生成缓存子目录路径。
pub fn prepack_cache_dir(
    cache_root: &Path,
    model_file: &Path,
    tokenizer_file: &Path,
    runtime_version: &str,
) -> PathBuf {
    let file_sig = |path: &Path| -> String {
        let meta = fs::metadata(path).ok();
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        format!("{name}|{size}|{mtime}")
    };
    let s1 = file_sig(model_file);
    let s2 = file_sig(tokenizer_file);
    let cpu = cpu_feature_tag();
    let key = fnv1a_64_hex(&[
        s1.as_bytes(),
        s2.as_bytes(),
        runtime_version.as_bytes(),
        cpu.as_bytes(),
    ]);
    cache_root.join(key)
}

/// 纯 Rust `cpu_fast` 只读 mmap 量化权重格式 `.ymq8` 魔数（8 字节）。
pub const YMQ8_MAGIC: [u8; 8] = *b"YMQ8\x00\x01\x00\x00";
pub const YMQ8_VERSION: u32 = 1;
pub const YMQ8_ALIGN: usize = 64;

/// 向上对齐到 64 字节边界（匹配 AVX-512 / cacheline mmap 映射）。
pub const fn align_up_64(offset: usize) -> usize {
    (offset + (YMQ8_ALIGN - 1)) & !(YMQ8_ALIGN - 1)
}

/// 64 字节定长 `.ymq8` 文件头（小端编码，后续张量数据严格从 64B 偏移起）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ymq8Header {
    pub version: u32,
    pub tensor_count: u32,
    pub data_offset: u64,
    pub data_len: u64,
    pub source_hash: u64,
}

impl Ymq8Header {
    pub fn encode(&self) -> [u8; YMQ8_ALIGN] {
        let mut buf = [0u8; YMQ8_ALIGN];
        buf[0..8].copy_from_slice(&YMQ8_MAGIC);
        buf[8..12].copy_from_slice(&self.version.to_le_bytes());
        buf[12..16].copy_from_slice(&self.tensor_count.to_le_bytes());
        buf[16..24].copy_from_slice(&self.data_offset.to_le_bytes());
        buf[24..32].copy_from_slice(&self.data_len.to_le_bytes());
        buf[32..40].copy_from_slice(&self.source_hash.to_le_bytes());
        buf
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < YMQ8_ALIGN {
            return Err("ymq8 header too short");
        }
        if bytes[0..8] != YMQ8_MAGIC {
            return Err("invalid ymq8 magic");
        }
        let version = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if version != YMQ8_VERSION {
            return Err("unsupported ymq8 version");
        }
        let tensor_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let data_offset = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
        let data_len = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
        let source_hash = u64::from_le_bytes(bytes[32..40].try_into().unwrap());
        if data_offset < YMQ8_ALIGN as u64 || data_offset % (YMQ8_ALIGN as u64) != 0 {
            return Err("ymq8 data_offset must be 64-byte aligned");
        }
        Ok(Self {
            version,
            tensor_count,
            data_offset,
            data_len,
            source_hash,
        })
    }
}

/// 单个 `.ymq8` 张量索引项（相对 `data_offset` 的 64B 对齐偏移与长度）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ymq8TensorEntry {
    pub offset: u64,
    pub len: u64,
}

/// 纯 Rust `cpu_fast` `.ymq8` 64B 对齐只读 mmap 缓存句柄（`WU.1`）。
pub struct Ymq8MmapCache {
    mmap: memmap2::Mmap,
    header: Ymq8Header,
}

impl Ymq8MmapCache {
    /// 打开并完整校验 `.ymq8` 文件（魔数、版本、64B 对齐、`source_hash` 与边界）。
    pub fn open_verified(path: &Path, expected_source_hash: u64) -> Result<Self, String> {
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        // SAFETY: `.ymq8` 由原子 rename 写入且运行期只读，不就地改写。
        let mmap = unsafe { memmap2::Mmap::map(&file).map_err(|e| e.to_string())? };
        let header = Ymq8Header::decode(&mmap).map_err(str::to_owned)?;
        if header.source_hash != expected_source_hash {
            return Err("ymq8 source_hash mismatch".to_owned());
        }
        let end = (header.data_offset as usize)
            .checked_add(header.data_len as usize)
            .ok_or_else(|| "ymq8 length overflow".to_owned())?;
        if end > mmap.len() {
            return Err("ymq8 file truncated".to_owned());
        }
        Ok(Self { mmap, header })
    }

    pub fn header(&self) -> Ymq8Header {
        self.header
    }

    pub fn tensor_slice(&self, index: usize) -> Result<&[u8], &'static str> {
        ymq8_tensor_slice(&self.mmap, index)
    }

    pub fn payload(&self) -> &[u8] {
        let start = self.header.data_offset as usize;
        let end = start + self.header.data_len as usize;
        &self.mmap[start..end]
    }
}

/// 计算模型文件（文件名 + 大小 + 秒级 mtime）的稳定 64 位源哈希，供 `.ymq8` 缓存失效校验。
pub fn ymq8_source_hash(model_file: &Path) -> u64 {
    let meta = fs::metadata(model_file).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = model_file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let sig = format!("{name}|{size}|{mtime}");
    let mut h: u64 = 14_695_981_039_346_656_037;
    for b in sig.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(1_099_511_628_211);
    }
    h
}

/// 原子写出 `.ymq8` 文件：64B 文件头 + 64B 对齐索引表 + 每张量 64B 对齐数据段。
pub fn write_ymq8_file(
    path: &Path,
    source_hash: u64,
    tensors: &[&[u8]],
) -> Result<Ymq8Header, String> {
    let table_raw_len = tensors
        .len()
        .checked_mul(16)
        .ok_or_else(|| "tensor table overflow".to_owned())?;
    let data_offset = YMQ8_ALIGN + align_up_64(table_raw_len);
    let mut entries = Vec::with_capacity(tensors.len());
    let mut cursor = 0usize;
    for t in tensors {
        let aligned = align_up_64(cursor);
        entries.push(Ymq8TensorEntry {
            offset: aligned as u64,
            len: t.len() as u64,
        });
        cursor = aligned
            .checked_add(t.len())
            .ok_or_else(|| "ymq8 data overflow".to_owned())?;
    }
    let data_len = align_up_64(cursor);
    let header = Ymq8Header {
        version: YMQ8_VERSION,
        tensor_count: tensors.len() as u32,
        data_offset: data_offset as u64,
        data_len: data_len as u64,
        source_hash,
    };
    let mut buf = vec![0u8; data_offset + data_len];
    buf[0..YMQ8_ALIGN].copy_from_slice(&header.encode());
    for (i, entry) in entries.iter().enumerate() {
        let base = YMQ8_ALIGN + i * 16;
        buf[base..base + 8].copy_from_slice(&entry.offset.to_le_bytes());
        buf[base + 8..base + 16].copy_from_slice(&entry.len.to_le_bytes());
    }
    for (entry, data) in entries.iter().zip(tensors.iter()) {
        let start = data_offset + entry.offset as usize;
        buf[start..start + data.len()].copy_from_slice(data);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("ymq8.tmp");
    fs::write(&tmp, &buf).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(header)
}

/// 校验并切片读取 `.ymq8` 内存映像中的第 `index` 个张量（零拷贝切片）。
pub fn ymq8_tensor_slice(bytes: &[u8], index: usize) -> Result<&[u8], &'static str> {
    let header = Ymq8Header::decode(bytes)?;
    if index >= header.tensor_count as usize {
        return Err("ymq8 tensor index out of bounds");
    }
    let entry_base = YMQ8_ALIGN + index * 16;
    if entry_base + 16 > header.data_offset as usize || entry_base + 16 > bytes.len() {
        return Err("ymq8 tensor table out of bounds");
    }
    let offset = u64::from_le_bytes(bytes[entry_base..entry_base + 8].try_into().unwrap()) as usize;
    let len =
        u64::from_le_bytes(bytes[entry_base + 8..entry_base + 16].try_into().unwrap()) as usize;
    let start = (header.data_offset as usize)
        .checked_add(offset)
        .ok_or("ymq8 tensor offset overflow")?;
    let end = start.checked_add(len).ok_or("ymq8 tensor end overflow")?;
    if !offset.is_multiple_of(YMQ8_ALIGN) || end > bytes.len() {
        return Err("ymq8 tensor slice misaligned or truncated");
    }
    Ok(&bytes[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_key_changes_with_runtime_version_and_is_deterministic() {
        let k1 = fnv1a_64_hex(&[b"model|100|1", b"ort-1.24.4", b"avx2"]);
        let k2 = fnv1a_64_hex(&[b"model|100|1", b"ort-1.24.4", b"avx2"]);
        let k3 = fnv1a_64_hex(&[b"model|100|1", b"ort-1.25.0", b"avx2"]);
        assert_eq!(k1, k2);
        assert_eq!(k1.len(), 16);
        assert_ne!(k1, k3);
        assert!(!cpu_feature_tag().is_empty());
    }

    #[test]
    fn ymq8_header_roundtrips_and_enforces_64b_alignment() {
        assert_eq!(align_up_64(1), 64);
        assert_eq!(align_up_64(64), 64);
        assert_eq!(align_up_64(65), 128);
        let hdr = Ymq8Header {
            version: YMQ8_VERSION,
            tensor_count: 12,
            data_offset: 128,
            data_len: 4096,
            source_hash: 0xdead_beef,
        };
        let encoded = hdr.encode();
        assert_eq!(Ymq8Header::decode(&encoded), Ok(hdr));
        let mut bad = encoded;
        bad[16..24].copy_from_slice(&100u64.to_le_bytes());
        assert!(Ymq8Header::decode(&bad).is_err());
        assert!(Ymq8Header::decode(&encoded[..16]).is_err());

        let tmp = std::env::temp_dir().join(format!("yima-prepack-{}.ymq8", std::process::id()));
        let t0 = [1u8, 2, 3];
        let t1 = [9u8; 70];
        let written = write_ymq8_file(&tmp, 0x1234, &[&t0, &t1]).unwrap();
        assert_eq!(written.tensor_count, 2);
        assert_eq!(written.data_offset % 64, 0);
        let raw = fs::read(&tmp).unwrap();
        assert_eq!(ymq8_tensor_slice(&raw, 0), Ok(&t0[..]));
        assert_eq!(ymq8_tensor_slice(&raw, 1), Ok(&t1[..]));
        assert!(ymq8_tensor_slice(&raw, 2).is_err());

        let mapped = Ymq8MmapCache::open_verified(&tmp, 0x1234).expect("mmap open verified");
        assert_eq!(mapped.tensor_slice(0), Ok(&t0[..]));
        assert_eq!(mapped.tensor_slice(1), Ok(&t1[..]));
        assert!(Ymq8MmapCache::open_verified(&tmp, 0x9999).is_err());
        let _ = fs::remove_file(&tmp);
    }
}
