//! Compares the synth with fixtures written by the prototype (see `tools/golden.js`).

use std::{fs, path::Path};
use thune_synth::{Key, Phase, Press, Profile, render};

/// Largest difference allowed on any sample, in full-scale units (-140 dB).
const SAMPLE_TOLERANCE: f32 = 1e-7;
/// Largest relative difference allowed in a channel's total energy.
const ENERGY_TOLERANCE: f64 = 1e-6;

fn golden(file: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(file),
    )
    .unwrap()
}

fn rows(file: &str) -> Vec<Vec<String>> {
    let text = String::from_utf8(golden(file)).unwrap();
    text.lines()
        .skip(1)
        .map(|line| line.split('\t').map(String::from).collect())
        .collect()
}

fn phase(name: &str) -> Phase {
    match name {
        "down" => Phase::Down,
        "up" => Phase::Up,
        other => panic!("unknown phase {other}"),
    }
}

#[test]
fn every_profile_matches_the_prototype_sample_by_sample() {
    let expected: Vec<f32> = golden("samples.f32")
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let rows = rows("samples.tsv");
    assert_eq!(rows.len(), 36);

    for row in rows {
        let sound = render(
            Profile::named(&row[0]).unwrap(),
            &Press {
                key: Key::named(&row[1]).unwrap(),
                phase: phase(&row[2]),
                seed: row[3].parse().unwrap(),
                force: row[4].parse().unwrap(),
                variation: row[5].parse().unwrap(),
                sample_rate: row[6].parse().unwrap(),
            },
        );
        let (frames, stride, offset): (usize, usize, usize) = (
            row[7].parse().unwrap(),
            row[8].parse().unwrap(),
            row[9].parse().unwrap(),
        );
        assert_eq!(
            (sound.left.len(), sound.right.len()),
            (frames, frames),
            "{row:?}"
        );

        for (i, frame) in (0..frames).step_by(stride).enumerate() {
            let got = [sound.left[frame], sound.right[frame]];
            let want = [expected[offset + 2 * i], expected[offset + 2 * i + 1]];
            let off = (got[0] - want[0]).abs().max((got[1] - want[1]).abs());
            assert!(
                off <= SAMPLE_TOLERANCE,
                "{row:?} frame {frame}: got {got:?}, want {want:?}"
            );
        }
    }
}

#[test]
fn every_prototype_key_has_the_prototype_energy() {
    let rows = rows("energy.tsv");
    assert_eq!(rows.len(), 6 * 54 * 2);

    for row in rows {
        let sound = render(
            Profile::named(&row[0]).unwrap(),
            &Press {
                key: Key::named(&row[1]).unwrap(),
                phase: phase(&row[2]),
                seed: 1,
                force: 0.6,
                variation: 1.0,
                sample_rate: 48_000,
            },
        );
        for (channel, want) in [(sound.left, &row[3]), (sound.right, &row[4])] {
            let got: f64 = channel.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
            let want: f64 = want.parse().unwrap();
            assert!(
                (got / want - 1.0).abs() <= ENERGY_TOLERANCE,
                "{row:?}: got {got}"
            );
        }
    }
}
