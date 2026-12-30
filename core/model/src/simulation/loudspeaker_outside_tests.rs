// SPDX-License-Identifier: MIT
//! Tests of what a loudspeaker study makes of a solved radiation
//! (mitcad#7998). The radiation itself is tested in `mitcad-acoustics` and,
//! on a design, in `cli.simulation_loudspeaker_radiation`.

use super::*;

const NONE: Complex = Complex::new(0.0, 0.0);

/// A cone, a port and a panel that two ways move, solved at 100 and 200 Hz:
/// every source gives its own pressure at every point, 1/r of the way
/// (listener at 1 m, directivity at 2 m), over a floor 0.5 m below.
fn results() -> OutsideResults {
    let source = |kind, name: &str, area| OutsideSource {
        kind,
        name: name.to_owned(),
        area,
    };
    let mut out = OutsideResults {
        key: "0a".to_owned(),
        wanted: vec![100.0, 200.0, 400.0],
        sources: vec![
            source(SourceKind::Cone(0), "Woofer", 0.01),
            source(SourceKind::Port(0), "Port", 0.002),
            source(SourceKind::Panel { panel: 0, way: 0 }, "Side", 0.1),
            source(SourceKind::Panel { panel: 0, way: 1 }, "Side", 0.1),
        ],
        panels: vec!["Side".to_owned()],
        air: [1.2, 343.0],
        floors: vec![[[0.0, 0.0, -0.5], [0.0, 0.0, 1.0]]],
        center: [0.0; 3],
        listening: [0.0, -1.0, 0.0],
        up: [0.0, 0.0, 1.0],
        distances: [1.0, 2.0],
        angles: Directions::circle(90.0),
        baffle: vec![Default::default(); 4],
        ..OutsideResults::default()
    };
    for curve in &mut out.baffle[0] {
        *curve = vec![[4.0, 0.0], [0.0, 4.0]];
    }
    let points = out.points().unwrap();
    for frequency in [100.0, 200.0] {
        out.solved.solved.push(FrequencyResult {
            frequency,
            pressure: [2.0, 1.0, 0.1, 0.05]
                .iter()
                .map(|own| {
                    let at = |p: &Vec3| Complex::new(own / v3::norm(*p), 0.0);
                    points.iter().map(at).collect()
                })
                .collect(),
            load: vec![vec![Complex::new(1.0, 0.0); 4]; 4],
            ..FrequencyResult::default()
        });
    }
    out
}

fn motions(cone: ConeMotion) -> Vec<WayMotion> {
    let way = |cone, port: f64| WayMotion {
        cones: vec![vec![cone; 2]],
        ports: vec![vec![Complex::new(port, 0.0); 2]],
    };
    vec![way(cone, -0.002), way(ConeMotion::Flow(NONE), 0.0)]
}

/// The sources go at the speeds the drivers' flows ask of their own areas; a
/// measured curve gives the cone the speed that would sound like it in an
/// endless wall, and each way moves its own panels alone.
#[test]
fn the_sources_go_as_the_ways_move_them() {
    let results = results();
    // 0.03 m³/s over 0.01 m² is 3 m/s, the port −1 m/s, the panel 1.
    let heard = results.heard(&motions(ConeMotion::Flow(Complex::new(0.03, 0.0))));
    let own = heard.pressure[0][0][0];
    assert!((own - Complex::new(3.0 * 2.0 - 1.0 + 0.1, 0.0)).norm() < 1e-12);
    assert!((heard.pressure[1][0][0] - Complex::new(0.05, 0.0)).norm() < 1e-12);
    // 8 Pa where 1 m/s gives 4: 2 m/s, a quarter turn back at 200 Hz.
    let heard = results.heard(&motions(ConeMotion::Measured(Complex::new(8.0, 0.0))));
    let own = heard.pressure[0][0][1];
    assert!((own - Complex::new(-1.0 + 0.1, -4.0)).norm() < 1e-12);
}

/// The sound at 2 m is 6 dB weaker all round and nothing is heard under the
/// floor; the panels' share is of both ways together beside the cone and the
/// port, and is not told where the walls were not solved.
#[test]
fn the_sound_of_the_whole_loudspeaker_is_told_by_angle_and_panel() {
    let results = results();
    let heard = results.heard(&motions(ConeMotion::Flow(Complex::new(0.03, 0.0))));
    let volts = vec![vec![Complex::new(1.0, 0.0); 2]; 2];
    let points = heard.pressure[0].len();
    let whole: Vec<Vec<Complex>> = (0..points)
        .map(|p| {
            (0..2)
                .map(|at| heard.pressure[0][p][at] + heard.pressure[1][p][at])
                .collect()
        })
        .collect();
    let sound = results.sound(&heard, &whole, &volts, 150.0).unwrap();
    assert_eq!(sound.angles, [-180.0, -90.0, 0.0, 90.0, 180.0]);
    let ahead = sound.horizontal[0][2].unwrap();
    assert!((sound.level[0] - ahead - 20.0 * 2f64.log10()).abs() < 1e-9);
    // −90° is straight down, 2 m under a floor at 0.5 m.
    assert_eq!(sound.vertical[0][1], None);
    assert_eq!(results.point_at(true, -90.0), None);
    // To the right: the first of the points is the listener's, then −180°.
    let right = results.point_at(false, 90.0).unwrap();
    assert_eq!((right, results.point_at(false, 30.0)), (4, None));
    let (aside, _) = results.curve_at_angle(&whole[right]);
    // Given at the listener's 1 m, solved at 2 m.
    let solved = sound.horizontal[0][3].unwrap();
    assert!((aside[0] - solved - 20.0 * 2f64.log10()).abs() < 1e-9);
    assert!(sound.vertical[0][3].is_some());
    assert_eq!(sound.coverage[0][2].map(f64::round), Some(-1.0));
    assert_eq!(sound.coverage[0][0], None);
    let share = sound.panels[0].share[0].unwrap();
    assert!((share - 20.0 * (0.15f64 / 5.0).log10()).abs() < 1e-9);
    assert_eq!(sound.panels[0].share[1], None);
    // All loads 1: the power is the square of the speeds' sum, 3 − 1 + 2.
    assert!((sound.power[0] - (16.0f64 / PICOWATT).log10() * 10.0).abs() < 1e-9);
    // 2 Pa on the box beside 4 in the wall.
    assert!((sound.edges[0].level[0] + 20.0 * 2f64.log10()).abs() < 1e-9);
}

/// A stopped solve is kept with what it has: it comes back from its file and
/// tells how far it is.
#[test]
fn a_stopped_solve_comes_back_from_its_file() {
    let folder = ResultsFolder::new(crate::testing::unique_temp_dir("loudspeaker-outside"));
    let results = results();
    assert_eq!((results.done(), results.is_complete()), (2, false));
    let path = results.write(&folder).unwrap();
    let read = OutsideResults::read(&folder, "0a").unwrap().unwrap();
    assert_eq!(read, results);
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() - 3]).unwrap();
    let error = OutsideResults::read(&folder, "0a").unwrap_err().to_string();
    assert!(error.contains("is damaged"), "{error}");
}

/// A renamed driver or a finer mesh keeps what is solved; another source
/// does not.
#[test]
fn a_solve_goes_on_under_other_names() {
    let before = results();
    let mut now = results();
    now.sources[0].name = "Bass".to_owned();
    now.sources[0].area *= 1.001;
    assert!(now.goes_on_from(&before));
    now.sources[1].kind = SourceKind::Cone(1);
    assert!(!now.goes_on_from(&before));
}

/// The radiation's frequencies are among the inside's, whatever range and
/// steps the user takes, so that the walls' movement is known at them.
#[test]
fn the_radiations_frequencies_are_among_the_insides() {
    let inside = grid(20.0, 1000.0, 48);
    assert!(inside[0] == 20.0 && *inside.last().unwrap() <= 1000.0);
    for (from, per_octave) in [(50.0, 6), (63.0, 1), (20.0, 24), (111.0, 16)] {
        let own = grid(from, 5000.0, per_octave);
        assert!(own[0] >= from * 0.999 && own[0] < from * 2.0);
        assert!((own[1] / own[0]).log2() * f64::from(per_octave) - 1.0 < 1e-9);
        for f in own.iter().filter(|f| **f <= 1000.0 && **f >= 20.0) {
            assert!(place_of(&inside, *f).is_some(), "{f}");
        }
    }
    // A wider range has the frequencies of the narrower.
    let wide = grid(30.0, 8000.0, 6);
    for f in grid(50.0, 5000.0, 6) {
        assert!(place_of(&wide, f).is_some());
    }
}
