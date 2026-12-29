# 逸输入法（YiIME）Windows 便携版使用说明（v1.6.0）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、奕码双方案、方案原子交接与 `v1.6.0` 正式版更新要点。

---

## 〇、版本选择与下载

`v1.6.0` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.6.0-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（奕码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.6.0-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **发布标题规范**：`逸输入法 YiIME v1.6.0（Windows 便携版）`。该标签为 **stable 正式版**，会占用「Latest」正式版标记。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.6.0 核心更新要点

- **方案切换状态一致性、回执五态与 TSF 可靠性加固（Wave CC）**：方案切换失败时不再发布无效的方案/配置/页大小状态；`ReloadAck` 新增 `Accepted` / `Deferred` / `Applied` / `Rejected` / `Superseded` 五态，组句中触发重载会如实返回 `Deferred`，不再误报成功；`SchemeBootGuard` 移至单实例互斥之后初始化以消除竞态；冷启动统一装配配置；对未安装自定义音码的方案给出明确拦截，导出无源表模板标记为草稿且拒绝覆盖已有方案；方案循环回滚还原全部状态；32 位 TSF DLL 统一静态 CRT，共享内存客户端降权以适配 UWP / AppContainer。
- **澄青全模块图标、原语与核心外观双栏页 1:1 复刻（Wave CD）**：设置页新增澄青内联线性 SVG 图标集与布局原语，侧栏切换为澄青单色着色图标；核心外观分「窗口 / 主题 / 布局」三页呈现，含实算 WCAG 对比度与真实渲染预览；全量 16 套内置主题名接入 7 语种本地化；输入页新增「确定性形码预设」按钮，一键关闭自动学习、调频、自动构词与整句。
- **主题对比度、效率降耗与 Wave BW 缺陷修复**：修正 `yiime-jade` 继承关系与浅色差异色并精简字体栈，提升 `slate` / `yima` / `high-contrast-light` 对比度；修复子 Tab 卡片泄漏、屏蔽词计数错表与长句首屏限流；多处热重载、缓存复用与后台线程优化降低运行开销；修复 `Wave BW` 屏蔽词精确拦截、英文后半角标点、`direct_aux_first` 顺序、MCP 工具名校验与数字后量词提权等问题。
- **双位宽 TSF**：包内同时提供 `bin/yiime_tsf.dll`（PE32+，64 位）与 `bin/yiime_tsf_x86.dll`（PE32，32 位），32 位宿主可正常注册。

---

## 二、快速上手与目录结构

1. 解压到任意可写目录，双击根目录 `YiIME.exe` 打开控制中心；
2. 点击「启用并注册输入法」完成当前目录注册（含同目录 `yiime_tsf_x86.dll` 配对注册支持）；
3. 通过「打开设置 (`YiIMEConfig.exe`)」管理方案、词库、智能模型、快捷键、外观与主题自定义。

```text
YiIME-portable/
├── YiIME.exe
├── SHA256SUMS
├── README-PORTABLE.txt
├── bin/          # YiIMEServer.exe / YiIMEConfig.exe / yiime_tsf.dll / yiime_tsf_x86.dll
├── data/         # 只读基础数据与便携下载目录
└── user/         # config.toml / schemes/ / dicts/ / models/ / reverse/ / fonts/ / themes/ / theme-overrides/
```

---

## 三、常见问题与校验

- **升级自旧版**：请解压到新目录再启用注册，不要直接覆盖正在运行的旧版；确认新版正常后迁移 `user/` 目录即可。旧版自定义的奕码三定单字码表挂在 `yima_yi_fixed3` 方案下，迁移时一并核对。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
- 如遇问题请附上 `user/config.toml`（可先脱敏）与复现步骤反馈。
