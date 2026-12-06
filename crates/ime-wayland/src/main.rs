//! soup-ime 的 Linux 前端。只在 Linux 上编译真实实现，其余平台给出提示，保证整个 workspace 在 macOS 上能构建。

#[cfg(target_os = "linux")]
mod chord;
#[cfg(target_os = "linux")]
mod control;
#[cfg(target_os = "linux")]
mod keymap;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod xkb;

#[cfg(target_os = "linux")]
fn main() {
    if let Err(e) = linux::run(std::env::args().skip(1).collect()) {
        eprintln!("soup-ime-wayland: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("soup-ime-wayland only runs on Linux (Wayland, input-method-v2).");
    std::process::exit(1);
}
