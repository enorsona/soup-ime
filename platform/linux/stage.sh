#!/usr/bin/env bash
# 把 soup-ime（Wayland 守护进程 + 方案/词典 + 许可证 + systemd 用户服务）装进 DESTDIR。
# PKGBUILD 的 package() 用它；也可以手动：platform/linux/stage.sh /tmp/stage
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
DEST="${1:?usage: stage.sh DESTDIR}"
PREFIX="${PREFIX:-/usr}"
BIN="${BIN:-$ROOT/target/release/soup-ime-wayland}"

install -Dm755 "$BIN" "$DEST$PREFIX/bin/soup-ime-wayland"

# 方案与词典（受管文件）：守护进程启动时同步到 ~/.local/share/soup-ime/rime，*.custom.yaml 永不覆盖
SHARE="$DEST$PREFIX/share/soup-ime/rime"
install -Dm644 -t "$SHARE" "$ROOT"/rime/*.yaml
for d in "$ROOT"/data/*/; do
  name="$(basename "$d")"
  for f in "$d"*.yaml "$d"LICENSE* "$d"NOTICE.md; do
    [ -e "$f" ] && install -Dm644 -t "$SHARE/data/$name" "$f"
  done
done

install -Dm644 "$HERE/soup-ime.service" "$DEST$PREFIX/lib/systemd/user/soup-ime.service"
install -Dm644 "$ROOT/LICENSE" "$DEST$PREFIX/share/licenses/soup-ime/LICENSE"
install -Dm644 "$ROOT/THIRD_PARTY.md" "$DEST$PREFIX/share/licenses/soup-ime/THIRD_PARTY.md"
install -Dm644 "$HERE/README.md" "$DEST$PREFIX/share/doc/soup-ime/README.md"
install -Dm644 "$HERE/hyprland.conf.example" "$DEST$PREFIX/share/doc/soup-ime/hyprland.conf.example"
echo "staged into $DEST$PREFIX"
