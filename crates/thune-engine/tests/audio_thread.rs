//! Proves that mixing never touches the heap, by counting every allocation and free.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};
use thune_engine::{Bank, Strike, Tone, connect};
use thune_synth::{Key, Phase, Profile};

thread_local!(static HEAP_CALLS: Cell<usize> = const { Cell::new(0) });

static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn count() {
    let _ = HEAP_CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

// SAFETY: every call is passed straight on to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count();
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn heap_calls(work: impl FnOnce()) -> usize {
    let before = HEAP_CALLS.get();
    work();
    HEAP_CALLS.get() - before
}

#[test]
fn mixing_never_uses_the_heap_and_used_banks_are_freed_elsewhere() {
    assert!(
        heap_calls(|| drop(Box::new(1))) > 0,
        "the counter must work"
    );

    let load = |round: usize| {
        let tone = Tone {
            profile: Profile::ALL[round % 6],
            variation: 1.0,
            reverb: true,
        };
        Bank::load(tone, 48_000)
    };
    let first = load(0);
    let bank_bytes = first.bytes();
    assert!(LIVE_BYTES.load(Ordering::Relaxed) >= bank_bytes);

    let (mut striker, mut remote, mut mixer) = connect(first);
    let keys: Vec<Key> = Key::all().collect();
    let mut block = [0.0; 256];
    for round in 1..12 {
        remote.load(load(round));
        for i in 0..200 {
            if i % 3 == 0 {
                let key = keys[(round * 31 + i) % keys.len()];
                striker.strike(Strike {
                    key,
                    phase: Phase::Down,
                    at: Instant::now(),
                });
            }
            assert_eq!(
                heap_calls(|| mixer.mix(&mut block, 2)),
                0,
                "round {round}, block {i}"
            );
        }
    }

    remote.collect();
    let live = LIVE_BYTES.load(Ordering::Relaxed);
    assert!(
        live < 3 * bank_bytes,
        "{live} bytes still held, {bank_bytes} per bank"
    );
}
