#!/usr/bin/env bash
# 从固定版本的 SCOWL 生成 data/english/soup_english.dict.yaml（可复现）。
#   scripts/gen-english-dict.sh [--max-level N]
# 需要：curl、tar、cargo、sha256sum 或 shasum。下载缓存在 target/scowl-src/（已 gitignore）。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

VER=2020.12.07
URL="https://downloads.sourceforge.net/wordlist/scowl-$VER.tar.gz"
SUM=5587667caa20c4891390c2d42dbb4d5c4c3f41bee77af1457ece3ba23fb859cc
CACHE="$ROOT/target/scowl-src"
OUT="$ROOT/data/english/soup_english.dict.yaml"
mkdir -p "$CACHE"

sha() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

TGZ="$CACHE/scowl-$VER.tar.gz"
if ! { [ -f "$TGZ" ] && [ "$(sha "$TGZ")" = "$SUM" ]; }; then
  echo "fetching SCOWL $VER"
  curl -fsSL "$URL" -o "$TGZ.tmp"
  [ "$(sha "$TGZ.tmp")" = "$SUM" ] || { echo "sha256 mismatch: $URL" >&2; rm -f "$TGZ.tmp"; exit 1; }
  mv "$TGZ.tmp" "$TGZ"
fi
rm -rf "$CACHE/scowl-$VER"
tar xzf "$TGZ" -C "$CACHE"

# 提交在仓库里的许可证全文必须与固定版本的上游 Copyright 文件逐字一致
cmp -s "$CACHE/scowl-$VER/Copyright" "$ROOT/data/english/LICENSE.scowl" || { echo "data/english/LICENSE.scowl differs from pinned upstream Copyright" >&2; exit 1; }

cargo run --quiet --release --manifest-path "$ROOT/Cargo.toml" -p soup-dictgen -- english \
  --scowl "$CACHE/scowl-$VER" --out "$OUT" "$@"
