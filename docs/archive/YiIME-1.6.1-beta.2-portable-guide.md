# 逸输入法（YiIME）Windows 便携版使用说明（v1.6.1-beta.2）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、飞羽母版图标与印章、主题换代与 `v1.6.1-beta.2` 内测版更新要点。

> 本版为 **内测版（Pre-release）**：功能改动较大，建议先在独立目录试用，确认后再迁移 `user/` 目录。

---

## 〇、版本选择与下载

`v1.6.1-beta.2` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.6.1-beta.2-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（奕码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.6.1-beta.2-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **发布标题规范**：`逸输入法 YiIME v1.6.1-beta.2（Windows 便携版）`。该标签为 **Pre-release**，不会占用「Latest」正式版标记（`v1.6.0` 仍是正式版）。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.6.1-beta.2 核心更新要点

- **四项口径拍板与 `Wave CK` 本机闭环优化**（Windows / 全平台）：确立唯一权威排序 `CustomPhrase(n>0，n 升序) ≥ T1 全局简码 ≥ T2 方案单字简码 ≥ 30 分钟 TtlPin` 且切换方案清空 `ttl_pins`；`input_graph_decoder` 默认 `true` 对齐 7 份语言文件；`yiime-jade` 统一为内置 `"薄荷 · 清凉薄荷"`（`#ecf4f1eb`）；统一纯「飞羽」矢量母版派生 9 份跨端 SVG 与 3 份多尺寸 `.ico`（16–256px），并接入 `ico/yi.ico` 20pt 朱文印章（`MotifKind` 覆盖全部 12 套非高对比中国风主题）。
- **安全、稳定性、快捷键与效率收口**（Windows / 全平台）：修复 `ReloadBinariesV2` 漏重载与 `shortcode_stamp` 守卫、TSF 组句断连 >250ms 退出组句透传、默认开启 `require_signed_models = true`、远程索引保存 `.sig` 旁路并启动复验、Rime 树空编译清旧 `lexicon.yi` 并改 `sync_all` 原子写入、热重载先校验成功再提交时间戳、快捷键双层校验与 TSF `parse_translate_combos`/`set_page_size` 还原，以及 GDI 二分 `truncate`、`UTF16_SCRATCH`、查询预算早退、简码零分配快路径、符号 `BTreeMap::range`、`DirectFile` 同卷 `rename` 快路径、预览缓存 24 MiB 字节预算等性能优化。
- **界面与对比度修复**（全平台）：修复 Fluent + `System` 双主题浏览器、隐藏空转 `trellis_aux_lock`、`color_tweaks.rs` 按主题覆盖缓存、消除 `compact_box` 双重缩放、压暗 `cinnabar`/`orchid` 深色高亮前景色通过 `wcag_and_density` 6/6、清理 4 个死主题 ID、切换「外观 → 主题工坊」Tab 4 一步直开。
- **代码拆分与门禁清理**（全平台）：将设置页、Windows 服务/TSF、核心引擎与渲染层的多个大模块拆分为独立子模块，刷新行数棘轮基线，保持四道静态门禁与重复依赖棘轮全绿。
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
