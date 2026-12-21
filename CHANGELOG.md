# 更新日志

这里只留最近发布的正式版基准（`1.0.1`），更早的版本每版一个文件，在 [docs/changelog/](docs/changelog/)（含已归档的 `0.2.6`–`0.2.12`）。
发版时 CI 从这里取该版本的说明写进 GitHub Release，并汇总成官网下载页用的 `releases.json`（`tools/release/releases_json.py`）。

一个版本一节，标题写「版本 · 日期 · 渠道」（渠道是更新渠道：定期发的版本标 stable，中间放给测试者的版本标 alpha / beta / rc、版本号带同名预发布后缀），
正文一层列表、一条一行、面向用户的措辞。官网下载页按下面的写法分块，写法细则见 [docs/notes/release.md](docs/notes/release.md)「更新日志的写法」：

- 开头加粗 `**标题**：正文` 是重点；整条加粗、以「已知问题」开头的是已知问题
- 只属于一个平台的加 `Windows：` `macOS：` `Linux：` `Android：` 前缀；涉及几个平台的不加前缀，句末括号注明
- 修复合成一条 `修：A；B；C`；最后一条是 `本版社区贡献：@login（贡献内容）、…`
- 可选的「网盘：[名称](链接)」一行放 GitHub 下载不方便时的网盘地址，官网单独显示成按钮，不算更新条目

`python3 tools/release/releases_json.py --check` 按这些写法检查全部版本。

## 1.1.0 · 2026-12-21 · stable

- **修复 `yiime-settings` 测试基线与资源路径一致性**（Windows / 全平台）：修复 `apps/settings` 4 处过期测试夹具（10 条编译错误）；统一便携模式下 `UserDirs::downloads()` 与缺失资产检测路径（消除下载进 `data/` 后仍误报缺失）；修复构字部件反查库 `component.yirev` 独立识别、开关（`dictionaries.component_reverse`）与受管下载安全删除，以及章句静态模型 `.yim` 发现、后缀优先顺序（兼容 `lite` 不误载 `full`）、嵌套删除与卡片开关同步
- **模型仓库入口与就地管控升级**（Windows / 全平台）：「语言模型」页新增独立的「知意模型仓库」（`dd1000001000/zhiyi_models`）与「知意魔搭离线包」直达入口，解除静态模型 `Engine::StaticLm` 卡片开关限制；「候选与交互 → 译文」支持清单内词表原地「下载」并在无条目时显式提示（不再静默或误跳）；「可下载词库」页为 `component-reverse` 与 `general`（复用 `independent_main_dict`）就地挂载开关
- **系统词库自动调频排序开关与「全局个人词库」更名**（全平台）：新增 `[general] auto_frequency`（默认 `true`，位于「候选与交互 → 候选排序」），关闭后 `MutedLearner` 跳过历史词频/选词读写，保留手动造词、删词、个人词库与手动置顶；「导入全局拼音词库」更名为「导入全局个人词库」并同步繁简文案
- **横排 `←/→` 选字、`Tab`/横排 `↓` 展开矩阵与来源标记修复**（Windows / 全平台）：解耦横排单行 `←/→` 与展开开关（`→` 至末尾自动选候选、`←` 先退候选再移拼音光标）；竖排 `↓` 保持逐项选词，横竖排 `Tab` 同构展开（展开态下 `Tab`/`Shift+Tab` 逐项移动、第一行按 `↑` 收起回单行）；`BASE_CELL_EMS` 校准为 `3.6` 确保「实 (shi)」占 1 格；横排候选格将 `comment`/`superscript`/`subscript` 来源标记镜像至独立 `code` 槽，修复非高亮项来源标记不可见
- **设置全链路异步化与来源标记单一真源修复（Wave AH）**（Windows / 全平台）：新增非阻塞 `send_reload_binaries_async()`，将 `deploy_all_binaries()`、`save_and_deploy_scheme_dicts()`、外部主题/词库扫描与耗时子进程动作迁入后台线程（`mpsc` + `Waker`），根治设置窗口「逸输入法 (未响应)」；新增 `Row.marker: Option<RowMarker>` 单一真源由 `yiime-render` 公共层围绕正文一次性绘制全部 5 锚点，彻底消除横竖排双钻石图标与多余字面量 `^`/`_`
- **横竖排同构多行展开、智能模型与译文原地下载（Wave AI）**（Windows / 全平台）：`frame.columns > 0` 统一路由至横排多行网格模板；新增 `[general] vertical_grid`（便携版默认开启）——竖排光标在末尾按 `→` 与 `Tab` 展开（未展开 `←` 保留改拼音光标，展开后首格 `←` / 第 1 行 `↑` / `Esc` 收起回竖排），并解除横竖排翻页键展开限制；「整句模型 / 本地整句模型」更名为 **「智能模型」**，修复顶栏 `列表更新于 ...` 挤压竖排，按参考图补齐知意（均衡 175 MB / 轻量 43 MB / 高精 204 MB）、含章·通变（42 MB）与含章·章句 5 卡片；「候选与交互 → 显示 → 译文」原地内嵌 `DownloadRow` 进度条、取消与删除（零跳转）
- **词库中心重构、`qingjian-dicts` `.qjz`→`.yi` 双端直转与后台减负（Wave AJ）**（Windows / 全平台）：合并为「词库管理（核心置顶 + 更多分类词库折叠）」与「选配的释义表（德/西/日/越 + 导入本地与标准 UTF-8 Tab 格式范例）」；修正 `general.ym`→`general.yi`；修复 `qjz::unpack_to` 解包自动将旧魔数 `QINGJIAN`/`YIM\0` 归一为 `YIMA\0\0\0\0`，新增 `scripts/sync_qingjian_dicts.py` 与 `.github/workflows/sync-qingjian-dicts.yml` 每周自动流式转换同步；`YiIMEServer` 仅在真实击键 `ClientMessage::Key` 时重置 120s 空闲裁剪计时器，收敛命名管道上限（`PER_PROCESS = 6` / `MAX_TOTAL = 48`）；同步修订 `Todo/YiIME仓库.md` 确保全部下载链接与目录规范一致
- **版本升级**：`Cargo.toml` 与全工作区 34 包统一为 `1.1.0`
- **`.yiz` 压缩分发词库与三层校验**（Windows / 全平台）：新增 `.yiz`（Gzip 压缩 `.yi`，兼容 `.qjz`）；设置页导入过滤器补齐 `.yi` / `.yiz` 并支持同目录 `<file>.sha256` / `SHA256SUMS` 自动校验；`Install::DirectFile` 在完成 SHA-256 校验后自动流式解包 `.yiz` / `.qjz`、校验 CRC32/容器种类、归一 `YIMA` 魔数并原子落盘为 `.yi`；`sync-qingjian-dicts.yml` 补齐 `--latest=false` 防污染 `/releases/latest` 并直接输出 `.yiz`
- **双便携包校验信息**（Windows）：完整版 `YiIME-1.1.0-windows-x86_64-portable.zip`（`111,806,078` B，SHA-256 `5f96a14a7cc69c740f8c3e62da8e3e0bc1adc045a2b7c50097ad47613c518c3b`）；精简版 `YiIME-1.1.0-windows-x86_64-portable-lite.zip`（`33,631,306` B，SHA-256 `c740ed2d03d5b252e3fe6ce6eb64459cccbe33b8a26065e92011fc4d1dd2d72a`）

## 1.0.1 · 2026-12-20 · stable

- **方案简码「单字＋单字带符号」五梯队排序重构**（全平台）：明确并实现同编码五级优先序——`全局简码 ＞ 方案简码〔单字＋单字带符号〕 ＞ 同编码 GB2312 简体单字〔系统/导入/自定义/形码/叹词〕 ＞ 方案简码〔词组〕 ＞ 其余候选`，`啊！`/`啊？` 等单字带符号条目直入 T2 且豁免小字集标点误删；完整消费编码校验避免简拼首字母单字误挡多音节简码词组；同步修复多方案词库同词音下 `reserve` 500 截断与最终最大频次排序不一致（审计 `D2`/`D4`）
- **修**：TSF 首帧隐私级别由 `Incognito` 切回 `Standard` 时误清 Rime 多选标点态导致数字与首选＋空格无法上屏 `〔〕`；`PreeditMode::Embedded` 下 Rime/符号引导候选项剥离与 `+1` 下标错位；设置页导入大体积 `symbols.yaml` 卡顿并补齐多行 YAML 列表解析；标点帧跳过同步前文 IPC 读取；自动造词 YAML 批量合并原子写盘并在失败时保留待重试队列且警告日志脱敏（审计 `L1`）；方案轮切环外改为从首项进入并过滤长按重复键（审计 `S1`/`K2`）；非 Windows 终端默认值与翻译热键冲突单测对齐（审计 `S6`/`K4`）
- **缺失资产「下载」自动级联与仓库链接校准**（Windows / 全平台）：缺失提示主按钮统一为「下载」，拉取中实时显示进度与当前源且隐藏外部链接，仅当 `YiIME 主源`（断点续传指数退避）与知意备选源（自动解压 `.ngram` 转换挂载）均失败时才展开外部直链跳转；移除 404 的旧魔搭镜像回退，更新 `themes/index.json`、`docs/archive/index.json` 与 `README.md` 遗留引用
- **后台资源精简与主题对比度达标**（Windows / 全平台）：`YiIMEServer` 命名管道单实例缓冲由 `64 KB` 收紧至 `8 KB`、符号面板收起即释放渲染缓存、未开外语学习时惰性跳过 `VocabularyBook`；`system-blue`（`#0065d1`）与默认 `zhiyi` 主题高亮胶囊（`highlight.svg`）白字对比度达标 `≥ 4.5:1`，`theme/validate.rs` 新增 WCAG 对比度校验单测，并同步适配 `character_cue` 测试兼容 `WX.2` 胶囊底衬
- **设置快捷导航、冲突校验与一致性基准收尾**（Windows / 全平台）：「输入 → 当前方案」下方新增方案摘要与快捷跳转栏（直达词库 / 快捷键 / 自动组词，复用既有 7 语种词条）；`priority_hint` 同步为五级优先级规则；`Shortcut` 新增 `check_conflicts_with_overlay` 支持传入方案覆盖层 `SchemeOverlay` 校验；新增 `wab4` 千次异步重排/提交/跨窗口焦点切换回放测试（`0.06s` 零错交/漏交/双交/串窗）与 `wab7` 200 词脱敏自动造词定量基准（验证运行期默认 `explicit_only` 零自动造词、`Auto` 同缓冲 200/200、隐私与编辑中断零写入、10% 抽样遗忘撤销 100%）；同步删除已全量并入 `Todo/YiIME-代码优化分析建议.md` 第 29 章（含 29.7 基线数据存档）的临时审计文件
- **双便携包校验信息**（Windows）：完整版 `YiIME-1.0.1-windows-x86_64-portable.zip`（`111,739,393` B，SHA-256 `db251930560803a9c5cb705299843557f86026afa3ac542ed18cf22275482456`）自动收录 `data/reverse/component.yirev`；精简版 `YiIME-1.0.1-windows-x86_64-portable-lite.zip`（`33,564,622` B，SHA-256 `f11c8f3f4d01122197ffdfa25fad87081c908504492658085ec1af7d18553604`）

## 1.0.0 · 2026-12-20 · stable

- **正式版 v1.0.0 基准里程碑**（Windows / 全平台）：完成 Wave L–O 全部可靠性、性能、主题包与设置界面重构，并完成 Wave S、Wave W（`WW.1`–`WW.4`）及 Wave R–V 全部本地可闭环项（`WR.1`–`WR.3`、`WS.1`–`WS.5`、`WT.2`–`WT.3`、`WU.4`、`WV.2`–`WV.3`、`WW.1`–`WW.4`）；14 个核心 crate 累计 **1,060 passed; 0 failed; 6 ignored**（含 `yiime-core` 449/449、`yiime-windows-server` 137 lib + 8 bin、`yiime-windows-tsf` 65/65、`yiime-plugin-host` 4/4、`prepack::` 2/2），`YimaConfig` 零警告通过编译，7 份多语言文件 **1,559 键**严格对齐
- **双便携包版本定位说明**（Windows）：发布两档免安装便携包——**精简版（`yima-1.0.0-windows-x86_64-portable-lite.zip`，约 33 MB）**不含离线整句语言模型与大通用词库，轻量低占用、解压秒用，**适合形码方案**（逸码、易码、奕码、五笔等）；**全量版（`yima-1.0.0-windows-x86_64-portable.zip`，约 111 MB）**完整内置**含章·章句**离线三元语言模型、通用大词库与部件反查库，开箱即享整句组句，**适合拼音类方案**（全拼、九套双拼、简拼与混合输入）
- **候选窗精密 HUD、设置端冷启提速、成对符号居中与零开销「逸」主控（Wave W）**（Windows / 全平台）：候选窗叠加零占位顶部 `1px` 内镜面微光边、高亮左侧 `2px` 能量导轨与 `#69` 展开 `2px` 右侧悬浮滚动条，缓存 `environment_allows_glass()` 并启用 `< 55ms` 连击 `0ms` 直切；设置端按当前语种懒加载字体、启动单次读取解析 `config.toml`、增加 Win11 Mica 回退与外观页每帧限额 3 张的渐进 4 色几何色板；彻底修复成对符号补全光标居中（`（|）`）四路漏口；悬浮状态条默认首格直显「逸 / 方案短标 ↔ EN」，任务栏方案短标（`taskbar_scheme_badge`）与通知区「逸」字主控图标（`tray_icon`）均默认关闭并采用严格懒创建（关闭时 0 句柄 / 0 内存 / 0% CPU）
- **四档运行日志、慢查追踪与知意致谢/上游更新提示（Wave R）**（Windows / 全平台）：`LogLevel` 升级为 `off | error | info | debug`（兼容 `normal` / `verbose` 别名）；`off` 且未设 `RUST_LOG` 时零 `logs/` 目录、零文件、零写线程，`grant_appcontainer_log_access()` 仅在目录已存在时授权；`YimaServer` 新增 `reload::Layer<EnvFilter>` 热切换与 `QueryTrace`（`mix64` 确定性采样），接入 `lookup.rs` 真实扫描计数与 `QueryBudget` 阈值检测；设置「关于」页及 7 语种补齐知意输入法净室致谢卡片（直链 `https://github.com/dd1000001000/zhiyi_ime`），并新增基于 Releases Atom 的上游更新检查、忽略与 Release 跳转（基线 `v1.9.0`）
- **Win10/11 毛玻璃实时自愈、TSF 锚点防抖与三级状态标（Wave S）**（Windows）：候选窗材质切至 `ACCENT_ENABLE_BLURBEHIND`（浅 70% / 深 75% tint），探测透明效果/RDP/高对比度/省电模式并监听 `WM_SETTINGCHANGE` 与 `WM_POWERBROADCAST` 实时自愈；TSF `start_composition` 在首字符写入前采样锁 X、Y 随当前行，IMM 临时文档组句期冻结 X；`[status_bar.badges]` 与 `scheme.toml` `badge` 支持 1–4 字符自定义状态标（`Minimal` / `Combined`），已贯穿悬浮状态条、切换提示气泡与右键快切菜单；矩阵展开调整为 5 行定高、解锁横竖排双模展开并接入高亮行序号与超宽 70/30 中间省略
- **单仓文档、许可证台账与 Catalog 契约清零（Wave V）**（全平台）：新增 `assets/catalog/{dicts,schemes,models,themes}/index.json`（统一 `"format": 1`）、`assets/catalog/README.md`、`THIRD_PARTY_NOTICES.md` 与 `docs-contract.yml`；清理 `README.md`、多语种 `README.*.md`、`docs/user/**`、`builtin.json` 与 `yima.iss` 全部遗留死链（`/download` → `/releases/latest`，旧域 → `https://github.com/Peng52050/YiIME`），62/62 `docs.rs` 帮助锚点全命中；归档 `0.2.6`–`0.2.12` 更新日志至 `docs/changelog/`，统一 `yima.iss` 默认版本号为 `1.0.0`
- **Wave R–V 净室底层模块与主路径加速接线**（全平台）：新增 `QueryScratch` / `PagingPool`、`VersionedPageCache`（64 槽 LRU，**已正式接入 `Engine::query()` 主路径**并补齐 `set_spelling_rules` 失效修复、跳过动态/引导/活跃神经态与截断禁入缓存）、`Engine::topn_short_prefix()` 快轨查询入口、`lookup.rs` 实时 `user_scans` 计数、`TOPN` 8B POD 布局、64B `VisibleStateSnapshot`、`skin_zhiyi.rs`（含 JPEG EXIF 方向解析与 PNG/JPEG 安全校验）、`LanguageQueue`（**已接入设置页 `language.rs` 启停/`↑↓`调序/繁體字形标准 UI** 与任意非默认队列 `ToggleMode` 轮换）、`TypoSuppressions`、`reading_match::keep_shuangpin_for_decoded`（**已接入 `Engine::query()`**，防小鹤 `xm` 串「西安」且保留 `nihc` 逐字选词前缀「你」；首页同音整句限流 ≤ 3）、`.ymq8` 64B 对齐头格式、`next_words.rs`、Stored-Zip 校验与原子解包器、知意本机 `user_*.tsv` / `.gloss` 转换器、`yiime-plugin-host` 沙箱 crate（含 64 条零文本 `HostTakeoverRing` 诊断快照）与 `ProfileStatsStore`
- **15 套内置 + 148 套外部主题包 A+B 配色调优与极限紧凑升级（Wave O）**（Windows / 全平台）：全部 148 套外部主题及非立绘内置主题统一至 `candidate: 22.0 / line_height: 22.5`、`table.row_height: 22.5`、`preedit: 15.0 / 17.0`、`padding: [1, 1, 1, 1]`、同心圆角 `7 / 5`、横排 `gap: 0` + `item.padding: [0, 2, 0, 2]`（零额外胶囊间隙）；修复 `high-contrast-light`（含 `dark`）与 `slate` 负边距溢出并联动 `compact_panel` 缩放下限；16 项自动化审计指标降至 **0 告警**，100% 保留 JSONC 中文注释与个性化字体栈
- **性能进阶与核心可靠性闭环（Wave L–O）**（Windows / 全平台）：`OctagramModel` 新增 8 KB 线程局部无锁精确匹配微缓存；`AgedNgram` 裁剪改为空闲期 `flush()` 延迟执行；`SchemeCatalog` 统一纳入外部 `CustomAux`；修复 TSF 保留键 GUID 碰撞与 `translate_*` 热更新；`ShortcodeTable` 升 `YMSC0002`（兼容 `YMSC0001`）确保五级简码/词库优先级与标点简码；命名管道 `SecurityDescriptor` RAII、256 连接上限、`Arc<Frame>`、`AssemblySpec` 单次解析；设置 UI 精简为 4 分组紧凑布局并隔离子目录 `D:\ProgramData\.Temp\yima-target`
