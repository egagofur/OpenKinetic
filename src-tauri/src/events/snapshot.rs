//! Keeps the words that are still on screen so a client that joins mid-sentence can catch up (Requirement 12.5).

use std::collections::BTreeMap;

use super::schema::{RenderConfig, SnapshotWord, WordOp, WordPayload, WordState};

struct Entry {
    text: String,
    state: WordState,
    /// Time of the Add for tentative words, time of the Commit for committed words.
    since_ms: u64,
}

pub struct SnapshotStore {
    display_ms: u64,
    exit_ms: u64,
    max_words: usize,
    words: BTreeMap<(u64, u32), Entry>,
}

impl SnapshotStore {
    /// Uses the same `RenderConfig` as the renderer so both sides agree on how long a word lives.
    pub fn new(cfg: &RenderConfig) -> Self {
        Self { display_ms: cfg.display_ms as u64, exit_ms: cfg.exit_ms as u64, max_words: cfg.max_words as usize, words: BTreeMap::new() }
    }

    pub fn apply(&mut self, w: &WordPayload, t_ms: u64) {
        let key = (w.segment_id, w.index);
        match w.op {
            WordOp::Add => {
                self.words.insert(key, Entry { text: w.text.clone().unwrap_or_default(), state: WordState::Tentative, since_ms: t_ms });
            }
            WordOp::Replace => {
                if let Some(e) = self.words.get_mut(&key) {
                    if let Some(t) = &w.text {
                        e.text = t.clone();
                    }
                }
            }
            WordOp::Commit => {
                let text = w.text.clone();
                let e = self.words.entry(key).or_insert_with(|| Entry { text: String::new(), state: WordState::Committed, since_ms: t_ms });
                if let Some(t) = text {
                    e.text = t;
                }
                e.state = WordState::Committed;
                e.since_ms = t_ms;
            }
            WordOp::Remove => {
                self.words.remove(&key);
            }
        }
        self.prune(t_ms);
    }

    /// Drops committed words that have fully left the screen, then enforces `max_words` on the oldest committed.
    fn prune(&mut self, now_ms: u64) {
        let lifetime = self.display_ms + self.exit_ms;
        self.words.retain(|_, e| e.state == WordState::Tentative || now_ms.saturating_sub(e.since_ms) < lifetime);
        while self.words.len() > self.max_words {
            let oldest = self.words.iter().filter(|(_, e)| e.state == WordState::Committed).min_by_key(|(k, e)| (e.since_ms, **k)).map(|(k, _)| *k);
            match oldest {
                Some(k) => {
                    self.words.remove(&k);
                }
                None => break,
            }
        }
    }

    pub fn snapshot(&mut self, now_ms: u64) -> Vec<SnapshotWord> {
        self.prune(now_ms);
        self.words
            .iter()
            .map(|((segment_id, index), e)| SnapshotWord {
                segment_id: *segment_id,
                index: *index,
                text: e.text.clone(),
                state: e.state,
                age_ms: now_ms.saturating_sub(e.since_ms).min(u32::MAX as u64) as u32,
            })
            .collect()
    }

    pub fn clear(&mut self) {
        self.words.clear();
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}
