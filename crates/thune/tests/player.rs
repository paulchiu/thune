use std::{
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};
use thune::player::{Format, Keys, Player, Setup, Sound, Speakers, Stream};
use thune_engine::Mixer;
use thune_synth::{Key, Phase, Profile};

/// Stand-in speakers that the test plays by hand, so nothing is heard and nothing is timed.
#[derive(Clone)]
struct FakeSpeakers(Arc<Mutex<Hardware>>);

struct Hardware {
    device: Option<Format>,
    mixer: Option<Box<Mixer>>,
    on_change: Option<Box<dyn Fn() + Send>>,
    opened: Vec<Format>,
    playing: bool,
    pauses: usize,
}

struct FakeStream(FakeSpeakers);

impl FakeSpeakers {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Hardware {
            device: Some(format("Built-in", 48_000)),
            mixer: None,
            on_change: None,
            opened: vec![],
            playing: false,
            pauses: 0,
        })))
    }

    fn hardware(&self) -> MutexGuard<'_, Hardware> {
        self.0.lock().unwrap()
    }

    /// Lets the hardware ask for about a third of a second of sound, and returns its loudest sample.
    fn listen(&self) -> f32 {
        let mut hardware = self.hardware();
        assert!(hardware.playing, "nothing is playing");
        let mut block = vec![0.0; 16_000 * 2];
        hardware.mixer.as_mut().unwrap().mix(&mut block, 2);
        block.iter().fold(0.0, |peak: f32, x| peak.max(x.abs()))
    }

    fn change_device(&self, device: Option<Format>) {
        let mut hardware = self.hardware();
        hardware.device = device;
        if let Some(on_change) = &hardware.on_change {
            on_change();
        }
    }
}

impl Speakers for FakeSpeakers {
    fn format(&mut self) -> Option<Format> {
        self.hardware().device.clone()
    }

    fn open(
        &mut self,
        format: &Format,
        mixer: Box<Mixer>,
        on_change: Box<dyn Fn() + Send>,
    ) -> Result<Box<dyn Stream>, Box<Mixer>> {
        let mut hardware = self.hardware();
        hardware.mixer = Some(mixer);
        hardware.on_change = Some(on_change);
        hardware.opened.push(format.clone());
        Ok(Box::new(FakeStream(self.clone())))
    }
}

impl Stream for FakeStream {
    fn buffer_frames(&self) -> Option<u32> {
        Some(128)
    }

    fn play(&self) -> bool {
        self.0.hardware().playing = true;
        true
    }

    fn pause(&self) {
        let mut hardware = self.0.hardware();
        hardware.playing = false;
        hardware.pauses += 1;
    }

    fn close(self: Box<Self>) -> Box<Mixer> {
        let mut hardware = self.0.hardware();
        hardware.playing = false;
        hardware.on_change = None;
        hardware.mixer.take().unwrap()
    }
}

fn format(device: &str, sample_rate: u32) -> Format {
    Format {
        device: device.into(),
        sample_rate,
        channels: 2,
    }
}

const LINGER: Duration = Duration::from_millis(500);
const SOUND: Sound = Sound {
    profile: Profile::Click,
    variation: 0.0,
};

fn start(speakers: &FakeSpeakers) -> (Player, Keys) {
    let started = Player::start(
        speakers.clone(),
        Setup {
            sound: SOUND,
            volume: 1.0,
            linger: LINGER,
        },
    );
    wait_for("the stream to open", || {
        speakers.hardware().device.is_none() || !speakers.hardware().opened.is_empty()
    });
    started
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < LINGER + Duration::from_secs(3),
            "gave up waiting for {what}"
        );
        thread::sleep(Duration::from_millis(2));
    }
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

#[test]
fn a_device_change_reopens_the_stream_at_the_new_rate() {
    let speakers = FakeSpeakers::new();
    let (player, mut keys) = start(&speakers);
    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);

    speakers.change_device(Some(format("Headphones", 44_100)));
    wait_for("the new device", || speakers.hardware().opened.len() == 2);
    assert_eq!(speakers.hardware().opened[1], format("Headphones", 44_100));

    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    assert!(speakers.listen() > 0.1);
    assert_eq!(
        player.status().unwrap().format,
        format("Headphones", 44_100)
    );
}

#[test]
fn a_sample_rate_change_during_a_rest_is_noticed_on_the_next_strike() {
    let speakers = FakeSpeakers::new();
    let (_player, mut keys) = start(&speakers);
    speakers.hardware().device = Some(format("Built-in", 96_000));

    hit(&mut keys);
    wait_for("the speakers to wake", || speakers.hardware().playing);
    assert_eq!(
        speakers.hardware().opened.last(),
        Some(&format("Built-in", 96_000))
    );
    assert!(speakers.listen() > 0.1);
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
    let mut peak = |sound, volume| {
        player.set_sound(sound);
        player.set_volume(volume);
        // Longer than a profile takes to load.
        thread::sleep(Duration::from_millis(400));
        hit(&mut keys);
        wait_for("the speakers to be awake", || speakers.hardware().playing);
        speakers.listen();
        hit(&mut keys);
        speakers.listen()
    };
    let click = peak(SOUND, 1.0);
    let deep = peak(
        Sound {
            profile: Profile::ThockyDeep,
            ..SOUND
        },
        0.5,
    );
    assert!((click - deep).abs() > 0.01, "{click} and {deep}");
    assert_eq!(peak(SOUND, 0.0), 0.0);
}
