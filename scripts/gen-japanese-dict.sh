#!/usr/bin/env bash
# 从固定版本的 Mozc 开源词典数据生成 data/japanese/soup_japanese.dict.yaml（可复现）。
#   scripts/gen-japanese-dict.sh [--max-cost N]
# 需要：curl、cargo、sha256sum 或 shasum。下载缓存在 target/mozc-src/<commit>/（已 gitignore）。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

COMMIT=26a0f5ee9fafebf8524598194390d5510a51000c   # google/mozc master, 2026-12-01
BASE="https://raw.githubusercontent.com/google/mozc/$COMMIT"
CACHE="$ROOT/target/mozc-src/$COMMIT"
OUT="$ROOT/data/japanese/soup_japanese.dict.yaml"
mkdir -p "$CACHE"

# sha256  路径（相对 mozc 仓库根）
PINS="
039b20a4b438ab7093b5ac4cef156dac0b14b1a9085eaa8e2f1fb22be7c25e69  src/data/dictionary_oss/dictionary00.txt
520eff6061e4c5e353c9be3e5c1a15045073cf9f0a923dddac49a9ad326c1271  src/data/dictionary_oss/dictionary01.txt
179724de6225d211ccaff4b9cffc77bb3c0efdb741b8048d732cc21f5732c2f1  src/data/dictionary_oss/dictionary02.txt
ce17e3b0bcc99e93f62bfffce2a90b949cbddd1888ae39f8eed5ce1e39db8886  src/data/dictionary_oss/dictionary03.txt
344ffdeb3e47da57bd61f205d44c7e603a3133c650efbe6fb2ebf1ba1d2cb85e  src/data/dictionary_oss/dictionary04.txt
9b19fc5846dd7cb99ce8c042b4323221c612fe7a4ad74dae76d8709b3f3a188f  src/data/dictionary_oss/dictionary05.txt
81fdbd1c2c43be71c9fb29008be4816f2b67077a19c3ce9360c6f7a9b0de983b  src/data/dictionary_oss/dictionary06.txt
22313f1e26bf6c79ae01e1097f64a610014025e3ae3de3ff9f0687084ec7f835  src/data/dictionary_oss/dictionary07.txt
65bb3f78f21dbe07597dbf484cdbf36a3d8a287c7eb02e32bdbb0523679d21bb  src/data/dictionary_oss/dictionary08.txt
4de999526072040953294b2b326db4a0064a2e896213246f6eb0969caf7cf5ce  src/data/dictionary_oss/dictionary09.txt
44cdd923b91ea9199293abecc2762c70c87dbf1e581c027a94c416368d1a648c  LICENSE
"

sha() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

echo "$PINS" | while read -r sum path; do
  [ -n "$path" ] || continue
  f="$CACHE/$(basename "$path")"
  if [ -f "$f" ] && [ "$(sha "$f")" = "$sum" ]; then continue; fi
  echo "fetching $path"
  curl -fsSL "$BASE/$path" -o "$f.tmp"
  [ "$(sha "$f.tmp")" = "$sum" ] || { echo "sha256 mismatch: $path" >&2; rm -f "$f.tmp"; exit 1; }
  mv "$f.tmp" "$f"
done

# 提交在仓库里的许可证全文必须与固定版本的上游 LICENSE 一致
cmp -s "$CACHE/LICENSE" "$ROOT/data/japanese/LICENSE.mozc" || { echo "data/japanese/LICENSE.mozc differs from pinned upstream LICENSE" >&2; exit 1; }

cargo run --quiet --release --manifest-path "$ROOT/Cargo.toml" -p soup-dictgen -- --src "$CACHE" --out "$OUT" "$@"
