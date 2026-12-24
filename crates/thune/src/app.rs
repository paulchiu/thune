//! Applies what someone chooses in the menu. Knows nothing about how the menu looks.

use std::{
    any::Any,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use thune_synth::{Key, Phase};

use crate::{
    gate::Gate,
    player::{DEFAULT_LINGER, Keys, Player, Setup, Sound, Speakers},
    settings::{AppName, Settings},
};

pub type OnKey = Box<dyn FnMut(Key, Phase) + Send>;

/// Starts listening for keys until the result is dropped, or gives nothing if that isn't allowed.
pub type Listen = Box<dyn Fn(OnKey) -> Option<Box<dyn Any>>>;

/// How often the microphone may be checked while keys are arriving.
const CHECK_MICROPHONE_EVERY: Duration = Duration::from_secs(2);

pub struct App {
    settings: Settings,
    path: PathBuf,
    player: Player,
    keys: Arc<Mutex<Keys>>,
    gate: Arc<Gate>,
    listen: Listen,
    listening: Option<Box<dyn Any>>,
    front: Option<AppName>,
}

impl App {
    /// Starts with the settings saved at this path, listening if they and macOS allow it.
    pub fn new(
        speakers: impl Speakers,
        path: PathBuf,
        listen: Listen,
        microphone_in_use: impl Fn() -> bool + Send + 'static,
    ) -> Self {
        let settings = Settings::load(&path);
        let setup = Setup {
            sound: sound(&settings),
            volume: settings.volume as f32,
            linger: DEFAULT_LINGER,
        };
        let (player, keys) = Player::start(speakers, setup);
        let mut app = Self {
            settings,
            path,
            player,
            keys: Arc::new(Mutex::new(keys)),
            gate: Arc::new(Gate::new(microphone_in_use, CHECK_MICROPHONE_EVERY)),
            listen,
            listening: None,
            front: None,
        };
        app.apply();
        app
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes the settings, uses them from the next key on, and saves them.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        self.apply();
        if let Err(error) = self.settings.save(&self.path) {
            eprintln!("Thune could not save its settings: {error}");
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening.is_some()
    }

    /// Starts listening if Thune is on and has not been able to until now.
    pub fn listen_if_allowed(&mut self) {
        if !self.settings.on || self.is_listening() {
            return;
        }
        let (keys, gate) = (Arc::clone(&self.keys), Arc::clone(&self.gate));
        self.listening = (self.listen)(Box::new(move |key, phase| {
            if gate.admits() {
                keys.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .strike(key, phase);
            }
        }));
    }

    pub fn front_app_changed(&mut self, front: Option<AppName>) {
        self.front = front;
        self.gate
            .mute_front_app(self.muted_app_in_front().is_some());
    }

    /// The app in front, muted or not.
    pub fn front_app(&self) -> Option<&AppName> {
        self.front.as_ref()
    }

    pub fn muted_app_in_front(&self) -> Option<&AppName> {
        let front = self.front.as_ref()?;
        self.settings
            .muted_apps
            .iter()
            .find(|app| app.id == front.id)
    }

    /// Stays silent in the app now in front, from now on.
    pub fn mute_front_app(&mut self) {
        if let (Some(front), None) = (self.front.clone(), self.muted_app_in_front()) {
            self.change(|settings| settings.muted_apps.push(front));
        }
    }

    /// Forgets the muted app at this place in the list.
    pub fn unmute(&mut self, index: usize) {
        if index < self.settings.muted_apps.len() {
            self.change(|settings| drop(settings.muted_apps.remove(index)));
        }
    }

    fn apply(&mut self) {
        self.player.set_sound(sound(&self.settings));
        self.player.set_volume(self.settings.volume as f32);
        self.gate.mute_on_calls(self.settings.mute_on_calls);
        self.gate
            .mute_front_app(self.muted_app_in_front().is_some());
        if self.settings.on {
            self.listen_if_allowed();
        } else {
            self.listening = None;
        }
    }
}

fn sound(settings: &Settings) -> Sound {
    Sound {
        profile: settings.profile,
        variation: settings.variation,
    }
}
