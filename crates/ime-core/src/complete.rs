//! 末音节前缀补全：只把**最后一个音节**当成前缀（`ne` → `nei/nen/neng`），
//! 不去改前面的音节，也不做整词替换。用于 `gongne` / `gongnen` → 功能。
//!
//! 查的是全拼词典里的整词（不是 Rime 拼出来的单字句），按词频排序。

use crate::t9::SYLLABLES;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
pub struct Phrase {
    pub text: String,
    pub weight: u64,
    pub last: String,
}

pub struct PhraseIndex {
    /// 前 n-1 个音节（空格分隔）→ 以它开头的 n 音节词。
    by_head: HashMap<String, Vec<Phrase>>,
}

impl PhraseIndex {
    pub fn load(dict: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dict).ok()?;
        Some(Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let mut by_head: HashMap<String, Vec<(String, u64, String)>> = HashMap::new();
        let mut body = false;
        for line in text.lines() {
            if !body {
                body = line == "...";
                continue;
            }
            let mut f = line.split('\t');
            let (Some(word), Some(code), Some(wt)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            if word.chars().count() < 2 || !code.contains(' ') {
                continue;
            }
            let Ok(wt) = wt.parse::<u64>() else { continue };
            let Some((head, last)) = code.rsplit_once(' ') else {
                continue;
            };
            by_head.entry(head.to_string()).or_default().push((
                last.to_string(),
                wt,
                word.to_string(),
            ));
        }
        let by_head = by_head
            .into_iter()
            .map(|(k, mut v)| {
                // 同一读音取 weight 最高的那个写法；再按 weight 降序
                v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
                v.dedup_by(|a, b| a.0 == b.0);
                v.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
                let v = v
                    .into_iter()
                    .map(|(last, weight, text)| Phrase { text, weight, last })
                    .collect();
                (k, v)
            })
            .collect();
        Self { by_head }
    }

    /// `head` 为已完整的前若干音节，`last` 是最后一个完整音节。
    /// 返回末音节严格更长（`last` 是其前缀）的整词，已按 weight 降序。
    pub fn extend_last(&self, head: &[&str], last: &str) -> Vec<&Phrase> {
        if last.is_empty() || head.is_empty() {
            return Vec::new();
        }
        let key = head.join(" ");
        let Some(v) = self.by_head.get(&key) else {
            return Vec::new();
        };
        v.iter()
            .filter(|p| p.last.len() > last.len() && p.last.starts_with(last))
            .collect()
    }

    /// 同一组音节的精确匹配词里，最高 weight（没有则为 0）。
    pub fn exact_best(&self, head: &[&str], last: &str) -> u64 {
        let key = head.join(" ");
        self.by_head
            .get(&key)
            .into_iter()
            .flatten()
            .filter(|p| p.last == last)
            .map(|p| p.weight)
            .max()
            .unwrap_or(0)
    }
}

/// 进程内缓存（按词典路径）。
pub fn index(dict: &Path) -> Option<&'static PhraseIndex> {
    static C: OnceLock<Mutex<HashMap<std::path::PathBuf, &'static PhraseIndex>>> = OnceLock::new();
    let map = C.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = g.get(dict) {
        return Some(*p);
    }
    let idx = PhraseIndex::load(dict)?;
    let leaked: &'static PhraseIndex = Box::leak(Box::new(idx));
    g.insert(dict.to_path_buf(), leaked);
    Some(leaked)
}

/// 从预编辑串取出纯拼音音节。含已上屏的汉字或其他字符时返回 None。
/// 有空格/撇号时按分隔切；否则用从左到右最长匹配切成完整音节。
pub fn pinyin_syllables(preedit: &str) -> Option<Vec<&str>> {
    if !preedit
        .chars()
        .all(|c| c.is_ascii_lowercase() || c == ' ' || c == '\'')
    {
        return None;
    }
    let has_delim = preedit.chars().any(|c| c == ' ' || c == '\'');
    let parts: Vec<&str> = preedit
        .split(|c: char| c == ' ' || c == '\'')
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    if has_delim || parts.len() > 1 {
        return Some(parts);
    }
    greedy_syllables(parts[0])
}

/// 从左到右最长匹配，整串必须由完整音节组成。
fn greedy_syllables(input: &str) -> Option<Vec<&str>> {
    let set = syllable_set();
    let mut out = Vec::new();
    let mut i = 0;
    while i < input.len() {
        let mut hit = None;
        for len in (1..=6).rev() {
            if i + len <= input.len() && set.contains(&input[i..i + len]) {
                hit = Some(len);
                break;
            }
        }
        let len = hit?;
        out.push(&input[i..i + len]);
        i += len;
    }
    Some(out)
}

fn syllable_set() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| SYLLABLES.iter().copied().collect())
}

/// 末音节是完整音节、前面至少还有一个音节时，查补全词。
/// 只在补全词的 weight 不低于「已输入音节的精确匹配词」时采用，避免 我萌 压过 我们。
pub struct Completions {
    pub phrases: Vec<Phrase>,
    /// 没有与已输入音节精确匹配的词时，补全可以占首位（gongne → 功能）。
    /// 已有精确匹配词时只插在第 2 位及以后，避免 学习 被 学校 抢走。
    pub take_first: bool,
}

pub fn last_syllable_completions(index: &PhraseIndex, preedit: &str, limit: usize) -> Completions {
    let empty = Completions {
        phrases: Vec::new(),
        take_first: false,
    };
    let Some(parts) = pinyin_syllables(preedit) else {
        return empty;
    };
    if parts.len() < 2 {
        return empty;
    }
    let last = *parts.last().unwrap();
    let head = &parts[..parts.len() - 1];
    if !syllable_set().contains(last) {
        return empty; // 不完整的末段交给 Rime 自己的 enable_completion
    }
    let floor = index.exact_best(head, last);
    let take_first = floor == 0;
    let phrases = index
        .extend_last(head, last)
        .into_iter()
        .filter(|p| p.weight >= floor && p.weight > 0)
        .take(limit)
        .cloned()
        .collect();
    Completions {
        phrases,
        take_first,
    }
}

/// 输入是否是单个字母（无分隔）。
pub fn is_single_letter(preedit: &str) -> bool {
    let mut cs = preedit.chars().filter(|c| c != &' ' && c != &'\'');
    match (cs.next(), cs.next()) {
        (Some(c), None) => c.is_ascii_lowercase(),
        _ => false,
    }
}

/// 看起来像英文单词候选（纯 ASCII 字母，可带撇号）。
pub fn is_english_word(text: &str) -> bool {
    let mut has_alpha = false;
    for c in text.chars() {
        if c.is_ascii_alphabetic() {
            has_alpha = true;
        } else if c != '\'' {
            return false;
        }
    }
    has_alpha
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> PhraseIndex {
        PhraseIndex::parse(
            "...\n\
             功能\tgong neng\t9000\n\
             宫女\tgong nv\t1000\n\
             共嫩\tgong nen\t10\n\
             我们\two men\t8000\n\
             我萌\two meng\t50\n\
             你好\tni hao\t7000\n",
        )
    }

    #[test]
    fn gongne_and_gongnen() {
        let idx = tiny();
        let a = last_syllable_completions(&idx, "gong ne", 5);
        assert!(a.take_first);
        assert_eq!(
            a.phrases[0].text,
            "功能",
            "{:?}",
            a.phrases.iter().map(|p| &p.text).collect::<Vec<_>>()
        );
        let b = last_syllable_completions(&idx, "gongnen", 5);
        // tiny 词典里有精确匹配「共嫩」，不能抢首位
        assert!(!b.take_first);
        assert_eq!(b.phrases[0].text, "功能");
        let c = last_syllable_completions(&idx, "wo men", 5);
        assert!(!c.take_first);
        assert!(c.phrases.is_empty(), "我萌 must not outrank 我们");
        assert!(last_syllable_completions(&idx, "ne", 5).phrases.is_empty());
        assert!(last_syllable_completions(&idx, "gong neng q", 5)
            .phrases
            .is_empty());
        assert!(last_syllable_completions(&idx, "ni hao", 5)
            .phrases
            .is_empty());
    }

    #[test]
    fn single_letter_and_english() {
        assert!(is_single_letter("s"));
        assert!(is_single_letter("s "));
        assert!(!is_single_letter("sh"));
        assert!(!is_single_letter("s s"));
        assert!(is_english_word("hello"));
        assert!(is_english_word("don't"));
        assert!(is_english_word("OK"));
        assert!(!is_english_word("是"));
        assert!(!is_english_word("啊"));
    }
}
