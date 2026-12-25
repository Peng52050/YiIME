# 逸输入法（YiIME）Windows 便携版使用说明（v1.2.8）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.2.8` 更新要点。

---

## 〇、版本选择与下载

`v1.2.8` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.2.8-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.2.8-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.2.8 发布标题规范**：`逸输入法 YiIME v1.2.8（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.2.8 核心更新要点

- **零丢字管线与共享信号总线（`WBC.1` / `WBC.2`）**：
  - IPC 帧带单调请求序号：后台重排、云联想与鼠标点选回流的结果按序号对齐，不再抢走上一轮还没提交的组句。
  - 管道断开后 500ms 宽限窗口内同一应用重连，直接无缝续接组句，不再从头重来。
  - 候选窗的吸附范围收窄，跟随时不再频繁抖动。
- **设置页「输入」页按四组分区重排（`WBC.10`）**：
  - 「输入」页拆成「总览 / 音码 / 固定码 / 辅码」四组，顶部常驻「当前方案」总览卡；当前方案、快捷键与各组设置一眼看清。
  - 新增「固定码（Fixed）」分区，固定码方案单独成页配置。
- **模型包统一走纯 Rust Candle（`WBC.9`）**：
  - 知意模型不再区分 Windows 的 ONNX Runtime 与别处的 Candle，统一使用纯 Rust 包。
  - 模型是否过期改为扫 `user/models > downloads/models > data/{models,generated}` 三级目录，并按权重文件 SHA-256 双哈希判新。
  - 模型中心新增「核心权重文件 SHA-256」，下载与校验口径与客户端一致。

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
