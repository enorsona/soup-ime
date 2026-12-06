//! xkbcommon 封装：用 `zwp_input_method_keyboard_grab_v2.keymap` 给的 keymap 把 evdev 键码翻译成 keysym，
//! 并把 xkb 修饰键状态换算成 Rime 掩码。这样非 US 布局（JIS、德语等）、Shift 后的符号都和应用侧一致。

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
        let state = xkb::State::new(&keymap);
        Some(Self {
            _keymap: keymap,
            state,
        })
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
