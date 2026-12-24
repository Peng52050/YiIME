# 逸输入法（YiIME）Windows 便携版使用说明（v1.2.6）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.2.6` 更新要点。

---

## 〇、版本选择与下载

`v1.2.6` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.2.6-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.2.6-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.2.6 发布标题规范**：`逸输入法 YiIME v1.2.6（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.2.6 核心更新要点

- **Wave AX（`WAX.1`–`WAX.10`）**：
  - 6 级表驱动 `CompiledKeymap` 与冲突避让记录，支持单轴互斥、显式音形混输快捷键轮切与 `SchemeOverlay` 参数跟随；
  - 64 B `VisibleStateSnapshot` 内嵌 `EatBitmap` 与 `KeyResult` 同步 `updated_input`；
  - 纯形反查挂起 30 键额外符号并新增 `pinyin_scheme` 下拉选择双拼；
  - 双拼+形码混输禁前缀顶字并自动降级 Direct 辅码；
  - 5 槽分层词库与单字底座/英文资源热替换接口；代际 `lexicon-<hash16>.yi` + `active.manifest.json` 规避 Windows `mmap` 写锁；
  - 统一 Release 标题命名与双通道 Ed25519 验签更新索引。
- **Wave AY / AZ / BA 安全与可靠性加固**：
  - 物理分流 `qa` / `release` / `signed` 便携包构建档案，`release-publish.yml` 拒绝晋升含 `QA-ONLY.txt` 或默认关更新的测试包，并在转正前完成 `releases.json[.sig]` 签发上传；
  - 修复 Windows 安装器旧名引用（`yiime.iss` / `YiIMEServer.exe` / `YiIMEConfig.exe` / `.yi/.yim`）并支持打包前内层 MSVC 二进制签名；
  - `RemoteIndex` 解析前强制校验 Ed25519 伴生签名 `index.json.sig`；
  - 共享状态页升级为 `UserSid + SessionId` 命名、AppContainer/Low-IL 只读 SDDL 与奇偶 Seqlock；
  - 词库优先级拆分 `Personal=5 / Base=6 / General=7 / Domain=8`，修复 `user_word_priority_top`、`Boost` 档与 `TtlPin` 锁定顺序；
  - 引入 `ChoiceModel::supports_code_candidates()` 打通 `msime-` 纯形码整句重排，`MsimeReranker` 改为只读 `mmap` 并豁免 4M 常驻模型空闲卸载；
  - 严格执行 `max_context_chars = 0` 空上文隐私闸；离线模型导入识别 `sentence-model.safetensors`；移除 `zhangju-full` 异构 `.zip` 外链并同步 `builtin.json`；
  - 冷启动跳过重复同步 `icacls.exe`（`.acl-v1`）、加载 `public/punctuation.yaml`；删除词库补发重载通知并自动清理过期 `removed/` 备份；
  - `MeasureCache` 升级零分配 `u64` 双代淘汰；接线 `deferred_script_fonts` 补充繁体 `msjh.ttc` 与 CJK Ext-B/G 回退；通用形码开放自动造词并支持 30 键符号编码与简码判重；
  - `public/symbols.yaml` 默认叠加在内置底座之上；候选窗玻璃支持 `35%–96%` 与 Win10 圆角门禁；设置窗切至稳态 Mica 与 `820pt` 宽度并校准 Fluent `gamma`。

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
