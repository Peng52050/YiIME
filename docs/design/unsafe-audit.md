# 平台 FFI `unsafe` 安全不变量与品牌命名规范（`WBG.3`）

## 1. 品牌与二进制命名术语表

| 类别 | 标准名称（对外/主流程） | 兼容白名单（仅升级清理/旧包迁移） |
| :--- | :--- | :--- |
| 产品品牌 | `YiIME` / `逸码` | `Yima`（历史仓库目录名、旧数据路径回退读取） |
| Windows 服务进程 | `YiIMEServer.exe` | `yima-server.exe`、`yima-server.old-*` |
| Windows 设置程序 | `YiIMEConfig.exe` | `yiime-settings.exe` |
| Windows TSF DLL | `yiime_tsf.dll`（64 位）/ `yiime_tsf_x86.dll`（32 位） | 旧版注册清理路径 |
| Linux systemd / desktop | `yiime-server.service` / `yiime-server.desktop` / `yiime-settings` | 旧版升级脚本卸载清理项 |
| macOS Bundle 可执行名 | `yiime-macos` / `yiime-settings` / `yiime-clipboard` | 无（新包严格统一） |
| 数据容器格式 | `.yi` / `.yim` / `.yiz` | `.qj` / `.qjm` / `.qjz`（兼容读取与锁定源解包） |

## 2. 关键 `unsafe` 边界与不变量

### 2.1 Windows 键盘与焦点钩子（`apps/windows/server/src/hook.rs`）
- **单实例互斥体（`CreateMutexW` / `CloseHandle`）**：使用固定静态宽字符串 `Local\\YiIMEServerHook`，仅在 `ERROR_ALREADY_EXISTS` 分支与 `Drop` 中各关闭一次自有句柄。
- **低级键盘钩子（`SetWindowsHookExW` / `CallNextHookEx`）**：仅在 `code >= 0` 且 `lparam != 0` 时按 Win32 契约将 `lparam.0` 解引用为 `&KBDLLHOOKSTRUCT`，回调内不保存该借用且不阻塞，异常与非目标事件一律透传 `CallNextHookEx`。
- **合成输入（`SendInput`）**：栈上切片长度与 `size_of::<INPUT>()` 严格匹配，输入事件仅在确认未处于私密/密码框时下发。
- **焦点与光标（`GetGUIThreadInfo` / `ClientToScreen` / `GetCursorPos`）**：全部结构体使用 `Zeroed` / `cbSize` 初始化，返回值失败即降级跳过，不解引用空句柄。

### 2.2 Windows TSF 服务连接与共享内存（`apps/windows/tsf`）
- **COM 接口与 BSTR**：所有 `ITf*` 调用限定在宿主 STA 线程；对外回调绑定代次 `comp_gen`，避免迟到回调读写已销毁上下文。
- **64 B `VisibleStateSnapshot` 共享内存**：固定 `#[repr(C)]` 与原子 seq/flag 读写，跨进程映射严格按固定字节长度校验，不越界解引用，不泄露明文输入内容。

### 2.3 Windows 安装/维护启动器（`apps/windows/launcher`）
- **权限检测与提权（`OpenProcessToken` / `GetTokenInformation` / `ShellExecuteExW`）**：`GetCurrentProcess()` 伪句柄无需关闭；`OpenProcessToken` 返回的 `token` 在同一函数出口精确关闭一次。
- **进程与锁管理（`owned_process.rs` / `rm_locks.rs`）**：Job Object 与 Restart Manager 会话均通过 RAII `Drop` 释放句柄与会话，避免句柄泄漏与误杀非自有进程。

### 2.4 Rust 内存安全边界
- 核心引擎 `crates/yiime-core`、词库 `crates/yiime-dictionary`、排序策略 `RankingPolicy` 及渲染层 `crates/yiime-render` 无业务级 `unsafe` 指针操作（仅依赖 `memmap2` 只读映射受校验头部的词库容器）。
