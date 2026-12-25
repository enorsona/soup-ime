// 安装后选中 Soup 全拼，再按 README 运行。仅向此窗口的输入上下文送合成事件。
import Cocoa

let app = NSApplication.shared
let previous = NSWorkspace.shared.frontmostApplication
let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 420, height: 110),
                      styleMask: [.titled], backing: .buffered, defer: false)
let editor = NSTextView(frame: window.contentView!.bounds)
let codes: [Character: CGKeyCode] = [
    "c": 8, "o": 31, "m": 46, "p": 35, "u": 32, "h": 4, "t": 17,
    "g": 5, "w": 13, "i": 34, "n": 45, "0": 29, "1": 18, "2": 19, "4": 21, "9": 25,
    "\t": 48, "\r": 36, "\u{1b}": 53
]
let cases = [
    ("英文回车", "Compu\r", "Compu"),
    ("数字选词", "Compu4", "Computer"),
    ("HTTP2", "HTTP2\r", "HTTP2"),
    ("HTTP201", "HTTP201\r", "HTTP201"),
    ("GPT4", "GPT4\r", "GPT4"),
    ("Win9", "Win9\r", "Win9"),
    ("Tab 上屏", "Compu\t", "Compu\t"),
    ("Tab 后继续组字并取消", "Compu\tn\u{1b}", "Compu\t")
]
var failed = false

func finish(_ status: Int32) -> Never {
    if app.isActive { previous?.activate(options: []) }
    exit(status)
}

func run(_ i: Int, _ j: Int = 0) {
    guard app.isActive, window.isKeyWindow, window.firstResponder === editor,
          let context = editor.inputContext,
          context.selectedKeyboardInputSource == "wang.nekotail.inputmethod.SoupIME.Hans" else {
        print("测试中止，请确认测试窗口有焦点且已启用 Soup 全拼")
        finish(2)
    }
    if i == cases.count { finish(failed ? 1 : 0) }
    let (name, keys, expected) = cases[i]
    if j == 0 { editor.string = "" }
    if j == keys.count {
        let ok = editor.string == expected && !editor.hasMarkedText()
        print(ok ? "PASS" : "FAIL", name)
        failed = failed || !ok
        run(i + 1)
        return
    }
    let ch = Array(keys)[j]
    if j == 1 && !editor.hasMarkedText() {
        print("未进入英文组字，请确认输入法和运行版本")
        finish(2)
    }
    let ev = CGEvent(keyboardEventSource: nil, virtualKey: codes[Character(ch.lowercased())]!, keyDown: true)!
    ev.flags = ch.isUppercase ? .maskShift : []
    guard let key = NSEvent(cgEvent: ev) else { finish(2) }
    if !context.handleEvent(key) {
        editor.interpretKeyEvents([key])
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.04) { run(i, j + 1) }
}

app.setActivationPolicy(.accessory)
window.title = "Soup IME · 输入回归测试"
window.contentView = editor
window.center()
window.makeKeyAndOrderFront(nil)
window.makeFirstResponder(editor)
app.activate(ignoringOtherApps: true)
DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { run(0) }
app.run()
