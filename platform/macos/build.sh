#!/usr/bin/env bash
# 构建 SoupIME.app（只构建，不安装；安装见 install.sh）。
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

cargo build --manifest-path "$ROOT/Cargo.toml" -p ime-ffi --release
"$ROOT/scripts/fetch-librime-macos.sh"

APP="$HERE/build/SoupIME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Frameworks" "$APP/Contents/Resources/rime" "$APP/Contents/Resources/licenses/librime"
cp "$HERE/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT"/rime/*.yaml "$APP/Contents/Resources/rime/"
# 词典数据（受管文件，放在 rime/data/<name>/，启动时同步到用户目录）；许可证文件一起带上
for d in "$ROOT"/data/*/; do
  name="$(basename "$d")"
  mkdir -p "$APP/Contents/Resources/rime/data/$name"
  # data/symbols 没有 yaml（符号表编进二进制），只带许可证与说明
  for f in "$d"*.yaml "$d"LICENSE* "$d"NOTICE.md; do
    [ -e "$f" ] && cp "$f" "$APP/Contents/Resources/rime/data/$name/"
  done
done
cp "$ROOT/LICENSE" "$ROOT/THIRD_PARTY.md" "$APP/Contents/Resources/"

# 打包 librime（官方 release，固定版本）：只取本机架构那一份，重新 ad-hoc 签名；它只依赖系统的 libSystem / libc++，
# 其余依赖都静态链接在里面，所以不需要改 install_name / rpath（id 已是 @rpath/librime.1.dylib，ime-core 按绝对路径 dlopen）。
ARCH="$(uname -m)"
LIBRIME_SRC="$HERE/vendor/librime/lib/librime.1.dylib"
if lipo -archs "$LIBRIME_SRC" | grep -qw "$ARCH"; then
  lipo "$LIBRIME_SRC" -thin "$ARCH" -output "$APP/Contents/Frameworks/librime.1.dylib"
else
  cp "$LIBRIME_SRC" "$APP/Contents/Frameworks/librime.1.dylib"
fi
install_name_tool -id @rpath/librime.1.dylib "$APP/Contents/Frameworks/librime.1.dylib" 2>/dev/null || true
codesign --force --sign - "$APP/Contents/Frameworks/librime.1.dylib" >/dev/null
# 依赖检查：除系统库外不允许有别的动态依赖（更不能是鼠须管 / Homebrew）
if otool -L "$APP/Contents/Frameworks/librime.1.dylib" | tail -n +2 | awk '{print $1}' | grep -vE '^(/usr/lib/|/System/|@rpath/librime\.1\.dylib)'; then
  echo "unexpected dependency in bundled librime" >&2; exit 1
fi
cp "$ROOT"/third_party/librime-macos/* "$APP/Contents/Resources/licenses/librime/"

ICON_CACHE="$HERE/build/soup.tiff"
[ -f "$ICON_CACHE" ] || swift "$HERE/tools/make_icon.swift" "$ICON_CACHE" >/dev/null
cp "$ICON_CACHE" "$APP/Contents/Resources/soup.tiff"
# 输入法菜单的本地化名字（没有的话菜单会显示 wang.nekotail.inputmethod.SoupIME.Hans）
for d in "$HERE"/Resources/*.lproj; do
  [ -d "$d" ] || continue
  cp -R "$d" "$APP/Contents/Resources/"
done

swiftc -O -module-name SoupIME \
  -import-objc-header "$ROOT/crates/ime-ffi/include/soup_ime.h" \
  "$HERE"/Sources/*.swift \
  -L "$ROOT/target/release" -lsoup_ime \
  -framework Cocoa -framework InputMethodKit \
  -o "$APP/Contents/MacOS/SoupIME"

codesign --force --sign - "$APP" >/dev/null
echo "built $APP"
