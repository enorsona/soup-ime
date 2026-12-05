//! soup-dictgen：Mozc `dictionary_oss/dictionary*.txt` → Rime `soup_japanese.dict.yaml`。
//!
//!   soup-dictgen --src DIR --out FILE [--max-cost N]      # 日文
//!   soup-dictgen pinyin --jieba F --pinyin-data F --phrase-pinyin F --out F   # 全拼，见 pinyin.rs
//!   soup-dictgen english --scowl DIR --out F                                   # 英文，见 english.rs
//!   soup-dictgen symbols --cldr-zh F --mozc-symbol F --extra F --pinyin-dict F --out F  # 符号名，见 symbols.rs
//!
//! 输入行格式（Mozc）：`読み<TAB>左ID<TAB>右ID<TAB>コスト<TAB>表記`（读音是平假名，可含「ー」）。
//! 输出行格式（Rime）：`表記<TAB>romaji<TAB>weight`。
//!
//! 转换规则（全部在本文件里，没有任何手写词条）：
//! - 读音只允许平假名与「ー」，否则丢弃（约 600 条带「・」、数字、拉丁字母的条目）。
//! - 同一 (读音, 表记) 只保留最低 cost。丢弃 cost > `--max-cost`（默认 8500）的低频条目，控制体积。
//! - 读音转 Hepburn 风格罗马字：し=shi ち=chi つ=tsu ふ=fu じ=ji；促音双写辅音（っち=tchi）；
//!   长音「ー」=`-`；拗音/外来音（しゃ=sha, ふぁ=fa, てぃ=thi, ゔぁ=va…）；
//!   「ん」后接元音或や行时写作 `n'`（きんえん=kin'en），否则 `n`。
//!   其他输入法常见写法（si/ti/tu/hu/zi/sya/nn…）由 schema 的 speller algebra 派生，不在词典里重复。
//! - weight = round(exp((9000 - cost) / 500))，至少 1。Mozc 的 cost ≈ 500·(-ln p)，所以 weight ∝ 概率。
//! - 补充：读音不超过 7 个假名的词，若词典里没有「读音本身（平假名）」或「片假名」写法，则补上
//!   （cost = 该读音最低 cost + 1500 / + 2500，仍受 --max-cost 约束），保证常用读音都能直接打出假名。
//! - 输出按 (code, weight 降序, 表记) 排序，结果与输入文件、参数完全确定。

mod english;
mod pinyin;
mod symbols;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn base(c: char) -> Option<&'static str> {
    Some(match c {
        'あ' => "a",
        'い' => "i",
        'う' => "u",
        'え' => "e",
        'お' => "o",
        'か' => "ka",
        'き' => "ki",
        'く' => "ku",
        'け' => "ke",
        'こ' => "ko",
        'さ' => "sa",
        'し' => "shi",
        'す' => "su",
        'せ' => "se",
        'そ' => "so",
        'た' => "ta",
        'ち' => "chi",
        'つ' => "tsu",
        'て' => "te",
        'と' => "to",
        'な' => "na",
        'に' => "ni",
        'ぬ' => "nu",
        'ね' => "ne",
        'の' => "no",
        'は' => "ha",
        'ひ' => "hi",
        'ふ' => "fu",
        'へ' => "he",
        'ほ' => "ho",
        'ま' => "ma",
        'み' => "mi",
        'む' => "mu",
        'め' => "me",
        'も' => "mo",
        'や' => "ya",
        'ゆ' => "yu",
        'よ' => "yo",
        'ら' => "ra",
        'り' => "ri",
        'る' => "ru",
        'れ' => "re",
        'ろ' => "ro",
        'わ' => "wa",
        'ゐ' => "wi",
        'ゑ' => "we",
        'を' => "wo",
        'が' => "ga",
        'ぎ' => "gi",
        'ぐ' => "gu",
        'げ' => "ge",
        'ご' => "go",
        'ざ' => "za",
        'じ' => "ji",
        'ず' => "zu",
        'ぜ' => "ze",
        'ぞ' => "zo",
        'だ' => "da",
        'ぢ' => "di",
        'づ' => "du",
        'で' => "de",
        'ど' => "do",
        'ば' => "ba",
        'び' => "bi",
        'ぶ' => "bu",
        'べ' => "be",
        'ぼ' => "bo",
        'ぱ' => "pa",
        'ぴ' => "pi",
        'ぷ' => "pu",
        'ぺ' => "pe",
        'ぽ' => "po",
        'ゔ' => "vu",
        _ => return None,
    })
}

fn small(c: char) -> Option<&'static str> {
    Some(match c {
        'ぁ' => "a",
        'ぃ' => "i",
        'ぅ' => "u",
        'ぇ' => "e",
        'ぉ' => "o",
        'ゃ' => "ya",
        'ゅ' => "yu",
        'ょ' => "yo",
        'ゎ' => "wa",
        _ => return None,
    })
}

fn is_small(c: char) -> bool {
    small(c).is_some()
}

/// 基本假名 + 后随小假名 → 罗马字。
fn combo(c: char, s: char) -> String {
    let r = base(c).unwrap();
    let vowel = match s {
        'ぁ' | 'ゃ' => Some('a'),
        'ぃ' => Some('i'),
        'ぅ' | 'ゅ' => Some('u'),
        'ぇ' => Some('e'),
        'ぉ' | 'ょ' => Some('o'),
        _ => None,
    };
    // 没有常规读法时：基本假名 + x + 小假名（如 すぁ → suxa）
    let fallback = || format!("{r}x{}", small(s).unwrap());
    let Some(v) = vowel else {
        // ゎ
        return match c {
            'く' => "kwa".into(),
            'ぐ' => "gwa".into(),
            _ => fallback(),
        };
    };
    if matches!(s, 'ゃ' | 'ゅ' | 'ょ') {
        return match c {
            'て' => format!("th{v}"),
            'で' => format!("dh{v}"),
            'ふ' => format!("fy{v}"),
            'ゔ' => format!("vy{v}"),
            _ if r.ends_with('i') => {
                let stem = &r[..r.len() - 1];
                if matches!(stem, "sh" | "ch" | "j") {
                    format!("{stem}{v}")
                } else {
                    format!("{stem}y{v}")
                }
            }
            _ => fallback(),
        };
    }
    match (c, v) {
        ('う', _) => format!("w{v}"),
        ('ふ', _) => format!("f{v}"),
        ('ゔ', _) => format!("v{v}"),
        ('て', _) => format!("th{v}"),
        ('で', _) => format!("dh{v}"),
        ('と', _) => format!("tw{v}"),
        ('ど', _) => format!("dw{v}"),
        ('つ', _) => format!("ts{v}"),
        ('く', _) => format!("kw{v}"),
        ('ぐ', _) => format!("gw{v}"),
        ('し', 'e') => "she".into(),
        ('ち', 'e') => "che".into(),
        ('じ', 'e') => "je".into(),
        ('い', 'e') => "ye".into(),
        _ => fallback(),
    }
}

/// 从 i 处解析一个音节，返回 (罗马字, 消耗字符数)。
fn syllable(cs: &[char], i: usize) -> Option<(String, usize)> {
    let c = cs[i];
    if let Some(s) = small(c) {
        return Some((format!("x{s}"), 1));
    }
    base(c)?;
    if let Some(&n) = cs.get(i + 1) {
        if is_small(n) {
            return Some((combo(c, n), 2));
        }
    }
    Some((base(c).unwrap().to_string(), 1))
}

pub fn romanize(reading: &str) -> Option<String> {
    let cs: Vec<char> = reading.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            'ー' => {
                out.push('-');
                i += 1;
            }
            'ん' => {
                let next_vowelish = matches!(
                    cs.get(i + 1),
                    Some('あ' | 'い' | 'う' | 'え' | 'お' | 'や' | 'ゆ' | 'よ' | 'ん')
                );
                out.push_str(if next_vowelish { "n'" } else { "n" });
                i += 1;
            }
            'っ' => {
                let next = if i + 1 < cs.len() && !matches!(cs[i + 1], 'っ' | 'ん' | 'ー') {
                    syllable(&cs, i + 1)
                } else {
                    None
                };
                match next {
                    Some((r, _)) if !r.starts_with(['a', 'i', 'u', 'e', 'o', 'x', 'n']) => {
                        out.push(if r.starts_with("ch") {
                            't'
                        } else {
                            r.chars().next().unwrap()
                        });
                    }
                    _ => out.push_str("xtsu"),
                }
                i += 1;
            }
            _ => {
                let (r, n) = syllable(&cs, i)?;
                out.push_str(&r);
                i += n;
            }
        }
    }
    Some(out)
}

fn to_katakana(s: &str) -> String {
    s.chars()
        .map(|c| {
            if ('ぁ'..='ゖ').contains(&c) {
                char::from_u32(c as u32 + 0x60).unwrap()
            } else {
                c
            }
        })
        .collect()
}

fn weight(cost: i64) -> u64 {
    (((9000 - cost) as f64 / 500.0).exp().round() as u64).max(1)
}

fn main() {
    // 子命令：`soup-dictgen pinyin ...` 生成全拼词典；不带子命令时生成日文词典
    match std::env::args().nth(1).as_deref() {
        Some("pinyin") => return pinyin::run(std::env::args().skip(2).collect()),
        Some("english") => return english::run(std::env::args().skip(2).collect()),
        Some("symbols") => return symbols::run(std::env::args().skip(2).collect()),
        _ => {}
    }
    let mut src = None;
    let mut out = None;
    let mut max_cost: i64 = 8500;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--src" => src = args.next().map(PathBuf::from),
            "--out" => out = args.next().map(PathBuf::from),
            "--max-cost" => {
                max_cost = args
                    .next()
                    .and_then(|s| s.parse().ok())
                    .expect("--max-cost N")
            }
            _ => {
                eprintln!("usage: soup-dictgen --src DIR --out FILE [--max-cost N]");
                std::process::exit(2);
            }
        }
    }
    let (Some(src), Some(out)) = (src, out) else {
        eprintln!("usage: soup-dictgen --src DIR --out FILE [--max-cost N]");
        std::process::exit(2);
    };

    let mut files: Vec<PathBuf> = fs::read_dir(&src)
        .unwrap_or_else(|e| panic!("{}: {e}", src.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("dictionary") && n.ends_with(".txt"))
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no dictionary*.txt in {}", src.display());

    // (reading, surface) -> min cost
    let mut best: HashMap<(String, String), i64> = HashMap::new();
    let (mut total, mut bad_reading) = (0usize, 0usize);
    for f in &files {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        for line in text.lines() {
            let mut it = line.split('\t');
            let (Some(reading), Some(_lid), Some(_rid), Some(cost), Some(surface)) =
                (it.next(), it.next(), it.next(), it.next(), it.next())
            else {
                continue;
            };
            total += 1;
            let Ok(cost) = cost.parse::<i64>() else {
                continue;
            };
            if surface.is_empty() || surface.contains([' ', '\t']) {
                continue;
            }
            if romanize(reading).is_none() {
                bad_reading += 1;
                continue;
            }
            let e = best
                .entry((reading.to_string(), surface.to_string()))
                .or_insert(i64::MAX);
            *e = (*e).min(cost);
        }
    }

    // 每个读音的最低 cost，用来补假名写法
    let mut min_by_reading: BTreeMap<&str, i64> = BTreeMap::new();
    for ((r, _), &c) in &best {
        let e = min_by_reading.entry(r.as_str()).or_insert(i64::MAX);
        *e = (*e).min(c);
    }
    let mut extra: Vec<((String, String), i64)> = Vec::new();
    for (&r, &c) in &min_by_reading {
        if r.chars().count() > 7 {
            continue;
        }
        let kata = to_katakana(r);
        // 补充条目同样受 --max-cost 约束：只给常用读音补（避免为几十万生僻读音各加两条）
        if c + 1500 <= max_cost && !best.contains_key(&(r.to_string(), r.to_string())) {
            extra.push(((r.to_string(), r.to_string()), c + 1500));
        }
        if c + 2500 <= max_cost && kata != r && !best.contains_key(&(r.to_string(), kata.clone())) {
            extra.push(((r.to_string(), kata), c + 2500));
        }
    }
    let added = extra.len();

    let mut rows: Vec<(String, u64, String)> = best
        .into_iter()
        .chain(extra)
        .filter(|(_, c)| *c <= max_cost)
        .map(|((r, s), c)| (romanize(&r).unwrap(), weight(c), s))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));

    let mut text = String::with_capacity(rows.len() * 36);
    text.push_str(
        "# soup_japanese 词典 —— 由 soup-dictgen 从 Mozc 开源词典生成，请勿手工编辑。\n\
         # 来源与许可见同目录 LICENSE / NOTICE.md / LICENSE.mozc；重新生成：scripts/gen-japanese-dict.sh\n\
         # encoding: utf-8\n\
         ---\n\
         name: soup_japanese\n\
         version: \"0.1\"\n\
         sort: by_weight\n\
         use_preset_vocabulary: false\n\
         ...\n",
    );
    for (code, w, surface) in &rows {
        let _ = writeln!(text, "{surface}\t{code}\t{w}");
    }
    fs::write(&out, &text).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    eprintln!(
        "read {total} entries from {} files; dropped {bad_reading} with non-kana readings; added {added} kana entries; wrote {} entries ({:.1} MB) to {}",
        files.len(),
        rows.len(),
        text.len() as f64 / 1e6,
        out.display()
    );
}

#[cfg(test)]
mod tests {
    use super::romanize;

    fn r(s: &str) -> String {
        romanize(s).unwrap()
    }

    #[test]
    fn basics() {
        assert_eq!(r("にほんご"), "nihongo");
        assert_eq!(r("ありがとう"), "arigatou");
        assert_eq!(r("こんにちは"), "konnichiha");
        assert_eq!(r("しゃしん"), "shashin");
        assert_eq!(r("ちょっと"), "chotto");
        assert_eq!(r("まっちゃ"), "matcha");
        assert_eq!(r("がっこう"), "gakkou");
        assert_eq!(r("きんえん"), "kin'en");
        assert_eq!(r("れんあい"), "ren'ai");
        assert_eq!(r("でんわ"), "denwa");
        assert_eq!(r("ふぁいる"), "fairu");
        assert_eq!(r("てぃー"), "thi-");
        assert_eq!(r("ゔぁいおりん"), "vaiorin");
        assert_eq!(r("らーめん"), "ra-men");
        assert_eq!(r("じゅう"), "juu");
        assert_eq!(r("ぢゃ"), "dya");
        assert_eq!(r("あっ"), "axtsu");
        assert_eq!(r("ん"), "n");
    }

    #[test]
    fn rejects_non_kana() {
        assert!(romanize("1がつ").is_none());
        assert!(romanize("あ・い").is_none());
        assert!(romanize("カタカナ").is_none());
    }
}
