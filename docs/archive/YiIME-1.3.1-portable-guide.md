# 逸输入法（YiIME）Windows 便携版使用说明（v1.3.1）

本说明面向 **Windows 便携版（Portable）**，涵盖自包含目录结构、两种启动模式、核心交互、自定义方案、五级候选优先序、全静态二进制零轮询部署、分层备份还原与 `v1.3.1` 更新要点。

---

## 〇、版本选择与下载

`v1.3.1` 提供两档免安装便携包，按输入方案选择即可：

| 包名 | 推荐给 | 内置内容说明 |
| :--- | :--- | :--- |
| `YiIME-1.3.1-windows-x86_64-portable-lite.zip`（精简版） | **形码方案用户**（逸码 / 五笔 / 小鹤音形等） | 核心引擎 + 纯单字读音底座 `dict-chars.yi` + 内置形码方案，不含 30 万基础词组包、静态三元模型与通用大词库 |
| `YiIME-1.3.1-windows-x86_64-portable.zip`（全量版） | **拼音类方案用户**（全拼 / 九套双拼 / 简拼 / 混输） | 在精简版基础上内置 `dicts/base-phrases.yi`、`zhangju-full.yim`、`general.yi`、`component.yirev` 与多语种释义表 |

> **v1.3.1 发布标题规范**：`逸输入法 YiIME v1.3.1（Windows 便携版）`。最终文件体积与 SHA-256 以 GitHub Release 随附的 `SHA256SUMS` 为准。

---

## 一、v1.3.1 核心更新要点

- **原生「主题自定义（Theme Studio）」（Wave BJ：`WBJ.1`–`WBJ.8`）**（Windows / 全平台）：在「外观」页内建纯 Rust 零 WebView 主题自定义编辑器，无需修改 JSON 文件即可完整定义并实时预览主题全量参数。
  - **双向全定义投影与无损补丁（`WBJ.1`）**（全平台）：新增 `crates/yiime-render/src/theme/studio/`（`model` / `patcher` / `contrast` / `export`），非破坏式探针 100% 保留未知自定义 `components` 节点，纯改色原位字节区间补丁完整保留 JSONC 注释与排版；提供 129 点渐变黑白双桌面 WCAG 对比度仪、一键对比度修复与 `surface.a <= 236` 毛玻璃门禁校准。
  - **原生 2D HSV 拾色器与拖拽合批（`WBJ.2`）**（全平台）：`bamboo-slip` 扩展 `DragPhase::{Start, Move, End}` 与 `on_drag_2d`，新增纯 CPU `ColorSwatchPicker`（棋盘格色块、2D 饱和度-明度画布、色相条与 Alpha 渐变条）。
  - **真引擎多态预览与六维全定义编辑（`WBJ.3`–`WBJ.7`）**（设置页）：直接调用 `yiime-render` 实时光栅化「竖排/横排/单行条候选窗｜悬浮状态条｜符号面板｜软键盘」四视图预览，配备山景/纯白/纯黑三底板、浅深双态同屏、原版对照、5 组样例、1–5 候选点选与全角色校样条；支持 32+ 通道 6+1 分组双态调色（含自定义 `@var` 增删与 `accent` 填充两端）、120 步拖拽合批 Undo/Redo、材质与字体描边辉光、窗口/高亮胶囊/`hl_indicator` 指示条几何、配套子窗口参数、JSONC 源码直编行列校验、内置主题沙盒覆写/派生另存及 `.json`/`.zip` 导出与批量导入；同步 7 语种语言包。
- **版本升级**：`Cargo.toml`、`Cargo.lock` 与全工作区统一递增为 `1.3.1`（保留第三方 `self_cell 1.3.0`）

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
