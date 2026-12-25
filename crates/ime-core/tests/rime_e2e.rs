//! 端到端：真的加载 librime，用项目内的临时用户目录部署 `rime/` 和 `data/*/` 下的配置，
//! 输入拼音、取候选、上屏；日文方案切换与变换。找不到 librime 或共享数据时跳过（打印原因），不算失败。
//!
//! librime：优先用 `platform/macos/vendor/librime`（`scripts/fetch-librime-macos.sh` 下载，官方 release，已校验 sha256），
//! 可用环境变量 SOUP_RIME_LIB 覆盖；都找不到时跳过（打印原因），不算失败。
//! 词典 data/{pinyin,japanese}/*.dict.yaml 已提交在仓库里（由 scripts/gen-*-dict.sh 生成）。

use ime_core::{
    install_repo_config, keysym, repo_vendor_library, t9, Engine, ImeState, KeyEvent, Modifiers,
    RimeEngine, RimeOptions, RimeRuntime,
};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pinyin_available() -> bool {
    repo_root()
        .join("data/pinyin/soup_pinyin.dict.yaml")
        .exists()
}

fn japanese_available() -> bool {
    repo_root()
        .join("data/japanese/soup_japanese.dict.yaml")
        .exists()
}

/// 进程内只初始化一次（librime 全局状态）。soup-ime 自带 default.yaml / 方案 / 词典，共享目录 = 用户目录，
/// 不依赖鼠须管或 rime-prelude 的数据。用户目录保留编译产物，第二次起不再重新编译大词库。
fn runtime() -> Option<Arc<RimeRuntime>> {
    static RT: OnceLock<Option<Arc<RimeRuntime>>> = OnceLock::new();
    RT.get_or_init(|| {
        if !pinyin_available() {
            eprintln!(
                "SKIP: data/pinyin/soup_pinyin.dict.yaml missing (run scripts/gen-pinyin-dict.sh)"
            );
            return None;
        }
        let user = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rime-e2e/user");
        // 模拟全新安装：个人补丁文件（*.custom.yaml）按规则不会被覆盖，用户词库会被学习改动，所以先清掉上次测试留下的
        if let Ok(rd) = std::fs::read_dir(&user) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                // user.yaml 记着上次用的方案（Rime 的行为），清掉才能测默认方案
                if n.ends_with(".custom.yaml") || n == "user.yaml" {
                    let _ = std::fs::remove_file(e.path());
                } else if n.ends_with(".userdb") {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
        install_repo_config(&repo_root(), &user).unwrap();
        let mut opts = RimeOptions::new(&user, &user);
        // 用仓库里下载的 librime（scripts/fetch-librime-macos.sh）；没有就走默认查找（SOUP_RIME_LIB / 系统库）
        if std::env::var_os("SOUP_RIME_LIB").is_none() {
            opts.library = repo_vendor_library(&repo_root());
        }
        opts.log_dir = Some(user.join("../log"));
        let t = std::time::Instant::now();
        match RimeRuntime::init(opts) {
            Ok(rt) => {
                eprintln!(
                    "rime deployed in {:.0}ms; schemas: {:?}",
                    t.elapsed().as_secs_f64() * 1e3,
                    rt.schemas()
                );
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

/// librime 是进程全局状态，测试之间串行执行。
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn typ<E: Engine>(ime: &mut ImeState<E>, s: &str) {
    for c in s.chars() {
        let (u, t) = ime.on_key(KeyEvent::from_char(c).unwrap());
        ime.latency.record(t);
        assert!(u.handled, "key {c} not handled");
    }
}

fn texts<E: Engine>(ime: &ImeState<E>) -> Vec<String> {
    ime.current()
        .menu
        .candidates
        .iter()
        .map(|c| c.text.clone())
        .collect()
}

#[test]
fn pinyin_end_to_end() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    assert!(
        rt.schemas().iter().any(|(id, _)| id == "soup_pinyin"),
        "soup_pinyin not deployed"
    );
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    // 默认中文方案就是 soup_pinyin（default.yaml 的 schema_list 第一项）
    assert_eq!(
        ime.engine().status().schema_id,
        "soup_pinyin",
        "default schema"
    );

    typ(&mut ime, "nihao");
    let pre = ime.current().preedit.clone().expect("preedit");
    eprintln!("preedit={:?} candidates={:?}", pre.text, texts(&ime));
    let idx = texts(&ime)
        .iter()
        .position(|c| c == "你好")
        .expect("你好 in candidates");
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
    assert!(
        u.handled && u.snapshot.menu.page_no == 1 && texts(&ime) != page0,
        "page down"
    );
    ime.on_key(KeyEvent::from_char('-').unwrap());
    assert_eq!(texts(&ime), page0, "page up");
    typ(&mut ime, "shi");
    let page0 = texts(&ime);
    let (u, _) = ime.on_key(KeyEvent::from_char('+').unwrap());
    assert!(
        u.handled && u.commit.is_none(),
        "plus must not commit punctuation while the menu is open"
    );
    assert_eq!(u.snapshot.menu.page_no, 1, "plus pages down");
    assert_ne!(texts(&ime), page0);
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    typ(&mut ime, "shi"); // 下面 Esc 清空用
                          // Esc 清空
    let (u, _) = ime.on_key(KeyEvent::press(keysym::ESCAPE));
    assert!(u.handled && u.snapshot.preedit.is_none() && u.commit.is_none());

    // 统一标点（rime/soup_punctuation.yaml）：'[' 直接上屏「，而不是弹出符号菜单
    let (u, _) = ime.on_key(KeyEvent::from_char('[').unwrap());
    assert_eq!(
        u.commit.as_deref(),
        Some("「"),
        "shared punctuation not applied"
    );

    // Shift 单击切换中/英（ascii_composer，来自共享配置）
    let before = ime.engine().status().ascii_mode;
    ime.on_key(KeyEvent::press(keysym::SHIFT_L));
    ime.on_key(KeyEvent::with(
        keysym::SHIFT_L,
        Modifiers::SHIFT | Modifiers::RELEASE,
    ));
    assert_ne!(
        ime.engine().status().ascii_mode,
        before,
        "Shift should toggle ascii mode"
    );

    eprintln!("{}", ime.latency.report());
}

#[test]
fn japanese_end_to_end() {
    let _g = serial();
    if !japanese_available() {
        eprintln!("SKIP: data/japanese/soup_japanese.dict.yaml missing (run scripts/gen-japanese-dict.sh)");
        return;
    }
    let Some(rt) = runtime() else { return };
    assert!(
        rt.schemas().iter().any(|(id, _)| id == "soup_japanese"),
        "soup_japanese not deployed: {:?}",
        rt.schemas()
    );
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    assert_eq!(ime.engine().status().schema_id, "soup_pinyin");

    // Ctrl+Shift+Space：中 → 日（key_binder select）
    let cycle = KeyEvent::with(keysym::SPACE, Modifiers::CONTROL | Modifiers::SHIFT);
    ime.on_key(cycle);
    assert_eq!(ime.engine().status().schema_id, "soup_japanese");

    typ(&mut ime, "nihongo");
    let c = texts(&ime);
    eprintln!("nihongo → {c:?}");
    let idx = c
        .iter()
        .position(|t| t == "日本語")
        .expect("日本語 in candidates");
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

    // JIS 上 '-' 右边的 ^（以及 ~）在有候选时翻到下一页，不能把 '^' / '＾' 直接上屏
    typ(&mut ime, "ka");
    let page0 = texts(&ime);
    assert!(
        page0.len() >= 5,
        "japanese 'ka' should have multiple pages, got {page0:?}"
    );
    let (u, _) = ime.on_key(KeyEvent::from_char('^').unwrap());
    assert!(
        u.handled && u.commit.is_none(),
        "caret must page, not commit, when the menu is open"
    );
    assert_eq!(
        u.snapshot.menu.page_no, 1,
        "asciicircum pages down in Japanese"
    );
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    typ(&mut ime, "ka");
    let (u, _) = ime.on_key(KeyEvent::from_char('~').unwrap());
    assert!(
        u.handled && u.commit.is_none(),
        "tilde must page, not commit, when the menu is open"
    );
    assert_eq!(
        u.snapshot.menu.page_no, 1,
        "asciitilde pages down in Japanese"
    );
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    // 没有候选菜单时，^ 仍是普通字符（日文标点 ＾）
    let (u, _) = ime.on_key(KeyEvent::from_char('^').unwrap());
    assert_eq!(
        u.commit.as_deref(),
        Some("＾"),
        "caret without a menu stays punctuation"
    );

    // 日文标点：',' → 、
    let (u, _) = ime.on_key(KeyEvent::from_char(',').unwrap());
    assert_eq!(u.commit.as_deref(), Some("、"));

    // 再按一次回到中文
    ime.on_key(cycle);
    assert_eq!(ime.engine().status().schema_id, "soup_pinyin");
    eprintln!("{}", ime.latency.report());
}

#[test]
fn pinyin_quality_and_polyphones() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    for (input, want) in [
        ("yinhang", "银行"),
        ("chongqing", "重庆"),
        ("zhongguo", "中国"),
        ("nvren", "女人"),
        ("lvse", "绿色"),
        ("nihaoshijie", "你好世界"),
        ("wozaixuexishurufa", "我在学习输入法"),
        ("nh", "女孩"),
    ] {
        typ(&mut ime, input);
        let c = texts(&ime);
        assert!(
            c.iter().take(5).any(|t| t == want),
            "{input} → {c:?} lacks {want} in top 5"
        );
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
    }
    // 输出是简体，不含繁体
    typ(&mut ime, "guojia");
    assert!(texts(&ime).iter().all(|t| t != "國家"));
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
}

#[test]
fn pinyin_user_dict_learning() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    // 反复选第 3 个候选，用户词频学习后它应该升到更靠前
    typ(&mut ime, "xiang");
    let c0 = texts(&ime);
    let pick = c0[2].clone();
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    for _ in 0..4 {
        typ(&mut ime, "xiang");
        let c = texts(&ime);
        let i = c
            .iter()
            .position(|t| *t == pick)
            .expect("picked candidate present");
        let (u, _) = ime.on_key(KeyEvent::press(b'1' as u32 + i as u32));
        assert_eq!(u.commit.as_deref(), Some(pick.as_str()));
    }
    typ(&mut ime, "xiang");
    let c1 = texts(&ime);
    eprintln!("xiang before {c0:?}\n       after  {c1:?}");
    let before = c0.iter().position(|t| *t == pick).unwrap();
    let after = c1.iter().position(|t| *t == pick).unwrap();
    assert!(
        after < before,
        "{pick} should move up after being chosen 4 times ({before} → {after})"
    );
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
}

#[test]
fn zh_en_shift_and_ja_toggle() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    let shift_tap = |ime: &mut ImeState<RimeEngine>| {
        ime.on_key(KeyEvent::press(keysym::SHIFT_L));
        ime.on_key(KeyEvent::with(
            keysym::SHIFT_L,
            Modifiers::SHIFT | Modifiers::RELEASE,
        ));
    };
    assert!(!ime.engine().status().ascii_mode);
    shift_tap(&mut ime);
    assert!(ime.engine().status().ascii_mode, "Shift → English");
    let (u, _) = ime.on_key(KeyEvent::from_char('a').unwrap());
    assert!(
        !u.handled && u.snapshot.preedit.is_none(),
        "English mode passes keys through"
    );
    shift_tap(&mut ime);
    assert!(!ime.engine().status().ascii_mode, "Shift → Chinese");
    typ(&mut ime, "ni");
    assert!(!texts(&ime).is_empty());
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    // 中 ↔ 日（日文词典可能没有生成）
    if japanese_available() {
        let cycle = KeyEvent::with(keysym::SPACE, Modifiers::CONTROL | Modifiers::SHIFT);
        ime.on_key(cycle);
        assert_eq!(ime.engine().status().schema_id, "soup_japanese");
        shift_tap(&mut ime);
        assert!(
            ime.engine().status().ascii_mode,
            "Shift → English in Japanese schema"
        );
        shift_tap(&mut ime);
        ime.on_key(cycle);
        assert_eq!(ime.engine().status().schema_id, "soup_pinyin");
    }
}

#[test]
fn t9_end_to_end() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    assert!(
        rt.schemas().iter().any(|(id, _)| id == "soup_t9"),
        "soup_t9 not deployed"
    );
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    // Ctrl+Shift+T 进入九宫格，Ctrl+Shift+Space 回全拼
    ime.on_key(KeyEvent::with(
        b't' as u32,
        Modifiers::CONTROL | Modifiers::SHIFT,
    ));
    assert_eq!(ime.engine().status().schema_id, "soup_t9");

    for (pinyin, want) in [
        ("nihao", "你好"),
        ("zhongguo", "中国"),
        ("shijie", "世界"),
        ("xiexie", "谢谢"),
    ] {
        let digits = t9::to_digits(pinyin).unwrap();
        typ(&mut ime, &digits);
        let c = texts(&ime);
        eprintln!("{digits} → {c:?}");
        assert!(
            c.iter().take(5).any(|t| t == want),
            "{digits} ({pinyin}) → {c:?} lacks {want}"
        );
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
    }
    // 选词键是字母 a：选第一个候选
    typ(&mut ime, "64426");
    let first = texts(&ime)[0].clone();
    let (u, _) = ime.on_key(KeyEvent::from_char('a').unwrap());
    assert_eq!(
        u.commit.as_deref(),
        Some(first.as_str()),
        "letter 'a' selects the first candidate in T9"
    );

    ime.on_key(KeyEvent::with(
        keysym::SPACE,
        Modifiers::CONTROL | Modifiers::SHIFT,
    ));
    assert_eq!(ime.engine().status().schema_id, "soup_pinyin");
}

fn commit_digit<E: Engine>(ime: &mut ImeState<E>, d: char) -> Option<String> {
    let (u, _) = ime.on_key(KeyEvent::from_char(d).unwrap());
    u.commit
}

/// 中文 / 日文模式里的英文单词候选（SCOWL）、简拼补全（gong'n → 功能）、第 5 位指名符号。
#[test]
fn english_completion_and_named_symbols() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    assert!(ime.engine_mut().select_schema("soup_pinyin"));

    // 英文：中日首屏固定第 3 位；上屏的就是单词本身
    typ(&mut ime, "hello");
    let c = texts(&ime);
    let pos = c
        .iter()
        .position(|t| t == "hello")
        .unwrap_or_else(|| panic!("hello → {c:?}"));
    assert!(pos == 2, "hello rank {pos}: {c:?}");
    assert_eq!(
        commit_digit(&mut ime, char::from(b'1' + pos as u8)).as_deref(),
        Some("hello")
    );
    // 好的母语候选不被英文抢首位
    for (input, want) in [("nihao", "你好"), ("women", "我们"), ("shi", "是")] {
        typ(&mut ime, input);
        assert_eq!(texts(&ime)[0], want, "{input}");
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
    }
    typ(&mut ime, "women");
    assert!(
        texts(&ime).iter().any(|t| t == "women"),
        "english women offered"
    );
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    // 前缀补全（≥5 个字母）与大小写 / 撇号
    typ(&mut ime, "compu");
    assert!(
        texts(&ime).iter().any(|t| t == "computer"),
        "{:?}",
        texts(&ime)
    );
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    typ(&mut ime, "dont");
    assert!(
        texts(&ime).iter().any(|t| t == "don't"),
        "{:?}",
        texts(&ime)
    );
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    // 简拼：n 不再是叹词「嗯」的完整音节，gong'n → 功能 而不是 共嗯
    typ(&mut ime, "gong'n");
    let c = texts(&ime);
    assert_eq!(c[0], "功能", "gong'n → {c:?}");
    assert!(!c.iter().any(|t| t == "共嗯"), "{c:?}");
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    // 指名符号固定在第 5 位；按 5 上屏符号，按 6 选的是 Rime 原来的第 5 个
    typ(&mut ime, "youjiantou");
    let c = texts(&ime);
    assert_eq!(c[4], "→", "{c:?}");
    let sixth = c[5].clone();
    assert_eq!(commit_digit(&mut ime, '5').as_deref(), Some("→"));
    assert!(ime.current().preedit.is_none() && ime.current().menu.is_empty());
    typ(&mut ime, "youjiantou");
    // 右键 只覆盖 you jian，选中后剩下 tou 继续在预编辑里
    ime.on_key(KeyEvent::from_char('6').unwrap());
    let pre = ime
        .current()
        .preedit
        .clone()
        .map(|p| p.text)
        .unwrap_or_default();
    assert!(
        pre.starts_with(&sixth),
        "6 should pick Rime's 5th ({sixth}), preedit {pre}"
    );
    // 预编辑里已有选好的汉字时不插符号（选符号会丢掉前面的字）
    ime.on_key(KeyEvent::press(keysym::BACKSPACE));
    ime.on_key(KeyEvent::press(keysym::BACKSPACE));
    ime.on_key(KeyEvent::press(keysym::BACKSPACE));
    typ(&mut ime, "yuedengyu");
    assert!(!texts(&ime).iter().any(|t| t == "≈"), "{:?}", texts(&ime));
    ime.reset();
    typ(&mut ime, "yuedengyu");
    assert_eq!(
        texts(&ime)[4],
        "≈",
        "{:?} {:?}",
        texts(&ime),
        ime.current().preedit
    );
    // 翻页后不再插入
    ime.on_key(KeyEvent::from_char('=').unwrap());
    assert!(!texts(&ime).iter().any(|t| t == "≈"), "{:?}", texts(&ime));
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    typ(&mut ime, "nihao");
    assert!(!texts(&ime).iter().any(|t| t == "→"));
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    if japanese_available() {
        assert!(ime.engine_mut().select_schema("soup_japanese"));
        typ(&mut ime, "yajirushi");
        assert_eq!(texts(&ime)[4], "→", "{:?}", texts(&ime));
        assert_eq!(commit_digit(&mut ime, '5').as_deref(), Some("→"));
        typ(&mut ime, "nihongo");
        assert_eq!(texts(&ime)[0], "日本語");
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        typ(&mut ime, "hello");
        assert_eq!(texts(&ime)[2], "hello", "{:?}", texts(&ime));
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        // 4 个字母以内不做英文前缀补全（desu 不出 desultory）
        typ(&mut ime, "desu");
        assert!(
            !texts(&ime).iter().any(|t| t.starts_with("desu")),
            "{:?}",
            texts(&ime)
        );
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        assert!(ime.engine_mut().select_schema("soup_pinyin"));
    }
}

/// 末音节前缀补全（gongne / gongnen → 功能），单字母置顶与不出现英文候选。
#[test]
fn last_syllable_and_single_letter() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    assert!(ime.engine_mut().select_schema("soup_pinyin"));

    for input in ["gongne", "gongnen", "gong'ne", "gong'nen"] {
        typ(&mut ime, input);
        let c = texts(&ime);
        assert_eq!(c[0], "功能", "{input} → {c:?}");
        assert_eq!(commit_digit(&mut ime, '1').as_deref(), Some("功能"));
        assert!(ime.current().preedit.is_none());
    }
    // 精确匹配的词不被更长末音节的词抢走（我们 / women）
    typ(&mut ime, "women");
    assert_eq!(texts(&ime)[0], "我们");
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    // 单字母：固定首选，不出现英文单词
    for (ch, want) in [
        ('s', "是"),
        ('d', "的"),
        ('w', "我"),
        ('n', "你"),
        ('a', "啊"),
        ('o', "哦"),
    ] {
        typ(&mut ime, &ch.to_string());
        let c = texts(&ime);
        assert_eq!(c[0], want, "{ch} → {c:?}");
        assert!(
            c.iter().all(|t| !ime_core::complete::is_english_word(t)),
            "{ch} has english: {c:?}"
        );
        assert_eq!(commit_digit(&mut ime, '1').as_deref(), Some(want));
    }
    typ(&mut ime, "s");
    let (u, _) = ime.on_key(KeyEvent::press(keysym::SPACE));
    assert_eq!(u.commit.as_deref(), Some("是"));

    // custom.yaml 覆盖优先，且不受学习影响（再输入仍是覆盖后的字）
    let user = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rime-e2e/user");
    std::fs::write(
        user.join("soup_initials.custom.yaml"),
        "initials:\n  s: 所\n",
    )
    .unwrap();
    ime_core::initials::reload();
    typ(&mut ime, "s");
    assert_eq!(texts(&ime)[0], "所", "{:?}", texts(&ime));
    ime.on_key(KeyEvent::press(keysym::ESCAPE));
    std::fs::write(user.join("soup_initials.custom.yaml"), "initials: {}\n").unwrap();
    ime_core::initials::reload();
    typ(&mut ime, "s");
    assert_eq!(texts(&ime)[0], "是");
    ime.on_key(KeyEvent::press(keysym::ESCAPE));

    if japanese_available() {
        assert!(ime.engine_mut().select_schema("soup_japanese"));
        typ(&mut ime, "a");
        let c = texts(&ime);
        assert!(
            c.iter().all(|t| !ime_core::complete::is_english_word(t)),
            "ja a → {c:?}"
        );
        assert!(!c.is_empty());
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        typ(&mut ime, "hello");
        assert_eq!(texts(&ime)[2], "hello", "{:?}", texts(&ime));
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        assert!(ime.engine_mut().select_schema("soup_pinyin"));
    }
}

#[test]
fn english_selection_with_releases() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    for schema in ["soup_pinyin", "soup_japanese"] {
        assert!(ime.engine_mut().select_schema(schema));
        for c in "hello".chars() {
            ime.on_key(KeyEvent::press(c as u32));
            ime.on_key(KeyEvent::release(c as u32));
        }
        assert_eq!(ime.current().menu.highlighted, 0);
        assert_eq!(texts(&ime)[2], "hello");
        assert_eq!(commit_digit(&mut ime, '3').as_deref(), Some("hello"));
        ime.on_key(KeyEvent::press(keysym::SHIFT_L));
        ime.on_key(KeyEvent::with('C' as u32, Modifiers::SHIFT));
        ime.on_key(KeyEvent::release('C' as u32));
        ime.on_key(KeyEvent::release(keysym::SHIFT_L));
        typ(&mut ime, "ompu");
        let choices = texts(&ime);
        assert_eq!(choices[0], "Compu");
        let idx = choices.iter().position(|s| s == "Computer").unwrap();
        assert_eq!(
            commit_digit(&mut ime, (b'1' + idx as u8) as char).as_deref(),
            Some("Computer")
        );
        assert!(!ime.engine().status().ascii_mode);
        for c in "COMPU".chars() {
            ime.on_key(KeyEvent::with(c as u32, Modifiers::LOCK));
        }
        assert!(texts(&ime).iter().any(|c| c == "COMPUTER"));
        assert_eq!(
            ime.on_key(KeyEvent::press(keysym::RETURN))
                .0
                .commit
                .as_deref(),
            Some("COMPU")
        );
        typ(&mut ime, "Ab");
        ime.on_key(KeyEvent::press(keysym::BACKSPACE));
        assert_eq!(texts(&ime)[0], "A");
        ime.on_key(KeyEvent::press(keysym::ESCAPE));
        assert!(ime.current().preedit.is_none());
        typ(&mut ime, "Test");
        ime.reset();
        assert!(
            !ime.on_key(KeyEvent::with(
                'C' as u32,
                Modifiers::CONTROL | Modifiers::SHIFT
            ))
            .0
            .snapshot
            .status
            .composing
        );
    }
    ime.engine_mut().select_schema("soup_pinyin");
}

#[test]
fn english_digits_without_a_candidate_stay_in_the_word() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    for schema in ["soup_pinyin", "soup_japanese"] {
        assert!(ime.engine_mut().select_schema(schema));
        for text in ["HTTP2", "GPT4", "Win9", "HTTP201", "Win9x"] {
            for c in text.chars() {
                let (u, _) = ime.on_key(KeyEvent::press(c as u32));
                assert!(u.handled && u.commit.is_none(), "{text}: {c}");
                ime.on_key(KeyEvent::release(c as u32));
            }
            assert_eq!(ime.current().preedit.as_ref().unwrap().text, text);
            let (u, _) = ime.on_key(KeyEvent::press(keysym::RETURN));
            assert_eq!(u.commit.as_deref(), Some(text));
            assert!(u.snapshot.preedit.is_none());
        }

        typ(&mut ime, "Compu");
        ime.on_key(KeyEvent::press(0xffb0)); // 小键盘 0
        ime.on_key(KeyEvent::press(keysym::BACKSPACE));
        assert_eq!(commit_digit(&mut ime, '4').as_deref(), Some("Computer"));

        typ(&mut ime, "HTTP2");
        ime.on_key(KeyEvent::press(keysym::DOWN));
        let (u, _) = ime.on_key(KeyEvent::press(keysym::SPACE));
        assert_eq!(u.commit.as_deref(), Some("HTTP2"));
    }
    ime.engine_mut().select_schema("soup_pinyin");
}

#[test]
fn alternative_sentences_can_be_selected_and_committed() {
    let _g = serial();
    let Some(rt) = runtime() else { return };
    let mut ime = ImeState::new(RimeEngine::new(rt).unwrap());
    let pinyin = "qingwencantingzainali";
    let digits = t9::to_digits(pinyin).unwrap();
    for (schema, input, keys) in [
        ("soup_t9", digits.as_str(), b"asdfghj"),
        ("soup_pinyin", pinyin, b"1234567"),
    ] {
        assert!(ime.engine_mut().select_schema(schema));
        typ(&mut ime, input);
        let choices = texts(&ime);
        let target = "请问餐厅在哪里";
        let index = choices
            .iter()
            .take(5)
            .position(|text| text == target)
            .unwrap_or_else(|| panic!("{schema}: {choices:?} lacks {target}"));
        let (u, _) = ime.on_key(KeyEvent::press(keys[index] as u32));
        assert_eq!(u.commit.as_deref(), Some(target));
        assert!(u.snapshot.preedit.is_none());
    }
}
