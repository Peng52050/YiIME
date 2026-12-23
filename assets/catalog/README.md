# YiIME 资产目录

[GitHub 工作流、签名与发布验收](../../docs/design/github-workflows.md) · [在线目录](https://github.com/Peng52050/YiIME/tree/main/assets/catalog) · [发行版](https://github.com/Peng52050/YiIME/releases)

本目录存放客户端更新索引、下载清单和上游版本记录。下表中的条目数量以 2026-12-23 的核对结果为准。

| 路径 | 用途 | 配套文件 |
| --- | --- | --- |
| [releases.json](releases.json) | 软件稳定版，使用 `schema_version = 1` | releases.json.sig |
| [dicts/index.json](dicts/index.json) | 21 项词库、反查和多语释义 | [客户端内置副本](../../crates/yiime-download/src/dicts/builtin.json) |
| [models/index.json](models/index.json) | 6 个神经模型和 1 个静态模型 | [设置端内置副本](../../apps/settings/src/jobs/model_index/builtin.json) · [模型锁](models/upstream-lock.json) |
| [schemes/index.json](schemes/index.json) | 方案目录与参考来源，暂无独立下载项 | schemes/index.json.sig |
| [themes/index.json](themes/index.json) | 主题目录，暂无独立下载项 | themes/index.json.sig |
| [upstream-lock.json](upstream-lock.json) | 知意正式版的词库和静态模型来源记录 | 与运行时文件版本分别维护 |

四类资产目录均采用 `format = 1`，同目录下的 `index.json.sig` 用于验签。修改词库或模型时保持内置副本同步。模型需逐字节匹配，词库核对 dicts 数组。上游锁文件用于维护和变更检测。

## 下载和回退

- 以各条目或变体的 tag、file、bytes、sha256 为准。GitHub 主源为 `https://github.com/Peng52050/YiIME/releases/download/<tag>/<file>`。有 raw_path 的小词包还在主分支保留副本。
- 可选魔搭镜像的模型仓名为 `Peng52050/YiIME`。远端目录分别为 `catalog/<类别>/` 和 `releases/<tag>/`，启用前核对文件和签名。
- `assets-core-v1` 承载通用扩展词库、构字部件反查库和章句静态模型。`assets-dicts-v1` 与 `qingjian-dicts-v1` 分发词包，`assets-models-v1` 分发神经模型。`msime-dicts-v1` 单独保存带署名的原始词包。所有数据通道均须保持 `--latest=false`。
- 旧附件供现有客户端回退。发生同步错误时，先查看工作流中的摘要与路径检查结果，避免用不同内容覆盖同名文件。

## 本地离线检查

在仓库根运行以下命令。

```bash
python3 scripts/check_catalogs.py
python3 -m unittest discover -s scripts -p test_upstream_assets.py
```

在线试跑和恢复方法见[维护者指南](../../docs/design/github-workflows.md)。
