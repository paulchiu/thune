use std::{process::ExitCode, thread, time::Duration};

use thune::{
    demo,
    listener::{Deaf, Listener},
    player::{DEFAULT_LINGER, Keys, Player, Setup, Sound},
    speakers::DefaultOutput,
};
use thune_synth::Profile;

const VOLUME: f32 = 0.8;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (demo, name) = match args.split_first() {
        Some((first, rest)) if first == "--demo" => (true, rest.join(" ")),
        _ => (false, args.join(" ")),
    };
    match (demo, name.as_str(), Profile::named(&name)) {
        (true, "", _) => play_demo(&Profile::ALL),
        (true, _, Some(profile)) => play_demo(&[profile]),
        (false, "", _) => listen(Profile::ThockyDeep),
        (false, _, Some(profile)) => listen(profile),
        _ => {
            let profiles = Profile::ALL.map(Profile::name).join(", ");
            eprintln!("usage: thune [--demo] [profile]\nprofiles: {profiles}");
            ExitCode::FAILURE
        }
    }
}

fn start(profile: Profile) -> (Player, Keys) {
    let setup = Setup {
        sound: sound(profile),
        volume: VOLUME,
        linger: DEFAULT_LINGER,
    };
    Player::start(DefaultOutput, setup)
}

fn sound(profile: Profile) -> Sound {
    Sound {
        profile,
        variation: 1.0,
    }
}

/// Plays sounds for real typing until interrupted.
fn listen(profile: Profile) -> ExitCode {
    let (_player, mut keys) = start(profile);
    let _listener = match Listener::start(move |key, phase| keys.strike(key, phase)) {
        Ok(listener) => listener,
        Err(Deaf::NotAllowed) => {
            eprintln!(
                "Thune needs Input Monitoring to hear key presses.\n\
                 In System Settings, open Privacy & Security, then Input Monitoring. Switch on the\n\
                 terminal you run this from, adding it with + if it isn't listed, and run this again."
            );
            return ExitCode::FAILURE;
        }
        Err(Deaf::Refused) => {
            eprintln!("macOS would not let Thune listen for keys, although it is allowed to.");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "Playing {} as you type. Press Control-C to stop.",
        profile.name()
    );
    loop {
        thread::park();
    }
}

/// Plays a made-up passage in each profile.
fn play_demo(profiles: &[Profile]) -> ExitCode {
    let (player, mut keys) = start(profiles[0]);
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
        demo::play(&mut keys);
        thread::sleep(Duration::from_millis(400));
    }
    ExitCode::SUCCESS
}
