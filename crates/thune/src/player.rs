//! Runs the speakers: opens them, wakes them for a strike, and rests them when typing stops.

use std::{
    mem,
    ops::ControlFlow,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle, Thread},
    time::{Duration, Instant},
};

use thune_engine::{Bank, Mixer, Remote, Strike, Striker, connect};
use thune_synth::{Key, Phase, Profile};

/// Waking the speakers makes a key about 35 ms late, so they stay awake through short pauses.
pub const DEFAULT_LINGER: Duration = Duration::from_secs(10);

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

    /// Opens a paused stream fed by the mixer. Gives the mixer back if that fails.
    /// `on_change` is called when the stream should be opened again.
    fn open(
        &mut self,
        format: &Format,
        mixer: Box<Mixer>,
        on_change: Box<dyn Fn() + Send>,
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
    thread: Option<JoinHandle<()>>,
    status: Arc<Mutex<Option<Status>>>,
}

/// Plays keys. Cheap enough to call while macOS waits for a key event to be handled.
pub struct Keys {
    striker: Striker,
    player: Thread,
}

impl Keys {
    pub fn strike(&mut self, key: Key, phase: Phase) {
        self.striker.strike(Strike {
            key,
            phase,
            at: Instant::now(),
        });
        self.player.unpark();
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
        let status = Arc::default();
        let operator = Operator {
            speakers,
            remote,
            output: Output::Closed(mixer),
            sound: setup.sound,
            sample_rate,
            linger: setup.linger,
            last_busy: Instant::now(),
            inbox,
            commands: commands.clone(),
            status: Arc::clone(&status),
        };
        let thread = thread::spawn(move || operator.run());
        let player = thread.thread().clone();
        (
            Player {
                commands,
                thread: Some(thread),
                status,
            },
            Keys { striker, player },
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
        if let Some(thread) = &self.thread
            && self.commands.send(command).is_ok()
        {
            thread.thread().unpark();
        }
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
    inbox: Receiver<Command>,
    commands: Sender<Command>,
    status: Arc<Mutex<Option<Status>>>,
}

impl<S: Speakers> Operator<S> {
    fn run(mut self) {
        self.reopen();
        loop {
            if self.obey().is_break() {
                return;
            }
            // A strike or command that arrives from here on makes the next park return at once.
            match self.wake_or_rest() {
                Some(time) => thread::park_timeout(time),
                None => thread::park(),
            }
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

    fn wake(&mut self) -> bool {
        if matches!(self.output, Output::Open { awake: true, .. }) {
            return true;
        }
        // The device can change its sample rate without telling a resting stream.
        let now = self.speakers.format();
        if !matches!(&self.output, Output::Open { format, .. } if Some(format) == now.as_ref()) {
            self.reopen();
        }
        if let Output::Open { stream, awake, .. } = &mut self.output {
            *awake = stream.play();
        }
        self.report();
        matches!(self.output, Output::Open { awake: true, .. })
    }

    fn reopen(&mut self) {
        let mut mixer = match mem::replace(&mut self.output, Output::Changing) {
            Output::Closed(mixer) => mixer,
            Output::Open { stream, .. } => stream.close(),
            Output::Changing => unreachable!("reopening always settles on open or closed"),
        };
        self.output = match self.speakers.format() {
            None => Output::Closed(mixer),
            Some(format) => {
                if format.sample_rate != self.sample_rate {
                    self.sample_rate = format.sample_rate;
                    mixer.reset(self.bank());
                }
                let commands = self.commands.clone();
                let operator = thread::current();
                let on_change = move || {
                    let _ = commands.send(Command::Reopen);
                    operator.unpark();
                };
                match self.speakers.open(&format, mixer, Box::new(on_change)) {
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
