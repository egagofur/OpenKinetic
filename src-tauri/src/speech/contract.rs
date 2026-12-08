//! Behavioural contract every `SpeechEngine` must satisfy (Requirement 5.1 to 5.3, Property 11).

use std::time::Instant;

use super::{SegmentId, SpeechEngine};
use crate::audio::{AudioFrame, FRAME_SAMPLES};

#[derive(Debug, PartialEq, Eq)]
pub struct ContractViolation(pub String);

fn frame(seq: u64) -> AudioFrame {
    AudioFrame { samples: [0.0; FRAME_SAMPLES], seq, captured_at: Instant::now() }
}

fn fail<T>(msg: impl Into<String>) -> Result<T, ContractViolation> {
    Err(ContractViolation(msg.into()))
}

/// Drives `engine` through the given segments `(id, frame_count)` and checks the contract:
/// ids match, revisions start at 1 and rise by at least 1, exactly one final with the highest revision,
/// tokens are non-blank with `start_ms <= end_ms`.
pub fn check_engine_contract(engine: &mut dyn SpeechEngine, segments: &[(SegmentId, u32)]) -> Result<(), ContractViolation> {
    let mut seq = 0u64;
    for (id, frames) in segments {
        if let Err(e) = engine.begin_segment(*id) {
            return fail(format!("begin_segment failed: {e}"));
        }
        let mut seen: Vec<(u32, bool)> = Vec::new();
        let check = |h: &super::Hypothesis, seen: &mut Vec<(u32, bool)>| -> Result<(), ContractViolation> {
            if h.segment_id != *id {
                return fail(format!("hypothesis for {:?} returned while handling {:?}", h.segment_id, id));
            }
            if h.revision == 0 {
                return fail("revision must start at 1");
            }
            if let Some((prev, _)) = seen.last() {
                if h.revision <= *prev {
                    return fail(format!("revision {} does not exceed previous {}", h.revision, prev));
                }
            }
            for t in &h.tokens {
                if t.is_blank() {
                    return fail("blank token");
                }
                if t.start_ms > t.end_ms {
                    return fail(format!("token start {} after end {}", t.start_ms, t.end_ms));
                }
            }
            seen.push((h.revision, h.is_final));
            Ok(())
        };
        for _ in 0..*frames {
            seq += 1;
            match engine.push_frame(*id, &frame(seq)) {
                Ok(Some(h)) => {
                    if h.is_final {
                        return fail("push_frame returned a final hypothesis");
                    }
                    check(&h, &mut seen)?;
                }
                Ok(None) => {}
                Err(e) => return fail(format!("push_frame failed: {e}")),
            }
        }
        match engine.end_segment(*id) {
            Ok(h) => {
                if !h.is_final {
                    return fail("end_segment must return a final hypothesis");
                }
                check(&h, &mut seen)?;
            }
            Err(e) => return fail(format!("end_segment failed: {e}")),
        }
        let finals = seen.iter().filter(|(_, f)| *f).count();
        if finals != 1 || seen.last().map(|(_, f)| *f) != Some(true) {
            return fail(format!("segment {:?} must end with exactly one final, saw {seen:?}", id));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::mock::{deploy_script, MockEngine, MockScript};
    use crate::speech::{Hypothesis, SpeechError, TimestampQuality, Token};

    #[test]
    fn mock_engine_satisfies_contract() {
        let mut e = MockEngine::new(deploy_script(), 16);
        let segs = [(SegmentId(1), 40), (SegmentId(2), 5), (SegmentId(3), 100)];
        assert_eq!(check_engine_contract(&mut e, &segs), Ok(()));
    }

    #[test]
    fn mock_engine_with_no_partials_still_gives_one_final() {
        let mut e = MockEngine::new(MockScript { partials: vec![], final_words: vec![("halo", 0, 300)] }, 16);
        assert_eq!(check_engine_contract(&mut e, &[(SegmentId(1), 50)]), Ok(()));
    }

    struct Bad(&'static str);
    impl SpeechEngine for Bad {
        fn name(&self) -> &'static str {
            "bad"
        }
        fn begin_segment(&mut self, _: SegmentId) -> Result<(), SpeechError> {
            Ok(())
        }
        fn push_frame(&mut self, id: SegmentId, _: &AudioFrame) -> Result<Option<Hypothesis>, SpeechError> {
            let (rev, tokens) = match self.0 {
                "revision_goes_back" => (1, vec![Token::new("a", 0, 1)]),
                _ => (1, vec![Token::new("a", 0, 1)]),
            };
            Ok(Some(Hypothesis { segment_id: id, revision: rev, is_final: false, tokens, timestamp_quality: TimestampQuality::Word }))
        }
        fn end_segment(&mut self, id: SegmentId) -> Result<Hypothesis, SpeechError> {
            let tokens = match self.0 {
                "blank_token" => vec![Token::new(" ", 0, 1)],
                "backwards_time" => vec![Token::new("a", 5, 1)],
                _ => vec![Token::new("a", 0, 1)],
            };
            let revision = if self.0 == "revision_goes_back" { 1 } else { 9 };
            Ok(Hypothesis { segment_id: id, revision, is_final: true, tokens, timestamp_quality: TimestampQuality::Word })
        }
        fn abort_segment(&mut self, _: SegmentId) {}
    }

    #[test]
    fn contract_check_catches_violations() {
        for case in ["revision_goes_back", "blank_token", "backwards_time"] {
            let frames = if case == "revision_goes_back" { 2 } else { 0 };
            let r = check_engine_contract(&mut Bad(case), &[(SegmentId(1), frames)]);
            assert!(r.is_err(), "{case} must be rejected");
        }
    }
}
