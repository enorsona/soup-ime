# soup-ime · Arch Linux / Hyprland

一个独立的 Rust 输入法守护进程 `soup-ime-wayland`，**不用 fcitx5，也不用 ibus**。

- 走 Wayland 原生协议：输入法侧用 `zwp_input_method_v2`，应用侧用 `text-input-v3`（由合成器转接），没处理的按键经 `zwp_virtual_keyboard_v1` 转发。
- 候选窗用 `zwp_input_popup_surface_v2` 原生绘制（tiny-skia + cosmic-text 画位图，wl_shm 提交），由合成器贴在光标旁边，并按 `preferred_buffer_scale` 画 HiDPI。没有 WebView。
- 引擎是系统的 librime（pacman 包 `librime`，运行时 dlopen `librime.so.1`），方案和词典是 soup-ime 自带的那一套（`/usr/share/soup-ime/rime`）。
- 支持 Hyprland、sway 及其他 wlroots 系合成器。KDE Plasma 6 也实现了这组协议，但没有测过。

## 安装

```sh
sudo pacman -S --needed librime noto-fonts-cjk     # 依赖（noto-fonts-cjk 可换成别的中日文字体）
sudo pacman -U soup-ime-0.1.0-1-x86_64.pkg.tar.zst
```

**先停掉 fcitx5 / ibus。** 同一个 seat 上只能有一个 input-method-v2 输入法，后启动的那个会收到 `unavailable` 并退出。
- 把 `exec-once = fcitx5 …`（或 ibus）从 hyprland.conf 里删掉。
- 删掉为 fcitx5 设过的 `GTK_IM_MODULE`、`QT_IM_MODULE`、`XMODIFIERS`、`SDL_IM_MODULE` 环境变量（`hyprland.conf` 的 `env =`，或 `~/.config/environment.d/`、`/etc/environment`）。
  这样 GTK / Qt 会走 Wayland 原生的 text-input-v3。

## 启动（二选一）

**A. Hyprland 直接启动（推荐）**：在 `~/.config/hypr/hyprland.conf` 加一行

```
exec-once = soup-ime-wayland
```

**B. systemd 用户服务**：需要会话启动了 `graphical-session.target`（例如用 uwsm 启动 Hyprland）。

```sh
systemctl --user enable --now soup-ime.service
journalctl --user -u soup-ime -f        # 看日志
```

**第一次启动要部署词库**，会花十几秒到一分钟。部署完日志里会出现 `soup-ime-wayland ready`，这之前按键照常进应用。之后的启动只要不到 1 秒。

## 用法（和 macOS 版一致）

| 操作 | 按键 |
|---|---|
| 中 / 英切换 | 单击 Shift |
| 中 / 日切换 | Alt+Shift（只按这两个键，松开时切换），或 Ctrl+Shift+Space |
| 翻页 | `-` / `=`（日文里 `-` 是长音，下一页用 `=`，JIS 上 `^`，有候选时生效） |
| 选词 | 1–9，空格选第一个 |
| 取消 | Esc |

- 中文方案按 **US** 布局解释按键，日文方案按 **JIS** 布局解释，不跟系统布局走。例如 JIS 键盘在中文方案下，`0` 右边那个键是 `=`（翻页）。
  如需修改，在 `~/.config/soup-ime/soup-ime.toml` 里写：
  ```toml
  [layouts]
  chinese = "us"
  japanese = "jp"
  ```
- 不做整词纠错；末音节补全（gongne / gongnen → 功能）；单字母首位固定（s → 是、d → 的……，表在 `soup_initials.yaml`），单字母不出英文；
  中日首屏首个英文候选用 3 选择（母语候选不足两项时跳号）；指名符号固定在第 5 位（youjiantou → →）。
- 密码框（应用声明 password / pin，或 hidden / sensitive 提示）自动直通，不进输入法。
- 引擎吃掉的键（比如组字时按住 BackSpace）由守护进程按合成器给的重复速率自己重复。

## 文件位置

| 用途 | 位置 |
|---|---|
| 程序 | `/usr/bin/soup-ime-wayland` |
| 方案与词典（只读，受管） | `/usr/share/soup-ime/rime/` |
| Rime 用户目录（部署结果、用户词频） | `~/.local/share/soup-ime/rime/` |
| 自己的配置 | `~/.config/soup-ime/soup-ime.toml`（可选：主题、布局、日志） |
| 控制 socket | `$XDG_RUNTIME_DIR/soup-ime.sock` |

每次启动时把 `/usr/share/soup-ime/rime` 同步进用户目录：受管文件内容不同才覆盖；**`*.custom.yaml` 永远不会被覆盖**，
个人定制写在 `default.custom.yaml`、`soup_pinyin.custom.yaml`、`soup_initials.custom.yaml` 等补丁文件里。
用户目录不和别的 Rime 前端共用（避免抢 LevelDB 锁）。

控制 socket（不在按键热路径上）：

```sh
echo status     | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock   # soup_pinyin	拼音	native
echo schema soup_japanese | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock   # 切换成功后清空当前组字
echo candidates | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock
echo latency    | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock
echo quit       | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock
```

## 大写选词与按键保护

在拼音或日文模式下，用 Shift 加字母或 Caps Lock 以大写开头输入，进入当前单词的英文选词。第 1 项保留原文，后续项提供英文补全。数字选词，方向键移动后按空格确认，回车提交原文，Esc 取消。单击 Shift 仍切换直通模式。

输入法在失焦时补发已转发键的松开事件，并过滤重复按下。输入法内部只对字母、删除和方向键启动长按重复。直接转发给应用的按键仍遵循应用的长按规则。

## 已知限制

- **X11 / XWayland 应用不能输入**：input-method-v2 只服务 Wayland 原生客户端。XWayland 里的窗口需要 XIM（fcitx5/ibus 才提供）。
- **不支持 text-input-v3 的应用不能输入**（只能收到原始按键）：
  - Chromium / Chrome / Electron（VS Code、Obsidian、Discord 等）要以 Wayland 模式运行并开启 IME：
    `--ozone-platform=wayland --enable-wayland-ime --wayland-text-input-version=3`（较旧版本只认 text-input-v1，Hyprland 也支持 v1，但未测试）。
  - 只实现 text-input-v1/v2 或完全不实现的工具包与终端（部分 SDL / GLFW 游戏、旧版 Qt5 应用等）。
  - GTK3/GTK4、Qt 6、Firefox、foot、kitty、Alacritty（winit）都支持 text-input-v3。
- 和 fcitx5 / ibus 不能同时运行。
- 候选窗不能用鼠标点选；没有托盘图标（状态用控制 socket 查询）。
- 只在 headless sway（wlroots）里做过自动化端到端测试，还没有在真机 Hyprland 上测过。

## 卸载

```sh
systemctl --user disable --now soup-ime.service 2>/dev/null   # 如果用了方式 B
# 删掉 hyprland.conf 里的 exec-once = soup-ime-wayland（如果用了方式 A）
sudo pacman -R soup-ime
rm -rf ~/.local/share/soup-ime ~/.config/soup-ime             # 可选：用户词频与配置
```

## 从源码构建

```sh
platform/linux/build-pkg.sh            # 普通用户运行；产物在 dist-artifacts/arch/
```

需要 `base-devel`、`cargo`、`librime`、`libxkbcommon`、`xkeyboard-config`。
端到端测试脚本在 `platform/linux/tests/`：在 headless sway 里启动守护进程和一个 text-input-v3 测试窗口，用标准 keymap 的虚拟键盘打字并检查预编辑、上屏、候选和转发。

安装 `sway` 和 `socat` 后，可在隔离的临时会话里验证 Tab 提交英文及控制通道切换方案时清空组字。

```sh
cargo build --locked --release -p ime-wayland --bins --examples
platform/linux/stage.sh "$PWD/target/stage"
SOUP_IME_DATA="$PWD/target/stage/usr/share/soup-ime/rime" platform/linux/tests/test-composition.sh
```
