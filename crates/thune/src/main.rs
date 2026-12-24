use std::{
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};

use thune::{
    demo,
    player::{DEFAULT_LINGER, Player, Setup, Sound},
    speakers::DefaultOutput,
};
use thune_synth::Profile;

const USAGE: &str = "usage: thune --demo [profile]
profiles: click, thocky deep, thocky full, thocky crisp, creamy, marbly";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--demo"] => play_demo(&Profile::ALL),
        ["--demo", name @ ..] => match Profile::named(&name.join(" ")) {
            Some(profile) => play_demo(&[profile]),
            None => fail(),
        },
        _ => fail(),
    }
}

fn fail() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::FAILURE
}

/// Plays a made-up passage in each profile.
fn play_demo(profiles: &[Profile]) -> ExitCode {
    let sound = |profile| Sound {
        profile,
        variation: 1.0,
    };
    let setup = Setup {
        sound: sound(profiles[0]),
        volume: 0.8,
        linger: DEFAULT_LINGER,
    };
    let (player, mut keys) = Player::start(DefaultOutput, setup);
    for &profile in profiles {
        player.set_sound(sound(profile));
        thread::sleep(Duration::from_millis(700));
        match player.status() {
            Some(status) => println!(
                "{} on {}, {} Hz, {} frames",
                profile.name(),
                status.format.device,
                status.format.sample_rate,
                status.buffer_frames.unwrap_or(0),
            ),
            None => println!("{}: no output device", profile.name()),
        }
        let start = Instant::now();
        for stroke in demo::passage() {
            thread::sleep(stroke.at.saturating_sub(start.elapsed()));
            keys.strike(stroke.key, stroke.phase);
        }
        thread::sleep(Duration::from_millis(400));
    }
    ExitCode::SUCCESS
}
