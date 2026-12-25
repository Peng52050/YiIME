# YiIME 开发指南

> 给在本地仓库执行任务的 AI 和维护者。默认使用 Windows 10/11、PowerShell 7.4 及以上、Python 3.12、Git、GitHub CLI 和 rustup。命令从仓库根目录运行，同一任务复用一个终端。工作流入口以 [main 上的 YAML](.github/workflows/) 为准。

[任务入口](#任务入口) · [环境准备](#环境准备) · [本地验证](#本地验证) · [提交与合并](#提交与合并) · [追踪与下载](#追踪与下载) · [上游同步](#上游同步) · [正式发版](#正式发版) · [故障恢复](#故障恢复)

## 任务入口

把下面这段交给本地 AI，填写需求、验收表现和已授权的终点即可。权限以当前用户指令和仓库规则为准。读到本指南不会自动获得发布、写入其他服务或删除资产的权限。

```text
需求＝
验收表现＝
允许的终点＝本地验证 / 推送任务分支并开 PR / 合并到 main 后验包 / 上游同步 / 正式发版
目标版本或模型 ID＝按任务填写

先读 AGENTS.md、CLAUDE.md、docs/contributing.md 和本指南，核对当前分支与工作区。
把需求映射到受影响模块和工作流，先复现问题，再实施最小改动并补回归测试。
自动执行授权范围内的后续步骤。出现错误先记录首个失败点，修复后从失败点继续。
按实际提交 SHA 跟踪 GitHub Actions，等到所需任务结束并验证制品。
不得覆盖他人修改、跳过门禁、泄露令牌、把验收包作为正式包发布或代替维护者审批。
交付时给出文件、提交、运行链接、验证结果、尚未通过的项目和恢复方法。
```

| 任务 | 本地重点 | GitHub 上的完成条件 |
| --- | --- | --- |
| 方案、按键、候选、上屏 | `crates/yiime-core`、`apps/windows/server`、`apps/windows/tsf`。补按键序列和上屏断言 | CI 相关平台通过。合入 main 后，双包构建和回下载检查均通过 |
| 设置、界面、皮肤 | `apps/settings`、`crates/yiime-render`、`crates/bamboo-slip`。同步语言包、帮助入口和平台能力表 | 测试通过，实测深浅色、缩放、焦点和原有快捷键 |
| 下载、更新、词库、模型 | `crates/yiime-download`、`crates/yiime-update`、`apps/settings/src/jobs/model_index` | 本地契约、对应上游试跑和目录检查通过。实际同步还须核对签名与附件 |
| 仅文档或资源索引 | 更新实际引用和内置副本，检查相对链接 | 按路径查看检查结果。仅改根目录 Markdown 通常不会生成便携包 |
| 发布新版本 | 版本、日志、打包说明、各平台凭据、实机验收 | 正式标签、草稿、签名、审批、Latest 和 main 更新目录逐项核对 |

### 常用执行路径

| 已授权的终点 | 执行顺序 | 到哪里停止 |
| --- | --- | --- |
| 排查或本地修复 | 1 → 2 → 3，按需执行 4 | 提供复现、回归结果和本地差异 |
| PR | 1 → 2 → 3 → 4（如适用）→ 5 | 提供 PR 地址和检查状态，等待合并权限 |
| 主线验收 | PR 合并后执行 6 → 7 | 交付附带提交号和摘要的 QA 包 |
| 只检查上游 | 1 → 3 → 加载 6 中的函数 → 8 → 9 | 提供试跑结果，不提交和发布资产 |
| 稳定版 | 在 10 中准备版本，按 1 至 7 验证，加载 8 中的函数，再执行 11 → 12 | 从安装实测、GitHub Release 和客户端更新三个入口验收 |

各代码块应按路径选用。不要整篇连续执行。第 6 和 8 节的函数只需在同一 PowerShell 会话中定义一次。

### 先分清三个结果

- **本地最小验收包**适合快速回归。只带必要组件和基础词库。
- **主线自动构建**使用 Rust release 配置，生成标注 `UNSIGNED-QA` 的全量和精简包。它们存放在 Actions，保留 14 天。
- **正式发行**由标签触发，包含平台构建、签名和发布。日常合入 main 不会自动升版本、打标签或替换 Latest。

## 环境准备

第一次使用先装好 Git、GitHub CLI、Python、rustup 和 PowerShell。Windows 常规开发使用 Visual Studio Build Tools 的 C++ 工具及 Windows SDK。便携版另用 GNU 工具链。凭据由本机 Git 凭据管理器和 gh 管理，不把令牌写入仓库、日志、命令行参数或 AI 提示词。

### 1. 建立会话

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$Repo = 'Peng52050/YiIME'
$Root = (git rev-parse --show-toplevel).Trim()
Set-Location -LiteralPath $Root
$TempRoot = 'D:\ProgramData\.Temp'
$TaskDir = Join-Path $TempRoot ('yiime-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $TaskDir | Out-Null
$env:TEMP = $TempRoot
$env:TMP = $TempRoot
$env:CARGO_TARGET_DIR = Join-Path $TempRoot 'yima-target'
$env:YIMA_RELEASE_DATA_DIR = Join-Path $TempRoot 'yima-release-data'
$env:YIMA_WORK_TEMP = $TaskDir
$env:YIMA_UIACCESS = '0'
$env:PYTHONUTF8 = '1'
$env:PYTHONDONTWRITEBYTECODE = '1'
git --version
gh --version
python --version
rustup show active-toolchain
cargo --version
git status --short --branch
$Origin = (git remote get-url origin).Trim()
if ($Origin -notmatch '^(https://github\.com/|git@github\.com:|ssh://git@github\.com/)Peng52050/YiIME(\.git)?$') {
    throw '请核对 origin 和授权仓库，避免向错误的远端写入'
}
gh auth status --hostname github.com
git fetch origin main --tags
$Base = (git rev-parse origin/main).Trim()
$TaskDir
```

仓库规定本机过程文件统一放在 `D:\ProgramData\.Temp`。不要在工作区保存 target、签名材料、测试日志、ZIP 或下载缓存。GitHub 托管 Runner 由 YAML 指定临时目录。Linux/macOS 上使用仓库外的可写临时目录覆盖 `CARGO_TARGET_DIR`，避免沿用 Windows 路径。只有本地任务时，联网检查可以独立记录为未执行。

### 2. 核对固定版本与开发分支

```powershell
Get-Content rust-toolchain.toml
rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy
rustup toolchain install 1.100.0-x86_64-pc-windows-gnu --profile minimal
rustup target add i686-pc-windows-msvc --toolchain 1.100.0-x86_64-pc-windows-msvc
cargo metadata --locked --no-deps --format-version 1 | Out-Null
git config --list --name-only | Select-String '^core\.hookspath$'
```

最后一条只检查钩子配置项是否存在。按 [开发约定](docs/contributing.md) 检查已有配置，首次启用仓库钩子可运行 `git config --local core.hooksPath .githooks`。切勿覆盖团队已有钩子。工具链版本变动时同步检查 [CI](.github/workflows/ci.yml)、[便携构建](.github/workflows/portable.yml) 和本地脚本。

已有任务分支就继续使用。新任务在干净工作区从已记录的主线提交创建分支。发现未提交的其他工作，先辨明归属，必要时另建 worktree，禁止自动清空、重置或藏起用户的文件。

```powershell
if (git status --porcelain) { throw '工作区有未提交内容，先隔离本次修改' }
$Branch = 'ai/' + (Get-Date -Format 'yyyyMMdd-HHmmss')
git switch --create $Branch --no-track origin/main
git rev-parse HEAD
```

## 本地验证

先保留能复现问题的输入和预期，再改代码。Core 不依赖平台外壳，渲染层不接管输入逻辑。配置字段应同步读写、默认值、旧版迁移及测试。修改用户可见行为时同步 [用户文档](docs/user/) 和相关语言包。仅在任务要求升级时改版本。

### 3. 最小回归与专项测试

按改动选择下列检查。测试失败时保留命令、首个报错、用例名和退出码，修复后重跑。要区分基线问题与本次引入的问题，可在独立 worktree 的相同工具链上运行相同命令。

```powershell
git diff --check
cargo fmt --all --check
python tools/release/check-checkout-inputs.py
python scripts/check_catalogs.py
python -m unittest discover -s scripts -p test_upstream_assets.py
python -m unittest discover -s apps/windows/scripts -p '*_checks.py'
python tools/release/test_release_gates.py
```

| 改动 | 在 PowerShell 中执行 |
| --- | --- |
| 核心输入 | `cargo test --locked -p yiime-core` |
| 下载和安装 | `cargo test --locked -p yiime-download` |
| 更新服务 | `cargo test --locked -p yiime-update` |
| 模型与缓存 | `cargo test --locked -p yiime-settings model_index` |
| Windows 重点回归 | `cargo test --locked -p yiime-platform -p yiime-windows-server -p yiime-windows-tsf -p yiime-windows-settings -p yiime-settings` |
| Windows 32 位兼容 | `cargo clippy --locked -p yiime-windows-tsf --target i686-pc-windows-msvc -- -D warnings` |
| Windows 输入平台与设置 | `cargo clippy --locked -p yiime-windows-launcher -p yiime-windows-server -p yiime-windows-tsf -p yiime-settings --all-targets -- -D warnings` |
| GitHub 自动化 | 安装 actionlint 后运行 `actionlint`。新脚本补合成测试，涉及外部写入的路径先用临时目录和模拟上传验证 |

跨平台的完整依赖、Android NDK、macOS IMK 和 Linux Fcitx 环境以 [ci.yml](.github/workflows/ci.yml) 为准。修改依赖时另跑 `cargo deny check`，并核对 [audit.yml](.github/workflows/audit.yml)。不要通过删测试或忽略错误获得绿色状态。

### 4. Windows 本地打包

```powershell
$Version = (python -c 'import tomllib; print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["package"]["version"])').Trim()
python tools/release/check-versions.py $Version windows
$LocalOut = Join-Path $TaskDir 'minimal'
& .\apps\windows\scripts\build-portable.ps1 -TempDir $TempRoot -OutputDir $LocalOut
Get-ChildItem -LiteralPath $LocalOut -Filter '*.zip' | Get-FileHash -Algorithm SHA256
```

- 默认生成最小 QA 包。首次运行需要拉取基础词库。已有校验通过的完整缓存时才加 `-Offline`。
- 需要全量未签名本地测试时使用新的输出目录，加 `-FullRelease -UnsignedQa`。增量路径要求同时给出 `-Delta`、`-BaselineZip` 和来自可信来源的 `-BaselineSha256`。
- `check-versions.py` 会拦截含 dev 的版本，本地脚本和 main 双包构建都会调用它。遇到开发版先跑源码检查与单测，向维护者报告版本门禁，禁止为通过测试擅自升版或伪造正式标签。
- 获得实机测试授权后，在隔离目录验证注册、输入、选词、上屏、方案切换、配置持久化和卸载。全量包另查离线模型与反查，精简包另查按需下载。没有实测就标记待验证。

## 提交与合并

### 5. 只提交本次任务文件

先查看 `git status --short` 和 `git diff`。将本次修改的相对路径逐行写到仓库外的 `$TaskDir\files.txt`，将本次提交标题写到 `$TaskDir\title.txt`。由 AI 根据已审核的实际差异生成这两个文件，避免把无关修改纳入提交。若同一文件含用户改动，先按块分离。标题示例为 `fix(settings): 修复模型缓存版本比较`。

```powershell
$Files = @(Get-Content -LiteralPath (Join-Path $TaskDir 'files.txt') | Where-Object { $_.Trim() })
$Title = (Get-Content -LiteralPath (Join-Path $TaskDir 'title.txt') -Raw).Trim()
if (!$Files.Count -or !$Title) { throw '缺少文件清单或标题' }
if (git diff --cached --name-only) { throw '先核对已有暂存内容' }
git --literal-pathspecs add -- $Files
git diff --cached --check
git diff --cached --stat
git diff --cached
```

复核暂存区不含凭据、缓存、构建目录或未经许可的资产后再执行。先按 [PR 模板](.github/PULL_REQUEST_TEMPLATE.md) 在任务目录生成 pr.md，写清动机、范围、验证结果、许可和回退方式。PR 默认单文件上限 2 MiB，词库和释义表有专门白名单，详见 [size-guard.yml](.github/workflows/size-guard.yml)。

```powershell
git commit -m $Title
$Head = (git rev-parse HEAD).Trim()
$Branch = (git branch --show-current).Trim()
if (!$Branch -or $Branch -eq 'main') { throw '这个步骤只推送任务分支' }
git push --set-upstream origin $Branch
$Pr = gh pr list --repo $Repo --head $Branch --base main --state open --json number --jq '.[0].number'
if (!$Pr) {
    gh pr create --repo $Repo --base main --head $Branch --title $Title --body-file (Join-Path $TaskDir 'pr.md')
    $Pr = gh pr view $Branch --repo $Repo --json number --jq '.number'
}
gh pr checks $Pr --repo $Repo --watch --interval 20
```

已有 PR 则复用。检查尚未注册时稍后重查；失败则按日志修复并推回同一分支。仅当任务授权合并、分支规则允许且检查通过时执行合并。以下示例使用 squash，若项目限制合并方式则遵循实际规则。

```powershell
gh pr merge $Pr --repo $Repo --squash --match-head-commit $Head
$Merged = gh pr view $Pr --repo $Repo --json state,mergeCommit | ConvertFrom-Json
if ($Merged.state -ne 'MERGED') { throw '等待审批或合并队列，不得提前验收主线' }
$MainSha = $Merged.mergeCommit.oid
```

若任务明确要求直接写入 main，且仓库允许，在推送前重新 fetch，确认远端未前移、检查通过且待推提交都属于本任务。只使用普通快进推送，不带 force。此路径的 `$MainSha` 为实际推送的完整提交号。

## 追踪与下载

### 6. 按提交定位工作流

合并后以 `$MainSha` 查询。PR 的源提交、合并提交和后来的文档提交可能不同。跟踪已有提交时，可直接将 `$MainSha` 设为目标的完整 40 位提交号。下面的函数对任务登记做限时等待，并让 gh 持续跟踪已经登记的运行。

```powershell
function Wait-YiIMEWorkflow {
    param(
        [Parameter(Mandatory)][string]$Workflow,
        [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Commit,
        [string]$Event = 'push',
        [long]$AfterId = 0
    )
    $Deadline = (Get-Date).AddMinutes(5)
    do {
        $Runs = gh run list --repo $Repo --workflow $Workflow --commit $Commit --event $Event --limit 20 --json databaseId,headSha,url | ConvertFrom-Json
        $MatchesForCommit = @($Runs | Where-Object { $_.headSha -eq $Commit -and $_.databaseId -gt $AfterId })
        if ($MatchesForCommit.Count -gt 1) { throw '同提交有多次运行，请按触发时间和输入核对 run ID' }
        if ($MatchesForCommit.Count -eq 1) {
            $Run = $MatchesForCommit[0]
            Write-Host $Run.url
            gh run watch $Run.databaseId --repo $Repo --interval 20 --exit-status | Out-Host
            $Result = gh run view $Run.databaseId --repo $Repo --json status,conclusion,headSha | ConvertFrom-Json
            if ($Result.headSha -ne $Commit -or $Result.conclusion -ne 'success') { throw '任务未通过' }
            return $Run.databaseId
        }
        Start-Sleep -Seconds 10
    } while ((Get-Date) -lt $Deadline)
    throw "找不到 $Workflow 对应运行，请核对触发路径、目标分支和事件"
}
```

```powershell
$CiRun = Wait-YiIMEWorkflow -Workflow 'ci.yml' -Commit $MainSha
$BuildRun = Wait-YiIMEWorkflow -Workflow 'portable.yml' -Commit $MainSha
```

第二行仅适用于 [portable.yml](.github/workflows/portable.yml) 路径命中的提交。ci 与便携构建独立运行。CI 失败时仍可核对 QA 制品诊断问题，但不能据此判定正式发布通过。若只需重建，使用下一节的手动调度函数调用 portable.yml 并将返回值赋给 `$BuildRun`。

### 7. 下载并校验双包

```powershell
$Out = Join-Path $TaskDir "actions-$BuildRun"
$Artifact = "YiIME-*-windows-UNSIGNED-QA-$MainSha"
gh run download $BuildRun --repo $Repo --pattern $Artifact --dir $Out
$Markers = @(Get-ChildItem -LiteralPath $Out -Filter commit.txt -File -Recurse)
if ($Markers.Count -ne 1) { throw '制品来源不唯一' }
$PackageDir = $Markers[0].DirectoryName
if ((Get-Content $Markers[0].FullName -Raw).Trim() -ne $MainSha) { throw '来源提交不匹配' }
$Names = @()
foreach ($Line in Get-Content -LiteralPath (Join-Path $PackageDir 'SHA256SUMS')) {
    if ($Line -notmatch '^([0-9a-f]{64}) [ *](YiIME-[0-9A-Za-z.-]+-windows-x86_64-portable-UNSIGNED-QA(?:-lite)?\.zip)$') {
        throw '校验清单格式异常'
    }
    $Hash = $Matches[1]
    $Name = $Matches[2]
    $Zip = Join-Path $PackageDir $Name
    if ((Get-FileHash -LiteralPath $Zip -Algorithm SHA256).Hash -ne $Hash) { throw "摘要不符 $Name" }
    python -m zipfile -t $Zip
    $Names += $Name
}
$Full = @($Names | Where-Object { $_ -like '*-QA.zip' })
if ($Names.Count -ne 2 -or $Full.Count -ne 1 -or $Names -notcontains ($Full[0] -replace '\.zip$', '-lite.zip')) {
    throw '双包不匹配'
}
Get-ChildItem -LiteralPath $PackageDir
```

GitHub 的 verify 任务还会在独立 Linux Runner 下载 ZIP，检查四个程序组件、QA 标志、单字底座及全量包专属的短语词库和反查库。下载受限时查看 verify 结果，单独注明本地下载或实机测试未完成。过期的 Artifact 需重新构建。

## 上游同步

### 8. 从本地调度 GitHub

以下函数在调度前记录已有任务，从新运行中核对工作流、事件和提交。仅在用户授权操作 GitHub 时调用。函数返回运行 ID，失败时按打印的链接定位任务。`workflow_dispatch` 默认读取 main 上已合并的脚本，修改中的分支先用本地测试验证。

```powershell
function Invoke-YiIMEWorkflow {
    param([Parameter(Mandatory)][string]$Workflow, [string[]]$Fields = @())
    $Commit = (gh api "repos/$Repo/commits/main" --jq '.sha').Trim()
    $Previous = gh run list --repo $Repo --workflow $Workflow --commit $Commit --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId // 0'
    $Dispatch = @('workflow', 'run', $Workflow, '--repo', $Repo, '--ref', 'main')
    foreach ($Field in $Fields) { $Dispatch += @('-f', $Field) }
    gh @Dispatch | Out-Host
    Wait-YiIMEWorkflow -Workflow $Workflow -Commit $Commit -Event workflow_dispatch -AfterId ([long]$Previous)
}
```

```powershell
$CatalogRun = Invoke-YiIMEWorkflow 'docs-contract.yml'
$ModelRun = Invoke-YiIMEWorkflow 'sync-models.yml' @('dry_run=true','model_id=all','force=false')
$ZhiyiRun = Invoke-YiIMEWorkflow 'sync-zhiyi-assets.yml' @('dry_run=true')
$DictRun = Invoke-YiIMEWorkflow 'sync-qingjian-dicts.yml' @('dry_run=true')
$MsimeRun = Invoke-YiIMEWorkflow 'sync-msime-dicts.yml' @('dry_run=true')
```

手动重建无需额外输入。先记录主线 SHA，调度后核实运行的 headSha 与预期一致，再执行第 7 节。

```powershell
$MainSha = (gh api "repos/$Repo/commits/main" --jq '.sha').Trim()
$BuildRun = Invoke-YiIMEWorkflow 'portable.yml'
if ((gh run view $BuildRun --repo $Repo --json headSha --jq '.headSha') -ne $MainSha) {
    throw '手动调度期间 main 已变化，请重新核对制品来源'
}
```

### 9. 选择同步通道

| UTC 定时 | 工作流 | 允许自动更新的内容 |
| --- | --- | --- |
| 周日 02:00 | [sync-zhiyi-assets](.github/workflows/sync-zhiyi-assets.yml) | 知意正式版来源及依赖记录，保留现有运行时目录 |
| 周日 03:00 | [sync-models](.github/workflows/sync-models.yml) | 青简 4 个神经模型、水杉 2 个重排模型。章句静态模型仅监测变动 |
| 周一 02:00 | [audit](.github/workflows/audit.yml) | Rust 依赖安全检查，依赖清单变更也会触发 |
| 周一 04:00 | [sync-qingjian-dicts](.github/workflows/sync-qingjian-dicts.yml) | 已审核的领域词库和释义表，转换为 .yiz 并同步目录 |
| 周三 04:00 | [sync-msime-dicts](.github/workflows/sync-msime-dicts.yml) | 许可白名单文本包和署名清单 |
| 周三 05:17 | [docs-contract](.github/workflows/docs-contract.yml) | 主线目录、GitHub Latest、在线模型和词库附件的长度与 SHA-256 |

本地只读检查可运行 `python scripts/check_catalogs.py --github`、`python scripts/sync_models.py --dry-run --model-id zhiyi-feather` 和 `python scripts/sync_zhiyi_assets.py --dry-run`。运行青简脚本要传 `--out-dir` 指向任务临时目录。可选的模型 ID 从 [模型锁文件](assets/catalog/models/upstream-lock.json) 的 models 键读取。

**实际写入前**，确认变更来自预期上游，检查许可、作者、模型格式、版本、文件大小及摘要。仅在获得该通道的发布授权并通过试跑后，将相应调用的 `dry_run=true` 改成 `dry_run=false`。按通道逐个执行，避免并发提交。默认不用 force。成功后重新运行目录在线检查并对比 GitHub 实际附件与索引。

[assets.yml](.github/workflows/assets.yml) 负责资产签发。`sign_only=true` 会签发、验签，并在差异存在时提交，属于写操作。模型与青简词库同步已在本次任务内完成索引和签名提交。机器人使用默认 GITHUB_TOKEN 推送通常不会触发其他 push 工作流，如需检查新内置副本，可手动调度 portable.yml。魔搭写入另需镜像开关和授权。详见[仓库规划](docs/design/github-workflows.md)。

## 正式发版

### 10. 固定版本和候选提交

发版是独立任务。只有用户明确授权发布指定版本、主线通过检查、实机验收完成、仓库环境就绪时才创建正式标签。单纯开发或打 QA 包到此为止。

1. 核对 [Cargo.toml](Cargo.toml) 的 `workspace.package.version`。需要升级且用户未指定版本跨度时，按项目约定只递增末位。同步 [更新日志](CHANGELOG.md) 和 [便携说明](apps/windows/scripts/portable-readme.txt)。发布版本不能含 dev。
2. 更改工作区版本后执行 `cargo update --workspace --offline`，审查 [Cargo.lock](Cargo.lock) 的实际差异。不要顺带升级无关依赖。
3. 用第 3 至 7 节验证并合入版本提交。下载全量和精简包，分别完成实机测试。主线后来若有其他提交，应使用验收过的确切 SHA。
4. 确认 GitHub 的 `windows-sign` 环境可提供 `YIIME_WINDOWS_PFX_BASE64`、`YIIME_WINDOWS_PFX_PASSWORD`，`release` 环境提供 `YIMA_INDEX_SIGNING_KEY` 且设置维护者审批。当前只发 Windows，没有别的平台凭据要配。环境存在不代表已配置保护规则。不可在本地索取或打印密钥值。

### 11. 标签触发与受保护审批

以下命令要求当前工作区已检出刚验收的主线提交。先执行只读预检。

```powershell
git fetch origin main --tags
if (git status --porcelain) { throw '发布工作区必须干净' }
if ((git rev-parse HEAD).Trim() -ne $MainSha) { throw '当前检出与验收提交不一致' }
git merge-base --is-ancestor $MainSha origin/main
$Version = (python -c 'import tomllib; print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["package"]["version"])').Trim()
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw '这里仅发布稳定版' }
$Tag = "v$Version"
python tools/release/check-versions.py $Version windows
python tools/release/releases_json.py --notes-for $Version
python tools/release/test_release_gates.py
python scripts/check_catalogs.py --github
if (git tag --list $Tag) { throw '标签已存在，请检查既有发布任务' }
if (git ls-remote --tags origin "refs/tags/$Tag") { throw '远端标签已存在' }
```

**下面两行会触发真实发布。** 获得发版授权后，在同一会话执行。到达审批节点时给维护者提供草稿地址、提交号、安装验证结果和风险说明，等审批完成后继续跟踪。禁止用其他账号代批。

```powershell
git tag -a $Tag $MainSha -m "YiIME $Version"
git push origin "refs/tags/$Tag"
```

推标签后 [release.yml](.github/workflows/release.yml) 核对版本和主线历史并创建草稿；它的 Windows 作业要代码签名证书与产品数据，没配齐就停在草稿，这一轮取消即可。正式的 Windows 便携包（未代码签名）由 [portable.yml](.github/workflows/portable.yml) 以标签为 ref、`profile=release` 手动触发产出，再用 [release-publish.yml](.github/workflows/release-publish.yml) 传产物、签索引、转正草稿并同步主线目录。完整顺序与踩过的坑见 [design/release-pipeline.md](docs/design/release-pipeline.md)。只有 `vX.Y.Z` 允许成为 Latest，`windows-v*` 为单平台通道。`clipboard-v*` 触发 [独立剪贴板流程](.github/workflows/clipboard-release.yml)，目标仓不同，不要用于 YiIME 主版本。

### 12. 上线后交叉验收

```powershell
$Published = gh release view $Tag --repo $Repo --json tagName,isDraft,isPrerelease,assets,url | ConvertFrom-Json
if ($Published.isDraft -or $Published.isPrerelease -or $Published.tagName -ne $Tag) { throw '正式版状态不符合预期' }
$Latest = (gh api "repos/$Repo/releases/latest" --jq '.tag_name').Trim()
if ($Latest -ne $Tag) { throw 'Latest 与发布标签不一致' }
foreach ($File in @("YiIME-$Version-windows-x86_64-portable.zip", "YiIME-$Version-windows-x86_64-portable-lite.zip", 'SHA256SUMS', 'build-info.json', 'releases.json', 'releases.json.sig')) {
    if ($Published.assets.name -notcontains $File) { throw "缺少发布附件 $File" }
}
git fetch origin main
$Index = git show origin/main:assets/catalog/releases.json | ConvertFrom-Json
if ($Index.releases[0].version -ne $Version) { throw '主线客户端索引未更新' }
$OnlineRun = Invoke-YiIMEWorkflow 'docs-contract.yml'
$Published.url
```

还需核验发布附件的 SHA-256、签名与时间戳，检查正式 ZIP 中无 QA 标志，并验证旧版客户端能够读取更新。CDN 有短暂延迟时先对比主线原始文件、签名和 Release 内容。新标签已公开但索引提交失败时，保留现有标签和附件，按[恢复流程](docs/design/github-workflows.md)修复索引。

## 故障恢复

| 现象 | AI 应自动做的事 | 停止条件 |
| --- | --- | --- |
| 运行找不到、任务被取消 | 查提交 SHA、分支、事件和路径。确认是否有更新提交取代当前任务。仅对目标版本重新跟踪 | 找不到对应提交或存在多个无法辨认的候选时，不拿旧绿灯代替 |
| PR、CI 或测试失败 | 用 `gh run view $BuildRun --log-failed` 找首个错误，按相同参数本地复现。日志受限时读取 jobs、检查注释和测试报告 | 无法复现时保留证据，区分原有失败、此次新增失败与尚未执行 |
| 上游超时、429 或服务临时不可用 | 元数据请求对可重试错误最多尝试 3 次。检查服务恢复后，仅对只读检查重跑失败任务 | 404、权限不足、许可变化、同版本摘要漂移、无效 JSON 不得当作无更新 |
| SHA、字节数、文件头、签名或解包异常 | 隔离临时文件，核对锁文件、原始清单和 GitHub 元数据。旧索引继续供客户端下载 | 禁止跳过校验、自动接受新摘要或覆盖同名附件 |
| 签名任务或提交被拒绝 | 核查环境规则、机器人权限和 main 是否有新提交。同步后重新计算差异，重新验签 | 不放宽分支保护、不强推、不把密钥复制到本地 |
| 部分上传成功 | 先枚举已存在资产，区分可复用的相同摘要附件与冲突文件。重新核验清单和索引指向 | 未确定上传状态之前不盲目重跑发布或删除资产 |
| 版本回退 | 普通代码通过独立 revert 提交回退。资产索引、内置副本、锁文件和对应签名成组恢复，验证旧地址可用 | 回退线上版本、撤销 Release 或删除旧标签需要明确授权 |

查看一次失败的运行时，将 $BuildRun 设置为实际运行 ID。若重新调度会写入外部系统，先检查现有结果，确认不会重复上传或重复发布。

```powershell
gh run list --repo $Repo --limit 15 --json databaseId,workflowName,headSha,event,status,conclusion,url
gh run view $BuildRun --repo $Repo --json jobs,url,conclusion
gh run view $BuildRun --repo $Repo --log-failed
```

### 交付模板

```text
完成范围｜本地修改 / PR / 主线合并 / 验收双包 / 上游同步 / 正式发布
版本与提交｜分支、完整 SHA、标签、PR 或提交链接
验证证据｜命令、通过与失败数量、Actions 运行链接、未覆盖的平台
制品｜文件名、字节数、SHA-256、下载位置、有效期、签名状态
运行结果｜哪些步骤已写入 GitHub，哪些仅试跑，是否变更 Latest
遗留与恢复｜首个失败步骤、可能影响、已做的恢复、下一步与责任人
```

如遇本指南与仓库脚本不一致，先核对当前提交的实际 YAML 和工具参数，在交付记录中指出差异。不要仅凭指南中的例子推断某个版本已经发布或某项保护规则已经启用。
