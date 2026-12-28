// SPDX-License-Identifier: MIT
//! Whole propellers against wind tunnel measurements, standing and in
//! flight, their sections' data estimated from the outline: Deters, Ananda
//! and Selig, "Reynolds Number Effects on the Performance of Small-Scale
//! Propellers", AIAA 2014-2151 (2014).
//!
//! The measurements are not in the repository. `MITCAD_PROPELLER_DATA`
//! names a folder with `section.txt` (upper and lower side: `x y` lines, the
//! two lists parted by an empty line) and `propellers.tsv`, a line for each
//! propeller: name, blades, diameter in m, hub by radius, its geometry file
//! (`r/R c/R degrees`), its standing file (`rpm CT CP`) and its flight files
//! as `file@rpm` (`J CT CP efficiency`). Without the variable the test says
//! so and passes; with it every file must be there and hold rows, so that a
//! moved or empty folder is a failure and not a pass (mitcad#6634).

use std::path::Path;

use mitcad_airfoil::{Air, Outline, estimate};
use mitcad_propeller::{Control, Operation, Rotor, Station};

use super::support::rpm;

fn rows(folder: &Path, file: &str) -> Vec<Vec<f64>> {
    let text = read(folder, file);
    let rows: Vec<Vec<f64>> = text
        .lines()
        .map(|line| {
            line.split_whitespace()
                .map_while(|word| word.parse().ok())
                .collect::<Vec<f64>>()
        })
        .filter(|row| row.len() >= 2)
        .collect();
    assert!(!rows.is_empty(), "{file} has no rows of numbers");
    rows
}

/// A file of the folder, whose absence is a failure in words.
fn read(folder: &Path, file: &str) -> String {
    let path = folder.join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "MITCAD_PROPELLER_DATA is set, but {} is not readable: {e}",
            path.display()
        )
    })
}

/// The means of the deviations of thrust and power, %.
fn means(list: &[(f64, f64)]) -> (f64, f64) {
    let n = list.len() as f64;
    (
        100.0 * list.iter().map(|d| d.0).sum::<f64>() / n,
        100.0 * list.iter().map(|d| d.1).sum::<f64>() / n,
    )
}

#[test]
fn measured_propellers_are_met() {
    let Some(folder) = std::env::var_os("MITCAD_PROPELLER_DATA") else {
        println!("measured propellers: skipped (MITCAD_PROPELLER_DATA is not set)");
        return;
    };
    let folder = Path::new(&folder);
    let text = read(folder, "section.txt");
    let sides: Vec<Vec<[f64; 2]>> = text
        .split("\n\n")
        .map(|side| {
            side.lines()
                .filter_map(|line| {
                    let mut words = line.split_whitespace().map(str::parse::<f64>);
                    Some([words.next()?.ok()?, words.next()?.ok()?])
                })
                .collect()
        })
        .collect();
    // From the trailing edge over the upper side and back below.
    let (mut upper, mut lower) = (sides[0].clone(), sides[1].clone());
    upper.sort_by(|a, b| b[0].total_cmp(&a[0]));
    lower.sort_by(|a, b| a[0].total_cmp(&b[0]));
    upper.extend(lower);
    let (outline, _) = Outline::from_loop(&upper, false).expect("the section");
    let air = Air {
        density: 1.2,
        viscosity: 1.8e-5,
        sound: 343.0,
    };
    let list = read(folder, "propellers.tsv");
    let mut held = 0;
    for line in list
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let words: Vec<&str> = line.split('\t').collect();
        let number = |i: usize| words[i].parse::<f64>().expect("a number");
        let (blades, radius) = (number(1) as usize, 0.5 * number(2));
        let hub = number(3) * radius;
        let stations: Vec<Station> = rows(folder, words[4])
            .iter()
            .map(|row| Station {
                radius: row[0] * radius,
                chord: row[1] * radius,
                twist: row[2].to_radians(),
                section: 0,
            })
            .collect();
        let chord = stations.iter().map(|s| s.chord).sum::<f64>() / stations.len() as f64;
        let data = estimate::estimate(&outline, (radius - hub) / chord).expect("data");
        let made = Rotor::new(blades, hub, radius, stations, vec![data]).expect("a rotor");
        let at = |advance: f64, turns: f64| {
            let operation = Operation {
                speed: advance * turns / 60.0 * 2.0 * radius,
                rotation: rpm(turns),
                air,
            };
            made.performance(&operation, &Control::none())
                .expect("a performance")
        };
        let standing_rows = rows(folder, words[5]);
        let fast: Vec<_> = standing_rows.iter().filter(|r| r[0] > 4000.0).collect();
        let standing: Vec<(f64, f64)> = fast
            .iter()
            .map(|row| {
                let found = at(0.0, row[0]);
                (found.ct / row[1] - 1.0, found.cp / row[2] - 1.0)
            })
            .collect();
        // Until the thrust has fallen to 30 % of standing: near zero a share
        // means nothing.
        let still = fast.iter().map(|r| r[1]).sum::<f64>() / fast.len() as f64;
        let (mut flight, mut best) = (Vec::new(), (0.0f64, 0.0f64));
        for file in words[6..].iter().filter(|w| !w.is_empty()) {
            let (file, turns) = file.split_once('@').expect("file@rpm");
            let turns: f64 = turns.parse().expect("rpm");
            for row in rows(folder, file).iter().filter(|r| r[1] > 0.3 * still) {
                let found = at(row[0], turns);
                flight.push((found.ct / row[1] - 1.0, found.cp / row[2] - 1.0));
                best.0 = best.0.max(found.efficiency.unwrap_or(0.0));
                best.1 = best.1.max(row[3]);
            }
        }
        let (standing, flight) = (means(&standing), means(&flight));
        println!(
            "{}: standing thrust {:+.1} % power {:+.1} %, in flight thrust {:+.1} % power {:+.1} %, best efficiency {:.3} measured {:.3}",
            words[0], standing.0, standing.1, flight.0, flight.1, best.0, best.1
        );
        // What the study's report and the user guide promise.
        assert!(standing.0.abs() < 12.0 && standing.1.abs() < 20.0);
        assert!(flight.0.abs() < 22.0 && flight.1.abs() < 20.0);
        assert!((best.0 - best.1).abs() < 0.05);
        held += 1;
    }
    assert!(held > 0, "propellers.tsv names no propeller");
}
