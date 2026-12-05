#!/usr/bin/env bash
# 构建 SoupIME.app（只构建，不安装）。
#   platform/macos/build.sh            # release
#   安装（手动）：cp -R platform/macos/build/SoupIME.app ~/Library/Input\ Methods/ 然后注销重登，
#                在“系统设置 → 键盘 → 输入法”里添加“Soup 输入法”。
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

swiftc -O -module-name SoupIME \
  -import-objc-header "$ROOT/crates/ime-ffi/include/soup_ime.h" \
  "$HERE"/Sources/*.swift \
  -L "$ROOT/target/release" -lsoup_ime \
  -framework Cocoa -framework InputMethodKit \
  -o "$APP/Contents/MacOS/SoupIME"

codesign --force --sign - "$APP" >/dev/null
echo "built $APP"
