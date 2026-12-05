//! 端到端：真的加载 librime，用项目内的临时用户目录部署 `rime/` 下的共享配置，
//! 输入拼音、取候选、上屏。找不到 librime 或共享数据时跳过（打印原因），不算失败。
//!
//! 可用环境变量覆盖：SOUP_RIME_LIB（librime 路径）、SOUP_RIME_SHARED（共享数据目录）。

use ime_core::{keysym, Engine, ImeState, KeyEvent, Modifiers, RimeEngine, RimeOptions};
use std::path::PathBuf;

fn shared_dir() -> Option<PathBuf> {
    let candidates = [
        std::env::var_os("SOUP_RIME_SHARED").map(PathBuf::from),
        Some("/Library/Input Methods/Squirrel.app/Contents/SharedSupport".into()),
        Some("/usr/share/rime-data".into()),
    ];
    candidates.into_iter().flatten().find(|p| p.join("luna_pinyin.schema.yaml").exists())
}

fn sandbox() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rime-e2e/user");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rime_cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rime");
    for entry in std::fs::read_dir(&rime_cfg).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "yaml") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

#[test]
fn pinyin_end_to_end() {
    let Some(shared) = shared_dir() else {
        eprintln!("SKIP: no Rime shared data (luna_pinyin) found");
        return;
    };
    let user = sandbox();
    let mut opts = RimeOptions::new(shared, &user);
    opts.log_dir = Some(user.join("../log"));
    let engine = match RimeEngine::open(opts) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("SKIP: {e}");
            return;
        }
    };

    let schemas = engine.schemas();
    eprintln!("deployed schemas: {schemas:?}");
    assert!(schemas.iter().any(|(id, _)| id == "luna_pinyin_simp"), "luna_pinyin_simp not deployed");

    let mut ime = ImeState::new(engine);
    assert!(ime.engine_mut().select_schema("luna_pinyin_simp"));

    let mut last = None;
    for c in "nihao".chars() {
        let (u, t) = ime.on_key(KeyEvent::from_char(c).unwrap());
        ime.latency.record(t);
        assert!(u.handled, "key {c} not handled");
        last = Some(u);
    }
    let u = last.unwrap();
    let pre = u.snapshot.preedit.as_ref().expect("preedit");
    eprintln!("preedit={:?} candidates={:?}", pre.text, u.snapshot.menu.candidates);
    let idx = u.snapshot.menu.candidates.iter().position(|c| c.text == "你好").expect("你好 in candidates");
    assert!(idx < 9);

    let (u, _) = ime.on_key(KeyEvent::press(b'1' as u32 + idx as u32));
    assert_eq!(u.commit.as_deref(), Some("你好"));
    assert!(u.snapshot.preedit.is_none());

    // 空格上屏首选
    for c in "zhongwen".chars() {
        ime.on_key(KeyEvent::from_char(c).unwrap());
    }
    let first = ime.current().menu.candidates[0].text.clone();
    let (u, _) = ime.on_key(KeyEvent::press(keysym::SPACE));
    assert_eq!(u.commit.as_deref(), Some(first.as_str()));

    // 统一标点（rime/soup_punctuation.yaml）：'[' 直接上屏「，而不是弹出符号菜单
    let (u, _) = ime.on_key(KeyEvent::from_char('[').unwrap());
    assert_eq!(u.commit.as_deref(), Some("「"), "shared punctuation not applied");

    // Shift 单击切换中/英（ascii_composer，来自共享配置）
    let before = ime.engine().status().ascii_mode;
    ime.on_key(KeyEvent::press(keysym::SHIFT_L));
    ime.on_key(KeyEvent::with(keysym::SHIFT_L, Modifiers::SHIFT | Modifiers::RELEASE));
    assert_ne!(ime.engine().status().ascii_mode, before, "Shift should toggle ascii mode");

    eprintln!("{}", ime.latency.report());
}
