//! Runs the speakers: opens them, wakes them for a strike, and rests them when typing stops.

use std::{
    mem,
    ops::ControlFlow,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use thune_engine::{Bank, Mixer, Remote, Strike, Striker, connect};
use thune_synth::{Key, Phase, Profile};

use crate::bell::Bell;

/// Waking the speakers makes a key about 35 ms late, so they stay awake through short pauses.
pub const DEFAULT_LINGER: Duration = Duration::from_secs(10);

/// How often to look for a new sample rate while typing. Each look takes about half a millisecond.
const CHECK_EVERY: Duration = Duration::from_secs(1);

/// What an output device wants to be fed.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub device: String,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Where sound goes. The real ones are in [`crate::speakers`].
pub trait Speakers: Send + 'static {
    /// The current output device, or nothing if there isn't one.
    fn format(&mut self) -> Option<Format>;

    /// Opens a paused stream that calls `on_change` when it should be opened again, or gives the
    /// mixer back.
    fn open(
        &mut self,
        format: &Format,
        mixer: Box<Mixer>,
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Box<dyn Stream>, Box<Mixer>>;
}

pub trait Stream: Send {
    fn buffer_frames(&self) -> Option<u32>;
    /// Returns whether the stream is now running.
    fn play(&self) -> bool;
    fn pause(&self);
    fn close(self: Box<Self>) -> Box<Mixer>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sound {
    pub profile: Profile,
    pub variation: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub sound: Sound,
    /// 0 to 1.
    pub volume: f32,
    /// How long the speakers stay awake after the last sound.
    pub linger: Duration,
}

/// What the speakers are doing, for showing to people.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub format: Format,
    pub buffer_frames: Option<u32>,
    pub awake: bool,
}

/// Used until an output device says otherwise.
const FALLBACK_RATE: u32 = 48_000;

enum Command {
    Sound(Sound),
    Volume(f32),
    Reopen,
    Quit,
}

/// A handle to the thread that runs the speakers.
pub struct Player {
    commands: Sender<Command>,
    bell: Arc<Bell>,
    thread: Option<JoinHandle<()>>,
    status: Arc<Mutex<Option<Status>>>,
}

/// Plays keys. Cheap enough to call while macOS waits for a key event to be handled.
pub struct Keys {
    striker: Striker,
    bell: Arc<Bell>,
}

impl Keys {
    pub fn strike(&mut self, key: Key, phase: Phase) {
        self.striker.strike(Strike {
            key,
            phase,
            at: Instant::now(),
        });
        self.bell.ring();
    }

    /// How long the latest strike waited before it was mixed.
    pub fn last_wait(&self) -> Duration {
        self.striker.last_wait()
    }
}

impl Player {
    pub fn start(mut speakers: impl Speakers, setup: Setup) -> (Player, Keys) {
        let Sound { profile, variation } = setup.sound;
        let sample_rate = speakers
            .format()
            .map_or(FALLBACK_RATE, |format| format.sample_rate);
        let (striker, remote, mixer) = connect(Bank::load(profile, variation, sample_rate));
        remote.set_volume(setup.volume);

        let (commands, inbox) = mpsc::channel();
        let (status, bell) = (Arc::default(), Arc::<Bell>::default());
        let operator = Operator {
            speakers,
            remote,
            output: Output::Closed(mixer),
            sound: setup.sound,
            sample_rate,
            linger: setup.linger,
            last_busy: Instant::now(),
            last_check: Instant::now(),
            inbox,
            commands: commands.clone(),
            bell: Arc::clone(&bell),
            status: Arc::clone(&status),
        };
        let thread = thread::spawn(move || operator.run());
        let keys = Keys {
            striker,
            bell: Arc::clone(&bell),
        };
        (
            Player {
                commands,
                bell,
                thread: Some(thread),
                status,
            },
            keys,
        )
    }

    pub fn set_sound(&self, sound: Sound) {
        self.send(Command::Sound(sound));
    }

    pub fn set_volume(&self, volume: f32) {
        self.send(Command::Volume(volume));
    }

    /// Nothing while there is no output device.
    pub fn status(&self) -> Option<Status> {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn send(&self, command: Command) {
        // Fails only once the thread has gone, and then there is nothing to tell.
        let _ = self.commands.send(command);
        self.bell.ring();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

enum Output {
    Closed(Box<Mixer>),
    Open {
        stream: Box<dyn Stream>,
        format: Format,
        awake: bool,
    },
    /// Only while moving between the other two.
    Changing,
}

/// The player's own thread. It sleeps unless there is a strike, a command or a rest to take.
struct Operator<S> {
    speakers: S,
    remote: Remote,
    output: Output,
    sound: Sound,
    sample_rate: u32,
    linger: Duration,
    last_busy: Instant,
    last_check: Instant,
    inbox: Receiver<Command>,
    commands: Sender<Command>,
    bell: Arc<Bell>,
    status: Arc<Mutex<Option<Status>>>,
}

impl<S: Speakers> Operator<S> {
    fn run(mut self) {
        self.reopen();
        loop {
            if self.obey().is_break() {
                return;
            }
            let time = self.wake_or_rest();
            self.bell.wait(time);
        }
    }

    /// Carries out waiting commands. Only the last of several sounds is loaded.
    fn obey(&mut self) -> ControlFlow<()> {
        let mut sound = self.sound;
        let mut reopen = false;
        for command in self.inbox.try_iter() {
            match command {
                Command::Sound(new) => sound = new,
                Command::Volume(volume) => self.remote.set_volume(volume),
                Command::Reopen => reopen = true,
                Command::Quit => return ControlFlow::Break(()),
            }
        }
        if sound != self.sound {
            self.sound = sound;
            self.remote.load(self.bank());
        }
        if reopen {
            self.reopen();
        }
        ControlFlow::Continue(())
    }

    /// Starts or stops the stream as needed, and says how long nothing will change by itself.
    fn wake_or_rest(&mut self) -> Option<Duration> {
        if self.remote.is_busy() {
            self.last_busy = Instant::now();
            return self.wake().then_some(self.linger);
        }
        let Output::Open {
            stream,
            awake: awake @ true,
            ..
        } = &mut self.output
        else {
            return None;
        };
        let left = self.linger.saturating_sub(self.last_busy.elapsed());
        if !left.is_zero() {
            return Some(left);
        }
        stream.pause();
        *awake = false;
        self.remote.collect();
        self.report();
        // A strike may have landed during the pause.
        self.remote.is_busy().then_some(Duration::ZERO)
    }

    /// Makes sure the stream is running and still suits the device.
    fn wake(&mut self) -> bool {
        if self.is_awake() && self.last_check.elapsed() < CHECK_EVERY {
            return true;
        }
        // macOS doesn't tell the default stream when only the sample rate changes.
        self.last_check = Instant::now();
        let now = self.speakers.format();
        if !matches!(&self.output, Output::Open { format, .. } if Some(format) == now.as_ref()) {
            self.reopen();
        }
        match &mut self.output {
            Output::Open { stream, awake, .. } if !*awake => *awake = stream.play(),
            Output::Closed(mixer) => mixer.forget_strikes(),
            _ => {}
        }
        self.report();
        self.is_awake()
    }

    fn is_awake(&self) -> bool {
        matches!(self.output, Output::Open { awake: true, .. })
    }

    fn reopen(&mut self) {
        let mut mixer = match mem::replace(&mut self.output, Output::Changing) {
            Output::Closed(mixer) => mixer,
            Output::Open { stream, .. } => stream.close(),
            Output::Changing => unreachable!("reopening always settles on open or closed"),
        };
        // Sounds cut off now must not carry on whenever the stream next runs.
        mixer.silence_all();
        self.output = match self.speakers.format() {
            None => Output::Closed(mixer),
            Some(format) => {
                if format.sample_rate != self.sample_rate {
                    self.sample_rate = format.sample_rate;
                    mixer.reset(self.bank());
                }
                let commands = self.commands.clone();
                let bell = Arc::clone(&self.bell);
                let on_change = move || {
                    let _ = commands.send(Command::Reopen);
                    bell.ring();
                };
                match self.speakers.open(&format, mixer, Arc::new(on_change)) {
                    Ok(stream) => Output::Open {
                        stream,
                        format,
                        awake: false,
                    },
                    Err(mixer) => Output::Closed(mixer),
                }
            }
        };
        self.report();
    }

    fn bank(&self) -> Bank {
        Bank::load(self.sound.profile, self.sound.variation, self.sample_rate)
    }

    fn report(&self) {
        let status = match &self.output {
            Output::Open {
                stream,
                format,
                awake,
            } => Some(Status {
                format: format.clone(),
                buffer_frames: stream.buffer_frames(),
                awake: *awake,
            }),
            _ => None,
        };
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }
}
