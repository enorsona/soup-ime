//! C ABI，签名见 `include/soup_ime.h`。

use ime_core::{Config, Engine, ImeState, KeyEvent, KeyTrace, MockEngine, Modifiers, RimeEngine, RimeOptions, Snapshot, Stage};
use ime_render::{to_bgra, CandidateView, Renderer};
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

pub struct SoupEngine {
    ime: ImeState<Box<dyn Engine>>,
    renderer: Renderer,
    pending_commit: Option<String>,
    trace: Option<KeyTrace>,
    keys_since_report: u32,
    report_every: u32,
}

thread_local! {
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_error(e: impl ToString) {
    LAST_ERROR.with(|l| *l.borrow_mut() = Some(e.to_string()));
}

fn to_c(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', "")).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
}

impl SoupEngine {
    fn snapshot(&self) -> &Snapshot {
        self.ime.current()
    }

    fn flush_trace(&mut self) {
        if let Some(t) = self.trace.take() {
            self.ime.latency.record(t);
            self.keys_since_report += 1;
            if self.report_every > 0 && self.keys_since_report >= self.report_every {
                self.keys_since_report = 0;
                eprint!("[soup-ime latency]\n{}", self.ime.latency.report());
            }
        }
    }
}

/// # Safety
/// `config_path` 为 NULL 或有效 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_new(config_path: *const c_char, use_mock: bool) -> *mut SoupEngine {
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
    LAST_ERROR.with(|l| l.borrow().as_deref().map(to_c).unwrap_or(std::ptr::null_mut()))
}

/// # Safety
/// `engine` 有效。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_process_key(engine: *mut SoupEngine, keysym: u32, modifiers: u32) -> bool {
    let e = &mut *engine;
    e.flush_trace();
    let (u, trace) = e.ime.on_key(KeyEvent::with(keysym, Modifiers(modifiers)));
    if let Some(c) = u.commit {
        e.pending_commit.get_or_insert_with(String::new).push_str(&c);
    }
    e.trace = Some(trace);
    u.handled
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
    (*engine).pending_commit.take().map(|s| to_c(&s)).unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `engine` 有效；`cursor_bytes` 可为 NULL。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_preedit(engine: *const SoupEngine, cursor_bytes: *mut u32) -> *mut c_char {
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
pub unsafe extern "C" fn soup_engine_candidate_text(engine: *const SoupEngine, index: u32) -> *mut c_char {
    (*engine).snapshot().menu.candidates.get(index as usize).map(|c| to_c(&c.text)).unwrap_or(std::ptr::null_mut())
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
pub unsafe extern "C" fn soup_engine_ascii_mode(engine: *const SoupEngine) -> bool {
    (*engine).ime.engine().status().ascii_mode
}

/// # Safety
/// `engine` 有效，`width`/`height` 非空。
#[no_mangle]
pub unsafe extern "C" fn soup_engine_render_bgra(engine: *mut SoupEngine, scale: f32, width: *mut u32, height: *mut u32) -> *mut u8 {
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
}
