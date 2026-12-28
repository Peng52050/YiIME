# 逸输入法（YiIME）Windows 便携版使用说明（v1.5.1）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.5.1` 更新要点。

---

## 〇、版本选择与下载

`v1.5.1` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.5.1-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.5.1-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.5.1 发布标题规范**：`逸输入法 YiIME v1.5.1（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.5.1 核心更新要点

- **内置与外部主题库全面精修（`v2.3.0`）**（Windows / 全平台）：9 套核心内置主题升级为 `135°` 三色标渐变高亮胶囊与贴身三层光效、移除竖条 `hl_indicator` 碰撞节点与外层投影；配套外部 148 套主题同步升级至 `v2.3.0`。
- **纯像素半透明候选面板与全局调节滑块（`v2.4.0` / `panel_opacity`）**（Windows / 全平台）：新增 `[general] panel_opacity`（`0` 跟随皮肤默认，`40%–100%` 纯像素 Alpha 覆盖无材质面板底色），覆盖候选窗、状态条、符号面板与设置页预览；外观页新增「面板不透明度」滑块与「跟随当前皮肤」复位按钮。
- **大文件拆分治理**（全平台）：拆分超 800 行的 `crates/yiime-core/src/engine/code_keys.rs` 与 `apps/windows/tsf/src/com/composition/shared.rs`，全部源码单文件回归 800 行以内。
- **Wave BW 核心能力净室吸收**（全平台）：新增 `[wave_bw]` 统一配置节与 `wave_bw` 核心模块，落地长句首屏防拥挤排版、上文推荐三开关独立与第 1/2 推荐位次、全拼漏键/多键纠错独立开关与大写开头英文词置顶、主题加载期 `min_version` 校验、`blocked-words.tsv` 英文整词精确拦截、句中词光标状态机、辅助码纯文本直导、`direct_aux_first` 排序开关、18 组高频错音容错与正音提示、V 模式 `^`/`%`/`￥` 金额大写、数字后量词提权，以及默认关闭的 `yiime-cli --mcp` stdio JSON-RPC 服务（密码态严格拒写）。
- **Weasel 风格鼠标位置中/英切换图标弹窗**（Windows）：新增跟随鼠标位置的轻量中/英切换图标弹窗（`ico/cn.ico` / `ico/en.ico` 编译期内嵌的 8-bit RGBA PNG），切换中英文时即时给出就近视觉反馈。
- **悬浮状态条首格 `mode_icon` 三选一**（Windows）：悬浮状态条首格支持「文字（默认）/ 随主题着色 / 原始图标」三选一（`off` 文字、`tint` Alpha 蒙版随主题着色、`original` 原始翠绿图标）。
- **设置页 Wave BW 卡片与工具增强**（全平台）：新增 `Wave BW` 特性卡片、屏蔽词统一表格管理、独立英文字体输入框与字重步进器，以及纯文本辅码直导预览按钮；7 份语言文件对齐至 `1,907` 条。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.5.1`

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

- 升级时请解压到新目录再启用注册，不要直接覆盖正在运行的旧版；确认新版正常后迁移 `user/` 目录即可。
- 可使用随包的 `SHA256SUMS` 校验文件完整性；如启用在线更新检查，客户端会自动验证 `releases.json` 与伴生 Ed25519 签名 `releases.json.sig`。
- 默认关闭运行日志（`log_level = "off"`），如需排查问题可在设置中临时开启。
