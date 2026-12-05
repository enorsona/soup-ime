import Cocoa
import InputMethodKit

/// IMK 控制器：只做“收按键 → 交给内核 → 上屏 / 设预编辑 / 贴候选位图”。
/// 选词（数字/空格）、翻页（-= ,. PageUp/Down）、Esc、Shift 切中英、Ctrl+Shift+Space 切方案都由 Rime 处理，
/// 与其他平台完全一致。macOS 额外把 Option+Shift 映射成 Ctrl+Shift+Space。
@objc(SoupInputController)
final class SoupInputController: IMKInputController {
    private var comboActive = false

    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue | NSEvent.EventTypeMask.flagsChanged.rawValue)
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event = event, let client = sender as? IMKTextInput,
              let engine = SoupCore.shared.engine else { return false }
        switch event.type {
        case .flagsChanged:
            handleFlags(event, client: client, engine: engine)
            return false   // 修饰键事件总是让系统也看到
        case .keyDown:
            // ⌘ 组合键一律交还给应用
            if event.modifierFlags.contains(.command) { return false }
            guard let ks = KeyMap.keysym(event) else { return false }
            let handled = soup_engine_process_key(engine, ks, KeyMap.modifiers(event.modifierFlags))
            if handled { update(client: client, engine: engine) }
            return handled
        default:
            return false
        }
    }

    private func handleFlags(_ event: NSEvent, client: IMKTextInput, engine: OpaquePointer) {
        let f = event.modifierFlags.intersection([.shift, .option, .control, .command])
        if comboActive {
            // Option+Shift 组合期间吞掉修饰键变化，直到两键都松开，避免 Rime 把 Shift 松开当成“单击 Shift”
            if !f.contains(.shift) && !f.contains(.option) { comboActive = false }
            return
        }
        if [56, 60, 58, 61].contains(event.keyCode) && f == [.shift, .option] {
            comboActive = true
            if soup_engine_process_key(engine, 0x20, KeyMap.control | KeyMap.shift) {
                update(client: client, engine: engine)
            }
            return
        }
        guard let ks = KeyMap.modifierKeysym(event.keyCode) else { return }
        var mods = KeyMap.modifiers(event.modifierFlags)
        if !KeyMap.isPressed(event) { mods |= KeyMap.release }
        if soup_engine_process_key(engine, ks, mods) {
            update(client: client, engine: engine)
        }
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
            let marked = NSAttributedString(string: s, attributes: [
                .underlineStyle: NSUnderlineStyle.single.rawValue,
                .markedClauseSegment: 0,
            ])
            client.setMarkedText(marked, selectionRange: NSRange(location: prefix.utf16.count, length: 0), replacementRange: none)
        } else {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: none)
        }
        soup_engine_mark_preedit_sent(engine)
        CandidateWindow.shared.update(engine: engine, client: client)
        soup_engine_mark_candidates_presented(engine)
    }

    override func commitComposition(_ sender: Any!) {
        // 应用要求结束组合（如点击别处）：清空，不上屏拼音
        if let e = SoupCore.shared.engine { soup_engine_reset(e) }
        CandidateWindow.shared.hide()
    }

    override func deactivateServer(_ sender: Any!) {
        if let e = SoupCore.shared.engine { soup_engine_reset(e) }
        if let client = sender as? IMKTextInput {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        }
        CandidateWindow.shared.hide()
        comboActive = false
        super.deactivateServer(sender)
    }
}
