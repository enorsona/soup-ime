// 输入源注册/查询/停用工具（只作用于当前用户）：
//   swift tis.swift register <path-to-SoupIME.app>   # TISRegisterInputSource，然后列出
//   swift tis.swift list
//   swift tis.swift disable                          # 卸载前从输入源列表里停用
import Carbon
import Foundation

let bundleID = "wang.nekotail.inputmethod.SoupIME"
let args = CommandLine.arguments.dropFirst()

func prop<T>(_ s: TISInputSource, _ key: CFString) -> T? {
    guard let p = TISGetInputSourceProperty(s, key) else { return nil }
    return Unmanaged<AnyObject>.fromOpaque(p).takeUnretainedValue() as? T
}

func sources() -> [TISInputSource] {
    let filter = [kTISPropertyBundleID as String: bundleID] as CFDictionary
    return (TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource]) ?? []
}

func list() {
    let all = sources()
    print("input sources for \(bundleID): \(all.count)")
    for s in all {
        let id: String = prop(s, kTISPropertyInputSourceID) ?? "?"
        let cat: String = prop(s, kTISPropertyInputSourceCategory) ?? "?"
        let sel: Bool = prop(s, kTISPropertyInputSourceIsSelectCapable) ?? false
        let en: Bool = prop(s, kTISPropertyInputSourceIsEnabled) ?? false
        print("  \(id)  category=\(cat)  selectable=\(sel)  enabled=\(en)")
    }
    let selectable = all.filter { prop($0, kTISPropertyInputSourceIsSelectCapable) ?? false }
    print("selectable input modes: \(selectable.count)")
}

switch args.first {
case "register":
    guard let path = args.dropFirst().first else { print("usage: register <app>"); exit(2) }
    let st = TISRegisterInputSource(URL(fileURLWithPath: path) as CFURL)
    print("TISRegisterInputSource -> \(st)")
    list()
case "disable":
    for s in sources() where (prop(s, kTISPropertyInputSourceIsEnabled) ?? false) {
        print("disable -> \(TISDisableInputSource(s))")
    }
    list()
default:
    list()
}
