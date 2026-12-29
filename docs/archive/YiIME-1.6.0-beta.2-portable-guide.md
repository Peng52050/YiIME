# 逸输入法（YiIME）Windows 便携版使用说明（v1.6.0-beta.2）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、奕码双方案、方案原子交接与 `v1.6.0-beta.2` 更新要点。

> 本版为 **个人测试版（prerelease）**：功能相对 v1.5.1 有较大改动，建议先在独立目录试用，确认后再迁移 `user/` 目录。

---

## 〇、版本选择与下载

`v1.6.0-beta.2` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.6.0-beta.2-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（奕码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.6.0-beta.2-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **发布标题规范**：`逸输入法 YiIME v1.6.0-beta.2（Windows 便携版）`。该标签为 **prerelease**，不会占用「Latest」正式版标记。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS-windows` 为准。

---

## 一、v1.6.0-beta.2 核心更新要点

- **方案切换原子交接（Wave CA / CB）**：方案切换改为「预检 → 原子提交 → 失败回滚」，切换过程中不再出现主键错位（`wubi86 ↔ yima ↔ yima_yi` 一类身份冲突被统一主键消除）；切换失败会回到原方案与原配置。
- **ModePopup v3**：切换弹窗升级为 v3 形态，图标、模式与方案名提示统一由同一份主键派生，中英切换与方案切换共用一套提示逻辑。
- **奕码拆分为两个独立方案**：奕码（42 顶）与奕码（三定）拆成 `yima_yi` 与 `yima_yi_fixed3` 两套独立方案，规则、码表与配置各自隔离；单字码表（自定义单字码）也随拆分改挂到各自方案下。切换两套奕码请用 `Ctrl+Shift+D`（带 HUD 提示的方案切换）。
- **澄青（CQ）设置页 Tab 改版**：设置程序多页改用下划线子 Tab 组织（外观、候选、词库、语言、快捷键、模型、高级、自定义短语等），全局搜索会一并收录各子 Tab 的行。
- **设置页文案全面本地化**：设置程序内 79 处硬编码中文改为多语言键，7 份语言包同步补齐 78 个键。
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

- **升级自旧版**：请解压到新目录再启用注册，不要直接覆盖正在运行的旧版；确认新版正常后迁移 `user/` 目录即可。旧版自定义的奕码三定单字码表在本版改挂到 `yima_yi_fixed3` 方案下，迁移时一并核对。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
- 本版为测试版，如遇问题请附上 `user/config.toml`（可先脱敏）与复现步骤反馈。
