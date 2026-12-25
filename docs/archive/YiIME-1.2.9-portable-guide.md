# 逸输入法（YiIME）Windows 便携版使用说明（v1.2.9）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.2.9` 更新要点。

---

## 〇、版本选择与下载

`v1.2.9` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.2.9-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.2.9-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.2.9 发布标题规范**：`逸输入法 YiIME v1.2.9（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.2.9 核心更新要点

- **零丢字管线与账本协议收口（Wave BD：`WBD.2/10/12/13/14/17`）**（Windows / 全平台）：
  - 32 槽 `PendingCommitJournal` + `CommitAck` + `ReconcileTerminated` 账本协议，彻底移除 `GetMessageTime()` 依赖，杜绝按键/提交丢失与重复；零丢字会话令牌保证后台重排、云联想与点选回流按序号对齐，不抢未提交的组句。
  - `WBD.10` 词库状态分级与排序可解释性（区分 `dict-chars.yi` 与 `base-phrases.yi` 三态、导出 `CandidateRankTrace` 诊断 API）；`WBD.12` 符号表作用域预览与容错（12 位摘要、覆盖顺序与遮蔽数量展示，损坏 `.yisym` 保留旧表）；`WBD.13` 消除回查热点与 128 MiB LRU 字节预算；`WBD.14` 按方案隔离学习/自动构词；`WBD.17` 设置页联动预览与响应计时、7 语种 1602 键全等校验。
- **全量优化报告整合与发布/签名闭环（Wave BE–BG：`WBE.1`–`WBE.7`、`WBF.1`–`WBF.3`、`WBG.1`–`WBG.4`）**（全平台）：
  - Windows 安装器数据真源、32 位 TSF DLL 签名顺序、`release-publish.yml` 加固与 `SHA256SUMS.sig` 签发；版本治理 `--mode dev|release`、受控增量包与 `.githooks` 修复；macOS 三 App 与 Linux `install.sh` / systemd / Fcitx5 命名与契约统一。
  - 办公低耗预设（默认关闭重动画与毛玻璃）；内置主题对比度与 `inline` 单底端翻页器优化；设置页 IA 优化与 7 语种 1691 键零硬编码中文；单一 `RankingPolicy` 统一词库/简码优先级真源；拆分 7 个超大文件并接入 CI 行数棘轮门禁；`yima-* → yiime-*` 命名收口与 `vendor/cosmic-text` 内嵌固化，消除第三方组织 git 依赖。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.2.9`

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
