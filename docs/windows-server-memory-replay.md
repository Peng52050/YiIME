# YiIMEServer 后台资源与内存回放

[后台资源优化方案](#后台资源优化方案) · [字形缓存回放](#字形缓存回放) · [Windows 实机步骤](#windows-实机) · [PowerShell 采样](#采样)

## 后台资源优化方案

基线为 Windows 便携版 v1.1.0 对应的主线快照 [4c03ac6](https://github.com/Peng52050/YiIME/tree/4c03ac6)。本次依据源码和现有回放文档分析，尚无 Windows 实机采样。下文的百分比和延迟均为建议验收门槛，待首轮基线校准。

**先按使用场景定位开销。** 没有输入时，先查 Hook 模式和空转的重排任务。停在候选窗时，先查重复构帧和复制。切换方案后内存偏高时，先查模型加载是否重叠，再看查询快照。主指标用每分钟 CPU 时间、私有提交和首键延迟。仅凭任务管理器中的工作集无法判断是否泄漏。

### 1. 先选对排查路径

| 现象 | 首先采集 | 如何判断 |
|---|---|---|
| 输入框聚焦、无组句，CPU 仍有周期峰值 | 分开跑 TSF 与 Hook，按线程统计定时器、管道消息、每次处理耗时 | 仅 Hook 有峰值就查 A。两者相似则查 B、F。将宿主 DLL 的开销单列 |
| 打到一半停手，CPU 或分配量上升 | 每秒 Poll、构帧、UI 提交次数和每帧字节数 | UI 提交少但构帧多，先查 C。动画主题另测静态对照 |
| 大词库启用后工作集上涨 | VMMap 的映射文件、私有堆、线程栈及恢复输入时的硬缺页 | 文件页增长且私有提交稳定时，保留映射。堆随候选长度增长时查 D |
| 拼音、形码往返或切换模型时内存冲高 | 同时加载数、取消至退出时间、每次切换后的私有提交 | 旧加载未退出时新任务已经开始，优先查 E |
| 定时同步或点击重新部署时卡顿 | Router 最长占用、文件读取、保存和下一键排队时间 | 区分同步准备、词库替换、学习写回三条路径，查 F |

### 2. 已有机制与优先级

- [消息分派](../apps/windows/server/src/dispatch/message.rs)只在收到 Key 时重置裁剪计时。[Router 定时任务](../apps/windows/server/src/dispatch/rescore/mod.rs)在无组句且距上次活动满 120 秒后执行一次裁剪。配置检查间隔为 3 秒，裁剪后且无待写回、无模型加载时基础等待为 5 秒，更早的任务期限仍可抢先。管道收到消息立即唤醒，首键不必等 5 秒。
- [TSF 定时器开关](../apps/windows/tsf/src/com/service/composing_keys.rs)只在组句、翻译或待定 Shift 时启用。[80 毫秒轮询与每四拍同步](../apps/windows/tsf/src/com/poll/mod.rs)有状态前提。不能据此认定所有空闲应用每秒持续请求 12.5 次。
- [隐藏候选窗](../apps/windows/server/src/ui/candidates/mod.rs)已停动画、释放大画布。[UI 裁剪](../apps/windows/server/src/ui/mod.rs)还会清理绘制缓存。[全屏检测](../apps/windows/server/src/ui/status/fullscreen.rs)在状态条启用时每秒检查一次，关闭时停表。保留同一窗口用 F11 进出全屏的检测能力。

#### A · P1　按需运行 Hook 定时器

[启动分支](../apps/windows/server/src/main.rs)和 [on_hook_timer](../apps/windows/server/src/hook.rs)表明，Hook 线程按 60 毫秒检查绑定。有效绑定下，组句时请求 Poll，非组句时约每 300 毫秒取模式和快捷键。前者的理论定时频率约 16.7 次/秒，实际回调受消息泵影响。

1. 先统计 refresh、SyncMode、HookSync 及超时次数。用前台和焦点事件触发绑定刷新，在每次按键、注入前继续校验目标。保留密码管理器、隐私等级和失焦撤销检查。
2. 组句沿用 60 毫秒。无组句且绑定稳定时先试 300 毫秒，在线程内合并模式与快捷键快照。无有效目标时退至 1 秒兜底，焦点变化或按键立即恢复。事件订阅失败时回退原节拍。
3. 检查 Alt+Tab、锁屏、跨进程切换、长按 Shift 和超时重连。错误窗口收到输入、吞键或重复上屏任一发生，立即撤回此项。TSF 默认路径单独验收。

#### B · P1　空闲时跳过已完成的重排清理

[advance_rescoring](../apps/windows/server/src/dispatch/rescore/mod.rs)在空组句、私密输入或纯形码等分支执行 stop、cancel 和档位判断。[cancel_rescoring](../crates/yiime-core/src/engine/rescoring/mod.rs)会通知已有工作线程并重置神经缓存。非混合模式还可能查询系统电源状态。[档位设置](../crates/yiime-core/src/engine/choice/mod.rs)本身已有相等判断。

- 在重排任务和缓存所属的代次上记录取消状态，进入不可重排状态时取消一次。新请求、前文变化、模型挂载和焦点切换都要更新代次。迟到结果须校验会话、组句和模型代次。进入私密框时立即清理前文与待处理结果。
- 电源档位在电源通知或配置变更时更新，自动档保留低频校验。先测调用次数与耗时，若收益低于噪声则保留原逻辑。
- [管道循环](../apps/windows/server/src/ipc/pipe.rs)已使用绝对期限和阻塞等待。先记录到期任务延误。若连续消息使到期任务饥饿，每处理一批消息后插入一次有时间预算的到期检查，保留按键优先及 10 毫秒防空转保护。不可让空闲早退跳过提示消失、学习保存或模型接入。

#### C · P1　减少候选帧深拷贝

[handle_poll](../apps/windows/server/src/dispatch/message.rs)在聚焦时调用 [frame_pair](../apps/windows/server/src/dispatch/composed/frame.rs)，为 DLL 克隆自绘帧并按协议调整。[reconcile_candidates](../apps/windows/server/src/dispatch/candidates/mod.rs)已有相同帧免重绘判断，但发生在构帧之后。变化时先克隆到 Arc，又将内容克隆给显示接口。

1. 先让内部 CandidateSink、UI 命令与 last_shown 共用一个不可变 Arc。只读渲染端借用，DLL 需要替换预编辑文本或降级协议时才生成独立版本。第一轮保留现有管道报文。
2. 若静止候选仍频繁构帧，按会话缓存上一对帧。组句、候选排序与高亮、页面、译文、主题、提示和协议变化时失效。光标矩形单独触发定位，异步结果先处理再判断复用。
3. Poll 即使命中也要交付一次性点击上屏、光标移动和翻译结果。保留显示代次校验。比较横排展开、竖排、内嵌、盲打和旧 DLL 的逐帧输出与点击目标。

#### D · P2　为查询快照增加字节上限

[页缓存](../crates/yiime-core/src/engine/query/page_cache.rs)按 64 槽淘汰，命中时克隆值。[CachedQuery](../crates/yiime-core/src/engine/query/mod.rs)包含查询结果、快照及纠错备选，长句和短词的堆负载不同。槽数不能直接换算成内存。

- 采集每项分配容量、命中率和淘汰原因，共享对象只计一次。先看实际分布，再试 2、4、8 MiB 三档容器预算。保留 64 槽上限，超预算按最近最少使用顺序淘汰。单项过大时照常返回，跳过缓存。
- 保留截断结果拒绝入缓存、词频与方案版本失效、繁简转换和 120 秒空闲清理。先测入缓存处的复制，再决定是否共享只读快照。避免每键遍历所有缓存估算大小。
- 以最低且通过延迟门槛的预算为候选。命中率下降超过 2 个百分点或首键变慢时恢复原上限。禁止通过周期性强制清空系统工作集来获得较低的显示值。

#### E · P2　限制模型切换期间的并发峰值

[方案联动与卸载](../apps/windows/server/src/dispatch/rescore/mod.rs)已对纯形码跳过加载、卸掉评分器并释放推理池。[加载线程](../apps/windows/server/src/dispatch/rescore/loader.rs)通过令牌在检查点退出。取消请求与旧线程真正释放资源之间仍可能有时间差。

- 仅在回放确认重叠后引入串行加载队列。最多执行一个加载，排队只保留最近选择。使用配置代次和文件版本校验结果，取消完成由后台通知，输入线程不等待 join。加载期间继续使用基础候选。
- 分开测首次加载、切换峰值及稳定占用。保留用户启用的模型常驻策略。只有内存压力实测明显且恢复成本合格时，再试可选的延迟卸载。验证模型缺失、损坏、取消后重新启用和离线回退。

#### F · P2　将慢文件操作移出按键处理路径

[配置重载](../apps/windows/server/src/dispatch/reload/mod.rs)平时检查 config.toml 时间戳，显式 ReloadBinaries 才执行资源扫描和替换。WebDAV 网络同步已在后台，凭据读取发生在启动线程之前。[学习写回](../apps/windows/server/src/dispatch/mod.rs)按 60 秒调度或由会话事件提前触发，[词频保存](../crates/yiime-learning/src/frequency_learner/learner_impl.rs)已有脏标志。一次调度不等于一次写盘。

- 分别记录凭据读取、快照、解析、应用、保存耗时。重新部署先合并同批请求，后台构造并验证资源，Router 在安全边界原子替换。成功后再记录已应用的时间戳。失败保留旧对象，避免同一失败文件持续重试。
- 将凭据读取放入同一个同步任务，任务启动失败、取消、异常均释放忙标志。学习写回若实测阻塞，按版本快照串行写出，成功后仅确认对应版本，失败保留增量并退避。退出前排空，停电重启后检查词条完整性。
- [管道连接](../apps/windows/server/src/ipc/limit/mod.rs)已有每进程 6 条、全局 48 条限制。先测连接、线程、句柄是否随宿主退出回落。线程栈预留量不能作为私有提交量相加。只有多宿主场景证实线程成本占主导时再评估异步 I/O。

### 3. Windows 验证与上线顺序

**P0 先建基线。** 固定同一台机器、系统版本、电源计划、字号和合成输入语料。精简版纯形码、全量版拼音、全量版加知意模型分别跑。TSF 和 Hook 各自比较，联网同步单独开关。每组新旧版本交错至少 5 轮，测试前恢复同一份用户数据副本。采样脚本见[Windows 内存回放](#采样)。

| 场景 | 操作 | 初始通过标准 |
|---|---|---|
| 纯空闲 | 启动后静置 10 分钟，前台输入框聚焦与切到其他输入法各一轮，比较第 3 至 10 分钟 | Hook 定时回调减少至少 70%，TSF 空闲 CPU 时间无可重复回退。无活动任务时，同一代重复取消次数为 0 |
| 候选停留 | 组合一次，静置 30 秒，再移动高亮、翻页、点选。重复 10 次 | 静态候选稳定后无重复 UI 提交，候选路径分配字节较基线减少至少 20%，点击与上屏逐项一致 |
| 回收和恢复 | 短词、长句、跨 DPI 大窗交替，隐藏后采 30、125、180 秒，重复 5 次 | 最后三轮相同状态下私有提交极差不超过 5 MiB，线程和句柄无单调增长。增长超限用堆分配栈定位 |
| 模型切换 | 拼音与纯形码往返 20 次，包含快速连续切换和文件加载失败 | 新方案至多一个活跃加载，过期结果挂载 0 次，峰值不高于原版，最终候选匹配最后选择 |
| 连续输入与同步 | 每组至少 1,000 次按键，叠加离线、慢盘、重新部署、失焦及正常退出 | 输入到首帧 P95 增量 ≤ 1 ms，P99 增量 ≤ 3 ms。无漏字、重字、调序漂移或已确认学习记录丢失 |

首键恢复另做至少 30 次独立空闲唤醒，比较 P95，建议增量 ≤ 5 ms。用 WPR/WPA 的 CPU、线程切换、文件 I/O 和缺页轨迹追踪来源，进程计数器只作趋势。按键、Router 入队与出队、首帧提交、上屏完成使用同一单调时钟打点，屏幕实际呈现另测。只记录计数、时间、字节和匿名代次，不采集输入文本、窗口标题或凭据。比较每轮中位数及波动范围，接近零的 CPU 基线报告绝对毫秒数。

**发布顺序**为 P0 基线 → A/B 各自验证 → C 共享帧 → 根据归因挑选 D/E/F。每项独立提交、独立开关或可单独回退。若实测主因是模型重叠或同步阻塞，则将对应项提前。任一输入正确性、隐私或持久化回归直接阻断发布，保留旧策略复测。

## 字形缓存回放

字形缓存由候选窗和状态条共用。此前同一个绘制实例会保留所有访问过的字形位图、描边路径；换字、换字号或跨 DPI 后会继续增加。现在位图与描边分别保留最多 2 MiB / 2048 条和 1 MiB / 1024 条（不含索引及字体映射），超限逐条回收，大于预算的单个字形照常绘制但不留缓存。大候选窗关闭后释放超过 2 MiB 的复用 DIB，窗口可见时仍复用同一块缓冲。基础词库继续零拷贝映射，未改查词或排序。

```sh
cargo test --locked -p bamboo-slip --lib text::glyph_cache
cargo test --locked -p bamboo-slip --lib compare_warm_glyph_payload -- --ignored --nocapture
```

后一条在本机可绘制字体上，用同一组字号、字形及亚像素位置对比有界缓存和原始无界 Swash 缓存；逐一核对像素、位置和路径，报告留下的堆负载字节数。这个值不含缓存索引、字体或词库的文件映射，也不是 Windows 整进程工作集。

## Windows 实机

1. 同一机器、账号、输入模式、词库、缩放、模板和显示主题各跑旧版、新版至少五轮，交错运行，也单独记录默认最小包（未启用模型）和用户常用配置。使用隔离测试用户或虚拟机；每轮启动新服务，不要两个版本共用配置或学习文件。跑固定合成文本，不录入真实文字。
2. 启动后空闲 30 秒采样；分别重复普通短句和较长的候选序列、不同字号和跨屏 DPI（100%、150%、200%）。使用可见候选窗及带描边的主题。如需复测大 DIB，增大字体和候选区域并核实窗口物理宽×高 > 524288 像素。每段采样，关闭候选窗后再空闲 30 秒采样；重复 5 轮，观察私有提交是否继续增长。记录不可复现的大窗/DPI 档，不把它记成通过。
3. 每轮固定 PID，分别报告空闲、运行峰值、隐藏后私有字节和工作集，不要混用二者；模型、词库文件映射仍可能计入工作集。核对候选、状态栏、描边、阴影和动画正常，尤其隐藏后重新弹出的第一帧和连续输入延迟。
4. 另测一轮持续空闲。最后一键后清空组句，分别记录第 30、125、180 秒，用于覆盖 [120 秒空闲裁剪](../apps/windows/server/src/dispatch/rescore/mod.rs)。第 3 至 10 分钟比较稳定空闲，之后记录恢复输入第一键到首帧的延迟。启动时就有多个实例的机器请先确定测试实例的 PID。

## 采样

在 Windows PowerShell 执行。按测试场景分别启动采样，默认持续 10 分钟。CPU 时间是进程累计值，使用两次采样的差值除以间隔分钟数得到每分钟消耗的 CPU 毫秒数。PeakWorkingSetBytes 是从进程启动以来的峰值，比较阶段峰值时取该时段 WorkingSetBytes 的最大值。

```powershell
$instances = @(Get-Process -Name YiIMEServer -ErrorAction Stop)
if ($instances.Count -gt 1) {
    $instances | Select-Object Id, Path, StartTime | Format-Table | Out-Host
    $selectedId = [int](Read-Host '请输入测试实例的 PID')
    $instances = @($instances | Where-Object { $_.Id -eq $selectedId })
}
if ($instances.Count -ne 1) { throw '未找到选定的 YiIMEServer 实例。' }
$server = $instances[0]
$directory = 'D:\ProgramData\.Temp'
New-Item -ItemType Directory -Path $directory -Force | Out-Null
$csv = Join-Path $directory ("YiIMEServer-{0}-{1}.csv" -f $server.Id, (Get-Date -Format 'yyyyMMdd-HHmmss'))
$timer = [System.Diagnostics.Stopwatch]::StartNew()
0..600 | ForEach-Object {
    $server.Refresh()
    if ($server.HasExited) { throw '测试实例已退出，请另起一轮。' }
    [pscustomobject]@{
        Time = Get-Date -Format o
        ElapsedMs = $timer.ElapsedMilliseconds
        PID = $server.Id
        CpuMs = $server.TotalProcessorTime.TotalMilliseconds
        PrivateBytes = $server.PrivateMemorySize64
        WorkingSetBytes = $server.WorkingSet64
        PeakWorkingSetBytes = $server.PeakWorkingSet64
        Threads = $server.Threads.Count
        Handles = $server.HandleCount
    }
    if ($_ -lt 600) { Start-Sleep -Seconds 1 }
} | Export-Csv -NoTypeInformation -Path $csv -Encoding UTF8
$csv
```

每秒一次的采样用于定位趋势。要判断唤醒来源、短时分配或尾延迟，请配合 Windows Performance Recorder 与 Windows Performance Analyzer，按 PID、线程和调用栈查看 CPU、上下文切换、磁盘 I/O 和硬缺页。用同一组输入对照首屏候选、顺序、高亮与最终上屏文本。任何漏字、重复上屏、错位点击和退出后学习记录丢失都应阻止发布。
