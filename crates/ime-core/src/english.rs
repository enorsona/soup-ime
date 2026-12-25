//! Uppercase-initiated English composition. Use the same SCOWL data as Rime.
use crate::{Candidate, EngineStatus, Menu, Preedit, Snapshot};
use std::sync::OnceLock;

type Entry = (&'static str, &'static str, u32);
fn words() -> &'static [Entry] {
    static INDEX: OnceLock<Vec<Entry>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut items: Vec<Entry> = include_str!("../../../data/english/soup_english.dict.yaml")
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let text = fields.next()?;
                Some((fields.next()?, text, fields.next()?.parse().ok()?))
            })
            .collect();
        items.sort_unstable_by_key(|e| e.0);
        items
    })
}

pub fn menu(input: &str, mut status: EngineStatus) -> Snapshot {
    let mut menu = Menu {
        is_last_page: true,
        ..Default::default()
    };
    let mut preedit = None;
    if !input.is_empty() {
        status.composing = true;
        preedit = Some(Preedit {
            text: input.to_owned(),
            cursor: input.len(),
            ..Default::default()
        });
    }
    // 含数字的标识符只显示预编辑串，避免后续的 1 被当成选词键（如 HTTP201）。
    if !input.is_empty() && !input.bytes().any(|c| c.is_ascii_digit()) {
        menu.candidates.push(Candidate::new(input));
        let prefix = input.to_ascii_lowercase().replace('\'', "");
        let all_caps = input.len() > 1 && !input.bytes().any(|c| c.is_ascii_lowercase());
        let entries = words();
        let start = entries.partition_point(|e| e.0 < prefix.as_str());
        let mut hits: Vec<_> = entries[start..]
            .iter()
            .take_while(|e| e.0.starts_with(&prefix))
            .collect();
        let rank = |e: &&Entry| (e.0 != prefix, std::cmp::Reverse(e.2), e.1);
        if hits.len() > 32 {
            hits.select_nth_unstable_by_key(32, rank);
            hits.truncate(32);
        }
        hits.sort_unstable_by_key(rank);
        for (_, word, _) in hits {
            let mut text = word.to_string();
            if all_caps {
                text.make_ascii_uppercase();
            } else if let Some(first) = text.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            if !menu.candidates.iter().any(|c| c.text == text) {
                menu.candidates.push(Candidate::new(text));
                if menu.candidates.len() == 7 {
                    break;
                }
            }
        }
    }
    Snapshot {
        handled: true,
        menu,
        preedit,
        status,
        ..Default::default()
    }
}
