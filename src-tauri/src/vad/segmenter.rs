//! Pure state machine that turns per-frame speech probabilities into speech segments (Requirement 4).
//!
//! Idle: wait for `start_frames` consecutive frames at or above `start_threshold`, then open a segment
//! preceded by `preroll_frames` frames. Open: forward every frame until `end_frames` consecutive frames fall
//! below `end_threshold`. A segment never exceeds `max_frames`; the stream is split without losing a frame (D13).

use std::collections::VecDeque;

use crate::audio::AudioFrame;
use crate::speech::SegmentId;

#[derive(Clone, Debug)]
pub struct VadConfig {
    pub start_threshold: f32,
    pub end_threshold: f32,
    pub start_frames: u32,
    pub end_frames: u32,
    pub preroll_frames: u32,
    pub max_frames: u32,
    /// Past this length a segment also ends on a short pause (`soft_end_frames` of silence) instead of
    /// waiting for the full `end_frames`. Keeps live segments short: Whisper re-decodes the whole segment for
    /// every partial, so a 25 s monologue made each partial cost seconds and the captions fell behind.
    pub soft_max_frames: u32,
    pub soft_end_frames: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            start_threshold: 0.5,
            end_threshold: 0.35,
            start_frames: 3,   // ceil(96 ms / 32 ms)
            end_frames: 16,    // ceil(500 ms / 32 ms)
            preroll_frames: 7, // ceil(200 ms / 32 ms) = 224 ms
            max_frames: 937,   // floor(30 s / 32 ms)
            soft_max_frames: 250, // 8 s
            soft_end_frames: 4,   // 128 ms: a breath between phrases
        }
    }
}

// A frame is about 2 KB and the other variants are tiny. Boxing would add an allocation per frame
// for no benefit on a bounded channel.
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub enum SegmentMsg {
    Begin { id: SegmentId },
    Frame { id: SegmentId, frame: AudioFrame },
    End { id: SegmentId, forced: bool },
}

enum State {
    Idle { history: VecDeque<AudioFrame>, run: u32 },
    Open { id: SegmentId, frames: u32, silence_run: u32, begin_pending: bool },
}

pub struct Segmenter {
    cfg: VadConfig,
    state: State,
    next_id: u64,
}

impl Segmenter {
    pub fn new(cfg: VadConfig) -> Self {
        assert!(cfg.start_frames >= 1 && cfg.end_frames >= 1 && cfg.max_frames >= 1);
        Self { cfg, state: State::Idle { history: VecDeque::new(), run: 0 }, next_id: 1 }
    }

    fn alloc_id(&mut self) -> SegmentId {
        let id = SegmentId(self.next_id);
        self.next_id += 1;
        id
    }

    pub fn push(&mut self, frame: AudioFrame, prob: f32, out: &mut Vec<SegmentMsg>) {
        let start_threshold = self.cfg.start_threshold;
        let history_cap = (self.cfg.preroll_frames + self.cfg.start_frames) as usize;
        let mut open_with: Option<(Vec<AudioFrame>, u32)> = None;

        match &mut self.state {
            State::Idle { history, run } => {
                if prob >= start_threshold {
                    *run += 1;
                } else {
                    *run = 0;
                }
                history.push_back(frame);
                while history.len() > history_cap {
                    history.pop_front();
                }
                if *run >= self.cfg.start_frames {
                    let run_len = *run as usize;
                    let available_preroll = history.len().saturating_sub(run_len).min(self.cfg.preroll_frames as usize);
                    let take = run_len + available_preroll;
                    let start = history.len() - take;
                    let frames: Vec<AudioFrame> = history.iter().skip(start).cloned().collect();
                    history.clear();
                    *run = 0;
                    open_with = Some((frames, take as u32));
                }
            }
            State::Open { id, frames, silence_run, begin_pending } => {
                if *begin_pending {
                    out.push(SegmentMsg::Begin { id: *id });
                    *begin_pending = false;
                }
                out.push(SegmentMsg::Frame { id: *id, frame });
                *frames += 1;
                if prob < self.cfg.end_threshold {
                    *silence_run += 1;
                } else {
                    *silence_run = 0;
                }
                let soft = *frames >= self.cfg.soft_max_frames && *silence_run >= self.cfg.soft_end_frames;
                if *silence_run >= self.cfg.end_frames || soft {
                    out.push(SegmentMsg::End { id: *id, forced: false });
                    self.state = State::Idle { history: VecDeque::new(), run: 0 };
                } else if *frames >= self.cfg.max_frames {
                    out.push(SegmentMsg::End { id: *id, forced: true });
                    let carried = *silence_run;
                    let new_id = SegmentId(self.next_id);
                    self.next_id += 1;
                    self.state = State::Open { id: new_id, frames: 0, silence_run: carried, begin_pending: true };
                }
            }
        }

        if let Some((frames, count)) = open_with {
            let id = self.alloc_id();
            out.push(SegmentMsg::Begin { id });
            for f in frames {
                out.push(SegmentMsg::Frame { id, frame: f });
            }
            // The preroll plus onset frames may already reach the cap on tiny configurations.
            if count >= self.cfg.max_frames {
                out.push(SegmentMsg::End { id, forced: true });
                let new_id = self.alloc_id();
                self.state = State::Open { id: new_id, frames: 0, silence_run: 0, begin_pending: true };
            } else {
                self.state = State::Open { id, frames: count, silence_run: 0, begin_pending: false };
            }
        }
    }

    /// Ends the session: closes an open segment that holds audio, drops idle history.
    pub fn flush(&mut self, out: &mut Vec<SegmentMsg>) {
        if let State::Open { id, begin_pending, .. } = &self.state {
            if !*begin_pending {
                out.push(SegmentMsg::End { id: *id, forced: false });
            }
        }
        self.state = State::Idle { history: VecDeque::new(), run: 0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::FRAME_SAMPLES;
    use proptest::prelude::*;
    use std::time::Instant;

    fn frame(seq: u64) -> AudioFrame {
        AudioFrame { samples: [0.0; FRAME_SAMPLES], seq, captured_at: Instant::now() }
    }

    fn run(cfg: &VadConfig, probs: &[f32], flush: bool) -> Vec<SegmentMsg> {
        let mut s = Segmenter::new(cfg.clone());
        let mut out = Vec::new();
        for (i, p) in probs.iter().enumerate() {
            s.push(frame(i as u64 + 1), *p, &mut out);
        }
        if flush {
            s.flush(&mut out);
        }
        out
    }

    /// Splits messages into (id, forced, seqs of frames) per segment and checks Begin/Frame/End nesting.
    fn segments(msgs: &[SegmentMsg]) -> Vec<(u64, bool, Vec<u64>)> {
        let mut done = Vec::new();
        let mut cur: Option<(u64, Vec<u64>)> = None;
        for m in msgs {
            match m {
                SegmentMsg::Begin { id } => {
                    assert!(cur.is_none(), "Begin while a segment is open");
                    cur = Some((id.0, vec![]));
                }
                SegmentMsg::Frame { id, frame } => {
                    let c = cur.as_mut().expect("Frame outside a segment");
                    assert_eq!(c.0, id.0);
                    c.1.push(frame.seq);
                }
                SegmentMsg::End { id, forced } => {
                    let c = cur.take().expect("End without Begin");
                    assert_eq!(c.0, id.0);
                    done.push((c.0, *forced, c.1));
                }
            }
        }
        if let Some((id, f)) = cur {
            done.push((id, false, f)); // still open
        }
        done
    }

    #[test]
    fn silence_yields_no_segments() {
        let cfg = VadConfig::default();
        let probs: Vec<f32> = (0..500).map(|i| if i % 2 == 0 { 0.0 } else { 0.49 }).collect();
        assert!(run(&cfg, &probs, true).is_empty());
    }

    #[test]
    fn short_blip_below_start_frames_is_ignored() {
        let cfg = VadConfig::default();
        let mut probs = vec![0.1; 20];
        probs.extend([0.9, 0.9]); // two frames only, start_frames = 3
        probs.extend(vec![0.1; 20]);
        assert!(run(&cfg, &probs, true).is_empty());
    }

    #[test]
    fn preroll_is_at_least_200ms() {
        let cfg = VadConfig::default();
        let mut probs = vec![0.1; 20]; // frames 1..=20
        probs.extend(vec![0.9; 10]); // onset at frame 21
        let segs = segments(&run(&cfg, &probs, true));
        assert_eq!(segs.len(), 1);
        let first = segs[0].2[0];
        assert_eq!(21 - first, 7, "7 frames of preroll before the first onset frame");
        assert!(7 * 32 >= 200);
    }

    #[test]
    fn preroll_is_shorter_when_little_history_exists() {
        let cfg = VadConfig::default();
        let mut probs = vec![0.1; 2];
        probs.extend(vec![0.9; 10]);
        let segs = segments(&run(&cfg, &probs, true));
        assert_eq!(segs[0].2[0], 1);
    }

    #[test]
    fn hysteresis_keeps_segment_open_between_the_thresholds() {
        let cfg = VadConfig::default();
        let mut probs = vec![0.9; 5];
        probs.extend(vec![0.4; 100]); // above end_threshold 0.35, below start 0.5
        probs.extend(vec![0.1; 16]);
        let segs = segments(&run(&cfg, &probs, false));
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].2.len(), 5 + 100 + 16);
        assert!(!segs[0].1);
    }

    #[test]
    fn segment_ends_after_exactly_end_frames_of_silence() {
        let cfg = VadConfig::default();
        let mut probs = vec![0.9; 5];
        probs.extend(vec![0.1; 15]);
        probs.push(0.9); // interrupts the silence run
        probs.extend(vec![0.1; 16]);
        probs.push(0.9); // after the end: a lone frame, not enough to open
        let msgs = run(&cfg, &probs, false);
        let segs = segments(&msgs);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].2.len(), 5 + 15 + 1 + 16);
        assert!(matches!(msgs.last(), Some(SegmentMsg::End { forced: false, .. })));
    }

    #[test]
    fn forced_split_conserves_every_frame() {
        let cfg = VadConfig { max_frames: 50, soft_max_frames: 1000, ..VadConfig::default() };
        let n = 237;
        let msgs = run(&cfg, &vec![0.9; n], true);
        let segs = segments(&msgs);
        let all: Vec<u64> = segs.iter().flat_map(|s| s.2.clone()).collect();
        assert_eq!(all, (1..=n as u64).collect::<Vec<_>>(), "every frame exactly once, in order");
        assert!(segs.iter().all(|s| s.2.len() <= 50));
        assert!(segs[..segs.len() - 1].iter().all(|s| s.1), "all but the last are forced splits");
        assert_eq!(segs.iter().map(|s| s.0).collect::<Vec<_>>(), (1..=segs.len() as u64).collect::<Vec<_>>());
    }

    #[test]
    fn flush_right_after_a_forced_split_emits_no_empty_segment() {
        let cfg = VadConfig { max_frames: 10, ..VadConfig::default() };
        let msgs = run(&cfg, &vec![0.9; 10], true);
        let begins = msgs.iter().filter(|m| matches!(m, SegmentMsg::Begin { .. })).count();
        let ends = msgs.iter().filter(|m| matches!(m, SegmentMsg::End { .. })).count();
        assert_eq!((begins, ends), (1, 1));
    }

    #[test]
    fn long_speech_ends_on_a_short_pause_after_the_soft_limit() {
        let cfg = VadConfig { soft_max_frames: 40, soft_end_frames: 4, ..VadConfig::default() };
        // Speech with a 5-frame pause at frame 20 (before the soft limit) and another at frame 60 (after it).
        let mut probs = vec![0.9; 20];
        probs.extend(vec![0.1; 5]);
        probs.extend(vec![0.9; 35]);
        probs.extend(vec![0.1; 5]);
        probs.extend(vec![0.9; 30]);
        let segs = segments(&run(&cfg, &probs, true));
        assert_eq!(segs.len(), 2, "the early pause is ignored, the late one splits");
        assert_eq!(segs[0].2.len(), 20 + 5 + 35 + 4, "the split lands on the 4th silent frame");
        assert!(!segs[0].1, "a pause split is a natural end, not a forced one");
        let all: Vec<u64> = segs.iter().flat_map(|s| s.2.clone()).collect();
        assert!(all.windows(2).all(|w| w[1] == w[0] + 1), "no frame lost between segments");
    }

    #[test]
    fn default_config_matches_requirements() {
        let c = VadConfig::default();
        assert_eq!((c.start_frames, c.end_frames, c.preroll_frames, c.max_frames), (3, 16, 7, 937));
        assert!(c.max_frames as f32 * 0.032 <= 30.0);
    }

    proptest! {
        #[test]
        fn segmenter_obeys_thresholds_and_durations(
            probs in proptest::collection::vec(prop_oneof![Just(0.0f32), Just(0.2), Just(0.4), Just(0.6), Just(0.95)], 0..600),
            max_frames in 20u32..80,
        ) {
            let cfg = VadConfig { max_frames, soft_max_frames: 10_000, ..VadConfig::default() };
            let msgs = run(&cfg, &probs, true);
            let segs = segments(&msgs); // asserts Begin/Frame/End nesting

            let mut seen = std::collections::HashSet::new();
            let mut last_id = 0;
            for (id, forced, seqs) in &segs {
                prop_assert!(*id > last_id, "ids rise");
                last_id = *id;
                prop_assert!(!seqs.is_empty(), "no empty segment");
                prop_assert!(seqs.len() as u32 <= cfg.max_frames, "duration cap");
                prop_assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "contiguous frames");
                for s in seqs { prop_assert!(seen.insert(*s), "frame {} emitted twice", s); }
                // No silence run of end_frames inside a segment, except at its natural end.
                let silent = |seq: &u64| probs[(*seq - 1) as usize] < cfg.end_threshold;
                let mut run_len = 0u32;
                for (i, seq) in seqs.iter().enumerate() {
                    run_len = if silent(seq) { run_len + 1 } else { 0 };
                    if run_len >= cfg.end_frames {
                        prop_assert!(i == seqs.len() - 1 && !*forced || i == seqs.len() - 1, "silence run must end the segment");
                    }
                }
            }
            // A segment only opens when start_frames consecutive loud frames exist at its onset.
            for (_, _, seqs) in &segs {
                let loud = |s: &u64| probs[(*s - 1) as usize] >= cfg.start_threshold;
                let has_onset = seqs.windows(cfg.start_frames as usize).any(|w| w.iter().all(loud));
                let first_is_continuation = seqs[0] != 1 && segs.iter().any(|(_, f, s)| *f && s.last().map(|l| l + 1) == Some(seqs[0]));
                prop_assert!(has_onset || first_is_continuation);
            }
        }
    }
}
