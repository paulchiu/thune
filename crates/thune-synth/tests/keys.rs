use std::collections::HashSet;
use thune_synth::{Key, Phase, Press, Profile, Sound, render};

fn press(key: Key) -> Press {
    Press {
        key,
        phase: Phase::Down,
        seed: 7,
        force: 0.6,
        variation: 1.0,
        reverb: true,
        sample_rate: 48_000,
    }
}

#[test]
fn keys_outside_the_main_block_are_on_the_board() {
    let names = "escape f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 f11 f12 f13 f14 f15 f16 f17 f18 f19 f20 \
        fn control option command rcommand roption rcontrol section left right up down \
        insert delete home end pageup pagedown clear pad= pad/ pad* pad- pad+ pad. padenter \
        pad0 pad1 pad2 pad3 pad4 pad5 pad6 pad7 pad8 pad9";
    for name in names.split_whitespace() {
        assert!(Key::named(name).is_some(), "{name} is missing");
    }
}

#[test]
fn every_key_has_its_own_audible_sounds() {
    let mut seen = HashSet::new();
    for key in Key::all() {
        for phase in [Phase::Down, Phase::Up] {
            let sound = render(
                Profile::Creamy,
                &Press {
                    phase,
                    ..press(key)
                },
            );
            let peak = sound
                .left
                .iter()
                .chain(&sound.right)
                .fold(0.0, |peak: f32, x| peak.max(x.abs()));
            assert!(
                (0.01..1.0).contains(&peak),
                "key {} {phase:?} peaks at {peak}",
                key.index()
            );
            let bits: Vec<u32> = sound.left.iter().map(|x| x.to_bits()).collect();
            assert!(
                seen.insert(bits),
                "key {} {phase:?} is not unique",
                key.index()
            );
        }
    }
}

/// How far right a key is heard: the right channel's loudness over the left's.
fn balance(name: &str) -> f32 {
    let sound = render(Profile::Click, &press(Key::named(name).unwrap()));
    let start = |channel: &[f32]| channel[..96].iter().map(|x| x * x).sum::<f32>();
    start(&sound.right) / start(&sound.left)
}

#[test]
fn keys_are_heard_from_left_to_right() {
    let rows = [
        "escape f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 f11 f12 f13 f14 f15 f16 f17 f18 f19 f20",
        "fn control option command space rcommand roption rcontrol left down right pad0 pad. padenter",
        "backspace insert home pageup clear pad= pad/ pad*",
        "\\ delete end pagedown pad7 pad8 pad9 pad-",
        "enter pad4 pad5 pad6 pad+",
        "shift section z",
        "rshift up pad1 pad2 pad3",
    ];
    for row in rows {
        let balances: Vec<f32> = row.split_whitespace().map(balance).collect();
        assert!(balances.is_sorted_by(|a, b| a < b), "{row}: {balances:?}");
    }
}

#[test]
fn the_same_press_always_sounds_the_same() {
    let press = press(Key::named("g").unwrap());
    assert_eq!(
        render(Profile::Marbly, &press),
        render(Profile::Marbly, &press)
    );
}

#[test]
fn a_different_seed_gives_a_different_press() {
    let press = press(Key::named("g").unwrap());
    let other = Press { seed: 8, ..press };
    assert_ne!(
        render(Profile::Marbly, &press),
        render(Profile::Marbly, &other)
    );
}

#[test]
fn debug_output_does_not_reveal_the_key() {
    let shown = ["a", "space"].map(|name| format!("{:?}", press(Key::named(name).unwrap())));
    assert_eq!(shown[0], shown[1]);
}

#[test]
fn without_reverb_only_the_direct_sound_is_left() {
    for profile in Profile::ALL {
        for phase in [Phase::Down, Phase::Up] {
            let wet = press(Key::named("a").unwrap());
            let wet = Press { phase, ..wet };
            let dry = Press {
                reverb: false,
                ..wet
            };
            let [wet, dry] = [wet, dry].map(|press| render(profile, &press));

            // The first echo arrives after 1.8 ms.
            assert_eq!(dry.left[..86], wet.left[..86]);
            assert_eq!(dry.right[..86], wet.right[..86]);

            // It rings on for more than 50 ms, in a sound of the usual length.
            let end = dry.left.iter().rposition(|x| *x != 0.0).unwrap();
            assert!(end > 2_400, "{profile:?} {phase:?} ends at {end}");
            assert_eq!(dry.left.len(), wet.left.len());

            // Echoes spread around the room. The direct sound comes from one place.
            let is_one_place = |sound: &Sound| {
                let loudest = (0..sound.left.len())
                    .max_by(|&a, &b| sound.left[a].abs().total_cmp(&sound.left[b].abs()))
                    .unwrap();
                let balance = sound.right[loudest] / sound.left[loudest];
                let mut frames = sound.left.iter().zip(&sound.right);
                frames.all(|(left, right)| (right - left * balance).abs() < 1e-6)
            };
            assert!(is_one_place(&dry), "{profile:?} {phase:?} still echoes");
            assert!(!is_one_place(&wet), "{profile:?} {phase:?} has no echoes");
        }
    }
}
