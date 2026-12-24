//! Decides whether a key should be heard right now.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::bell::Bell;

/// Stays silent in muted apps and on calls.
///
/// Asking about the microphone is slow, so a thread does it, and only while keys are arriving.
/// The first key after a call starts may therefore still be heard.
pub struct Gate {
    shared: Arc<Shared>,
    started: Instant,
    every: Duration,
    checker: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    muted_app_in_front: AtomicBool,
    mute_on_calls: AtomicBool,
    on_call: AtomicBool,
    /// When the microphone may next be checked, in milliseconds since the gate started.
    next_check: AtomicU64,
    quit: AtomicBool,
    bell: Bell,
}

impl Gate {
    /// Checks the microphone no more often than `every`.
    pub fn new(microphone_in_use: impl Fn() -> bool + Send + 'static, every: Duration) -> Self {
        let shared = Arc::<Shared>::default();
        let checker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                loop {
                    shared.bell.wait(None);
                    if shared.quit.load(SeqCst) {
                        return;
                    }
                    shared.on_call.store(microphone_in_use(), SeqCst);
                }
            })
        };
        Self {
            shared,
            started: Instant::now(),
            every,
            checker: Some(checker),
        }
    }

    /// Whether to play the key that has just been pressed.
    pub fn admits(&self) -> bool {
        if self.shared.muted_app_in_front.load(SeqCst) {
            return false;
        }
        if !self.shared.mute_on_calls.load(SeqCst) {
            return true;
        }
        let now = self.started.elapsed();
        if now.as_millis() as u64 >= self.shared.next_check.load(SeqCst) {
            self.shared
                .next_check
                .store((now + self.every).as_millis() as u64, SeqCst);
            self.shared.bell.ring();
        }
        !self.shared.on_call.load(SeqCst)
    }

    pub fn mute_on_calls(&self, mute: bool) {
        self.shared.mute_on_calls.store(mute, SeqCst);
    }

    /// Tells the gate whether the app now in front is a muted one.
    pub fn mute_front_app(&self, mute: bool) {
        self.shared.muted_app_in_front.store(mute, SeqCst);
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.shared.quit.store(true, SeqCst);
        self.shared.bell.ring();
        if let Some(checker) = self.checker.take() {
            let _ = checker.join();
        }
    }
}
