import Cocoa
import InputMethodKit

/// 候选窗：无边框、不抢焦点的 NSPanel；内容是内核渲染好的位图，直接作为 CALayer contents。
/// 外观逻辑全部在 Rust 侧（ime-render），这里只负责定位和贴图。
final class CandidateWindow {
    static let shared = CandidateWindow()
    private let panel: NSPanel
    private let view = NSView()

    private init() {
        panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.cursorWindow)) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .transient, .ignoresCycle]
        view.wantsLayer = true
        view.layer?.contentsGravity = .topLeft
        panel.contentView = view
    }

    private func caretRect(_ client: IMKTextInput) -> NSRect {
        var r = NSRect.zero
        _ = client.attributes(forCharacterIndex: 0, lineHeightRectangle: &r)
        if r.origin == .zero {
            var actual = NSRange(location: NSNotFound, length: 0)
            r = client.firstRect(forCharacterRange: client.selectedRange(), actualRange: &actual)
        }
        return r
    }

    func update(engine: OpaquePointer, client: IMKTextInput) {
        let caret = caretRect(client)
        let screen = NSScreen.screens.first { NSPointInRect(caret.origin, $0.frame) } ?? NSScreen.main
        let scale = screen?.backingScaleFactor ?? 2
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
        let vf = screen?.visibleFrame ?? NSRect(x: -1e5, y: -1e5, width: 2e5, height: 2e5)
        var origin = NSPoint(x: caret.minX, y: caret.minY - size.height - 4)
        if origin.y < vf.minY { origin.y = caret.maxY + 4 }          // 下方放不下就放到光标上方
        if origin.x + size.width > vf.maxX { origin.x = vf.maxX - size.width }
        if origin.x < vf.minX { origin.x = vf.minX }

        CATransaction.begin()
        CATransaction.setDisableActions(true)   // 不要任何隐式动画
        view.layer?.contentsScale = scale
        view.layer?.contents = image
        CATransaction.commit()
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        if !panel.isVisible { panel.orderFront(nil) }
    }

    func hide() {
        if panel.isVisible { panel.orderOut(nil) }
    }
}
