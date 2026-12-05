#!/usr/bin/env bash
# 下载 gkovacs/rime-japanese（固定 commit，校验 sha256）到 rime/vendor/rime-japanese/。
#
# 为什么不直接提交进仓库：
# - 体积约 38 MB（主要是 japanese.mozc.dict.yaml）；
# - 上游仓库没有 LICENSE 文件；词库来自 Mozc（Google，BSD-3-Clause，其中部分数据源自 IPAdic 等）
#   和 JMdict（EDRDG，CC BY-SA 4.0，需署名、相同方式共享）。在许可证理清之前不随 soup-ime 再分发。
set -euo pipefail
COMMIT=4c1e65135459175136f380e90ba52acb40fdfb2d   # 2023-08-02 "Merge pull request #5 (pagination)"
BASE="https://raw.githubusercontent.com/gkovacs/rime-japanese/$COMMIT"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/rime/vendor/rime-japanese"
mkdir -p "$DEST"

FILES="
7f9496e82e4d25d73161f404dd186cd0dc99da06a5d383fc44b17a9fa67d2669  japanese.dict.yaml
1bc6381ec02193465c1dd280898e714a6a3a5a37091cd2604e62222c3a2d1edd  japanese.jmdict.dict.yaml
310d933ce4bcecb16ed2f5ce50874a6a9bfcf7568afa69757f38a73cb9c7cf6a  japanese.kana.dict.yaml
531f1a47035652007e3debf476f3cc9df5e1ce74b780e3659c357d6a49496d3b  japanese.mozc.dict.yaml
6430965b207ab7a14424f64fc2876031b3b1ab8f51cc5916d683da84d990197d  japanese.schema.yaml
"

sha() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

echo "$FILES" | while read -r sum name; do
  [ -n "$name" ] || continue
  f="$DEST/$name"
  if [ -f "$f" ] && [ "$(sha "$f")" = "$sum" ]; then echo "ok      $name"; continue; fi
  curl -fsSL "$BASE/$name" -o "$f.tmp"
  [ "$(sha "$f.tmp")" = "$sum" ] || { echo "sha256 mismatch: $name" >&2; rm -f "$f.tmp"; exit 1; }
  mv "$f.tmp" "$f"
  echo "fetched $name"
done
cat > "$DEST/SOURCE.md" <<MD
gkovacs/rime-japanese @ $COMMIT — https://github.com/gkovacs/rime-japanese
No LICENSE in upstream. Data: Mozc dictionary (BSD-3-Clause, partly derived from IPAdic), JMdict (EDRDG, CC BY-SA 4.0).
Fetched by scripts/fetch-rime-japanese.sh; not committed to soup-ime.
MD
