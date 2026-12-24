//! Proves that mixing never touches the heap, by counting every allocation and free on this thread.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    time::Instant,
};
use thune_engine::{Bank, Strike, connect};
use thune_synth::{Key, Phase, Profile};

thread_local!(static HEAP_CALLS: Cell<usize> = const { Cell::new(0) });

struct Counting;

fn count() {
    let _ = HEAP_CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

// SAFETY: every call is passed straight on to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count();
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
fn mixing_never_uses_the_heap_even_while_the_profile_changes() {
    assert!(
        heap_calls(|| drop(Box::new(1))) > 0,
        "the counter must work"
    );

    let mut banks: Vec<Bank> = (0..12)
        .map(|i| Bank::load(Profile::ALL[i % 6], 1.0, 48_000))
        .collect();
    let (mut striker, mut remote, mut mixer) = connect(banks.pop().unwrap());
    let keys: Vec<Key> = Key::all().collect();
    let mut block = [0.0; 256];

    for (round, bank) in banks.into_iter().enumerate() {
        remote.load(bank);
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
}
