//! 按键表示。键值统一使用 X11 keysym（librime 的约定），修饰键使用 X11/Rime 掩码。

/// 常用 keysym。可打印 ASCII 的 keysym 等于其码位。
pub mod keysym {
    pub const SPACE: u32 = 0x0020;
    pub const BACKSPACE: u32 = 0xff08;
    pub const TAB: u32 = 0xff09;
    pub const RETURN: u32 = 0xff0d;
    pub const ESCAPE: u32 = 0xff1b;
    pub const DELETE: u32 = 0xffff;
    pub const HOME: u32 = 0xff50;
    pub const LEFT: u32 = 0xff51;
    pub const UP: u32 = 0xff52;
    pub const RIGHT: u32 = 0xff53;
    pub const DOWN: u32 = 0xff54;
    pub const PAGE_UP: u32 = 0xff55;
    pub const PAGE_DOWN: u32 = 0xff56;
    pub const END: u32 = 0xff57;
    pub const SHIFT_L: u32 = 0xffe1;
    pub const SHIFT_R: u32 = 0xffe2;
    pub const CONTROL_L: u32 = 0xffe3;
    pub const CONTROL_R: u32 = 0xffe4;
    pub const CAPS_LOCK: u32 = 0xffe5;
    pub const ALT_L: u32 = 0xffe9;
    pub const ALT_R: u32 = 0xffea;
    pub const SUPER_L: u32 = 0xffeb;
    pub const GRAVE: u32 = 0x0060;
}

/// 修饰键掩码（与 librime `rime::kShiftMask` 等一致）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers(pub u32);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1 << 0);
    pub const LOCK: Self = Self(1 << 1);
    pub const CONTROL: Self = Self(1 << 2);
    pub const ALT: Self = Self(1 << 3);
    pub const SUPER: Self = Self(1 << 26);
    pub const RELEASE: Self = Self(1 << 30);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    pub keysym: u32,
    pub modifiers: Modifiers,
}

impl KeyEvent {
    pub fn press(keysym: u32) -> Self {
        Self {
            keysym,
            modifiers: Modifiers::NONE,
        }
    }

    pub fn with(keysym: u32, modifiers: Modifiers) -> Self {
        Self { keysym, modifiers }
    }

    pub fn release(keysym: u32) -> Self {
        Self {
            keysym,
            modifiers: Modifiers::RELEASE,
        }
    }

    pub fn is_release(&self) -> bool {
        self.modifiers.contains(Modifiers::RELEASE)
    }

    /// 可打印 ASCII 字符 → 按键。
    pub fn from_char(c: char) -> Option<Self> {
        if (' '..='~').contains(&c) {
            Some(Self::press(c as u32))
        } else {
            None
        }
    }

    /// 可打印 ASCII 按键 → 字符。
    pub fn as_char(&self) -> Option<char> {
        if (0x20..=0x7e).contains(&self.keysym) {
            char::from_u32(self.keysym)
        } else {
            None
        }
    }
}
