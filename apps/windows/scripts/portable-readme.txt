逸输入法 (YiIME) Windows 便携版 (Portable)
=========================================

1. 主程序入口：直接双击根目录的 YiIME.exe
   - 提供统一图形控制中心，可实时查看 TSF 与服务状态
   - 一键完成：启用并注册输入法（写入当前用户 HKCU 注册项，必要时自动提权）、打开设置 (YiIMEConfig.exe)、启动/重启服务 (YiIMEServer.exe)、停用并卸载
   - 命令行直达：YiIME.exe --register | --unregister | --start | --stop | --hook | --settings

2. 目录结构：
   - YiIME.exe         主控程序入口
   - VERSION           当前版本号
   - SHA256SUMS        随包文件 SHA-256 校验清单（正式版附 SHA256SUMS.sig）
   - README-PORTABLE.txt 本说明文件
   - licenses\         开源许可与数据署名
   - bin\              运行时组件（YiIMEServer.exe、YiIMEConfig.exe、yiime_tsf.dll、yiime_tsf_x86.dll）
   - data\             静态只读基础数据（generated\、assets\；全量版含 reverse\component.yirev）
   - user\             用户配置与定制目录（config.toml、schemes\、dicts\、models\、reverse\、fonts\、themes\）
   - logs\             运行日志（默认关闭；首次开启并写入日志时自动创建）

3. 版本选择与方案/外观定制：
   - 精简版（portable-lite.zip）：仅随包纯单字读音底座（dict-chars.yi）与内置方案，不含 30 万基础词组包、离线整句语言模型与通用大词库，轻量低占用，适合形码方案（逸码、易码、奕码、五笔等）。如需扩展词库或语言模型，可在「设置」中按需下载。
   - 全量版（portable.zip）：内置纯单字底座 + 基础词组包（base-phrases.yi）+ 离线三元语言模型、通用大词库与部件反查库，开箱即享离线整句组句，适合拼音类方案（全拼、九套双拼、简拼与混合输入）。
   - 首次启动的具体主题、布局和模型状态见文末生成的配置小结。
   - 扩展词库与语言模型由官方仓库 https://github.com/Peng52050/YiIME 的已验签目录（assets/catalog）托管；输入方案与主题当前支持本地导入，分别放入 user\schemes\ 与 user\themes\。
   - 默认快捷键 Ctrl + Shift + L 可显隐悬浮状态条（可在设置中自定义）；系统任务栏方案短标与通知区「逸」字主控图标默认关闭，可在设置中按需开启。
   - 各版本详细更新记录见 GitHub Releases 与仓库 CHANGELOG.md：https://github.com/Peng52050/YiIME/releases

4. 升级与校验：
   - 解压到新目录即可直接使用：点击「启用并注册输入法」会自动清除旧路径或同路径的既有 TSF 注册信息与状态栏图标，并全新注册当前目录。
   - 不要覆盖正在运行的旧版；确认新版正常后再迁入 user\ 目录。
   - 可使用 PowerShell Get-FileHash 或 sha256sum -c SHA256SUMS 核对文件完整性；SHA-256 用于核对完整性，不能代替代码签名。

5. 引用说明与致谢：
   - 逸输入法（YiIME）基于青简输入法（https://gitee.com/qingjian-team/qingjian）开发与优化，谨向青简输入法团队致以诚挚感谢。
   - 部分排版基线、双拼/展开体验与模型/词包规范参考并致谢知意输入法（https://github.com/dd1000001000/zhiyi_ime，净室 Rust 实现，未拷贝 GPL-3.0-only 源码）。
