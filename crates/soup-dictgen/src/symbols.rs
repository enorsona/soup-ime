//! 符号名表生成：CLDR `annotations/zh.xml`（Unicode License V3）+ Mozc `symbol.tsv`（BSD-3）+ 我们自己的 `data/symbols/extra.tsv`（MIT）
//! → `data/symbols/soup_symbols.tsv`（编进 ime-core，运行时把“拼写出符号名”的输入对应的符号固定放在第 5 个候选）。
//!
//!   soup-dictgen symbols --cldr-zh F --mozc-symbol F --extra F --pinyin-dict F --out F
//!
//! - zh：CLDR 的 `type="tts"` 名称（只取单个码位且 < U+1F000 的符号，不收 emoji 与组合序列），
//!   另加去掉「的」、去掉开头「向」的变体（向右的箭头 → 右箭头）。名称须全为汉字、≥ 2 字。
//!   汉字名用 soup_pinyin 词典转拼音：动态规划切成词典里的词（片段最少），每段取 weight 最高的读音。
//! - ja：Mozc symbol.tsv 中 POS 为 記号 / 括弧開 / 括弧閉 的行，取第一个平假名读音（主名称，如 やじるし），≥ 2 字，跳过泛称 きごう。
//! - 优先级：extra.tsv > CLDR / Mozc（按来源文件顺序）。同一 (mode, key) 运行时取第一行。
//! - 输出：`mode<TAB>key<TAB>symbol`，zh 的 key 是无分隔拼音，ja 的 key 是平假名。

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
}

fn is_hiragana_key(s: &str) -> bool {
    s.chars().count() >= 2
        && s.chars()
            .all(|c| ('\u{3041}'..='\u{3096}').contains(&c) || c == 'ー')
}

/// 词 → (读音, weight) 中 weight 最高的读音。
pub struct PinyinLexicon {
    best: HashMap<String, (String, u64)>,
    max_len: usize,
}

impl PinyinLexicon {
    pub fn parse(dict: &str) -> Self {
        let mut best: HashMap<String, (String, u64)> = HashMap::new();
        let mut in_body = false;
        let mut max_len = 1;
        for line in dict.lines() {
            if !in_body {
                in_body = line == "...";
                continue;
            }
            let mut f = line.split('\t');
            let (Some(w), Some(code), Some(wt)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            let Ok(wt) = wt.parse::<u64>() else { continue };
            max_len = max_len.max(w.chars().count());
            let e = best.entry(w.to_string()).or_insert((code.to_string(), wt));
            if wt > e.1 {
                *e = (code.to_string(), wt);
            }
        }
        Self { best, max_len }
    }

    /// 汉字串 → 无分隔拼音（片段最少的切分）。有不认识的字时返回 None。
    pub fn pinyin(&self, s: &str) -> Option<String> {
        let cs: Vec<char> = s.chars().collect();
        let n = cs.len();
        // dp[i] = (片段数, 拼音) 覆盖 cs[..i]
        let mut dp: Vec<Option<(usize, String)>> = vec![None; n + 1];
        dp[0] = Some((0, String::new()));
        for i in 0..n {
            let Some((k, py)) = dp[i].clone() else {
                continue;
            };
            for j in (i + 1)..=(i + self.max_len).min(n) {
                let w: String = cs[i..j].iter().collect();
                if let Some((code, _)) = self.best.get(&w) {
                    let cand = (k + 1, format!("{py}{}", code.replace(' ', "")));
                    if dp[j].as_ref().is_none_or(|d| cand.0 < d.0) {
                        dp[j] = Some(cand);
                    }
                }
            }
        }
        dp[n].take().map(|d| d.1)
    }
}

fn zh_variants(name: &str) -> Vec<String> {
    let mut v = vec![name.to_string()];
    let no_de = name.replace('的', "");
    v.push(no_de.clone());
    for s in [name, no_de.as_str()] {
        if let Some(rest) = s.strip_prefix('向') {
            v.push(rest.to_string());
        }
    }
    let mut seen = HashSet::new();
    v.retain(|s| s.chars().count() >= 2 && s.chars().all(is_cjk) && seen.insert(s.clone()));
    v
}

/// 解析 CLDR annotations：返回 (符号, tts 名称)，按文件顺序。
pub fn cldr_tts(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in xml.lines() {
        let l = line.trim();
        if !l.starts_with("<annotation cp=\"") || !l.contains("type=\"tts\"") {
            continue;
        }
        let rest = &l["<annotation cp=\"".len()..];
        let Some(end) = rest.find('"') else { continue };
        let cp = unescape(&rest[..end]);
        let Some(gt) = l.find('>') else { continue };
        let Some(close) = l.rfind("</annotation>") else {
            continue;
        };
        let name = unescape(&l[gt + 1..close]);
        let mut cs = cp.chars();
        let (Some(c), None) = (cs.next(), cs.next()) else {
            continue;
        };
        if (c as u32) >= 0x1F000 {
            continue;
        }
        out.push((cp, name));
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Mozc symbol.tsv → (符号, 主读音)，按文件顺序。
pub fn mozc_primary(tsv: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in tsv.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 || !matches!(f[0], "記号" | "括弧開" | "括弧閉") {
            continue;
        }
        let sym = f[1];
        if sym.is_empty() {
            continue;
        }
        if let Some(r) = f[2]
            .split_whitespace()
            .find(|r| is_hiragana_key(r) && *r != "きごう")
        {
            out.push((sym.to_string(), r.to_string()));
        }
    }
    out
}

pub fn run(args: Vec<String>) {
    let (mut cldr, mut mozc, mut extra, mut dict, mut out) = (None, None, None, None, None);
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let v = it.next().map(PathBuf::from);
        match a.as_str() {
            "--cldr-zh" => cldr = v,
            "--mozc-symbol" => mozc = v,
            "--extra" => extra = v,
            "--pinyin-dict" => dict = v,
            "--out" => out = v,
            _ => usage(),
        }
    }
    let (Some(cldr), Some(mozc), Some(extra), Some(dict), Some(out)) =
        (cldr, mozc, extra, dict, out)
    else {
        usage()
    };
    let read =
        |p: &PathBuf| fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let lex = PinyinLexicon::parse(&read(&dict));

    let mut rows: Vec<(String, String, String)> = Vec::new(); // (mode, key, symbol)
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut push = |rows: &mut Vec<_>, mode: &str, key: String, sym: &str| {
        let t = (mode.to_string(), key, sym.to_string());
        if seen.insert(t.clone()) {
            rows.push(t);
        }
    };
    let (mut n_extra, mut n_cldr, mut n_mozc, mut no_py) = (0, 0, 0, 0);
    for line in read(&extra).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 3, "bad extra line: {line}");
        let key = match f[0] {
            "zh" => lex
                .pinyin(f[1])
                .unwrap_or_else(|| panic!("no pinyin for {}", f[1])),
            "ja" => {
                assert!(is_hiragana_key(f[1]), "ja name must be hiragana: {line}");
                f[1].to_string()
            }
            m => panic!("bad mode {m}"),
        };
        push(&mut rows, f[0], key, f[2]);
        n_extra += 1;
    }
    for (sym, name) in cldr_tts(&read(&cldr)) {
        for v in zh_variants(&name) {
            match lex.pinyin(&v) {
                Some(py) => {
                    push(&mut rows, "zh", py, &sym);
                    n_cldr += 1;
                }
                None => no_py += 1,
            }
        }
    }
    for (sym, r) in mozc_primary(&read(&mozc)) {
        push(&mut rows, "ja", r, &sym);
        n_mozc += 1;
    }
    let mut text = String::from(
        "# soup-ime 符号名表 —— 由 soup-dictgen 从 CLDR zh 注释（Unicode License V3）+ Mozc symbol.tsv（BSD-3）+ extra.tsv（MIT）生成，请勿手工编辑。\n\
         # 重新生成：scripts/gen-symbols.sh。格式：mode<TAB>key<TAB>symbol；同一 (mode, key) 取第一行。\n",
    );
    for (m, k, s) in &rows {
        let _ = writeln!(text, "{m}\t{k}\t{s}");
    }
    fs::write(&out, &text).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let keys: HashSet<(&str, &str)> = rows
        .iter()
        .map(|(m, k, _)| (m.as_str(), k.as_str()))
        .collect();
    eprintln!(
        "symbols: extra={n_extra} cldr-zh name variants={n_cldr} (no pinyin: {no_py}) mozc-ja={n_mozc}; {} rows, {} distinct keys; wrote {:.1} KB to {}",
        rows.len(),
        keys.len(),
        text.len() as f64 / 1e3,
        out.display()
    );
}

fn usage() -> ! {
    eprintln!(
        "usage: soup-dictgen symbols --cldr-zh F --mozc-symbol F --extra F --pinyin-dict F --out F"
    );
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_and_pinyin() {
        assert_eq!(
            zh_variants("向右的箭头"),
            vec!["向右的箭头", "向右箭头", "右的箭头", "右箭头"]
        );
        let lex = PinyinLexicon::parse(
            "...\n右\tyou\t10\n箭头\tjian tou\t5\n向\txiang\t3\n的\tde\t9\n的\tdi\t1\n",
        );
        assert_eq!(lex.pinyin("右箭头").as_deref(), Some("youjiantou"));
        assert_eq!(
            lex.pinyin("向右的箭头").as_deref(),
            Some("xiangyoudejiantou")
        );
        assert_eq!(lex.pinyin("左"), None);
    }

    #[test]
    fn parse_sources() {
        let x = "<annotation cp=\"→\">右 | 箭头</annotation>\n<annotation cp=\"→\" type=\"tts\">向右的箭头</annotation>\n<annotation cp=\"😀\" type=\"tts\">笑脸</annotation>";
        assert_eq!(
            cldr_tts(x),
            vec![("→".to_string(), "向右的箭头".to_string())]
        );
        let m =
            "記号\t→\tやじるし みぎや -> みぎ\t矢印\n句読点\t、\tとうてん\n記号\t※\tこめ きごう\n";
        assert_eq!(
            mozc_primary(m),
            vec![("→".into(), "やじるし".into()), ("※".into(), "こめ".into())]
        );
    }
}
