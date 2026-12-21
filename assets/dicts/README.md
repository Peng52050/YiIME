# 逸输入法（YiIME）领域扩展词库目录（方案 B）

本目录存放中小型领域扩展词库（`.yiz`，Gzip 压缩的 `YIMA\0\0\0\0` 词库容器，单文件均小于 8 MB），供设置端「词库中心」直接通过 `raw.githubusercontent.com/Peng52050/YiIME/main/assets/dicts/<file>` 一键下载与校验，无需网页跳转；同时在 `qingjian-dicts-v1` Release 保留镜像回退。

> 64 MB 大体积 `general-v1.0.1.yi` 与语言模型 `zhangju-full-v1.0.0.yim` 不进入 Git 树，继续托管于本仓 `assets-core-v1` Release。

## 清单联动

本目录所有文件的版本、体积、SHA-256 与 `raw_path` 均登记在：
- `assets/catalog/dicts/index.json`
- `crates/yiime-download/src/dicts/builtin.json`
