import Cocoa
import InputMethodKit

/// 候选窗：一个无边框、不抢焦点的 NSPanel，内容是内核渲染好的位图。外观逻辑全部在 Rust 侧。
final class CandidateWindow {
    static let shared = CandidateWindow()
    private let panel: NSPanel
    private let imageView = NSImageView()

    private init() {
        panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.cursorWindow)) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        imageView.imageScaling = .scaleNone
        panel.contentView = imageView
    }

    func update(engine: OpaquePointer, client: IMKTextInput) {
        let scale = NSScreen.main?.backingScaleFactor ?? 2
        var w: UInt32 = 0, h: UInt32 = 0
        guard let buf = soup_engine_render_bgra(engine, Float(scale), &w, &h), w > 0, h > 0 else {
            hide()
            return
        }
        let len = Int(w) * Int(h) * 4
        let data = Data(bytes: buf, count: len)
        soup_buffer_free(buf, len)
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        guard let provider = CGDataProvider(data: data as CFData),
              let image = CGImage(width: Int(w), height: Int(h), bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: Int(w) * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info,
                                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else {
            hide()
            return
        }
        let size = NSSize(width: CGFloat(w) / scale, height: CGFloat(h) / scale)
        imageView.image = NSImage(cgImage: image, size: size)
        var caret = NSRect.zero
        _ = client.attributes(forCharacterIndex: 0, lineHeightRectangle: &caret)
        let origin = NSPoint(x: caret.minX, y: caret.minY - size.height - 4)
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        panel.orderFront(nil)
    }

    func hide() {
        panel.orderOut(nil)
    }
}
