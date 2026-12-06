#!/usr/bin/env bash
# 下载 librime 官方 release 的 macOS universal 构建（固定版本 + sha256），解出动态库到
# platform/macos/vendor/librime/lib/librime.1.dylib（gitignored，缓存用；soup-cli / 测试 / build.sh 都用它）。
# 不需要 Homebrew、不需要 sudo；已经下载过且校验通过则什么也不做。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VENDOR="$ROOT/platform/macos/vendor"
DEST="$VENDOR/librime/lib/librime.1.dylib"

VERSION=1.18.0                       # https://github.com/rime/librime/releases/tag/1.18.0（2026-11-25）
TARBALL="rime-$VERSION-macOS-universal.tar.bz2"
URL="https://github.com/rime/librime/releases/download/$VERSION/$TARBALL"
TARBALL_SHA256=e82c4986b4efae96887d25097cbf712b6f47ab1cb27a36d4222dff9ff597568e   # GitHub release asset digest，已核对
DYLIB_SHA256=e8b44d60ca4a082e8e1a50060d9e3712ad1546bf5dede493781375029a30c0f9      # 包内 dist/lib/librime.1.18.0.dylib（universal，官方 ad-hoc 签名）

sha() { shasum -a 256 "$1" | awk '{print $1}'; }

if [ -f "$DEST" ] && [ "$(sha "$DEST")" = "$DYLIB_SHA256" ]; then
  echo "librime $VERSION already present: $DEST"
  exit 0
fi

mkdir -p "$VENDOR/librime/lib"
if [ ! -f "$VENDOR/$TARBALL" ] || [ "$(sha "$VENDOR/$TARBALL")" != "$TARBALL_SHA256" ]; then
  echo "fetching $URL"
  curl -fsSL -o "$VENDOR/$TARBALL.part" "$URL"
  mv "$VENDOR/$TARBALL.part" "$VENDOR/$TARBALL"
fi
[ "$(sha "$VENDOR/$TARBALL")" = "$TARBALL_SHA256" ] || { echo "sha256 mismatch for $TARBALL" >&2; exit 1; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
tar xjf "$VENDOR/$TARBALL" -C "$TMP" dist/lib/librime.$VERSION.dylib version-info.txt
[ "$(sha "$TMP/dist/lib/librime.$VERSION.dylib")" = "$DYLIB_SHA256" ] || { echo "sha256 mismatch for librime.$VERSION.dylib" >&2; exit 1; }
cp "$TMP/dist/lib/librime.$VERSION.dylib" "$DEST"
cp "$TMP/version-info.txt" "$VENDOR/librime/version-info.txt"
echo "librime $VERSION → $DEST"
