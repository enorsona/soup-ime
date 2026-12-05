//! soup-cli：在终端里驱动内核。
//!
//!   soup-cli [--mock] [--lib PATH] [--shared DIR] [--user DIR] [--schema ID] [--bench N] KEYS...
//!   soup-cli --t9 DIGITS            模拟九宫格输入：列出拼音音节选项、切分方式和前几个候选
//!   soup-cli --eval FILE [--mode pinyin|t9] [--topn N] [-v]   跑评测集，输出 top-1 / top-N 命中率与延迟
//!
//! KEYS 中普通字符逐个按下；特殊键写成 {space} {enter} {bs} {esc} {shift} {up} {down} {pgdn} {pgup} {tab}
//! 例：soup-cli nihao{space}zhongwen{1}
//!
//! 默认使用项目内沙盒 `./sandbox/rime-user`（把仓库 `rime/` 与 `data/*/` 的 yaml 安装进去），不碰 ~/Library/Rime。
//! 沙盒里每次会先清掉 `*.custom.yaml` 和 `*.userdb`，保证结果可复现（真实用户目录里的 *.custom.yaml 永不覆盖，沙盒是例外）。

use ime_core::{
    install_repo_config, keysym, repo_vendor_library, t9, Engine, ImeState, KeyEvent, MockEngine,
    Modifiers, RimeEngine, RimeOptions,
};
use std::path::{Path, PathBuf};

fn parse_keys(s: &str) -> Result<Vec<KeyEvent>, String> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            let name: String = chars.by_ref().take_while(|&c| c != '}').collect();
            let k = match name.as_str() {
                "space" => keysym::SPACE,
                "enter" | "return" => keysym::RETURN,
                "bs" | "backspace" => keysym::BACKSPACE,
                "esc" => keysym::ESCAPE,
                "tab" => keysym::TAB,
                "up" => keysym::UP,
                "down" => keysym::DOWN,
                "left" => keysym::LEFT,
                "right" => keysym::RIGHT,
                "pgup" => keysym::PAGE_UP,
                "pgdn" => keysym::PAGE_DOWN,
                "shift" => {
                    out.push(KeyEvent::press(keysym::SHIFT_L));
                    out.push(KeyEvent::with(
                        keysym::SHIFT_L,
                        Modifiers::SHIFT | Modifiers::RELEASE,
                    ));
                    continue;
                }
                n if n.chars().count() == 1 => n.chars().next().unwrap() as u32,
                n => return Err(format!("unknown key {{{n}}}")),
            };
            out.push(KeyEvent::press(k));
        } else {
            out.push(KeyEvent::from_char(c).ok_or_else(|| format!("non-ascii key {c:?}"))?);
        }
    }
    Ok(out)
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn prepare_sandbox(user: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(user)?;
    for e in std::fs::read_dir(user)?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".custom.yaml") || n == "user.yaml" {
            let _ = std::fs::remove_file(e.path());
        } else if n.ends_with(".userdb") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    install_repo_config(&repo_root(), user)?;
    Ok(())
}

fn texts<E: Engine>(ime: &ImeState<E>) -> Vec<String> {
    ime.current()
        .menu
        .candidates
        .iter()
        .map(|c| c.text.clone())
        .collect()
}

fn type_str<E: Engine>(ime: &mut ImeState<E>, s: &str) {
    for c in s.chars() {
        if let Some(k) = KeyEvent::from_char(c) {
            let (_, t) = ime.on_key(k);
            ime.latency.record(t);
        }
    }
}

fn run_t9<E: Engine>(ime: &mut ImeState<E>, digits: &str) {
    println!("digits: {digits}");
    println!("pinyin syllable options (exact, by leading digit count):");
    for (k, v) in t9::leading_options(digits) {
        println!("  first {k} digit(s) {} → {}", &digits[..k], v.join(" "));
    }
    let tail = t9::syllables_prefix(&digits[..digits.len().min(3)]);
    if !tail.is_empty() {
        println!(
            "  completions of first {} digit(s): {}",
            digits.len().min(3),
            tail.iter().take(16).copied().collect::<Vec<_>>().join(" ")
        );
    }
    println!("segmentations (fewest syllables first):");
    for s in t9::segmentations(digits, 8) {
        println!("  {}", s.join(" "));
    }
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    type_str(ime, digits);
    let pre = ime
        .current()
        .preedit
        .as_ref()
        .map(|p| p.text.clone())
        .unwrap_or_default();
    println!("rime preedit: {pre:?}");
    let c = texts(ime);
    println!(
        "top candidates: {}",
        c.iter()
            .enumerate()
            .map(|(i, t)| format!("{}.{t}", i + 1))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

struct Case {
    kind: char,
    pinyin: String,
    expected: String,
}

fn load_cases(path: &str) -> Vec<Case> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Case {
                kind: f.next()?.chars().next()?,
                pinyin: f.next()?.to_string(),
                expected: f.next()?.to_string(),
            })
        })
        .collect()
}

fn run_eval<E: Engine>(
    ime: &mut ImeState<E>,
    file: &str,
    t9_mode: bool,
    topn: usize,
    verbose: bool,
) {
    let cases = load_cases(file);
    // (kind) -> (n, top1, topn)
    let mut agg: std::collections::BTreeMap<char, (usize, usize, usize)> = Default::default();
    let mut bad: Vec<String> = Vec::new();
    for c in &cases {
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        let input = if t9_mode {
            t9::to_digits(&c.pinyin).expect("letters only")
        } else {
            c.pinyin.clone()
        };
        type_str(ime, &input);
        let cands = texts(ime);
        let rank = cands.iter().position(|t| *t == c.expected);
        let e = agg.entry(c.kind).or_default();
        e.0 += 1;
        if rank == Some(0) {
            e.1 += 1;
        }
        if rank.is_some_and(|r| r < topn) {
            e.2 += 1;
        }
        if rank != Some(0) {
            bad.push(format!(
                "  [{}] {:<22} want {:<8} rank={:<5} top: {}",
                c.kind,
                c.pinyin,
                c.expected,
                rank.map(|r| (r + 1).to_string())
                    .unwrap_or_else(|| "miss".into()),
                cands
                    .iter()
                    .take(topn)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" / ")
            ));
        } else if verbose {
            println!("  ok [{}] {} → {}", c.kind, c.pinyin, c.expected);
        }
    }
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    let name = |k: char| match k {
        'w' => "common words",
        'p' => "polyphone words",
        's' => "sentences",
        _ => "other",
    };
    println!(
        "== {} input ({}) — {} cases",
        if t9_mode { "T9" } else { "full pinyin" },
        file,
        cases.len()
    );
    let (mut n, mut a, mut b) = (0, 0, 0);
    for (k, (cn, t1, tn)) in &agg {
        println!(
            "  {:<16} n={:<3} top-1 {:>5.1}%  top-{topn} {:>5.1}%",
            name(*k),
            cn,
            100.0 * *t1 as f64 / *cn as f64,
            100.0 * *tn as f64 / *cn as f64
        );
        n += cn;
        a += t1;
        b += tn;
    }
    println!(
        "  {:<16} n={:<3} top-1 {:>5.1}%  top-{topn} {:>5.1}%",
        "ALL",
        n,
        100.0 * a as f64 / n as f64,
        100.0 * b as f64 / n as f64
    );
    if !bad.is_empty() {
        println!("  not top-1 ({}):", bad.len());
        for l in &bad {
            println!("{l}");
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let mut mock = false;
    let mut opts = RimeOptions::platform_default();
    let mut shared_override = None;
    let mut user_override = None;
    let mut schema = None;
    let mut bench = 0usize;
    let mut t9_digits: Option<String> = None;
    let mut eval_file: Option<String> = None;
    let mut mode = "pinyin".to_string();
    let mut topn = 5usize;
    let mut verbose = false;
    let mut keys = String::new();
    // 开发时优先用仓库里下载的 librime；`--lib` 或 SOUP_RIME_LIB 可覆盖
    if std::env::var_os("SOUP_RIME_LIB").is_none() {
        opts.library = repo_vendor_library(&repo_root());
    }
    while let Some(a) = args.next() {
        match a.as_str() {
            "--mock" => mock = true,
            "--shared" => shared_override = Some(PathBuf::from(args.next().expect("--shared DIR"))),
            "--user" => user_override = Some(PathBuf::from(args.next().expect("--user DIR"))),
            "--lib" => opts.library = Some(args.next().expect("--lib PATH").into()),
            "--schema" => schema = args.next(),
            "--bench" => bench = args.next().and_then(|s| s.parse().ok()).expect("--bench N"),
            "--t9" => t9_digits = Some(args.next().expect("--t9 DIGITS")),
            "--eval" => eval_file = Some(args.next().expect("--eval FILE")),
            "--mode" => mode = args.next().expect("--mode pinyin|t9"),
            "--topn" => topn = args.next().and_then(|s| s.parse().ok()).expect("--topn N"),
            "-v" => verbose = true,
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("main.rs")
                        .lines()
                        .take(9)
                        .map(|l| l.trim_start_matches("//!"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                return;
            }
            k => keys.push_str(k),
        }
    }

    let engine: Box<dyn Engine> = if mock {
        Box::new(MockEngine::new())
    } else {
        let user = user_override.unwrap_or_else(|| PathBuf::from("sandbox/rime-user"));
        if user.starts_with("sandbox") {
            prepare_sandbox(&user).expect("prepare sandbox");
        }
        opts.user_data_dir = std::fs::canonicalize(&user).unwrap_or(user);
        // soup-ime 的数据都在用户目录里，不依赖鼠须管 / rime-prelude 的共享数据
        opts.shared_data_dir = shared_override.unwrap_or_else(|| opts.user_data_dir.clone());
        opts.log_dir = Some(opts.user_data_dir.join("../rime-log"));
        let t = std::time::Instant::now();
        match RimeEngine::open(opts) {
            Ok(e) => {
                eprintln!("{}", e.runtime().describe());
                eprintln!(
                    "rime ready in {:.0}ms; schemas: {:?}",
                    t.elapsed().as_secs_f64() * 1e3,
                    e.schemas()
                );
                Box::new(e)
            }
            Err(e) => {
                eprintln!("rime unavailable ({e}); use --mock");
                std::process::exit(2);
            }
        }
    };

    let mut ime = ImeState::new(engine);
    let want_schema = schema
        .clone()
        .or_else(|| t9_digits.as_ref().map(|_| "soup_t9".to_string()))
        .or_else(|| {
            eval_file.as_ref().map(|_| {
                if mode == "t9" {
                    "soup_t9".to_string()
                } else {
                    "soup_pinyin".to_string()
                }
            })
        });
    if let Some(s) = &want_schema {
        if !ime.engine_mut().select_schema(s) {
            eprintln!("schema {s} not available");
        }
    }

    if let Some(d) = &t9_digits {
        run_t9(&mut ime, d);
        print!("{}", ime.latency.report());
        return;
    }
    if let Some(f) = &eval_file {
        run_eval(&mut ime, f, mode == "t9", topn, verbose);
        println!("  latency (per key, engine only):");
        for l in ime.latency.report().lines() {
            println!("    {l}");
        }
        return;
    }

    let keys = parse_keys(&keys).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });

    let mut committed = String::new();
    for k in &keys {
        let (u, t) = ime.on_key(*k);
        ime.latency.record(t);
        if k.is_release() {
            continue;
        }
        let label = k
            .as_char()
            .map(|c| c.to_string())
            .unwrap_or_else(|| format!("{:#x}", k.keysym));
        let pre = u
            .snapshot
            .preedit
            .as_ref()
            .map(|p| p.text.as_str())
            .unwrap_or("");
        let cands: Vec<String> = u
            .snapshot
            .menu
            .candidates
            .iter()
            .enumerate()
            .take(9)
            .map(|(i, c)| format!("{}.{}", u.snapshot.menu.label(i), c.text))
            .collect();
        println!(
            "[{label:>6}] handled={} preedit={pre:?} cands=[{}]{}",
            u.handled as u8,
            cands.join(" "),
            u.commit
                .as_ref()
                .map(|c| format!(" COMMIT={c:?}"))
                .unwrap_or_default()
        );
        if let Some(c) = u.commit {
            committed.push_str(&c);
        } else if !u.handled {
            if let Some(c) = k.as_char() {
                committed.push(c);
            }
        }
    }
    let st = ime.engine().status();
    println!("committed: {committed:?}");
    println!(
        "status: schema={} ({}) ascii_mode={}",
        st.schema_id, st.schema_name, st.ascii_mode
    );

    if bench > 0 && !keys.is_empty() {
        for _ in 0..bench {
            for k in &keys {
                let (_, t) = ime.on_key(*k);
                ime.latency.record(t);
            }
            ime.reset();
        }
    }
    print!("{}", ime.latency.report());
}
