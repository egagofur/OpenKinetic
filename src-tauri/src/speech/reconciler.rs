//! Partial transcription reconciliation (Requirement 9).
//!
//! Turns the stream of `Hypothesis` values (partial and final, possibly interleaved across segments) into
//! stable `WordEvent`s: words are added and corrected without redrawing the sentence, and words inside the
//! Stable_Prefix never change until the final hypothesis arrives.
//!
//! Pure and deterministic: no clock, no I/O, no dependency on a backend or on the renderer (Requirement 5.4).

use std::collections::{BTreeMap, VecDeque};

use super::{Hypothesis, SegmentId, TimestampQuality, Token};
use crate::redact::Redacted;

#[derive(Clone, Debug)]
pub struct ReconcilerConfig {
    /// A word index becomes locked after this many consecutive partials agree on the prefix up to it (9.2).
    pub stable_n: usize,
    /// A tentative word absent from this many consecutive partials is kept; the next absence removes it (9.7, D9).
    pub max_missing_revisions: u8,
}

impl Default for ReconcilerConfig {
    fn default() -> Self {
        Self { stable_n: 2, max_missing_revisions: 2 }
    }
}

/// Orders words across segments: `(segment_id, index)` (Requirement 9.8, D8).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordKey {
    pub segment_id: SegmentId,
    pub index: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WordOp {
    Add,
    Replace,
    Commit,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordEvent {
    pub op: WordOp,
    pub key: WordKey,
    /// `Some` for Add, Replace and Commit; `None` for Remove.
    pub text: Option<Redacted<String>>,
    pub start_ms: u32,
    pub end_ms: u32,
    /// Revision of the hypothesis that caused this event.
    pub revision: u32,
    pub timestamp_quality: TimestampQuality,
}

type Key = String;

/// Lowercases and strips non-alphanumeric characters at both ends only, so technical terms keep their
/// inner punctuation: `"Next.js,"` becomes `"next.js"`, `"CI/CD"` becomes `"ci/cd"`.
pub fn norm_key(text: &str) -> Key {
    let lower = text.to_lowercase();
    lower.trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

struct Slot {
    key: Key,
    text: String,
    start_ms: u32,
    end_ms: u32,
    /// Consecutive partials in which this word was absent.
    missing: u8,
}

#[derive(Default)]
struct SegmentState {
    last_revision: Option<u32>,
    /// Tombstone after the final: later hypotheses for this segment are ignored (9.6).
    finalized: bool,
    slots: Vec<Slot>,
    /// Keys of the last `stable_n` partial hypotheses.
    history: VecDeque<Vec<Key>>,
    /// Number of leading slots that are locked. Never decreases.
    stable_len: usize,
}

pub struct Reconciler {
    cfg: ReconcilerConfig,
    segments: BTreeMap<SegmentId, SegmentState>,
}

struct Emit<'a> {
    id: SegmentId,
    revision: u32,
    quality: TimestampQuality,
    out: &'a mut Vec<WordEvent>,
}

impl Emit<'_> {
    fn push(&mut self, op: WordOp, index: usize, text: Option<&str>, start_ms: u32, end_ms: u32) {
        self.out.push(WordEvent {
            op,
            key: WordKey { segment_id: self.id, index: index as u32 },
            text: text.map(|t| Redacted::new(t.to_string())),
            start_ms,
            end_ms,
            revision: self.revision,
            timestamp_quality: self.quality,
        });
    }
}

fn lcp_all(history: &VecDeque<Vec<Key>>) -> usize {
    let Some(first) = history.front() else { return 0 };
    let mut n = first.len();
    for h in history.iter().skip(1) {
        n = n.min(h.len());
        n = (0..n).take_while(|i| first[*i] == h[*i]).count();
    }
    n
}

impl Reconciler {
    pub fn new(cfg: ReconcilerConfig) -> Self {
        assert!(cfg.stable_n >= 1);
        Self { cfg, segments: BTreeMap::new() }
    }

    /// Number of locked leading words for a segment, for tests and metrics.
    pub fn stable_len(&self, id: SegmentId) -> usize {
        self.segments.get(&id).map_or(0, |s| s.stable_len)
    }

    pub fn ingest(&mut self, h: Hypothesis) -> Vec<WordEvent> {
        let seg = self.segments.entry(h.segment_id).or_default();
        if seg.finalized {
            return vec![];
        }
        if matches!(seg.last_revision, Some(r) if h.revision <= r) {
            return vec![];
        }
        seg.last_revision = Some(h.revision);

        let tokens: Vec<&Token> = h.tokens.iter().filter(|t| !t.is_blank()).collect();
        let keys: Vec<Key> = tokens.iter().map(|t| norm_key(t.text.expose())).collect();
        let mut out = Vec::new();
        let mut emit = Emit { id: h.segment_id, revision: h.revision, quality: h.timestamp_quality, out: &mut out };
        if h.is_final {
            apply_final(seg, &tokens, &keys, &mut emit);
        } else {
            apply_partial(seg, &tokens, &keys, &self.cfg, &mut emit);
        }
        out
    }

    /// For a segment that will never get a final (inference failed, or the session stopped): words already
    /// shown are committed, words that were only retained are removed.
    pub fn abort_segment(&mut self, id: SegmentId) -> Vec<WordEvent> {
        let Some(seg) = self.segments.get_mut(&id) else { return vec![] };
        if seg.finalized {
            return vec![];
        }
        let revision = seg.last_revision.unwrap_or(0);
        let mut out = Vec::new();
        let mut emit = Emit { id, revision, quality: TimestampQuality::Approximate, out: &mut out };
        for i in (0..seg.slots.len()).rev() {
            let s = &seg.slots[i];
            if s.missing > 0 {
                emit.push(WordOp::Remove, i, None, s.start_ms, s.end_ms);
            }
        }
        for (i, s) in seg.slots.iter().enumerate().filter(|(_, s)| s.missing == 0) {
            emit.push(WordOp::Commit, i, Some(&s.text), s.start_ms, s.end_ms);
        }
        seg.finalized = true;
        seg.slots.clear();
        seg.history.clear();
        out
    }

    /// Segments that have received hypotheses but no final yet.
    pub fn open_segments(&self) -> Vec<SegmentId> {
        self.segments.iter().filter(|(_, s)| !s.finalized).map(|(id, _)| *id).collect()
    }

    /// Starts a new session with no memory of the previous one (Requirement 14.3).
    pub fn reset(&mut self) {
        self.segments.clear();
    }
}

// `i` indexes slots, tokens and keys together, so a plain index loop is the clearest form.
#[allow(clippy::needless_range_loop)]
fn apply_partial(seg: &mut SegmentState, tokens: &[&Token], keys: &[Key], cfg: &ReconcilerConfig, emit: &mut Emit<'_>) {
    let n = seg.slots.len().max(tokens.len());
    // Indices below stable_len are locked and skipped entirely.
    for i in seg.stable_len..n {
        match (seg.slots.get_mut(i), tokens.get(i)) {
            (None, Some(t)) => {
                seg.slots.push(Slot { key: keys[i].clone(), text: t.text.expose().clone(), start_ms: t.start_ms, end_ms: t.end_ms, missing: 0 });
                emit.push(WordOp::Add, i, Some(t.text.expose()), t.start_ms, t.end_ms);
            }
            (Some(s), Some(t)) => {
                s.missing = 0;
                if s.key != keys[i] {
                    s.key = keys[i].clone();
                    s.text = t.text.expose().clone();
                    s.start_ms = t.start_ms;
                    s.end_ms = t.end_ms;
                    emit.push(WordOp::Replace, i, Some(t.text.expose()), t.start_ms, t.end_ms);
                } else {
                    // Same word: only the timing refines, which the renderer does not need to hear about.
                    s.start_ms = t.start_ms;
                    s.end_ms = t.end_ms;
                }
            }
            (Some(s), None) => s.missing = s.missing.saturating_add(1),
            (None, None) => unreachable!("i < max(slots, tokens)"),
        }
    }
    // Absent tail words are dropped once they exceed the allowance, highest index first.
    while matches!(seg.slots.last(), Some(s) if s.missing > cfg.max_missing_revisions) {
        let i = seg.slots.len() - 1;
        let s = seg.slots.pop().expect("checked non-empty");
        emit.push(WordOp::Remove, i, None, s.start_ms, s.end_ms);
    }
    // The prefix lock uses this hypothesis too, and is updated after the diff.
    seg.history.push_back(keys.to_vec());
    if seg.history.len() > cfg.stable_n {
        seg.history.pop_front();
    }
    if seg.history.len() == cfg.stable_n {
        seg.stable_len = seg.stable_len.max(lcp_all(&seg.history)).min(seg.slots.len());
    }
}

fn apply_final(seg: &mut SegmentState, tokens: &[&Token], keys: &[Key], emit: &mut Emit<'_>) {
    for (i, t) in tokens.iter().enumerate() {
        match seg.slots.get(i) {
            None => emit.push(WordOp::Add, i, Some(t.text.expose()), t.start_ms, t.end_ms),
            Some(s) if s.key != keys[i] => emit.push(WordOp::Replace, i, Some(t.text.expose()), t.start_ms, t.end_ms),
            Some(_) => {}
        }
        // Commit always carries the final text, which may differ only in case or punctuation.
        emit.push(WordOp::Commit, i, Some(t.text.expose()), t.start_ms, t.end_ms);
    }
    for i in (tokens.len()..seg.slots.len()).rev() {
        let s = &seg.slots[i];
        emit.push(WordOp::Remove, i, None, s.start_ms, s.end_ms);
    }
    seg.finalized = true;
    seg.slots.clear();
    seg.history.clear();
}

/// Reference consumer used by tests and the benchmark harness: applies events and rejects invalid ones.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct DisplayModel {
    words: BTreeMap<WordKey, (String, bool)>,
}

impl DisplayModel {
    pub fn apply(&mut self, ev: &WordEvent) -> Result<(), String> {
        let text = || ev.text.as_ref().map(|t| t.expose().clone());
        match ev.op {
            WordOp::Add => {
                if self.words.contains_key(&ev.key) {
                    return Err(format!("Add on existing {:?}", ev.key));
                }
                self.words.insert(ev.key, (text().ok_or("Add without text")?, false));
            }
            WordOp::Replace => match self.words.get_mut(&ev.key) {
                Some((t, false)) => *t = text().ok_or("Replace without text")?,
                Some((_, true)) => return Err(format!("Replace on committed {:?}", ev.key)),
                None => return Err(format!("Replace on missing {:?}", ev.key)),
            },
            WordOp::Commit => match self.words.get_mut(&ev.key) {
                Some(w) => {
                    if w.1 {
                        return Err(format!("Commit on committed {:?}", ev.key));
                    }
                    *w = (text().ok_or("Commit without text")?, true);
                }
                None => return Err(format!("Commit on missing {:?}", ev.key)),
            },
            WordOp::Remove => match self.words.get(&ev.key) {
                Some((_, false)) => {
                    self.words.remove(&ev.key);
                }
                Some((_, true)) => return Err(format!("Remove on committed {:?}", ev.key)),
                None => return Err(format!("Remove on missing {:?}", ev.key)),
            },
        }
        Ok(())
    }

    /// `(text, committed)` of one segment in index order.
    pub fn segment(&self, id: SegmentId) -> Vec<(String, bool)> {
        self.words
            .range(WordKey { segment_id: id, index: 0 }..=WordKey { segment_id: id, index: u32::MAX })
            .map(|(_, v)| v.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn hyp(seg: u64, rev: u32, fin: bool, words: &[&str]) -> Hypothesis {
        Hypothesis {
            segment_id: SegmentId(seg),
            revision: rev,
            is_final: fin,
            tokens: words.iter().enumerate().map(|(i, w)| Token::new(w, i as u32 * 100, i as u32 * 100 + 80)).collect(),
            timestamp_quality: TimestampQuality::Word,
        }
    }

    fn summary(events: &[WordEvent]) -> Vec<(WordOp, u32, Option<String>)> {
        events.iter().map(|e| (e.op, e.key.index, e.text.as_ref().map(|t| t.expose().clone()))).collect()
    }

    fn s(op: WordOp, i: u32, t: Option<&str>) -> (WordOp, u32, Option<String>) {
        (op, i, t.map(String::from))
    }

    #[test]
    fn norm_key_preserves_internal_punctuation() {
        assert_eq!(norm_key("Next.js,"), "next.js");
        assert_eq!(norm_key("CI/CD"), "ci/cd");
        assert_eq!(norm_key("deploy"), "deploy");
        assert_eq!(norm_key("\"Production.\""), "production");
        assert_eq!(norm_key("e-mail"), "e-mail");
        assert_eq!(norm_key("..."), "");
    }

    #[test]
    fn walkthrough_deploy_ke_production() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        let seg = SegmentId(1);
        let mut display = DisplayModel::default();
        let mut feed = |r: &mut Reconciler, h: Hypothesis| {
            let ev = r.ingest(h);
            for e in &ev {
                display.apply(e).expect("valid event");
            }
            ev
        };
        // 1
        let e = feed(&mut r, hyp(1, 1, false, &["deploy", "ke"]));
        assert_eq!(summary(&e), vec![s(WordOp::Add, 0, Some("deploy")), s(WordOp::Add, 1, Some("ke"))]);
        assert_eq!(r.stable_len(seg), 0);
        // 2
        let e = feed(&mut r, hyp(1, 2, false, &["deploy", "ke", "produksi"]));
        assert_eq!(summary(&e), vec![s(WordOp::Add, 2, Some("produksi"))]);
        assert_eq!(r.stable_len(seg), 2);
        // 3
        let e = feed(&mut r, hyp(1, 3, false, &["deploy", "ke", "production", "sekarang"]));
        assert_eq!(summary(&e), vec![s(WordOp::Replace, 2, Some("production")), s(WordOp::Add, 3, Some("sekarang"))]);
        assert_eq!(r.stable_len(seg), 2);
        // 4: shorter partial, the missing tail word is kept
        let e = feed(&mut r, hyp(1, 4, false, &["deploy", "ke", "production"]));
        assert!(e.is_empty());
        assert_eq!(r.stable_len(seg), 3);
        // 5: stale revision
        assert!(feed(&mut r, hyp(1, 2, false, &["deploy", "ke", "produksi"])).is_empty());
        // 6: final
        let e = feed(&mut r, hyp(1, 5, true, &["Deploy", "ke", "production", "sekarang."]));
        assert_eq!(
            summary(&e),
            vec![
                s(WordOp::Commit, 0, Some("Deploy")),
                s(WordOp::Commit, 1, Some("ke")),
                s(WordOp::Commit, 2, Some("production")),
                s(WordOp::Commit, 3, Some("sekarang.")),
            ],
            "same keys, so no Replace; Commit carries the final casing"
        );
        // 7: after final
        assert!(feed(&mut r, hyp(1, 6, false, &["lain"])).is_empty());
        assert_eq!(
            display.segment(seg),
            vec![("Deploy".into(), true), ("ke".into(), true), ("production".into(), true), ("sekarang.".into(), true)]
        );
    }

    #[test]
    fn identical_keys_emit_no_events() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        assert!(!r.ingest(hyp(1, 1, false, &["halo", "dunia"])).is_empty());
        assert!(r.ingest(hyp(1, 2, false, &["Halo", "dunia."])).is_empty(), "case and edge punctuation are not changes");
    }

    #[test]
    fn missing_tail_survives_two_revisions_then_removed() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(1, 1, false, &["a", "b", "c"]));
        assert!(r.ingest(hyp(1, 2, false, &["a", "b"])).is_empty(), "absent once");
        assert!(r.ingest(hyp(1, 3, false, &["a", "b"])).is_empty(), "absent twice");
        let e = r.ingest(hyp(1, 4, false, &["a", "b"]));
        assert_eq!(summary(&e), vec![s(WordOp::Remove, 2, None)], "absent a third time");
    }

    #[test]
    fn missing_word_that_returns_is_kept() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(1, 1, false, &["a", "b", "c"]));
        r.ingest(hyp(1, 2, false, &["a", "b"]));
        r.ingest(hyp(1, 3, false, &["a", "b"]));
        assert!(r.ingest(hyp(1, 4, false, &["a", "b", "c"])).is_empty(), "back before the cut, counter resets");
        r.ingest(hyp(1, 5, false, &["a", "b"]));
        r.ingest(hyp(1, 6, false, &["a", "b"]));
        assert!(r.ingest(hyp(1, 7, false, &["a", "b"])).len() == 1);
    }

    #[test]
    fn final_with_zero_tokens_removes_tentative_words() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(1, 1, false, &["a", "b"]));
        let e = r.ingest(hyp(1, 2, true, &[]));
        assert_eq!(summary(&e), vec![s(WordOp::Remove, 1, None), s(WordOp::Remove, 0, None)]);
    }

    #[test]
    fn final_may_replace_a_word_inside_the_stable_prefix() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(1, 1, false, &["kita", "makan"]));
        r.ingest(hyp(1, 2, false, &["kita", "makan"]));
        assert_eq!(r.stable_len(SegmentId(1)), 2);
        let e = r.ingest(hyp(1, 3, true, &["kita", "makam"]));
        assert_eq!(summary(&e)[1], s(WordOp::Replace, 1, Some("makam")), "final is the last authority");
    }

    #[test]
    fn blank_tokens_are_ignored() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        let mut h = hyp(1, 1, false, &["a"]);
        h.tokens.insert(0, Token::new("  ", 0, 1));
        assert_eq!(summary(&r.ingest(h)), vec![s(WordOp::Add, 0, Some("a"))]);
    }

    #[test]
    fn late_final_keeps_position_and_isolates_other_segments() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(3, 1, false, &["satu", "dua"]));
        let e4 = r.ingest(hyp(4, 1, false, &["tiga"]));
        assert_eq!(e4[0].key, WordKey { segment_id: SegmentId(4), index: 0 });
        let late = r.ingest(hyp(3, 2, true, &["satu", "dua", "koma"]));
        assert!(late.iter().all(|e| e.key.segment_id == SegmentId(3)), "only segment 3 changes");
        assert!(late.iter().any(|e| e.op == WordOp::Add && e.key.index == 2));
        assert!(r.ingest(hyp(4, 2, false, &["tiga", "empat"])).iter().all(|e| e.key.segment_id == SegmentId(4)));
        // Position by key: segment 3 words sort before segment 4 words regardless of arrival order.
        assert!(late[0].key < e4[0].key);
    }

    #[test]
    fn abort_segment_commits_visible_words_and_removes_retained_ones() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(1, 1, false, &["a", "b", "c"]));
        r.ingest(hyp(1, 2, false, &["a", "b"])); // c is now retained with missing = 1
        let e = r.abort_segment(SegmentId(1));
        assert_eq!(
            summary(&e),
            vec![s(WordOp::Remove, 2, None), s(WordOp::Commit, 0, Some("a")), s(WordOp::Commit, 1, Some("b"))]
        );
        assert!(r.abort_segment(SegmentId(1)).is_empty());
        assert!(r.ingest(hyp(1, 3, false, &["x"])).is_empty(), "aborted segment is closed");
    }

    #[test]
    fn reset_forgets_everything() {
        let mut r = Reconciler::new(ReconcilerConfig::default());
        r.ingest(hyp(1, 5, true, &["a"]));
        r.reset();
        assert_eq!(summary(&r.ingest(hyp(1, 1, false, &["b"]))), vec![s(WordOp::Add, 0, Some("b"))]);
    }

    // ---------- property tests ----------

    const VOCAB: [&str; 8] = ["deploy", "Deploy", "ke", "production", "production.", "sekarang", "Next.js,", "next.js"];

    fn arb_words() -> impl Strategy<Value = Vec<&'static str>> {
        proptest::collection::vec(proptest::sample::select(VOCAB.to_vec()), 0..7)
    }

    /// One segment: some partials then optionally a final, with revisions that rise and may repeat or go back.
    fn arb_segment_script() -> impl Strategy<Value = Vec<(u32, bool, Vec<&'static str>)>> {
        (proptest::collection::vec((0u32..3, arb_words()), 0..8), proptest::option::of(arb_words())).prop_map(|(partials, fin)| {
            let mut rev = 0u32;
            let mut out: Vec<(u32, bool, Vec<&'static str>)> = vec![];
            for (bump, w) in partials {
                // bump 0: repeat revision (stale), 1 or 2: rise
                rev += bump;
                out.push((rev.max(0), false, w));
            }
            if let Some(w) = fin {
                out.push((rev + 1, true, w));
            }
            out
        })
    }

    fn run_script(r: &mut Reconciler, seg: u64, script: &[(u32, bool, Vec<&'static str>)]) -> Vec<WordEvent> {
        let mut all = vec![];
        for (rev, fin, words) in script {
            all.extend(r.ingest(hyp(seg, *rev, *fin, words)));
        }
        all
    }

    proptest! {
        #[test]
        fn reconciler_is_deterministic(script in arb_segment_script()) {
            let a = run_script(&mut Reconciler::new(ReconcilerConfig::default()), 1, &script);
            let b = run_script(&mut Reconciler::new(ReconcilerConfig::default()), 1, &script);
            prop_assert_eq!(a, b);
        }

        #[test]
        fn stale_and_post_final_hypotheses_are_ignored(script in arb_segment_script(), extra in arb_words()) {
            let mut r = Reconciler::new(ReconcilerConfig::default());
            let mut last_rev: Option<u32> = None;
            let mut finalized = false;
            for (rev, fin, words) in &script {
                let stale = finalized || matches!(last_rev, Some(l) if *rev <= l);
                let ev = r.ingest(hyp(1, *rev, *fin, words));
                if stale {
                    prop_assert!(ev.is_empty(), "stale or post-final hypothesis (rev {}) changed state", rev);
                } else {
                    last_rev = Some(*rev);
                    finalized = *fin;
                }
                // Replaying the very same hypothesis is always a no-op (9.5).
                prop_assert!(r.ingest(hyp(1, *rev, *fin, words)).is_empty());
            }
            if finalized {
                prop_assert!(r.ingest(hyp(1, 10_000, false, &extra)).is_empty(), "9.6");
            }
        }

        #[test]
        fn events_are_valid_stable_prefix_never_changes_and_committed_words_are_final(script in arb_segment_script()) {
            let mut r = Reconciler::new(ReconcilerConfig::default());
            let mut display = DisplayModel::default();
            let mut committed: std::collections::HashSet<WordKey> = Default::default();
            for (rev, fin, words) in &script {
                let locked = r.stable_len(SegmentId(1)) as u32;
                let ev = r.ingest(hyp(1, *rev, *fin, words));
                for e in &ev {
                    prop_assert!(!committed.contains(&e.key), "event after Commit for {:?}", e.key);
                    if !*fin {
                        prop_assert!(
                            !(e.key.index < locked && matches!(e.op, WordOp::Replace | WordOp::Remove)),
                            "locked word {} was changed", e.key.index
                        );
                    }
                    prop_assert!(display.apply(e).is_ok(), "invalid event {:?}", e);
                    if e.op == WordOp::Commit { committed.insert(e.key); }
                }
            }
        }

        #[test]
        fn final_converges_display_to_final_tokens(script in arb_segment_script(), final_words in arb_words()) {
            let mut r = Reconciler::new(ReconcilerConfig::default());
            let mut display = DisplayModel::default();
            let mut last_rev = 0;
            for (rev, fin, words) in &script {
                if *fin { continue; }
                for e in r.ingest(hyp(1, *rev, false, words)) { display.apply(&e).unwrap(); }
                last_rev = last_rev.max(*rev);
            }
            for e in r.ingest(hyp(1, last_rev + 1, true, &final_words)) { display.apply(&e).unwrap(); }
            let expect: Vec<(String, bool)> = final_words.iter().map(|w| (w.to_string(), true)).collect();
            prop_assert_eq!(display.segment(SegmentId(1)), expect);
        }

        #[test]
        fn interleaving_segments_does_not_change_per_segment_events(
            a in arb_segment_script(), b in arb_segment_script(), picks in proptest::collection::vec(any::<bool>(), 0..40),
        ) {
            let solo_a = run_script(&mut Reconciler::new(ReconcilerConfig::default()), 1, &a);
            let solo_b = run_script(&mut Reconciler::new(ReconcilerConfig::default()), 2, &b);

            let mut r = Reconciler::new(ReconcilerConfig::default());
            let (mut ia, mut ib) = (0usize, 0usize);
            let (mut got_a, mut got_b) = (vec![], vec![]);
            let mut step = |which_a: bool, r: &mut Reconciler, ia: &mut usize, ib: &mut usize| {
                if which_a && *ia < a.len() {
                    let (rev, fin, w) = &a[*ia]; *ia += 1;
                    got_a.extend(r.ingest(hyp(1, *rev, *fin, w)));
                } else if !which_a && *ib < b.len() {
                    let (rev, fin, w) = &b[*ib]; *ib += 1;
                    got_b.extend(r.ingest(hyp(2, *rev, *fin, w)));
                }
            };
            for p in picks { step(p, &mut r, &mut ia, &mut ib); }
            while ia < a.len() { step(true, &mut r, &mut ia, &mut ib); }
            while ib < b.len() { step(false, &mut r, &mut ia, &mut ib); }
            prop_assert_eq!(got_a, solo_a);
            prop_assert_eq!(got_b, solo_b);
        }
    }
}
