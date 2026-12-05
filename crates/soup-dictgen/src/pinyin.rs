//! 全拼词典生成：jieba `dict.txt`（词 + 词频）+ mozillazg `pinyin-data`（单字读音）+ `phrase-pinyin-data`（词语读音）
//! → Rime `soup_pinyin.dict.yaml`。
//!
//!   soup-dictgen pinyin --jieba F --pinyin-data F --phrase-pinyin F --out F [--min-freq N] [--weight-scale N] [--keep-interjections]
//!
//! 规则（没有任何手写词条）：
//! - 读音一律无声调，ü 写成 v（nv、lv），ê 写成 e，ḿ ń ň ǹ 写成 m n。
//! - 单字：`pinyin-data/pinyin.txt` 里的所有 CJK 字、所有读音。weight = jieba 单字词频 × 读音排名占比
//!   （排名按 pinyin-data 给出的顺序，第一个是最常用读音）；jieba 没有的字 weight = 1。
//! - 词语（≥2 字）：jieba 里只含汉字、词频 ≥ --min-freq 的词，再加 phrase-pinyin-data 里有但 jieba 没有的词（weight = 5）。
//!   读音按优先级：
//!   1. `exact`   —— phrase-pinyin-data 里有这个词的读音（有多行就都收，按排名分摊词频）；
//!   2. `composed`—— 没有时，用词典里已有的更短词语的读音拼出整词（动态规划，优先长片段，如 银行卡 = 银行 + 卡），
//!                   这样 “银行卡” 里的 “行” 读 háng 而不是单字的第一个读音 xíng；
//!   3. `chars`   —— 实在拼不出才逐字取第一个读音（最常用读音）。其中含多音字的词记为 `chars_polyphone`（读音可能出错）。
//! - 去掉含叹词音节 n / ng / m / hm / hng 的读音（嗯、哼、唔…仍可用 en / heng / wu 等常规读音输入）。
//!   否则 `gong'n` 里的 n 会被当成完整音节「嗯」，整句「共嗯」压过简拼「功能」。`--keep-interjections` 可保留。
//! - 输出按 (读音, weight 降序, 词) 排序，结果完全确定。
//! - 统计信息打印到 stderr。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c) || c == '〇'
}

/// 带声调拼音 → 无声调、ü→v 的小写 ASCII。无法规范化时返回 None。
pub fn plain(syl: &str) -> Option<String> {
    let mut out = String::new();
    for c in syl.chars() {
        let m = match c {
            'a'..='z' => c,
            'ā' | 'á' | 'ǎ' | 'à' | 'ɑ' => 'a',
            'ē' | 'é' | 'ě' | 'è' | 'ê' | 'ế' | 'ề' => 'e',
            'ī' | 'í' | 'ǐ' | 'ì' => 'i',
            'ō' | 'ó' | 'ǒ' | 'ò' => 'o',
            'ū' | 'ú' | 'ǔ' | 'ù' => 'u',
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => 'v',
            'ḿ' => 'm',
            'ń' | 'ň' | 'ǹ' => 'n',
            'ɡ' => 'g',
            '\u{0300}'..='\u{036f}' => continue, // 组合声调符号
            _ => return None,
        };
        out.push(m);
    }
    (!out.is_empty()).then_some(out)
}

fn dedup(v: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    v.into_iter().filter(|s| seen.insert(s.clone())).collect()
}

/// 读音排名占比：1, 1/4, 1/10, 1/20, … 归一化。
/// 全部权重统一放大的倍数。librime 的整句组词（Poet）对每个词有固定的惩罚量，权重放大等于降低“多分几个词”的惩罚；
/// 词频原值（jieba 词频，最大约 2×10^4）太小时整句会倾向于拆成很多生僻单字词。倍数由评测集扫描得到
/// （见 README 的“拼音评测”）：3×10^5 ~ 10^7 是平台期，取 3×10^6；过大（≥10^8）整句反而变差。
const WEIGHT_SCALE: u64 = 3_000_000;

const MAX_ALT: usize = 3;
/// 备选读音至少要有最佳读音的这个比例才收（避免为极少见读音加条目）。
const MIN_ALT_SHARE: f64 = 0.12;

fn shares(n: usize) -> Vec<f64> {
    const RAW: [f64; 5] = [1.0, 0.25, 0.1, 0.05, 0.03];
    let raw: Vec<f64> = (0..n).map(|i| RAW[i.min(RAW.len() - 1)]).collect();
    let sum: f64 = raw.iter().sum();
    raw.into_iter().map(|x| x / sum).collect()
}

#[derive(Default)]
struct Stats {
    chars: usize,
    char_readings: usize,
    words: usize,
    exact: usize,
    composed: usize,
    chars_fallback: usize,
    chars_polyphone: usize,
    with_alternates: usize,
    phrase_only: usize,
    jieba_skipped_noncjk: usize,
    jieba_skipped_lowfreq: usize,
    phrase_bad_lines: usize,
    char_reading_bad: usize,
    interjection_dropped: usize,
}

/// 只当叹词用、又会和简拼冲突的音节。
const INTERJECTION_SYLLABLES: &[&str] = &["n", "ng", "m", "hm", "hng"];

pub fn run(args: Vec<String>) {
    let (mut jieba, mut pd, mut pp, mut out) = (None, None, None, None);
    let mut min_freq: u64 = 3;
    let mut weight_scale: u64 = WEIGHT_SCALE;
    let mut keep_interjections = false;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--jieba" => jieba = it.next().map(PathBuf::from),
            "--pinyin-data" => pd = it.next().map(PathBuf::from),
            "--phrase-pinyin" => pp = it.next().map(PathBuf::from),
            "--out" => out = it.next().map(PathBuf::from),
            "--keep-interjections" => keep_interjections = true,
            "--weight-scale" => {
                weight_scale = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .expect("--weight-scale N")
            }
            "--min-freq" => {
                min_freq = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .expect("--min-freq N")
            }
            _ => usage(),
        }
    }
    let (Some(jieba), Some(pd), Some(pp), Some(out)) = (jieba, pd, pp, out) else {
        usage()
    };
    let read =
        |p: &PathBuf| fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut st = Stats::default();

    // 单字读音：char -> [syllable...]（保持来源顺序）
    let mut char_py: BTreeMap<char, Vec<String>> = BTreeMap::new();
    for line in read(&pd).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let body = line.split('#').next().unwrap();
        let Some((code, pys)) = body.split_once(':') else {
            continue;
        };
        let Some(ch) = code
            .trim()
            .strip_prefix("U+")
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32)
        else {
            continue;
        };
        if !is_cjk(ch) {
            continue;
        }
        let mut v = Vec::new();
        for p in pys.split(',') {
            match plain(p.trim()) {
                Some(s) => v.push(s),
                None => st.char_reading_bad += 1,
            }
        }
        let v = dedup(v);
        if !v.is_empty() {
            st.char_readings += v.len();
            char_py.insert(ch, v);
        }
    }
    st.chars = char_py.len();

    // 词语读音：word -> [reading(Vec<syllable>)...]
    let mut phrase_py: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for line in read(&pp).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let body = line.split('#').next().unwrap();
        let Some((w, pys)) = body.split_once(':') else {
            continue;
        };
        let w = w.trim();
        let syl: Option<Vec<String>> = pys.split_whitespace().map(plain).collect();
        match syl {
            Some(s) if s.len() == w.chars().count() && w.chars().all(is_cjk) => {
                let e = phrase_py.entry(w.to_string()).or_default();
                if !e.contains(&s) {
                    e.push(s);
                }
            }
            _ => st.phrase_bad_lines += 1,
        }
    }

    // jieba：词 -> 词频
    let mut freq: BTreeMap<String, u64> = BTreeMap::new();
    for line in read(&jieba).lines() {
        let mut f = line.split_whitespace();
        let (Some(w), Some(n)) = (f.next(), f.next()) else {
            continue;
        };
        let Ok(n) = n.parse::<u64>() else { continue };
        if !w.chars().all(is_cjk) {
            st.jieba_skipped_noncjk += 1;
            continue;
        }
        if w.chars().count() >= 2 && n < min_freq {
            st.jieba_skipped_lowfreq += 1;
            continue;
        }
        freq.insert(w.to_string(), n);
    }

    let mut rows: Vec<(String, u64, String)> = Vec::new(); // (code, weight, word)

    // 单字
    for (&ch, pys) in &char_py {
        let f = freq.get(&ch.to_string()).copied().unwrap_or(1) as f64;
        for (p, s) in pys.iter().zip(shares(pys.len())) {
            rows.push((p.clone(), ((f * s).round() as u64).max(1), ch.to_string()));
        }
    }

    // 词语
    let mut words: BTreeMap<String, u64> = freq
        .iter()
        .filter(|(w, _)| w.chars().count() >= 2)
        .map(|(w, &n)| (w.clone(), n))
        .collect();
    for w in phrase_py.keys() {
        if w.chars().count() >= 2 && !words.contains_key(w) {
            words.insert(w.clone(), 5);
            st.phrase_only += 1;
        }
    }
    for (w, &f) in &words {
        st.words += 1;
        let cs: Vec<char> = w.chars().collect();
        if cs.iter().any(|c| !char_py.contains_key(c)) && !phrase_py.contains_key(w) {
            continue; // 有字没有任何读音：无法编码，跳过
        }
        let readings: Vec<Vec<String>> = if let Some(r) = phrase_py.get(w) {
            st.exact += 1;
            r.clone()
        } else {
            // 动态规划：长片段 cost 1，单字 cost 3；每个片段给出候选读音列表
            let n = cs.len();
            let mut best: Vec<Option<(u32, usize)>> = vec![None; n + 1];
            best[0] = Some((0, 0));
            for i in 0..n {
                let Some((c0, _)) = best[i] else { continue };
                for j in (i + 1)..=n {
                    let piece: String = cs[i..j].iter().collect();
                    let cost = if j - i >= 2 && j - i < n && phrase_py.contains_key(&piece) {
                        1
                    } else if j - i == 1 {
                        3
                    } else {
                        continue;
                    };
                    if best[j].is_none_or(|(c, _)| c0 + cost < c) {
                        best[j] = Some((c0 + cost, i));
                    }
                }
            }
            let mut pieces = Vec::new();
            let mut j = n;
            while j > 0 {
                let (_, i) = best[j].unwrap();
                pieces.push((i, j));
                j = i;
            }
            pieces.reverse();
            // 每个位置的候选 (音节序列, 占比)；整词读音 = 各位置候选的乘积，取占比最高的前 MAX_ALT 个
            let mut positions: Vec<Vec<(Vec<String>, f64)>> = Vec::new();
            let mut used_phrase = false;
            let mut polyphone = false;
            for (i, j) in pieces {
                if j - i >= 2 {
                    used_phrase = true;
                    let piece: String = cs[i..j].iter().collect();
                    positions.push(vec![(phrase_py[&piece][0].clone(), 1.0)]);
                } else {
                    let pys = &char_py[&cs[i]];
                    polyphone |= pys.len() > 1;
                    positions.push(
                        pys.iter()
                            .zip(shares(pys.len()))
                            .map(|(p, s)| (vec![p.clone()], s))
                            .collect(),
                    );
                }
            }
            let mut combos: Vec<(Vec<String>, f64)> = vec![(Vec::new(), 1.0)];
            for opts in &positions {
                let mut next = Vec::new();
                for (syl, sh) in &combos {
                    for (o, os) in opts {
                        let mut v = syl.clone();
                        v.extend(o.iter().cloned());
                        next.push((v, sh * os));
                    }
                }
                next.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
                next.truncate(MAX_ALT);
                combos = next;
            }
            let best_share = combos[0].1;
            combos.retain(|(_, s)| *s >= MIN_ALT_SHARE * best_share.max(1e-9) || *s == best_share);
            if used_phrase {
                st.composed += 1;
            } else {
                st.chars_fallback += 1;
                if polyphone {
                    st.chars_polyphone += 1;
                }
            }
            if combos.len() > 1 {
                st.with_alternates += 1;
            }
            let total: f64 = combos.iter().map(|c| c.1).sum();
            for (syl, sh) in combos {
                rows.push((
                    syl.join(" "),
                    ((f as f64 * sh / total).round() as u64).max(1),
                    w.clone(),
                ));
            }
            continue;
        };
        for (r, s) in readings.iter().zip(shares(readings.len())) {
            rows.push((
                r.join(" "),
                ((f as f64 * s).round() as u64).max(1),
                w.clone(),
            ));
        }
    }

    if !keep_interjections {
        let before = rows.len();
        rows.retain(|r| !r.0.split(' ').any(|s| INTERJECTION_SYLLABLES.contains(&s)));
        st.interjection_dropped = before - rows.len();
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    rows.dedup();
    let mut text = String::with_capacity(rows.len() * 32);
    text.push_str(
        "# soup_pinyin 全拼词典 —— 由 soup-dictgen 从 jieba（MIT）+ pinyin-data（MIT / Unicode）+ phrase-pinyin-data（MIT）生成，请勿手工编辑。\n\
         # 来源与许可见同目录 LICENSE / NOTICE.md；重新生成：scripts/gen-pinyin-dict.sh\n\
         # encoding: utf-8\n\
         ---\n\
         name: soup_pinyin\n\
         version: \"0.1\"\n\
         sort: by_weight\n\
         use_preset_vocabulary: false\n\
         ...\n",
    );
    for (code, w, word) in &rows {
        let _ = writeln!(text, "{word}\t{code}\t{}", w * weight_scale);
    }
    fs::write(&out, &text).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let _ = HashMap::<u8, u8>::new();
    eprintln!(
        "chars: {} ({} readings); words: {} (jieba >= {min_freq}; {} only from phrase-pinyin-data)\n\
         word readings: exact={} composed-from-shorter-phrases={} per-char-fallback={} (of which contain polyphonic chars={}); words given alternate readings={}\n\
         skipped: jieba non-CJK={} jieba low-freq={} bad phrase lines={} bad char readings={} interjection readings (n/ng/m/hm/hng)={}\n\
         wrote {} entries ({:.1} MB) to {}",
        st.chars,
        st.char_readings,
        st.words,
        st.phrase_only,
        st.exact,
        st.composed,
        st.chars_fallback,
        st.chars_polyphone,
        st.with_alternates,
        st.jieba_skipped_noncjk,
        st.jieba_skipped_lowfreq,
        st.phrase_bad_lines,
        st.char_reading_bad,
        st.interjection_dropped,
        rows.len(),
        text.len() as f64 / 1e6,
        out.display()
    );
}

fn usage() -> ! {
    eprintln!("usage: soup-dictgen pinyin --jieba F --pinyin-data F --phrase-pinyin F --out F [--min-freq N] [--weight-scale N] [--keep-interjections]");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_tones_and_umlaut() {
        assert_eq!(plain("zhōng").unwrap(), "zhong");
        assert_eq!(plain("lǜ").unwrap(), "lv");
        assert_eq!(plain("nǚ").unwrap(), "nv");
        assert_eq!(plain("lüè").unwrap(), "lve");
        assert_eq!(plain("ḿ").unwrap(), "m");
        assert_eq!(plain("ê̄").unwrap(), "e");
        assert_eq!(plain("ếr").unwrap(), "er");
        assert!(plain("zhong1").is_none());
    }

    #[test]
    fn rank_shares_sum_to_one() {
        for n in 1..6 {
            let s: f64 = shares(n).iter().sum();
            assert!((s - 1.0).abs() < 1e-9);
        }
        assert!(shares(2)[0] > shares(2)[1]);
    }
}
