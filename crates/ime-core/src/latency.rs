//! 延迟打点。从第一天起就记录“按键 → 引擎 → 预编辑发出 → 候选窗上屏”各阶段耗时，
//! 之后任何改动都能用数字说话。

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// librime 处理完毕（含取 commit/context/status）。
    Engine = 0,
    /// 预编辑已发给应用（Wayland: commit 请求已写入；macOS: setMarkedText 返回）。
    PreeditSent = 1,
    /// 候选窗缓冲已提交给合成器/窗口系统。
    CandidatesPresented = 2,
}

impl Stage {
    pub const ALL: [Stage; 3] = [
        Stage::Engine,
        Stage::PreeditSent,
        Stage::CandidatesPresented,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Stage::Engine => "key→engine",
            Stage::PreeditSent => "key→preedit",
            Stage::CandidatesPresented => "key→candidates",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KeyTrace {
    start: Instant,
    marks: [Option<Duration>; 3],
}

impl KeyTrace {
    pub fn begin() -> Self {
        Self {
            start: Instant::now(),
            marks: [None; 3],
        }
    }

    pub fn mark(&mut self, stage: Stage) {
        self.marks[stage as usize] = Some(self.start.elapsed());
    }

    pub fn get(&self, stage: Stage) -> Option<Duration> {
        self.marks[stage as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageStats {
    pub count: usize,
    pub p50: Duration,
    pub p95: Duration,
    pub max: Duration,
}

/// 固定容量的环形缓冲。
#[derive(Debug)]
pub struct LatencyRecorder {
    cap: usize,
    traces: VecDeque<KeyTrace>,
}

impl LatencyRecorder {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            traces: VecDeque::with_capacity(cap.min(4096)),
        }
    }

    pub fn record(&mut self, trace: KeyTrace) {
        if self.traces.len() == self.cap {
            self.traces.pop_front();
        }
        self.traces.push_back(trace);
    }

    pub fn count(&self) -> usize {
        self.traces.len()
    }

    pub fn stats(&self, stage: Stage) -> Option<StageStats> {
        let mut v: Vec<Duration> = self.traces.iter().filter_map(|t| t.get(stage)).collect();
        if v.is_empty() {
            return None;
        }
        v.sort_unstable();
        let pick = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
        Some(StageStats {
            count: v.len(),
            p50: pick(0.5),
            p95: pick(0.95),
            max: *v.last().unwrap(),
        })
    }

    pub fn report(&self) -> String {
        let mut out = String::new();
        for stage in Stage::ALL {
            if let Some(s) = self.stats(stage) {
                let _ = writeln!(
                    out,
                    "{:<16} n={:<5} p50={:>8.3}ms p95={:>8.3}ms max={:>8.3}ms",
                    stage.name(),
                    s.count,
                    s.p50.as_secs_f64() * 1e3,
                    s.p95.as_secs_f64() * 1e3,
                    s.max.as_secs_f64() * 1e3
                );
            }
        }
        if out.is_empty() {
            out.push_str("(no samples)\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_and_stats() {
        let mut r = LatencyRecorder::new(3);
        for _ in 0..5 {
            let mut t = KeyTrace::begin();
            t.mark(Stage::Engine);
            r.record(t);
        }
        assert_eq!(r.count(), 3);
        assert_eq!(r.stats(Stage::Engine).unwrap().count, 3);
        assert!(r.stats(Stage::PreeditSent).is_none());
        assert!(r.report().contains("key→engine"));
    }
}
