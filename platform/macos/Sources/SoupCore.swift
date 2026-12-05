import Cocoa

/// 持有 Rust 内核实例（全进程一份）。
final class SoupCore {
    static let shared = SoupCore()
    private(set) var engine: OpaquePointer?

    static var rimeUserDir: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/SoupIME/rime", isDirectory: true)
    }

    /// 首次运行把 bundle 里的共享 Rime 配置复制到用户目录（已存在的文件不覆盖）。
    func installDefaultConfig() {
        let fm = FileManager.default
        guard let src = Bundle.main.resourceURL?.appendingPathComponent("rime", isDirectory: true),
              let files = try? fm.contentsOfDirectory(at: src, includingPropertiesForKeys: nil) else { return }
        try? fm.createDirectory(at: Self.rimeUserDir, withIntermediateDirectories: true)
        for f in files where f.pathExtension == "yaml" {
            let dst = Self.rimeUserDir.appendingPathComponent(f.lastPathComponent)
            if !fm.fileExists(atPath: dst.path) { try? fm.copyItem(at: f, to: dst) }
        }
    }

    func start() {
        let mock = ProcessInfo.processInfo.environment["SOUP_MOCK"] == "1"
        engine = soup_engine_new(nil, mock)
        if engine == nil {
            let msg = soup_last_error().map { p -> String in defer { soup_string_free(p) }; return String(cString: p) } ?? "unknown"
            NSLog("soup-ime: engine init failed: %@", msg)
        }
    }
}
