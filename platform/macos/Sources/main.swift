import Cocoa
import InputMethodKit

// IMK 入口：注册连接名，常驻运行。所有输入逻辑都在 Rust 内核（libsoup_ime.a）里。
let connectionName = Bundle.main.infoDictionary?["InputMethodConnectionName"] as? String
    ?? "wang.nekotail.inputmethod.SoupIME_Connection"
let server = IMKServer(name: connectionName, bundleIdentifier: Bundle.main.bundleIdentifier)

Log.write("starting \(Bundle.main.bundlePath)")
SoupCore.shared.start()
NSApplication.shared.run()
