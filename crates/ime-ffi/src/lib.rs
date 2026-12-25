//! C ABI，签名见 `include/soup_ime.h`。

use ime_core::{
    Config, Engine, ImeState, KeyEvent, KeyTrace, MockEngine, Modifiers, RimeEngine, RimeOptions,
    Snapshot, Stage,
};
use ime_render::{to_bgra, CandidateView, Renderer};
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::fs::{File, OpenOptions};
use std::io::{LineWriter, Write};
use std::path::{Path, PathBuf};

pub struct SoupEngine {
    ime: ImeState<Box<dyn Engine>>,
    renderer: Renderer,
    pending_commit: Option<String>,
    trace: Option<KeyTrace>,
    keys_since_report: u32,
    report_every: u32,
    latency_log: Option<LineWriter<File>>,
}

fn open_log(path: &Path) -> std::io::Result<LineWriter<File>> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map(LineWriter::new)
}

thread_local! {
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_error(e: impl ToString) {
    LAST_ERROR.with(|l| *l.borrow_mut() = Some(e.to_string()));
}

fn to_c(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', ""))
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

impl SoupEngine {
    fn snapshot(&self) -> &Snapshot {
        self.ime.current()
    }

    /// 在候选窗贴出之后（热路径之外）调用：记录统计并写日志。
    fn flush_trace(&mut self) {
        if let Some(t) = self.trace.take() {
            self.ime.latency.record(t);
            // 默认只更新内存中的延迟样本，不写出单键事件或按键时间。
            if self.report_every == 0 && self.latency_log.is_none() {
                return;
            }
            self.keys_since_report += 1;
            let every = if self.report_every == 0 {
                200
            } else {
                self.report_every
            };
            if self.keys_since_report >= every {
                self.keys_since_report = 0;
                let report = self.ime.latency.report();
                if let Some(log) = &mut self.latency_log {
                    let _ = log.write_all(report.as_bytes());
                } else {
                    eprint!("[soup-ime latency]\n{report}");
                }
            }
        }
    }
}

/// # Safety
/// `config_path` 为 NULL 或有效 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_new(
    config_path: *const c_char,
    use_mock: bool,
) -> *mut SoupEngine {
    let config = if config_path.is_null() {
        Config::load_default()
    } else {
        let p = CStr::from_ptr(config_path).to_string_lossy().into_owned();
        match Config::load(Path::new(&p)) {
            Ok(c) => c,
            Err(e) => {
                set_error(e);
                return std::ptr::null_mut();
            }
        }
    };
    let engine: Box<dyn Engine> = if use_mock {
        Box::new(MockEngine::new())
    } else {
        match RimeEngine::open(RimeOptions::from_config(&config.rime)) {
            Ok(mut e) => {
                if let Some(s) = &config.rime.schema {
                    e.select_schema(s);
                }
                Box::new(e)
            }
            Err(e) => {
                set_error(e);
                return std::ptr::null_mut();
            }
        }
    };
    Box::into_raw(Box::new(SoupEngine {
        ime: ImeState::new(engine),
        renderer: Renderer::new(config.theme.clone()),
        pending_commit: None,
        trace: None,
        keys_since_report: 0,
        report_every: config.latency_report_every,
        latency_log: config.latency_log.as_deref().and_then(|p| open_log(p).ok()),
    }))
}

/// # Safety
/// `engine` 来自 `soup_engine_new` 且只释放一次。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_free(engine: *mut SoupEngine) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

#[no_mangle]
pub extern "C" fn soup_last_error() -> *mut c_char {
    LAST_ERROR.with(|l| {
        l.borrow()
            .as_deref()
            .map(to_c)
            .unwrap_or(std::ptr::null_mut())
    })
}

/// 实际加载的 librime 的描述（版本 + 路径），如 "librime 1.18.0 from /…/SoupIME.app/Contents/Frameworks/librime.1.dylib"。
/// 运行时还没初始化（或用的是 mock）时返回 NULL。用 `soup_string_free` 释放。
#[no_mangle]
pub extern "C" fn soup_rime_describe() -> *mut c_char {
    ime_core::RimeRuntime::current()
        .map(|rt| to_c(&rt.describe()))
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_process_key(
    engine: *mut SoupEngine,
    keysym: u32,
    modifiers: u32,
) -> bool {
    let e = &mut *engine;
    e.flush_trace();
    let (u, trace) = e.ime.on_key(KeyEvent::with(keysym, Modifiers(modifiers)));
    if let Some(c) = u.commit {
        e.pending_commit
            .get_or_insert_with(String::new)
            .push_str(&c);
    }
    e.trace = Some(trace);
    u.handled
}

/// # Safety
/// `engine` 有效，`path` 为 NULL（关闭）或有效 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_set_latency_log(
    engine: *mut SoupEngine,
    path: *const c_char,
) -> bool {
    let e = &mut *engine;
    if path.is_null() {
        e.latency_log = None;
        return true;
    }
    let p = PathBuf::from(CStr::from_ptr(path).to_string_lossy().into_owned());
    match open_log(&p) {
        Ok(f) => {
            e.latency_log = Some(f);
            true
        }
        Err(err) => {
            set_error(err);
            false
        }
    }
}

/// 把 `src_dir` 下（含 `vendor/*/`）的 yaml 同步到 Rime 用户目录。返回写入文件数，失败返回 -1。
///
/// # Safety
/// 两个参数都是有效 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn soup_install_shared_config(
    src_dir: *const c_char,
    user_dir: *const c_char,
) -> i32 {
    let s = CStr::from_ptr(src_dir).to_string_lossy().into_owned();
    let d = CStr::from_ptr(user_dir).to_string_lossy().into_owned();
    match ime_core::install_shared_config(Path::new(&s), Path::new(&d)) {
        Ok(n) => n as i32,
        Err(err) => {
            set_error(err);
            -1
        }
    }
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_reset(engine: *mut SoupEngine) {
    let e = &mut *engine;
    e.ime.reset();
    e.pending_commit = None;
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_take_commit(engine: *mut SoupEngine) -> *mut c_char {
    (*engine)
        .pending_commit
        .take()
        .map(|s| to_c(&s))
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `engine` 有效；`cursor_bytes` 可为 NULL。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_preedit(
    engine: *const SoupEngine,
    cursor_bytes: *mut u32,
) -> *mut c_char {
    match &(*engine).snapshot().preedit {
        Some(p) => {
            if !cursor_bytes.is_null() {
                *cursor_bytes = p.cursor as u32;
            }
            to_c(&p.text)
        }
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_candidate_count(engine: *const SoupEngine) -> u32 {
    (*engine).snapshot().menu.candidates.len() as u32
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_candidate_text(
    engine: *const SoupEngine,
    index: u32,
) -> *mut c_char {
    (*engine)
        .snapshot()
        .menu
        .candidates
        .get(index as usize)
        .map(|c| to_c(&c.text))
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_schema_name(engine: *const SoupEngine) -> *mut c_char {
    to_c(&(*engine).ime.engine().status().schema_name)
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_schema_id(engine: *const SoupEngine) -> *mut c_char {
    to_c(&(*engine).ime.engine().status().schema_id)
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_ascii_mode(engine: *const SoupEngine) -> bool {
    (*engine).ime.engine().status().ascii_mode
}

/// # Safety
/// `engine` 有效，`width`/`height` 非空。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_render_bgra(
    engine: *mut SoupEngine,
    scale: f32,
    width: *mut u32,
    height: *mut u32,
) -> *mut u8 {
    let e = &mut *engine;
    let snap = e.ime.current().clone();
    let view = CandidateView::from_snapshot(&snap);
    match e.renderer.render(&view, scale) {
        Some(pm) => {
            *width = pm.width();
            *height = pm.height();
            let mut v = to_bgra(&pm).into_boxed_slice();
            let p = v.as_mut_ptr();
            std::mem::forget(v);
            p
        }
        None => {
            *width = 0;
            *height = 0;
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_mark_preedit_sent(engine: *mut SoupEngine) {
    if let Some(t) = &mut (*engine).trace {
        t.mark(Stage::PreeditSent);
    }
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_mark_candidates_presented(engine: *mut SoupEngine) {
    let e = &mut *engine;
    if let Some(t) = &mut e.trace {
        t.mark(Stage::CandidatesPresented);
    }
    e.flush_trace();
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_latency_report(engine: *const SoupEngine) -> *mut c_char {
    to_c(&(*engine).ime.latency.report())
}

/// # Safety
/// `s` 来自本库或为 NULL。
#[no_mangle]
pub unsafe extern "C" fn soup_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

/// # Safety
/// `buf`/`len` 来自 `soup_engine_render_bgra`。
#[no_mangle]
pub unsafe extern "C" fn soup_buffer_free(buf: *mut u8, len: usize) {
    if !buf.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(buf, len)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_roundtrip_with_mock() {
        unsafe {
            let e = soup_engine_new(std::ptr::null(), true);
            assert!(!e.is_null());
            for c in "nihao".bytes() {
                assert!(soup_engine_process_key(e, c as u32, 0));
            }
            let mut cur = 0;
            let p = soup_engine_preedit(e, &mut cur);
            assert_eq!(CStr::from_ptr(p).to_str().unwrap(), "nihao");
            assert_eq!(cur, 5);
            soup_string_free(p);
            assert!(soup_engine_candidate_count(e) > 0);
            let (mut w, mut h) = (0, 0);
            let buf = soup_engine_render_bgra(e, 1.0, &mut w, &mut h);
            assert!(!buf.is_null() && w > 0 && h > 0);
            soup_buffer_free(buf, (w * h * 4) as usize);
            soup_engine_mark_preedit_sent(e);
            soup_engine_mark_candidates_presented(e);
            assert!(soup_engine_process_key(e, 0x20, 0));
            let c = soup_engine_take_commit(e);
            assert_eq!(CStr::from_ptr(c).to_str().unwrap(), "你好");
            soup_string_free(c);
            assert!(soup_engine_take_commit(e).is_null());
            soup_engine_free(e);
        }
    }

    #[test]
    fn latency_log_only_emits_aggregate_reports_when_enabled() {
        let dir = std::env::temp_dir().join(format!("soup-ime-latency-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let config = dir.join("soup-ime.toml");
        std::fs::write(&config, "").unwrap();
        let path = CString::new(config.to_string_lossy().as_bytes()).unwrap();
        let log = dir.join("stats.log");
        let lp = CString::new(log.to_string_lossy().as_bytes()).unwrap();
        unsafe {
            let e = soup_engine_new(path.as_ptr(), true);
            assert!(!e.is_null());
            let sample = || {
                assert!(soup_engine_process_key(e, b'n' as u32, 0));
                soup_engine_mark_preedit_sent(e);
                soup_engine_mark_candidates_presented(e);
                soup_engine_reset(e);
            };
            assert!(soup_engine_set_latency_log(e, lp.as_ptr()));
            for _ in 0..199 {
                sample();
            }
            assert_eq!(
                std::fs::metadata(&log).unwrap().len(),
                0,
                "no per-key writes"
            );
            sample();
            let text = std::fs::read_to_string(&log).unwrap();
            let report = soup_engine_latency_report(e);
            let aggregate = CStr::from_ptr(report).to_str().unwrap();
            assert!(aggregate.contains("n=200") && aggregate.contains("p95="));
            assert_eq!(text, aggregate);
            soup_string_free(report);

            assert!(soup_engine_set_latency_log(e, std::ptr::null()));
            for _ in 0..200 {
                sample();
            }
            assert_eq!(std::fs::read_to_string(&log).unwrap(), text);
            soup_engine_free(e);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
