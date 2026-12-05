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
# 词典数据（受管文件，放在 rime/data/<name>/，启动时同步到用户目录）；许可证文件一起带上
for d in "$ROOT"/data/*/; do
  name="$(basename "$d")"
  mkdir -p "$APP/Contents/Resources/rime/data/$name"
  cp "$d"*.yaml "$d"LICENSE* "$d"NOTICE.md "$APP/Contents/Resources/rime/data/$name/"
done
cp "$ROOT/LICENSE" "$ROOT/THIRD_PARTY.md" "$APP/Contents/Resources/"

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
