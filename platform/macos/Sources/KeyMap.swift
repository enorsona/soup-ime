import Cocoa

/// macOS 键码 → X11 keysym / Rime 修饰键掩码。
enum KeyMap {
    static let shift: UInt32 = 1 << 0
    static let lock: UInt32 = 1 << 1
    static let control: UInt32 = 1 << 2
    static let alt: UInt32 = 1 << 3
    static let superMask: UInt32 = 1 << 26
    static let release: UInt32 = 1 << 30

    static func keysym(_ e: NSEvent) -> UInt32? {
        switch e.keyCode {
        case 49: return 0x0020           // space
        case 51: return 0xff08           // delete → BackSpace
        case 36, 76: return 0xff0d       // return / enter
        case 53: return 0xff1b           // escape
        case 48: return 0xff09           // tab
        case 123: return 0xff51          // left
        case 124: return 0xff53          // right
        case 125: return 0xff54          // down
        case 126: return 0xff52          // up
        case 116: return 0xff55          // page up
        case 121: return 0xff56          // page down
        case 115: return 0xff50          // home
        case 119: return 0xff57          // end
        case 117: return 0xffff          // forward delete
        default: break
        }
        // charactersIgnoringModifiers 保留 Shift 的效果，忽略 Option 等
        guard let s = e.charactersIgnoringModifiers?.unicodeScalars.first,
              s.value >= 0x20, s.value < 0x7f else { return nil }
        return s.value
    }

    /// flagsChanged 事件对应的修饰键 keysym（用于 Rime 的“单击 Shift 切中英”）。
    static func modifierKeysym(_ keyCode: UInt16) -> UInt32? {
        switch keyCode {
        case 56: return 0xffe1  // Shift_L
        case 60: return 0xffe2  // Shift_R
        case 59: return 0xffe3  // Control_L
        case 62: return 0xffe4  // Control_R
        case 58: return 0xffe9  // Option_L → Alt_L
        case 61: return 0xffea  // Option_R → Alt_R
        default: return nil
        }
    }

    static func isPressed(_ e: NSEvent) -> Bool {
        switch e.keyCode {
        case 56, 60: return e.modifierFlags.contains(.shift)
        case 59, 62: return e.modifierFlags.contains(.control)
        case 58, 61: return e.modifierFlags.contains(.option)
        default: return false
        }
    }

    static func modifiers(_ f: NSEvent.ModifierFlags) -> UInt32 {
        var m: UInt32 = 0
        if f.contains(.shift) { m |= shift }
        if f.contains(.capsLock) { m |= lock }
        if f.contains(.control) { m |= control }
        if f.contains(.option) { m |= alt }
        if f.contains(.command) { m |= superMask }
        return m
    }
}
