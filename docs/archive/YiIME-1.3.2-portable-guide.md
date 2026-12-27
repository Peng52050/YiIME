# 逸输入法（YiIME）Windows 便携版使用说明（v1.3.2）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.3.2` 更新要点。

---

## 〇、版本选择与下载

`v1.3.2` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.3.2-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.3.2-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.3.2 发布标题规范**：`逸输入法 YiIME v1.3.2（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.3.2 核心更新要点

- **`YiIPC v2` 协议治本与高速键入可靠性（Wave BK：`WBK.1`–`WBK.8`）**（Windows）：引入 `SessionKey { client_pid, context_id, focus_epoch }`、单调 `edit_seq` 与 `commit_id` 幂等对账（协议升至 v13），接通 `ReconcileTerminatedV2` / `CommitAckV2` 并修复 `should_keep_server_buffer` 误清服务端缓冲；管道超时降至 `80ms` 快重试并移除直塞原始串；落地四态焦点机（`120ms` 微失焦宽限）、`Router` 快慢通道解耦、`SetSelection` 去重与纯形码切换 HUD，新增 5 类故障注入回归测试（1,000 组 `jian`/`ying` 零提前/零重复上屏）。
- **跨端一致性、热路径优化与主题工作台加固（Wave BL–BN）**（全平台）：Theme Studio 原子写入、`.bak`/`.orig` 双备份、词法级 `JsoncPatcher` 与共享 36 帧 LRU 缓存；新增 `DensityPreset::UltraCompact` 并修复内置/展示主题对比度与分页条；以声明式能力标志替换硬编码方案 ID、跨端对齐 `[scheme.overlay]` 与 `apply_prepared_atomic` 原子切换；热路径去分配、二进制帧 `KeyResult`、`PrefetchVirtualMemory` `4 MiB` 上限；补齐单源目录 YAML 校验、插件 v2 Manifest 声明式沙箱与 FFI 预探测。
- **macOS / Android 多端远端打包与功能对齐（Wave BO：`WBO.1`–`WBO.8`）**（macOS / Android / 全平台）：新增无凭据 QA 构建工作流（`macos-qa.yml` / `android-qa.yml`）与可选正式签名发版工作流（`macos-release.yml` / `android-release.yml`），扩展 `release-publish.yml` 合并多端校验信息；macOS 同步 `WBH.1`/`WBH.2`/`UltraCompact`/`ThemeColorOverrides`/`apply_prepared_atomic`、启用英文标点切换并根治 `#190` 登录界面误进组句；Android 打通 `[scheme.overlay]` JNI、多形码与自定义方案/辅码/反查、外部主题导入与物理键盘极简候选条；新增跨端 `user/` 同步包（`LAN P2P` 指纹 + `WebDAV` 兜底）与纯 Rust `SHA-256` 目录校验器。
- **内置主题精修（`WBK.0`）**（全平台）：内置 10 套主题完成紧凑化与光学对比度校准（`zhiyi` 深海蓝渐变高亮去宽跳、`yima` 补边框、毛玻璃 `surface.a <= 236`）。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.3.2`

## 二、快速上手与目录结构

1. 解压到任意可写目录，双击根目录 `YiIME.exe` 打开控制中心；
2. 点击「启用并注册输入法」完成当前目录注册（含同目录 `yiime_tsf_x86.dll` 配对注册支持）；
3. 通过「打开设置 (`YiIMEConfig.exe`)」管理方案、词库、智能模型、快捷键、外观与主题自定义。

```text
YiIME-portable/
├── YiIME.exe
├── SHA256SUMS
├── README-PORTABLE.txt
├── bin/          # YiIMEServer.exe / YiIMEConfig.exe / yiime_tsf.dll
├── data/         # 只读基础数据与便携下载目录
└── user/         # config.toml / schemes/ / dicts/ / models/ / reverse/ / fonts/ / themes/ / theme-overrides/
```

---

## 三、常见问题与校验

- 升级时请解压到新目录再启用注册，不要直接覆盖正在运行的旧版；确认新版正常后迁移 `user/` 目录即可。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
