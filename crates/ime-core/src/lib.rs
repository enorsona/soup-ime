//! soup-ime 共享内核。
//!
//! 所有平台壳（Wayland / IMK / TSF / iOS 键盘扩展）只负责收按键、提交文字、贴位图；
//! 按键语义、方案切换、候选状态和延迟统计都在这里实现一次。

pub mod complete;
pub mod config;
pub mod engine;
mod english;
pub mod initials;
pub mod key;
pub mod latency;
pub mod rime;
pub mod state;
pub mod symbols;
pub mod t9;

pub use config::{Config, Layouts, Rgba, Theme};
pub use engine::{Candidate, Engine, EngineStatus, Menu, MockEngine, Preedit, Snapshot};
pub use key::{keysym, KeyEvent, Modifiers};
pub use latency::{KeyTrace, LatencyRecorder, Stage};
pub use rime::{
    install_repo_config, install_shared_config, install_yaml_dir, repo_vendor_library, RimeEngine,
    RimeError, RimeOptions, RimeRuntime,
};
pub use state::{ImeState, Update};
