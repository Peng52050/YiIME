# 逸输入法（YiIME）Windows 便携版使用说明（v1.2.7）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.2.7` 更新要点。

---

## 〇、版本选择与下载

`v1.2.7` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.2.7-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.2.7-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.2.7 发布标题规范**：`逸输入法 YiIME v1.2.7（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.2.7 核心更新要点

- **Wave BB 智能模型重排防误改与全模式内联隔离（`WBB.1`–`WBB.5`）**：
  - 神经重排硬旁路（Rime / 符号引导 / 分号短语 / 自定义反查 / 算式 / 生僻字 / 原样输入）与拼写纠错、中英混输跨读音对比切回静态打分，彻底消除开启智能模型后字母被误改或卡死（如全拼 `shuru` 误拆卡在 `shu'ru`）的问题；`Inline` / `Both` 模式在纠错态保留原始键入回显。
  - 引入 `ChoiceModel::is_single_stage()` 单阶段模型识别与 `syllables_cover_keys()` 全长覆盖硬门禁；单阶段模型（微擎 4M / 25M）解耦 L1 64 槽页缓存（仅缓存重排前底座并叠加 L2 重排），跳过双阶段 `hybrid` 升级，同档切换保留 `tables` / `marks_scored` 缓存且 `set_surrounding` 无变化短路。
  - IPC `Frame` 新增 `async_pending` 标记；`Window` / `Inline` / `Both` 模式下后台重排回流冻结内联 `preedit` / `cursor` / `typed_keys`，`Embedded` / `Blind` 模式通过 `follow_inline_preedit` 同步内联首选项；TSF 轮询超时放宽至 `120 ms`、引入 `< 3` 次瞬时超时容错不主动断连、非异步等待态空闲轮询降至 `160 ms`。
- **模型适用方案标注（`WBB.6`）**：
  - 设置页模型卡片及 7 语种文案明确标注「微擎 4M / 25M：纯汉字级语言模型，适合形码方案」与「知意系列：拼音条件 + 汉字多头模型，适合音码方案」。
- **设置窗口瞬关优化（`WBB.8`）**：
  - 优化设置窗口关闭响应速度：`CloseRequested` 立即隐藏窗口再退出事件循环，`Drop` 取消未完成后台任务并将滑块挂起配置直接原子落盘。

---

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
