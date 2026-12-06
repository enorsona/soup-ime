#!/usr/bin/env bash
# 在 Arch（或 archlinux 容器）里以普通用户构建 soup-ime 的 .pkg.tar.zst。
# 不需要 root，不安装任何东西；产物放到 dist-artifacts/arch/（可用 OUT= 覆盖）。
# 用法：platform/linux/build-pkg.sh [makepkg 额外参数，例如 --nocheck]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
VER="$(sed -n 's/^pkgver=//p' "$HERE/PKGBUILD")"
OUT="${OUT:-$ROOT/dist-artifacts/arch}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
# 包含已跟踪文件的未提交修改（git stash create 不改动工作区）
TREE="$(git -C "$ROOT" stash create 2>/dev/null || true)"
git -C "$ROOT" archive --format=tar.gz --prefix="soup-ime-$VER/" -o "$WORK/soup-ime-$VER.tar.gz" "${TREE:-HEAD}"
cp "$HERE/PKGBUILD" "$WORK/"
( cd "$WORK" && makepkg -f --noconfirm "$@" )
mkdir -p "$OUT"
cp "$WORK"/*.pkg.tar.zst "$OUT/"
ls -la "$OUT"
