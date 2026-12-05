//! 英文词典生成：SCOWL（Kevin Atkinson，宽松许可，见 data/english/LICENSE.scowl）→ Rime `soup_english.dict.yaml`。
//!
//!   soup-dictgen english --scowl DIR --out F [--max-level N]
//!
//! - 取 `final/{english,american}-{words,upper,proper-names,abbreviations,contractions}.L`（L ≤ --max-level，默认 60）。
//!   只收 ASCII 字母（可带撇号）的词；编码 = 去掉撇号后的小写字母（`dont` → don't，`iphone` → iPhone，`ok` → OK）。
//!   不收所有格（Africa's），文件是 ISO-8859-1，带重音的行直接跳过。
//!   大写词/专名/缩写的 weight 打 3 折，同编码时小写普通词在前（may 先于 May）。
//! - SCOWL 没有词频，只有“常用程度”分级（10 最常用 … 95 最罕见），weight 按级别给：同级内 Rime 再按编码排序。
//!   级别越低 weight 越高；同级里短词略高（短词更常用，也让前缀补全先给短词）。
//! - 编码就是单词本身（Rime 用它做精确匹配与前缀补全）。输出排序确定。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const KINDS: &[&str] = &[
    "words",
    "upper",
    "proper-names",
    "abbreviations",
    "contractions",
];

/// 词 → 编码（去掉撇号的小写字母）。含其他字符（数字、重音、连字符、点）时返回 None。
pub fn code_of(w: &str) -> Option<String> {
    if w.is_empty() || !w.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'') {
        return None;
    }
    let c: String = w
        .chars()
        .filter(|c| *c != '\'')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (!c.is_empty()).then_some(c)
}

pub const LEVELS: &[u32] = &[10, 20, 35, 40, 50, 55, 60, 70, 80, 95];

/// SCOWL 级别 → 基础 weight。
pub fn level_weight(level: u32) -> u64 {
    match level {
        10 => 100_000,
        20 => 30_000,
        35 => 10_000,
        40 => 3_000,
        50 => 1_000,
        55 => 300,
        60 => 100,
        70 => 30,
        80 => 10,
        _ => 3,
    }
}

/// 同级内短词略高：长度 ≤4 不打折，之后每多一个字母 ×0.93。
pub fn weight(level: u32, word: &str) -> u64 {
    let extra = word.len().saturating_sub(4) as i32;
    ((level_weight(level) as f64) * 0.93f64.powi(extra))
        .round()
        .max(1.0) as u64
}

pub fn run(args: Vec<String>) {
    let mut scowl = None;
    let mut out = None;
    let mut max_level = 60u32;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--scowl" => scowl = it.next().map(PathBuf::from),
            "--out" => out = it.next().map(PathBuf::from),
            "--max-level" => {
                max_level = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .expect("--max-level N")
            }
            _ => usage(),
        }
    }
    let (Some(scowl), Some(out)) = (scowl, out) else {
        usage()
    };
    // 词 → 最低（最常用）级别
    let mut best: BTreeMap<String, u32> = BTreeMap::new();
    let mut per_level: BTreeMap<u32, usize> = BTreeMap::new();
    for &level in LEVELS.iter().filter(|&&l| l <= max_level) {
        for variant in ["english", "american"] {
            for kind in KINDS {
                let p = scowl
                    .join("final")
                    .join(format!("{variant}-{kind}.{level}"));
                let Ok(bytes) = fs::read(&p) else { continue };
                for line in bytes.split(|&b| b == b'\n') {
                    let line = line.strip_suffix(b"\r").unwrap_or(line);
                    let Ok(w) = std::str::from_utf8(line) else {
                        continue;
                    };
                    if code_of(w).is_none() || (*kind != "contractions" && w.ends_with("'s")) {
                        continue;
                    }
                    let e = best.entry(w.to_string()).or_insert(level);
                    if level < *e {
                        *e = level;
                    }
                }
            }
        }
    }
    for l in best.values() {
        *per_level.entry(*l).or_default() += 1;
    }
    let mut rows: Vec<(String, u64, &str)> = best
        .iter()
        .map(|(w, &l)| {
            let mut wt = weight(l, w);
            if w.bytes().any(|b| b.is_ascii_uppercase()) || w.contains('\'') {
                wt = (wt * 3 / 10).max(1);
            }
            (code_of(w).unwrap(), wt, w.as_str())
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
    let mut text = String::with_capacity(best.len() * 24);
    text.push_str(
        "# soup_english 英文词典 —— 由 soup-dictgen 从 SCOWL 2020.12.07 生成，请勿手工编辑。\n\
         # 来源与许可见同目录 LICENSE.scowl / NOTICE.md；重新生成：scripts/gen-english-dict.sh\n\
         # encoding: utf-8\n\
         ---\n\
         name: soup_english\n\
         version: \"0.1\"\n\
         sort: by_weight\n\
         use_preset_vocabulary: false\n\
         ...\n",
    );
    for (code, wt, w) in &rows {
        let _ = writeln!(text, "{w}\t{code}\t{wt}");
    }
    fs::write(&out, &text).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    eprintln!(
        "words: {} (SCOWL levels <= {max_level}; per level {:?}); wrote {:.1} MB to {}",
        best.len(),
        per_level,
        text.len() as f64 / 1e6,
        out.display()
    );
}

fn usage() -> ! {
    eprintln!("usage: soup-dictgen english --scowl DIR --out F [--max-level N]");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_and_short_words_weigh_more() {
        assert!(weight(10, "hello") > weight(35, "hello"));
        assert!(weight(10, "the") > weight(10, "computer"));
        assert_eq!(weight(10, "the"), weight(10, "from"));
        assert!(weight(95, "zzzzzzzzzzzzzzzzzzzzzzzzzz") >= 1);
    }

    #[test]
    fn codes() {
        assert_eq!(code_of("don't").as_deref(), Some("dont"));
        assert_eq!(code_of("iPhone").as_deref(), Some("iphone"));
        assert_eq!(code_of("OK").as_deref(), Some("ok"));
        assert_eq!(code_of("e-mail"), None);
        assert_eq!(code_of("caf\u{e9}"), None);
    }
}
