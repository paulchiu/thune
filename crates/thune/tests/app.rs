mod fakes;

use fakes::{FakeSpeakers, wait_for};
use std::{
    any::Any,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};
use thune::{
    app::{App, OnKey},
    settings::AppName,
};
use thune_synth::{Key, Phase, Profile};

/// Stand-in for the event tap: the test makes up the keys.
#[derive(Clone, Default)]
struct Keyboard {
    allowed: Arc<AtomicBool>,
    heard_by: Arc<Mutex<Option<OnKey>>>,
}

struct Listening(Keyboard);

impl Drop for Listening {
    fn drop(&mut self) {
        self.0.heard_by.lock().unwrap().take();
    }
}

impl Keyboard {
    fn is_heard(&self) -> bool {
        self.heard_by.lock().unwrap().is_some()
    }

    fn press(&self) {
        if let Some(on_key) = &mut *self.heard_by.lock().unwrap() {
            on_key(Key::named("f").unwrap(), Phase::Down);
        }
    }
}

struct Rig {
    app: App,
    keyboard: Keyboard,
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
            true,
        )
    }

    fn at(path: PathBuf, allowed: bool) -> Self {
        let keyboard = Keyboard::default();
        keyboard.allowed.store(allowed, SeqCst);
        let speakers = FakeSpeakers::new();
        let tap = keyboard.clone();
        let listen = move |on_key: OnKey| {
            tap.allowed.load(SeqCst).then(|| {
                *tap.heard_by.lock().unwrap() = Some(on_key);
                Box::new(Listening(tap.clone())) as Box<dyn Any>
            })
        };
        let app = App::new(speakers.clone(), path.clone(), Box::new(listen), || false);
        Self {
            app,
            keyboard,
            speakers,
            path,
        }
    }

    /// How loud one key press is.
    fn press(&self) -> f32 {
        self.keyboard.press();
        wait_for("the speakers to wake", || self.speakers.hardware().playing);
        self.speakers.listen();
        self.keyboard.press();
        self.speakers.listen()
    }
}

#[test]
fn turning_it_off_stops_listening_altogether() {
    let mut rig = Rig::new();
    assert!(rig.app.is_listening() && rig.keyboard.is_heard());
    assert!(rig.press() > 0.05);

    rig.app.change(|settings| settings.on = false);
    assert!(!rig.app.is_listening() && !rig.keyboard.is_heard());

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

    let again = Rig::at(rig.path.clone(), true);
    assert_eq!(again.app.settings(), rig.app.settings());
    assert_eq!(again.app.settings().profile, Profile::Click);
    assert_eq!(again.press(), 0.0);
}

#[test]
fn a_saved_off_stays_off() {
    let mut rig = Rig::new();
    rig.app.change(|settings| settings.on = false);
    let mut again = Rig::at(rig.path.clone(), true);
    again.app.listen_if_allowed();
    assert!(!again.app.is_listening());
}

#[test]
fn it_starts_listening_once_allowed() {
    let mut rig = Rig::at(Rig::new().path, false);
    assert!(!rig.app.is_listening());
    rig.keyboard.allowed.store(true, SeqCst);
    rig.app.listen_if_allowed();
    assert!(rig.app.is_listening());
    assert!(rig.press() > 0.05);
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
