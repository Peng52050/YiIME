#!/usr/bin/env bash
# 用同一份二进制和拆分词库打两个包；正式模式由 Python 逐一校验 Authenticode。
set -euo pipefail
args=("$VERSION" target/x86_64-pc-windows-gnu/release target/dist --split-base-dir target/split)
for tsf32 in target/i686-pc-windows-msvc/release/yiime_tsf.dll target/i686-pc-windows-gnu/release/yiime_tsf.dll; do
  if [[ -f "$tsf32" ]]; then
    args+=(--tsf-x86 "$tsf32")
    break
  fi
done
case "$1" in
  qa) args+=(--unsigned-qa) ;;
  release) args+=(--profile release) ;;
  signed) [[ "$GITHUB_REF_TYPE" == tag ]] || exit 1; args+=(--profile signed) ;;
  *) exit 1 ;;
esac
python apps/windows/scripts/package-portable.py "${args[@]}"
python apps/windows/scripts/package-portable.py "${args[@]}" --lite --without-base-phrases
cd target/dist
for f in yima-*.zip; do mv "$f" "YiIME-${f#yima-}"; done
sha256sum YiIME-*.zip | tee SHA256SUMS
sha256sum -c SHA256SUMS
echo "$GITHUB_SHA" > commit.txt
