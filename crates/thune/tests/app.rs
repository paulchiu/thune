mod fakes;

use fakes::{FakeMac, FakeSpeakers, wait_for};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};
use thune::{app::App, listener::Deaf, notice::notice, settings::AppName};
use thune_synth::Profile;

struct Rig {
    app: App,
    mac: FakeMac,
    speakers: FakeSpeakers,
    path: PathBuf,
}

impl Rig {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let folder = format!(
            "thune-app-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, SeqCst)
        );
        Self::at(
            std::env::temp_dir().join(folder).join("settings.json"),
            FakeMac::new(),
        )
    }

    fn at(path: PathBuf, mac: FakeMac) -> Self {
        let speakers = FakeSpeakers::new();
        let app = App::new(speakers.clone(), path.clone(), mac.clone());
        Self {
            app,
            mac,
            speakers,
            path,
        }
    }

    /// The sound of one key press.
    fn hear_press(&self) -> Vec<f32> {
        self.mac.press();
        wait_for("the speakers to wake", || self.speakers.hardware().playing);
        while self.speakers.listen() > 0.0 {}
        self.mac.press();
        self.speakers.hear()
    }

    /// How loud one key press is.
    fn press(&self) -> f32 {
        self.hear_press()
            .iter()
            .fold(0.0, |peak, x| peak.max(x.abs()))
    }

    fn notice(&self) -> Option<String> {
        notice(&self.app.situation())
    }
}

#[test]
fn turning_it_off_stops_listening_altogether() {
    let mut rig = Rig::new();
    assert!(rig.app.is_listening() && rig.mac.is_heard());
    assert!(rig.press() > 0.05);

    rig.app.change(|settings| settings.on = false);
    assert!(!rig.app.is_listening() && !rig.mac.is_heard());

    rig.app.change(|settings| settings.on = true);
    assert!(rig.app.is_listening());
    assert!(rig.press() > 0.05);
}

#[test]
fn choices_are_heard_on_the_next_key_and_survive_a_restart() {
    let mut rig = Rig::new();
    rig.app.change(|settings| settings.variation = 0.0);
    let before = rig.press();
    rig.app.change(|settings| settings.profile = Profile::Click);
    wait_for("the new profile", || (rig.press() - before).abs() > 0.01);
    rig.app.change(|settings| settings.volume = 0.0);
    wait_for("silence", || rig.press() == 0.0);

    let again = Rig::at(rig.path.clone(), FakeMac::new());
    assert_eq!(again.app.settings(), rig.app.settings());
    assert_eq!(again.app.settings().profile, Profile::Click);
    assert_eq!(again.press(), 0.0);
}

#[test]
fn a_saved_off_stays_off() {
    let mut rig = Rig::new();
    rig.app.change(|settings| settings.on = false);
    let mut again = Rig::at(rig.path.clone(), FakeMac::new());
    again.app.check_listening();
    assert!(!again.app.is_listening());
}

#[test]
fn it_follows_the_permission_as_it_comes_and_goes() {
    let mac = FakeMac::new();
    mac.goings().allowed = false;
    let mut rig = Rig::at(Rig::new().path, mac);
    assert!(!rig.app.is_listening());
    assert_eq!(rig.notice().as_deref(), Some("Input Monitoring is off"));

    rig.mac.goings().allowed = true;
    rig.app.check_listening();
    assert_eq!(rig.notice(), None);
    assert!(rig.press() > 0.05);

    rig.mac.goings().allowed = false;
    rig.app.check_listening();
    assert!(!rig.mac.is_heard());
    assert_eq!(rig.notice().as_deref(), Some("Input Monitoring is off"));
}

#[test]
fn a_refusal_is_not_mistaken_for_a_missing_permission() {
    let mac = FakeMac::new();
    mac.goings().refuses = true;
    let rig = Rig::at(Rig::new().path, mac);
    assert_eq!(rig.app.situation().deaf, Some(Deaf::Refused));
}

#[test]
fn a_call_is_silent_unless_that_rule_is_off() {
    let mut rig = Rig::new();
    assert!(rig.press() > 0.05);
    rig.mac.goings().microphone = true;
    wait_for("the call to be noticed", || rig.press() == 0.0);
    assert_eq!(
        rig.notice().as_deref(),
        Some("Muted: the microphone is in use")
    );

    rig.app.change(|settings| settings.mute_on_calls = false);
    assert_eq!(rig.notice(), None);
    assert!(rig.press() > 0.05);
}

#[test]
fn variation_makes_the_same_key_differ_from_press_to_press() {
    let differs = |variation| {
        let mut rig = Rig::new();
        rig.app.change(|settings| settings.variation = variation);
        // Lets the change finish loading, which happens in order.
        rig.app.change(|settings| settings.volume = 0.0);
        wait_for("the change", || rig.press() == 0.0);
        rig.app.change(|settings| settings.volume = 1.0);
        wait_for("sound", || rig.press() > 0.0);
        let first = rig.press();
        (0..8).any(|_| (rig.press() - first).abs() > 1e-4)
    };
    assert!(differs(1.0));
    assert!(!differs(0.0));
}

#[test]
fn reverb_can_be_switched_while_running_and_stays_as_chosen() {
    let mut rig = Rig::new();
    rig.app.change(|settings| settings.variation = 0.0);
    let restarted = |rig: &Rig| {
        let again = Rig::at(rig.path.clone(), FakeMac::new());
        wait_for("a sound", || again.press() > 0.0);
        again.hear_press()
    };
    let wet = restarted(&rig);
    wait_for("the variation to go", || rig.hear_press() == wet);

    rig.app.change(|settings| settings.reverb = false);
    let dry = restarted(&rig);
    assert!(dry != wet, "the restarted app still echoes");
    wait_for("the echoes to go", || rig.hear_press() == dry);

    rig.app.change(|settings| settings.reverb = true);
    wait_for("the echoes to return", || rig.hear_press() == wet);
}

#[test]
fn a_failed_save_is_mentioned() {
    let mut rig = Rig::new();
    let folder = rig.path.parent().unwrap();
    fs::write(folder, "a file where the folder should go").unwrap();
    rig.app.change(|settings| settings.volume = 0.1);
    assert_eq!(rig.notice().as_deref(), Some("Settings could not be saved"));
    fs::remove_file(folder).unwrap();
    rig.app.change(|settings| settings.volume = 0.2);
    assert_eq!(rig.notice(), None);
}

#[test]
fn a_chosen_app_is_silent_only_while_it_is_in_front() {
    let app = |id: &str| AppName {
        id: id.into(),
        name: id.to_uppercase(),
    };
    let mut rig = Rig::new();
    rig.app.front_app_changed(Some(app("notes")));
    assert!(rig.press() > 0.05);

    rig.app
        .change(|settings| settings.muted_apps.push(app("notes")));
    assert_eq!(rig.press(), 0.0);
    rig.app.front_app_changed(Some(app("mail")));
    assert!(rig.press() > 0.05);
    rig.app.front_app_changed(Some(app("notes")));
    assert_eq!(rig.press(), 0.0);
    rig.app.unmute(1);
    assert_eq!(rig.press(), 0.0);
    rig.app.unmute(0);
    assert!(rig.press() > 0.05);
}
