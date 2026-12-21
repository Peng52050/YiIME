# 贡献指南

感谢你参与逸输入法（YiIME）的开发。本项目以 `https://github.com/Peng52050/YiIME` 为唯一官方主仓，欢迎缺陷反馈、功能建议、文档改进与代码贡献。

## 开始之前

- 阅读 [README.md](README.md) 了解项目定位与下载方式。
- 阅读 [docs/contributing.md](docs/contributing.md) 了解**完整开发约定**：架构约束、代码组织、命名与注释、依赖与配置、版本号、提交信息、文档同步、提交前检查与 CI 发版流程。
- 架构设计见 [docs/design/architecture.md](docs/design/architecture.md)。

## 提交前检查（摘要）

```bash
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets
```

- 版本号遵循 `vMAJOR.MINOR.PATCH`，全工作区 crate 版本保持一致。
- 提交信息按 `docs/contributing.md` 的约定书写。
- 修改用户文档标题时，需同步检查设置页锚点（`docs-contract.yml` 会做门禁校验）。

## 净室规范与许可

- 本项目主体以 **GPL-3.0-or-later** 开源；`yiime-render` / `bamboo-slip` 系列为 **GPL-3.0-or-later 或商业许可**双许可。
- 向双许可目录提交改动，即表示你同意以 [MIT-0](https://opensource.org/license/mit-0) 许可你的这部分贡献（详见 [docs/contributing.md](docs/contributing.md) 与相关目录 `LICENSE.md`）。
- **严禁**将外部 `GPL-3.0-only` 源码、专有 DLL 或未经授权素材拷入本仓；外部词库/模型/主题须在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 与 [docs/design/landscape.md](docs/design/landscape.md) 完整披露来源与许可。
- 私钥、Token 等敏感信息严禁入库。

## Issues 与 Pull Requests

- 缺陷反馈与功能建议请使用仓库 Issue 模板（[新建 Issue](https://github.com/Peng52050/YiIME/issues/new/choose)）。
- PR 请按 [PULL_REQUEST_TEMPLATE.md](.github/PULL_REQUEST_TEMPLATE.md) 填写，并勾选许可/净室声明。
- 大体积二进制制品（`.yi` / `.yim` / `.yirev` / `.zip` / `.onnx`）不进入 Git，统一走 Release 通道发布。

完整约定以 [docs/contributing.md](docs/contributing.md) 为准。
