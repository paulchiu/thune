use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
use thune::{
    gate::Gate,
    listener::Deaf,
    notice::{Situation, notice},
};

const EVERY: Duration = Duration::from_millis(100);

struct Microphone {
    in_use: AtomicBool,
    checks: AtomicUsize,
}

fn gate(in_use: bool) -> (Gate, Arc<Microphone>) {
    let microphone = Arc::new(Microphone {
        in_use: AtomicBool::new(in_use),
        checks: AtomicUsize::new(0),
    });
    let checked = Arc::clone(&microphone);
    let check = move || {
        checked.checks.fetch_add(1, SeqCst);
        checked.in_use.load(SeqCst)
    };
    (Gate::new(check, EVERY), microphone)
}

/// Types until the gate answers as wanted.
fn type_until(gate: &Gate, admitted: bool) {
    let start = Instant::now();
    while gate.admits() != admitted {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "never became {admitted}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_call_mutes_typing_until_it_ends() {
    let (gate, microphone) = gate(true);
    gate.mute_on_calls(true);
    type_until(&gate, false);
    microphone.in_use.store(false, SeqCst);
    type_until(&gate, true);
}

#[test]
fn the_call_rule_can_be_turned_off() {
    let (gate, microphone) = gate(true);
    gate.mute_on_calls(true);
    type_until(&gate, false);
    gate.mute_on_calls(false);
    assert!(gate.admits());

    thread::sleep(2 * EVERY);
    let checks = microphone.checks.load(SeqCst);
    assert!(gate.admits());
    thread::sleep(EVERY);
    assert_eq!(
        microphone.checks.load(SeqCst),
        checks,
        "the microphone was checked for nothing"
    );
}

#[test]
fn a_muted_app_in_front_is_silent_at_once() {
    let (gate, _) = gate(false);
    assert!(gate.admits());
    gate.mute_front_app(true);
    assert!(!gate.admits());
    gate.mute_front_app(false);
    assert!(gate.admits());
}

#[test]
fn the_microphone_is_checked_only_while_typing_and_not_for_every_key() {
    let (gate, microphone) = gate(false);
    gate.mute_on_calls(true);
    thread::sleep(3 * EVERY);
    assert_eq!(
        microphone.checks.load(SeqCst),
        0,
        "checked with nobody typing"
    );

    let start = Instant::now();
    let mut keys = 0;
    while start.elapsed() < 5 * EVERY {
        gate.admits();
        keys += 1;
        thread::sleep(Duration::from_millis(5));
    }
    let checks = microphone.checks.load(SeqCst);
    assert!((1..=6).contains(&checks), "{checks} checks for {keys} keys");
}

#[test]
fn the_menu_says_why_it_is_silent_most_useful_reason_first() {
    let fine = Situation {
        on: true,
        ..Situation::default()
    };
    assert_eq!(notice(&fine), None);

    let on_call = Situation {
        on_call: true,
        muted_app: Some("Notes".into()),
        ..fine.clone()
    };
    let secure = Situation {
        secure_input: true,
        ..on_call.clone()
    };
    let deaf = Situation {
        deaf: Some(Deaf::NotAllowed),
        ..secure.clone()
    };
    let off = Situation {
        on: false,
        ..deaf.clone()
    };
    let in_app = Situation {
        on_call: false,
        ..on_call.clone()
    };
    let cases = [
        (off, None),
        (deaf, Some("Input Monitoring is off")),
        (secure, Some("Paused: secure input is on")),
        (on_call, Some("Muted: the microphone is in use")),
        (in_app, Some("Muted in Notes")),
    ];
    for (situation, expected) in cases {
        assert_eq!(notice(&situation).as_deref(), expected);
    }
}
