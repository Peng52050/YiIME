# YiIME 的 GitHub 仓库规划与自动化核对

核对日期为 2026-12-23，基线为主仓 `Peng52050/YiIME` 的 `v1.2.2`。本页将设计目标、当前可用的流程和未通过的发布条件分开记录。涉及文件格式时，以当前客户端能读到的字段和通过校验的实际制品为准。

## 一、维护者先看这里

| 要做的事 | 入口 | 成功后在哪里看 |
| --- | --- | --- |
| 检查上游有没有变化 | [模型](https://github.com/Peng52050/YiIME/actions/workflows/sync-models.yml) · [青简词库](https://github.com/Peng52050/YiIME/actions/workflows/sync-qingjian-dicts.yml) · [水杉词包](https://github.com/Peng52050/YiIME/actions/workflows/sync-msime-dicts.yml) · [知意](https://github.com/Peng52050/YiIME/actions/workflows/sync-zhiyi-assets.yml) | 在 main 上勾选 `dry_run`。日志给出上游检查结果，跳过上传和提交 |
| 取得最近一次 Windows 构建 | [Windows portable](https://github.com/Peng52050/YiIME/actions/workflows/portable.yml) | 打开对应提交的成功运行，下载 Artifacts 中的全量和精简 ZIP、SHA256SUMS、commit.txt。保留 14 天 |
| 复核远程资产签名 | [Sign asset catalogs and mirror](https://github.com/Peng52050/YiIME/actions/workflows/assets.yml) | 在 main 上勾选 `sign_only`，对四类资产索引签发后验签。仅签名变化才提交 |
| 对外发布稳定版 | [release](https://github.com/Peng52050/YiIME/actions/workflows/release.yml) | 正式标签通过门禁后，从 [Releases](https://github.com/Peng52050/YiIME/releases) 和 [客户端索引](../../assets/catalog/releases.json) 分别验收 |

**日常提交自动构建，正式发行单独授权。** main 的相关源码、依赖、方案、构建脚本变更触发 Windows GNU x64 的 `cargo build --release --locked`。可从 Actions 手动重建。构建读取工作区版本，不自行递增补丁号。相同分支有更新时取消过时构建。日常 ZIP 保留 `UNSIGNED-QA` 和包内 `QA-ONLY.txt`，关闭自动更新，不改 Latest。

## 二、仓库现状与规划取舍

| 规划中的说法 | 线上核对 | 采用的做法 |
| --- | --- | --- |
| 所有大文件移出 Git，并将克隆体积控制在 30 MB 内 | 核对提交 `ba23c0a` 的文件逻辑大小合计约 76.9 MB，其中 19 个直存词包约 37.7 MB，演示视频约 18.0 MB。逻辑大小和克隆传输量不同 | 保留现有直存路径与视频链接。大模型和新安装包放 Release 或短期 Artifact，按 PR 守卫约束新增文件。迁移前先测量浅克隆和全量克隆，再决定是否迁移历史 |
| 创建模型发布通道 | [assets-models-v1](https://github.com/Peng52050/YiIME/releases/tag/assets-models-v1) 已有 2 个 safetensors、4 个 Stored ZIP 和 SHA256SUMS | 沿用原通道，6 个摘要逐一复核通过。章句静态模型留在 [assets-core-v1](https://github.com/Peng52050/YiIME/releases/tag/assets-core-v1) |
| 核心、词库、方案、模型和主题均已上架 | 21 条词库与反查条目、7 条模型。方案和主题的可下载条目均为 0 | 方案来源记录不计入可安装数量。没有可下载包、许可、校验值和客户端试装证据前，不宣传相应 Release 已上线 |
| 各资产统一使用一个扩展名和一种解包方式 | 上游仍有 .qjz、.qjm。直存 .yiz 为 gzip，神经模型 ZIP 含模型目录，带清单的离线包另有格式约束 | 保留旧客户端路径和导入器。不要把模型 ZIP 当通用离线包，也不要通过改后缀转换格式 |
| 最新版本可以直接作为正式签名样本 | v1.2.2 的两个 ZIP 名称没有 QA 后缀，但包内都有 QA-ONLY.txt | 历史包不重传。新验收包在文件名、包内和下载入口均注明用途。正式打包要求 Authenticode |
| 主线和发布环境均已强制审批 | GitHub 返回 main 受保护，所见 required status checks 为空。assets 当时没有审批规则，未见 release 和 windows-sign 环境 | 工作流引用环境不等于仓库已配置审批。管理员需核查规则、受信标签及密钥作用域。未修改组织权限和保护规则 |

## 三、上游、锁文件和下载路径

以下时间为 UTC，定时任务在默认分支运行，GitHub 繁忙时可能延后。每周三 05:17 另由[目录检查](https://github.com/Peng52050/YiIME/actions/workflows/docs-contract.yml)比对 GitHub Latest 和主线索引，检查 28 项活跃资产及最新软件附件的实际字节数与摘要。该检查也可手动触发。

| 时间 | 来源与职责 | 写入边界 |
| --- | --- | --- |
| 周日 02:00 | [知意输入法](https://github.com/dd1000001000/zhiyi_ime) 最新正式版及 `scripts/deps.lock.json` | 仅更新 [来源记录](../../assets/catalog/upstream-lock.json)。已核对 v1.9.2，停止旧 ONNX 索引写入 |
| 周日 03:00 | [青简模型](https://github.com/qingjian-team/qingjian-models) 的知意三款和含章通变，加上 Hugging Face 的 [4M](https://huggingface.co/msime/pinyin-ime-reranker-4M) 与 [25M](https://huggingface.co/msime/pinyin-ime-reranker-25M) | 变更时上传版本化附件、生成 SHA256SUMS，同步 [模型索引](../../assets/catalog/models/index.json)、内置副本、[模型锁](../../assets/catalog/models/upstream-lock.json) 和签名 |
| 周一 04:00 | [青简词库](https://github.com/qingjian-team/qingjian-dicts) 的 10 个领域词库和 4 个释义表 | 已纳入清单的版本变化才转换，发布到 [qingjian-dicts-v1](https://github.com/Peng52050/YiIME/releases/tag/qingjian-dicts-v1)。同步 .yiz、内置副本、[词库索引](../../assets/catalog/dicts/index.json) 和签名 |
| 周三 04:00 | [水杉词典](https://github.com/metasequoiaime/msime-dictionary) 的 3 个许可白名单词包 | [msime-dicts-v1](https://github.com/Peng52050/YiIME/releases/tag/msime-dicts-v1) 存放分包文本和署名清单。源文件缺失或越界即中止。文本仍需导入，不直接冒充运行时 .yi |

- **静态模型只告警。** 对照模型锁中已审核的 `zh.ngram` 解压摘要。发现变化时让模型任务失败，保留已验证的 `zhangju-full.yim`。先审许可、格式转换和实机分句结果，再更新基线。单纯跟进知意版本号不会重置该基线。
- **上游更新需可追溯。** 青简 index 指向 Release，分片以对应 manifest 为准。分别核对标识、版本、分片名、长度、分片摘要和整包摘要。模型同版本换包会阻断。水杉模型按 Hugging Face 提交下载并校验 LFS 元数据。手动强制重打包只在确有需要时使用。
- **防止签名断链。** 默认 GITHUB_TOKEN 写入的提交通常不会再触发 push 工作流。同步任务直接调用[共用签发步骤](../../.github/actions/catalog/action.yml)。先离线检查，再使用内置公钥回验签名，最后一次提交。签发失败不推索引。附件上传和 Git 提交是两个操作，失败时可能留有未引用附件，需核对后再重试。
- **保留回滚窗口。** 旧模型、旧词包不自动清理，同名不同内容拒绝覆盖。SHA256SUMS 和水杉清单是可变的辅助文件，客户端校验以已签发的索引为准。回滚时一起恢复索引、对应签名、锁文件和内置副本，并核对旧地址。禁止强推覆盖其他维护者的提交。
- **镜像为独立开关。** 变量 `MODELSCOPE_MIRROR=true` 且 assets 环境具备 `MODELSCOPE_TOKEN` 时才会上传。从 GitHub 或本地直存文件准备并核验后，向 `Peng52050/YiIME` 的 master 写入 `catalog/{dicts,models}/` 和 `releases/<tag>/<file>`。当前只覆盖两类活跃资产，不清理远端旧文件。首次启用或镜像失败时手动运行 assets，取消勾选 sign_only。未向魔搭实际上传。

## 四、发版准入和恢复

1. 合并前核对 Cargo 工作区版本、锁文件、更新日志和便携说明，先解决 CI 失败。先在隔离 Windows 机器上解压两种验收包，检查安装、输入、方案切换、模型启停、卸载和重启。
2. 配置下表中的环境。对发布环境限制可访问的标签和审批人，明确禁止未审核分支接触密钥。密钥始终由 GitHub Secrets 注入。正式标签须指向 main 历史中的提交，版本与工作区相符。
3. 推送稳定标签 `vX.Y.Z` 后构建多平台草稿。Windows 构建安装程序和 GNU x64 便携组件，取得有效的代码签名和时间戳后生成正式双包。任何平台失败均应保留草稿并查明原因。平台专用标签和预发布不抢占 Latest。
4. 审批前对草稿做安装实测，复核包名、CPU、SHA256SUMS、build-info.json 和版本说明。发布任务验签后将稳定版设为 Latest，再向 main 提交客户端更新索引和分离签名。最后抽查下载、更新提示和旧版本回退。
5. 若 Release 已公开而 main 推送冲突，先核对最新版和实际附件。以最新 main 为基准，使用受保护的签名环境重新合并该版条目、验签并同时提交两份文件。不要重发同名附件或覆盖他人的索引。

| 环境 | 必需项 | 验收方式 |
| --- | --- | --- |
| assets | YIMA_INDEX_SIGNING_KEY，镜像令牌可选 | 手动运行 sign_only，四类索引验签通过。无变化时 Git 保持干净 |
| windows-sign | YIIME_WINDOWS_PFX_BASE64、YIIME_WINDOWS_PFX_PASSWORD | 对可导出 PFX 的方案，核验安装程序和四个 PE 组件的有效签名和时间戳。如采用硬件或云签名服务，应替换签名步骤，保留回验 |
| release | YIMA_INDEX_SIGNING_KEY 与人工审批规则 | 校验受信公钥、版本、资产摘要和草稿后才允许正式发布。release.yml 只发 Windows，Windows 代码签名证书配在 windows-sign 环境 |

## 五、验证记录与下一轮优先级

| 核对内容 | 证据与结论 |
| --- | --- |
| 上游仅检查模式 | [模型](https://github.com/Peng52050/YiIME/actions/runs/51215610875)、[知意](https://github.com/Peng52050/YiIME/actions/runs/51215605085)、[青简词库](https://github.com/Peng52050/YiIME/actions/runs/51215316335)、[水杉词包](https://github.com/Peng52050/YiIME/actions/runs/51215615607) 均通过。没有靠改动线上资产来模拟上游升级 |
| 目录和签发 | [契约检查](https://github.com/Peng52050/YiIME/actions/runs/51215604773) 与 [资产签发回验](https://github.com/Peng52050/YiIME/actions/runs/51215744839) 通过。本地另验现有五份签名，28 个活跃资产的文件长度、SHA-256 与 GitHub Release 元数据一致 |
| 双包 | [首轮构建](https://github.com/Peng52050/YiIME/actions/runs/51214181682) 已上传 QA 制品。[共用构建与回下载检查](https://github.com/Peng52050/YiIME/actions/runs/51216609839) 在独立 Linux 任务中复查来源提交、校验和、ZIP 完整性、组件和精简差异 |
| 发布 | 已执行离线草稿门禁和打包测试。未创建新标签、未向正式 Release 上传或修改 Latest。正式证书、跨平台安装、审批和镜像写入均待实测 |

**P0 · 发布前**　核对环境权限、审批和 Windows 签名能力。处理设置页回归，包括标点导入的触发字符、译文帮助入口、平台支持清单、undo 图标和 language_queue 配置回读。复跑全平台 CI，未通过前不建议推正式标签。

**P1 · 下次资产更新前**　在测试仓模拟一次真实版本递增、签发失败、断点重跑和旧客户端回滚。逐项抽查 Content-Range、字节数和摘要。魔搭启用前用只读地址核对路径，成功写入后再从两源下载比对。补齐独立制品清单签名与构建来源证明。

**P2 · 仓库长期维护**　持续统计浅克隆耗时和传输量。若需削减体积，先在 Release 提供视频与大词包副本，更新并验证文档、播放页和客户端，确认旧路径无依赖后再评估迁移。清理 N-2 前列出仍被已签索引引用的文件。

### 本地复核命令

在仓库根使用 Python 3.12 和项目固定的 Rust 工具链。下列检查均不上传。在线核对使用已登录的 gh，上游试跑需要联网。

```bash
python3 scripts/check_catalogs.py
python3 -m unittest discover -s scripts -p test_upstream_assets.py
python3 -m unittest discover -s apps/windows/scripts -p '*_checks.py'
python3 tools/release/test_release_gates.py
python3 scripts/check_catalogs.py --github
python3 scripts/sync_models.py --dry-run
python3 scripts/sync_qingjian_dicts.py --dry-run
python3 scripts/sync_zhiyi_assets.py --dry-run
cargo test --locked -p yiime-download
cargo test --locked -p yiime-settings model_index
```
