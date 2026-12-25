# macOS 薄壳（InputMethodKit）

- `Sources/main.swift`：`IMKServer` 入口。
- `Sources/SoupInputController.swift`：`IMKInputController`，把按键交给 Rust 内核（`libsoup_ime.a`，C ABI 见 `crates/ime-ffi/include/soup_ime.h`），上屏 / 设预编辑。
- `Sources/CandidateWindow.swift`：不抢焦点的 `NSPanel`，内容是内核渲染好的 BGRA 位图（Retina 按 backingScaleFactor 渲染）。
- `Sources/KeyMap.swift`：macOS 键码 → X11 keysym；`flagsChanged` 也交给 Rime，所以“单击 Shift 切中英”与其他平台一致。
- `Info.plist`：只注册**一个**输入模式，避免出现多个重复的输入源条目。

```bash
platform/macos/build.sh      # 产物：platform/macos/build/SoupIME.app（ad-hoc 签名）
```

安装（手动，构建脚本不会做）：复制到 `~/Library/Input Methods/`，注销重登，在“系统设置 → 键盘 → 输入法”添加“Soup 输入法”。
日文词典随 bundle 放在 `Resources/rime/data/japanese/`（连同许可证文件），启动时同步到用户目录。Rime 用户目录为
`~/Library/Application Support/SoupIME/rime`（首次运行从 bundle 复制共享配置），不与鼠须管的 `~/Library/Rime` 共用。
librime 是随 app 打包的官方 release（`Contents/Frameworks/librime.1.dylib`，1.18.0，由 `scripts/fetch-librime-macos.sh` 获取并校验 sha256，`build.sh` 取本机架构并重新 ad-hoc 签名），不依赖鼠须管；启动时日志（`~/Library/Logs/SoupIME/soup-ime.log`）会写一行 `librime <版本> from <路径>`。开发时可用 `SOUP_RIME_LIB` 覆盖。

## 原生输入回归

先安装当前构建并选中 Soup 全拼。运行以下命令会短暂打开测试窗口，通过自己的 `NSTextInputContext` 发送合成按键，检查数字选词、含数字的英文输入、Tab 和后续组字。不向其他应用发送按键。窗口失去焦点或未启用 Soup 时会中止。

```sh
swiftc platform/macos/tools/test-input.swift -o platform/macos/build/test-input
platform/macos/build/test-input
```

安装后如需验证默认隐私设置，可对比测试前后旧版 `~/Library/Logs/SoupIME/latency.log` 的文件大小与修改时间。未配置 `latency_log` 时，该文件应保持不变或继续不存在。
