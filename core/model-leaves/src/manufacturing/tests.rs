// SPDX-License-Identifier: MIT
//! The Manufacturing Check's geometry (mitcad#7292) on outlines and meshes
//! built here, no kernel: a flat pattern's holes, webs and blank by hand
//! measures; a block with a square pocket (four sharp corners, two setups),
//! with a pocket closed by a roof (reached by nothing), a drilled hole's
//! floor and turn; a mold's undercut, draft and thick place.

use std::f64::consts::PI;

use super::flat::{self, Contour, Fault, SheetLimits};
use super::limits::{LIMITS, check_limit, limit_of};
use super::milling::{self, Cutters, Reached};
use super::molding;
use super::{CylinderFace, Surface, rounds, walls};
use crate::exchange::TriangleMesh;

fn never() -> bool {
    false
}

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Contour {
    Contour::polygon(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

#[test]
fn a_flat_patterns_holes_are_measured_to_bends_edges_and_one_another() {
    let sheet = flat::Sheet {
        outer: vec![rectangle(0.0, 0.0, 100.0, 60.0)],
        holes: vec![
            Contour::circle([20.0, 10.0], 3.0), // 7 from the edge, 3 from the bend
            Contour::circle([50.0, 2.5], 2.0),  // 0.5 from the edge
            Contour::circle([57.0, 2.6], 4.0),  // its web with the one before: 1.0007
            Contour::circle([80.0, 50.0], 0.4), // too small
            rectangle(40.0, 40.0, 10.0, 0.8),   // too narrow a slot
            Contour::circle([80.0, 20.0], 3.0), // in the bend
        ],
        bends: vec![rectangle(0.0, 16.0, 100.0, 6.0)],
    };
    let limits = SheetLimits {
        hole_to_bend: Some(4.0),
        hole_to_edge: Some(1.0),
        smallest_hole: Some(1.0),
        smallest_web: Some(1.5),
    };
    let found = flat::check(&sheet, &limits, &never).unwrap();
    let of = |fault: Fault| {
        found
            .iter()
            .find(|f| f.fault == fault)
            .unwrap_or_else(|| panic!("no {fault:?}: {found:?}"))
            .span
            .distance
    };
    near(of(Fault::HoleToBend { hole: 0, bend: 0 }), 3.0);
    near(of(Fault::HoleToBend { hole: 5, bend: 0 }), 0.0);
    near(of(Fault::HoleToEdge { hole: 1 }), 0.5);
    near(
        of(Fault::Web {
            first: 1,
            second: 2,
        }),
        7f64.hypot(0.1) - 6.0,
    );
    near(of(Fault::SmallHole { hole: 3 }), 0.8);
    near(of(Fault::NarrowSlot { hole: 4 }), 0.8);
    // The third hole reaches over the edge: said once more, at the edge.
    near(of(Fault::HoleToEdge { hole: 2 }), 0.0);
    assert_eq!(found.len(), 7, "{found:?}");
    assert!(flat::check(&sheet, &limits, &|| true).is_err());
    assert!(
        flat::check(&sheet, &SheetLimits::default(), &never)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_slots_width_is_between_the_sides_that_face_each_other() {
    // An L of 2 mm arms: narrower than its hull anywhere.
    let bent = Contour::polygon(vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 2.0],
        [2.0, 2.0],
        [2.0, 10.0],
        [0.0, 10.0],
    ]);
    near(flat::width(&bent).distance, 2.0);
    // The other way round, and a slot with round ends, 3 mm wide.
    let mut round = Vec::new();
    for i in 0..=24 {
        let a = PI * f64::from(i) / 24.0 - PI / 2.0;
        round.push([20.0 + 1.5 * a.cos(), 1.5 * a.sin()]);
    }
    for i in 0..=24 {
        let a = PI * f64::from(i) / 24.0 + PI / 2.0;
        round.push([1.5 * a.cos(), 1.5 * a.sin()]);
    }
    // (Its ends are drawn with short lines, just inside the arcs.)
    let drawn = flat::width(&Contour::polygon(round.clone())).distance;
    assert!((drawn - 3.0).abs() < 0.01, "{drawn}");
    round.reverse();
    let turned = flat::width(&Contour::polygon(round)).distance;
    assert!((turned - 3.0).abs() < 0.01, "{turned}");
    near(flat::width(&Contour::circle([1.0, 1.0], 2.0)).distance, 4.0);
}

#[test]
fn an_outlines_pieces_are_chained_whichever_way_they_run() {
    let square = Contour::chained(vec![
        vec![[0.0, 0.0], [10.0, 0.0]],
        vec![[10.0, 5.0], [10.0, 0.0]],
        vec![[10.0, 5.0], [0.0, 5.0]],
        vec![[0.0, 0.0], [0.0, 5.0]],
    ]);
    assert_eq!(
        square.points,
        [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]]
    );
    let first_turned = Contour::chained(vec![
        vec![[10.0, 0.0], [0.0, 0.0]],
        vec![[10.0, 0.0], [10.0, 5.0]],
        vec![[10.0, 5.0], [0.0, 0.0]],
    ]);
    assert_eq!(first_turned.points, [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
    assert!(square.holds([5.0, 2.0]) && !square.holds([5.0, 6.0]));
    assert!(square.beside([5.0, 0.05], 0.1) && !square.beside([5.0, 2.0], 0.1));
    near(square.narrow_side(), 5.0);
    let circle = Contour::circle([20.0, 2.0], 1.0);
    near(
        flat::reach([5.0, 2.0], [1.0, 0.0], &[&square]).unwrap(),
        5.0,
    );
    near(
        flat::reach([11.0, 2.0], [1.0, 0.0], &[&square, &circle]).unwrap(),
        8.0,
    );
    assert_eq!(flat::reach([11.0, 2.0], [0.0, 1.0], &[&square]), None);
    assert_eq!(circle.rim(8, 0.5).len(), 8);
    let moved = circle.moved(&|p| [p[0] + 1.0, -p[1]]);
    assert_eq!(moved.circle, Some(([21.0, -2.0], 1.0)));
}

#[test]
fn a_blank_is_turned_to_go_on_the_sheet() {
    // 100 x 40 turned by 30 degrees.
    let (c, s) = ((PI / 6.0).cos(), (PI / 6.0).sin());
    let points: Vec<[f64; 2]> = [[0.0, 0.0], [100.0, 0.0], [100.0, 40.0], [0.0, 40.0]]
        .iter()
        .map(|p: &[f64; 2]| [p[0] * c - p[1] * s, p[0] * s + p[1] * c])
        .collect();
    let [a, b] = flat::blank(&points, Some([50.0, 120.0])).unwrap();
    near(a, 100.0);
    near(b, 40.0);
    let [a, b] = flat::blank(&points, None).unwrap();
    near(a, 100.0);
    near(b, 40.0);
}

#[test]
fn every_limit_has_its_own_key_and_a_default_it_takes_itself() {
    for (i, limit) in LIMITS.iter().enumerate() {
        assert!(LIMITS[..i].iter().all(|l| l.key != limit.key));
        assert_eq!(limit_of(limit.key), Some(limit));
        if let Some(default) = limit.default {
            check_limit(limit.key, default).unwrap();
        }
    }
    assert!(check_limit("hole_to_bend", 0.0).is_err());
    assert!(check_limit("setups", 2.5).is_err());
    assert!(check_limit("smallest_draft", 0.0).is_ok());
    assert!(check_limit("magic", 1.0).is_err());
}

/// A mesh with each triangle's face.
#[derive(Default)]
struct Faced {
    mesh: TriangleMesh,
    faces: Vec<u32>,
}

impl Faced {
    /// The rectangle from `origin` along `u` and `v`, facing `u × v`.
    fn rect(&mut self, face: u32, origin: [f64; 3], u: [f64; 3], v: [f64; 3]) {
        let at = |a: f64, b: f64| -> [f64; 3] {
            std::array::from_fn(|i| origin[i] + a * u[i] + b * v[i])
        };
        self.quad(
            face,
            [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)],
        );
    }

    fn quad(&mut self, face: u32, p: [[f64; 3]; 4]) {
        let first = self.mesh.vertices.len() as u32;
        self.mesh.vertices.extend(p);
        self.mesh
            .triangles
            .extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        self.faces.extend([face, face]);
    }

    fn surface(&self) -> Surface<'_> {
        Surface::new(&self.mesh, &self.faces)
    }

    /// The box from `min` to `max` facing out, its faces `first` and on:
    /// -z, +z, -y, +y, -x, +x.
    fn boxed(&mut self, first: u32, min: [f64; 3], max: [f64; 3]) {
        let [dx, dy, dz] = std::array::from_fn(|i| max[i] - min[i]);
        let (x, y, z) = ([dx, 0.0, 0.0], [0.0, dy, 0.0], [0.0, 0.0, dz]);
        self.rect(first, min, y, x);
        self.rect(first + 1, [min[0], min[1], max[2]], x, y);
        self.rect(first + 2, min, x, z);
        self.rect(first + 3, [min[0], max[1], min[2]], z, x);
        self.rect(first + 4, min, z, y);
        self.rect(first + 5, [max[0], min[1], min[2]], y, z);
    }

    /// The box from `min` to `max` as a void, facing in.
    fn void(&mut self, first: u32, min: [f64; 3], max: [f64; 3]) {
        let start = self.mesh.triangles.len();
        self.boxed(first, min, max);
        for t in &mut self.mesh.triangles[start..] {
            t.swap(1, 2);
        }
    }
}

/// A 40 x 40 x 20 block with a 20 x 20 pocket 10 deep in its top: bottom 0,
/// sides 1 to 4, top 5, floor 6, walls 7 to 10 (x = 10, x = 30, y = 10,
/// y = 30). Its triangles share the pocket's corners.
fn pocket_block() -> Faced {
    let mut m = Faced::default();
    let (x, y, z) = ([40.0, 0.0, 0.0], [0.0, 40.0, 0.0], [0.0, 0.0, 20.0]);
    m.rect(0, [0.0; 3], y, x);
    m.rect(1, [0.0; 3], x, z);
    m.rect(2, [0.0, 40.0, 0.0], z, x);
    m.rect(3, [0.0; 3], z, y);
    m.rect(4, [40.0, 0.0, 0.0], y, z);
    let (o, i) = (
        [[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]],
        [[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]],
    );
    for k in 0..4 {
        let n = (k + 1) % 4;
        let top = |p: [f64; 2]| [p[0], p[1], 20.0];
        m.quad(5, [top(o[k]), top(o[n]), top(i[n]), top(i[k])]);
    }
    let (x, y, z) = ([20.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 10.0]);
    m.rect(6, [10.0, 10.0, 10.0], x, y);
    m.rect(7, [10.0, 10.0, 10.0], y, z);
    m.rect(8, [30.0, 10.0, 10.0], z, y);
    m.rect(9, [10.0, 10.0, 10.0], z, x);
    m.rect(10, [10.0, 30.0, 10.0], x, z);
    m
}

fn six() -> Vec<[f64; 3]> {
    milling::directions(&[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]])
}

#[test]
fn directions_are_tried_both_ways_and_once() {
    let six = six();
    assert_eq!(six.len(), 6);
    let more = milling::directions(&[[0.0, 0.0, 1.0], [0.0, 0.0, -3.0], [1.0, 1.0, 0.0], [0.0; 3]]);
    assert_eq!(more.len(), 4, "{more:?}");
}

#[test]
fn a_square_pocket_has_four_sharp_corners_and_needs_two_setups() {
    let m = pocket_block();
    let surface = m.surface();
    let reached = Reached::new(&surface, six(), &never, &mut |_, _| {}).unwrap();
    assert!(reached.hidden_patches(&surface, None).is_empty());
    assert_eq!(reached.setups(&surface).len(), 2);
    let corners = milling::sharp_corners(&surface, &reached);
    assert_eq!(corners.len(), 4, "{corners:?}");
    for corner in &corners {
        near(corner.length, 10.0);
        assert!(corner.faces.iter().all(|f| (7..=10).contains(f)));
        near((corner.from[2] - corner.to[2]).abs(), 10.0);
    }
    assert!(Reached::new(&surface, six(), &|| true, &mut |_, _| {}).is_err());
}

#[test]
fn a_thin_wall_and_a_narrow_slot_are_one_place_each() {
    let m = pocket_block();
    let surface = m.surface();
    // The walls round the pocket and its floor are 10 thick, one place.
    assert!(
        walls::thin_walls(&surface, 9.9, None, &never)
            .unwrap()
            .is_empty()
    );
    let thin = walls::thin_walls(&surface, 10.5, None, &never).unwrap();
    assert_eq!(thin.len(), 1, "{thin:?}");
    assert!((thin[0].thickness - 10.0).abs() < 1e-6);
    assert!(thin[0].patch.faces.contains(&6) && thin[0].patch.faces.contains(&7));
    // The pocket is 20 wide.
    let none = |_: usize| false;
    assert!(
        walls::narrow_slots(&surface, 19.9, &none, None, &never)
            .unwrap()
            .is_empty()
    );
    let slots = walls::narrow_slots(&surface, 20.5, &none, None, &never).unwrap();
    assert!((slots[0].thickness - 20.0).abs() < 1e-6, "{slots:?}");
    assert!(slots[0].patch.faces.iter().all(|f| (7..=10).contains(f)));
    let all = |_: usize| true;
    assert!(
        walls::narrow_slots(&surface, 20.5, &all, None, &never)
            .unwrap()
            .is_empty()
    );
    assert!(walls::thin_walls(&surface, 10.5, None, &|| true).is_err());
}

#[test]
fn a_void_inside_is_reached_from_nowhere() {
    let mut m = Faced::default();
    m.boxed(0, [0.0; 3], [40.0, 40.0, 40.0]);
    m.void(6, [10.0; 3], [30.0, 30.0, 30.0]);
    let surface = m.surface();
    let reached = Reached::new(&surface, six(), &never, &mut |_, _| {}).unwrap();
    let hidden = reached.hidden_patches(&surface, None);
    assert_eq!(hidden.len(), 1);
    near(hidden[0].area, 2400.0);
    assert_eq!(hidden[0].faces, [6, 7, 8, 9, 10, 11]);
    // From above alone the bottom is not reached either, unless the part
    // lies on it.
    let above = vec![[0.0, 0.0, 1.0]];
    let reached = Reached::new(&surface, above, &never, &mut |_, _| {}).unwrap();
    assert_eq!(reached.hidden_patches(&surface, None).len(), 2);
    let held = Some([0.0, 0.0, -1.0]);
    assert_eq!(reached.hidden_patches(&surface, held).len(), 1);
}

/// A tube's wall of `n` facets facing its axis, from z 0 to `depth`, over
/// `turn` degrees, and with `floor` a flat floor at z 0 facing up.
fn tube(radius: f64, depth: f64, n: usize, turn: f64, floor: bool) -> Faced {
    let mut m = Faced::default();
    let rim = |k: usize, z: f64| {
        let a = (turn * k as f64 / n as f64).to_radians();
        [5.0 + radius * a.cos(), 5.0 + radius * a.sin(), z]
    };
    for k in 0..n {
        m.quad(
            0,
            [
                rim(k, 0.0),
                rim(k, depth),
                rim(k + 1, depth),
                rim(k + 1, 0.0),
            ],
        );
        if floor {
            let first = m.mesh.vertices.len() as u32;
            m.mesh
                .vertices
                .extend([[5.0, 5.0, 0.0], rim(k, 0.0), rim(k + 1, 0.0)]);
            m.mesh.triangles.push([first, first + 1, first + 2]);
            m.faces.push(1);
        }
    }
    m
}

fn cylinder(radius: f64) -> CylinderFace {
    CylinderFace {
        face: 0,
        origin: [5.0, 5.0, 0.0],
        axis: [0.0, 0.0, 1.0],
        radius,
        internal: true,
    }
}

#[test]
fn a_hole_goes_all_round_and_a_corner_part_of_the_way() {
    let hole = tube(3.0, 12.0, 32, 360.0, true);
    let surface = hole.surface();
    let found = rounds(&surface, &[cylinder(3.0)]);
    assert_eq!(found.len(), 1);
    assert!(found[0].is_hole(), "{}", found[0].turn);
    near(found[0].depth(), 12.0);
    assert_eq!(milling::flat_floors(&surface, &found), [Some(1)]);

    let corner = tube(3.0, 12.0, 8, 90.0, false);
    let surface = corner.surface();
    let found = rounds(&surface, &[cylinder(3.0)]);
    assert!(!found[0].is_hole());
    assert!((found[0].turn - 90.0).abs() < 1e-6, "{}", found[0].turn);
    let up = vec![[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    let reached = Reached::new(&surface, up, &never, &mut |_, _| {}).unwrap();
    // 12 deep: 4 diameters deep a 3 mm end mill reaches, its radius 1.5.
    let rule = Cutters::Rule {
        smallest: 3.0,
        depth_ratio: 4.0,
    };
    assert!(milling::tight_corners(&found, &reached, &rule).is_empty());
    // Only an 8 mm one of the library reaches that deep.
    let tools = Cutters::Tools(vec![(4.0, 10.0), (8.0, 30.0), (12.0, 40.0)]);
    let tight = milling::tight_corners(&found, &reached, &tools);
    assert_eq!(tight.len(), 1);
    assert_eq!(tight[0].needed, Some(4.0));
    let none = Cutters::Tools(vec![(4.0, 10.0)]);
    let tight = milling::tight_corners(&found, &reached, &none);
    assert_eq!(tight[0].needed, None);
}

/// A 60 x 40 plate 2 thick whose sides lean by `lean` mm over its thickness
/// towards the top, and on it a block to z = 2 + `up`, 12 x 12.
fn plate(lean: f64, up: f64) -> Faced {
    let mut m = Faced::default();
    let (low, high) = (
        [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]],
        [
            [lean, lean],
            [60.0 - lean, lean],
            [60.0 - lean, 40.0 - lean],
            [lean, 40.0 - lean],
        ],
    );
    let at = |p: [f64; 2], z: f64| [p[0], p[1], z];
    m.quad(
        0,
        [
            at(low[0], 0.0),
            at(low[3], 0.0),
            at(low[2], 0.0),
            at(low[1], 0.0),
        ],
    );
    let inner = [[24.0, 14.0], [36.0, 14.0], [36.0, 26.0], [24.0, 26.0]];
    for k in 0..4 {
        let n = (k + 1) % 4;
        m.quad(
            2 + k as u32,
            [
                at(low[k], 0.0),
                at(low[n], 0.0),
                at(high[n], 2.0),
                at(high[k], 2.0),
            ],
        );
        if up > 0.0 {
            m.quad(
                1,
                [
                    at(high[k], 2.0),
                    at(high[n], 2.0),
                    at(inner[n], 2.0),
                    at(inner[k], 2.0),
                ],
            );
            m.quad(
                6 + k as u32,
                [
                    at(inner[k], 2.0),
                    at(inner[n], 2.0),
                    at(inner[n], 2.0 + up),
                    at(inner[k], 2.0 + up),
                ],
            );
        }
    }
    let top = if up > 0.0 { inner } else { high };
    let z = 2.0 + up;
    m.quad(
        if up > 0.0 { 10 } else { 1 },
        [at(top[0], z), at(top[1], z), at(top[2], z), at(top[3], z)],
    );
    m
}

#[test]
fn a_mold_finds_low_draft_and_a_thick_place() {
    let up = [0.0, 0.0, 1.0];
    // Sides at atan(0.1 / 2) = 2.86 degrees: enough.
    let sound = plate(0.1, 0.0);
    let surface = sound.surface();
    let hidden = molding::undercut_triangles(&surface, up, &never).unwrap();
    assert!(molding::undercuts(&surface, &hidden).is_empty());
    assert!(molding::low_drafts(&surface, up, 1.0, &hidden).is_empty());
    let bulk = molding::bulk(&surface, &never).unwrap();
    assert!((bulk.usual - 2.0).abs() < 0.01, "{}", bulk.usual);
    assert!(molding::thicker_than(&surface, &bulk, 3.0).is_empty());

    // A straight block 8 high on it: four faces without draft, and thicker.
    let thick = plate(0.1, 8.0);
    let surface = thick.surface();
    let low = molding::low_drafts(&surface, up, 1.0, &[]);
    assert_eq!(low.iter().map(|l| l.face).collect::<Vec<_>>(), [6, 7, 8, 9]);
    assert!(low.iter().all(|l| l.draft.abs() < 1e-9));
    let bulk = molding::bulk(&surface, &never).unwrap();
    let found = molding::thicker_than(&surface, &bulk, 3.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        (found[0].thickness - 10.0).abs() < 0.2,
        "{}",
        found[0].thickness
    );
    assert!(molding::bulk(&surface, &|| true).is_err());
}

#[test]
fn a_recess_in_the_side_is_hidden_from_both_halves() {
    let mut m = Faced::default();
    m.boxed(0, [0.0; 3], [40.0, 40.0, 40.0]);
    // A closed void stands for the recess: nothing pulls out of it.
    m.void(6, [10.0; 3], [30.0, 30.0, 30.0]);
    let surface = m.surface();
    let hidden = molding::undercut_triangles(&surface, [0.0, 0.0, 1.0], &never).unwrap();
    let found = molding::undercuts(&surface, &hidden);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].faces, [6, 7, 8, 9, 10, 11]);
    // No direction frees it; the first is kept.
    let (pull, _) = molding::best_pull(&surface, &six(), 1.0, &never)
        .unwrap()
        .unwrap();
    assert_eq!(pull, [0.0, 0.0, 1.0]);
}
