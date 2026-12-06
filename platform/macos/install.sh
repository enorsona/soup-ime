#!/usr/bin/env bash
# 安装到当前用户：~/Library/Input Methods/SoupIME.app，并向系统注册输入源（不需要 sudo，不注销）。
# 之后：注销重登 → 系统设置 → 键盘 → 输入法 → 编辑… → “+” → 简体中文 → “Soup 输入法”。
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
"$HERE/build.sh"
DEST_DIR="$HOME/Library/Input Methods"
DEST="$DEST_DIR/SoupIME.app"
mkdir -p "$DEST_DIR"
pkill -x SoupIME 2>/dev/null || true      # 只结束旧版本的 soup-ime 自身进程
rm -rf "$DEST"
cp -R "$HERE/build/SoupIME.app" "$DEST"
swift "$HERE/tools/tis.swift" register "$DEST"
echo "installed $DEST"
