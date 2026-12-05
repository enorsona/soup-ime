#!/usr/bin/env bash
# 卸载：先从输入源列表停用，再删除 app；注销重登后彻底消失。
#   --purge  同时删除 ~/Library/Application Support/SoupIME 与 ~/Library/Logs/SoupIME
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
swift "$HERE/tools/tis.swift" disable || true
pkill -x SoupIME 2>/dev/null || true
rm -rf "$HOME/Library/Input Methods/SoupIME.app"
if [ "${1:-}" = "--purge" ]; then
  rm -rf "$HOME/Library/Application Support/SoupIME" "$HOME/Library/Logs/SoupIME"
fi
echo "removed; log out and back in to finish"
