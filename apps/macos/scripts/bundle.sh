#!/usr/bin/env bash
# 把 yiime-macos（含内嵌的 YimaSettings.app 与 YimaClipboard.app）打包成 Yima.app 或 macOS .pkg 安装包。
#
# 用法：
#   apps/macos/scripts/bundle.sh                      # 打包本机架构 Yima.app（带完整产品数据）
#   apps/macos/scripts/bundle.sh --install            # 打包并安装到 ~/Library/Input Methods/ 并注册输入源
#   apps/macos/scripts/bundle.sh --pkg                # 打包并生成 .pkg 安装包（装到 /Library/Input Methods/）
#   apps/macos/scripts/bundle.sh --universal --pkg    # 构建 Apple Silicon + Intel 通用二进制 .pkg
#   apps/macos/scripts/bundle.sh --arch x86_64 --pkg  # 指定目标架构（arm64 | x86_64 | universal）
#   apps/macos/scripts/bundle.sh --lite               # 离线精简数据（直接解压仓库内 assets/dicts/*.yiz，不联网）
#   apps/macos/scripts/bundle.sh --sample-data        # 仅样例词库（开发自测，禁止与 --pkg 混用）
#   apps/macos/scripts/bundle.sh --out-dir <目录>     # 自定义 .app / .pkg 输出目录
#   apps/macos/scripts/bundle.sh --sign <证书>        # Developer ID Application 签名（同 YIMA_SIGN_IDENTITY）
#   apps/macos/scripts/bundle.sh --installer-sign <证书> # Developer ID Installer 签名（同 YIMA_INSTALLER_IDENTITY）
#   apps/macos/scripts/bundle.sh --notarize <profile> # notarytool 公证 profile（同 YIMA_NOTARY_PROFILE）
#
# 兼容环境变量：
#   YIMA_TARGET              aarch64-apple-darwin / x86_64-apple-darwin / universal
#   YIMA_SKIP_DATA_FETCH=1   离线复用已有 data/generated/ 时跳过 data-fetch.sh 联网校验
#   YIMA_SIGN_IDENTITY / YIMA_INSTALLER_IDENTITY / YIMA_NOTARY_PROFILE / PROFILE / CARGO_TARGET_DIR
set -euo pipefail

MODE=""
DATA_MODE="full"
TARGET="${YIMA_TARGET:-}"
OUT_DIR=""
SIGN_IDENTITY="${YIMA_SIGN_IDENTITY:-}"
INSTALLER_IDENTITY="${YIMA_INSTALLER_IDENTITY:-}"
NOTARY_PROFILE="${YIMA_NOTARY_PROFILE:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --install|--pkg)
      MODE="$1"; shift ;;
    --universal)
      TARGET="universal"; shift ;;
    --arch)
      [[ $# -ge 2 ]] || { echo "--arch 缺少参数（arm64|x86_64|universal）" >&2; exit 1; }
      TARGET="$2"; shift 2 ;;
    --lite)
      DATA_MODE="lite"; shift ;;
    --sample-data)
      DATA_MODE="sample"; shift ;;
    --out-dir)
      [[ $# -ge 2 ]] || { echo "--out-dir 缺少目录路径" >&2; exit 1; }
      OUT_DIR="$2"; shift 2 ;;
    --sign)
      [[ $# -ge 2 ]] || { echo "--sign 缺少证书名称" >&2; exit 1; }
      SIGN_IDENTITY="$2"; shift 2 ;;
    --installer-sign)
      [[ $# -ge 2 ]] || { echo "--installer-sign 缺少证书名称" >&2; exit 1; }
      INSTALLER_IDENTITY="$2"; shift 2 ;;
    --notarize)
      [[ $# -ge 2 ]] || { echo "--notarize 缺少 notarytool profile 名" >&2; exit 1; }
      NOTARY_PROFILE="$2"; shift 2 ;;
    -h|--help)
      sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *)
      echo "不认识的参数: $1" >&2; exit 1 ;;
  esac
done

if [[ "$MODE" == "--pkg" && "$DATA_MODE" == "sample" ]]; then
  echo "--pkg 不能带 --sample-data：分发安装包请用完整数据或 --lite 离线数据" >&2
  exit 1
fi

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
APP_NAME="Yima"
BIN_NAME="yiime-macos"
SETTINGS_BIN="YiIMEConfig"
PROFILE="${PROFILE:-release}"
INSTALL_DIR="$HOME/Library/Input Methods"

# 根目录 .cargo/config.toml 为 Windows 设了 D:\... 路径；在 macOS 上显式收敛到安全目录，避免污染仓库
if [[ -z "${CARGO_TARGET_DIR:-}" || "${CARGO_TARGET_DIR}" == [A-Za-z]:* ]]; then
  CARGO_TARGET_DIR="${TMPDIR:-/tmp}/yiime-macos-target"
fi
export CARGO_TARGET_DIR

# 架构解析：ARCH 用于文件名，HOST_ARCHS 用于 distribution.xml 的 hostArchitectures
RUST_TARGET=""
case "${TARGET:-$(uname -m)}" in
  aarch64-apple-darwin|arm64)
    ARCH="arm64"
    HOST_ARCHS="arm64"
    if [[ -n "$TARGET" ]]; then RUST_TARGET="aarch64-apple-darwin"; fi
    ;;
  x86_64-apple-darwin|x86_64)
    ARCH="x86_64"
    HOST_ARCHS="x86_64"
    if [[ -n "$TARGET" ]]; then RUST_TARGET="x86_64-apple-darwin"; fi
    ;;
  universal)
    ARCH="universal"
    HOST_ARCHS="arm64,x86_64"
    ;;
  *)
    echo "不认识的架构: ${TARGET:-$(uname -m)}" >&2
    exit 1
    ;;
esac

cd "$ROOT"

# 完整数据模式先核对/拉取产品数据，缺了早停
if [[ "$DATA_MODE" == "full" && "${YIMA_SKIP_DATA_FETCH:-0}" != 1 ]]; then
  tools/release/data-fetch.sh --platform macos
fi

# 构建标识写入「关于」页与诊断信息（编译期 option_env! 读取）
GIT_REV="$(git rev-parse --short HEAD 2>/dev/null || echo unknown)"
if [[ -n "$(git status --porcelain 2>/dev/null)" ]]; then GIT_REV="${GIT_REV}+"; fi
YIMA_BUILD="${GIT_REV} · $(date +%Y-%m-%d)"
export YIMA_BUILD

STAGE_WORK="$(mktemp -d)"
cleanup() {
  rm -rf "$STAGE_WORK"
}
trap cleanup EXIT

BASE_BUILD_ARGS=(-p "$BIN_NAME" -p yiime-settings -p yiime-clipboard-app --locked)
if [[ "$PROFILE" == "release" ]]; then BASE_BUILD_ARGS+=(--release); fi

if [[ "$ARCH" == "universal" ]]; then
  INSTALLED_TARGETS="$(rustup target list --installed 2>/dev/null || true)"
  for req in aarch64-apple-darwin x86_64-apple-darwin; do
    if ! printf '%s\n' "$INSTALLED_TARGETS" | grep -qx "$req"; then
      echo "构建通用二进制缺少 Rust target: $req（请先执行 rustup target add aarch64-apple-darwin x86_64-apple-darwin）" >&2
      exit 1
    fi
  done
  cargo build "${BASE_BUILD_ARGS[@]}" --target aarch64-apple-darwin
  cargo build "${BASE_BUILD_ARGS[@]}" --target x86_64-apple-darwin
  BIN_DIR="$STAGE_WORK/universal-bin"
  mkdir -p "$BIN_DIR"
  for bin in "$BIN_NAME" "$SETTINGS_BIN" yiime-clipboard; do
    lipo -create \
      "$CARGO_TARGET_DIR/aarch64-apple-darwin/$PROFILE/$bin" \
      "$CARGO_TARGET_DIR/x86_64-apple-darwin/$PROFILE/$bin" \
      -output "$BIN_DIR/$bin"
  done
else
  BUILD_ARGS=("${BASE_BUILD_ARGS[@]}")
  BIN_DIR="$CARGO_TARGET_DIR/$PROFILE"
  if [[ -n "$RUST_TARGET" ]]; then
    BUILD_ARGS+=(--target "$RUST_TARGET")
    BIN_DIR="$CARGO_TARGET_DIR/$RUST_TARGET/$PROFILE"
  fi
  cargo build "${BUILD_ARGS[@]}"
fi

# 决定 .app 输出位置：默认放 $OUT_DIR/Yima.app（未设 --out-dir 时落在 $CARGO_TARGET_DIR/Yima.app）；
# --install 与 --pkg 完成后会清理中间 .app 并注销 LaunchServices，避免残留副本
if [[ -n "$OUT_DIR" && -z "$MODE" ]]; then
  mkdir -p "$OUT_DIR"
  APP="$OUT_DIR/$APP_NAME.app"
elif [[ -n "$MODE" ]]; then
  APP="$STAGE_WORK/$APP_NAME.app"
else
  mkdir -p "$CARGO_TARGET_DIR"
  APP="$CARGO_TARGET_DIR/$APP_NAME.app"
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/$BIN_NAME" "$APP/Contents/MacOS/$BIN_NAME"
cp apps/macos/Info.plist "$APP/Contents/Info.plist"

# 内嵌设置程序（独立 .app，读外层 Yima.app/Contents/Resources 随包数据）
SETTINGS_APP="$APP/Contents/Applications/YimaSettings.app"
mkdir -p "$SETTINGS_APP/Contents/MacOS" "$SETTINGS_APP/Contents/Resources"
cp "$BIN_DIR/$SETTINGS_BIN" "$SETTINGS_APP/Contents/MacOS/yiime-settings"
cp apps/settings/macos/Info.plist "$SETTINGS_APP/Contents/Info.plist"

# 版本号：先查各壳 Cargo.toml，继承 workspace 时回退到根 Cargo.toml；构建号取提交数（pkg 升级单调递增）
read_version() {
  local v
  v="$(sed -n 's/^version = "\(.*\)"/\1/p' "$1" | head -1)"
  [[ -n "$v" ]] || v="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
  if [[ "$v" == *-dev ]]; then v="${v}-${GIT_REV}"; fi
  printf '%s' "$v"
}

VERSION="$(read_version apps/macos/Cargo.toml)"
PKG_VERSION="${VERSION%%-*}"
BUILD_NUMBER="$(git rev-list --count HEAD 2>/dev/null || echo 1)"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" \
  -c "Set :CFBundleVersion $BUILD_NUMBER" "$APP/Contents/Info.plist"

SETTINGS_VERSION="$(read_version apps/settings/Cargo.toml)"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $SETTINGS_VERSION" \
  -c "Set :CFBundleVersion $BUILD_NUMBER" "$SETTINGS_APP/Contents/Info.plist"

# 卸载脚本、本地化名称、emoji 表与词汇等级表
cp apps/macos/scripts/uninstall.sh "$APP/Contents/Resources/uninstall.sh"
chmod 0755 "$APP/Contents/Resources/uninstall.sh"
cp -R apps/macos/resources/*.lproj "$APP/Contents/Resources/"
cp assets/emoji/*.tsv "$APP/Contents/Resources/"
cp assets/levels/levels-*.tsv "$APP/Contents/Resources/"

copy_repo_schemes() {
  mkdir -p "$APP/Contents/Resources/schemes"
  cp data/schemes/schemes.toml "$APP/Contents/Resources/schemes/"
  local scheme dir
  for scheme in yima yima_easy yima_easy_fixed3 yima_yi; do
    dir="$APP/Contents/Resources/schemes/$scheme"
    mkdir -p "$dir"
    cp "data/schemes/$scheme/scheme.toml" "data/schemes/$scheme/table.tsv" "$dir/"
    if [[ "$scheme" == yima_yi ]]; then
      cp "data/schemes/$scheme/table-fixed3.tsv" "$dir/"
    fi
  done
}

case "$DATA_MODE" in
  full)
    # 完整产品数据（data-fetch.sh 拉取到 data/generated/）
    cp data/generated/zhangju-full.qjm "$APP/Contents/Resources/"
    while read -r _ _ _ installed; do
      mkdir -p "$(dirname "$APP/Contents/Resources/$installed")"
      cp "data/generated/$installed" "$APP/Contents/Resources/$installed"
    done < <(grep -v '^#' tools/release/dicts.lock)
    copy_repo_schemes
    cp assets/stroke/LICENSE-CNS11643.txt "$APP/Contents/Resources/codes/"
    echo "数据模式：完整产品数据（data/generated/）"
    ;;
  lite)
    # 离线精简模式：直接解压仓库内置的 .yiz 词库与英/汉释义表，无需联网即可运行完整打字与学习体验
    mkdir -p "$APP/Contents/Resources/dicts"
    gzip -dc assets/dicts/base-v1.0.1.yiz > "$APP/Contents/Resources/dict.yi"
    gzip -dc assets/dicts/domain-idioms-v1.0.0.yiz > "$APP/Contents/Resources/dicts/idioms.yi"
    gzip -dc assets/glossaries/glossary-en-v1.0.0.yiz > "$APP/Contents/Resources/glossary-en.yi"
    gzip -dc assets/glossaries/glossary-zh-v1.0.0.yiz > "$APP/Contents/Resources/glossary-zh.yi"
    copy_repo_schemes
    echo "数据模式：离线精简数据（--lite，内置基础词库 + 成语 + 英/汉释义 + 逸码形码方案）"
    ;;
  sample)
    cp assets/sample/*.tsv "$APP/Contents/Resources/"
    echo "数据模式：开发样例词库（--sample-data，非可分发包）"
    ;;
esac

printf 'APPL????' > "$APP/Contents/PkgInfo"

# 图标与内嵌剪贴板程序（共用 assemble.sh）
apps/macos/scripts/make-icns.sh "$APP/Contents/Resources/Yima.icns"
cp "$APP/Contents/Resources/Yima.icns" "$SETTINGS_APP/Contents/Resources/Yima.icns"
CLIPBOARD_APP="$APP/Contents/Applications/YimaClipboard.app"
apps/clipboard/macos/assemble.sh "$BIN_DIR/yiime-clipboard" "$CLIPBOARD_APP" \
  "$BUILD_NUMBER" "$APP/Contents/Resources/Yima.icns" >/dev/null
cp assets/icon/menu.pdf "$APP/Contents/Resources/yima-menu.pdf"

# 校验三个 Info.plist 格式完好
plutil -lint "$APP/Contents/Info.plist" >/dev/null
plutil -lint "$SETTINGS_APP/Contents/Info.plist" >/dev/null
plutil -lint "$CLIPBOARD_APP/Contents/Info.plist" >/dev/null

# 清除扩展属性，避免 iCloud / Finder detritus 导致 codesign 失败
xattr -cr "$APP"

# 由内而外逐包签名，并统一校验签名完整性
if [[ -n "$SIGN_IDENTITY" ]]; then
  APP_SIGN_ARGS=(--force --options runtime --timestamp --sign "$SIGN_IDENTITY")
  codesign "${APP_SIGN_ARGS[@]}" "$SETTINGS_APP"
  codesign "${APP_SIGN_ARGS[@]}" "$CLIPBOARD_APP"
  codesign "${APP_SIGN_ARGS[@]}" "$APP"
  echo "已用 Developer ID 签名: $SIGN_IDENTITY"
else
  codesign --force --sign - "$SETTINGS_APP"
  codesign --force --sign - "$CLIPBOARD_APP"
  codesign --force --sign - "$APP"
fi
codesign --verify --deep --strict "$APP"
echo "打包完成: ${APP}（版本 ${VERSION}，构建 ${BUILD_NUMBER}，${ARCH}）"

# 清理中间 .app 并从 LaunchServices 注销，防止多副本同 bundle id 干扰系统识别
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
forget_bundle() {
  [[ -d "$1" ]] || return 0
  rm -rf "$1"
  if [[ -x "$LSREGISTER" ]]; then "$LSREGISTER" -u "$1" >/dev/null 2>&1 || true; fi
}

if [[ "$MODE" == "--pkg" ]]; then
  PKG_OUT_DIR="${OUT_DIR:-$CARGO_TARGET_DIR/pkg}"
  mkdir -p "$PKG_OUT_DIR"
  LITE_SUFFIX=""
  if [[ "$DATA_MODE" == "lite" ]]; then LITE_SUFFIX="-lite"; fi
  PKG="$PKG_OUT_DIR/yima-${VERSION}-macos-${ARCH}${LITE_SUFFIX}.pkg"
  PKG_DIR="$STAGE_WORK/pkg-$ARCH"
  mkdir -p "$PKG_DIR/root" "$PKG_DIR/resources" "$PKG_DIR/scripts"

  # 拷贝包体（不带扩展属性，避免 ._ 垃圾文件）与安装前后脚本（显式保证 0755）
  ditto --noextattr --norsrc --noacl "$APP" "$PKG_DIR/root/$APP_NAME.app"
  cp apps/macos/pkg/scripts/preinstall apps/macos/pkg/scripts/postinstall "$PKG_DIR/scripts/"
  xattr -cr "$PKG_DIR/scripts"
  chmod 0755 "$PKG_DIR/scripts/preinstall" "$PKG_DIR/scripts/postinstall"

  # 关闭 bundle 重定位，确保 pkg 始终安装到 /Library/Input Methods
  pkgbuild --analyze --root "$PKG_DIR/root" "$PKG_DIR/component.plist" >/dev/null
  /usr/libexec/PlistBuddy -c "Set :0:BundleIsRelocatable false" "$PKG_DIR/component.plist" 2>/dev/null || \
    /usr/libexec/PlistBuddy -c "Add :0:BundleIsRelocatable bool false" "$PKG_DIR/component.plist"
  pkgbuild --root "$PKG_DIR/root" --component-plist "$PKG_DIR/component.plist" \
    --install-location "/Library/Input Methods" --scripts "$PKG_DIR/scripts" \
    --identifier app.yima.inputmethod --version "$PKG_VERSION" "$PKG_DIR/$APP_NAME-component.pkg" >/dev/null

  cp apps/macos/pkg/resources/*.html "$PKG_DIR/resources/"
  cp LICENSE "$PKG_DIR/resources/license.txt"
  sed -e "s/@VERSION@/$VERSION/g" \
      -e "s/@PKG_VERSION@/$PKG_VERSION/g" \
      -e "s/@HOST_ARCHS@/$HOST_ARCHS/g" \
      apps/macos/pkg/distribution.xml > "$PKG_DIR/distribution.xml"

  SIGN_ARGS=()
  if [[ -n "$INSTALLER_IDENTITY" ]]; then
    SIGN_ARGS=(--sign "$INSTALLER_IDENTITY" --timestamp)
  fi
  productbuild --distribution "$PKG_DIR/distribution.xml" --package-path "$PKG_DIR" \
    --resources "$PKG_DIR/resources" ${SIGN_ARGS[@]+"${SIGN_ARGS[@]}"} "$PKG" >/dev/null
  xar -t -f "$PKG" >/dev/null

  if [[ -n "$NOTARY_PROFILE" ]]; then
    xcrun notarytool submit "$PKG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$PKG"
    echo "已公证并钉上票据"
  elif [[ -z "$INSTALLER_IDENTITY" ]]; then
    echo "注意: pkg 未签名未公证，测试者首次打开需在「系统设置 → 隐私与安全性」里点「仍要打开」"
  fi

  echo "pkg: $PKG"
  shasum -a 256 "$PKG"
  forget_bundle "$PKG_DIR/root/$APP_NAME.app"
  forget_bundle "$APP"
fi

if [[ "$MODE" == "--install" ]]; then
  if [[ -d "/Library/Input Methods/$APP_NAME.app" ]]; then
    echo "注意: /Library/Input Methods/$APP_NAME.app 也装着一份（pkg 装的），两份同 id 会互相顶；建议先运行 apps/macos/scripts/uninstall.sh"
  fi
  mkdir -p "$INSTALL_DIR"
  STAGING="$INSTALL_DIR/.$APP_NAME.app.new"
  rm -rf "$STAGING"
  # ditto 保留签名与权限
  ditto "$APP" "$STAGING"
  for proc in yiime-macos yiime-settings YiIMEConfig yiime-clipboard yima-macos yima-settings yima-clipboard; do
    pkill -x "$proc" 2>/dev/null || true
  done
  rm -rf "$INSTALL_DIR/$APP_NAME.app"
  mv "$STAGING" "$INSTALL_DIR/$APP_NAME.app"
  forget_bundle "$APP"

  INSTALLED_APP="$INSTALL_DIR/$APP_NAME.app"
  if [[ -x "$LSREGISTER" ]]; then
    "$LSREGISTER" -f "$INSTALLED_APP" >/dev/null 2>&1 || true
  fi
  "$INSTALLED_APP/Contents/MacOS/$BIN_NAME" --register-input-source "$INSTALLED_APP" || true
  pkill -u "$(id -u)" -x TextInputMenuAgent 2>/dev/null || true
  echo "已安装到: $INSTALLED_APP"
  echo "日志: ~/Library/Logs/Yima/"
fi
