//! 平台无关的状态机外壳：调用引擎、算出与上一帧的差异，让各平台壳只在内容变化时重绘。

use crate::engine::{Engine, Snapshot};
use crate::key::KeyEvent;
use crate::latency::{KeyTrace, LatencyRecorder, Stage};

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
    pub latency: LatencyRecorder,
}

impl<E: Engine> ImeState<E> {
    pub fn new(engine: E) -> Self {
        Self {
            engine,
            last: Snapshot::default(),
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
        let snapshot = self.engine.process_key(key);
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

    /// 失焦/切换应用时调用。返回是否需要清空预编辑与候选窗。
    pub fn reset(&mut self) -> bool {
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
