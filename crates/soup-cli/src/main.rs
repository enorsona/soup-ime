//! soup-cli：在终端里驱动内核。
//!
//!   soup-cli [--mock] [--shared DIR] [--user DIR] [--schema ID] [--bench N] KEYS...
//!
//! KEYS 中普通字符逐个按下；特殊键写成 {space} {enter} {bs} {esc} {shift} {up} {down} {pgdn} {pgup} {tab}
//! 例：soup-cli nihao{space}zhongwen{1}
//!
//! 默认使用项目内沙盒 `./sandbox/rime-user`（会把仓库 `rime/` 下的 yaml 复制进去），不碰 ~/Library/Rime。

use ime_core::{install_shared_config, install_yaml_dir, keysym, Engine, ImeState, KeyEvent, MockEngine, Modifiers, RimeEngine, RimeOptions};
use std::path::PathBuf;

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
                    out.push(KeyEvent::with(keysym::SHIFT_L, Modifiers::SHIFT | Modifiers::RELEASE));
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

fn repo_rime_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rime")
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let mut mock = false;
    let mut opts = RimeOptions::platform_default();
    let mut user_override = None;
    let mut schema = None;
    let mut bench = 0usize;
    let mut keys = String::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--mock" => mock = true,
            "--shared" => opts.shared_data_dir = args.next().expect("--shared DIR").into(),
            "--user" => user_override = Some(PathBuf::from(args.next().expect("--user DIR"))),
            "--lib" => opts.library = Some(args.next().expect("--lib PATH").into()),
            "--schema" => schema = args.next(),
            "--bench" => bench = args.next().and_then(|s| s.parse().ok()).expect("--bench N"),
            "-h" | "--help" => {
                println!("{}", include_str!("main.rs").lines().take(9).map(|l| l.trim_start_matches("//!")).collect::<Vec<_>>().join("\n"));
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
            // 沙盒每次从仓库的桩文件重建（真实用户目录里的 *.custom.yaml 永不覆盖，沙盒里是例外）
            if let Ok(rd) = std::fs::read_dir(&user) {
                for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".custom.yaml")) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            install_shared_config(&repo_rime_dir(), &user).expect("prepare sandbox");
            install_yaml_dir(&repo_rime_dir().join("../data/japanese"), &user).expect("install japanese data");
        }
        opts.user_data_dir = std::fs::canonicalize(&user).unwrap_or(user);
        opts.log_dir = Some(opts.user_data_dir.join("../rime-log"));
        let t = std::time::Instant::now();
        match RimeEngine::open(opts) {
            Ok(e) => {
                eprintln!("rime ready in {:.0}ms; schemas: {:?}", t.elapsed().as_secs_f64() * 1e3, e.schemas());
                Box::new(e)
            }
            Err(e) => {
                eprintln!("rime unavailable ({e}); use --mock");
                std::process::exit(2);
            }
        }
    };

    let mut ime = ImeState::new(engine);
    if let Some(s) = &schema {
        if !ime.engine_mut().select_schema(s) {
            eprintln!("schema {s} not available");
        }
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
        let label = k.as_char().map(|c| c.to_string()).unwrap_or_else(|| format!("{:#x}", k.keysym));
        let pre = u.snapshot.preedit.as_ref().map(|p| p.text.as_str()).unwrap_or("");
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
            u.commit.as_ref().map(|c| format!(" COMMIT={c:?}")).unwrap_or_default()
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
    println!("status: schema={} ({}) ascii_mode={}", st.schema_id, st.schema_name, st.ascii_mode);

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
