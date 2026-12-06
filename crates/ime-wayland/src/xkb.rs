//! xkbcommon 封装。
//!
//! 两种 keymap：
//! - 合成器经键盘抓取发来的 keymap（系统当前布局）：用来判断应用侧会把某个键解释成什么；
//! - 按方案固定的布局（和 macOS 版一致）：中文/英文子模式 = US，日文 = JIS（xkb `jp`）。
//!   按键先用方案布局翻译成 keysym 再交给 Rime，不跟系统布局走。

use ime_core::Modifiers;
use std::os::fd::OwnedFd;
use xkbcommon::xkb;

pub struct Xkb {
    _keymap: xkb::Keymap,
    state: xkb::State,
}

impl Xkb {
    pub fn from_fd(fd: OwnedFd, size: u32) -> Option<Self> {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        // SAFETY: fd 来自合成器的 keymap 事件，size 为其声明的长度；xkbcommon 只读 mmap。
        let keymap = unsafe {
            xkb::Keymap::new_from_fd(
                &ctx,
                fd,
                size as usize,
                xkb::KEYMAP_FORMAT_TEXT_V1,
                xkb::KEYMAP_COMPILE_NO_FLAGS,
            )
        }
        .ok()
        .flatten()?;
        Some(Self::from_keymap(keymap))
    }

    /// 按 RMLVO 名字编译（需要 xkeyboard-config）。`layout` 例如 "us"、"jp"。
    pub fn from_layout(layout: &str) -> Option<Self> {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &ctx,
            "evdev",
            "pc105",
            layout,
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )?;
        Some(Self::from_keymap(keymap))
    }

    fn from_keymap(keymap: xkb::Keymap) -> Self {
        let state = xkb::State::new(&keymap);
        Self {
            _keymap: keymap,
            state,
        }
    }

    pub fn update_mask(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        self.state
            .update_mask(depressed, latched, locked, 0, 0, group);
    }

    /// evdev 键码 → keysym（xkb 键码 = evdev + 8）。无对应时返回 0。
    pub fn keysym(&self, evdev: u32) -> u32 {
        self.state
            .key_get_one_sym(xkb::Keycode::new(evdev + 8))
            .raw()
    }

    /// 这个键在当前修饰键状态下产生的文字（可打印字符才返回）。
    pub fn text(&self, evdev: u32) -> Option<String> {
        let s = self.state.key_get_utf8(xkb::Keycode::new(evdev + 8));
        let mut chars = s.chars();
        let c = chars.next()?;
        (chars.next().is_none() && !c.is_control()).then_some(s)
    }

    pub fn rime_modifiers(&self) -> Modifiers {
        let active = |name: &str| {
            self.state
                .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE)
        };
        let mut m = Modifiers::NONE;
        if active(xkb::MOD_NAME_SHIFT) {
            m = m | Modifiers::SHIFT;
        }
        if active(xkb::MOD_NAME_CAPS) {
            m = m | Modifiers::LOCK;
        }
        if active(xkb::MOD_NAME_CTRL) {
            m = m | Modifiers::CONTROL;
        }
        if active(xkb::MOD_NAME_ALT) {
            m = m | Modifiers::ALT;
        }
        if active(xkb::MOD_NAME_LOGO) {
            m = m | Modifiers::SUPER;
        }
        m
    }
}

/// 方案对应的固定布局。
pub struct SchemeLayouts {
    pub chinese: Option<Xkb>,
    pub japanese: Option<Xkb>,
}

impl SchemeLayouts {
    pub fn load(chinese: &str, japanese: &str) -> Self {
        let l = |name: &str| {
            let x = Xkb::from_layout(name);
            if x.is_none() {
                eprintln!("warning: cannot compile xkb layout {name:?} (xkeyboard-config missing?); falling back to the compositor keymap");
            }
            x
        };
        Self {
            chinese: l(chinese),
            japanese: l(japanese),
        }
    }

    pub fn get(&self, japanese: bool) -> Option<&Xkb> {
        if japanese {
            self.japanese.as_ref()
        } else {
            self.chinese.as_ref()
        }
    }

    pub fn update_mask(&mut self, depressed: u32, latched: u32, locked: u32) {
        // 方案布局都只有一个 group，固定用 0；修饰键位序与合成器 keymap 相同（同一份 xkeyboard-config 的标准 modmap）。
        for x in [&mut self.chinese, &mut self.japanese]
            .into_iter()
            .flatten()
        {
            x.update_mask(depressed, latched, locked, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ime_core::keysym as k;

    fn layouts() -> Option<SchemeLayouts> {
        let l = SchemeLayouts::load("us", "jp");
        (l.chinese.is_some() && l.japanese.is_some()).then_some(l)
    }

    #[test]
    fn us_and_jis_differ_on_the_key_right_of_minus() {
        let Some(l) = layouts() else {
            eprintln!("xkeyboard-config not available; skipped");
            return;
        };
        // evdev 13：US 上是 '='（中文翻页），JIS 上是 '^'
        assert_eq!(l.get(false).unwrap().keysym(13), b'=' as u32);
        assert_eq!(l.get(true).unwrap().keysym(13), b'^' as u32);
        // evdev 12 两边都是 '-'（日文长音）
        assert_eq!(l.get(false).unwrap().keysym(12), b'-' as u32);
        assert_eq!(l.get(true).unwrap().keysym(12), b'-' as u32);
        // JIS 的 '@'（evdev 26）、US 的 '['
        assert_eq!(l.get(true).unwrap().keysym(26), b'@' as u32);
        assert_eq!(l.get(false).unwrap().keysym(26), b'[' as u32);
        assert_eq!(l.get(false).unwrap().text(30).as_deref(), Some("a"));
        assert_eq!(l.get(false).unwrap().keysym(1), k::ESCAPE);
        assert_eq!(l.get(false).unwrap().text(1), None);
    }

    #[test]
    fn shift_is_applied_per_layout() {
        let Some(mut l) = layouts() else {
            return;
        };
        l.update_mask(1, 0, 0); // Shift
        assert_eq!(l.get(false).unwrap().keysym(3), b'@' as u32); // US Shift+2
        assert_eq!(l.get(true).unwrap().keysym(3), b'"' as u32); // JIS Shift+2
        assert_eq!(l.get(true).unwrap().keysym(13), b'~' as u32); // JIS Shift+^
        assert_eq!(l.get(false).unwrap().text(30).as_deref(), Some("A"));
        assert!(l.get(false).unwrap().rime_modifiers().0 & Modifiers::SHIFT.0 != 0);
    }
}
