#![allow(dead_code, reason = "each test file uses part of this")]

use std::{
    sync::{Arc, Mutex, MutexGuard, mpsc},
    thread,
    time::{Duration, Instant},
};
use thune::player::{Format, Speakers, Stream};
use thune_engine::Mixer;

/// Stand-in speakers that the test plays by hand, so nothing is heard and nothing is timed.
#[derive(Clone)]
pub struct FakeSpeakers(Arc<Mutex<Hardware>>);

pub struct Hardware {
    pub device: Option<Format>,
    pub mixer: Option<Box<Mixer>>,
    pub on_change: Option<Arc<dyn Fn() + Send + Sync>>,
    pub opened: Vec<Format>,
    pub playing: bool,
    pub pauses: usize,
    /// Opening waits on another thread, as the real one does.
    pub slow_to_open: bool,
    pub opening: bool,
    /// How many more times opening, then starting, will fail.
    pub refusals: usize,
    pub failed_starts: usize,
}

struct FakeStream(FakeSpeakers);

impl FakeSpeakers {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Hardware {
            device: Some(format("Built-in", 48_000)),
            mixer: None,
            on_change: None,
            opened: vec![],
            playing: false,
            pauses: 0,
            slow_to_open: false,
            opening: false,
            refusals: 0,
            failed_starts: 0,
        })))
    }

    pub fn hardware(&self) -> MutexGuard<'_, Hardware> {
        self.0.lock().unwrap()
    }

    /// Lets the hardware ask for about a third of a second of sound, and returns its loudest sample.
    pub fn listen(&self) -> f32 {
        let mut hardware = self.hardware();
        assert!(hardware.playing, "nothing is playing");
        let mut block = vec![0.0; 16_000 * 2];
        hardware.mixer.as_mut().unwrap().mix(&mut block, 2);
        block.iter().fold(0.0, |peak: f32, x| peak.max(x.abs()))
    }

    pub fn change_device(&self, device: Option<Format>) {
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
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Box<dyn Stream>, Box<Mixer>> {
        if self.hardware().slow_to_open {
            let (ready, opened) = mpsc::channel();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(200));
                let _ = ready.send(());
            });
            self.hardware().opening = true;
            opened.recv().unwrap();
        }
        let mut hardware = self.hardware();
        if hardware.refusals > 0 {
            hardware.refusals -= 1;
            return Err(mixer);
        }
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
        let mut hardware = self.0.hardware();
        hardware.playing = hardware.failed_starts == 0;
        hardware.failed_starts = hardware.failed_starts.saturating_sub(1);
        hardware.playing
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

pub fn format(device: &str, sample_rate: u32) -> Format {
    Format {
        device: device.into(),
        sample_rate,
        channels: 2,
    }
}

pub fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "gave up waiting for {what}"
        );
        thread::sleep(Duration::from_millis(2));
    }
}
