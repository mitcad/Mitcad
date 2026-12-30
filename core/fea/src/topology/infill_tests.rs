// SPDX-License-Identifier: MIT
//! The infill optimisation's parts by hand (mitcad#6068): the levels'
//! densities and their assignment under the budget, the update's volume,
//! small pieces, and the zones' surfaces.

use super::*;
use crate::printed::GYROID;

fn voxel(density: f64, energy: f64) -> InteriorVoxel {
    InteriorVoxel {
        fraction: 0.0,
        density,
        energy,
    }
}

#[test]
fn the_levels_are_the_floor_and_the_stiffness_means_of_the_loaded_voxels() {
    // Two groups, 0.2 and 0.6, and voxels at the floor, which pull nothing.
    let mut voxels = vec![voxel(0.1, 5.0); 50];
    voxels.extend(vec![voxel(0.2, 1.0); 20]);
    voxels.extend(vec![voxel(0.6, 1.0); 10]);
    assert_eq!(
        level_densities(GYROID, [0.1, 0.7], 3, &voxels),
        vec![0.1, 0.2, 0.6]
    );
    // One upper level: the centre of s weighted by s times the energy, 20
    // voxels of 0.2^1.5 and 10 at the bound of an isotropic infill, 0.6 /
    // (2 − 0.6), which 0.6^1.5 is over; turned back on the bound, which is
    // the lower from 38 % on: ρ = 2 s / (1 + s).
    let (a, b) = (0.2f64.powf(1.5), 0.6 / 1.4);
    let centre = (20.0 * a * a + 10.0 * b * b) / (20.0 * a + 10.0 * b);
    let by_hand = (2.0 * centre / (1.0 + centre) * 1000.0).round() / 1000.0;
    assert_eq!(
        level_densities(GYROID, [0.1, 0.7], 2, &voxels),
        vec![0.1, by_hand]
    );
    // Every voxel alike: one upper level, not three times the same.
    let alike = vec![voxel(0.3, 1.0); 10];
    assert_eq!(
        level_densities(GYROID, [0.1, 0.7], 4, &alike),
        vec![0.1, 0.3]
    );
}

#[test]
fn the_levels_are_assigned_to_the_loaded_voxels_within_the_budget() {
    // Ten voxels of one density with rising energies, two levels; the
    // budget holds the floor everywhere and four voxels at 0.5.
    let voxels: Vec<InteriorVoxel> = (0..10).map(|i| voxel(0.26, 1.0 + i as f64)).collect();
    let densities = [0.1, 0.5];
    let most = [1u8; 10];
    let budget = 10.0 * 0.1 + 4.0 * 0.4 + 0.1;
    let levels = assign_levels(GYROID, &densities, &voxels, &most, budget);
    assert_eq!(levels, vec![0, 0, 0, 0, 0, 0, 1, 1, 1, 1]);
    // Equal voxels all turn at one multiplier: as many as the budget holds.
    let alike = vec![voxel(0.26, 1.0); 10];
    let levels = assign_levels(GYROID, &densities, &alike, &most, budget);
    assert_eq!(levels.iter().filter(|k| **k == 1).count(), 4);
    // A voxel held to the lowest level stays there.
    let mut held = most;
    held[9] = 0;
    let levels = assign_levels(GYROID, &densities, &voxels, &held, budget);
    assert_eq!(levels, vec![0, 0, 0, 0, 0, 1, 1, 1, 1, 0]);
    // A budget for all: every voxel at the highest.
    let levels = assign_levels(GYROID, &densities, &voxels, &most, 5.0);
    assert_eq!(levels, vec![1; 10]);
}

#[test]
fn the_update_keeps_the_volume_the_limits_and_the_move() {
    let x = [0.3; 4];
    let dc = [-4.0, -1.0, -1.0, -0.01];
    let dv = [1.0; 4];
    let new = update(&x, &dc, &dv, &[0.2; 4], 1.2, [0.1, 0.7]);
    assert!((new.iter().sum::<f64>() - 1.2).abs() < 1e-6, "{new:?}");
    assert!(new[0] > new[1] && new[1] == new[2] && new[2] > new[3]);
    assert!(new.iter().all(|v| (0.1..=0.5 + 1e-12).contains(v)));
}

fn results(cells: [usize; 3], level: Vec<u8>, zones: &[f64]) -> InfillResults {
    let interior = level.iter().filter(|k| **k < SHELL).count() as f64;
    InfillResults {
        grid: VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells,
        },
        density: vec![0.0; level.len()],
        zones: zones
            .iter()
            .enumerate()
            .map(|(k, &density)| InfillZone {
                density,
                share: level.iter().filter(|l| usize::from(**l) == k).count() as f64 / interior,
            })
            .collect(),
        level,
        wall_loops: 1,
        trials: Vec::new(),
        uniform: UniformInfill {
            wall_loops: 1,
            density: 0.2,
            mass: 0.0,
            compliance: 0.0,
            material_safety: None,
            layer_safety: None,
        },
        budget: 0.0,
        member_size: 1.0,
        filter_radius: 1.6,
        history: Vec::new(),
        stopped: false,
        lightest: None,
    }
}

#[test]
fn a_zone_of_the_whole_interior_is_all_of_it_and_no_more() {
    // Shells of many covered fractions: a voxel outside the part and one
    // all shell first, which hold nothing.
    for count in 1..200 {
        let mut roles = vec![Role::Void, Role::Design];
        let mut fraction = vec![0.0, 1.0];
        for i in 0..count {
            roles.push(Role::Design);
            fraction.push(0.1 + 0.07 * f64::from(i % 11));
        }
        let interior = interior_of(&roles, &fraction);
        let zone = fraction[2..].iter().fold(0.0, |held, f| held + (1.0 - f));
        assert_eq!(zone / interior, 1.0, "{count} voxels");
        let cells = f64::from(count) + 1.0 - fraction.iter().sum::<f64>();
        assert!((interior - cells).abs() < 1e-9, "{interior}, {cells}");
    }
    // A part that is all shell has none.
    assert!(interior_of(&[Role::Design; 3], &[1.0; 3]) <= 0.0);
}

#[test]
fn small_pieces_of_a_level_go_to_the_one_below() {
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells: [10, 1, 1],
    };
    let cells: Vec<usize> = (0..10).collect();
    // Two voxels of level 2 within four of level 1, and one of level 1.
    let levels = [0, 1, 2, 2, 1, 0, 0, 1, 0, 0];
    let mut most = [2u8; 10];
    assert!(limit_small_pieces(&grid, &cells, &levels, 3, 3, &mut most));
    assert_eq!(most, [2, 2, 1, 1, 2, 2, 2, 0, 2, 2]);
    let kept = [0, 1, 1, 1, 1, 0, 0, 0, 0, 0];
    assert!(!limit_small_pieces(&grid, &cells, &kept, 3, 3, &mut most));
}

#[test]
fn the_zones_are_closed_nested_and_reach_through_the_shell() {
    // A 16 × 8 × 8 part, one voxel of shell, its left half denser.
    let cells = [16, 8, 8];
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells,
    };
    let level: Vec<u8> = (0..grid.cell_count())
        .map(|c| {
            let ijk = grid.cell_coords(c);
            if (0..3).any(|d| ijk[d] == 0 || ijk[d] == cells[d] - 1) {
                SHELL
            } else {
                u8::from(ijk[0] < 8)
            }
        })
        .collect();
    let results = results(cells, level, &[0.1, 0.5]);
    // The part's edges are rounded: a voxel on one, always the shell's, may
    // be left out of its zone.
    let on_an_edge = |ijk: [usize; 3]| {
        (0..3)
            .filter(|&d| ijk[d] == 0 || ijk[d] == cells[d] - 1)
            .count()
            >= 2
    };
    let zones = results.zone_surfaces();
    assert_eq!(zones.len(), 2);
    for zone in &zones {
        assert!(zone.is_closed());
        assert_eq!(zone.dropped, 0);
    }
    // The lowest holds the part (rounded at its edges), the denser one its
    // left half: about 9 × 10 × 10 with the voxel around the part.
    assert!(
        zones[0].volume() > 16.0 * 8.0 * 8.0,
        "{}",
        zones[0].volume()
    );
    let half = zones[1].volume();
    assert!((700.0..1000.0).contains(&half), "{half}");
    let inside = grid::inside(&grid, &triangles_of(&zones[1]));
    for (cell, inside) in inside.iter().enumerate() {
        let ijk = grid.cell_coords(cell);
        if ijk[0] >= 8 || !on_an_edge(ijk) {
            assert_eq!(*inside, ijk[0] < 8, "voxel {ijk:?}");
        }
    }
    // The density anywhere: the shell's and beyond is the infill's beside.
    let field = results.zone_field();
    assert_eq!(field.at([0.2, 4.0, 4.0]), 0.5);
    assert_eq!(field.at([20.0, 4.0, 4.0]), 0.1);
    assert!((results.mean_density() - 0.3).abs() < 0.03);
}

#[test]
fn the_settings_are_refused_in_words() {
    let layout = PrintLayout {
        layer_height: 0.2,
        line_width: 0.45,
        wall_loops: 2,
        top_layers: 4,
        bottom_layers: 3,
        infill_density: 0.2,
        infill_pattern: "gyroid".to_owned(),
        build: [0.0, 0.0, 1.0],
    };
    let settings = InfillSettings::of(&layout);
    assert_eq!(settings.wall_loops, [2, 4]);
    assert_eq!(
        (settings.floor, settings.cap, settings.levels),
        (0.1, 0.7, 3)
    );
    assert!(settings.check().is_ok());
    let refused = |change: &dyn Fn(&mut InfillSettings)| {
        let mut settings = settings.clone();
        change(&mut settings);
        settings.check().unwrap_err()
    };
    assert_eq!(
        refused(&|s| s.target = 0.05),
        "the target infill 5 % must be from the lowest density 10 % to the highest 70 %"
    );
    assert!(refused(&|s| s.levels = 6).contains("2 to 5 levels"));
    assert!(refused(&|s| s.floor = 0.8).contains("below the highest"));
    assert!(refused(&|s| s.wall_loops = [3, 2]).contains("fewer to more"));
    assert!(refused(&|s| s.wall_loops = [1, 40]).contains("at most 20"));
}
