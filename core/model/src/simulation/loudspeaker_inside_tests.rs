// SPDX-License-Identifier: MIT
//! Tests of a loudspeaker study's air and walls (mitcad#7998). What the
//! calculation itself gives is tested in `mitcad-acoustics` and, on a design,
//! in `cli.simulation_loudspeaker_walls`.

use super::*;

/// Two ways, one shape of the pressure and one wall mode.
fn results() -> InsideResults {
    let way = |pressure: f64, wall: f64, panel: f64| InsideWay {
        name: "Way".to_owned(),
        air: vec![vec![[pressure, 0.0], [0.0, pressure]]],
        walls: vec![vec![[wall, 0.0], [wall, 0.0]]],
        panels: vec![vec![0.0, panel], vec![panel, 0.0]],
        ..InsideWay::default()
    };
    InsideResults {
        key: "0a".to_owned(),
        frequencies: vec![100.0, 200.0],
        walls_moved: true,
        ways: vec![way(2.0, 1e-3, 1e-3), way(1.0, 0.0, 0.0)],
        panels: vec!["Side".to_owned(), "Back".to_owned()],
        view: InsideView {
            nodes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            tets: vec![[0, 1, 2, 3]],
            shapes: vec![vec![1.0, 0.5, 0.0, -1.0]],
            wall_nodes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            wall_triangles: vec![[0, 1, 2]],
            wall_shapes: vec![vec![[0.0, 0.0, 1.0]; 3]],
        },
        ..InsideResults::default()
    }
}

/// The ways' parts add with their volts and phases, and a wall that goes at
/// v moves v / (2πf), a quarter of a turn behind.
#[test]
fn the_pictures_add_the_ways_by_their_volts() {
    let results = results();
    let volts = [Complex::new(3.0, 0.0), Complex::new(0.0, -1.0)];
    // At 200 Hz: j·2·3 + j·1·(−j) = 1 + 6j.
    let pressure = results.pressure(1, &volts);
    assert!((pressure[0] - Complex::new(1.0, 6.0)).norm() < 1e-12);
    assert!((pressure[3] + Complex::new(1.0, 6.0)).norm() < 1e-12);

    let moved = results.wall_movement(0, &volts)[1][2];
    let wanted = 3e-3 * 1e3 / (std::f64::consts::TAU * 100.0);
    assert!((moved - Complex::new(0.0, -wanted)).norm() < 1e-9 * wanted);

    let drives = [volts.to_vec(), volts.to_vec()];
    let most = results.liveliest(&drives).unwrap();
    assert_eq!((most.panel.as_str(), most.frequency), ("Back", 100.0));
    assert!((most.speed - 3.0).abs() < 1e-12);
    assert!((most.movement - 3e-3 / (std::f64::consts::TAU * 100.0) * 1e3).abs() < 1e-12);
}

/// The results come back from their file whole; one cut short is refused in
/// words instead of read as something else.
#[test]
fn the_results_come_back_from_their_file() {
    let folder = ResultsFolder::new(crate::testing::unique_temp_dir("loudspeaker-inside"));
    let results = results();
    let path = results.write(&folder).unwrap();
    assert_eq!(
        InsideResults::read(&folder, "0a").unwrap().as_ref(),
        Some(&results)
    );
    assert_eq!(InsideResults::read(&folder, "0b").unwrap(), None);
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() - 5]).unwrap();
    let error = InsideResults::read(&folder, "0a").unwrap_err().to_string();
    assert!(error.contains("is damaged"), "{error}");
}
