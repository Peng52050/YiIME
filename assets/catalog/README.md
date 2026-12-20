# Yima 单仓资产清单目录（`assets/catalog/`）

本目录是 **逸输入法（YiIME）** 单仓分发体系的唯一清单入口（对应 `https://github.com/Peng52050/YiIME` 与魔搭 `Peng52050/yima_packages` 镜像），由 `yiime-download`、`yiime-update` 与 `.github/workflows/docs-contract.yml` 共同消费和校验。

## 目录结构

```text
assets/catalog/
├── README.md            # 本说明
├── dicts/index.json     # 词库与反查库清单（含 general.yi / component.yirev / zhangju-full.yim）
├── schemes/index.json   # 输入方案包清单
├── models/index.json    # AI 模型清单（支持 external_urls 外接 Apache-2.0 权重）
└── themes/index.json    # 外部主题包清单
```

## 清单契约（Schema）

- 每个 `index.json` 顶层**必须**声明 `"format": 1`（严禁使用旧 `"schema": 1`，该字段仅用于 `yiime-render` 主题 `theme.json`）。
- 资产下载地址统一指向：
  - 主源：`https://github.com/Peng52050/YiIME/releases/download/<tag>/<file>`
  - 镜像：`https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/releases/<tag>/<file>`（与 `repo.rs` 严格一致）
- 外接公开权重（如 `Apache-2.0` 的 `zhen-feather-1212`）使用 `external_urls` + 固定 `SHA-256`，不镜像复制进主仓 Git。

## Release Tag 分类与 `Latest` 规则

| Tag 类型 | 示例 | 是否允许标记为 `Latest` | 用途 |
| :--- | :--- | :--- | :--- |
| 软件正式版 | `v1.0.0` | **是**（唯一） | 客户端安装包与便携包 |
| 核心资产 | `assets-core-v1` | 否（必须 `--latest=false`） | `general.yi`、`component.yirev`、`zhangju-full.yim` |
| 词库资产 | `assets-dicts-v1` | 否（必须 `--latest=false`） | 领域/多语言扩展词库 |
| 方案资产 | `assets-schemes-v1` | 否（必须 `--latest=false`） | 远程方案包 |
| 模型资产 | `assets-models-v1` | 否（必须 `--latest=false`） | 逸码自有/托管模型资产 |
| 主题资产 | `assets-themes-v1` | 否（必须 `--latest=false`） | 148 套外部主题包等 |

## 离线包规范（Stored-Zip）

- 命名：`yima-offline-<category>-<id>-v<version>.zip`（兼容 `zhiyi-offline-*.zip`）。
- 压缩方式：必须为 **Stored（`method == 0`，无压缩）** 且仅含平铺安全文件名（禁目录嵌套、禁 `..`、禁隐藏文件），由 `yiime_download::offline_package::validate_stored_zip_package` 与 `extract_stored_zip_package` 强制校验并原子解包至 `user/downloads/{dicts,reverse,schemes,models,themes}/`。

## 本地契约校验命令

```powershell
python -c "import json, pathlib
for p in sorted(pathlib.Path('assets/catalog').rglob('index.json')):
    assert json.loads(p.read_text(encoding='utf-8')).get('format') == 1, p
    print('OK:', p)"
```

CI 自动化校验见 [.github/workflows/docs-contract.yml](../../.github/workflows/docs-contract.yml)。
