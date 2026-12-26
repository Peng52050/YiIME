# 逸输入法（YiIME）Windows 便携版使用说明（v1.3.0）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.3.0` 更新要点。

---

## 〇、版本选择与下载

`v1.3.0` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.3.0-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.3.0-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.3.0 发布标题规范**：`逸输入法 YiIME v1.3.0（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.3.0 核心更新要点

- **TSF 与 Hook 零丢字/零拆词底座（Wave BI：`WBI.1`–`WBI.4`）**（Windows）：
  - 新增 `DocPreeditLedger` 真实落盘账本，替换 `server_stale + client.commit()` 强拆首键逻辑，消除快打 `yi` 拆出首字母 `y` 直接上屏与失焦/切英文吞未落盘文本。
  - 建立 `OnTestKeyDown` 吃键后 `OnKeyDown` 必达契约，修复 60 秒管道休眠唤醒吞首键；异步 `UpdateSession` 两级准入，非空 `commit` 跨子焦点微抖动必达写入；免注册 Hook 注入放宽为同进程同顶级窗口绑定（`GA_ROOT`）。
- **真·前瞻引导状态机与辅码防黑洞（`WBI.5`–`WBI.7`）**（全平台）：
  - 新增 `reverse_guide.rs`，解除反查前缀强制小写死锁并支持大写 `Y`/`Z` 与 25 键形码闲置单字母无冲突反查；落地 30 键 `` ` `` 与 `` `y `` / `` `b `` / `` `x `` 1 键前瞻无损分流，统一 `` `y `` 与 `z` 双拼反查解码；26 键辅码达 2 码上限自动脱出回归主缓冲并解除 0 候选空格死锁。
- **反查开关体系全面修正与控制中心（`WBI.8`–`WBI.9`）**（Windows / 设置页）：
  - `rebuild_compiled_keymap` 统一读取已启用的全 5 路反查前缀，关开关立即清零 `EatBitmap`；拆出独立 `reverse_panel.rs` 统一反查控制中心，提供实时生效/冲突状态徽章、纯音码下置灰形码单键快查、聚合 `?` 与 `R/U/N/V` 引导开关、清空前缀双向联动关闭子开关、导入 `.yirev` 不再暗改总开关。
- **效率与外观专项（Wave BH：`WBH.1`–`WBH.5`）**（Windows / 全平台）：
  - 退格删词重打改选同步强化新词权重（隐私模式与关闭学习不写入）；本地零延迟一键续写与 `Tab`/`Shift+Tab` 两级采纳；可选光标旁 1 秒瞬态模式切换气泡（`[status_bar] transient_mode_bubble`）；免黑名单自动游戏通道（`EnumProcessModulesEx` 检测缺失 `yiime_tsf.dll`）、15 秒布防状态机与 `SendInput` 受阻 `WM_CHAR` 兜底；非破坏性主题配色覆写（`user/theme-overrides/<theme>.toml`）、最坏黑白桌面 WCAG 对比度仪与无损 JSONC 补丁导出（含外观页 `color_tweaks.rs`）。
- **内置主题竖排对齐修复（`WEXT.5`）**（全平台）：4 套内置主题（`yima`、`glass`、`shuishan-glass`、`slate`）将 `hl_indicator` 移入 `highlight.children` 内部，根治竖排表格首选右移一列与左侧指示竖条穿字；同步 7 语种语言包（1705 键全等）。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.3.0`

## 二、快速上手与目录结构

1. 解压到任意可写目录，双击根目录 `YiIME.exe` 打开控制中心；
2. 点击「启用并注册输入法」完成当前目录注册（含同目录 `yiime_tsf_x86.dll` 配对注册支持）；
3. 通过「打开设置 (`YiIMEConfig.exe`)」管理方案、词库、智能模型、快捷键与外观。

```text
YiIME-portable/
├── YiIME.exe
├── SHA256SUMS
├── README-PORTABLE.txt
├── bin/          # YiIMEServer.exe / YiIMEConfig.exe / yiime_tsf.dll
├── data/         # 只读基础数据与便携下载目录
└── user/         # config.toml / schemes/ / dicts/ / models/ / reverse/ / fonts/ / themes/
```

---

## 三、常见问题与校验

- 升级时请解压到新目录再启用注册，不要直接覆盖正在运行的旧版；确认新版正常后迁移 `user/` 目录即可。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
