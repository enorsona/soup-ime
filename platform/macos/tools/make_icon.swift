// 生成输入法菜单图标（模板图，黑字透明底，16pt，含 1x/2x）：swift make_icon.swift out.tiff
import Cocoa

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "soup.tiff"
let image = NSImage(size: NSSize(width: 16, height: 16))
for px in [16, 32] {
    guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
                                     samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                     colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { exit(1) }
    rep.size = NSSize(width: 16, height: 16)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let font = NSFont.systemFont(ofSize: 13, weight: .semibold)
    let s = NSAttributedString(string: "汤", attributes: [.font: font, .foregroundColor: NSColor.black])
    let sz = s.size()
    s.draw(at: NSPoint(x: (16 - sz.width) / 2, y: (16 - sz.height) / 2))
    NSGraphicsContext.restoreGraphicsState()
    image.addRepresentation(rep)
}
guard let tiff = image.tiffRepresentation else { exit(1) }
try! tiff.write(to: URL(fileURLWithPath: out))
print("wrote \(out)")
