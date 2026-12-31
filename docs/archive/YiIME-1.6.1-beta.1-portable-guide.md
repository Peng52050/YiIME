# 逸输入法（YiIME）Windows 便携版使用说明（v1.6.1-beta.1）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、主题换代与 `v1.6.1-beta.1` 内测版更新要点。

> 本版为 **内测版（Pre-release）**：功能改动较大，建议先在独立目录试用，确认后再迁移 `user/` 目录。

---

## 〇、版本选择与下载

`v1.6.1-beta.1` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.6.1-beta.1-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（奕码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.6.1-beta.1-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **发布标题规范**：`逸输入法 YiIME v1.6.1-beta.1（Windows 便携版）`。该标签为 **Pre-release**，不会占用「Latest」正式版标记（`v1.6.0` 仍是正式版）。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.6.1-beta.1 核心更新要点

- **Trellis 五层正交架构重构（`Stage 1`–`Stage 5`）**（全平台）：新增编码投影管线（1-bit 字符定格标记 + 四正交动词 + 五种批量映射作用域）、区间词图求解模型（消除长句 16 条路径上限截断）、长句直接辅码字位约束状态机、词库资产与逻辑解耦模型、分期提交与幂等撤销队列，以及可选的脱敏追踪；默认不改动老用户的词序与配置。
- **主题库换代：4 套中国风主题上线、11 套旧主题下线**（全平台）：新增 **青花瓷 · Porcelain**、**竹影 · Bamboo**、**荷韵 · Lotus Rhyme**、**江南 · Jiangnan** 四套原创中国风双态主题（`v2.4.0` 标准，浅色 / 深色各一组 WCAG 对比度指标），配套中文纹样 SVG（`apps/settings/assets/motifs/`，含青花瓷、竹影、荷韵、江南与玉印）；同时下线 11 套旧主题。旧主题的自定义文件仍可留在 `user/themes/` 中，需手动导入。
- **按需启动器**（Windows）：启动器改为按需拉起并托管输入法服务进程，退出路径更干净，子进程生命周期与提权等待都有明确处理。
- **IPC / 规则 / 安全修复（Wave CE–CF）**（Windows / 全平台）：修复多读音双拼次读直接辅码与聚拢锁字失效、逐候选重复查表、符号与分号表重复重读、运行期事务切换未纳入崩溃守卫、主题对比度校验、设置页快捷键冲突摘要与预览缓存键混淆三档密度等问题；新增重复依赖棘轮检查与模型发布签名脚本。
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
- **主题下线**：本版下线了 11 套旧主题。若你依赖其中某套，请先把 `user/themes/` 里的对应目录留着，在设置页手动导入。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
- 如遇问题请附上 `user/config.toml`（可先脱敏）与复现步骤反馈。
