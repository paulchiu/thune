use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
use thune::settings::{AppName, Settings};
use thune_synth::Profile;

/// A path in a folder of its own that doesn't exist yet.
fn fresh_path() -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let folder = format!(
        "thune-test-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    );
    std::env::temp_dir().join(folder).join("settings.json")
}

fn load(text: &str) -> Settings {
    let path = fresh_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    Settings::load(&path)
}

#[test]
fn choices_are_still_there_after_a_restart() {
    let chosen = Settings {
        on: false,
        profile: Profile::Marbly,
        volume: 0.25,
        variation: 0.5,
        reverb: true,
        mute_on_calls: false,
        muted_apps: vec![AppName {
            id: "com.example.app".into(),
            name: "Exämple \"App\"".into(),
        }],
    };
    let path = fresh_path();
    chosen.save(&path).unwrap();
    assert_eq!(Settings::load(&path), chosen);

    let changed = Settings {
        profile: Profile::Creamy,
        ..chosen
    };
    changed.save(&path).unwrap();
    assert_eq!(Settings::load(&path), changed);
}

#[test]
fn a_missing_or_unreadable_file_gives_the_defaults() {
    assert_eq!(Settings::load(&fresh_path()), Settings::default());
    for damaged in ["", "{", "[]", "null", "{\"volume\": "] {
        assert_eq!(load(damaged), Settings::default(), "{damaged}");
    }
}

#[test]
fn one_damaged_choice_does_not_lose_the_others() {
    let settings = load(
        r#"{"on": "maybe", "profile": "clacky", "volume": 0.2, "variation": null, "reverb": 0,
            "mute_on_calls": false, "muted_apps": [{"id": 3}, {"id": "a.b", "name": "B"}], "new": 1}"#,
    );
    let expected = Settings {
        volume: 0.2,
        mute_on_calls: false,
        muted_apps: vec![AppName {
            id: "a.b".into(),
            name: "B".into(),
        }],
        ..Settings::default()
    };
    assert_eq!(settings, expected);
}

#[test]
fn volume_and_variation_stay_in_range() {
    let settings = load(r#"{"volume": 40, "variation": -1}"#);
    assert_eq!((settings.volume, settings.variation), (1.0, 0.0));
}

#[test]
fn it_starts_on_at_a_moderate_volume_without_reverb_and_silent_on_calls() {
    let settings = Settings::default();
    assert!(!settings.reverb);
    assert!(settings.on && settings.mute_on_calls && settings.muted_apps.is_empty());
    assert!((0.3..0.9).contains(&settings.volume));
}

#[test]
fn settings_from_before_the_reverb_switch_have_it_off_and_a_saved_choice_is_kept() {
    assert!(!load(r#"{"profile": "creamy"}"#).reverb);
    assert!(load(r#"{"reverb": true}"#).reverb);
}
