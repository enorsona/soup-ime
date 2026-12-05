import Cocoa
import InputMethodKit

/// IMK 控制器：只做“收按键 → 交给内核 → 上屏 / 设预编辑 / 贴候选位图”。
@objc(SoupInputController)
final class SoupInputController: IMKInputController {
    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue | NSEvent.EventTypeMask.flagsChanged.rawValue)
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event = event, let client = sender as? IMKTextInput,
              let engine = SoupCore.shared.engine else { return false }
        var mods = KeyMap.modifiers(event.modifierFlags)
        let keysym: UInt32
        switch event.type {
        case .flagsChanged:
            guard let ks = KeyMap.modifierKeysym(event.keyCode) else { return false }
            keysym = ks
            if !KeyMap.isPressed(event) { mods |= KeyMap.release }
        case .keyDown:
            // ⌘ 组合键一律交还给应用
            if event.modifierFlags.contains(.command) { return false }
            guard let ks = KeyMap.keysym(event) else { return false }
            keysym = ks
        default:
            return false
        }
        let handled = soup_engine_process_key(engine, keysym, mods)
        if handled { update(client: client, engine: engine) }
        return handled && event.type == .keyDown
    }

    private func update(client: IMKTextInput, engine: OpaquePointer) {
        let none = NSRange(location: NSNotFound, length: 0)
        if let c = soup_engine_take_commit(engine) {
            client.insertText(String(cString: c), replacementRange: none)
            soup_string_free(c)
        }
        var cursor: UInt32 = 0
        if let p = soup_engine_preedit(engine, &cursor) {
            let s = String(cString: p)
            soup_string_free(p)
            let prefix = String(decoding: Array(s.utf8.prefix(Int(cursor))), as: UTF8.self)
            let marked = NSAttributedString(string: s, attributes: [.underlineStyle: NSUnderlineStyle.single.rawValue])
            client.setMarkedText(marked, selectionRange: NSRange(location: prefix.utf16.count, length: 0), replacementRange: none)
        } else {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: none)
        }
        soup_engine_mark_preedit_sent(engine)
        CandidateWindow.shared.update(engine: engine, client: client)
        soup_engine_mark_candidates_presented(engine)
    }

    override func deactivateServer(_ sender: Any!) {
        if let e = SoupCore.shared.engine { soup_engine_reset(e) }
        CandidateWindow.shared.hide()
        super.deactivateServer(sender)
    }
}
