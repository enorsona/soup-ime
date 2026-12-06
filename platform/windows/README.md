# Windows 薄壳（计划）

参考 [小狼毫 Weasel](https://github.com/rime/weasel) 的结构：

- **TSF 文本服务 DLL**（COM，`ITfTextInputProcessorEx` + `ITfKeyEventSink` + composition）：被加载进每一个应用进程，
  只做按键转发与 composition 更新，体积和依赖越小越好。
- **候选窗服务进程**（`soup-ime-server.exe`）：常驻，持有 librime 与 `ime-render`，候选窗用分层窗口
  （`UpdateLayeredWindow`，直接吃内核输出的预乘 BGRA）。DLL 与服务进程之间用命名管道，消息尽量小。
- 内核通过 `ime-ffi`（或直接 Rust `windows` crate 写 DLL）复用，切换键、标点、主题与其他平台一致。
- 安装：注册 TSF profile（`ITfInputProcessorProfileMgr`），只注册一个 profile，语言 zh-Hans。

风险点：DLL 跑在别人的进程里（沙盒应用、UWP/AppContainer 的权限），跨进程延迟需要实测打点。
