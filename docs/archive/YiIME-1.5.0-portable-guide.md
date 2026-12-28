# 逸输入法（YiIME）Windows 便携版使用说明（v1.5.0）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.5.0` 更新要点。

---

## 〇、版本选择与下载

`v1.5.0` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.5.0-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.5.0-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.5.0 发布标题规范**：`逸输入法 YiIME v1.5.0（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.5.0 核心更新要点

- **全拼与顶功/形码一体化高速输入治本（Wave BU：`YiInput Architecture v5.0`）**（Windows / 全平台）：将 `SingleFlightEditor v2` 重构为五态闭环（`Idle`/`Scheduled`/`Running`/`RunningDirty`/`RetryPending`）消除连击接力死锁与同步拒绝丢字；分离未落盘 `preedit` 与 `orphan_range_backup` 非破坏双锚点回收并加入同进程前台 + `250ms` 快打窗口因果保护；顶功段边界改为单会话原地 `SetText + ShiftStart` 原子交接；`no_pattern_dp` 增加 2 槽记忆化（3 遍压为 1 遍），L0 过渡键短路同步纠错并补齐 `AtomicU64` 抢占取消令牌、Top-K 桶上限（精确 64 + 前缀 32）与 `L1Debounce`（`25ms`）；新增 64 B `YiBusKeyEntryV5` 自愈快照、无锁三槽 `TripleBufferFrameBus`、`WM_YI_BUS_COMMIT` 事件唤醒、`ShadowComposer` 乐观回显、屏障保序折叠与全屏检测 `500ms` 缓存；首屏标注窄化至前 12 条并冻结爆发期背景材质切换，配套 `Fast-5 + 顶功` 1,000 轮混沌矩阵回归。
- **标点先上屏候选改为缺省开启（`WBT.3` / `WBT.5`）**（全平台）：组句中敲标点先上屏高亮候选再补该标点，`nihao,` 一气打完「你好，」；不会转全角的符号（`-` `/` `@` 等）也照此办理（原样半角附着），拼音没有候选时按敲的原样上屏（`gpt` 后按 `-` 得到 `gpt-`）；`https://`、`www.`、`C++`、邮箱地址等显式英文令牌自动豁免，继续整段原样上屏。想要旧行为（标点进英文直输段）可在「设置 → 输入法切换 → 标点与符号」里关掉「标点先上屏候选」。
- **统一反查与自定义四键引导符（Wave BV：`WBV.1`–`WBV.3`）**（全平台）：新增反查「总引导符」`master_prefix` 一键批量替换 4 路前缀（保留第二位区分符）；`?` 问字反查与 `R/U/N/V` 随 `[reverse_lookup] enabled` 总开关联动关闭且打开时仍可独立关闭；新增可自定义四键引导符 `[general] letter_guide_runv_keys`（默认 `"RUNV"`，区分大小写，支持字母或符号）。
- **30 键位与符号顶字协议及体验精修（Wave BT / WBQ / WBR）**（全平台）：打通最大 30 键位与全拼符号智能顶字上屏及 Rime `speller` 三元组导入；补齐 `WBQ.1` 盲测门禁、`WBQ.2` 智能模型只重排不生成硬契约、`Insert` 仅上屏已选片段、翻译 Tip 独立槽位与 8 步右键撤销快照；打通 `PanelDensity` 三档密度（舒适 / 紧凑 / 极紧凑）全链路接线与横排方向键「候选优先」开关、简码导入冲突分类与前 5 条样例、LRU 内容指纹与后台重载代际守卫、设置搜索过期结果丢弃。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.5.0`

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
