//! 引擎抽象。真实实现是 [`crate::RimeEngine`]；[`MockEngine`] 用于无 librime 环境下的测试与 UI 调试。

use crate::key::{keysym, KeyEvent, Modifiers};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    pub comment: Option<String>,
}

impl Candidate {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            comment: None,
        }
    }
}

/// 预编辑串。偏移均为 UTF-8 字节偏移（与 librime、input-method-v2 一致）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    pub cursor: usize,
    pub sel_start: usize,
    pub sel_end: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    pub candidates: Vec<Candidate>,
    pub highlighted: usize,
    pub page_no: usize,
    pub is_last_page: bool,
    pub labels: Vec<String>,
}

impl Menu {
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    pub fn label(&self, i: usize) -> String {
        self.labels
            .get(i)
            .cloned()
            .unwrap_or_else(|| ((i + 1) % 10).to_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineStatus {
    pub schema_id: String,
    pub schema_name: String,
    pub ascii_mode: bool,
    pub composing: bool,
}

/// 处理一次按键后的完整状态快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub handled: bool,
    pub commit: Option<String>,
    pub preedit: Option<Preedit>,
    pub menu: Menu,
    pub status: EngineStatus,
}

pub trait Engine {
    fn process_key(&mut self, key: KeyEvent) -> Snapshot;
    fn reset(&mut self);
    fn select_schema(&mut self, schema_id: &str) -> bool;
    /// (schema_id, name)
    fn schemas(&self) -> Vec<(String, String)>;
    fn status(&self) -> EngineStatus;
}

impl Engine for Box<dyn Engine> {
    fn process_key(&mut self, key: KeyEvent) -> Snapshot {
        (**self).process_key(key)
    }
    fn reset(&mut self) {
        (**self).reset()
    }
    fn select_schema(&mut self, schema_id: &str) -> bool {
        (**self).select_schema(schema_id)
    }
    fn schemas(&self) -> Vec<(String, String)> {
        (**self).schemas()
    }
    fn status(&self) -> EngineStatus {
        (**self).status()
    }
}

/// 一个极小的假引擎：只认识少量拼音，行为模仿 Rime（空格上屏首选、数字选词、Esc 清空）。
#[derive(Debug, Default)]
pub struct MockEngine {
    input: String,
}

impl MockEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn lookup(input: &str) -> Vec<Candidate> {
        let words: &[&str] = match input {
            "ni" => &["你", "呢", "泥", "拟"],
            "nihao" => &["你好", "拟好", "你", "尼"],
            "zhong" => &["中", "种", "重", "众"],
            "zhongwen" => &["中文", "中", "种"],
            "riben" => &["日本", "日", "日奔"],
            "ceshi" => &["测试", "侧室", "策士"],
            _ => &[],
        };
        if words.is_empty() && !input.is_empty() {
            return vec![Candidate::new(input.to_string())];
        }
        words.iter().map(|w| Candidate::new(*w)).collect()
    }

    fn snapshot(&self, handled: bool, commit: Option<String>) -> Snapshot {
        let candidates = Self::lookup(&self.input);
        Snapshot {
            handled,
            commit,
            preedit: (!self.input.is_empty()).then(|| Preedit {
                text: self.input.clone(),
                cursor: self.input.len(),
                sel_start: 0,
                sel_end: self.input.len(),
            }),
            menu: Menu {
                labels: (1..=candidates.len())
                    .map(|i| (i % 10).to_string())
                    .collect(),
                candidates,
                highlighted: 0,
                page_no: 0,
                is_last_page: true,
            },
            status: self.status(),
        }
    }
}

impl Engine for MockEngine {
    fn process_key(&mut self, key: KeyEvent) -> Snapshot {
        if key.is_release() || key.modifiers.contains(Modifiers::CONTROL) {
            return self.snapshot(false, None);
        }
        match key.keysym {
            k if (b'a' as u32..=b'z' as u32).contains(&k) => {
                self.input.push(k as u8 as char);
                self.snapshot(true, None)
            }
            k if !self.input.is_empty() && (b'1' as u32..=b'9' as u32).contains(&k) => {
                let idx = (k - b'1' as u32) as usize;
                match Self::lookup(&self.input).get(idx) {
                    Some(c) => {
                        let text = c.text.clone();
                        self.input.clear();
                        self.snapshot(true, Some(text))
                    }
                    None => self.snapshot(true, None),
                }
            }
            keysym::SPACE if !self.input.is_empty() => {
                let text = Self::lookup(&self.input).first().map(|c| c.text.clone());
                self.input.clear();
                self.snapshot(true, text)
            }
            keysym::RETURN if !self.input.is_empty() => {
                let text = std::mem::take(&mut self.input);
                self.snapshot(true, Some(text))
            }
            keysym::BACKSPACE if !self.input.is_empty() => {
                self.input.pop();
                self.snapshot(true, None)
            }
            keysym::ESCAPE if !self.input.is_empty() => {
                self.input.clear();
                self.snapshot(true, None)
            }
            _ => self.snapshot(false, None),
        }
    }

    fn reset(&mut self) {
        self.input.clear();
    }

    fn select_schema(&mut self, schema_id: &str) -> bool {
        schema_id == "mock"
    }

    fn schemas(&self) -> Vec<(String, String)> {
        vec![("mock".into(), "Mock 拼音".into())]
    }

    fn status(&self) -> EngineStatus {
        EngineStatus {
            schema_id: "mock".into(),
            schema_name: "Mock 拼音".into(),
            ascii_mode: false,
            composing: !self.input.is_empty(),
        }
    }
}
