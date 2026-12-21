逸输入法 (YiIME) Windows 便携版 (Portable)
=========================================

1. 主程序入口：直接双击根目录的 YiIME.exe
   - 提供统一图形控制中心，可实时查看 TSF 与服务状态
   - 一键完成：启用并注册输入法（自动提权）、打开设置 (YiIMEConfig.exe)、启动/重启服务 (YiIMEServer.exe)、停用并卸载
   - 命令行直达：YiIME.exe --register | --unregister | --start | --stop | --hook | --settings

2. 目录结构：
   - YiIME.exe        主控程序入口
   - bin\            运行时组件（YiIMEServer.exe、YiIMEConfig.exe、yiime_tsf.dll）
   - data\           静态只读基础数据（generated\ 与 assets\）
   - user\           用户配置与定制目录（config.toml、schemes\、dicts\、reverse\、fonts\、themes\）
   - logs\           运行日志

3. 版本选择与外观/方案定制：
   - 精简版（portable-lite.zip，约 33 MB）：不含离线整句语言模型与大通用词库，轻量低占用、解压秒用，适合形码方案（逸码、易码、奕码、五笔等编码定长方案）；如需拼音大词库、部件反查或语言模型，可随时在「设置」中按需远程勾选下载。
   - 全量版（portable.zip，约 111 MB）：完整内置含章·章句离线三元语言模型、通用大词库与部件反查库，开箱即享离线整句组句与上下文重排，适合拼音类方案（全拼、九套双拼、简拼与混合输入）。
   - 首次启动的具体主题、布局和模型状态见文末生成的配置小结
   - 输入方案（形码、双拼、辅码）统一放 user\schemes\，用户词库放 user\dicts\，主题放 user\themes\
   - 默认快捷键 Ctrl + Shift + L 可显隐悬浮状态条（可在设置中自定义）；悬浮状态条首格直显「逸 / 当前方案短标 ↔ EN」，右键可快速切换常用方案
   - 系统任务栏方案短标与通知区「逸」字主控图标均默认关闭（零额外句柄/内存/CPU 开销），可在「设置 → 语言与输入」按需开启
   - 轻量便携版如需扩展词库或远程方案，可从官方仓库 https://github.com/Peng52050/YiIME 的 Releases 与 assets/catalog 获取
   - 正式版 v1.1.1 配套全量主题包 YiIME-themes-pack.zip（148 套外部主题，22.0/22.5pt 极限紧凑排版 + A+B 高对比配色调优）
   - v1.1.1 核心改进：修复 Windows 桌面新建文件/文件夹重命名无法输入中文（补齐 WorkerW 桌面壳豁免、按键焦点自愈与短暂 Edit 锚点回退）；解耦形码方案下拉与顶部「内置」筛选并保护当前已选主方案；「词库中心」全面重构与系统词库设置全量归口（迁入候选旁释义/自动调频排序/中文下英文候选、移除页内外部跳转、修复 general/component-reverse 状态与开关、升级「导入本地释义表」文件选择器与 UTF-8 Tab 格式范例、新增 14 个方案 B 仓库直链 `.yiz` 资产）；优化 `YiIMEServer` 1–2 码直出辅码首键快轨、消除辅码方案日志刷屏并按需懒加载统计与英文词库

解压到新目录即可直接使用：点击「启用并注册输入法」会自动清除旧路径或同路径的既有 TSF 注册信息与状态栏图标，并全新注册当前目录。不要覆盖正在运行的旧版；确认新版正常后再迁移 user 目录。
SHA-256 核对文件完整性，不能代替代码签名或实机验收。

4. 引用说明与致谢：
   - 逸输入法（YiIME）基于青简输入法（https://gitee.com/qingjian-team/qingjian）开发与优化，谨向青简输入法团队致以诚挚感谢。
   - 部分排版基线、双拼/展开体验与模型/词包规范参考并致谢知意输入法（https://github.com/dd1000001000/zhiyi_ime，净室 Rust 实现，未拷贝 GPL-3.0-only 源码）。
