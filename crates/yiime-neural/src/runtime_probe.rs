//! 零依赖 FFI 运行库预探测（`WBN.4` 净室实现）：
//! 在加载 ONNX Runtime / CUDA 等外部动态库前校验文件可用性，
//! 按 `explicit -> exe_dir -> System32 -> PATH` 顺序纯只读探测，防止跨 FFI 边界 `abort`。

use std::path::{Path, PathBuf};

/// 校验显式运行库路径是否为非空常规文件。
pub fn is_valid_runtime_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// 按 `exe_dir -> System32 -> PATH` 顺序查找首个非空动态库文件。
pub fn find_runtime_library(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        dirs.push(exe_dir);
    }
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        dirs.push(PathBuf::from(root).join("System32"));
    }
    if let Some(raw) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&raw));
    }
    dirs.into_iter()
        .map(|dir| dir.join(name))
        .find(|candidate| is_valid_runtime_file(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_or_empty_runtime_file() {
        let dir = std::env::temp_dir().join(format!("yiime-neural-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("onnxruntime.dll");
        std::fs::write(&empty, b"").unwrap();
        assert!(!is_valid_runtime_file(&empty));
        assert!(!is_valid_runtime_file(&dir.join("missing.dll")));
        std::fs::write(&empty, b"ok").unwrap();
        assert!(is_valid_runtime_file(&empty));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
