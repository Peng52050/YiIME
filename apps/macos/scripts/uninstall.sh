#!/bin/sh
# 卸载逸输入法（YiIME）：删除系统级 /Library 与用户级 ~/Library 下的输入法本体，
# 并从 LaunchServices 注销；加 --purge 连学习数据、配置、日志一起删除。
# 该脚本随包打包在 Yima.app/Contents/Resources/uninstall.sh。
set -u
purge=0
if [ "${1:-}" = "--purge" ]; then purge=1; fi

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Versions/A/Support/lsregister"

for proc in yiime-macos yiime-settings YiIMEConfig yiime-clipboard yima-macos yima-settings yima-clipboard; do
    pkill -x "$proc" 2>/dev/null || true
done

if [ -d "/Library/Input Methods/Yima.app" ]; then
    echo "删除 /Library/Input Methods/Yima.app（需要管理员密码）"
    sudo rm -rf "/Library/Input Methods/Yima.app"
    if [ -x "$LSREGISTER" ]; then
        "$LSREGISTER" -u "/Library/Input Methods/Yima.app" >/dev/null 2>&1 || true
    fi
    sudo pkgutil --forget app.yima.inputmethod >/dev/null 2>&1 || true
fi
if [ -d "$HOME/Library/Input Methods/Yima.app" ]; then
    echo "删除 ~/Library/Input Methods/Yima.app"
    rm -rf "$HOME/Library/Input Methods/Yima.app"
    if [ -x "$LSREGISTER" ]; then
        "$LSREGISTER" -u "$HOME/Library/Input Methods/Yima.app" >/dev/null 2>&1 || true
    fi
fi

pkill -u "$(id -u)" -x TextInputMenuAgent 2>/dev/null || true

if [ "$purge" = 1 ]; then
    rm -rf "$HOME/Library/Application Support/Yima" "$HOME/Library/Logs/Yima"
    echo "学习数据、配置与日志已删除"
else
    echo "保留了 ~/Library/Application Support/Yima（学习数据、配置）与 ~/Library/Logs/Yima；要一起删请加 --purge"
fi
echo "已卸载。若输入法列表里仍有「逸输入法」条目，注销再登录后即可清除。"
