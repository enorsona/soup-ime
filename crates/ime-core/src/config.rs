//! soup-ime 自身的配置（`soup-ime.toml`）。输入方案相关的一切仍然放在 Rime 配置里。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub rime: RimePaths,
    pub theme: Theme,
    /// 每 N 次按键在日志里输出一次延迟统计；0 = 关闭。
    pub latency_report_every: u32,
    /// 延迟日志文件（每键一行：时间戳、key→engine/preedit/candidates 微秒）。
    pub latency_log: Option<PathBuf>,
    /// 按方案固定的键盘布局（Linux 守护进程用 xkb 布局名；macOS 固定为 ABC/ANSI 与 ABC/JIS）。
    pub layouts: Layouts,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Layouts {
    /// 中文（及中英子模式）用的布局，默认 US。
    pub chinese: String,
    /// 日文用的布局，默认 JIS（xkb `jp`）。
    pub japanese: String,
}

impl Default for Layouts {
    fn default() -> Self {
        Self {
            chinese: "us".into(),
            japanese: "jp".into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RimePaths {
    /// librime 动态库路径；为空时按平台默认值查找（见 [`crate::rime::default_library_candidates`]）。
    pub library: Option<PathBuf>,
    pub shared_data_dir: Option<PathBuf>,
    pub user_data_dir: Option<PathBuf>,
    pub schema: Option<String>,
    /// librime 日志目录（macOS 默认 ~/Library/Logs/SoupIME）。
    pub log_dir: Option<PathBuf>,
}

/// 颜色，`#RRGGBB` 或 `#RRGGBBAA`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#')?;
        let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        match h.len() {
            6 => Some(Rgba(b(0)?, b(2)?, b(4)?, 0xff)),
            8 => Some(Rgba(b(0)?, b(2)?, b(4)?, b(6)?)),
            _ => None,
        }
    }
}

impl TryFrom<String> for Rgba {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Rgba::parse(&s).ok_or_else(|| format!("invalid color {s:?}, expected #RRGGBB[AA]"))
    }
}

impl From<Rgba> for String {
    fn from(c: Rgba) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", c.0, c.1, c.2, c.3)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Theme {
    /// 为空则使用系统无衬线字体并自动回退 CJK 字体。
    pub font_family: Option<String>,
    pub font_size: f32,
    pub line_height: f32,
    pub padding: f32,
    pub item_spacing: f32,
    pub corner_radius: f32,
    pub horizontal: bool,
    pub show_preedit: bool,
    pub background: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub label: Rgba,
    pub comment: Rgba,
    pub highlight_background: Rgba,
    pub highlight_text: Rgba,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: 16.0,
            line_height: 22.0,
            padding: 8.0,
            item_spacing: 12.0,
            corner_radius: 8.0,
            horizontal: true,
            show_preedit: true,
            background: Rgba(0x1e, 0x1e, 0x2e, 0xf2),
            border: Rgba(0x45, 0x47, 0x5a, 0xff),
            text: Rgba(0xcd, 0xd6, 0xf4, 0xff),
            label: Rgba(0x93, 0x99, 0xb2, 0xff),
            comment: Rgba(0x7f, 0x84, 0x9c, 0xff),
            highlight_background: Rgba(0x89, 0xb4, 0xfa, 0xff),
            highlight_text: Rgba(0x1e, 0x1e, 0x2e, 0xff),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// 平台默认配置文件位置。
    pub fn default_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if cfg!(target_os = "macos") {
            home.map(|h| h.join("Library/Application Support/SoupIME/soup-ime.toml"))
        } else if cfg!(windows) {
            std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("SoupIME\\soup-ime.toml"))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| home.map(|h| h.join(".config")))
                .map(|c| c.join("soup-ime/soup-ime.toml"))
        }
    }

    pub fn load_default() -> Self {
        Self::default_path()
            .filter(|p| p.exists())
            .and_then(|p| Self::load(&p).ok())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_partial_toml() {
        let c: Config = toml::from_str(
            r##"
            latency_report_every = 100
            [rime]
            schema = "soup_pinyin"
            [theme]
            font_size = 20.0
            highlight_background = "#ff000080"
            "##,
        )
        .unwrap();
        assert_eq!(c.latency_report_every, 100);
        assert_eq!(c.rime.schema.as_deref(), Some("soup_pinyin"));
        assert_eq!(c.theme.font_size, 20.0);
        assert_eq!(c.layouts.chinese, "us");
        assert_eq!(c.layouts.japanese, "jp");
        assert_eq!(c.theme.highlight_background, Rgba(0xff, 0, 0, 0x80));
        assert_eq!(c.theme.padding, Theme::default().padding);
    }

    #[test]
    fn bad_color_rejected() {
        assert!(toml::from_str::<Config>("[theme]\ntext = \"red\"").is_err());
    }
}
