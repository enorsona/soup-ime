//! 指名符号：输入串拼出一个符号名时（拼音 youjiantou → →，罗马字 yajirushi → →），
//! 把这个符号固定放在第 5 个候选（候选不足 5 个时放在最后）。
//!
//! 表 `data/symbols/soup_symbols.tsv` 由 `scripts/gen-symbols.sh` 生成（CLDR zh 注释 + Mozc symbol.tsv + 本项目 extra.tsv），
//! 直接编进二进制，不依赖 Rime 的 lua 插件。

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../../../data/symbols/soup_symbols.tsv");

/// 候选里符号固定占的位置（0 起算 = 第 5 个）。
pub const SYMBOL_SLOT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolMode {
    /// 全拼：key 为无分隔拼音
    Pinyin,
    /// 日文：key 为平假名（输入的罗马字先转成假名）
    Japanese,
}

fn table() -> &'static HashMap<(u8, &'static str), &'static str> {
    static T: OnceLock<HashMap<(u8, &'static str), &'static str>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        for line in TABLE.lines() {
            if line.starts_with('#') {
                continue;
            }
            let mut f = line.split('\t');
            let (Some(mode), Some(key), Some(sym)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            let mode = match mode {
                "zh" => 0,
                "ja" => 1,
                _ => continue,
            };
            m.entry((mode, key)).or_insert(sym); // 同一个 key 取第一行（优先级最高）
        }
        m
    })
}

/// 由 Rime 的预编辑串（未选词时就是输入码，可能带空格/撇号分隔）查符号。预编辑里已有汉字等其他字符时返回 None。
pub fn lookup(mode: SymbolMode, preedit: &str) -> Option<&'static str> {
    match mode {
        SymbolMode::Pinyin => {
            if !preedit
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == ' ' || c == '\'')
            {
                return None;
            }
            let key: String = preedit.chars().filter(|c| c.is_ascii_lowercase()).collect();
            table().get(&(0, key.as_str())).copied()
        }
        SymbolMode::Japanese => {
            if !preedit
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == ' ' || c == '\'' || c == '-')
            {
                return None;
            }
            let romaji: String = preedit.chars().filter(|c| *c != ' ').collect();
            let kana = romaji_to_hiragana(&romaji)?;
            table().get(&(1, kana.as_str())).copied()
        }
    }
}

/// 罗马字 → 平假名（Hepburn 与训令式都认：shi/si、chi/ti、tsu/tu、fu/hu、ji/zi、sha/sya…；
/// nn / n' / 辅音前与词尾的 n → ん；双写辅音 → っ；- → ー）。不能完整转换时返回 None。
pub fn romaji_to_hiragana(s: &str) -> Option<String> {
    const TABLE: &[(&str, &str)] = &[
        // 3 字母
        ("shi", "し"),
        ("chi", "ち"),
        ("tsu", "つ"),
        ("sha", "しゃ"),
        ("shu", "しゅ"),
        ("sho", "しょ"),
        ("she", "しぇ"),
        ("cha", "ちゃ"),
        ("chu", "ちゅ"),
        ("cho", "ちょ"),
        ("che", "ちぇ"),
        ("kya", "きゃ"),
        ("kyu", "きゅ"),
        ("kyo", "きょ"),
        ("gya", "ぎゃ"),
        ("gyu", "ぎゅ"),
        ("gyo", "ぎょ"),
        ("sya", "しゃ"),
        ("syu", "しゅ"),
        ("syo", "しょ"),
        ("zya", "じゃ"),
        ("zyu", "じゅ"),
        ("zyo", "じょ"),
        ("jya", "じゃ"),
        ("jyu", "じゅ"),
        ("jyo", "じょ"),
        ("tya", "ちゃ"),
        ("tyu", "ちゅ"),
        ("tyo", "ちょ"),
        ("cya", "ちゃ"),
        ("cyu", "ちゅ"),
        ("cyo", "ちょ"),
        ("dya", "ぢゃ"),
        ("dyu", "ぢゅ"),
        ("dyo", "ぢょ"),
        ("nya", "にゃ"),
        ("nyu", "にゅ"),
        ("nyo", "にょ"),
        ("hya", "ひゃ"),
        ("hyu", "ひゅ"),
        ("hyo", "ひょ"),
        ("bya", "びゃ"),
        ("byu", "びゅ"),
        ("byo", "びょ"),
        ("pya", "ぴゃ"),
        ("pyu", "ぴゅ"),
        ("pyo", "ぴょ"),
        ("mya", "みゃ"),
        ("myu", "みゅ"),
        ("myo", "みょ"),
        ("rya", "りゃ"),
        ("ryu", "りゅ"),
        ("ryo", "りょ"),
        ("xtu", "っ"),
        ("ltu", "っ"),
        ("xya", "ゃ"),
        ("xyu", "ゅ"),
        ("xyo", "ょ"),
        ("lya", "ゃ"),
        ("lyu", "ゅ"),
        ("lyo", "ょ"),
        ("thi", "てぃ"),
        ("dhi", "でぃ"),
        // 2 字母
        ("ka", "か"),
        ("ki", "き"),
        ("ku", "く"),
        ("ke", "け"),
        ("ko", "こ"),
        ("ga", "が"),
        ("gi", "ぎ"),
        ("gu", "ぐ"),
        ("ge", "げ"),
        ("go", "ご"),
        ("sa", "さ"),
        ("si", "し"),
        ("su", "す"),
        ("se", "せ"),
        ("so", "そ"),
        ("za", "ざ"),
        ("zi", "じ"),
        ("zu", "ず"),
        ("ze", "ぜ"),
        ("zo", "ぞ"),
        ("ja", "じゃ"),
        ("ji", "じ"),
        ("ju", "じゅ"),
        ("je", "じぇ"),
        ("jo", "じょ"),
        ("ta", "た"),
        ("ti", "ち"),
        ("tu", "つ"),
        ("te", "て"),
        ("to", "と"),
        ("da", "だ"),
        ("di", "ぢ"),
        ("du", "づ"),
        ("de", "で"),
        ("do", "ど"),
        ("na", "な"),
        ("ni", "に"),
        ("nu", "ぬ"),
        ("ne", "ね"),
        ("no", "の"),
        ("ha", "は"),
        ("hi", "ひ"),
        ("hu", "ふ"),
        ("he", "へ"),
        ("ho", "ほ"),
        ("fa", "ふぁ"),
        ("fi", "ふぃ"),
        ("fu", "ふ"),
        ("fe", "ふぇ"),
        ("fo", "ふぉ"),
        ("ba", "ば"),
        ("bi", "び"),
        ("bu", "ぶ"),
        ("be", "べ"),
        ("bo", "ぼ"),
        ("pa", "ぱ"),
        ("pi", "ぴ"),
        ("pu", "ぷ"),
        ("pe", "ぺ"),
        ("po", "ぽ"),
        ("ma", "ま"),
        ("mi", "み"),
        ("mu", "む"),
        ("me", "め"),
        ("mo", "も"),
        ("ya", "や"),
        ("yu", "ゆ"),
        ("yo", "よ"),
        ("ra", "ら"),
        ("ri", "り"),
        ("ru", "る"),
        ("re", "れ"),
        ("ro", "ろ"),
        ("la", "ら"),
        ("li", "り"),
        ("lu", "る"),
        ("le", "れ"),
        ("lo", "ろ"),
        ("wa", "わ"),
        ("wi", "うぃ"),
        ("we", "うぇ"),
        ("wo", "を"),
        ("va", "ゔぁ"),
        ("vi", "ゔぃ"),
        ("vu", "ゔ"),
        ("ve", "ゔぇ"),
        ("vo", "ゔぉ"),
        ("xa", "ぁ"),
        ("xi", "ぃ"),
        ("xu", "ぅ"),
        ("xe", "ぇ"),
        ("xo", "ぉ"),
        ("nn", "ん"),
        ("n'", "ん"),
        // 1 字母
        ("a", "あ"),
        ("i", "い"),
        ("u", "う"),
        ("e", "え"),
        ("o", "お"),
        ("-", "ー"),
    ];
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    'outer: while i < b.len() {
        let c = b[i];
        // 双写辅音 → っ（nn 除外）
        if i + 1 < b.len() && c == b[i + 1] && c.is_ascii_lowercase() && !b"aiueon".contains(&c) {
            out.push('っ');
            i += 1;
            continue;
        }
        // tch → っち
        if c == b't' && b[i..].starts_with(b"tch") {
            out.push('っ');
            i += 1;
            continue;
        }
        for len in [3, 2, 1] {
            if i + len <= b.len() {
                let piece = &s[i..i + len];
                if let Some((_, k)) = TABLE.iter().find(|(r, _)| *r == piece) {
                    out.push_str(k);
                    i += len;
                    continue 'outer;
                }
            }
        }
        // 单独的 n：词尾或后面不是元音 / y → ん
        if c == b'n' {
            let next = b.get(i + 1).copied();
            if next.is_none_or(|n| !b"aiueoy".contains(&n)) {
                out.push('ん');
                i += 1;
                continue;
            }
        }
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn romaji() {
        for (r, k) in [
            ("yajirushi", "やじるし"),
            ("yazirusi", "やじるし"),
            ("hoshi", "ほし"),
            ("kitte", "きって"),
            ("shinbun", "しんぶん"),
            ("kin'en", "きんえん"),
            ("konnnichiha", "こんにちは"),
            ("ra-men", "らーめん"),
            ("matcha", "まっちゃ"),
            ("nihon", "にほん"),
        ] {
            assert_eq!(romaji_to_hiragana(r).as_deref(), Some(k), "{r}");
        }
        assert_eq!(romaji_to_hiragana("qx"), None);
    }

    #[test]
    fn lookups() {
        assert_eq!(lookup(SymbolMode::Pinyin, "you jian tou"), Some("→"));
        assert_eq!(lookup(SymbolMode::Pinyin, "you'jian'tou"), Some("→"));
        assert_eq!(lookup(SymbolMode::Pinyin, "yue deng yu"), Some("≈"));
        assert_eq!(lookup(SymbolMode::Pinyin, "右jian tou"), None);
        assert_eq!(lookup(SymbolMode::Pinyin, "ni hao"), None);
        assert_eq!(lookup(SymbolMode::Japanese, "ya ji ru shi"), Some("→"));
        assert_eq!(lookup(SymbolMode::Japanese, "kome"), Some("※"));
    }
}
