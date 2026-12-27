//! 外部 FFI 运行库预探测（`WBN.4` 净室实现）：
//! 在构建 ONNX / CUDA / 语音等外部会话前，按 `exe_dir -> System32 -> PATH` 顺序纯文件系统探测动态库，
//! 防止缺失依赖或 C++ 异常跨越 FFI 边界直接导致宿主进程 `abort`。

use std::path::{Path, PathBuf};

/// 运行库查找来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOrigin {
    /// 可执行文件所在目录（最高优先级，避免 DLL 劫持到系统旧版本）。
    ExeDir,
    /// Windows 系统目录（`System32`）。
    System32,
    /// `PATH` 环境变量目录。
    PathEnv,
    /// 调用方显式传入的绝对/相对路径。
    Explicit,
}

/// 单次预探测结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeProbeResult {
    /// 实际命中的动态库路径。
    pub path: Option<PathBuf>,
    /// 命中来源。
    pub origin: Option<ProbeOrigin>,
    /// 按顺序实际扫描过的目录列表，便于诊断日志与设置页排障。
    pub searched: Vec<PathBuf>,
}

impl RuntimeProbeResult {
    /// 是否找到可用的运行库文件。
    pub fn is_ready(&self) -> bool {
        self.path.is_some()
    }
}

/// 按 `exe_dir -> System32 -> PATH` 的纯只读顺序构造搜索目录（去重且保持先后）。
pub fn default_search_dirs(
    exe_dir: Option<&Path>,
    system32: Option<&Path>,
    path_env: Option<&std::ffi::OsStr>,
) -> Vec<(ProbeOrigin, PathBuf)> {
    let mut dirs: Vec<(ProbeOrigin, PathBuf)> = Vec::new();
    let mut push_unique = |origin: ProbeOrigin, dir: PathBuf| {
        if dir.as_os_str().is_empty() {
            return;
        }
        if !dirs.iter().any(|(_, existing)| existing == &dir) {
            dirs.push((origin, dir));
        }
    };
    if let Some(dir) = exe_dir {
        push_unique(ProbeOrigin::ExeDir, dir.to_path_buf());
    }
    if let Some(dir) = system32 {
        push_unique(ProbeOrigin::System32, dir.to_path_buf());
    }
    if let Some(raw) = path_env {
        for dir in std::env::split_paths(raw) {
            push_unique(ProbeOrigin::PathEnv, dir);
        }
    }
    dirs
}

/// 在给定目录列表中按顺序探测首个存在的常规文件 `library_name`（不做 `LoadLibrary`）。
pub fn probe_in_dirs(library_name: &str, dirs: &[(ProbeOrigin, PathBuf)]) -> RuntimeProbeResult {
    let mut searched = Vec::with_capacity(dirs.len());
    for (origin, dir) in dirs {
        searched.push(dir.clone());
        let candidate = dir.join(library_name);
        if is_non_empty_file(&candidate) {
            return RuntimeProbeResult {
                path: Some(candidate),
                origin: Some(*origin),
                searched,
            };
        }
    }
    RuntimeProbeResult {
        path: None,
        origin: None,
        searched,
    }
}

/// 使用当前进程环境（`exe_dir -> System32 -> PATH`）探测指定运行库。
pub fn probe_shared_library(library_name: &str) -> RuntimeProbeResult {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let system32 = default_system32_dir();
    let path_env = std::env::var_os("PATH");
    let dirs = default_search_dirs(exe_dir.as_deref(), system32.as_deref(), path_env.as_deref());
    probe_in_dirs(library_name, &dirs)
}

/// 探测显式指定的运行库路径（先校验文件存在且非空，防止空文件/目录触发 FFI `abort`）。
pub fn probe_explicit_library(path: &Path) -> RuntimeProbeResult {
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    if is_non_empty_file(path) {
        RuntimeProbeResult {
            path: Some(path.to_path_buf()),
            origin: Some(ProbeOrigin::Explicit),
            searched: vec![parent],
        }
    } else {
        RuntimeProbeResult {
            path: None,
            origin: None,
            searched: vec![parent],
        }
    }
}

/// 探测 CUDA 运行时是否可能可用（Windows 查 `cudart64_*.dll` / `nvcuda.dll`）。
pub fn cuda_runtime_ready() -> bool {
    #[cfg(windows)]
    {
        probe_shared_library("nvcuda.dll").is_ready()
            && ["cudart64_12.dll", "cudart64_110.dll"]
                .iter()
                .any(|name| probe_shared_library(name).is_ready())
    }
    #[cfg(not(windows))]
    {
        probe_shared_library("libcuda.so.1").is_ready()
            || Path::new("/usr/local/cuda/lib64/libcudart.so").is_file()
    }
}

/// 探测 ONNX Runtime 是否就绪（可选显式路径优先，否则按 `exe_dir -> System32 -> PATH` 查找）。
pub fn onnx_runtime_ready(explicit: Option<&Path>) -> RuntimeProbeResult {
    if let Some(path) = explicit {
        return probe_explicit_library(path);
    }
    #[cfg(windows)]
    let name = "onnxruntime.dll";
    #[cfg(target_os = "macos")]
    let name = "libonnxruntime.dylib";
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let name = "libonnxruntime.so";
    probe_shared_library(name)
}

fn default_system32_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("SystemRoot")
            .or_else(|| std::env::var_os("WINDIR"))
            .map(|root| PathBuf::from(root).join("System32"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn is_non_empty_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_order_is_exe_dir_then_system32_then_path_and_dedups() {
        let base = crate::test_support::Scratch::new("runtime-probe");
        let exe = base.0.join("exe");
        let sys = base.0.join("sys32");
        let extra = base.0.join("path");
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::create_dir_all(&extra).unwrap();

        let path_env = std::env::join_paths([sys.clone(), extra.clone()]).unwrap();
        let dirs = default_search_dirs(Some(&exe), Some(&sys), Some(&path_env));
        assert_eq!(
            dirs,
            vec![
                (ProbeOrigin::ExeDir, exe.clone()),
                (ProbeOrigin::System32, sys.clone()),
                (ProbeOrigin::PathEnv, extra.clone()),
            ]
        );

        let dll = "onnxruntime.dll";
        std::fs::write(extra.join(dll), b"stub-path").unwrap();
        let hit_path = probe_in_dirs(dll, &dirs);
        assert_eq!(hit_path.origin, Some(ProbeOrigin::PathEnv));

        std::fs::write(sys.join(dll), b"stub-sys").unwrap();
        let hit_sys = probe_in_dirs(dll, &dirs);
        assert_eq!(hit_sys.origin, Some(ProbeOrigin::System32));

        std::fs::write(exe.join(dll), b"stub-exe").unwrap();
        let hit_exe = probe_in_dirs(dll, &dirs);
        assert_eq!(hit_exe.origin, Some(ProbeOrigin::ExeDir));
        assert_eq!(hit_exe.path, Some(exe.join(dll)));
    }

    #[test]
    fn empty_or_missing_library_is_rejected() {
        let base = crate::test_support::Scratch::new("runtime-probe-empty");
        let empty = base.0.join("empty.dll");
        std::fs::write(&empty, b"").unwrap();
        assert!(!probe_explicit_library(&empty).is_ready());
        assert!(!probe_explicit_library(&base.0.join("missing.dll")).is_ready());
    }
}
