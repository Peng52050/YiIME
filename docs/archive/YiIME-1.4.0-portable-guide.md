# 逸输入法（YiIME）Windows 便携版使用说明（v1.4.0）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.4.0` 更新要点。

---

## 〇、版本选择与下载

`v1.4.0` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.4.0-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.4.0-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.4.0 发布标题规范**：`逸输入法 YiIME v1.4.0（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.4.0 核心更新要点

- **高速键入底层治本（Wave BP：`WBP.1`–`WBP.8`）**（Windows / 全平台）：
  - 默认预编辑切至 `PreeditMode::Window` 杜绝行内终止竞态；彻底移除 `80ms` 超时盲目重发 `Key`（根治 `70/70` 重复首字母与 `18/18` 丢空格提交）。
  - 新增 `yiime-ipc::shm_journal` 无锁 SPSC 击键日志环与 `KeySeqDeduper` 幂等原语；TSF 修复 `GraceParked` 微失焦脑裂、异常分支提前 `end_composing` 漏写首字母、`fallback_insert_printable` 双写与写前记账，并将 `OnCompositionTerminated` 改为冻结 `baked_orphan` 对账。
  - `ledger` 改为严格真实前缀匹配（含非 BMP）并防同代次乱序帧倒退；移除组句进出期 `26× PreserveKey` 动态 COM 风暴；`--hook-mode` 按同进程顶层窗口归一且禁超时丢键；候选窗补齐 `rcCaret` / 窗口安全锚点兜底；L0 分页缓存常驻开启、移除单线程同步 `Accurate` 阻塞并打通 `Incognito` 断管重连续接。
- **方案切换原子性与界面可读性修复（Wave BR：`WBR.1`–`WBR.3` / `WBR.7`）**（Windows / 全平台）：`SchemeSlot::apply_prepared_atomic_for` 严格区分主动关闭与目标形码缺失，缺表/坏表拒绝卸载旧表并返回错误；`restore_scheme_baseline` 轮切全量还原调频 / 学习 / 构词 / 整句 4 项状态；延后重载保留强制重读标志，基础单字底座仅在成功打开后推进时间戳；校准 Windows GDI 候选序号及辅助文字对比度（普通与选中底色均 `>= 4.5:1`）。
- **竞品净室能力补齐（Wave BQ：`WBQ.3`–`WBQ.4`）**（全平台）：新增零正则依赖线性时间本机隐私脱敏网关（`privacy_redact`，外发云端前遮盖代码块 / Bearer Token / API Key / URL / 本地路径并可逆还原）与轻量 `MCP (stdio)` 批量造词安全校验契约（`mcp_words`，密码态一律拒绝）。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.4.0`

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
