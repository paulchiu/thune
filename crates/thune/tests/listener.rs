//! Every event here is made up and handed straight to the listener. Nothing is posted to macOS,
//! and no event tap is created.

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventType};
use std::collections::HashSet;
use thune::listener::{LISTENS_FOR, sound_of, was_disabled};
use thune_synth::{Key, Phase};

fn event(code: u16, flags: u64) -> CFRetained<CGEvent> {
    let event = CGEvent::new_keyboard_event(None, code, true).unwrap();
    CGEvent::set_flags(Some(&event), CGEventFlags(flags));
    event
}

fn sound(code: u16, kind: CGEventType) -> Option<(Key, Phase)> {
    sound_of(kind, &event(code, 0))
}

fn named(name: &str) -> Key {
    Key::named(name).unwrap()
}

#[test]
fn keys_going_down_and_up_make_their_own_sounds() {
    // Every code in Apple's Events.h except modifiers and volume, by position on an ANSI board.
    #[rustfmt::skip]
    let expected = [
        (0x00, "a"), (0x01, "s"), (0x02, "d"), (0x03, "f"), (0x04, "h"), (0x05, "g"), (0x06, "z"),
        (0x07, "x"), (0x08, "c"), (0x09, "v"), (0x0A, "section"), (0x0B, "b"), (0x0C, "q"),
        (0x0D, "w"), (0x0E, "e"), (0x0F, "r"), (0x10, "y"), (0x11, "t"), (0x12, "1"), (0x13, "2"),
        (0x14, "3"), (0x15, "4"), (0x16, "6"), (0x17, "5"), (0x18, "="), (0x19, "9"), (0x1A, "7"),
        (0x1B, "-"), (0x1C, "8"), (0x1D, "0"), (0x1E, "]"), (0x1F, "o"), (0x20, "u"), (0x21, "["),
        (0x22, "i"), (0x23, "p"), (0x24, "enter"), (0x25, "l"), (0x26, "j"), (0x27, "'"),
        (0x28, "k"), (0x29, ";"), (0x2A, "\\"), (0x2B, ","), (0x2C, "/"), (0x2D, "n"), (0x2E, "m"),
        (0x2F, "."), (0x30, "tab"), (0x31, "space"), (0x32, "`"), (0x33, "backspace"),
        (0x35, "escape"), (0x40, "f17"), (0x41, "pad."), (0x43, "pad*"), (0x45, "pad+"),
        (0x47, "clear"), (0x4B, "pad/"), (0x4C, "padenter"), (0x4E, "pad-"), (0x4F, "f18"),
        (0x50, "f19"), (0x51, "pad="), (0x52, "pad0"), (0x53, "pad1"), (0x54, "pad2"),
        (0x55, "pad3"), (0x56, "pad4"), (0x57, "pad5"), (0x58, "pad6"), (0x59, "pad7"),
        (0x5A, "f20"), (0x5B, "pad8"), (0x5C, "pad9"), (0x60, "f5"), (0x61, "f6"), (0x62, "f7"),
        (0x63, "f3"), (0x64, "f8"), (0x65, "f9"), (0x67, "f11"), (0x69, "f13"), (0x6A, "f16"),
        (0x6B, "f14"), (0x6D, "f10"), (0x6F, "f12"), (0x71, "f15"), (0x72, "insert"),
        (0x73, "home"), (0x74, "pageup"), (0x75, "delete"), (0x76, "f4"), (0x77, "end"),
        (0x78, "f2"), (0x79, "pagedown"), (0x7A, "f1"), (0x7B, "left"), (0x7C, "right"),
        (0x7D, "down"), (0x7E, "up"),
    ];
    for (code, name) in expected {
        assert!(
            sound(code, CGEventType::KeyDown) == Some((named(name), Phase::Down)),
            "{name}"
        );
        assert!(
            sound(code, CGEventType::KeyUp) == Some((named(name), Phase::Up)),
            "{name}"
        );
    }
}

#[test]
fn keys_without_a_place_on_the_board_still_sound() {
    // Yen, underscore, keypad comma, eisu and kana on a Japanese board.
    for code in [0x5D, 0x5E, 0x5F, 0x66, 0x68] {
        assert!(
            sound(code, CGEventType::KeyDown).is_some(),
            "code {code:#x}"
        );
    }
}

#[test]
fn special_functions_on_the_top_row_sound_like_the_keys_they_are_on() {
    // Mission Control, Launchpad, Spotlight, dictation and focus on Apple keyboards.
    for (code, name) in [
        (0xA0, "f3"),
        (0x83, "f4"),
        (0xB1, "f4"),
        (0xB0, "f5"),
        (0xB2, "f6"),
    ] {
        assert!(
            sound(code, CGEventType::KeyDown) == Some((named(name), Phase::Down)),
            "{name}"
        );
    }
}

#[test]
fn both_ways_macos_disables_a_tap_are_recognised() {
    assert!(was_disabled(CGEventType::TapDisabledByTimeout));
    assert!(was_disabled(CGEventType::TapDisabledByUserInput));
    assert!(!was_disabled(CGEventType::KeyDown));
}

#[test]
fn a_modifier_change_from_an_ordinary_key_is_silent() {
    assert_eq!(sound(0x00, CGEventType::FlagsChanged), None);
}

#[test]
fn every_key_on_the_board_can_be_reached() {
    let ordinary = (0..128).filter(|code| !(0x36..=0x3F).contains(code));
    let modifiers = 0x36..=0x3F;
    let reached: HashSet<Key> = ordinary
        .filter_map(|code| sound(code, CGEventType::KeyDown))
        .chain(modifiers.filter_map(|code| sound(code, CGEventType::FlagsChanged)))
        .map(|(key, _)| key)
        .collect();
    let missing: Vec<usize> = Key::all()
        .filter(|key| !reached.contains(key))
        .map(Key::index)
        .collect();
    assert!(missing.is_empty(), "keys {missing:?} have no code");
}

#[test]
fn holding_a_key_down_makes_one_sound() {
    let held = event(0x03, 0);
    CGEvent::set_integer_value_field(Some(&held), CGEventField::KeyboardEventAutorepeat, 1);
    assert_eq!(sound_of(CGEventType::KeyDown, &held), None);
}

#[test]
fn left_and_right_modifiers_go_down_and_up_separately() {
    // Code, the flag for that side, and the flag for either side, from IOLLEvent.h.
    let modifiers = [
        ("control", 0x3B, 0x1, 0x4_0000),
        ("rcontrol", 0x3E, 0x2000, 0x4_0000),
        ("shift", 0x38, 0x2, 0x2_0000),
        ("rshift", 0x3C, 0x4, 0x2_0000),
        ("option", 0x3A, 0x20, 0x8_0000),
        ("roption", 0x3D, 0x40, 0x8_0000),
        ("command", 0x37, 0x8, 0x10_0000),
        ("rcommand", 0x36, 0x10, 0x10_0000),
        ("fn", 0x3F, 0x80_0000, 0x80_0000),
    ];
    for (name, code, own, either) in modifiers {
        let changed = |flags| sound_of(CGEventType::FlagsChanged, &event(code, flags));
        assert!(
            changed(own | either) == Some((named(name), Phase::Down)),
            "{name} down"
        );
        assert!(changed(0) == Some((named(name), Phase::Up)), "{name} up");
        if own != either {
            // The other side of the pair is still held.
            assert!(
                changed(either) == Some((named(name), Phase::Up)),
                "{name} up alone"
            );
        }
    }
}

#[test]
fn caps_lock_makes_one_sound_per_press() {
    for flags in [0x1_0000, 0] {
        let sound = sound_of(CGEventType::FlagsChanged, &event(0x39, flags));
        assert!(sound == Some((named("caps"), Phase::Down)));
    }
}

#[test]
fn codes_that_are_not_keys_are_silent() {
    // The globe key sends 0xB3 as well as its own modifier change.
    for code in [0x80, 0xB3, 0xFFFF] {
        assert_eq!(sound(code, CGEventType::KeyDown), None);
    }
}

#[test]
fn only_key_and_modifier_events_are_asked_for() {
    // Bits 10, 11 and 12 are key-down, key-up and flags-changed.
    assert_eq!(LISTENS_FOR, 0b1_1100_0000_0000);
    assert_eq!(sound(0x00, CGEventType::LeftMouseDown), None);
}
