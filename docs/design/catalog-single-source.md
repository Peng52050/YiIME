# 词库与资产目录单一事实源迁移方案（`WBM.8` / `WBN.2`）

> 对应问题：`M-30`（`dicts.lock` `.qjz` 与 `assets/catalog/dicts/index.json` `.yiz` 双源分裂）。  
> 净室声明：仅借鉴单一入口 YAML + CI 校验 + 多镜像分发工程架构，**零复制** `xime-index`（`CC BY-NC-SA 4.0`）任何索引或数据。

## 1. 现状：为什么存在两套哈希

| 清单 | 容器格式 | 文件魔数 / 压缩 | 当前消费者 | 条目数 |
| :--- | :--- | :--- | :--- | ---: |
| `tools/release/dicts.lock` | `.qjz`（解压为 `data/generated/*.qj`） | 上游 `QINGJIAN` 魔数 + Gzip | `tools/release/dicts-fetch.py`、`apps/windows/scripts/package-portable.py`、`apps/linux/scripts/files.py`、`apps/macos/scripts/bundle.sh` | 11 |
| `assets/catalog/dicts/index.json` | `.yiz` / `.yirev` | `YIMA\0\0\0\0` 魔数 + Gzip (`mtime=0`) | 客户端下载器（需与 `crates/yiime-download/src/dicts/builtin.json` 逐项一致） | 21 |

`base`、`domain-idioms`、`general`、`glossary-en`、`glossary-zh` 这 5 个 ID 同时出现在两处：它们**版本号一致**，但 SHA-256 不同是因为 `.yiz` 对 `.qjz` 的前 8 字节容器魔数做了无损归一化（`QINGJIAN` → `YIMA\0\0\0\0`）并以 `mtime=0` 重新压缩。

## 2. 单一事实源结构（已落地）

- Schema：[assets/catalog/schema/catalog-entry.schema.json](../../assets/catalog/schema/catalog-entry.schema.json)
- 源条目：`assets/catalog/src/<domain>/<id>.yaml`（首期已对齐 `base`、`domain-idioms`、`general` 三个重叠核心词库，全部源自本仓库已有元数据）
- 校验与构建工具：`scripts/catalog_market.py`
  - `validate`：校验必填字段、安全文件名、`sha256`、`sizeBytes`、`platforms` 白名单与 HTTPS 镜像
  - `build --platform <p>`：生成按平台过滤的静态目录 JSON（支持 `github` / `cdn` / `gitcode` / `modelscope`）
  - `verify-file <yaml> <path> [--fill]`：校验或回填本地产物的 `sha256` 与 `sizeBytes`，自动拒绝篡改文件
  - `check-dicts-lock`：交叉核对 `tools/release/dicts.lock`、`assets/catalog/dicts/index.json` 与 `assets/catalog/src/dicts/*.yaml`

## 3. 渐进收敛路线（不破坏现有打包与 CI）

1. **阶段 A（当前）**：保留 `dicts.lock` 与 `index.json` / `builtin.json` 向后兼容；用 `scripts/catalog_market.py check-dicts-lock` 守住版本与摘要漂移。
2. **阶段 B（后续）**：将剩余 18 项词库、6 项仅随包资产（`english`、`english-ipa`、`stroke`、`vietnamese`、`vietnamese-chinese`、`wubi86`）迁入 `assets/catalog/src/dicts/*.yaml`，由构建器自动生成 `index.json`、`builtin.json` 与 `dicts.lock`。
3. **阶段 C（后续）**：发版打包脚本统一消费生成的 `.yiz` 产物与单一清单，退役手工维护的 `.qjz` 锁差异。

## 4. 校验命令

```bash
python scripts/catalog_market.py validate
python scripts/catalog_market.py check-dicts-lock
python -m unittest scripts/test_catalog_market.py
python scripts/check_catalogs.py
```
