---
title: Windows 便携版
order: 3
description: 免安装便携版的使用：解压即用、目录结构、自动进入便携模式、数据自包含、升级与迁移，以及和安装版的区别。
---

Windows 便携版（Portable）把程序、数据、配置全部放在同一个文件夹里，解压即用，不写系统程序目录、不写其他用户数据；启用 TSF 输入法时会写入当前用户的 HKCU 注册项（必要时提示提权）。适合不想安装、想放在 U 盘或独立目录管理的场景。

## 开始使用

1. 从 [GitHub Releases](https://github.com/Peng52050/YiIME/releases/latest) 下载便携包 zip，解压到一个固定目录（例如 `D:\YiIME`）。
   - **精简版（`*-portable-lite.zip`）**：体积轻巧、不含离线语言模型与大通用词库，**适合形码方案**（逸码、易码、奕码、五笔等）；后续可在设置中点击「下载」自动从 `YiIME 主源 → 知意输入法` 级联拉取并热挂载。
   - **全量版（`*-portable.zip`）**：随包内置离线语言模型（含章·章句）、通用大词库与部件反查库 `data/reverse/component.yirev`，**适合拼音类方案**（全拼、九套双拼、简拼整句输入），解压即享完整整句体验。
2. 双击 `YiIME.exe` 打开主控中心；点击「启用并注册输入法」会自动清除旧路径注册信息并全新注册当前目录。
3. 按 `Win + Space` 切到「逸输入法」，即可打字。

不需要旧版的 `portable` 空标记文件：程序检测到同级或父级有 `user/` 目录即自动进入便携模式；也可用环境变量 `YIIME_PORTABLE` 指定根目录（仍兼容旧标记文件）。

> 下载后请核对官网 Release 附带的 `SHA256SUMS`（正式版另附 Ed25519 验签文件 `SHA256SUMS.sig`）。切勿将可写的 `user\` 或下载目录整目录加入杀毒软件白名单；若个别安全软件对未商业签名的二进制误报，建议按文件核对哈希后向厂商提交误报申诉。

## 目录结构

```text
YiIME/
├── YiIME.exe             主控中心（图形面板，也可用 --register / --settings 等命令行参数）
├── VERSION               当前版本号
├── SHA256SUMS            随包组件校验清单（正式版附 SHA256SUMS.sig）
├── README-PORTABLE.txt   随包便携说明
├── licenses/             开源许可与数据署名
├── bin/                  程序与组件（YiIMEServer.exe / YiIMEConfig.exe / yiime_tsf.dll / yiime_tsf_x86.dll）
├── data/                 随包只读数据（generated/、assets/ 与全量版的 reverse/component.yirev）
├── user/                 你的个人数据与配置（schemes/、dicts/、models/、reverse/、fonts/、themes/）
└── logs/                 运行日志（默认关闭；首次开启写日志时自动创建）
```

配置与学习数据落在 `user\`，日志落在 `logs\`，都不写到 `%APPDATA%` 或 `%LOCALAPPDATA%`。随包的 `data\` 保持只读。

## 升级与迁移

- **升级**：下载新版便携包，解压到新目录并通过 `YiIME.exe` 全新注册，确认正常后再迁入 `user\` 目录（不要直接覆盖正在运行的旧版）。
- **换电脑 / 备份**：把整个 `user\` 目录复制到新电脑的同名便携目录下即可；`user\.env` 里是 AI 服务密钥，复制时注意保管。
- **校验**：`SHA256SUMS` 列出随包组件的 SHA-256 校验值，可用系统工具 `sha256sum -c SHA256SUMS` 或 PowerShell `Get-FileHash` 核对（正式版另附 `SHA256SUMS.sig` 可验签）。

## 和安装版的区别

| 方面 | 便携版 | 安装版 |
|---|---|---|
| 安装 | 解压即用（启用注册写 HKCU，必要时提权） | 安装包，需管理员权限 |
| 数据位置 | 程序目录下的 `user\` | `%APPDATA%\Yima` 与 `%LOCALAPPDATA%\Yima` |
| 开机自启 | 默认不设，可在控制中心或「启动」文件夹按需开启 | 安装时写入启动项 |
| 注册表 | 写当前用户 HKCU TSF/COM 注册项（不写用户数据区） | 注册机器级 COM 组件与 TSF 文本服务 |
| 换电脑 | 复制整个目录 | 需重新安装并导入设置 |

功能上两者一致；便携版的自定义方案、外部方案目录挂载等用法见[自定义方案](../advanced/custom-schemes.md)。遇到候选窗不显示、打字没反应等问题，先看[常见问题](../help/faq.md)。
