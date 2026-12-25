#!/bin/bash
# 构建守护进程和 ti_probe，再按 e2e.sh 说明设置 SOUP_IME_DATA。
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d /tmp/soup-ime-composition.XXXXXXXX)
trap 'rm -rf -- "$tmp"' EXIT

# 仅连接本次 headless sway，避免继承桌面会话的 Wayland socket 或 Rime 目录。
env -i PATH="$PATH" LD_LIBRARY_PATH="${LD_LIBRARY_PATH:-}" LANG=C.UTF-8 \
  B="${B:-}" SOUP_IME_DATA="${SOUP_IME_DATA:?set SOUP_IME_DATA to the staged rime directory}" \
  E2E_HOME="$tmp/home" E2E_RUNTIME="$tmp/runtime" E2E_LOG="$tmp/log" \
  "$here/e2e.sh" >"$tmp/result" <<'EOF'
ctl:schema soup_pinyin
S-c o m p u tab
n i
ctl:schema soup_japanese
ctl:status
EOF

# text-input-v3 在 done 时应用本批预编辑，未指定即清空。
awk '
  /^preedit:/ { pending = substr($0, 9) }
  /^commit:/ { commits++; word = substr($0, 8) }
  /^done$/ { shown = pending; pending = ""; applied = word }
  /^key:15:down$/ { downs++; before_tab = applied }
  /^key:15:up$/ { ups++ }
  /^### ctl:schema soup_japanese$/ { before_switch = shown }
  /^ctl> soup_japanese\t/ { japanese = 1 }
  END {
    if (commits != 1 || before_tab != "Compu" || downs != 1 || ups != 1) {
      print "FAIL: expected Compu once before one Tab press and release"; exit 1
    }
    if (!japanese || before_switch != "ni" || shown != "") {
      print "FAIL: schema switch should clear ni in the text-input client"; exit 1
    }
  }
' "$tmp/result" || { cat "$tmp/result"; exit 1; }
echo "OK: Tab passthrough and schema switch"
