//! Measures delay and CPU time on the real output device, silently and with made-up strikes.
//! Takes under a minute:
//!   cargo run --release -p thune --example measure

use std::{
    mem::MaybeUninit,
    thread,
    time::{Duration, Instant},
};

use thune::{
    demo,
    player::{Keys, Player, Setup, Sound},
    speakers::DefaultOutput,
};
use thune_synth::{Key, Phase, Profile};

const LINGER: Duration = Duration::from_secs(3);

fn cpu_time() -> Duration {
    let mut usage = MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct whenever it returns 0.
    let usage = unsafe {
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()), 0);
        usage.assume_init()
    };
    let of = |t: libc::timeval| Duration::new(t.tv_sec as u64, t.tv_usec as u32 * 1_000);
    of(usage.ru_utime) + of(usage.ru_stime)
}

/// Runs the work and prints its CPU use as a share of one core.
fn cpu_share(what: &str, work: impl FnOnce()) {
    let (start, before) = (Instant::now(), cpu_time());
    work();
    let used = (cpu_time() - before).as_secs_f64();
    println!(
        "{what}: {:.2}% of one core",
        100.0 * used / start.elapsed().as_secs_f64()
    );
}

/// Strikes a key and returns how long it waited to be mixed.
fn wait_of_strike(keys: &mut Keys) -> Duration {
    keys.strike(Key::named("f").unwrap(), Phase::Down);
    thread::sleep(Duration::from_millis(80));
    keys.last_wait()
}

fn spread(mut waits: Vec<Duration>) -> String {
    waits.sort();
    let at = |share: f64| waits[((waits.len() - 1) as f64 * share) as usize].as_secs_f64() * 1e3;
    format!(
        "median {:.1} ms, 95% within {:.1} ms, worst {:.1} ms",
        at(0.5),
        at(0.95),
        at(1.0)
    )
}

fn main() {
    let sound = Sound {
        profile: Profile::ThockyDeep,
        variation: 1.0,
    };
    let setup = Setup {
        sound,
        volume: 0.0,
        linger: LINGER,
    };
    let (player, mut keys) = Player::start(DefaultOutput, setup);
    thread::sleep(Duration::from_millis(500));
    let status = player.status().expect("an output device");
    let frames = status.buffer_frames.unwrap_or(0);
    println!(
        "{}, {} Hz, {frames} frames",
        status.format.device, status.format.sample_rate
    );

    let rested = (0..5).map(|_| {
        let wait = wait_of_strike(&mut keys);
        thread::sleep(LINGER + Duration::from_secs(1));
        wait
    });
    println!("wait after a rest: {}", spread(rested.collect()));

    wait_of_strike(&mut keys);
    let awake = (0..60).map(|i| {
        thread::sleep(Duration::from_micros(i * 137));
        wait_of_strike(&mut keys)
    });
    println!("wait while awake: {}", spread(awake.collect()));
    let buffer = f64::from(frames) / f64::from(status.format.sample_rate) * 1e3;
    println!("plus one buffer: {buffer:.1} ms");

    cpu_share("typing", || {
        for _ in 0..2 {
            let start = Instant::now();
            for stroke in demo::passage() {
                thread::sleep(stroke.at.saturating_sub(start.elapsed()));
                keys.strike(stroke.key, stroke.phase);
            }
        }
    });
    thread::sleep(Duration::from_millis(400));
    cpu_share("awake but quiet", || thread::sleep(Duration::from_secs(2)));
    thread::sleep(Duration::from_millis(1_500));
    assert!(!player.status().unwrap().awake);
    cpu_share("resting", || thread::sleep(Duration::from_secs(10)));
}
