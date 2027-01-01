# 逸输入法（YiIME）Windows 便携版使用说明（v1.6.1-beta.3）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、飞羽母版图标与印章、主题换代与 `v1.6.1-beta.3` 内测版更新要点。

> 本版为 **内测版（Pre-release）**：功能改动较大，建议先在独立目录试用，确认后再迁移 `user/` 目录。

---

## 〇、版本选择与下载

`v1.6.1-beta.3` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.6.1-beta.3-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（奕码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.6.1-beta.3-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **发布标题规范**：`逸输入法 YiIME v1.6.1-beta.3（Windows 便携版）`。该标签为 **Pre-release**，不会占用「Latest」正式版标记（`v1.6.0` 仍是正式版）。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.6.1-beta.3 核心更新要点

- **默认权威排序与词库中心 4 槽调节**（Windows / 全平台）：默认顺序确立为 T1 全局简码 ≥ T2 方案单字简码 ≥ CustomPhrase 自定义短语 ≥ 30 分钟 TtlPin，支持 `top_rank_order` 4 槽配置与词库中心拖拽 / ↑↓ 调节及一键 Reset。
- **直接辅码双通道与音形混输加固**（Windows / 全平台）：直接辅码下仍放开 `;` 进引导键辅码态（除非键盘方案占用 `;`）并新增实时诊断条；音形混输态保留内置 `general.yi` 不误屏蔽；`InputGraph` 确立为双拼唯一解码主干；双拼支持三选一行内显示（expanded bian / raw bm / both bm(bian)）且候选区旁注规则一致。
- **极简双入口反查与方案族管理**（全平台）：默认仅保留统一 `` ` `` 总入口（空+空格还原 `` ` ``；纯数字直走四角号码；字母合并全拼+构字部件+五笔画）与 `z` 临时音码，全部输入字母不区分大小写（修 `zHAO` 误判英文直输、`apply_master_prefix` 不复活空子前缀）；导入支持 `#@category:`；appearance 三页签接 `sticky_split_pane`；新增 `scheme_family` 与「42顶 ↹ 3定」切换、`key_hint_import` 校验及 `InputTab::Manage` 键位提示集中入口。
- **修**（Windows / 全平台）：补 `mixed:` 缺音码门禁跳过告警（F-11）、纯形码健康报告补 `code:<key>`（F-16），核实 F-15/UI-14/PreserveKey 告警闭环；全仓单测 1,292 passed / 0 failed、4 项静态门禁 0 警告。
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
- **主题换代**：本版沿用 4 套中国风主题（青花瓷 / 竹影 / 荷韵 / 江南）并统一内置 `yiime-jade`（薄荷 · 清凉薄荷）；旧主题自定义文件仍可留在 `user/themes/` 中手动导入。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
- 如遇问题请附上 `user/config.toml`（可先脱敏）与复现步骤反馈。
