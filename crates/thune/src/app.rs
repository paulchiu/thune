//! Applies what someone chooses in the menu. Knows nothing about how the menu looks.

use std::{
    any::Any,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use thune_engine::Tone;
use thune_synth::{Key, Phase};

use crate::{
    gate::Gate,
    listener::Deaf,
    notice::Situation,
    player::{DEFAULT_LINGER, Keys, Player, Setup, Speakers},
    settings::{AppName, Settings},
};

pub type OnKey = Box<dyn FnMut(Key, Phase) + Send>;

/// What the app needs to know from macOS.
pub trait Mac: Send + Sync + 'static {
    fn may_listen(&self) -> bool;
    /// Passes on every key until the result is dropped.
    fn listen(&self, on_key: OnKey) -> Result<Box<dyn Any>, Deaf>;
    fn is_microphone_in_use(&self) -> bool;
    fn is_secure_input_on(&self) -> bool;
}

/// How often the microphone may be checked while keys are arriving.
const CHECK_MICROPHONE_EVERY: Duration = Duration::from_secs(2);

pub struct App {
    settings: Settings,
    path: PathBuf,
    player: Player,
    keys: Arc<Mutex<Keys>>,
    gate: Arc<Gate>,
    mac: Arc<dyn Mac>,
    listening: Result<Box<dyn Any>, Deaf>,
    unsaved: bool,
    front: Option<AppName>,
}

impl App {
    /// Starts with the settings saved at this path, listening if they and macOS allow it.
    pub fn new(speakers: impl Speakers, path: PathBuf, mac: impl Mac) -> Self {
        let mac: Arc<dyn Mac> = Arc::new(mac);
        let microphone = Arc::clone(&mac);
        let gate = Gate::new(
            move || microphone.is_microphone_in_use(),
            CHECK_MICROPHONE_EVERY,
        );
        let settings = Settings::load(&path);
        let setup = Setup {
            tone: tone(&settings),
            volume: settings.volume as f32,
            linger: DEFAULT_LINGER,
        };
        let (player, keys) = Player::start(speakers, setup);
        let mut app = Self {
            settings,
            path,
            player,
            keys: Arc::new(Mutex::new(keys)),
            gate: Arc::new(gate),
            mac,
            listening: Err(Deaf::NotAllowed),
            unsaved: false,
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
        self.unsaved = self.settings.save(&self.path).is_err();
    }

    pub fn is_listening(&self) -> bool {
        self.listening.is_ok()
    }

    /// Starts or stops listening to match the settings and what macOS allows now.
    pub fn check_listening(&mut self) {
        if !self.settings.on || !self.mac.may_listen() {
            self.listening = Err(Deaf::NotAllowed);
        } else if !self.is_listening() {
            let (keys, gate) = (Arc::clone(&self.keys), Arc::clone(&self.gate));
            self.listening = self.mac.listen(Box::new(move |key, phase| {
                if gate.admits() {
                    keys.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .strike(key, phase);
                }
            }));
        }
    }

    pub fn situation(&self) -> Situation {
        Situation {
            on: self.settings.on,
            deaf: self.listening.as_ref().err().copied(),
            secure_input: self.mac.is_secure_input_on(),
            on_call: self.settings.mute_on_calls && self.mac.is_microphone_in_use(),
            muted_app: self.muted_app_in_front().map(|app| app.name.clone()),
            unsaved: self.unsaved,
        }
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
        self.player.set_tone(tone(&self.settings));
        self.player.set_volume(self.settings.volume as f32);
        self.gate.mute_on_calls(self.settings.mute_on_calls);
        self.gate
            .mute_front_app(self.muted_app_in_front().is_some());
        self.check_listening();
    }
}

fn tone(settings: &Settings) -> Tone {
    Tone {
        profile: settings.profile,
        variation: settings.variation,
        reverb: settings.reverb,
    }
}
