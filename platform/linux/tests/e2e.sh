#!/bin/bash
# headless sway 里跑 soup-ime-wayland + ti_probe，场景从 stdin 读入（每行一组按键，ctl:<命令> 查询控制 socket，shot:<名字> 截图）。
# 普通用户运行，需要 sway、socat（截图需要 grim）。例：
#   cargo build --release -p ime-wayland --bins --examples
#   platform/linux/stage.sh /tmp/stage
#   SOUP_IME_DATA=/tmp/stage/usr/share/soup-ime/rime platform/linux/tests/e2e.sh   # 或 DAEMON=<解包后的>/usr/bin/soup-ime-wayland（自动找 ../share/soup-ime/rime）
#   < platform/linux/tests/scenario-zh-ja.txt
# 环境变量：KB_LAYOUT（虚拟键盘布局，默认 us）、SCALE（输出缩放）、PURPOSE=password（测试密码框）
# 注意：只结束自己启动的进程；用独立的 HOME 与 XDG_RUNTIME_DIR（$E2E_HOME，默认 /tmp/soup-e2e-home），不碰真实用户目录。
set -u
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
B=${B:-$ROOT/target/release}
export XDG_RUNTIME_DIR=${E2E_RUNTIME:-/tmp/soup-e2e-xdg}; mkdir -p $XDG_RUNTIME_DIR; chmod 700 $XDG_RUNTIME_DIR
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
export HOME=${E2E_HOME:-/tmp/soup-e2e-home}
mkdir -p $HOME/.config/sway
printf 'output HEADLESS-1 resolution 1280x720 scale %s\ninput * xkb_layout %s\n' "${SCALE:-1}" "${SYS_LAYOUT:-us}" > $HOME/.config/sway/config
LOG=${E2E_LOG:-/tmp/soup-e2e}; mkdir -p "$LOG"; : > $LOG/probe.log
rm -f $XDG_RUNTIME_DIR/wayland-* $XDG_RUNTIME_DIR/soup-ime.sock
sway -c $HOME/.config/sway/config >$LOG/sway.log 2>&1 &
SWAY_PID=$!
trap 'kill $PROBE_PID $IME_PID $SWAY_PID 2>/dev/null' EXIT
PROBE_PID= IME_PID=
for i in $(seq 50); do ls $XDG_RUNTIME_DIR/wayland-* >/dev/null 2>&1 && break; sleep 0.1; done
export WAYLAND_DISPLAY=$(basename $(ls $XDG_RUNTIME_DIR/wayland-? | head -1))
SOUP_IME_DATA=${SOUP_IME_DATA:-} env ${DAEMON_ENV:-} ${DAEMON:-$B/soup-ime-wayland} >$LOG/ime.log 2>&1 &
IME_PID=$!
for i in $(seq 600); do grep -q "ready; control" $LOG/ime.log && break; sleep 0.2; done
PROBE_PURPOSE=${PURPOSE:-} $B/examples/ti_probe listen >>$LOG/probe.log 2>&1 &
PROBE_PID=$!
sleep 0.8
while read -r line; do
  [ -z "$line" ] && continue
  echo "### $line" >> $LOG/probe.log
  case "$line" in
    shot:*) grim "${SHOT_DIR:-/tmp}/${line#shot:}.png" ;;
    ctl:*) r=$(printf '%s\n' "${line#ctl:}" | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock | tr '\n' '|'); echo "ctl> $r" >> $LOG/probe.log ;;
    *) PROBE_LAYOUT=${KB_LAYOUT:-us} $B/examples/ti_probe type $line; sleep 0.3 ;;
  esac
done
sleep 0.3
cat $LOG/probe.log
echo "--- ime.log"; grep -v '^$' $LOG/ime.log | tail -5
