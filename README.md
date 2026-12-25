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
- **librime 运行时加载**：用 `libloading` + `rime_get_api`，不需要 librime 头文件。macOS 上 app 自带官方 release 的 librime（`Contents/Frameworks/librime.1.dylib`，固定 1.18.0 + sha256，见 `scripts/fetch-librime-macos.sh`），**不依赖鼠须管**；开发时可用环境变量 `SOUP_RIME_LIB` 或 `[rime] library` 覆盖。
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
| `rime/` | 四端共享 Rime 配置：自带 `default.yaml`，原创方案 `soup_pinyin`（全拼，默认）、`soup_japanese`、`soup_t9`（九宫格），统一标点；`soup_initials.yaml` 单字母首选字 | ✅ 全拼、日文、九宫格端到端测试通过 |
| `crates/soup-dictgen` + `scripts/gen-*.sh` | 生成日文词典（Mozc）、全拼词典（jieba + pinyin-data，全是 MIT）、英文词典（SCOWL）、指名符号表（CLDR + Mozc），固定 commit + sha256 | ✅ |
| `data/japanese/` | 生成好的日文词典 + 许可证/来源说明 | ✅ 33 MB |
| `data/pinyin/` | 生成好的全拼词典（49.4 万条）+ 许可证/来源说明 | ✅ 14.7 MB |
| `data/english/` | 英文单词词典（SCOWL 10–60 级，8.9 万词）+ 许可证/来源说明 | ✅ 2.0 MB |
| `data/symbols/` | 指名符号表（编进 ime-core）+ 许可证/来源说明 | ✅ 49 KB |
| `eval/` | 全拼 / 九宫格评测集（155 条）与结果 | ✅ |

## 许可

- 代码、`rime/` 下的方案与配置、词典生成器：**MIT**（`LICENSE`，Copyright (c) 2026 Syllaris）。
- `data/japanese/soup_japanese.dict.yaml`：Mozc 开源词典的衍生物，随带 BSD-3-Clause / IPAdic（NAIST·ICOT）/ 冲绳词典（公共领域）声明，**再分发必须附带 `data/japanese/LICENSE.mozc`**，详见 `data/japanese/NOTICE.md`。
- `data/pinyin/soup_pinyin.dict.yaml`：由 jieba（MIT）+ mozillazg/pinyin-data（MIT，读音取自 Unicode Unihan）+ mozillazg/phrase-pinyin-data（MIT）生成，三份许可证原文都随带。
- `data/english/soup_english.dict.yaml`：SCOWL 衍生物（宽松许可，原文 `data/english/LICENSE.scowl`）。
- `data/symbols/soup_symbols.tsv`：Unicode CLDR zh 注释（Unicode License V3）+ Mozc `symbol.tsv`（BSD-3）+ 本项目补充（MIT），原文在 `data/symbols/`。
- **不含任何 copyleft 内容**：不再使用朙月拼音 / rime-prelude（LGPL-3.0）；CC-CEDICT、Zdic 等 CC BY-SA 来源有意排除（见 `data/pinyin/NOTICE.md`）。
- macOS app 自带官方 release 的 librime 1.18.0（BSD-3-Clause，静态链接的 Boost / LevelDB / yaml-cpp / spdlog / OpenCC / marisa-trie（选 BSD-2）等也都是宽松许可，原文在 `third_party/librime-macos/`）。不再依赖鼠须管，也不读它的任何文件。
- 完整清单见 `THIRD_PARTY.md`。

## 路线图

1. **Linux + macOS**（当前）：Linux 解决 dux/Hyprland 下候选框延迟；macOS 解决切换别扭（系统里只留一个输入源）。
   - Linux：xkbcommon 键位映射、按键重复、密码框自动英文、双缓冲 shm 池、fractional scale、Hyprland 实测与延迟对比 fcitx5。
   - macOS：安装实测、Option+Shift 映射到 Rime 切换键、菜单图标、多显示器坐标。
2. **Windows**：TSF COM DLL + 独立候选窗进程（参考小狼毫），共用 `ime-ffi`。
3. **iOS**（排到最后）：键盘扩展（参考仓输入法），在内存上限内跑 librime + CPU 渲染。先优化内存：词典表和 prism 都是 mmap 只读映射，可以按需裁剪词表（`--min-freq`）；九宫格方案（`soup_t9`）和 `ime-core::t9` 的音节选择栏就是为它准备的。

## 构建

前置：Rust（rustup stable）。macOS：`scripts/fetch-librime-macos.sh` 会下载并校验官方 librime（`build.sh` / `install.sh` 会自动调用），不需要 Homebrew 或鼠须管；Linux 装系统的 `librime`。

```bash
cargo build --workspace
cargo test  --workspace          # 找不到 librime 时端到端测试会打印 SKIP 并跳过

# 渲染示例候选窗
cargo run -p ime-render --example render_sample -- target/candidates.png

# 终端里打字（项目内沙盒 ./sandbox/rime-user，不碰 ~/Library/Rime）
cargo run -p soup-cli -- 'nihao{space}zhongwen{1}[' --bench 200
cargo run -p soup-cli -- --mock nihao{space}   # 不加载 librime

# 全拼 / 九宫格：终端里试、跑评测集
cargo run -p soup-cli -- --schema soup_pinyin nihao
cargo run -p soup-cli -- --t9 64426                         # 九宫格：列出拼音音节选项、切分和前几个候选
cargo run --release -p soup-cli -- --eval eval/cases.tsv --mode pinyin   # 或 --mode t9

# 重新生成词典（从固定版本的上游数据，可复现；仓库里已提交生成结果，通常不需要）
scripts/gen-japanese-dict.sh
scripts/gen-pinyin-dict.sh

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

- **受管文件**（`default.yaml`、`soup_pinyin.schema.yaml`、`soup_t9.schema.yaml`、`soup_japanese.schema.yaml`、`soup_punctuation.yaml`、各词典……）：内容不同就覆盖，**不要手工编辑**；
- **`*.custom.yaml`**（如 `default.custom.yaml`，也可以给某个方案写 `soup_pinyin.custom.yaml`）：这是 Rime 约定的个人补丁文件。soup-ime **只在它不存在时**创建一份桩文件（只有注释和 `patch: {}`），**之后永远不会覆盖**——代码里就是按文件名后缀判断，并有单元测试覆盖（`install_never_overwrites_custom_yaml`）。
- 想改页大小、快捷键、换方案等：在 `default.custom.yaml` 的 `patch:` 下追加即可，例如 `menu/page_size: 9`。它补丁的对象是 soup-ime 受管的 `default.yaml`。
- 桩文件只创建一次；以后 soup-ime 更新了桩文件模板，已有的不会变——需要的话删掉旧的让它重建。

### macOS 试用

1. `platform/macos/install.sh`（会构建、复制到 `~/Library/Input Methods/SoupIME.app` 并注册输入源）。
2. 注销并重新登录。
3. 系统设置 → 键盘 → 输入法 → 编辑… → “+” → 简体中文 → **Soup 输入法** → 添加。
4. 首次切到它时会在后台部署 Rime（编译全拼词库几秒、日文词库约 5–10 秒），期间按键直接交给应用。

按键：数字/空格选词；有候选时翻页：中文模式下按 US/ABC 布局解释物理键，`-` 上一页、`=` 或 `+` 下一页（JIS 键盘上 0 右边第二颗是 '=' 的位置）；日文模式按 JIS 布局解释（键帽上的 '-' '^' 等与 JIS 一致，`-` 是长音不翻页，有候选时用 `=` / `+` / `^` / `~` 下一页）。Esc 取消；单击 Shift 切中英；`Ctrl+Shift+Space` 或 **Option+Shift**（只按这两个修饰键，松开时切换，中间按过别的键则不切换）在全拼和日文之间切换；`Ctrl+Shift+T` 进入九宫格。全拼关闭自动纠错。全拼无声调，ü 写 `v`（nv、lv），支持整句、`nh`→你好、`gong'n`/`gongne`/`gongnen`→功能 这样的简拼与末音节前缀补全（只把最后一个音节当前缀，例如 ne→neng；不是把整词改成另一个词）和用户词频学习。
单字母输入时不给英文候选；每个声母有一个固定的首选字（s→是、d→的、w→我…，表在 `rime/soup_initials.yaml`，个人覆盖写 `soup_initials.custom.yaml`，不受用户词频学习影响）。
中文 / 日文模式下直接打英文单词会给英文候选（SCOWL 词表；拼音拼不成像样的词时英文靠前，好的中文/日文候选不会被抢首位；≥5 个字母给前缀补全，如 compu → computer）。
输入串拼出符号名时（`youjiantou` 右箭头、`yuedengyu` 约等于、日文 `yajirushi` やじるし），第 5 个候选固定是该符号（→ ≈ →），按 5 上屏。

在全拼或日文模式下以大写字母开头可以直接组英文单词。数字对应候选时仍然选词（如 `Compu4` → `Computer`），没有对应候选时则保留数字（如 `HTTP2`、`Win9`）。继续输入数字和字母可以组成完整标识符，回车提交原文。Tab 会先提交英文，再交给当前应用。

macOS 将启动和错误信息写入 `~/Library/Logs/SoupIME/soup-ime.log`。输入延迟默认只在内存中统计。如需写入文件，可在 `soup-ime.toml` 顶层设置 `latency_log` 为新文件的绝对路径。默认每 200 键追加一次各阶段样本数、p50、p95 和最大耗时，不记录按键值或时间戳。移除配置后重启输入法即可关闭。旧版的 `~/Library/Logs/SoupIME/latency.log` 可能包含历史按键，升级会保留该文件，请勿随诊断材料分享。

Rime 用户目录：`~/Library/Application Support/SoupIME/rime`（不碰 `~/Library/Rime` 和鼠须管）。

环境变量：`SOUP_RIME_LIB`（librime 路径）。
配置文件 `soup-ime.toml`（macOS：`~/Library/Application Support/SoupIME/`，Linux：`~/.config/soup-ime/`），字段见 `crates/ime-core/src/config.rs`。
