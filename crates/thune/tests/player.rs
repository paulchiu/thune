mod fakes;

use fakes::{FakeSpeakers, format, wait_for};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use thune::player::{Keys, Player, Setup};
use thune_engine::Tone;
use thune_synth::{Key, Phase, Profile};

const LINGER: Duration = Duration::from_millis(500);
const TONE: Tone = Tone {
    profile: Profile::Click,
    variation: 0.0,
    reverb: true,
};

fn start(speakers: &FakeSpeakers) -> (Player, Keys) {
    let setup = Setup {
        tone: TONE,
        volume: 1.0,
        linger: LINGER,
    };
    let (player, keys) = Player::start(speakers.clone(), setup);
    let has_device = speakers.hardware().device.is_some();
    wait_for("the stream to open", || {
        player.status().is_some() == has_device
    });
    (player, keys)
}

/// The loudest sample of one fresh strike, once the speakers are awake and nothing else sounds.
fn peak_of_strike(speakers: &FakeSpeakers, keys: &mut Keys) -> f32 {
    hit(keys);
    wait_for("the speakers to be awake", || speakers.hardware().playing);
    while speakers.listen() > 0.0 {}
    hit(keys);
    speakers.listen()
}

fn hit(keys: &mut Keys) {
    keys.strike(Key::named("f").unwrap(), Phase::Down);
}

#[test]
fn a_strike_wakes_the_speakers_and_quiet_rests_them() {
    let speakers = FakeSpeakers::new();
    let (player, mut keys) = start(&speakers);
    assert!(!speakers.hardware().playing, "nothing to play yet");
    assert!(!player.status().unwrap().awake);

    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    assert!(speakers.listen() > 0.1);
    wait_for("the status", || player.status().unwrap().awake);

    let quiet_from = Instant::now();
    wait_for("the speakers to rest", || !speakers.hardware().playing);
    let lingered = quiet_from.elapsed();
    assert!(
        lingered + Duration::from_millis(100) > LINGER,
        "rested after {lingered:?}"
    );

    hit(&mut keys);
    wait_for("the speakers to wake again", || speakers.hardware().playing);
    assert!(speakers.listen() > 0.1);
}

#[test]
fn a_strike_that_lands_while_the_stream_pauses_is_still_heard() {
    let speakers = FakeSpeakers::new();
    let (_player, mut keys) = start(&speakers);
    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    speakers.listen();

    // Holding the hardware makes the pause wait here, and the strike lands during it.
    let pausing = speakers.hardware();
    thread::sleep(LINGER + Duration::from_millis(100));
    hit(&mut keys);
    drop(pausing);

    wait_for("the pause", || speakers.hardware().pauses == 1);
    wait_for("the speakers to wake again", || speakers.hardware().playing);
    assert!(speakers.listen() > 0.1);
}

#[test]
fn typing_keeps_the_speakers_awake() {
    let speakers = FakeSpeakers::new();
    let (_player, mut keys) = start(&speakers);
    for _ in 0..10 {
        hit(&mut keys);
        wait_for("the speakers to be awake", || speakers.hardware().playing);
        speakers.listen();
        thread::sleep(LINGER / 4);
    }
    assert_eq!(speakers.hardware().pauses, 0);
}

/// What one strike peaks at when a device had this rate from the start.
fn expected_peak(sample_rate: u32) -> f32 {
    let speakers = FakeSpeakers::new();
    speakers.hardware().device = Some(format("Built-in", sample_rate));
    let (_player, mut keys) = start(&speakers);
    peak_of_strike(&speakers, &mut keys)
}

#[test]
fn a_device_change_reopens_the_stream_at_the_new_rate() {
    let speakers = FakeSpeakers::new();
    let (player, mut keys) = start(&speakers);
    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);

    speakers.change_device(Some(format("Headphones", 44_100)));
    wait_for("the new device", || {
        player
            .status()
            .is_some_and(|status| status.format == format("Headphones", 44_100))
    });
    assert_eq!(peak_of_strike(&speakers, &mut keys), expected_peak(44_100));
}

#[test]
fn a_device_or_rate_change_during_a_rest_is_noticed_on_the_next_strike() {
    for changed in [format("Built-in", 96_000), format("Headphones", 48_000)] {
        let speakers = FakeSpeakers::new();
        let (player, mut keys) = start(&speakers);
        speakers.hardware().device = Some(changed.clone());

        let peak = peak_of_strike(&speakers, &mut keys);
        assert_eq!(player.status().unwrap().format, changed);
        assert_eq!(peak, expected_peak(changed.sample_rate));
    }
}

#[test]
fn speakers_that_refuse_at_first_are_tried_again_on_the_next_strike() {
    let speakers = FakeSpeakers::new();
    speakers.hardware().refusals = 2;
    let setup = Setup {
        tone: TONE,
        volume: 1.0,
        linger: LINGER,
    };
    let (player, mut keys) = Player::start(speakers.clone(), setup);
    hit(&mut keys);
    wait_for("both refusals", || speakers.hardware().refusals == 0);
    assert_eq!(player.status(), None);

    speakers.hardware().failed_starts = 1;
    hit(&mut keys);
    wait_for("the failed start", || {
        speakers.hardware().failed_starts == 0
    });
    assert!(peak_of_strike(&speakers, &mut keys) > 0.1);
}

#[test]
fn the_starting_volume_is_used() {
    let speakers = FakeSpeakers::new();
    let setup = Setup {
        tone: TONE,
        volume: 0.0,
        linger: LINGER,
    };
    let (_player, mut keys) = Player::start(speakers.clone(), setup);
    assert_eq!(peak_of_strike(&speakers, &mut keys), 0.0);
}

#[test]
fn typing_without_a_device_is_forgotten_once_one_appears() {
    let speakers = FakeSpeakers::new();
    speakers.hardware().device = None;
    let (player, mut keys) = start(&speakers);
    hit(&mut keys);
    thread::sleep(Duration::from_millis(600));
    assert_eq!(player.status(), None);

    speakers.hardware().device = Some(format("Built-in", 48_000));
    keys.strike(Key::named("space").unwrap(), Phase::Up);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    let both = speakers.listen();

    let fresh = FakeSpeakers::new();
    let (_player, mut keys) = start(&fresh);
    keys.strike(Key::named("space").unwrap(), Phase::Up);
    wait_for("the speakers to wake", || fresh.hardware().playing);
    assert_eq!(both, fresh.listen());
}

#[test]
fn volume_and_profile_can_be_set_at_rest() {
    let speakers = FakeSpeakers::new();
    let (player, mut keys) = start(&speakers);
    let click = peak_of_strike(&speakers, &mut keys);

    player.set_tone(Tone {
        profile: Profile::ThockyDeep,
        ..TONE
    });
    wait_for("the new profile", || {
        (peak_of_strike(&speakers, &mut keys) - click).abs() > 0.01
    });

    player.set_volume(0.0);
    wait_for("silence", || peak_of_strike(&speakers, &mut keys) == 0.0);
}

#[test]
fn quitting_while_the_stream_opens_does_not_hang() {
    let speakers = FakeSpeakers::new();
    let (player, _keys) = start(&speakers);
    speakers.hardware().slow_to_open = true;
    speakers.change_device(Some(format("Headphones", 48_000)));
    wait_for("the stream to start opening", || {
        speakers.hardware().opening
    });

    let (done, quit) = mpsc::channel();
    thread::spawn(move || {
        drop(player);
        let _ = done.send(());
    });
    assert!(
        quit.recv_timeout(Duration::from_secs(2)).is_ok(),
        "still running"
    );
}

#[test]
fn sounds_cut_off_by_a_lost_device_do_not_come_back_with_it() {
    let speakers = FakeSpeakers::new();
    let (player, mut keys) = start(&speakers);
    for _ in 0..8 {
        hit(&mut keys);
    }
    wait_for("the speakers to wake", || speakers.hardware().playing);
    speakers
        .hardware()
        .mixer
        .as_mut()
        .unwrap()
        .mix(&mut [0.0; 256], 2);
    speakers.change_device(None);
    wait_for("the device to go", || player.status().is_none());

    speakers.change_device(Some(format("Built-in", 48_000)));
    keys.strike(Key::named("space").unwrap(), Phase::Up);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    let returned = speakers.listen();

    let fresh = FakeSpeakers::new();
    let (_player, mut keys) = start(&fresh);
    keys.strike(Key::named("space").unwrap(), Phase::Up);
    wait_for("the speakers to wake", || fresh.hardware().playing);
    assert_eq!(returned, fresh.listen());
}

#[test]
fn a_long_spell_without_a_device_does_not_use_up_the_queue() {
    let speakers = FakeSpeakers::new();
    speakers.hardware().device = None;
    let (_player, mut keys) = start(&speakers);
    for _ in 0..200 {
        hit(&mut keys);
    }
    thread::sleep(Duration::from_millis(600));

    speakers.hardware().device = Some(format("Built-in", 48_000));
    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    assert!(speakers.listen() > 0.1);
}

#[test]
fn a_sample_rate_change_while_typing_is_noticed_within_seconds() {
    let speakers = FakeSpeakers::new();
    let (_player, mut keys) = start(&speakers);
    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);

    speakers.hardware().device = Some(format("Built-in", 96_000));
    wait_for("the new rate", || {
        hit(&mut keys);
        speakers.hardware().opened.last() == Some(&format("Built-in", 96_000))
    });
    assert_eq!(speakers.hardware().pauses, 0);
}
