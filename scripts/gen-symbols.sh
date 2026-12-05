#!/usr/bin/env bash
# 生成 data/symbols/soup_symbols.tsv（符号名 → 符号；编进 ime-core，候选第 5 位固定显示）。可复现。
# 来源：CLDR release-49 annotations/zh.xml（Unicode License V3）、Mozc symbol.tsv（BSD-3，与日文词典同一提交）、
#       data/symbols/extra.tsv（本项目，MIT）。zh 名称转拼音用已生成的 data/pinyin/soup_pinyin.dict.yaml。
# 需要：curl、cargo、sha256sum 或 shasum。下载缓存在 target/symbols-src/（已 gitignore）。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
CACHE="$ROOT/target/symbols-src"
mkdir -p "$CACHE"

CLDR=release-49
MOZC=26a0f5ee9fafebf8524598194390d5510a51000c   # 与 scripts/gen-japanese-dict.sh 相同

PINS="
820de5034133077d2baa31464de0c91e748ae3c659880c2918bf6a55e560a282  cldr-zh.xml        https://raw.githubusercontent.com/unicode-org/cldr/$CLDR/common/annotations/zh.xml
65eb33419e22a297550a811b5b535f5e532f9a7e0114b516c0ea18afd53c3804  cldr-LICENSE       https://raw.githubusercontent.com/unicode-org/cldr/$CLDR/LICENSE
bc68b032a195f203dccba6f95667424199ba9b185fee2be64eeaa959253c097a  mozc-symbol.tsv    https://raw.githubusercontent.com/google/mozc/$MOZC/src/data/symbol/symbol.tsv
44cdd923b91ea9199293abecc2762c70c87dbf1e581c027a94c416368d1a648c  mozc-LICENSE       https://raw.githubusercontent.com/google/mozc/$MOZC/LICENSE
"

sha() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

echo "$PINS" | while read -r sum name url; do
  [ -n "$name" ] || continue
  f="$CACHE/$name"
  if [ -f "$f" ] && [ "$(sha "$f")" = "$sum" ]; then continue; fi
  echo "fetching $name"
  curl -fsSL "$url" -o "$f.tmp"
  [ "$(sha "$f.tmp")" = "$sum" ] || { echo "sha256 mismatch: $name" >&2; rm -f "$f.tmp"; exit 1; }
  mv "$f.tmp" "$f"
done

cmp -s "$CACHE/cldr-LICENSE" "$ROOT/data/symbols/LICENSE.cldr" || { echo "data/symbols/LICENSE.cldr differs from pinned upstream" >&2; exit 1; }
cmp -s "$CACHE/mozc-LICENSE" "$ROOT/data/symbols/LICENSE.mozc" || { echo "data/symbols/LICENSE.mozc differs from pinned upstream" >&2; exit 1; }

cargo run --quiet --release --manifest-path "$ROOT/Cargo.toml" -p soup-dictgen -- symbols \
  --cldr-zh "$CACHE/cldr-zh.xml" --mozc-symbol "$CACHE/mozc-symbol.tsv" --extra "$ROOT/data/symbols/extra.tsv" \
  --pinyin-dict "$ROOT/data/pinyin/soup_pinyin.dict.yaml" --out "$ROOT/data/symbols/soup_symbols.tsv"
