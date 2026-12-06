import Cocoa

/// 持有 Rust 内核实例（全进程一份）。初始化（含首次部署、编译词库）放在后台线程，
/// 完成前 `engine` 为 nil，控制器把按键原样交还给应用，不会卡住打字。
final class SoupCore {
    static let shared = SoupCore()
    private(set) var engine: OpaquePointer?

    static let home = FileManager.default.homeDirectoryForCurrentUser
    static var rimeUserDir: URL { home.appendingPathComponent("Library/Application Support/SoupIME/rime", isDirectory: true) }
    static var logDir: URL { home.appendingPathComponent("Library/Logs/SoupIME", isDirectory: true) }

    func start() {
        DispatchQueue.global(qos: .userInitiated).async {
            let t0 = Date()
            if let src = Bundle.main.resourceURL?.appendingPathComponent("rime", isDirectory: true).path {
                let n = soup_install_shared_config(src, Self.rimeUserDir.path)
                if n < 0 { Log.error("install shared config") } else { Log.write("installed \(n) config file(s) into \(Self.rimeUserDir.path)") }
            }
            let mock = ProcessInfo.processInfo.environment["SOUP_MOCK"] == "1"
            guard let e = soup_engine_new(nil, mock) else {
                Log.error("engine init")
                return
            }
            if !soup_engine_set_latency_log(e, Self.logDir.appendingPathComponent("latency.log").path) {
                Log.error("open latency log")
            }
            if let d = soup_rime_describe() {
                Log.write(String(cString: d))
                soup_string_free(d)
            }
            let ms = Int(Date().timeIntervalSince(t0) * 1000)
            DispatchQueue.main.async {
                self.engine = e
                Log.write("engine ready in \(ms) ms")
            }
        }
    }
}

/// 简单的文件日志：~/Library/Logs/SoupIME/soup-ime.log（同时写 NSLog）。
enum Log {
    private static let queue = DispatchQueue(label: "soup-ime.log")
    private static let fmt: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.timeZone = .current   // 本地时间（带时区偏移）
        return f
    }()

    static func write(_ msg: String) {
        NSLog("soup-ime: %@", msg)
        queue.async {
            let dir = SoupCore.logDir
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let url = dir.appendingPathComponent("soup-ime.log")
            let line = "\(fmt.string(from: Date())) \(msg)\n"
            if let h = try? FileHandle(forWritingTo: url) {
                h.seekToEndOfFile()
                h.write(line.data(using: .utf8)!)
                try? h.close()
            } else {
                try? line.data(using: .utf8)!.write(to: url)
            }
        }
    }

    static func error(_ what: String) {
        let msg = soup_last_error().map { p -> String in
            defer { soup_string_free(p) }
            return String(cString: p)
        } ?? "unknown error"
        write("\(what) failed: \(msg)")
    }
}
