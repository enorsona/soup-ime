//! input-method-v2 守护进程（Hyprland / sway / 其他 wlroots 系合成器；KDE 也实现了这组协议）。
//!
//! 设计要点（不用 fcitx5 / ibus）：
//! - **一个进程、一个 calloop 事件循环**。按键 → librime → 预编辑/候选 → 画候选窗，在同一个回调里同步完成，
//!   中间不跨线程、不走 D-Bus、没有面板进程。应用侧走 text-input-v3，由合成器转给这里的 input-method-v2。
//! - 候选窗画在 `zwp_input_popup_surface_v2` 上（tiny-skia + cosmic-text 画位图、wl_shm 提交），由合成器按光标位置摆放。
//! - 只在内容变化时 attach/damage/commit，不等 frame callback，不挡下一次按键。
//! - 按键按**方案固定的布局**翻译（中文 = US，日文 = JIS），和 macOS 版一致；没被 Rime 吃掉的可打印键，
//!   如果方案布局和系统布局给出的字符不同，就直接上屏方案布局的字符，否则经 `zwp_virtual_keyboard_v1` 原样转发。
//! - 单击 Shift 切中英（Rime ascii_composer），Alt+Shift 切中/日（本文件的和弦状态机 → Rime 的 Control+Shift+space）。
//! - 引擎吃掉的键由这里自己做按键重复（应用收不到这些键，无法自己重复）。
//! - 密码框（content purpose = password/pin 或 hidden/sensitive 提示）自动直通。
//! - 控制面（状态/切方案/延迟）走 Unix socket，不在热路径上。

use crate::chord::{self, AltShiftChord};
use crate::xkb::{SchemeLayouts, Xkb};
use crate::{control, keymap};
use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use calloop_wayland_source::WaylandSource;
use ime_core::{
    keysym, Config, Engine, ImeState, KeyEvent, MockEngine, Modifiers, RimeEngine, RimeOptions,
    Stage, Update,
};
use ime_render::{to_bgra, CandidateView, Renderer};
use std::collections::HashSet;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Duration;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_method_keyboard_grab_v2::{
    self, ZwpInputMethodKeyboardGrabV2,
};
use wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_method_manager_v2::ZwpInputMethodManagerV2;
use wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_method_v2::{
    self, ZwpInputMethodV2,
};
use wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

/// text-input-v3 content purpose / hint 里表示“别经过输入法”的值。
const PURPOSE_PASSWORD: u32 = 8;
const PURPOSE_PIN: u32 = 9;
const HINT_HIDDEN_TEXT: u32 = 0x40;
const HINT_SENSITIVE_DATA: u32 = 0x80;

pub fn is_sensitive(hint: u32, purpose: u32) -> bool {
    purpose == PURPOSE_PASSWORD
        || purpose == PURPOSE_PIN
        || hint & (HINT_HIDDEN_TEXT | HINT_SENSITIVE_DATA) != 0
}

/// 没被 Rime 吃掉的键：方案布局给出的字符和系统布局不同才由我们上屏，否则原样转发。
/// 带 Ctrl / Alt / Super 的组合键总是转发（快捷键交给应用）。
pub fn passthrough_text(
    scheme: Option<String>,
    system: Option<String>,
    mods: Modifiers,
) -> Option<String> {
    let shortcut = Modifiers::CONTROL.0 | Modifiers::ALT.0 | Modifiers::SUPER.0;
    if mods.0 & shortcut != 0 {
        return None;
    }
    let text = scheme?;
    (system.as_deref() != Some(text.as_str())).then_some(text)
}

#[derive(Default)]
struct Keys {
    down: HashSet<u32>,
    forwarded: HashSet<u32>,
    time: u32,
}

impl Keys {
    fn edge(&mut self, time: u32, key: u32, pressed: bool) -> bool {
        self.time = time;
        if pressed {
            self.down.insert(key)
        } else {
            self.down.remove(&key)
        }
    }

    fn send(&mut self, key: u32, pressed: bool) -> bool {
        if pressed {
            self.forwarded.insert(key)
        } else {
            self.forwarded.remove(&key)
        }
    }

    fn release_all(&mut self, mut release: impl FnMut(u32, u32)) {
        self.down.clear();
        for key in self.forwarded.drain() {
            release(self.time, key);
        }
    }
}

// Only text, deletion and navigation repeat. Never repeat a selection or activation.
fn repeatable(sym: Option<u32>, mods: Modifiers) -> bool {
    mods.0 & !(Modifiers::SHIFT.0 | Modifiers::LOCK.0) == 0
        && matches!(
            sym,
            Some(
                65..=90
                | 97..=122
                | keysym::BACKSPACE
                | keysym::DELETE
                | keysym::LEFT
                | keysym::RIGHT
                | keysym::UP
                | keysym::DOWN,
            )
        )
}

struct App {
    ime: ImeState<Box<dyn Engine>>,
    renderer: Renderer,
    conn: Connection,
    qh: QueueHandle<App>,
    handle: LoopHandle<'static, App>,
    compositor: WlCompositor,
    shm: WlShm,
    input_method: ZwpInputMethodV2,
    vk: Option<ZwpVirtualKeyboardV1>,
    vk_has_keymap: bool,
    grab: Option<ZwpInputMethodKeyboardGrabV2>,
    popup: Option<(WlSurface, ZwpInputPopupSurfaceV2)>,
    popup_scale: i32,
    last_snapshot: Option<ime_core::Snapshot>,
    focus_changed: bool,
    pending_active: bool,
    active: bool,
    pending_sensitive: bool,
    sensitive: bool,
    done_serial: u32,
    xkb_mods: u32,
    /// 合成器发来的 keymap（系统布局）
    xkb: Option<Xkb>,
    /// 方案固定布局（中文 US / 日文 JIS）
    layouts: SchemeLayouts,
    chord: AltShiftChord,
    held: Keys,
    /// 按下时由我们直接上屏了字符的键，松开时吞掉
    swallowed: HashSet<u32>,
    repeat_rate: i32,
    repeat_delay: i32,
    repeat_key: Option<u32>,
    repeat_gen: u64,
    control: UnixListener,
    running: bool,
    report_every: u32,
    keys: u32,
}

impl App {
    fn release_keys(&mut self) {
        self.stop_repeat();
        self.chord.reset();
        self.swallowed.clear();
        let vk = self.vk.as_ref().filter(|_| self.vk_has_keymap);
        self.held.release_all(|time, k| {
            if let Some(v) = vk {
                v.key(time, k, 0);
            }
        });
        if let Some(v) = vk {
            v.modifiers(0, 0, 0, 0);
        }
        let _ = self.conn.flush();
    }

    fn apply_activation(&mut self) {
        let boundary = std::mem::take(&mut self.focus_changed)
            || self.active != self.pending_active
            || self.sensitive != self.pending_sensitive;
        if !boundary {
            return;
        }
        self.release_keys();
        self.sensitive = self.pending_sensitive;
        self.active = self.pending_active;
        if self.ime.reset() {
            self.hide_popup();
        }
        if self.active {
            if self.grab.is_none() {
                self.grab = Some(self.input_method.grab_keyboard(&self.qh, ()));
            }
            if self.popup.is_none() {
                let surface = self.compositor.create_surface(&self.qh, ());
                let popup = self
                    .input_method
                    .get_input_popup_surface(&surface, &self.qh, ());
                self.popup = Some((surface, popup));
            }
        } else if let Some(g) = self.grab.take() {
            g.release();
        }
    }

    fn is_japanese(&self) -> bool {
        self.ime.current().status.schema_id == "soup_japanese"
    }

    /// 按当前方案的布局翻译：keysym 与 Rime 修饰键掩码。
    fn translate(&self, key: u32) -> (Option<u32>, Modifiers, Option<String>) {
        if let Some(x) = self.layouts.get(self.is_japanese()) {
            return (
                Some(x.keysym(key)).filter(|&s| s != 0),
                x.rime_modifiers(),
                x.text(key),
            );
        }
        match &self.xkb {
            Some(x) => (
                Some(x.keysym(key)).filter(|&s| s != 0),
                x.rime_modifiers(),
                x.text(key),
            ),
            None => {
                let sym = keymap::keysym(key, self.xkb_mods & 1 != 0);
                let text = sym
                    .and_then(char::from_u32)
                    .filter(|c| !c.is_control())
                    .map(String::from);
                (sym, keymap::modifiers(self.xkb_mods), text)
            }
        }
    }

    fn on_key(&mut self, time: u32, key: u32, state: WEnum<wl_keyboard::KeyState>) {
        let pressed = match state {
            WEnum::Value(wl_keyboard::KeyState::Pressed) => true,
            WEnum::Value(wl_keyboard::KeyState::Released) => false,
            _ => return,
        };
        if !self.active || !self.held.edge(time, key, pressed) {
            return;
        }
        // 按下任何键、或松开正在重复的键，都停止重复
        if (pressed && self.repeat_key.is_some()) || (!pressed && self.repeat_key == Some(key)) {
            self.stop_repeat();
        }

        if self.sensitive {
            self.forward(time, key, pressed);
            return;
        }

        let co = self.chord.key(key, pressed);
        if co.began {
            // 打断 Rime 的“单击 Shift 切中英”：和弦里的 Shift 不算单击
            self.feed(KeyEvent::with(
                keysym::ALT_L,
                Modifiers::SHIFT | Modifiers::ALT,
            ));
            self.feed(KeyEvent::with(
                keysym::ALT_L,
                Modifiers::SHIFT | Modifiers::ALT | Modifiers::RELEASE,
            ));
        }
        if co.toggle {
            // 与 Ctrl+Shift+space 相同（方案里 key_binder 绑定为切到另一个方案）
            self.feed(KeyEvent::with(
                keysym::SPACE,
                Modifiers::CONTROL | Modifiers::SHIFT,
            ));
        }
        if co.hide_from_engine {
            self.forward(time, key, pressed);
            return;
        }

        if chord::is_modifier(key) {
            // 修饰键：既交给 Rime（单击 Shift 切中英、Caps Lock），也总是转发给应用（和 macOS 的 flagsChanged 一样）
            let (sym, mut mods, _) = self.translate(key);
            if !pressed {
                mods = mods | Modifiers::RELEASE;
            }
            if let Some(sym) = sym {
                self.feed(KeyEvent::with(sym, mods));
            }
            self.forward(time, key, pressed);
            return;
        }

        if !pressed {
            if self.swallowed.remove(&key) {
                return;
            }
            if self.held.forwarded.contains(&key) {
                self.forward(time, key, false);
                return;
            }
            let (sym, mods, _) = self.translate(key);
            if let Some(sym) = sym {
                self.feed(KeyEvent::with(sym, mods | Modifiers::RELEASE));
            }
            return;
        }
        self.press(time, key, true);
    }

    /// 按下（含按键重复）。返回是否需要继续重复。
    fn press(&mut self, time: u32, key: u32, first: bool) -> bool {
        let (sym, mods, text) = self.translate(key);
        if let Some(sym) = sym {
            if self.feed(KeyEvent::with(sym, mods)) {
                if first && repeatable(Some(sym), mods) {
                    self.start_repeat(key);
                }
                return true;
            }
        }
        let system = self.xkb.as_ref().and_then(|x| x.text(key));
        if let Some(t) = passthrough_text(text, system, mods) {
            self.input_method.commit_string(t);
            self.input_method.commit(self.done_serial);
            let _ = self.conn.flush();
            if first {
                self.swallowed.insert(key);
                if repeatable(sym, mods) {
                    self.start_repeat(key);
                }
            }
            return true;
        }
        if first {
            self.forward(time, key, true);
        }
        false
    }

    fn start_repeat(&mut self, key: u32) {
        if self.repeat_rate <= 0 {
            return;
        }
        self.repeat_gen = self.repeat_gen.wrapping_add(1);
        self.repeat_key = Some(key);
        let gen = self.repeat_gen;
        let interval = Duration::from_micros(1_000_000 / self.repeat_rate.max(1) as u64);
        let delay = Duration::from_millis(self.repeat_delay.max(0) as u64);
        let _ =
            self.handle
                .insert_source(Timer::from_duration(delay), move |_, _, app: &mut App| {
                    if app.repeat_gen != gen || app.repeat_key != Some(key) || !app.active {
                        return TimeoutAction::Drop;
                    }
                    if app.press(0, key, false) {
                        TimeoutAction::ToDuration(interval)
                    } else {
                        TimeoutAction::Drop
                    }
                });
    }

    fn stop_repeat(&mut self) {
        self.repeat_key = None;
        self.repeat_gen = self.repeat_gen.wrapping_add(1);
    }

    fn forward(&mut self, time: u32, key: u32, pressed: bool) {
        if let (Some(vk), true) = (&self.vk, self.vk_has_keymap) {
            if !self.held.send(key, pressed) {
                return;
            }
            vk.key(time, key, pressed as u32);
            let _ = self.conn.flush();
        }
    }

    /// 热路径。
    fn feed(&mut self, key: KeyEvent) -> bool {
        let (u, mut trace) = self.ime.on_key(key);
        if u.commit.is_none() && !u.preedit_changed && !u.menu_changed {
            return u.handled;
        }
        self.send_text(&u);
        trace.mark(Stage::PreeditSent);
        if u.menu_changed || u.preedit_changed {
            self.draw_popup(&u);
        }
        let _ = self.conn.flush();
        trace.mark(Stage::CandidatesPresented);
        self.ime.latency.record(trace);
        self.keys += 1;
        if self.report_every > 0 && self.keys % self.report_every == 0 {
            eprint!("{}", self.ime.latency.report());
        }
        u.handled
    }

    fn send_text(&mut self, u: &Update) {
        let im = &self.input_method;
        if let Some(c) = &u.commit {
            im.commit_string(c.clone());
        }
        // input-method-v2 的状态是双缓冲的：每次 commit 都要带上完整预编辑，否则视为清空。
        if let Some(p) = &u.snapshot.preedit {
            im.set_preedit_string(p.text.clone(), p.cursor as i32, p.cursor as i32);
        }
        im.commit(self.done_serial);
    }

    fn draw_popup(&mut self, u: &Update) {
        self.last_snapshot = Some(u.snapshot.clone());
        self.redraw();
    }

    fn redraw(&mut self) {
        let Some(surface) = self.popup.as_ref().map(|(s, _)| s.clone()) else {
            return;
        };
        let Some(snap) = self.last_snapshot.as_ref() else {
            return;
        };
        // 预编辑已在应用内联显示，候选窗里不再重复
        let mut view = CandidateView::from_snapshot(snap);
        view.preedit = None;
        let scale = self.popup_scale.max(1);
        let rendered = self.renderer.render(&view, scale as f32);
        match rendered {
            Some(pm) => {
                if let Err(e) = self.attach(&surface, &pm, scale) {
                    eprintln!("popup draw failed: {e}");
                }
            }
            None => self.hide_popup(),
        }
    }

    fn attach(
        &self,
        surface: &WlSurface,
        pm: &ime_render::Pixmap,
        scale: i32,
    ) -> std::io::Result<()> {
        let (w, h) = (pm.width() as i32, pm.height() as i32);
        let stride = w * 4;
        let size = stride * h;
        // TODO: 复用双缓冲 memfd 池，避免每帧建文件
        let file = tempfile::tempfile()?;
        file.set_len(size as u64)?;
        file.write_all_at(&to_bgra(pm), 0)?;
        let pool = self.shm.create_pool(file.as_fd(), size, &self.qh, ());
        let buffer = pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, &self.qh, ());
        pool.destroy();
        if surface.version() >= 3 {
            surface.set_buffer_scale(scale);
        }
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
        Ok(())
    }

    fn hide_popup(&mut self) {
        self.last_snapshot = None;
        if let Some((s, _)) = &self.popup {
            s.attach(None, 0, 0);
            s.commit();
        }
    }

    fn control_command(&mut self, cmd: &str) -> String {
        let (verb, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match verb {
            "status" => {
                let s = self.ime.engine().status();
                format!(
                    "{}\t{}\t{}",
                    s.schema_id,
                    s.schema_name,
                    if s.ascii_mode { "ascii" } else { "native" }
                )
            }
            "schemas" => self
                .ime
                .engine()
                .schemas()
                .into_iter()
                .map(|(i, n)| format!("{i}\t{n}"))
                .collect::<Vec<_>>()
                .join("\n"),
            "schema" => {
                if self.ime.engine_mut().select_schema(arg.trim()) {
                    self.stop_repeat();
                    if self.active && !self.sensitive && self.ime.current().preedit.is_some() {
                        // 控制命令不经过 feed。提交空状态，让客户端同步清掉原方案的预编辑。
                        self.input_method.commit(self.done_serial);
                    }
                    self.ime.reset();
                    self.hide_popup();
                    "ok".into()
                } else {
                    "error: unknown schema".into()
                }
            }
            "candidates" => {
                // 当前一页候选：首行 page<TAB>页码<TAB>last|more，之后每行 标签<TAB>文字
                let snap = self.ime.current();
                let m = &snap.menu;
                let mut out = format!(
                    "page\t{}\t{}",
                    m.page_no,
                    if m.is_last_page { "last" } else { "more" }
                );
                for (i, c) in m.candidates.iter().enumerate() {
                    out.push_str(&format!("\n{}\t{}", m.label(i), c.text));
                }
                out
            }
            "latency" => self.ime.latency.report(),
            "quit" => {
                self.running = false;
                "bye".into()
            }
            _ => "error: unknown command".into(),
        }
    }
}

/// 打包安装的方案与词典所在目录（启动时同步到用户目录；`*.custom.yaml` 永不覆盖）。
/// 优先级：`SOUP_IME_DATA` → `<exe>/../share/soup-ime/rime` → `/usr/share/soup-ime/rime`。
pub fn shared_data_source() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SOUP_IME_DATA").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let exe_rel = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("../share/soup-ime/rime")));
    exe_rel
        .into_iter()
        .chain(std::iter::once(PathBuf::from("/usr/share/soup-ime/rime")))
        .find(|p| p.join("default.yaml").exists())
}

const HELP: &str = "\
soup-ime-wayland — Wayland input-method-v2 输入法守护进程（Hyprland / sway 等）

用法: soup-ime-wayland [--config 文件] [--mock]
  --config  指定 soup-ime.toml（默认 ~/.config/soup-ime/soup-ime.toml）
  --mock    不加载 librime，用假引擎（调试用）
控制: echo status | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/soup-ime.sock
";

pub fn run(args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("soup-ime-wayland {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let mock = args.iter().any(|a| a == "--mock");
    let config = match args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
    {
        Some(p) => Config::load(Path::new(p))?,
        None => Config::load_default(),
    };
    let engine: Box<dyn Engine> = if mock {
        Box::new(MockEngine::new())
    } else {
        let options = RimeOptions::from_config(&config.rime);
        match shared_data_source() {
            Some(src) => match ime_core::install_shared_config(&src, &options.user_data_dir) {
                Ok(n) => eprintln!(
                    "installed {n} config file(s) from {} into {}",
                    src.display(),
                    options.user_data_dir.display()
                ),
                Err(e) => eprintln!("warning: install shared config: {e}"),
            },
            None => eprintln!("warning: soup-ime data not found (set SOUP_IME_DATA)"),
        }
        let t0 = std::time::Instant::now();
        let mut e = RimeEngine::open(options)?;
        if let Some(s) = &config.rime.schema {
            e.select_schema(s);
        }
        eprintln!("rime ready in {} ms", t0.elapsed().as_millis());
        Box::new(e)
    };

    let conn = Connection::connect_to_env()?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 4..=6, ())?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ())?;
    let seat: WlSeat = globals.bind(&qh, 1..=8, ())?;
    let im_mgr: ZwpInputMethodManagerV2 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "compositor does not support zwp_input_method_manager_v2")?;
    let vk_mgr: Option<ZwpVirtualKeyboardManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    if vk_mgr.is_none() {
        eprintln!(
            "warning: no zwp_virtual_keyboard_manager_v1; unhandled keys cannot be forwarded"
        );
    }
    let input_method = im_mgr.get_input_method(&seat, &qh, ());
    let vk = vk_mgr.map(|m| m.create_virtual_keyboard(&seat, &qh, ()));

    let mut event_loop: EventLoop<'static, App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| e.error.to_string())?;

    let control = control::bind()?;
    let ctl_fd = control.as_fd().try_clone_to_owned()?;
    event_loop
        .handle()
        .insert_source(
            Generic::new(ctl_fd, Interest::READ, Mode::Level),
            |_, _, app: &mut App| {
                loop {
                    match app.control.accept() {
                        Ok((stream, _)) => {
                            let _ = control::serve_one(stream, |cmd| app.control_command(cmd));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) => return Err(e),
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.error.to_string())?;

    let mut app = App {
        ime: ImeState::new(engine),
        renderer: Renderer::new(config.theme.clone()),
        conn: conn.clone(),
        qh,
        handle: event_loop.handle(),
        compositor,
        shm,
        input_method,
        vk,
        vk_has_keymap: false,
        grab: None,
        popup: None,
        popup_scale: 1,
        last_snapshot: None,
        focus_changed: false,
        pending_active: false,
        active: false,
        pending_sensitive: false,
        sensitive: false,
        done_serial: 0,
        xkb_mods: 0,
        xkb: None,
        layouts: SchemeLayouts::load(&config.layouts.chinese, &config.layouts.japanese),
        chord: AltShiftChord::default(),
        held: Keys::default(),
        swallowed: HashSet::new(),
        repeat_rate: 25,
        repeat_delay: 600,
        repeat_key: None,
        repeat_gen: 0,
        control,
        running: true,
        report_every: config.latency_report_every,
        keys: 0,
    };
    eprintln!(
        "soup-ime-wayland ready; control socket {}",
        control::socket_path().display()
    );
    while app.running {
        event_loop.dispatch(None, &mut app)?;
        conn.flush()?;
    }
    app.release_keys();
    let _ = std::fs::remove_file(control::socket_path());
    Ok(())
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpInputMethodV2, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_input_method_v2::Event;
        match event {
            Event::Activate => {
                app.pending_active = true;
                // activate 之后的状态从默认值开始，没收到 content_type 就是普通文本
                app.pending_sensitive = false;
            }
            Event::Deactivate => {
                app.pending_active = false;
                app.focus_changed = true;
            }
            Event::ContentType { hint, purpose } => {
                app.pending_sensitive = is_sensitive(u32::from(hint), u32::from(purpose));
            }
            Event::Done => {
                app.done_serial = app.done_serial.wrapping_add(1);
                app.apply_activation();
            }
            Event::Unavailable => {
                eprintln!("input method unavailable (another IME already bound to this seat?)");
                app.running = false;
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpInputMethodKeyboardGrabV2, ()> for App {
    fn event(
        app: &mut Self,
        grab: &ZwpInputMethodKeyboardGrabV2,
        event: zwp_input_method_keyboard_grab_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_input_method_keyboard_grab_v2::Event;
        if app.grab.as_ref() != Some(grab) {
            return;
        }
        match event {
            Event::Keymap { format, fd, size } => {
                // 合成器在还没有键盘时会发 no_keymap（size 0）：不能转给虚拟键盘（wlroots 会以 no memory 断开连接）
                let xkb_v1 = format == WEnum::Value(wl_keyboard::KeymapFormat::XkbV1) && size > 0;
                if let (Some(vk), true) = (&app.vk, xkb_v1) {
                    // 虚拟键盘用同一份 keymap，转发的按键在应用侧解释一致
                    vk.keymap(wl_keyboard::KeymapFormat::XkbV1.into(), fd.as_fd(), size);
                    app.vk_has_keymap = true;
                }
                if xkb_v1 {
                    match Xkb::from_fd(fd, size) {
                        Some(x) => app.xkb = Some(x),
                        None => {
                            eprintln!("warning: failed to compile keymap; using built-in US table")
                        }
                    }
                }
            }
            Event::Key {
                time, key, state, ..
            } => app.on_key(time, key, state),
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                app.xkb_mods = mods_depressed | mods_latched;
                if let Some(x) = &mut app.xkb {
                    x.update_mask(mods_depressed, mods_latched, mods_locked, group);
                }
                app.layouts
                    .update_mask(mods_depressed, mods_latched, mods_locked);
                if let (Some(vk), true) = (&app.vk, app.vk_has_keymap) {
                    vk.modifiers(mods_depressed, mods_latched, mods_locked, group);
                }
            }
            Event::RepeatInfo { rate, delay } => {
                app.repeat_rate = rate;
                app.repeat_delay = delay;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // wl_compositor v6：合成器告诉我们该用的整数缩放（Hyprland 的分数缩放会向上取整），候选窗按这个倍率画
        if let wl_surface::Event::PreferredBufferScale { factor } = event {
            if factor != app.popup_scale && factor > 0 {
                app.popup_scale = factor;
                app.redraw();
            }
        }
    }
}

impl Dispatch<WlBuffer, ()> for App {
    fn event(
        _: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            buffer.destroy();
        }
    }
}

delegate_noop!(App: WlCompositor);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: ignore WlSeat);
delegate_noop!(App: ZwpInputMethodManagerV2);
delegate_noop!(App: ignore ZwpInputPopupSurfaceV2);
delegate_noop!(App: ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: ZwpVirtualKeyboardV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_focus_loss() {
        let mut k = Keys::default();
        for code in [28, 42, 30] {
            assert!(k.edge(1, code, true));
            assert!(!k.edge(2, code, true));
            if code != 30 {
                assert!(k.send(code, true));
                assert!(!k.send(code, true));
            }
        }
        let mut out = vec![];
        for _ in 0..2 {
            k.release_all(|_, c| out.push(c));
        }
        out.sort();
        assert_eq!(out, [28, 42]);
        assert!(!k.edge(3, 28, false));
        assert!(!k.send(28, false));
        assert!(k.edge(4, 28, true));
        assert!(k.send(28, true));
        assert!(k.edge(5, 28, false));
        assert!(k.send(28, false));
    }
    #[test]
    fn repeat_policy() {
        for sym in [
            keysym::RETURN,
            0xff8d,
            keysym::SPACE,
            keysym::TAB,
            51,
            keysym::ESCAPE,
        ] {
            assert!(!repeatable(Some(sym), Modifiers::NONE));
        }
        assert!(repeatable(Some(keysym::BACKSPACE), Modifiers::NONE));
        assert!(!repeatable(Some(65), Modifiers::CONTROL));
    }
    #[test]
    fn sensitive_fields_bypass() {
        assert!(is_sensitive(0, PURPOSE_PASSWORD));
        assert!(is_sensitive(0, PURPOSE_PIN));
        assert!(is_sensitive(HINT_SENSITIVE_DATA, 0));
        assert!(is_sensitive(HINT_HIDDEN_TEXT | 0x1, 0));
        assert!(!is_sensitive(0x1 | 0x2, 0));
        assert!(!is_sensitive(0, 13)); // terminal
    }

    #[test]
    fn passthrough_only_when_layouts_differ() {
        let s = |x: &str| Some(x.to_string());
        // JIS 键盘、中文方案（US）：0 右边那颗系统给 '^'，方案给 '='，由我们上屏 '='
        assert_eq!(passthrough_text(s("="), s("^"), Modifiers::NONE), s("="));
        // 两边一样：交给应用（转发原始按键，保留应用自己的重复与快捷键）
        assert_eq!(passthrough_text(s("a"), s("a"), Modifiers::NONE), None);
        assert_eq!(passthrough_text(s("A"), s("A"), Modifiers::SHIFT), None);
        // 快捷键永远转发
        assert_eq!(passthrough_text(s("="), s("^"), Modifiers::CONTROL), None);
        assert_eq!(passthrough_text(s("="), s("^"), Modifiers::SUPER), None);
        // 不可打印：转发
        assert_eq!(passthrough_text(None, None, Modifiers::NONE), None);
        // 没有合成器 keymap：用方案布局上屏
        assert_eq!(passthrough_text(s("x"), None, Modifiers::NONE), s("x"));
    }
}
