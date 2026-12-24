use std::time::Duration;
use thune::demo::passage;
use thune_synth::Phase;

#[test]
fn the_passage_presses_and_releases_every_key_in_a_human_rhythm() {
    let strokes = passage();
    let downs: Vec<_> = strokes.iter().filter(|s| s.phase == Phase::Down).collect();
    assert!((30..80).contains(&downs.len()), "{} presses", downs.len());
    assert!(strokes.is_sorted_by_key(|s| s.at));

    for down in &downs {
        let up = strokes
            .iter()
            .find(|s| s.key == down.key && s.phase == Phase::Up && s.at > down.at);
        let held = up.expect("every press is released").at - down.at;
        assert!((Duration::from_millis(40)..Duration::from_millis(250)).contains(&held));
    }
    let gaps: Vec<Duration> = downs
        .windows(2)
        .map(|pair| pair[1].at - pair[0].at)
        .collect();
    let (shortest, longest) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
    assert!(*shortest >= Duration::from_millis(45));
    assert!(
        *longest > *shortest * 3,
        "too even: {shortest:?} to {longest:?}"
    );
}
