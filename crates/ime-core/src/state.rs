//! 平台无关的状态机外壳：调用引擎、算出与上一帧的差异，让各平台壳只在内容变化时重绘。
//! 在 Rime 候选之上再做一层：单字母置顶、末音节补全、指名符号、过滤单字母英文候选。

use crate::complete::{self, PhraseIndex};
use crate::engine::{Candidate, Engine, Snapshot};
use crate::initials;
use crate::key::{keysym, KeyEvent, Modifiers};
use crate::latency::{KeyTrace, LatencyRecorder, Stage};
use crate::rime::RimeRuntime;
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

/// 显示出来的候选如何上屏：走 Rime 当前页的第 n 个，或直接提交（补全词 / 符号 / 表里有但菜单里没有的置顶字）。
#[derive(Clone, Debug)]
enum Action {
    Rime(usize),
    Commit(String),
}

pub struct ImeState<E: Engine> {
    engine: E,
    phrases: Option<&'static PhraseIndex>,
    english: String,
    last: Snapshot,
    /// 当前页显示候选与 Rime 候选的对应。None 表示未改过菜单，按键原样交给引擎。
    actions: Option<Vec<Action>>,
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

fn is_select_space(key: &KeyEvent) -> bool {
    !key.is_release() && key.keysym == keysym::SPACE && key.modifiers.0 & !(Modifiers::LOCK.0) == 0
}

impl<E: Engine> ImeState<E> {
    pub fn new(engine: E) -> Self {
        // 词典索引按路径复用，随引擎初始化完成，避免在按键回调中读词典或等待建索引。
        let phrases = user_dir()
            .filter(|_| engine.schemas().iter().any(|(id, _)| id == "soup_pinyin"))
            .and_then(|dir| complete::index(&dir.join("soup_pinyin.dict.yaml")));
        Self {
            engine,
            phrases,
            english: String::new(),
            last: Snapshot::default(),
            actions: None,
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
        let snapshot = if let Some(snap) = self.english_key(key) {
            self.actions = None;
            snap
        } else if self.actions.is_some()
            && digit_index(&key)
                .is_some_and(|i| !self.last.menu.labels.contains(&((i + 1) % 10).to_string()))
        {
            // A skipped numeric label must not re-decorate the already reordered menu.
            Snapshot {
                handled: true,
                commit: None,
                ..self.last.clone()
            }
        } else {
            let snapshot = if let Some(snap) = self.select_displayed(&key) {
                snap
            } else {
                self.engine.process_key(key)
            };
            self.decorate(snapshot, &key)
        };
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

    fn english_key(&mut self, key: KeyEvent) -> Option<Snapshot> {
        let ch = char::from_u32(key.keysym);
        let plain =
            key.modifiers.0 & !(Modifiers::SHIFT.0 | Modifiers::LOCK.0 | Modifiers::RELEASE.0) == 0;
        if self.english.is_empty() {
            if key.is_release()
                || !plain
                || !ch.is_some_and(|c| c.is_ascii_uppercase())
                || self.last.preedit.is_some()
            {
                return None;
            }
            let st = self.engine.status();
            if !matches!(st.schema_id.as_str(), "soup_pinyin" | "soup_japanese")
                || (st.ascii_mode && !key.modifiers.contains(Modifiers::LOCK))
            {
                return None;
            }
        }
        let mut snap = self.last.clone();
        snap.handled = true;
        snap.commit = None;
        if key.is_release() || matches!(key.keysym, keysym::SHIFT_L | keysym::SHIFT_R) {
            return Some(snap);
        }
        if !plain
            || matches!(
                key.keysym,
                keysym::CAPS_LOCK
                    | keysym::ALT_L
                    | keysym::ALT_R
                    | keysym::CONTROL_L
                    | keysym::CONTROL_R
                    | keysym::SUPER_L
            )
        {
            // Preserve unfinished text when a shortcut starts.
            let text = std::mem::take(&mut self.english);
            let mut result = self.engine.process_key(key);
            result.commit = Some(text + result.commit.as_deref().unwrap_or(""));
            return Some(result);
        }
        let mut commit = None;
        let digit = digit_index(&key);
        let selection = digit.or_else(|| is_select_space(&key).then_some(snap.menu.highlighted));
        if let Some(c) = ch.filter(|c| c.is_ascii_alphabetic() || *c == '\'') {
            self.english.push(c);
        } else if key.keysym == keysym::BACKSPACE {
            self.english.pop();
        } else if key.keysym == keysym::ESCAPE {
            self.english.clear();
        } else if matches!(
            key.keysym,
            keysym::UP | keysym::DOWN | keysym::LEFT | keysym::RIGHT
        ) {
            let n = snap.menu.candidates.len();
            if n == 0 {
                return Some(snap);
            }
            let delta = if matches!(key.keysym, keysym::UP | keysym::LEFT) {
                n - 1
            } else {
                1
            };
            snap.menu.highlighted = (snap.menu.highlighted + delta) % n;
            return Some(snap);
        } else if let Some(c) = selection.and_then(|i| snap.menu.candidates.get(i)) {
            commit = Some(c.text.clone());
            self.english.clear();
        } else if let Some(i) = digit {
            // 没有对应候选时按原数字继续组字，主键盘和小键盘的 0 都对应下标 9。
            self.english.push((b'0' + ((i + 1) % 10) as u8) as char);
        } else if is_select_space(&key) || matches!(key.keysym, keysym::RETURN | 0xff8d) {
            commit = Some(std::mem::take(&mut self.english));
        } else if let Some(c) = ch.filter(|c| c.is_ascii_graphic()) {
            self.english.push(c);
            commit = Some(std::mem::take(&mut self.english));
        } else {
            return Some(Snapshot {
                commit: Some(std::mem::take(&mut self.english)),
                status: self.engine.status(),
                ..Default::default()
            });
        }
        let mut result = crate::english::menu(&self.english, self.engine.status());
        result.commit = commit;
        Some(result)
    }

    /// 数字 / 空格选的是**显示**候选；必要时改送给 Rime 或直接上屏。
    fn select_displayed(&mut self, key: &KeyEvent) -> Option<Snapshot> {
        let actions = self.actions.as_ref()?;
        let i = if let Some(i) = digit_index(key) {
            let label = ((i + 1) % 10).to_string();
            self.last.menu.labels.iter().position(|l| *l == label)?
        } else if is_select_space(key) {
            self.last.menu.highlighted
        } else {
            return None;
        };
        match actions.get(i)? {
            Action::Commit(s) => {
                let text = s.clone();
                self.engine.reset();
                Some(Snapshot {
                    handled: true,
                    commit: Some(text),
                    status: self.engine.status(),
                    ..Default::default()
                })
            }
            Action::Rime(j) => Some(self.engine.process_key(digit_key(*j, key))),
        }
    }

    fn decorate(&mut self, mut snap: Snapshot, key: &KeyEvent) -> Snapshot {
        self.actions = None;
        if snap.status.ascii_mode || snap.menu.page_no != 0 {
            return snap;
        }
        let Some(pre) = snap.preedit.as_ref().map(|p| p.text.clone()) else {
            return snap;
        };
        if pre.is_empty() || snap.menu.candidates.is_empty() {
            return snap;
        }

        let mut actions: Vec<Action> = (0..snap.menu.candidates.len()).map(Action::Rime).collect();
        let mut changed = false;
        let single = complete::is_single_letter(&pre);
        let pinyin = snap.status.schema_id == "soup_pinyin";
        let japanese = snap.status.schema_id == "soup_japanese";

        if single && (pinyin || japanese) {
            changed |= strip_english(&mut snap, &mut actions);
        }
        if single && pinyin {
            changed |= pin_initial(&mut snap, &mut actions, &pre);
        }
        if !single && pinyin {
            if let Some(idx) = self.phrases {
                changed |= insert_completions(&mut snap, &mut actions, idx, &pre);
            }
        }
        if !single && (pinyin || japanese) {
            changed |= rank_english(&mut snap, &mut actions);
            let schema = snap.status.schema_id.clone();
            changed |= insert_symbol(&mut snap, &mut actions, &schema, &pre);
        }

        if !changed {
            return snap;
        }
        // 刚打了字母：高亮留在首选。方向键：跟着 Rime 原来的那一项走。
        if key.is_release() && self.last.menu.candidates == snap.menu.candidates {
            snap.menu.highlighted = self.last.menu.highlighted;
        } else if is_letter_key(key) || key.keysym == keysym::BACKSPACE {
            snap.menu.highlighted = 0;
        } else if let Some(h) = actions
            .iter()
            .position(|a| matches!(a, Action::Rime(j) if *j == snap.menu.highlighted))
        {
            snap.menu.highlighted = h;
        } else {
            snap.menu.highlighted = snap.menu.highlighted.min(actions.len().saturating_sub(1));
        }
        relabel(&mut snap, actions.len());
        if let Some(i) = snap
            .menu
            .candidates
            .iter()
            .position(|c| complete::is_english_word(&c.text))
        {
            if i < 2 {
                for (j, l) in snap.menu.labels[i..].iter_mut().enumerate() {
                    *l = ((j + 3) % 10).to_string();
                }
            }
        }
        self.actions = Some(actions);
        snap
    }

    /// 失焦/切换应用时调用。返回是否需要清空预编辑与候选窗。
    pub fn reset(&mut self) -> bool {
        self.english.clear();
        self.actions = None;
        self.engine.reset();
        let dirty = self.last.preedit.is_some() || !self.last.menu.is_empty();
        self.last = Snapshot {
            status: self.engine.status(),
            ..Default::default()
        };
        dirty
    }
}

fn is_letter_key(key: &KeyEvent) -> bool {
    !key.is_release()
        && key.modifiers.0 & !(Modifiers::LOCK.0 | Modifiers::SHIFT.0) == 0
        && ((key.keysym >= u32::from(b'a') && key.keysym <= u32::from(b'z'))
            || (key.keysym >= u32::from(b'A') && key.keysym <= u32::from(b'Z'))
            || key.keysym == u32::from(b'\''))
}

fn user_dir() -> Option<std::path::PathBuf> {
    RimeRuntime::current().map(|rt| rt.options().user_data_dir.clone())
}

fn initials_table() -> std::collections::HashMap<char, String> {
    user_dir().map(|d| initials::table(&d)).unwrap_or_default()
}

// Keep the action permutation identical to the displayed order.
fn rank_english(snap: &mut Snapshot, actions: &mut [Action]) -> bool {
    let candidates = &mut snap.menu.candidates;
    let mut native = 0;
    for i in 0..candidates.len() {
        if !complete::is_english_word(&candidates[i].text) {
            candidates[native..=i].rotate_right(1);
            actions[native..=i].rotate_right(1);
            native += 1;
        }
    }
    if native == candidates.len() {
        return false;
    }
    if native > 2 {
        candidates[2..=native].rotate_right(1);
        actions[2..=native].rotate_right(1);
    }
    true
}

fn strip_english(snap: &mut Snapshot, actions: &mut Vec<Action>) -> bool {
    let n0 = actions.len();
    let mut i = 0;
    while i < snap.menu.candidates.len() {
        if complete::is_english_word(&snap.menu.candidates[i].text) {
            snap.menu.candidates.remove(i);
            actions.remove(i);
        } else {
            i += 1;
        }
    }
    actions.len() != n0
}

fn pin_initial(snap: &mut Snapshot, actions: &mut Vec<Action>, preedit: &str) -> bool {
    let Some(letter) = preedit.chars().find(|c| c.is_ascii_lowercase()) else {
        return false;
    };
    let Some(pin) = initials_table().get(&letter).cloned() else {
        return false;
    };
    if snap.menu.candidates.first().is_some_and(|c| c.text == pin) {
        return false;
    }
    if let Some(i) = snap.menu.candidates.iter().position(|c| c.text == pin) {
        let c = snap.menu.candidates.remove(i);
        let a = actions.remove(i);
        snap.menu.candidates.insert(0, c);
        actions.insert(0, a);
        return true;
    }
    snap.menu.candidates.insert(0, Candidate::new(pin.clone()));
    actions.insert(0, Action::Commit(pin));
    cap_menu(snap, actions);
    true
}

fn insert_completions(
    snap: &mut Snapshot,
    actions: &mut Vec<Action>,
    index: &PhraseIndex,
    preedit: &str,
) -> bool {
    let found = complete::last_syllable_completions(index, preedit, 3);
    if found.phrases.is_empty() {
        return false;
    }
    let mut inserted = 0;
    let start = if found.take_first {
        0
    } else {
        1.min(snap.menu.candidates.len())
    };
    for (k, p) in found.phrases.into_iter().enumerate() {
        let k = start + k;
        if snap.menu.candidates.iter().any(|c| c.text == p.text) {
            // 已经在列表里就移到前面（按补全顺序）
            if let Some(i) = snap.menu.candidates.iter().position(|c| c.text == p.text) {
                if i != k {
                    let c = snap.menu.candidates.remove(i);
                    let a = actions.remove(i);
                    let at = k.min(snap.menu.candidates.len());
                    snap.menu.candidates.insert(at, c);
                    actions.insert(at, a);
                    inserted += 1;
                }
            }
            continue;
        }
        let at = k.min(snap.menu.candidates.len());
        snap.menu
            .candidates
            .insert(at, Candidate::new(p.text.clone()));
        actions.insert(at, Action::Commit(p.text));
        inserted += 1;
    }
    if inserted > 0 {
        cap_menu(snap, actions);
        true
    } else {
        false
    }
}

fn insert_symbol(
    snap: &mut Snapshot,
    actions: &mut Vec<Action>,
    schema_id: &str,
    preedit: &str,
) -> bool {
    let mode = match schema_id {
        "soup_pinyin" => SymbolMode::Pinyin,
        "soup_japanese" => SymbolMode::Japanese,
        _ => return false,
    };
    if snap.menu.candidates.is_empty() {
        return false;
    }
    let Some(sym) = symbols::lookup(mode, preedit) else {
        return false;
    };
    if snap.menu.candidates.iter().any(|c| c.text == sym) {
        return false;
    }
    let slot = SYMBOL_SLOT.min(snap.menu.candidates.len());
    snap.menu.candidates.insert(slot, Candidate::new(sym));
    actions.insert(slot, Action::Commit(sym.to_string()));
    cap_menu(snap, actions);
    true
}

/// 第一页最多 9 个（数字键 1–9）。多出来的丢掉（还在 Rime 的下一页）。
fn cap_menu(snap: &mut Snapshot, actions: &mut Vec<Action>) {
    const MAX: usize = 9;
    if snap.menu.candidates.len() > MAX {
        snap.menu.candidates.truncate(MAX);
        actions.truncate(MAX);
    }
}

fn relabel(snap: &mut Snapshot, n: usize) {
    snap.menu.labels = (1..=n).map(|i| (i % 10).to_string()).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MockEngine;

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
    fn sparse_english_label_preserves_actions() {
        let mut s = ImeState::new(MockEngine::new());
        let mut snap = Snapshot::default();
        snap.status.schema_id = "soup_japanese".into();
        snap.preedit = Some(crate::Preedit {
            text: "hello".into(),
            ..Default::default()
        });
        snap.menu.candidates = vec![Candidate::new("hello"), Candidate::new("へ")];
        s.last = s.decorate(snap, &KeyEvent::press(111));
        assert_eq!(s.last.menu.labels, ["1", "3"]);
        let before = s.last.menu.clone();
        assert_eq!(s.on_key(KeyEvent::press(50)).0.snapshot.menu, before);
        assert!(matches!(
            s.actions.unwrap().as_slice(),
            [Action::Rime(1), Action::Rime(0)]
        ));
    }
    #[test]
    fn reset_clears() {
        let mut s = ImeState::new(MockEngine::new());
        typ(&mut s, "ce");
        assert!(s.reset());
        assert!(!s.reset());
    }
}
