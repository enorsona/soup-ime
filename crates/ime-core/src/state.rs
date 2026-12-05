//! 平台无关的状态机外壳：调用引擎、算出与上一帧的差异，让各平台壳只在内容变化时重绘。

use crate::engine::{Candidate, Engine, Snapshot};
use crate::key::{KeyEvent, Modifiers};
use crate::latency::{KeyTrace, LatencyRecorder, Stage};
use crate::symbols::{self, SymbolMode, SYMBOL_SLOT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub handled: bool,
    pub commit: Option<String>,
    pub preedit_changed: bool,
    pub menu_changed: bool,
    pub snapshot: Snapshot,
}

impl Update {
    /// 候选窗是否应当显示。
    pub fn show_candidates(&self) -> bool {
        !self.snapshot.menu.is_empty()
    }
}

pub struct ImeState<E: Engine> {
    engine: E,
    last: Snapshot,
    /// 当前候选里插入的指名符号：(显示位置, 符号)。见 [`crate::symbols`]。
    symbol: Option<(usize, &'static str)>,
    pub latency: LatencyRecorder,
}

/// 选词数字键 → 显示位置（0 起）。主键盘 1–9、0 与小键盘。
fn digit_index(key: &KeyEvent) -> Option<usize> {
    if key.is_release() || key.modifiers.0 & !(Modifiers::LOCK.0) != 0 {
        return None;
    }
    let d = match key.keysym {
        k @ 0x30..=0x39 => k - 0x30,
        k @ 0xffb0..=0xffb9 => k - 0xffb0,
        _ => return None,
    };
    Some(if d == 0 { 9 } else { d as usize - 1 })
}

fn digit_key(index: usize, like: &KeyEvent) -> KeyEvent {
    let d = ((index + 1) % 10) as u32;
    let base = if like.keysym >= 0xffb0 { 0xffb0 } else { 0x30 };
    KeyEvent {
        keysym: base + d,
        modifiers: like.modifiers,
    }
}

impl<E: Engine> ImeState<E> {
    pub fn new(engine: E) -> Self {
        Self {
            engine,
            last: Snapshot::default(),
            symbol: None,
            latency: LatencyRecorder::new(4096),
        }
    }

    pub fn engine(&self) -> &E {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut E {
        &mut self.engine
    }

    pub fn current(&self) -> &Snapshot {
        &self.last
    }

    /// 热路径：同步调用引擎并返回差异。返回的 [`KeyTrace`] 已打上 `Received` 与 `Engine` 两个点，
    /// 平台壳在发出预编辑、贴出候选后继续打点，最后交给 [`LatencyRecorder::record`]。
    pub fn on_key(&mut self, key: KeyEvent) -> (Update, KeyTrace) {
        let mut trace = KeyTrace::begin();
        let mut key = key;
        let mut snapshot = None;
        if let (Some((slot, sym)), Some(i)) = (self.symbol, digit_index(&key)) {
            if i == slot {
                // 选中插入的符号：直接上屏，清掉 Rime 的输入
                self.engine.reset();
                snapshot = Some(Snapshot {
                    handled: true,
                    commit: Some(sym.to_string()),
                    status: self.engine.status(),
                    ..Default::default()
                });
            } else if i > slot && i - 1 < self.last.menu.candidates.len() {
                // 符号后面的候选在 Rime 里的序号要减一
                key = digit_key(i - 1, &key);
            }
        }
        let mut snapshot = snapshot.unwrap_or_else(|| self.engine.process_key(key));
        self.symbol = Self::insert_symbol(&mut snapshot);
        trace.mark(Stage::Engine);
        let update = Update {
            handled: snapshot.handled,
            commit: snapshot.commit.clone(),
            preedit_changed: snapshot.preedit != self.last.preedit,
            menu_changed: snapshot.menu != self.last.menu,
            snapshot: snapshot.clone(),
        };
        self.last = snapshot;
        (update, trace)
    }

    /// 首页、尚未选词、输入串正好拼出一个符号名时，把符号插到第 5 位（候选不足 5 个时放最后）。
    /// 返回插入位置与符号；之后的候选标签顺延（第一页会多显示一个候选）。
    fn insert_symbol(snap: &mut Snapshot) -> Option<(usize, &'static str)> {
        let mode = match snap.status.schema_id.as_str() {
            "soup_pinyin" => SymbolMode::Pinyin,
            "soup_japanese" => SymbolMode::Japanese,
            _ => return None,
        };
        if snap.status.ascii_mode || snap.menu.candidates.is_empty() || snap.menu.page_no != 0 {
            return None;
        }
        let sym = symbols::lookup(mode, &snap.preedit.as_ref()?.text)?;
        let menu = &mut snap.menu;
        if menu.candidates.iter().any(|c| c.text == sym) {
            return None; // 已经在候选里（例如词典本身就有）
        }
        let slot = SYMBOL_SLOT.min(menu.candidates.len());
        menu.candidates.insert(slot, Candidate::new(sym));
        if menu.highlighted >= slot {
            menu.highlighted += 1;
        }
        menu.labels = (1..=menu.candidates.len())
            .map(|i| (i % 10).to_string())
            .collect();
        Some((slot, sym))
    }

    /// 失焦/切换应用时调用。返回是否需要清空预编辑与候选窗。
    pub fn reset(&mut self) -> bool {
        self.symbol = None;
        self.engine.reset();
        let dirty = self.last.preedit.is_some() || !self.last.menu.is_empty();
        self.last = Snapshot::default();
        dirty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MockEngine;
    use crate::key::keysym;

    fn typ(s: &mut ImeState<MockEngine>, text: &str) -> Update {
        let mut last = None;
        for c in text.chars() {
            let (u, t) = s.on_key(KeyEvent::from_char(c).unwrap());
            s.latency.record(t);
            last = Some(u);
        }
        last.unwrap()
    }

    #[test]
    fn type_and_commit_with_space() {
        let mut s = ImeState::new(MockEngine::new());
        let u = typ(&mut s, "nihao");
        assert!(u.handled && u.preedit_changed && u.menu_changed);
        assert_eq!(u.snapshot.menu.candidates[0].text, "你好");
        let (u, _) = s.on_key(KeyEvent::press(keysym::SPACE));
        assert_eq!(u.commit.as_deref(), Some("你好"));
        assert!(u.snapshot.preedit.is_none());
        assert!(!u.show_candidates());
        assert_eq!(s.latency.count(), 5);
    }

    #[test]
    fn select_by_number_and_unchanged_detection() {
        let mut s = ImeState::new(MockEngine::new());
        typ(&mut s, "zhong");
        let (u, _) = s.on_key(KeyEvent::from_char('2').unwrap());
        assert_eq!(u.commit.as_deref(), Some("种"));
        // 未处理的键不应触发重绘
        let (u, _) = s.on_key(KeyEvent::from_char('2').unwrap());
        assert!(!u.handled && !u.preedit_changed && !u.menu_changed);
    }

    #[test]
    fn reset_clears() {
        let mut s = ImeState::new(MockEngine::new());
        typ(&mut s, "ce");
        assert!(s.reset());
        assert!(!s.reset());
    }
}
