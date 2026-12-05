#!/usr/bin/env bash
# 构建 SoupIME.app（只构建，不安装；安装见 install.sh）。
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

cargo build --manifest-path "$ROOT/Cargo.toml" -p ime-ffi --release

APP="$HERE/build/SoupIME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/rime"
cp "$HERE/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT"/rime/*.yaml "$APP/Contents/Resources/rime/"
# 日文方案（scripts/fetch-rime-japanese.sh 下载，未下载则跳过）
if compgen -G "$ROOT/rime/vendor/rime-japanese/*.yaml" >/dev/null; then
  mkdir -p "$APP/Contents/Resources/rime/vendor/rime-japanese"
  cp "$ROOT"/rime/vendor/rime-japanese/*.yaml "$APP/Contents/Resources/rime/vendor/rime-japanese/"
else
  echo "note: rime/vendor/rime-japanese missing; run scripts/fetch-rime-japanese.sh for Japanese" >&2
fi

ICON_CACHE="$HERE/build/soup.tiff"
[ -f "$ICON_CACHE" ] || swift "$HERE/tools/make_icon.swift" "$ICON_CACHE" >/dev/null
cp "$ICON_CACHE" "$APP/Contents/Resources/soup.tiff"

swiftc -O -module-name SoupIME \
  -import-objc-header "$ROOT/crates/ime-ffi/include/soup_ime.h" \
  "$HERE"/Sources/*.swift \
  -L "$ROOT/target/release" -lsoup_ime \
  -framework Cocoa -framework InputMethodKit \
  -o "$APP/Contents/MacOS/SoupIME"

codesign --force --sign - "$APP" >/dev/null
echo "built $APP"
