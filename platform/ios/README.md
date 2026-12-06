# iOS 薄壳（最后做）

- 形态：Custom Keyboard Extension（`UIInputViewController`），UIKit 宿主。
- 内核：`ime-core` + `ime-render` 编成 `staticlib`（aarch64-apple-ios），librime 需要随包静态编译
  （参考 [仓输入法 Hamster](https://github.com/imfuxiao/Hamster) 的 librime 构建）。
- 约束：键盘扩展内存上限很紧（几十 MB 量级），词库需预编译、按需 mmap；不能用 GPU 框架，候选栏同样走 CPU 位图。
- 配置：同一份 `rime/`，通过 App Group 共享给扩展；同步用 Rime `sync_dir`（iCloud Drive / Gitea）。
- 系统限制：密码框、电话键盘会强制切回系统键盘，无法改变。
