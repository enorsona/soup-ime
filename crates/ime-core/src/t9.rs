//! 九宫格辅助：数字串 ↔ 拼音音节。
//!
//! Rime 的 `soup_t9` 方案负责把数字串转成候选词；这个模块负责“拼音选择栏”需要的另一半：
//! 当前数字串可以是哪些拼音音节、怎么切分。纯 Rust、不依赖 librime，平台壳（尤其是 iOS）可以直接用。

/// 数字键对应的字母：2=abc 3=def 4=ghi 5=jkl 6=mno 7=pqrs 8=tuv 9=wxyz。ü 写作 v（在 8 上）。
pub fn digit_of(c: char) -> Option<char> {
    Some(match c.to_ascii_lowercase() {
        'a'..='c' => '2',
        'd'..='f' => '3',
        'g'..='i' => '4',
        'j'..='l' => '5',
        'm'..='o' => '6',
        'p'..='s' => '7',
        't'..='v' => '8',
        'w'..='z' => '9',
        _ => return None,
    })
}

/// 把拼音（字母）转成九宫格数字串。含非字母字符时返回 None。
pub fn to_digits(pinyin: &str) -> Option<String> {
    pinyin.chars().map(digit_of).collect()
}

/// 无声调拼音音节全集（ü 写作 v）。与 `data/pinyin/soup_pinyin.dict.yaml` 用到的音节一致，
/// 由 `tests::syllable_table_matches_dictionary` 保证同步。
pub const SYLLABLES: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi",
    "bian", "biao", "bie", "bin", "bing", "bo", "bu", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "cha", "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chua", "chuai", "chuan", "chuang", "chui", "chun", "chuo", "ci", "cong", "cou",
    "cu", "cuan", "cui", "cun", "cuo", "da", "dai", "dan", "dang", "dao", "de", "dei", "den",
    "deng", "di", "dia", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui",
    "dun", "duo", "e", "ei", "en", "eng", "er", "fa", "fan", "fang", "fei", "fen", "feng", "fiao",
    "fo", "fou", "fu", "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong",
    "gou", "gu", "gua", "guai", "guan", "guang", "gui", "gun", "guo", "ha", "hai", "han", "hang",
    "hao", "he", "hei", "hen", "heng", "hm", "hng", "hong", "hou", "hu", "hua", "huai", "huan",
    "huang", "hui", "hun", "huo", "ji", "jia", "jian", "jiang", "jiao", "jie", "jin", "jing",
    "jiong", "jiu", "ju", "juan", "jue", "jun", "ka", "kai", "kan", "kang", "kao", "ke", "kei",
    "ken", "keng", "kong", "kou", "ku", "kua", "kuai", "kuan", "kuang", "kui", "kun", "kuo", "la",
    "lai", "lan", "lang", "lao", "le", "lei", "len", "leng", "li", "lia", "lian", "liang", "liao",
    "lie", "lin", "ling", "liu", "lo", "long", "lou", "lu", "luan", "lun", "luo", "lv", "lve", "m",
    "ma", "mai", "man", "mang", "mao", "me", "mei", "men", "meng", "mi", "mian", "miao", "mie",
    "min", "ming", "miu", "mo", "mou", "mu", "n", "na", "nai", "nan", "nang", "nao", "ne", "nei",
    "nen", "neng", "ng", "ni", "nia", "nian", "niang", "niao", "nie", "nin", "ning", "niu", "nong",
    "nou", "nu", "nuan", "nun", "nuo", "nv", "nve", "o", "ou", "pa", "pai", "pan", "pang", "pao",
    "pei", "pen", "peng", "pi", "pian", "piao", "pie", "pin", "ping", "po", "pou", "pu", "qi",
    "qia", "qian", "qiang", "qiao", "qie", "qin", "qing", "qiong", "qiu", "qu", "quan", "que",
    "qun", "ran", "rang", "rao", "re", "ren", "reng", "ri", "rong", "rou", "ru", "rua", "ruan",
    "rui", "run", "ruo", "sa", "sai", "san", "sang", "sao", "se", "sen", "seng", "sha", "shai",
    "shan", "shang", "shao", "she", "shei", "shen", "sheng", "shi", "shou", "shu", "shua", "shuai",
    "shuan", "shuang", "shui", "shun", "shuo", "si", "song", "sou", "su", "suan", "sui", "sun",
    "suo", "ta", "tai", "tan", "tang", "tao", "te", "tei", "teng", "ti", "tian", "tiao", "tie",
    "ting", "tong", "tou", "tu", "tuan", "tui", "tun", "tuo", "wa", "wai", "wan", "wang", "wei",
    "wen", "weng", "wo", "wu", "xi", "xia", "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong",
    "xiu", "xu", "xuan", "xue", "xun", "ya", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo",
    "yong", "you", "yu", "yuan", "yue", "yun", "za", "zai", "zan", "zang", "zao", "ze", "zei",
    "zen", "zeng", "zha", "zhai", "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi",
    "zhong", "zhou", "zhu", "zhua", "zhuai", "zhuan", "zhuang", "zhui", "zhun", "zhuo", "zi",
    "zong", "zou", "zu", "zuan", "zui", "zun", "zuo",
];

/// 词典里有、但在选择栏里只是噪音的罕见/叹词音节（单字母 m n、ng、hm、hng，以及只出现在生僻字上的读音）。
/// 它们仍保留在 [`SYLLABLES`] 里（与词典同步），只是不出现在拼音选择栏和切分里。
pub const RARE: &[&str] = &["fiao", "hm", "hng", "len", "m", "n", "ng", "nia", "rua"];

fn common() -> impl Iterator<Item = &'static str> {
    SYLLABLES.iter().copied().filter(|s| !RARE.contains(s))
}

/// 恰好对应 `digits` 的音节（长度相同），如 "64" → mi、ni。不含 [`RARE`] 音节。
pub fn syllables_exact(digits: &str) -> Vec<&'static str> {
    common()
        .filter(|s| to_digits(s).as_deref() == Some(digits))
        .collect()
}

/// 以 `digits` 开头、还没打完的音节（用于最后一个未完成的音节），不含恰好匹配的。
pub fn syllables_prefix(digits: &str) -> Vec<&'static str> {
    common()
        .filter(|s| s.len() > digits.len() && to_digits(s).is_some_and(|d| d.starts_with(digits)))
        .collect()
}

/// 拼音选择栏：对数字串的前 k 位（k = 1..=6）分别列出恰好匹配的音节。
/// 返回 (k, 音节列表)，列表为空的 k 不返回。
pub fn leading_options(digits: &str) -> Vec<(usize, Vec<&'static str>)> {
    (1..=digits.len().min(6))
        .filter_map(|k| {
            let v = syllables_exact(&digits[..k]);
            (!v.is_empty()).then_some((k, v))
        })
        .collect()
}

/// 把整个数字串切成合法音节的所有方式（最多 `limit` 种，音节少的优先，即更长的音节优先）。
/// 最后一个音节允许未打完（按前缀匹配），此时返回的是它的一个补全。
pub fn segmentations(digits: &str, limit: usize) -> Vec<Vec<&'static str>> {
    fn go(
        digits: &str,
        cur: &mut Vec<&'static str>,
        out: &mut Vec<Vec<&'static str>>,
        limit: usize,
    ) {
        if out.len() >= limit {
            return;
        }
        if digits.is_empty() {
            out.push(cur.clone());
            return;
        }
        // 先试更长的音节
        for k in (1..=digits.len().min(6)).rev() {
            for s in syllables_exact(&digits[..k]) {
                cur.push(s);
                go(&digits[k..], cur, out, limit);
                cur.pop();
                if out.len() >= limit {
                    return;
                }
            }
        }
    }
    let mut out = Vec::new();
    go(digits, &mut Vec::new(), &mut out, limit.saturating_mul(8));
    out.sort_by_key(|s| s.len());
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digit_mapping() {
        assert_eq!(to_digits("nihao").as_deref(), Some("64426"));
        assert_eq!(to_digits("lv").as_deref(), Some("58"));
        assert_eq!(to_digits("zhongwen").as_deref(), Some("94664936"));
        assert!(to_digits("ni3").is_none());
    }

    #[test]
    fn options_for_digits() {
        let o = syllables_exact("64");
        assert!(
            o.contains(&"ni") && o.contains(&"mi") && !o.contains(&"ng"),
            "{o:?}"
        );
        assert!(syllables_exact("426").contains(&"hao") || syllables_exact("426").contains(&"gao"));
        assert!(
            syllables_prefix("64").contains(&"nian") || syllables_prefix("64").contains(&"ning")
        );
        let lead = leading_options("64426");
        assert!(lead.iter().any(|(k, v)| *k == 2 && v.contains(&"ni")));
        let segs = segmentations("64426", 20);
        assert!(segs.iter().any(|s| s == &vec!["ni", "hao"]), "{segs:?}");
    }

    #[test]
    fn syllable_table_is_sorted_and_unique() {
        let mut v = SYLLABLES.to_vec();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), SYLLABLES.len());
        assert_eq!(v, SYLLABLES);
    }

    /// 内置音节表必须和生成的词典用到的音节完全一致（词典存在时才检查）。
    #[test]
    fn syllable_table_matches_dictionary() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/pinyin/soup_pinyin.dict.yaml");
        let Ok(text) = std::fs::read_to_string(p) else {
            return;
        };
        let mut used = std::collections::BTreeSet::new();
        for line in text.lines().skip_while(|l| *l != "...").skip(1) {
            if let Some(code) = line.split('\t').nth(1) {
                used.extend(code.split(' ').map(str::to_string));
            }
        }
        let table: std::collections::BTreeSet<String> =
            SYLLABLES.iter().map(|s| s.to_string()).collect();
        assert_eq!(
            used, table,
            "dictionary syllables differ from t9::SYLLABLES"
        );
    }
}
