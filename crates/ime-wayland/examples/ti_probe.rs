//! 端到端测试工具（不打包）：
//!   ti_probe listen            打开一个窗口，启用 text-input-v3，把收到的 preedit / commit / 转发按键逐行打印
//!   ti_probe type TOKENS...    用标准 xkb keymap（PROBE_LAYOUT，默认 us）的虚拟键盘按 evdev 键码打字
//! TOKENS：单个字母/数字；space minus equal bs esc tab enter grave；shift（单击）；altshift（Alt+Shift 和弦）；
//!         S-<键>（Shift+键）；sleep:<毫秒>
//! 只用于 headless 合成器里的自动化测试。

#[cfg(target_os = "linux")]
mod imp {
    use std::io::Write;
    use std::os::fd::AsFd;
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{
        wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_keyboard, wl_keyboard::WlKeyboard,
        wl_registry::WlRegistry, wl_seat::WlSeat, wl_shm, wl_shm::WlShm, wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    };
    use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
    use wayland_protocols::wp::text_input::zv3::client::{
        zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        zwp_text_input_v3::{self, ZwpTextInputV3},
    };
    use wayland_protocols::xdg::shell::client::{
        xdg_surface, xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel, xdg_wm_base,
        xdg_wm_base::XdgWmBase,
    };
    use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
        zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
        zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
    };
    use xkbcommon::xkb;

    struct S {
        ti: ZwpTextInputV3,
        purpose: u32,
        surface: WlSurface,
        shm: WlShm,
        qh: QueueHandle<S>,
        configured: bool,
    }

    fn out(line: String) {
        let mut o = std::io::stdout().lock();
        let _ = writeln!(o, "{line}");
        let _ = o.flush();
    }

    impl Dispatch<ZwpTextInputV3, ()> for S {
        fn event(
            s: &mut Self,
            ti: &ZwpTextInputV3,
            e: zwp_text_input_v3::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            use zwp_text_input_v3::{ContentHint, ContentPurpose, Event};
            match e {
                Event::Enter { .. } => {
                    ti.enable();
                    let purpose = if s.purpose == 8 {
                        ContentPurpose::Password
                    } else {
                        ContentPurpose::Normal
                    };
                    ti.set_content_type(ContentHint::empty(), purpose);
                    ti.set_cursor_rectangle(10, 10, 1, 20);
                    ti.commit();
                    out("enter".into());
                }
                Event::PreeditString { text, .. } => {
                    out(format!("preedit:{}", text.unwrap_or_default()))
                }
                Event::CommitString { text } => out(format!("commit:{}", text.unwrap_or_default())),
                Event::Done { .. } => out("done".into()),
                _ => {}
            }
        }
    }
    impl Dispatch<WlKeyboard, ()> for S {
        fn event(
            _: &mut Self,
            _: &WlKeyboard,
            e: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_keyboard::Event::Key { key, state, .. } = e {
                let st = matches!(state, WEnum::Value(wl_keyboard::KeyState::Pressed));
                out(format!("key:{key}:{}", if st { "down" } else { "up" }));
            }
        }
    }
    impl Dispatch<XdgWmBase, ()> for S {
        fn event(
            _: &mut Self,
            b: &XdgWmBase,
            e: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = e {
                b.pong(serial);
            }
        }
    }
    impl Dispatch<XdgSurface, ()> for S {
        fn event(
            s: &mut Self,
            xs: &XdgSurface,
            e: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = e {
                xs.ack_configure(serial);
                if !s.configured {
                    s.configured = true;
                    let (w, h) = (200, 100);
                    let f = tempfile::tempfile().unwrap();
                    f.set_len((w * h * 4) as u64).unwrap();
                    let pool = s.shm.create_pool(f.as_fd(), w * h * 4, &s.qh, ());
                    let buf =
                        pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &s.qh, ());
                    s.surface.attach(Some(&buf), 0, 0);
                }
                s.surface.commit();
            }
        }
    }
    impl Dispatch<WlRegistry, GlobalListContents> for S {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wayland_client::protocol::wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    delegate_noop!(S: ignore WlCompositor);
    delegate_noop!(S: ignore WlSurface);
    delegate_noop!(S: ignore WlShm);
    delegate_noop!(S: ignore WlShmPool);
    delegate_noop!(S: ignore WlBuffer);
    delegate_noop!(S: ignore WlSeat);
    delegate_noop!(S: ignore XdgToplevel);
    delegate_noop!(S: ignore ZwpTextInputManagerV3);
    delegate_noop!(S: ignore ZwpVirtualKeyboardManagerV1);
    delegate_noop!(S: ignore ZwpVirtualKeyboardV1);

    pub fn listen() {
        let conn = Connection::connect_to_env().expect("wayland");
        let (g, mut q) = registry_queue_init::<S>(&conn).unwrap();
        let qh = q.handle();
        let comp: WlCompositor = g.bind(&qh, 4..=4, ()).unwrap();
        let shm: WlShm = g.bind(&qh, 1..=1, ()).unwrap();
        let seat: WlSeat = g.bind(&qh, 1..=7, ()).unwrap();
        let wm: XdgWmBase = g.bind(&qh, 1..=2, ()).unwrap();
        let tim: ZwpTextInputManagerV3 = g.bind(&qh, 1..=1, ()).unwrap();
        let _kb = seat.get_keyboard(&qh, ());
        let surface = comp.create_surface(&qh, ());
        let xs = wm.get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_title("ti_probe".into());
        surface.commit();
        let ti = tim.get_text_input(&seat, &qh, ());
        let purpose = if std::env::var("PROBE_PURPOSE").as_deref() == Ok("password") {
            8
        } else {
            0
        };
        let mut s = S {
            ti,
            purpose,
            surface,
            shm,
            qh,
            configured: false,
        };
        out("ready".into());
        loop {
            q.blocking_dispatch(&mut s).unwrap();
        }
    }

    fn code(tok: &str) -> Option<u32> {
        const ROW_Q: &str = "qwertyuiop";
        const ROW_A: &str = "asdfghjkl";
        const ROW_Z: &str = "zxcvbnm";
        if tok.len() == 1 {
            let c = tok.chars().next()?;
            if let Some(i) = ROW_Q.find(c) {
                return Some(16 + i as u32);
            }
            if let Some(i) = ROW_A.find(c) {
                return Some(30 + i as u32);
            }
            if let Some(i) = ROW_Z.find(c) {
                return Some(44 + i as u32);
            }
            if let Some(d) = c.to_digit(10) {
                return Some(if d == 0 { 11 } else { 1 + d });
            }
            if c == '\'' {
                return Some(40);
            }
            if c == ',' {
                return Some(51);
            }
            if c == '.' {
                return Some(52);
            }
        }
        Some(match tok {
            "space" => 57,
            "minus" => 12,
            "equal" => 13,
            "bs" => 14,
            "tab" => 15,
            "esc" => 1,
            "enter" => 28,
            "grave" => 41,
            "lbracket" => 26,
            _ => return None,
        })
    }

    pub fn type_tokens(tokens: &[String]) {
        let conn = Connection::connect_to_env().expect("wayland");
        let (g, mut q) = registry_queue_init::<S>(&conn).unwrap();
        let qh: QueueHandle<S> = q.handle();
        let seat: WlSeat = g.bind(&qh, 1..=7, ()).unwrap();
        let mgr: ZwpVirtualKeyboardManagerV1 = g.bind(&qh, 1..=1, ()).unwrap();
        let vk = mgr.create_virtual_keyboard(&seat, &qh, ());
        let layout = std::env::var("PROBE_LAYOUT").unwrap_or_else(|_| "us".into());
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let km = xkb::Keymap::new_from_names(
            &ctx,
            "evdev",
            "pc105",
            &layout,
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .expect("keymap");
        let text = km.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        let f = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut &f, text.as_bytes()).unwrap();
        std::io::Write::write_all(&mut &f, b"\0").unwrap();
        vk.keymap(1, f.as_fd(), text.len() as u32 + 1);
        conn.flush().unwrap();
        let mut t = 1000u32;
        let pause = |ms: u64| std::thread::sleep(std::time::Duration::from_millis(ms));
        let mut key = |code: u32, down: bool, mods: u32| {
            t += 10;
            if down && mods != 0 {
                vk.modifiers(mods, 0, 0, 0);
            }
            vk.key(t, code, down as u32);
            if !down && mods != 0 {
                vk.modifiers(0, 0, 0, 0);
            }
            conn.flush().unwrap();
        };
        // 让 keymap 先生效
        let _ = &mut q;
        conn.roundtrip().ok();
        pause(100);
        for tok in tokens {
            if let Some(ms) = tok.strip_prefix("sleep:") {
                pause(ms.parse().unwrap_or(100));
                continue;
            }
            if let Some(rest) = tok.strip_prefix("hold:") {
                // hold:<键>:<毫秒>
                let (name, ms) = rest.split_once(':').unwrap_or((rest, "1000"));
                if let Some(c) = code(name) {
                    key(c, true, 0);
                    pause(ms.parse().unwrap_or(1000));
                    key(c, false, 0);
                }
                pause(40);
                continue;
            }
            match tok.as_str() {
                "caps-on" => vk.modifiers(0, 0, 2, 0),
                "caps-off" => vk.modifiers(0, 0, 0, 0),
                "shift" => {
                    key(42, true, 0);
                    vk.modifiers(1, 0, 0, 0);
                    pause(20);
                    vk.modifiers(0, 0, 0, 0);
                    key(42, false, 0);
                }
                "altshift" => {
                    key(56, true, 0);
                    vk.modifiers(8, 0, 0, 0);
                    pause(20);
                    key(42, true, 0);
                    vk.modifiers(9, 0, 0, 0);
                    pause(20);
                    key(42, false, 0);
                    vk.modifiers(8, 0, 0, 0);
                    pause(20);
                    key(56, false, 0);
                    vk.modifiers(0, 0, 0, 0);
                }
                _ => {
                    let (shift, name) = match tok.strip_prefix("S-") {
                        Some(n) => (true, n),
                        None => (false, tok.as_str()),
                    };
                    let Some(c) = code(name) else {
                        eprintln!("unknown token {tok}");
                        continue;
                    };
                    if shift {
                        key(42, true, 0);
                        vk.modifiers(1, 0, 0, 0);
                    }
                    key(c, true, 0);
                    pause(15);
                    key(c, false, 0);
                    if shift {
                        vk.modifiers(0, 0, 0, 0);
                        key(42, false, 0);
                    }
                }
            }
            pause(40);
        }
        conn.flush().unwrap();
        pause(200);
    }
}

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("listen") => imp::listen(),
        Some("type") => imp::type_tokens(&args[1..]),
        _ => eprintln!("usage: ti_probe listen | type TOKENS..."),
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
