use std::collections::HashSet;
use thune_synth::{Key, Phase, Press, Profile, render};

fn press(key: Key) -> Press {
    Press {
        key,
        phase: Phase::Down,
        seed: 7,
        force: 0.6,
        variation: 1.0,
        sample_rate: 48_000,
    }
}

#[test]
fn keys_outside_the_main_block_are_on_the_board() {
    let names = [
        "escape", "f1", "f12", "f13", "f20", "fn", "control", "option", "command", "rcommand",
        "roption", "rcontrol", "left", "right", "up", "down", "home", "end", "pageup", "pagedown",
        "delete", "insert", "section", "pad0", "pad9", "pad.", "pad+", "padenter", "clear",
    ];
    for name in names {
        assert!(Key::named(name).is_some(), "{name} is missing");
    }
}

#[test]
fn every_key_has_its_own_audible_sound() {
    let mut seen = HashSet::new();
    for key in Key::all() {
        let sound = render(Profile::Creamy, &press(key));
        let peak = sound
            .left
            .iter()
            .chain(&sound.right)
            .fold(0.0, |peak: f32, x| peak.max(x.abs()));
        assert!(
            (0.02..1.0).contains(&peak),
            "key {} peaks at {peak}",
            key.index()
        );
        let bits: Vec<u32> = sound.left.iter().map(|x| x.to_bits()).collect();
        assert!(
            seen.insert(bits),
            "key {} sounds the same as another key",
            key.index()
        );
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
