//! input-method-v2 守护进程。
//!
//! 设计要点（和 fcitx5/ibus 的区别）：
//! - **一个进程、一个 calloop 事件循环**。按键 → librime → 预编辑/候选 → 画候选窗，在同一个回调里同步完成，
//!   中间不跨线程、不走 D-Bus、不经过面板进程。
//! - 候选窗画在 `zwp_input_popup_surface_v2` 上，由合成器按光标位置摆放，不需要自己算坐标。
//! - 只在内容变化时 attach/damage/commit，不等 frame callback，不挡下一次按键。
//! - 未被消费的按键经 `zwp_virtual_keyboard_v1` 原样转发给应用。
//! - 控制面（状态/切方案/延迟）走 Unix socket，不在热路径上。

use crate::{control, keymap, xkb::Xkb};
use calloop::generic::Generic;
use calloop::{EventLoop, Interest, Mode, PostAction};
use calloop_wayland_source::WaylandSource;
use ime_core::{
    Config, Engine, ImeState, KeyEvent, MockEngine, Modifiers, RimeEngine, RimeOptions, Stage,
    Update,
};
use ime_render::{to_bgra, CandidateView, Renderer};
use std::collections::HashSet;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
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

struct App {
    ime: ImeState<Box<dyn Engine>>,
    renderer: Renderer,
    conn: Connection,
    qh: QueueHandle<App>,
    compositor: WlCompositor,
    shm: WlShm,
    input_method: ZwpInputMethodV2,
    vk: Option<ZwpVirtualKeyboardV1>,
    vk_has_keymap: bool,
    grab: Option<ZwpInputMethodKeyboardGrabV2>,
    popup: Option<(WlSurface, ZwpInputPopupSurfaceV2)>,
    pending_active: bool,
    active: bool,
    done_serial: u32,
    xkb_mods: u32,
    xkb: Option<Xkb>,
    forwarded: HashSet<u32>,
    control: UnixListener,
    running: bool,
    report_every: u32,
    keys: u32,
}

impl App {
    fn apply_activation(&mut self) {
        if self.pending_active == self.active {
            return;
        }
        self.active = self.pending_active;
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
        } else {
            if let Some(g) = self.grab.take() {
                g.release();
            }
            self.forwarded.clear();
            if self.ime.reset() {
                self.hide_popup();
            }
        }
    }

    fn on_key(&mut self, time: u32, key: u32, state: WEnum<wl_keyboard::KeyState>) {
        let pressed = matches!(state, WEnum::Value(wl_keyboard::KeyState::Pressed));
        // xkbcommon：按当前 keymap 与修饰键状态得到 keysym（含 Shift 后的字符、非 US 布局）
        let (sym, mut mods) = match &self.xkb {
            Some(x) => (Some(x.keysym(key)).filter(|&s| s != 0), x.rime_modifiers()),
            None => (
                keymap::keysym(key, self.xkb_mods & 1 != 0),
                keymap::modifiers(self.xkb_mods),
            ),
        };
        if !pressed {
            mods = mods | Modifiers::RELEASE;
        }
        let handled = match sym {
            // 按下时已转发给应用的键，松开也转发，不再喂给引擎
            Some(sym) if !self.forwarded.contains(&key) => self.feed(KeyEvent::with(sym, mods)),
            _ => false,
        };
        if !handled {
            self.forward(time, key, pressed);
        }
    }

    fn forward(&mut self, time: u32, key: u32, pressed: bool) {
        if pressed {
            self.forwarded.insert(key);
        } else if !self.forwarded.remove(&key) {
            return;
        }
        if let (Some(vk), true) = (&self.vk, self.vk_has_keymap) {
            vk.key(time, key, pressed as u32);
            let _ = self.conn.flush();
        }
    }

    /// 热路径。
    fn feed(&mut self, key: KeyEvent) -> bool {
        let (u, mut trace) = self.ime.on_key(key);
        if !u.handled {
            return false;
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
        true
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
        let Some(surface) = self.popup.as_ref().map(|(s, _)| s.clone()) else {
            return;
        };
        // 预编辑已在应用内联显示，候选窗里不再重复
        let mut view = CandidateView::from_snapshot(&u.snapshot);
        view.preedit = None;
        // TODO: 按 wl_output / fractional-scale 取缩放
        match self.renderer.render(&view, 1.0) {
            Some(pm) => {
                if let Err(e) = self.attach(&surface, &pm) {
                    eprintln!("popup draw failed: {e}");
                }
            }
            None => self.hide_popup(),
        }
    }

    fn attach(&self, surface: &WlSurface, pm: &ime_render::Pixmap) -> std::io::Result<()> {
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
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
        Ok(())
    }

    fn hide_popup(&self) {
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
                    "ok".into()
                } else {
                    "error: unknown schema".into()
                }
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

pub fn run(args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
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
        let mut e = RimeEngine::open(RimeOptions::from_config(&config.rime))?;
        if let Some(s) = &config.rime.schema {
            e.select_schema(s);
        }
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

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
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
        compositor,
        shm,
        input_method,
        vk,
        vk_has_keymap: false,
        grab: None,
        popup: None,
        pending_active: false,
        active: false,
        done_serial: 0,
        xkb_mods: 0,
        xkb: None,
        forwarded: HashSet::new(),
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
            Event::Activate => app.pending_active = true,
            Event::Deactivate => app.pending_active = false,
            Event::Done => {
                app.done_serial = app.done_serial.wrapping_add(1);
                app.apply_activation();
            }
            Event::Unavailable => {
                eprintln!("input method unavailable (another IME already bound to this seat?)");
                app.running = false;
            }
            // TODO: surrounding_text / content_type（密码框应自动切英文）
            _ => {}
        }
    }
}

impl Dispatch<ZwpInputMethodKeyboardGrabV2, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpInputMethodKeyboardGrabV2,
        event: zwp_input_method_keyboard_grab_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_input_method_keyboard_grab_v2::Event;
        match event {
            Event::Keymap { format, fd, size } => {
                if let (Some(vk), WEnum::Value(f)) = (&app.vk, format) {
                    // 虚拟键盘用同一份 keymap，转发的按键在应用侧解释一致
                    vk.keymap(u32::from(f), fd.as_fd(), size);
                    app.vk_has_keymap = true;
                }
                if format == WEnum::Value(wl_keyboard::KeymapFormat::XkbV1) {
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
                if let Some(vk) = &app.vk {
                    vk.modifiers(mods_depressed, mods_latched, mods_locked, group);
                }
            }
            // TODO: 按 repeat_info 用 calloop Timer 自己生成重复按键
            Event::RepeatInfo { .. } => {}
            _ => {}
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
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ZwpInputMethodManagerV2);
delegate_noop!(App: ignore ZwpInputPopupSurfaceV2);
delegate_noop!(App: ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: ZwpVirtualKeyboardV1);
