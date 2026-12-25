#!/usr/bin/env bash
# 打逸输入法剪贴板的 macOS 单独包：release 构建 → 装成 YimaClipboard.app → 签名 → 压成 zip。
# 平时剪贴板随输入法的包走（apps/macos/scripts/bundle.sh），这个包给不装输入法的用户单独使用。
#
#   apps/clipboard/macos/build.sh                                    # 本机架构
#   apps/clipboard/macos/build.sh --universal                        # 通用架构（arm64 + x86_64）
#   apps/clipboard/macos/build.sh --arch x86_64 --out-dir /tmp/out   # 指定架构与输出目录
#   YIMA_TARGET=x86_64-apple-darwin apps/clipboard/macos/build.sh    # 兼容环境变量指定目标三元组
#
# 有 YIMA_SIGN_IDENTITY 就用 Developer ID 签（开 hardened runtime），否则 ad-hoc 签；
# 再设了 YIMA_NOTARY_PROFILE 就提交 Apple 公证、把票据钉进 .app 后重打 zip。
# 成品默认落在 $CARGO_TARGET_DIR/installer/yiime-clipboard-<版本>-macos-<arch>.zip，最后一行打印路径。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"

TARGET="${YIMA_TARGET:-}"
OUT_DIR=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --universal) TARGET="universal"; shift ;;
    --arch)
      [[ $# -ge 2 ]] || { echo "--arch 缺少参数（arm64|x86_64|universal）" >&2; exit 1; }
      TARGET="$2"; shift 2 ;;
    --out-dir)
      [[ $# -ge 2 ]] || { echo "--out-dir 缺少目录路径" >&2; exit 1; }
      OUT_DIR="$2"; shift 2 ;;
    -h|--help)
      sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *) echo "不认识的参数: $1" >&2; exit 1 ;;
  esac
done

# 根目录 .cargo/config.toml 为 Windows 设了 D:\... 路径；macOS 上必须避开以免在仓库内建出脏目录
if [[ -z "${CARGO_TARGET_DIR:-}" || "${CARGO_TARGET_DIR}" == [A-Za-z]:* ]]; then
  CARGO_TARGET_DIR="${TMPDIR:-/tmp}/yiime-macos-target"
fi
export CARGO_TARGET_DIR

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

case "${TARGET:-$(uname -m)}" in
  aarch64-apple-darwin|arm64)
    ARCH="arm64"
    RUST_TARGET="aarch64-apple-darwin"
    ;;
  x86_64-apple-darwin|x86_64)
    ARCH="x86_64"
    RUST_TARGET="x86_64-apple-darwin"
    ;;
  universal)
    ARCH="universal"
    RUST_TARGET=""
    ;;
  *) echo "不认识的架构: ${TARGET:-$(uname -m)}" >&2; exit 1 ;;
esac

if [[ "$ARCH" == "universal" ]]; then
  cargo build --release --locked -p yiime-clipboard-app --target aarch64-apple-darwin
  cargo build --release --locked -p yiime-clipboard-app --target x86_64-apple-darwin
  BIN="$STAGE/yiime-clipboard"
  lipo -create \
    "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/yiime-clipboard" \
    "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/yiime-clipboard" \
    -output "$BIN"
else
  BUILD_ARGS=(--release --locked -p yiime-clipboard-app)
  if [[ -n "$TARGET" ]]; then
    BUILD_ARGS+=(--target "$RUST_TARGET")
    BIN="$CARGO_TARGET_DIR/$RUST_TARGET/release/yiime-clipboard"
  else
    BIN="$CARGO_TARGET_DIR/release/yiime-clipboard"
  fi
  cargo build "${BUILD_ARGS[@]}"
fi

apps/macos/scripts/make-icns.sh "$STAGE/Yima.icns"
APP="$STAGE/YimaClipboard.app"
BUILD_NUMBER="$(git rev-list --count HEAD 2>/dev/null || echo 1)"
VERSION="$(apps/clipboard/macos/assemble.sh "$BIN" "$APP" "$BUILD_NUMBER" "$STAGE/Yima.icns")"

# 仓库在 iCloud 同步目录时新建文件可能带 Finder 扩展属性，codesign 会拒
xattr -cr "$APP"
if [[ -n "${YIMA_SIGN_IDENTITY:-}" ]]; then
  codesign --force --options runtime --timestamp --sign "$YIMA_SIGN_IDENTITY" "$APP"
else
  codesign --force --sign - "$APP"
fi
codesign --verify --deep --strict "$APP"

INSTALLER_DIR="${OUT_DIR:-$CARGO_TARGET_DIR/installer}"
mkdir -p "$INSTALLER_DIR"
ZIP="$INSTALLER_DIR/yiime-clipboard-${VERSION}-macos-${ARCH}.zip"
rm -f "$ZIP"
# ditto 保留签名与扩展属性，访达双击解压出来的 .app 才验得过签名
ditto -c -k --keepParent "$APP" "$ZIP"
if [[ -n "${YIMA_NOTARY_PROFILE:-}" ]]; then
  xcrun notarytool submit "$ZIP" --keychain-profile "$YIMA_NOTARY_PROFILE" --wait
  xcrun stapler staple "$APP"
  rm -f "$ZIP"
  ditto -c -k --keepParent "$APP" "$ZIP"
fi
echo "$ZIP"
