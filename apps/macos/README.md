# yiime-macos

macOS 原生输入法壳（Rust `objc2` + InputMethodKit + `yiime-render` 自绘候选浮窗），内嵌设置程序 `YimaSettings.app` 与常驻剪贴板 `YimaClipboard.app`。
源码按 `app / host / imk / candidates / menubar / preferences` 分目录，架构见 `docs/design/architecture.md`「macOS：IMK」。

## 快速构建与开发安装

> 仓库根目录的 `.cargo/config.toml` 为 Windows 设定了 `D:\...` 路径；`bundle.sh` 会自动在 macOS 上收敛到 `${TMPDIR:-/tmp}/yiime-macos-target`，手动执行 `cargo` 命令时请显式传 `CARGO_TARGET_DIR=/tmp/yiime-macos-target`。

```bash
# 完整数据模式（联网核对并拉取 data/generated/）并安装到 ~/Library/Input Methods/
apps/macos/scripts/bundle.sh --install

# 离线精简模式（直接解压仓库内置基础词库、成语、英/汉释义与逸码形码方案，无需联网）
apps/macos/scripts/bundle.sh --lite --install

# 仅打包到自定义输出目录（便于自检）
apps/macos/scripts/bundle.sh --lite --out-dir /tmp/yiime-out

# 仅样例词库（快速开发自测，禁止与 --pkg 混用）
apps/macos/scripts/bundle.sh --sample-data --install
```

安装完成后会自动刷新 LaunchServices、注册并启用输入源并重启 `TextInputMenuAgent`；若输入法菜单里首次仍未出现「逸输入法」，注销再登录一次即可。
点击菜单栏图标可切换配置、重载配置或打开设置，也可直接执行 `open -a Yima` 唤起设置窗口。
日志在 `~/Library/Logs/Yima/`，用户数据、模型与 `config.toml` 在 `~/Library/Application Support/Yima/`。

## 构建分发 `.pkg`

```bash
# 本机架构（默认输出到 $CARGO_TARGET_DIR/pkg/yima-<版本>-macos-<arch>.pkg）
apps/macos/scripts/bundle.sh --pkg

# Apple Silicon + Intel 通用二进制（需先 rustup target add aarch64-apple-darwin x86_64-apple-darwin）
apps/macos/scripts/bundle.sh --universal --pkg

# 指定架构或离线精简版 pkg
apps/macos/scripts/bundle.sh --arch x86_64 --pkg
apps/macos/scripts/bundle.sh --lite --pkg --out-dir /tmp/yiime-pkg
```

`.pkg` 安装到 `/Library/Input Methods/Yima.app`（需要管理员密码）：
- `preinstall` 会停止旧进程并清理用户目录 `~/Library/Input Methods/Yima.app` 的遗留副本，避免双份同 bundle id 冲突；
- `postinstall` 会清除隔离属性、刷新 LaunchServices 与输入源缓存、以登录用户身份运行 `yiime-macos --register-input-source` 并重启 `TextInputMenuAgent`。

签名与公证可通过环境变量或同名命令行参数传入，未设置时默认 ad-hoc 签名并校验 `codesign --verify --deep --strict`：

| 变量 / 参数 | 作用 |
|---|---|
| `YIMA_SIGN_IDENTITY` / `--sign` | `Developer ID Application: …`，由内而外逐包签名并开 hardened runtime |
| `YIMA_INSTALLER_IDENTITY` / `--installer-sign` | `Developer ID Installer: …`，给 `.pkg` 签名 |
| `YIMA_NOTARY_PROFILE` / `--notarize` | `xcrun notarytool store-credentials` 存的 profile 名，提交公证并 staple |

## 卸载

```bash
/Library/Input\ Methods/Yima.app/Contents/Resources/uninstall.sh          # 保留学习数据与配置
/Library/Input\ Methods/Yima.app/Contents/Resources/uninstall.sh --purge  # 连数据、配置、日志一起删
```

仓库里的 `apps/macos/scripts/uninstall.sh` 是同一个脚本，系统级与用户级两处安装目录都会清理并注销 LaunchServices。
