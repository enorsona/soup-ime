//! Alt+Shift 和弦：只按 Alt 和 Shift 两个修饰键、松开时中间没按别的键 → 切中/日（与 macOS 版的 Option+Shift 一致）。
//! 纯状态机，不碰 Wayland，方便单元测试。键码是 evdev 键码。

pub const KEY_LEFTSHIFT: u32 = 42;
pub const KEY_RIGHTSHIFT: u32 = 54;
pub const KEY_LEFTALT: u32 = 56;
pub const KEY_RIGHTALT: u32 = 100;
pub const KEY_LEFTCTRL: u32 = 29;
pub const KEY_RIGHTCTRL: u32 = 97;
pub const KEY_LEFTMETA: u32 = 125;
pub const KEY_RIGHTMETA: u32 = 126;

pub fn is_shift(k: u32) -> bool {
    k == KEY_LEFTSHIFT || k == KEY_RIGHTSHIFT
}
pub fn is_alt(k: u32) -> bool {
    k == KEY_LEFTALT || k == KEY_RIGHTALT
}
pub fn is_modifier(k: u32) -> bool {
    is_shift(k)
        || is_alt(k)
        || matches!(
            k,
            KEY_LEFTCTRL | KEY_RIGHTCTRL | KEY_LEFTMETA | KEY_RIGHTMETA | 58
        )
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    /// 这个按键事件不要喂给引擎（仍然转发给应用，修饰键对应用总是可见）。
    pub hide_from_engine: bool,
    /// 和弦刚成立：如果之前已把 Shift 按下喂给了 Rime，需要打断它的“单击 Shift 切中英”。
    pub began: bool,
    /// 和弦完成：切换中/日方案。
    pub toggle: bool,
}

#[derive(Debug, Default)]
pub struct AltShiftChord {
    shift: u8,
    alt: u8,
    active: bool,
    cancelled: bool,
}

impl AltShiftChord {
    pub fn key(&mut self, key: u32, pressed: bool) -> Outcome {
        let mut out = Outcome::default();
        let bit = |k: u32| {
            if k == KEY_LEFTSHIFT || k == KEY_LEFTALT {
                1u8
            } else {
                2u8
            }
        };
        if is_shift(key) || is_alt(key) {
            let slot = if is_shift(key) {
                &mut self.shift
            } else {
                &mut self.alt
            };
            if pressed {
                *slot |= bit(key);
            } else {
                *slot &= !bit(key);
            }
            if pressed && self.shift != 0 && self.alt != 0 && !self.active {
                self.active = true;
                self.cancelled = false;
                out.began = true;
            }
            if self.active {
                out.hide_from_engine = true;
                if !pressed && self.shift == 0 && self.alt == 0 {
                    out.toggle = !self.cancelled;
                    self.active = false;
                    self.cancelled = false;
                }
            }
        } else if self.active && pressed {
            // 和弦期间按了别的键（包括 Ctrl / Super）：取消切换，这个键照常处理
            self.cancelled = true;
        }
        out
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_then_shift_toggles_on_full_release() {
        let mut c = AltShiftChord::default();
        assert_eq!(c.key(KEY_LEFTALT, true), Outcome::default());
        let o = c.key(KEY_LEFTSHIFT, true);
        assert!(o.began && o.hide_from_engine && !o.toggle);
        let o = c.key(KEY_LEFTSHIFT, false);
        assert!(o.hide_from_engine && !o.toggle);
        let o = c.key(KEY_LEFTALT, false);
        assert!(o.hide_from_engine && o.toggle);
        // 之后单独的 Shift 不受影响
        assert_eq!(c.key(KEY_LEFTSHIFT, true), Outcome::default());
        assert_eq!(c.key(KEY_LEFTSHIFT, false), Outcome::default());
    }

    #[test]
    fn shift_then_alt_also_toggles() {
        let mut c = AltShiftChord::default();
        assert!(!c.key(KEY_RIGHTSHIFT, true).hide_from_engine);
        assert!(c.key(KEY_RIGHTALT, true).began);
        assert!(!c.key(KEY_RIGHTALT, false).toggle);
        assert!(c.key(KEY_RIGHTSHIFT, false).toggle);
    }

    #[test]
    fn other_key_cancels() {
        let mut c = AltShiftChord::default();
        c.key(KEY_LEFTALT, true);
        c.key(KEY_LEFTSHIFT, true);
        assert!(!c.key(30, true).hide_from_engine); // 'a'：照常处理
        c.key(30, false);
        c.key(KEY_LEFTSHIFT, false);
        assert!(!c.key(KEY_LEFTALT, false).toggle);
        // 取消后下一次和弦仍然有效
        c.key(KEY_LEFTALT, true);
        c.key(KEY_LEFTSHIFT, true);
        c.key(KEY_LEFTALT, false);
        assert!(c.key(KEY_LEFTSHIFT, false).toggle);
    }

    #[test]
    fn single_shift_never_chords() {
        let mut c = AltShiftChord::default();
        for _ in 0..3 {
            assert_eq!(c.key(KEY_LEFTSHIFT, true), Outcome::default());
            assert_eq!(c.key(KEY_LEFTSHIFT, false), Outcome::default());
        }
    }
}
