//! FrameRing behaves like a bounded VecDeque that drops the oldest (Property 8),
//! and the capture-callback path never allocates (Requirement 3.5).

use openkinetic_lib::audio::{raw_channel, AudioFrame, FrameRing, FRAME_SAMPLES, RAW_BLOCK_SAMPLES};
use proptest::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Instant;

struct CountingAlloc;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNTING.with(|c| {
            if c.get() {
                ALLOCS.with(|a| a.set(a.get() + 1));
            }
        });
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static A: CountingAlloc = CountingAlloc;

fn count_allocs<R>(f: impl FnOnce() -> R) -> (R, usize) {
    ALLOCS.with(|a| a.set(0));
    COUNTING.with(|c| c.set(true));
    let r = f();
    COUNTING.with(|c| c.set(false));
    (r, ALLOCS.with(|a| a.get()))
}

fn frame(seq: u64) -> AudioFrame {
    AudioFrame { samples: [0.0; FRAME_SAMPLES], seq, captured_at: Instant::now() }
}

#[derive(Debug, Clone)]
enum Op {
    Push,
    Pop,
}

proptest! {
    #[test]
    fn ring_matches_vecdeque_model(cap in 1usize..16, ops in proptest::collection::vec(prop_oneof![Just(Op::Push), Just(Op::Pop)], 0..200)) {
        let ring = FrameRing::new(cap);
        let mut model: VecDeque<u64> = VecDeque::new();
        let mut model_dropped = 0u64;
        let mut next = 0u64;
        for op in ops {
            match op {
                Op::Push => {
                    next += 1;
                    ring.push(frame(next));
                    if model.len() == cap {
                        model.pop_front();
                        model_dropped += 1;
                    }
                    model.push_back(next);
                }
                Op::Pop => {
                    prop_assert_eq!(ring.pop().map(|f| f.seq), model.pop_front());
                }
            }
        }
        prop_assert_eq!(ring.dropped_frames(), model_dropped);
        while let Some(expected) = model.pop_front() {
            prop_assert_eq!(ring.pop().map(|f| f.seq), Some(expected));
        }
        prop_assert!(ring.pop().is_none());
    }
}

#[test]
fn counter_detects_allocation() {
    let (_, n) = count_allocs(|| std::hint::black_box(vec![1u8; 64]));
    assert!(n > 0, "the counting allocator must see a Vec allocation");
}

#[test]
fn callback_push_does_not_allocate() {
    let (producer, consumer) = raw_channel(8);
    let ring = FrameRing::new(8);
    let data = vec![0.25f32; RAW_BLOCK_SAMPLES * 2 + 100];
    let frames: Vec<AudioFrame> = (1..=40).map(frame).collect();

    // Warm up: first pushes may touch lazily initialised state.
    producer.push_slice(&data);
    while consumer.pop().is_some() {}

    let (_, raw_allocs) = count_allocs(|| {
        for _ in 0..100 {
            producer.push_slice(&data);
        }
    });
    assert_eq!(raw_allocs, 0, "RawProducer::push_slice must not allocate");

    let (_, ring_allocs) = count_allocs(|| {
        for f in frames {
            ring.push(f);
        }
    });
    assert_eq!(ring_allocs, 0, "FrameRing::push must not allocate");
    assert!(consumer.dropped_blocks() > 0);
    assert!(ring.dropped_frames() > 0);
}
