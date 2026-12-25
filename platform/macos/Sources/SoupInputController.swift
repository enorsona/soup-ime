import Cocoa
import InputMethodKit

/// IMK 控制器：只做“收按键 → 交给内核 → 上屏 / 设预编辑 / 贴候选位图”。
/// 选词、翻页、Esc、单击 Shift 切中英、Ctrl+Shift+Space 切中/日由 Rime 处理。
/// Option+Shift（只按这两个修饰键，松开时、中间没有别的键）也切中/日，且不会连带触发单击 Shift 的中英切换。
/// 按键字符按当前方案解释：中文=US/ABC（ANSI），日文=JIS，不跟系统当前布局走。
@objc(SoupInputController)
final class SoupInputController: IMKInputController {
    /// Option+Shift 和弦进行中：吞掉 Shift 的按下/松开，避免被当成“单击 Shift”。
    private var optShiftChord = false
    /// 和弦期间按过别的键，松开时不再切方案。
    private var optShiftCancelled = false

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
            if event.modifierFlags.contains(.command) { return false }
            // Option+Shift 期间又按了别的键：取消切方案，这一键仍按当前方案处理
            if optShiftChord { optShiftCancelled = true }
            let japanese = currentSchemaIsJapanese(engine)
            let mods = KeyMap.modifiers(event.modifierFlags)
            if let ks = KeyMap.keysym(event, japanese: japanese),
               process(ks, mods, client: client, engine: engine) {
                return true
            }
            // Rime 没吃掉：英文子模式，或中文下未在组字时，把按方案译出的字符直接上屏
            // （否则系统会按当前物理/系统布局插入，JIS 上就会打出 ^ 而不是 =）
            if event.modifierFlags.contains(.control) { return false }
            if let s = KeyMap.character(event, japanese: japanese), shouldInsertPassthrough(s, engine: engine) {
                let none = NSRange(location: NSNotFound, length: 0)
                client.insertText(s, replacementRange: none)
                return true
            }
            return false
        default:
            return false
        }
    }

    /// 英文模式总是自己上屏；中文且没有预编辑/候选时，也用译出的字符，避免漏回系统布局。
    private func shouldInsertPassthrough(_ s: String, engine: OpaquePointer) -> Bool {
        guard let u = s.unicodeScalars.first, u.value >= 0x20, u.value != 0x7f else { return false }
        if soup_engine_ascii_mode(engine) { return true }
        if soup_engine_candidate_count(engine) != 0 { return false }
        var cursor: UInt32 = 0
        if let p = soup_engine_preedit(engine, &cursor) {
            soup_string_free(p)
            return false
        }
        return true
    }

    private func currentSchemaIsJapanese(_ engine: OpaquePointer) -> Bool {
        guard let p = soup_engine_schema_id(engine) else { return false }
        let id = String(cString: p)
        soup_string_free(p)
        return KeyMap.isJapaneseSchema(id)
    }

    private func handleFlags(_ event: NSEvent, client: IMKTextInput, engine: OpaquePointer) {
        let f = event.modifierFlags.intersection([.shift, .option, .control, .command])
        let both = f.contains(.shift) && f.contains(.option) && !f.contains(.control) && !f.contains(.command)

        if both {
            if !optShiftChord {
                optShiftChord = true
                optShiftCancelled = false
            }
            return
        }

        if optShiftChord {
            // 还按着其中一个：继续吞，等两个都松开
            if f.contains(.shift) || f.contains(.option) { return }
            let toggle = !optShiftCancelled
            optShiftChord = false
            optShiftCancelled = false
            if toggle {
                // 交给 Rime 的方案切换（与 Ctrl+Shift+Space 相同）
                process(0x20, KeyMap.control | KeyMap.shift, client: client, engine: engine)
            }
            return
        }

        guard let ks = KeyMap.modifierKeysym(event.keyCode) else { return }
        var mods = KeyMap.modifiers(event.modifierFlags)
        if !KeyMap.isPressed(event) { mods |= KeyMap.release }
        process(ks, mods, client: client, engine: engine)
    }

    // Tab 等键可同时提交正在组的词并交给应用处理。先取走文字，再决定是否透传按键。
    @discardableResult
    private func process(_ keysym: UInt32, _ mods: UInt32, client: IMKTextInput, engine: OpaquePointer) -> Bool {
        let handled = soup_engine_process_key(engine, keysym, mods)
        let commit = soup_engine_take_commit(engine)
        guard handled || commit != nil else { return false }
        let none = NSRange(location: NSNotFound, length: 0)
        if let c = commit {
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
        return handled
    }

    override func commitComposition(_ sender: Any!) {
        if let e = SoupCore.shared.engine { soup_engine_reset(e) }
        CandidateWindow.shared.hide()
    }

    override func deactivateServer(_ sender: Any!) {
        if let e = SoupCore.shared.engine { soup_engine_reset(e) }
        if let client = sender as? IMKTextInput {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        }
        CandidateWindow.shared.hide()
        optShiftChord = false
        optShiftCancelled = false
        super.deactivateServer(sender)
    }
}
