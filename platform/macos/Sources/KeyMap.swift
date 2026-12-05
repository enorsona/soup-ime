import Carbon
import Cocoa

/// macOS 键码 → X11 keysym / Rime 修饰键掩码。
/// 字符不跟系统当前布局走，而是按当前方案用 UCKeyTranslate 解释物理键：
///   中文（及其中英子模式）= ABC 布局 + ANSI 键盘类型（JIS 上 0 右边那颗是 '='，用来翻页）
///   日文 = ABC 布局 + JIS 键盘类型（键帽上的 '-' '^' '@' 等与 JIS 一致，'-' 是长音）
enum KeyMap {
    static let shift: UInt32 = 1 << 0
    static let lock: UInt32 = 1 << 1
    static let control: UInt32 = 1 << 2
    static let alt: UInt32 = 1 << 3
    static let superMask: UInt32 = 1 << 26
    static let release: UInt32 = 1 << 30

    /// Carbon / com.apple.keyboardtype：40=ANSI，42=JIS。
    static let kbdTypeANSI: UInt32 = 40
    static let kbdTypeJIS: UInt32 = 42

    static func isJapaneseSchema(_ id: String) -> Bool { id == "soup_japanese" }

    static func keysym(_ e: NSEvent, japanese: Bool) -> UInt32? {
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
        guard let s = character(e, japanese: japanese)?.unicodeScalars.first,
              s.value >= 0x20, s.value < 0x7f else { return nil }
        return s.value
    }

    /// 按当前方案把物理键译成字符（不读 NSEvent.characters，避免跟系统布局走）。
    static func character(_ e: NSEvent, japanese: Bool) -> String? {
        let f = e.modifierFlags
        return translate(
            keyCode: e.keyCode,
            shift: f.contains(.shift),
            caps: f.contains(.capsLock),
            option: f.contains(.option),
            japanese: japanese
        )
    }

    static func translate(keyCode: UInt16, shift: Bool, caps: Bool, option: Bool, japanese: Bool) -> String? {
        guard let data = abcLayoutData else { return nil }
        return data.withUnsafeBytes { buf -> String? in
            guard let ptr = buf.baseAddress?.assumingMemoryBound(to: UCKeyboardLayout.self) else { return nil }
            var mods: UInt32 = 0
            if shift { mods |= UInt32(shiftKey) }
            if caps { mods |= UInt32(alphaLock) }
            if option { mods |= UInt32(optionKey) }
            var dead: UInt32 = 0
            var chars = [UniChar](repeating: 0, count: 4)
            var len = 0
            let err = UCKeyTranslate(
                ptr,
                keyCode,
                UInt16(kUCKeyActionDisplay),
                (mods >> 8) & 0xFF,
                japanese ? kbdTypeJIS : kbdTypeANSI,
                OptionBits(kUCKeyTranslateNoDeadKeysMask),
                &dead,
                4,
                &len,
                &chars
            )
            guard err == noErr, len > 0 else { return nil }
            let s = String(utf16CodeUnits: chars, count: len)
            return s.isEmpty ? nil : s
        }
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

    private static let abcLayoutData: Data? = {
        for id in ["com.apple.keylayout.ABC", "com.apple.keylayout.US"] {
            let filter = [kTISPropertyInputSourceID as String: id] as CFDictionary
            guard let list = TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource],
                  let src = list.first,
                  let raw = TISGetInputSourceProperty(src, kTISPropertyUnicodeKeyLayoutData)
            else { continue }
            return Unmanaged<CFData>.fromOpaque(raw).takeUnretainedValue() as Data
        }
        return nil
    }()
}
