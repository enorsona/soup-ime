#!/usr/bin/env bash
# 从固定版本的 jieba / pinyin-data / phrase-pinyin-data 生成 data/pinyin/soup_pinyin.dict.yaml（可复现）。
#   scripts/gen-pinyin-dict.sh [--min-freq N]
# 需要：curl、cargo、sha256sum 或 shasum。下载缓存在 target/pinyin-src/（已 gitignore）。
#
# 只使用 MIT / Unicode 许可的数据。刻意不用 phrase-pinyin-data 的 large_pinyin.txt / cc_cedict.txt / zdic_*.txt：
# 它们混入了 CC-CEDICT（CC BY-SA 4.0）和汉典数据，带 copyleft。我们只取其中的 pinyin.txt
#（= 作者手工整理的 pinyin.txt + overwrite.txt，初始数据来自 hotoo/pinyin 与 pypinyin，均为 MIT）。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
CACHE="$ROOT/target/pinyin-src"
OUT="$ROOT/data/pinyin/soup_pinyin.dict.yaml"
mkdir -p "$CACHE"

JIEBA=67fa2e36e72f69d9134b8a1037b83fbb070b9775        # fxsjy/jieba, 2020-02-15
PINYIN_DATA=056e333e26926c3f532519264ec32a6c71aafed2  # mozillazg/pinyin-data, 2026-11-29
PHRASE_DATA=99b9fa87503f6598c94dd7c083c170b71675410b  # mozillazg/phrase-pinyin-data, 2026-11-22

# sha256  本地文件名  URL
PINS="
7197c3211ddd98962b036cdf40324d1ea2bfaa12bd028e68faa70111a88e12a8  jieba-dict.txt            https://raw.githubusercontent.com/fxsjy/jieba/$JIEBA/jieba/dict.txt
18ba0984839f85853b29fadaf992f7dba8fd0ca0fbeae34de2b8735222dc7a37  jieba-LICENSE             https://raw.githubusercontent.com/fxsjy/jieba/$JIEBA/LICENSE
57f110a03bf8f67a445fc3be2f61dad87bef172f2e9a73ebc3519a2e938d6d0f  pinyin-data-pinyin.txt    https://raw.githubusercontent.com/mozillazg/pinyin-data/$PINYIN_DATA/pinyin.txt
9c048697be2502a16e8bcb282d5d465a07295b2def0ffb05a269c5d39dbe1586  pinyin-data-LICENSE       https://raw.githubusercontent.com/mozillazg/pinyin-data/$PINYIN_DATA/LICENSE
8dc18f4d07772759d8a96ca3a0882d5aa8b5db012fe654c71ed5e48a6a457aa8  phrase-pinyin.txt         https://raw.githubusercontent.com/mozillazg/phrase-pinyin-data/$PHRASE_DATA/pinyin.txt
89ac55df747e4776088c3e77531ef61b973a1a59dd8e6a4548a58996da9a4f70  phrase-pinyin-LICENSE     https://raw.githubusercontent.com/mozillazg/phrase-pinyin-data/$PHRASE_DATA/LICENSE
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

# 提交在仓库里的许可证全文必须与固定版本的上游 LICENSE 逐字一致
cmp -s "$CACHE/jieba-LICENSE" "$ROOT/data/pinyin/LICENSE.jieba" || { echo "LICENSE.jieba differs from pinned upstream" >&2; exit 1; }
cmp -s "$CACHE/pinyin-data-LICENSE" "$ROOT/data/pinyin/LICENSE.pinyin-data" || { echo "LICENSE.pinyin-data differs from pinned upstream" >&2; exit 1; }
cmp -s "$CACHE/phrase-pinyin-LICENSE" "$ROOT/data/pinyin/LICENSE.phrase-pinyin-data" || { echo "LICENSE.phrase-pinyin-data differs from pinned upstream" >&2; exit 1; }

cargo run --quiet --release --manifest-path "$ROOT/Cargo.toml" -p soup-dictgen -- pinyin \
  --jieba "$CACHE/jieba-dict.txt" --pinyin-data "$CACHE/pinyin-data-pinyin.txt" --phrase-pinyin "$CACHE/phrase-pinyin.txt" \
  --out "$OUT" "$@"
