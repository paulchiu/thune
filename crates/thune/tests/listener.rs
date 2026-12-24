//! Every event here is made up and handed straight to the listener. Nothing is posted to macOS,
//! and no event tap is created.

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventType};
use std::collections::HashSet;
use thune::listener::{LISTENS_FOR, sound_of};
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
    // Codes from Apple's Events.h, which number positions on an ANSI board.
    #[rustfmt::skip]
    let expected = [
        (0x00, "a"), (0x03, "f"), (0x0C, "q"), (0x12, "1"), (0x1D, "0"), (0x2B, ","), (0x32, "`"),
        (0x24, "enter"), (0x30, "tab"), (0x31, "space"), (0x33, "backspace"), (0x35, "escape"),
        (0x7A, "f1"), (0x6F, "f12"), (0x5A, "f20"), (0x0A, "section"), (0x75, "delete"),
        (0x7B, "left"), (0x7C, "right"), (0x7D, "down"), (0x7E, "up"),
        (0x52, "pad0"), (0x5C, "pad9"), (0x4C, "padenter"), (0x47, "clear"),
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
