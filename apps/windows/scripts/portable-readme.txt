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
   - 精简版（portable-lite.zip，约 28 MB）：仅随包纯单字读音底座（dict-chars.yi，约 0.8 MB）与内置方案，不含 30 万基础词组包、离线整句语言模型与大通用词库，轻量低占用、解压秒用，适合形码方案（逸码、易码、奕码、五笔等编码定长方案）；如需基础词组包、通用大词库、部件反查或语言模型，可随时在「设置」中按需远程勾选下载。
   - 全量版（portable.zip，约 111 MB）：完整内置纯单字底座 + 基础词组包（base-phrases.yi，关闭即 0 KB 映射）+ 含章·章句离线三元语言模型、通用大词库与部件反查库，开箱即享离线整句组句，适合拼音类方案（全拼、九套双拼、简拼与混合输入）。
   - 首次启动的具体主题、布局和模型状态见文末生成的配置小结
   - 输入方案（形码、双拼、辅码）统一放 user\schemes\，用户词库放 user\dicts\，主题放 user\themes\
   - 默认快捷键 Ctrl + Shift + L 可显隐悬浮状态条（可在设置中自定义）；悬浮状态条首格直显「逸 / 当前方案短标 ↔ EN」，右键可快速切换常用方案
   - 系统任务栏方案短标与通知区「逸」字主控图标均默认关闭（零额外句柄/内存/CPU 开销），可在「设置 → 语言与输入」按需开启
   - 轻量便携版如需扩展词库或远程方案，可从官方仓库 https://github.com/Peng52050/YiIME 的 Releases 与 assets/catalog 获取
   - 正式版 v1.2.6 配套全量主题包 YiIME-themes-pack.zip（148 套外部主题，180° 纵深微渐变高亮胶囊 + 1pt 锐利轮廓 + WCAG AA 双色标全量达标）
   - v1.2.6 核心改进：落地 Wave AX（6 级表驱动 CompiledKeymap 与冲突避让记录、单轴互斥、显式音形混输快捷键轮切、SchemeOverlay 全参数跟随；64 B VisibleStateSnapshot 内嵌吃键位图与 KeyResult 0ms 同步 updated_input；纯形反查挂起 30 键额外符号并新增 pinyin_scheme 下拉选双拼；双拼+形码混输禁前缀顶字并自动降级 Direct 辅码；5 槽分层词库与单字底座/英文资源热替换接口；消除切方案同步读盘与 3s 二次重载；代际 lexicon-<hash16>.yi + active.manifest.json 避开 Windows mmap 锁死并落盘 scheme-health.json；统一 Release 标题命名与双通道 Ed25519 验签更新索引）
   - v1.2.5 核心改进：根治知意三档/含章通变 DirectFile ZIP 递归加锁安装必败 bug；统一 apply_engine_settings 与 effective_aux_code_key；状态条切中英未组字首键 250ms 节流同步；补齐 PauseLearning/ReloadLearning IPC 与防覆盖；远程清单防回退、日志脱敏、上游模型署名修正与 CI 门禁加固；补齐整句前缀切分上屏、形码整句 span 缓存与微模型重排、MeasureCache、plugin.toml 导入入口、msime_cloud 协议层、TSF 60s 空闲管道休眠及评测/基线脚本
   - v1.2.4 核心改进：148 套外置主题与 15 套内置主题高亮视觉及 OKLCH 对比度同步升级（默认「知意」强调蓝对比度提升至 5.54/5.07；全量 148 套外置主题双色标 >= 4.55:1、轮廓 >= 3.80:1）；bamboo-slip 与 HUD 增加边框避让防止双层重影；2026-12-22 / 12-23 全仓审计汇总为第 41 章（Wave AT–AW）
   - v1.2.3 核心改进：词库五级优先级全链路闭环（independent_main_dict 仅屏蔽 general.yi 并对齐文案；extra_dictionaries 按 DictTier 升序加载去重；phrase_order 无方案命中时也区分 General ≥ Domain 并保留 GB2312 单字保底；apply_ttl_pin 后置保护短期锁定；ranking 与 Viterbi/Lattice 全链路接通 DictTier 并激活 DOMAIN_EXTRA_PENALTY = -1.2）；智能模型与全自动 Workflow 核对整改（消除 sync-zhiyi-assets 冲突、修正 scripts/deps.lock.json 路径、assets.yml 自动补签 .sig、补齐 SHA256SUMS 与 N-1 回滚窗口、支持日期版本号解析及 7 模型单测对齐）
   - v1.2.2 核心改进：接入水杉 chinese-ime-lm 0.2.1 纯 Rust 零 unsafe 后端并一并上架微擎 4M（4.28 MB，常驻免休眠）与微擎 25M（24.30 MB，整句命中 92.9% 零误改）；重构 DictTier 五级词库优先级（Scheme ≥ Personal ≥ Base ≥ General ≥ Domain），修复下载分类词库误标 ◈ 与倒挂问题；补齐 .release-meta 更新检测（兼容统一 assets-models-v1 Tag 与静态模型）及三级目录删除闭环；合并词库中心「核心系统词库」设置区与模型页四档阶梯导览并增强卡片状态/版本/源仓徽标；新增 sync_models.py 与 sync-models.yml 全自动同步 HuggingFace / qingjian-models / zhiyi_ime 三源模型
   - v1.2.1 核心改进：下载镜像池将实测最稳的 gh-proxy.com 置为加速第 1 顺位，RemoteIndex（index.json）接入并发镜像竞速，ModelScope 镜像命名空间统一对齐 Peng52050/YiIME；智能模型统一三级发现路径（user/models > downloads/models > data/models），移除虚标 ONNX 变体与 HTML 网页 external_urls，模型页顶栏去外跳化；方案简码 Top 与 Boost 双档统一严守「全局简码 > 方案简码〔单字+单字带符号〕 > 同编码 GB2312 简体单字 > 方案简码〔词组〕」，形码仅精确码进 T3 并支持单行一码多词（如 jm 简 简码）解析；修复辅码态（如 aeiuvo）输入非白名单字母（如 m）后吞掉后续元音（jianma→jianm）的缺陷及 TSF 预检失配丢键问题；顶功小集合（如 weruio;）支持自动扣除重叠键互补大集合并全模式展示校验提示；扩展完整 30+ 键形码键盘支持（覆盖 ; ' , . / - = \ ` 等符号键，组句态编码键优先于翻页键）；自定义方案词库独立为 SchemeDict，不再显示个人词库来源标记 ◈
   - v1.2.0 核心改进：dict.yi 拆分为 dict-chars.yi（0.80 MiB 单字底座）与 base-phrases.yi（13.36 MiB 按需 30 万词包，关闭即 0 KB 映射），精简版便携包仅随包 dict-chars.yi，词库页置顶「基础词组包」并附拼音未装提示；新增「方案简码排序位置」三档（置前 / 加权 / 默认，兼容旧 bool 配置）；落地 FLAG_BOUNDS_VALIDATED + O(1) 快挂、256 KB 可回收预取线程、启动去重加载、QLinearCpu 量化后按严格 4 KB 内嵌页释放原始权重 mmap 页、空闲全量释放画布与隐藏面板渲染器、HeapCompact + 软性工作集修剪、关闭整句时卸载静态三元模型、EVENT_OBJECT_LOCATIONCHANGE 全屏事件钩子与冷启字体精简；默认 learning_language = "off"；新增整句/多字同字长分桶重排、30 分钟 TTL 同串置顶与 200 样本影子质量闸统计；补齐 OneDrive 云占位属性真实检测、「引用与致谢」默认折叠与水杉生态 4 仓直达链接，清零 YiIMEServer 与 YiIMEConfig 全部编译告警

解压到新目录即可直接使用：点击「启用并注册输入法」会自动清除旧路径或同路径的既有 TSF 注册信息与状态栏图标，并全新注册当前目录。不要覆盖正在运行的旧版；确认新版正常后再迁移 user 目录。
SHA-256 核对文件完整性，不能代替代码签名或实机验收。

4. 引用说明与致谢：
   - 逸输入法（YiIME）基于青简输入法（https://gitee.com/qingjian-team/qingjian）开发与优化，谨向青简输入法团队致以诚挚感谢。
   - 部分排版基线、双拼/展开体验与模型/词包规范参考并致谢知意输入法（https://github.com/dd1000001000/zhiyi_ime，净室 Rust 实现，未拷贝 GPL-3.0-only 源码）。
