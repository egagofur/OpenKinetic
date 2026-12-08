//! WER, CER, percentiles and text normalisation for the benchmark (Requirement 8.2, 8.3).

/// Lowercases, turns punctuation into spaces and collapses whitespace. Idempotent.
pub fn normalize(text: &str) -> String {
    let spaced: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn edit_distance<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(x != y);
            cur.push(sub.min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

fn rate<T: PartialEq>(reference: &[T], hypothesis: &[T]) -> f64 {
    if reference.is_empty() {
        return if hypothesis.is_empty() { 0.0 } else { 1.0 };
    }
    edit_distance(reference, hypothesis) as f64 / reference.len() as f64
}

/// Word error rate after normalisation. Can exceed 1.0 when the hypothesis has many insertions.
pub fn wer(reference: &str, hypothesis: &str) -> f64 {
    let (r, h) = (normalize(reference), normalize(hypothesis));
    let r: Vec<&str> = r.split(' ').filter(|w| !w.is_empty()).collect();
    let h: Vec<&str> = h.split(' ').filter(|w| !w.is_empty()).collect();
    rate(&r, &h)
}

/// Character error rate after normalisation (spaces count as characters).
pub fn cer(reference: &str, hypothesis: &str) -> f64 {
    let r: Vec<char> = normalize(reference).chars().collect();
    let h: Vec<char> = normalize(hypothesis).chars().collect();
    rate(&r, &h)
}

/// Nearest-rank percentile: the smallest value with at least `p` percent of the samples at or below it.
/// `p` is clamped to 0..=100. Returns 0.0 for an empty slice.
pub fn percentile(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut v = samples.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).expect("no NaN samples"));
    let p = p.clamp(0.0, 100.0);
    let rank = ((p / 100.0) * v.len() as f64).ceil().max(1.0) as usize;
    v[rank.min(v.len()) - 1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn normalization_rules() {
        assert_eq!(normalize("Deploy ke  Production, sekarang!"), "deploy ke production sekarang");
        assert_eq!(normalize("Next.js, CI/CD"), "next js ci cd");
        assert_eq!(normalize("  "), "");
    }

    #[test]
    fn wer_cer_known_values() {
        assert_eq!(wer("a b c d", "a b c d"), 0.0);
        assert_eq!(wer("a b c d", "a x c d"), 0.25);
        assert_eq!(wer("a b c d", "a b c"), 0.25);
        assert_eq!(wer("a b", "a b c d"), 1.0);
        assert_eq!(wer("", ""), 0.0);
        assert_eq!(wer("", "x"), 1.0);
        assert_eq!(cer("abcd", "abxd"), 0.25);
        assert!((wer("Deploy ke production.", "deploy ke produksi") - 1.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn percentile_p50_p95_fixed_example() {
        let v: Vec<f64> = (1..=10).map(f64::from).collect();
        assert_eq!(percentile(&v, 50.0), 5.0);
        assert_eq!(percentile(&v, 95.0), 10.0);
        assert_eq!(percentile(&v, 0.0), 1.0);
        assert_eq!(percentile(&v, 100.0), 10.0);
        let w = [30.0, 10.0, 20.0];
        assert_eq!(percentile(&w, 50.0), 20.0);
        assert_eq!(percentile(&[7.0], 95.0), 7.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }

    proptest! {
        #[test]
        fn normalization_is_idempotent_and_self_wer_is_zero(s in "\\PC{0,60}") {
            let n = normalize(&s);
            prop_assert_eq!(normalize(&n), n.clone());
            prop_assert_eq!(wer(&s, &s), 0.0);
            prop_assert_eq!(cer(&s, &s), 0.0);
            prop_assert_eq!(wer(&s, &n), 0.0, "normalisation never changes the score");
        }

        #[test]
        fn percentile_is_a_member_and_monotonic(v in proptest::collection::vec(0.0f64..1000.0, 1..50), p in 0.0f64..100.0) {
            let x = percentile(&v, p);
            prop_assert!(v.contains(&x));
            prop_assert!(percentile(&v, 50.0) <= percentile(&v, 95.0));
        }
    }
}
