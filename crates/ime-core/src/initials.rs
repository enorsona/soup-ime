//! 单字母输入时固定在首位的汉字。
//!
//! 默认表：`soup_initials.yaml`（受管，每次启动可被覆盖）。
//! 个人覆盖：`soup_initials.custom.yaml`（不存在才创建，之后永不覆盖）。
//! 置顶在 Rust 层完成，不受 Rime 用户词频学习影响。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// 从用户目录加载（默认 + custom 覆盖）。同一目录只解析一次；测试里可 [`reload`]。
pub fn table(user_dir: &Path) -> HashMap<char, String> {
    let cache = cache();
    let mut g = cache.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_some_and(|(p, _)| p == user_dir) {
        return g.as_ref().unwrap().1.clone();
    }
    let t = load(user_dir);
    *g = Some((user_dir.to_path_buf(), t.clone()));
    t
}

/// 测试用：清掉缓存，下次按磁盘再读。
pub fn reload() {
    *cache().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn cache() -> &'static Mutex<Option<(std::path::PathBuf, HashMap<char, String>)>> {
    static C: OnceLock<Mutex<Option<(std::path::PathBuf, HashMap<char, String>)>>> =
        OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

fn load(user_dir: &Path) -> HashMap<char, String> {
    let mut t = parse_initials(&read(&user_dir.join("soup_initials.yaml")));
    for (k, v) in parse_initials(&read(&user_dir.join("soup_initials.custom.yaml"))) {
        if v.is_empty() {
            t.remove(&k);
        } else {
            t.insert(k, v);
        }
    }
    t
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// 极简 YAML：只认 `initials:` 下的 `x: 字` 行（x 为单个小写字母）。
pub fn parse_initials(text: &str) -> HashMap<char, String> {
    let mut out = HashMap::new();
    let mut in_map = false;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if !in_map {
            if line.trim() == "initials:" || line.trim() == "initials: {}" {
                in_map = true;
            }
            continue;
        }
        let t = line.trim();
        if !t.starts_with(|c: char| c.is_ascii_lowercase()) {
            break;
        }
        let Some((k, v)) = t.split_once(':') else {
            continue;
        };
        let k = k.trim();
        let mut chs = k.chars();
        let (Some(c), None) = (chs.next(), chs.next()) else {
            continue;
        };
        if !c.is_ascii_lowercase() {
            continue;
        }
        let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
        out.insert(c, v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_and_override() {
        let t = parse_initials("initials:\n  s: 是\n  d: 的\n  y: 有\n");
        assert_eq!(t.get(&'s').map(String::as_str), Some("是"));
        assert_eq!(t.get(&'d').map(String::as_str), Some("的"));
        let mut t = t;
        for (k, v) in parse_initials("# comment\ninitials:\n  y: 一\n  s: \"\"\n") {
            if v.is_empty() {
                t.remove(&k);
            } else {
                t.insert(k, v);
            }
        }
        assert!(!t.contains_key(&'s'));
        assert_eq!(t.get(&'y').map(String::as_str), Some("一"));
        assert_eq!(t.get(&'d').map(String::as_str), Some("的"));
    }

    #[test]
    fn empty_custom_is_noop() {
        assert!(parse_initials("initials: {}\n").is_empty());
    }
}
