//! 兜底键位表：仅在合成器还没发来 keymap（理论上不会发生）时使用。
//! 正常路径见 [`crate::xkb`]：用键盘抓取事件里的 keymap 交给 xkbcommon 做布局与修饰键映射。

pub fn keysym(evdev: u32, shift: bool) -> Option<u32> {
    use ime_core::keysym as k;
    const ROW_Q: &[u8] = b"qwertyuiop";
    const ROW_A: &[u8] = b"asdfghjkl";
    const ROW_Z: &[u8] = b"zxcvbnm";
    const DIGITS: &[u8] = b"1234567890";
    const SHIFT_DIGITS: &[u8] = b"!@#$%^&*()";
    let ch = |c: u8| -> u32 {
        if shift && c.is_ascii_lowercase() {
            c.to_ascii_uppercase() as u32
        } else {
            c as u32
        }
    };
    let pair = |plain: u8, shifted: u8| if shift { shifted as u32 } else { plain as u32 };
    Some(match evdev {
        1 => k::ESCAPE,
        2..=11 => {
            let i = (evdev - 2) as usize;
            if shift {
                SHIFT_DIGITS[i] as u32
            } else {
                DIGITS[i] as u32
            }
        }
        12 => pair(b'-', b'_'),
        13 => pair(b'=', b'+'),
        14 => k::BACKSPACE,
        15 => k::TAB,
        16..=25 => ch(ROW_Q[(evdev - 16) as usize]),
        26 => pair(b'[', b'{'),
        27 => pair(b']', b'}'),
        28 => k::RETURN,
        29 => k::CONTROL_L,
        30..=38 => ch(ROW_A[(evdev - 30) as usize]),
        39 => pair(b';', b':'),
        40 => pair(b'\'', b'"'),
        41 => pair(b'`', b'~'),
        42 => k::SHIFT_L,
        43 => pair(b'\\', b'|'),
        44..=50 => ch(ROW_Z[(evdev - 44) as usize]),
        51 => pair(b',', b'<'),
        52 => pair(b'.', b'>'),
        53 => pair(b'/', b'?'),
        54 => k::SHIFT_R,
        56 => k::ALT_L,
        57 => k::SPACE,
        58 => k::CAPS_LOCK,
        97 => k::CONTROL_R,
        100 => k::ALT_R,
        102 => k::HOME,
        103 => k::UP,
        104 => k::PAGE_UP,
        105 => k::LEFT,
        106 => k::RIGHT,
        107 => k::END,
        108 => k::DOWN,
        109 => k::PAGE_DOWN,
        111 => k::DELETE,
        125 => k::SUPER_L,
        _ => return None,
    })
}

/// xkb 修饰键位（depressed|latched|locked）→ Rime 掩码。xkb 默认 keymap 下 Shift=1, Lock=2, Control=4, Mod1(Alt)=8, Mod4(Super)=64。
pub fn modifiers(xkb_mods: u32) -> ime_core::Modifiers {
    let mut m = xkb_mods & 0b1111;
    if xkb_mods & 64 != 0 {
        m |= ime_core::Modifiers::SUPER.0;
    }
    ime_core::Modifiers(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_shift() {
        assert_eq!(keysym(30, false), Some(b'a' as u32));
        assert_eq!(keysym(30, true), Some(b'A' as u32));
        assert_eq!(keysym(2, true), Some(b'!' as u32));
        assert_eq!(keysym(57, false), Some(0x20));
        assert_eq!(keysym(999, false), None);
    }
}
