# soup-ime

跨平台输入法：**Rust 共享内核 + 各平台原生薄壳**，后端是 [librime](https://github.com/rime/librime)。
目标是在 Linux / macOS / Windows / iOS 上得到同一种手感：同一份 Rime 配置、同一套切换键和标点、同一个候选窗外观，
中文、日文、英文都在一个输入法里切换，不再依赖系统在多个输入法之间来回切。

## 架构

```
┌──────────────────────────── 共享 Rust 内核（只写一次）────────────────────────────┐
│ ime-core   librime FFI（运行时加载） · 按键/预编辑/候选状态机 · 配置 · 延迟打点       │
│ ime-render 候选窗布局 + CPU 渲染（tiny-skia + cosmic-text）→ 预乘 RGBA/BGRA 位图     │
│ ime-ffi    C ABI（soup_ime.h），给非 Rust 的平台壳用                                 │
└──────────────────────────────────────────────────────────────────────────────────┘
        │ Rust 直接调用                 │ C ABI
┌───────┴─────────┐  ┌───────────────┴──┐  ┌──────────────────┐  ┌──────────────────┐
│ Linux           │  │ macOS            │  │ Windows          │  │ iOS              │
│ ime-wayland     │  │ InputMethodKit   │  │ TSF COM DLL      │  │ 键盘扩展          │
│ input-method-v2 │  │ Swift 薄壳        │  │ + 独立候选窗进程   │  │ （最后做）         │
└─────────────────┘  └──────────────────┘  └──────────────────┘  └──────────────────┘
```

- **内核决定一切手感**：方案切换、标点、候选排版、主题都在内核和 `rime/` 里，平台壳只负责收按键、提交文字、贴位图。
- **CPU 渲染而不是 GPUI**：iOS 键盘扩展内存很紧、Windows 的 TSF DLL 会被注入每个进程，GPU 框架都不合适；一个候选窗用 CPU 画足够快（见下方延迟数据）。
- **librime 运行时加载**：用 `libloading` + `rime_get_api`，不需要 librime 头文件；macOS 上直接只读复用鼠须管自带的 `librime.1.dylib`。
- **延迟从第一天就打点**：`key→engine`、`key→preedit`、`key→candidates` 三段，p50/p95/max。

### Linux：为什么能比 fcitx5 / ibus 快

一个进程、一个 calloop 事件循环；按键 → librime → 预编辑/候选 → 画候选窗在同一个回调里同步完成，不经过 D-Bus，没有独立面板进程。
候选窗画在 `zwp_input_popup_surface_v2` 上，由 Hyprland 按光标位置摆放。控制面（状态、切方案、延迟统计）走 Unix socket，不在热路径上，dux 状态栏插件可以从这里读中/英状态。
注意：不要全局设置 `GTK_IM_MODULE` / `QT_IM_MODULE`，让应用走 `text-input-v3`；Chromium/Electron 需要 `--enable-wayland-ime`。

## 目录

| 路径 | 内容 | 状态 |
|---|---|---|
| `crates/ime-core` | librime 绑定、状态机、配置、延迟 | ✅ 可用，macOS 上端到端测试通过 |
| `crates/ime-render` | 候选窗渲染器，`examples/render_sample.rs` 输出 PNG | ✅ 可用 |
| `crates/ime-ffi` | C ABI + `include/soup_ime.h` | ✅ 可用 |
| `crates/soup-cli` | 终端里驱动内核，调试/测延迟 | ✅ 可用 |
| `crates/ime-wayland` | Linux 守护进程（仅在 Linux 上编译真实实现，xkbcommon 键位） | 🚧 可编译（aarch64/x86_64 linux），未在 Hyprland 上实测 |
| `platform/macos` | IMK 输入法 + `build.sh` / `install.sh` / `uninstall.sh` | 🧪 可安装试用 |
| `platform/windows` | TSF 计划 | 📝 README |
| `platform/ios` | 键盘扩展计划 | 📝 README |
| `rime/` | 四端共享 Rime 配置（原创日文方案 `soup_japanese`、中/日/英切换、统一标点） | ✅ 中文、日文端到端测试通过 |
| `crates/soup-dictgen` + `scripts/gen-japanese-dict.sh` | 从 Mozc 开源词典生成日文词典（固定 commit + sha256） | ✅ |
| `data/japanese/` | 生成好的日文词典 + 许可证/来源说明 | ✅ 33 MB |

## 许可

- 代码、`rime/` 下的方案与配置、词典生成器：**MIT**（`LICENSE`，Copyright (c) 2026 Syllaris）。
- `data/japanese/soup_japanese.dict.yaml`：Mozc 开源词典的衍生物，随带 BSD-3-Clause / IPAdic（NAIST·ICOT）/ 冲绳词典（公共领域）声明，**再分发必须附带 `data/japanese/LICENSE.mozc`**，详见 `data/japanese/NOTICE.md`。
- 中文词库（朙月拼音，LGPL-3.0）**不在本仓库**：运行时只读读取鼠须管 / 系统 rime-data。
- 完整清单见 `THIRD_PARTY.md`。

## 路线图

1. **Linux + macOS**（当前）：Linux 解决 dux/Hyprland 下候选框延迟；macOS 解决切换别扭（系统里只留一个输入源）。
   - Linux：xkbcommon 键位映射、按键重复、密码框自动英文、双缓冲 shm 池、fractional scale、Hyprland 实测与延迟对比 fcitx5。
   - macOS：安装实测、Option+Shift 映射到 Rime 切换键、菜单图标、多显示器坐标。
2. **Windows**：TSF COM DLL + 独立候选窗进程（参考小狼毫），共用 `ime-ffi`。
3. **iOS**：键盘扩展（参考仓输入法），在内存上限内跑 librime + CPU 渲染。

## 构建

前置：Rust（rustup stable）。运行时需要 librime：macOS 装了鼠须管即可；Linux 装 `librime`（`/usr/share/rime-data` 提供基础方案）。

```bash
cargo build --workspace
cargo test  --workspace          # 找不到 librime 时端到端测试会打印 SKIP 并跳过

# 渲染示例候选窗
cargo run -p ime-render --example render_sample -- target/candidates.png

# 终端里打字（项目内沙盒 ./sandbox/rime-user，不碰 ~/Library/Rime）
cargo run -p soup-cli -- 'nihao{space}zhongwen{1}[' --bench 200
cargo run -p soup-cli -- --mock nihao{space}   # 不加载 librime

# 重新生成日文词典（从固定版本的 Mozc 数据，可复现；仓库里已提交生成结果，通常不需要）
scripts/gen-japanese-dict.sh

# macOS 输入法：只构建 / 安装到 ~/Library/Input Methods（不需要 sudo）/ 卸载
platform/macos/build.sh
platform/macos/install.sh
platform/macos/uninstall.sh [--purge]

# Linux 守护进程（在 Hyprland 下）
cargo run -p ime-wayland --release
echo status | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock
```

### 配置文件的覆盖规则：个人改动放 `*.custom.yaml`

soup-ime 每次启动会把 `rime/` 和 `data/*/` 同步到 Rime 用户目录：

- **受管文件**（`soup_default.yaml`、`soup_punctuation.yaml`、`soup_japanese.schema.yaml`、日文词典……）：内容不同就覆盖，**不要手工编辑**；
- **`*.custom.yaml`**（如 `default.custom.yaml`、`luna_pinyin_simp.custom.yaml`）：这是 Rime 约定的个人补丁文件。soup-ime **只在它不存在时**创建一份桩文件（里面只有一行 include，引入受管的默认设置），**之后永远不会覆盖**——代码里就是按文件名后缀判断，并有单元测试覆盖（`install_never_overwrites_custom_yaml`）。
- 想改页大小、快捷键、换方案等：在 `default.custom.yaml` 的 `patch:` 下追加即可，例如 `menu/page_size: 9`。保留那行 `__include: soup_default:/patch`，否则 soup-ime 的默认设置不生效。
- 桩文件只创建一次；以后 soup-ime 更新了桩文件模板，已有的不会变——需要的话删掉旧的让它重建。

### macOS 试用

1. `platform/macos/install.sh`（会构建、复制到 `~/Library/Input Methods/SoupIME.app` 并注册输入源）。
2. 注销并重新登录。
3. 系统设置 → 键盘 → 输入法 → 编辑… → “+” → 简体中文 → **Soup 输入法** → 添加。
4. 首次切到它时会在后台部署 Rime（编译日文词库约 5–10 秒），期间按键直接交给应用。

按键：数字/空格选词，`-` `=` 或 `,` `.` 翻页，Esc 取消，单击 Shift 切中英，`Ctrl+Shift+Space` 或 `Option+Shift` 切中/日。
日志：`~/Library/Logs/SoupIME/soup-ime.log`（启动/错误）、`latency.log`（每键一行，每 200 键一段 p50/p95 统计）、Rime 自身日志。
Rime 用户目录：`~/Library/Application Support/SoupIME/rime`（不碰 `~/Library/Rime` 和鼠须管）。

环境变量：`SOUP_RIME_LIB`（librime 路径）、`SOUP_RIME_SHARED`（测试用共享数据目录）。
配置文件 `soup-ime.toml`（macOS：`~/Library/Application Support/SoupIME/`，Linux：`~/.config/soup-ime/`），字段见 `crates/ime-core/src/config.rs`。
