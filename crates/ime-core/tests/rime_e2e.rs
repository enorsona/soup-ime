//! 端到端：真的加载 librime，用项目内的临时用户目录部署 `rime/` 下的共享配置，
//! 输入拼音、取候选、上屏；日文方案切换与变换。找不到 librime 或共享数据时跳过（打印原因），不算失败。
//!
//! 可用环境变量覆盖：SOUP_RIME_LIB（librime 路径）、SOUP_RIME_SHARED（共享数据目录）。
//! 日文词典 data/japanese/soup_japanese.dict.yaml 已提交在仓库里（由 scripts/gen-japanese-dict.sh 生成）。

use ime_core::{install_shared_config, install_yaml_dir, keysym, Engine, ImeState, KeyEvent, Modifiers, RimeEngine, RimeOptions, RimeRuntime};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn shared_dir() -> Option<PathBuf> {
    let candidates = [
        std::env::var_os("SOUP_RIME_SHARED").map(PathBuf::from),
        Some("/Library/Input Methods/Squirrel.app/Contents/SharedSupport".into()),
        Some("/usr/share/rime-data".into()),
    ];
    candidates.into_iter().flatten().find(|p| p.join("luna_pinyin.schema.yaml").exists())
}

fn rime_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rime")
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/japanese")
}

fn japanese_available() -> bool {
    data_dir().join("soup_japanese.dict.yaml").exists()
}

/// 进程内只初始化一次（librime 全局状态）。用户目录保留编译产物，第二次起不再重新编译日文大词库。
fn runtime() -> Option<Arc<RimeRuntime>> {
    static RT: OnceLock<Option<Arc<RimeRuntime>>> = OnceLock::new();
    RT.get_or_init(|| {
        let Some(shared) = shared_dir() else {
            eprintln!("SKIP: no Rime shared data (luna_pinyin) found");
            return None;
        };
        let user = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rime-e2e/user");
        // 模拟全新安装：个人补丁文件（*.custom.yaml）按规则不会被覆盖，所以先清掉上次测试留下的桩文件
        if let Ok(rd) = std::fs::read_dir(&user) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".custom.yaml") || n.starts_with("japanese.") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        install_shared_config(&rime_dir(), &user).unwrap();
        install_yaml_dir(&data_dir(), &user).unwrap();
        let mut opts = RimeOptions::new(shared, &user);
        opts.log_dir = Some(user.join("../log"));
        let t = std::time::Instant::now();
        match RimeRuntime::init(opts) {
            Ok(rt) => {
                eprintln!("rime deployed in {:.0}ms; schemas: {:?}", t.elapsed().as_secs_f64() * 1e3, rt.schemas());
                Some(rt)
            }
            Err(e) => {
                eprintln!("SKIP: {e}");
                None
            }
        }
    })
    .clone()
}

fn typ<E: Engine>(ime: &mut ImeState<E>, s: &str) {
    for c in s.chars() {
        let (u, t) = ime.on_key(KeyEvent::from_char(c).unwrap());
        ime.latency.record(t);
        assert!(u.handled, "key {c} not handled");
    }
}

fn texts<E: Engine>(ime: &ImeState<E>) -> Vec<String> {
    ime.current().menu.candidates.iter().map(|c| c.text.clone()).collect()
}

#[test]
fn pinyin_end_to_end() {
    let Some(rt) = runtime() else { return };
    assert!(rt.schemas().iter().any(|(id, _)| id == "luna_pinyin_simp"), "luna_pinyin_simp not deployed");
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    assert!(ime.engine_mut().select_schema("luna_pinyin_simp"));

    typ(&mut ime, "nihao");
    let pre = ime.current().preedit.clone().expect("preedit");
    eprintln!("preedit={:?} candidates={:?}", pre.text, texts(&ime));
    let idx = texts(&ime).iter().position(|c| c == "你好").expect("你好 in candidates");
    assert!(idx < 9);
    let (u, _) = ime.on_key(KeyEvent::press(b'1' as u32 + idx as u32));
    assert_eq!(u.commit.as_deref(), Some("你好"));
    assert!(u.snapshot.preedit.is_none());

    // 空格上屏首选
    typ(&mut ime, "zhongwen");
    let first = texts(&ime)[0].clone();
    let (u, _) = ime.on_key(KeyEvent::press(keysym::SPACE));
    assert_eq!(u.commit.as_deref(), Some(first.as_str()));

    // 翻页：'=' 下一页，'-' 上一页
    typ(&mut ime, "shi");
    let page0 = texts(&ime);
    let (u, _) = ime.on_key(KeyEvent::from_char('=').unwrap());
    assert!(u.handled && u.snapshot.menu.page_no == 1 && texts(&ime) != page0, "page down");
    ime.on_key(KeyEvent::from_char('-').unwrap());
    assert_eq!(texts(&ime), page0, "page up");
    // Esc 清空
    let (u, _) = ime.on_key(KeyEvent::press(keysym::ESCAPE));
    assert!(u.handled && u.snapshot.preedit.is_none() && u.commit.is_none());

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

#[test]
fn japanese_end_to_end() {
    if !japanese_available() {
        eprintln!("SKIP: data/japanese/soup_japanese.dict.yaml missing (run scripts/gen-japanese-dict.sh)");
        return;
    }
    let Some(rt) = runtime() else { return };
    assert!(rt.schemas().iter().any(|(id, _)| id == "soup_japanese"), "soup_japanese not deployed: {:?}", rt.schemas());
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    assert!(ime.engine_mut().select_schema("luna_pinyin_simp"));

    // Ctrl+Shift+Space：中 → 日（共享 key_binder）
    let cycle = KeyEvent::with(keysym::SPACE, Modifiers::CONTROL | Modifiers::SHIFT);
    ime.on_key(cycle);
    assert_eq!(ime.engine().status().schema_id, "soup_japanese");

    typ(&mut ime, "nihongo");
    let c = texts(&ime);
    eprintln!("nihongo → {c:?}");
    let idx = c.iter().position(|t| t == "日本語").expect("日本語 in candidates");
    let (u, _) = ime.on_key(KeyEvent::press(b'1' as u32 + idx as u32));
    assert_eq!(u.commit.as_deref(), Some("日本語"));

    typ(&mut ime, "arigatou");
    let c = texts(&ime);
    eprintln!("arigatou → {c:?}");
    assert!(c.iter().any(|t| t == "ありがとう"), "kana candidate");
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    // 其他写法由 speller algebra 派生：si/ti/tu/zi 变体、ん 的 nn、长音 -、ん+元音的 n'
    for (input, want) in [
        ("konnichiha", "こんにちは"),
        ("sinbun", "新聞"),
        ("shinbun", "新聞"),
        ("tyotto", "ちょっと"),
        ("nihonn", "日本"),
        ("gakkou", "学校"),
        ("ra-men", "ラーメン"),
        ("kin'en", "禁煙"),
    ] {
        typ(&mut ime, input);
        let c = texts(&ime);
        assert!(c.iter().any(|t| t == want), "{input} → {c:?} lacks {want}");
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
    }
    // 长音 - 不应被当成翻页键
    typ(&mut ime, "ra-");
    assert_eq!(ime.current().menu.page_no, 0);
    assert!(ime.current().preedit.as_ref().unwrap().text.ends_with('-'));
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    // 日文标点：',' → 、
    let (u, _) = ime.on_key(KeyEvent::from_char(',').unwrap());
    assert_eq!(u.commit.as_deref(), Some("、"));

    // 再按一次回到中文
    ime.on_key(cycle);
    assert_eq!(ime.engine().status().schema_id, "luna_pinyin_simp");
    eprintln!("{}", ime.latency.report());
}
