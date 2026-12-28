// SPDX-License-Identifier: MIT
//! The openings (`docs/wings.md`, "Cutouts").

use std::f64::consts::PI;

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_vec3::vec2::Vec2;
use mitcad_vec3::{Vec3, cross, dot, norm, sub};
use mitcad_wing::envelope::flat_outline;
use mitcad_wing::layout::{Half, Seat, layout, seat};
use mitcad_wing::openings::{Opening, openings};
use mitcad_wing::spars::{Allowances, Member, Run, RunSection, members};
use mitcad_wing::{
    Cutout, CutoutKind, Distribution, Orientation, RibMode, RibShape, Side, SparPath, SparSection,
    SparSpec, Wing,
};

use crate::support::{
    area, dots, group, names, near, off_plane, outline, prism, reach, seat_at, shape, spar,
    tapered, wing,
};

const ROD: SparSection = SparSection::Rod { diameter: 12.0 };

fn all(wing: &Wing, spars: &[SparSpec]) -> Vec<Member> {
    spars
        .iter()
        .flat_map(|s| members(wing, &[], s, Allowances::default()).unwrap())
        .collect()
}

fn cut(
    wing: &Wing,
    seat: &Seat,
    shape: &RibShape,
    spars: &[SparSpec],
    cutout: Cutout,
) -> Vec<Opening> {
    let rib = flat_outline(wing, seat, shape).unwrap();
    openings(seat, &rib, shape.mode, &all(wing, spars), &|_| cutout).unwrap()
}

fn cutout(kind: CutoutKind) -> Cutout {
    Cutout {
        kind,
        clearance: 0.15,
    }
}

/// The opening of a 12 mm rod at the quarter chord, in the middle of the
/// straight wing.
fn one(shape: &RibShape, kind: CutoutKind) -> Vec<Opening> {
    let wing = prism();
    let seat = seat_at(&wing, 250.0, shape);
    let spars = [spar(7, ROD, [0.25, 0.25], 1)];
    cut(&wing, &seat, shape, &spars, cutout(kind))
}

/// The ticket's: 12 mm and 0.15 mm round it give 12.3 mm.
#[test]
fn a_tube_square_to_the_rib_has_a_round_hole() {
    let found = one(&shape(), CutoutKind::Hole);
    assert_eq!(found.len(), 1);
    let hole = &found[0];
    assert_eq!((hole.spar, hole.panel, hole.inside), (7, 0, true));
    assert!(hole.volume.is_empty());
    assert_eq!(hole.outline.len(), 1);
    let SegmentGeometry::Circle { center, radius, .. } = hole.outline[0].geometry else {
        panic!("not a circle: {:?}", hole.outline);
    };
    near(2.0 * radius, 12.3, 1e-9);
    near(center[0].hypot(center[1]), 0.0, 1e-9);
    assert_eq!(names(&hole.outline), ["round"]);
}

/// Askew by 30 degrees through 3 mm: two ellipses `3 tan 30` apart along
/// their greater axis and the lines that touch both, so the area is
/// `pi 6.15^2 / cos 30 + 2 · 6.15 · 3 tan 30`.
#[test]
fn an_oblique_hole_clears_the_whole_thickness() {
    let lean = RibShape {
        orientation: Orientation::Angle(30f64.to_radians()),
        ..shape()
    };
    let found = one(&lean, CutoutKind::Hole);
    let hole = &found[0];
    assert!(hole.inside);
    // Whichever comes first, the two rounds and the two straight pieces.
    let mut called = names(&hole.outline);
    called.sort_unstable();
    assert_eq!(called, ["round", "round2", "side", "side2"]);
    let points = outline(&hole.outline);
    near(area(&points), 158.50908, 0.01);
    let [front, rear] = reach(&points, 0);
    near(
        rear - front,
        2.0 * 6.15 / 0.75f64.sqrt() + 3.0 / 3f64.sqrt(),
        1e-3,
    );
    let [low, high] = reach(&points, 1);
    near(low, -6.15, 1e-3);
    near(high, 6.15, 1e-3);
}

#[test]
fn a_bar_has_four_straight_sides() {
    let wing = prism();
    let seat = seat_at(&wing, 250.0, &shape());
    let bar = SparSection::Rectangle {
        width: 10.0,
        height: 4.0,
    };
    let spars = [spar(1, bar, [0.25, 0.25], 1)];
    let found = cut(&wing, &seat, &shape(), &spars, cutout(CutoutKind::Hole));
    assert_eq!(found[0].outline.len(), 4);
    let points = outline(&found[0].outline);
    near(area(&points), 10.3 * 4.3, 1e-9);
    near(reach(&points, 0)[0], -5.15, 1e-9);
    near(reach(&points, 1)[1], 2.15, 1e-9);
}

/// A bar's opening has the bar's faces, each where the bar has it, in both
/// ways a rib is made, also when it is open above or the bar goes through
/// askew: then its two sections lie beside each other along the chord, on
/// the same two lines above and below.
#[test]
fn an_opening_with_corners_is_called_after_the_members_faces() {
    let bar = SparSection::Rectangle {
        width: 10.0,
        height: 4.0,
    };
    let wing = prism();
    let flat = shape();
    let conforming = RibShape {
        mode: RibMode::Conforming,
        ..shape()
    };
    let askew = RibShape {
        orientation: Orientation::Angle(30f64.to_radians()),
        ..shape()
    };
    // The plane's coordinates start where the root's quarter chord meets it
    // squarely: a rib turned by 30 degrees has its own at `250 sin 30`. It
    // meets the bar and the clearance, 5.15 mm to each side, over
    // `1 / cos 30` as much, and its 3 mm add `1.5 tan 30`.
    let turned = (
        125.0,
        5.15 / 30f64.to_radians().cos() + 1.5 * 30f64.to_radians().tan(),
    );
    for (shape, kind, (middle, half)) in [
        (flat, CutoutKind::Hole, (0.0, 5.15)),
        (flat, CutoutKind::SlotAbove, (0.0, 5.15)),
        (conforming, CutoutKind::Hole, (0.0, 5.15)),
        (conforming, CutoutKind::SlotAbove, (0.0, 5.15)),
        (askew, CutoutKind::Hole, turned),
    ] {
        let seat = seat_at(&wing, 250.0, &shape);
        let spars = [spar(1, bar, [0.25, 0.25], 1)];
        let found = cut(&wing, &seat, &shape, &spars, cutout(kind));
        let segment = |name: &str| {
            let of = |s: &&mitcad_model_base::segments::NamedSegment| s.name == name;
            let one = found[0].outline.iter().find(of).unwrap();
            dots(&one.geometry, 2)[1]
        };
        assert_eq!(found[0].outline.len(), 4);
        near(segment("front")[0], middle - half, 1e-9);
        near(segment("rear")[0], middle + half, 1e-9);
        near(segment("lower")[1], -2.15, 1e-9);
        assert!(segment("upper")[1] > 2.1);
        // What is cut from a conforming rib has the same four faces.
        for run in &found[0].volume {
            let loops = run.loops(0);
            let mut called = names(&loops[0]);
            called.sort_unstable();
            assert_eq!(called, ["front", "lower", "rear", "upper"]);
        }
    }
}

/// A bar that goes 0.005 mm aft and as much up in the rib's 3 mm: the hull
/// of its two sections has a slanted edge of 0.007 mm at two corners, too
/// short for one of a body. The opening goes on to the corner instead, and
/// is 0.005 mm wider and higher than one section.
#[test]
fn a_bar_a_little_askew_has_no_short_edges() {
    let lean: f64 = 0.005 / 3.0;
    let wing = wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[500.0, 0.0, lean.atan().to_degrees(), 300.0]],
    );
    let bar = SparSection::Rectangle {
        width: 10.0,
        height: 4.0,
    };
    let seat = seat_at(&wing, 250.0, &shape());
    let spars = [spar(1, bar, [0.25, 0.25 + lean * 500.0 / 300.0], 1)];
    let found = cut(&wing, &seat, &shape(), &spars, cutout(CutoutKind::Hole));
    let mut called = names(&found[0].outline);
    called.sort_unstable();
    assert_eq!(called, ["front", "lower", "rear", "upper"]);
    let points = outline(&found[0].outline);
    for (axis, wide) in [(0, 10.305), (1, 4.305)] {
        let [from, to] = reach(&points, axis);
        near(to - from, wide, 1e-4);
    }
    near(area(&points), 10.305 * 4.305, 2e-3);
}

/// A rib of 4 mm on the bend of a spar that goes up by 20 degrees: at its
/// inner face and in the bend a circle at 0, at its outer face an ellipse
/// at `2 tan 20` that is `6 / cos 20` high. Members of two panels end in
/// the station's plane, where the outer one's section is that high too.
#[test]
fn a_bend_in_the_rib_is_cleared() {
    let wing = wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[100.0, 0.0, 0.0, 300.0], [100.0, 0.0, 20.0, 300.0]],
    );
    let shape = RibShape {
        thickness: 4.0,
        ..shape()
    };
    let seat = seat_at(&wing, 100.0, &shape);
    let follow = SparPath::Follow {
        sweep: true,
        dihedral: true,
        twist: true,
    };
    for (path, lowest) in [(SparPath::PerPanel, -6.38507), (follow, -6.0)] {
        let spars = [SparSpec {
            path,
            ..spar(1, ROD, [0.25, 0.25], 2)
        }];
        let snug = Cutout {
            kind: CutoutKind::Hole,
            clearance: 0.0,
        };
        let found = cut(&wing, &seat, &shape, &spars, snug);
        assert_eq!(found.len(), 1);
        assert!(found[0].inside);
        let points = outline(&found[0].outline);
        let [low, high] = reach(&points, 1);
        near(low, lowest, 1e-3);
        near(high, 7.11300, 1e-3);
        let [front, rear] = reach(&points, 0);
        near(front, -6.0, 1e-3);
        near(rear, 6.0, 1e-3);
    }
}

#[test]
fn slots_and_recesses_go_out_of_the_rib() {
    for (kind, up) in [
        (CutoutKind::SlotAbove, true),
        (CutoutKind::RecessUpper, true),
        (CutoutKind::SlotBelow, false),
        (CutoutKind::RecessLower, false),
    ] {
        let found = one(&shape(), kind);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, kind);
        assert!(!found[0].inside);
        let points = outline(&found[0].outline);
        let [low, high] = reach(&points, 1);
        let (closed, open) = if up { (-low, high) } else { (high, -low) };
        near(closed, 6.15, 1e-3);
        // The section reaches 17.8 mm from the chord there.
        assert!(open > 18.0);
        near(reach(&points, 0)[1], 6.15, 1e-3);
    }
    assert!(one(&shape(), CutoutKind::None).is_empty());
}

/// A bar's slot is a rectangle from its closed side on, wherever the bar is:
/// its corners are above each other but for a rounding.
#[test]
fn a_bar_s_slot_has_its_four_corners() {
    let wing = prism();
    let seat = seat_at(&wing, 250.0, &shape());
    let bar = SparSection::Rectangle {
        width: 4.0,
        height: 8.0,
    };
    for percent in 10..=75 {
        let ratio = f64::from(percent) / 100.0;
        for (kind, up) in [
            (CutoutKind::SlotAbove, true),
            (CutoutKind::SlotBelow, false),
        ] {
            let spars = [spar(1, bar, [ratio, ratio], 1)];
            let found = cut(&wing, &seat, &shape(), &spars, cutout(kind));
            let points = outline(&found[0].outline);
            let mut called = names(&found[0].outline);
            called.sort_unstable();
            assert_eq!(called, ["front", "lower", "rear", "upper"], "{ratio}");
            let ([front, rear], [low, high]) = (reach(&points, 0), reach(&points, 1));
            near(rear - front, 4.3, 1e-9);
            near(area(&points), 4.3 * (high - low), 1e-6);
            // The member's own middle is 4.15 mm from the closed side.
            let closed = if up { low + 4.15 } else { high - 4.15 };
            let hole = cut(&wing, &seat, &shape(), &spars, cutout(CutoutKind::Hole));
            let [a, b] = reach(&outline(&hole[0].outline), 1);
            near(closed, 0.5 * (a + b), 1e-9);
        }
    }
}

#[test]
fn a_spar_behind_a_half_rib_has_no_opening() {
    let rear = RibShape {
        chord_start_ratio: 0.5,
        ..shape()
    };
    assert!(one(&rear, CutoutKind::Hole).is_empty());
    assert!(one(&rear, CutoutKind::SlotAbove).is_empty());
}

#[test]
fn a_conforming_rib_is_cut_with_the_member_itself() {
    let conforming = RibShape {
        mode: RibMode::Conforming,
        ..shape()
    };
    let found = one(&conforming, CutoutKind::Hole);
    let [run] = found[0].volume[..] else {
        panic!("one straight piece: {:?}", found[0].volume);
    };
    // The faces are at 248.5 and 251.5 mm, and it goes past both.
    near(run.from[2], 245.5, 1e-9);
    near(run.to[2], 254.5, 1e-9);
    let RunSection::Round { radius, bore: None } = run.section else {
        panic!("not round and full: {:?}", run.section);
    };
    near(radius, 6.15, 1e-12);
    assert!(one(&conforming, CutoutKind::SlotAbove)[0].volume.is_empty());
}

/// A cap on a tapered wing goes down by 0.36 mm across a rib of 20 mm. Its
/// recess goes down with it: 0.15 mm from it on its three sides, in both of
/// the rib's faces.
#[test]
fn a_recess_in_a_conforming_rib_goes_along_the_cap() {
    let wing = tapered();
    let conforming = RibShape {
        thickness: 20.0,
        mode: RibMode::Conforming,
        ..shape()
    };
    for (side, kind) in [
        (Side::Upper, CutoutKind::RecessUpper),
        (Side::Lower, CutoutKind::RecessLower),
    ] {
        let cap = SparSection::Cap {
            side,
            width: 10.0,
            thickness: 2.0,
        };
        let spars = [spar(1, cap, [0.3, 0.3], 1)];
        let seat = seat_at(&wing, 200.0, &conforming);
        let found = cut(&wing, &seat, &conforming, &spars, cutout(kind));
        let [run] = found[0].volume[..] else {
            panic!("one straight piece: {:?}", found[0].volume);
        };
        let member = all(&wing, &spars).remove(0);
        let (RunSection::Corners { outer: own, .. }, RunSection::Corners { outer: open, .. }) =
            (member.runs[0].section, run.section)
        else {
            panic!("a cap has corners");
        };
        // The corners inside the rib and those that go out of it.
        let (inner, away) = match side {
            Side::Upper => ([3, 2], [0, 1]),
            Side::Lower => ([0, 1], [3, 2]),
        };
        for (end, z) in [(0, 170.0), (1, 230.0)] {
            // The member's own corners there, and the way of its edges.
            let at = |k: usize| {
                [0, 1, 2].map(|i| own[0][k][i] + z / 500.0 * (own[1][k][i] - own[0][k][i]))
            };
            let on = |k: usize| [0, 1, 2].map(|i| at(k)[i] + own[1][k][i] - own[0][k][i]);
            let floor = [at(inner[0]), at(inner[1]), on(inner[0])];
            for (near_one, far_one) in inner.into_iter().zip(away) {
                let (kept, gone) = (open[end][near_one], open[end][far_one]);
                near(kept[2], z, 1e-9);
                near(off_plane(kept, floor), 0.15, 1e-5);
                let wall = [at(near_one), at(far_one), on(near_one)];
                near(off_plane(kept, wall), 0.15, 1e-5);
                near(off_plane(gone, wall), 0.15, 1e-4);
                // Out of the rib, which is 36 mm high at most.
                assert!(gone[1].abs() > 40.0, "{gone:?}");
            }
        }
        // 60 mm of a surface that goes down by 0.3 x 0.06 on each.
        let down = open[0][inner[0]][1].abs() - open[1][inner[0]][1].abs();
        near(down, 1.08, 0.03);
        let flat = cut(
            &wing,
            &seat_at(&wing, 200.0, &shape()),
            &shape(),
            &spars,
            cutout(kind),
        );
        assert!(flat[0].volume.is_empty());
    }
}

/// Whether a point is in a run: between its two planes, and within the
/// radius of its axis or behind each of its four faces.
fn inside(run: &Run, p: Vec3) -> bool {
    let ends = [(run.ends[0], 1.0), (run.ends[1], -1.0)];
    let between = ends
        .iter()
        .all(|(plane, way)| way * dot(sub(p, plane.origin), plane.normal()) > -1e-9);
    let along = sub(run.to, run.from);
    between
        && match run.section {
            RunSection::Round { radius, .. } => {
                norm(cross(sub(p, run.from), along)) / norm(along) < radius + 1e-9
            }
            RunSection::Corners { outer, .. } => (0..4).all(|i| {
                let at = outer[0][i];
                let normal = cross(sub(outer[0][(i + 1) % 4], at), sub(outer[1][i], at));
                let middle = dot(sub(run.from, at), normal).signum();
                middle * dot(sub(p, at), normal) / norm(normal) > -1e-9
            }),
        }
}

/// Members of two panels that meet at an angle in the middle of a conforming
/// rib: whatever is nearer to one of them than the clearance of 0.15 mm is in
/// the opening. In the station's plane both end with a rim, of which the one
/// member's reaches past the other's hole (mitcad#7391): around points on
/// each member, at its rim and up to 1 mm from it, every direction is tried.
/// A bend of a hundredth of a degree is no other one than a large one, but
/// that the runs of a bar meet in it instead of going on.
#[test]
fn both_members_at_a_bend_are_cleared_in_a_conforming_rib() {
    let conforming = RibShape {
        mode: RibMode::Conforming,
        ..shape()
    };
    let bar = SparSection::Rectangle {
        width: 10.0,
        height: 4.0,
    };
    for (outer, straight_on) in [([25.0, 12.0], false), ([10.01, 5.0], true)] {
        let wing = wing(
            "0012",
            TrailingEdge::Standard,
            300.0,
            &[
                [100.0, 10.0, 5.0, 300.0],
                [100.0, outer[0], outer[1], 300.0],
            ],
        );
        let seat = seat_at(&wing, 100.0, &conforming);
        for (section, kind) in [
            (ROD, CutoutKind::Hole),
            (bar, CutoutKind::Hole),
            (bar, CutoutKind::RecessUpper),
        ] {
            let spars = [SparSpec {
                path: SparPath::PerPanel,
                ..spar(1, section, [0.25, 0.25], 2)
            }];
            let found = cut(&wing, &seat, &conforming, &spars, cutout(kind));
            let volume = &found[0].volume;
            assert_eq!(volume.len(), 2);
            for run in volume {
                let round = matches!(run.section, RunSection::Round { .. });
                let gone_on = round || !straight_on;
                assert_eq!(run.from[2] < 96.0 && run.to[2] > 104.0, gone_on);
                assert_eq!(run.seam.is_some(), round);
                if let RunSection::Round { radius, .. } = run.section {
                    near(radius, 6.15, 1e-12);
                }
            }
            if let [Some(first), Some(second)] = [volume[0].seam, volume[1].seam] {
                // In the plane of the two axes, square to its own, on
                // opposite sides.
                let axes = [&volume[0], &volume[1]].map(|run| sub(run.to, run.from));
                let upright = cross(axes[0], axes[1]);
                for (seam, axis) in [(first, axes[0]), (second, axes[1])] {
                    near(norm(seam), 1.0, 1e-9);
                    near(dot(seam, axis) / norm(axis), 0.0, 1e-9);
                    near(dot(seam, upright) / norm(upright), 0.0, 1e-9);
                }
                assert!(dot(first, second) < -0.9);
            }
            let members = all(&wing, &spars);
            assert_eq!(members.len(), 2);
            for (member, end, way) in [(&members[0], 1, -1.0), (&members[1], 0, 1.0)] {
                let run = &member.runs[0];
                let axis = sub(run.to, run.from);
                let rim = run.loops(end).remove(0);
                let points = rim.iter().flat_map(|s| dots(&s.geometry, 40 / rim.len()));
                for p in points {
                    let p = run.ends[end].point(p);
                    for back in [0.0, 0.05, 0.2, 1.0] {
                        let on = |k: usize| p[k] + way * back * axis[k] / norm(axis);
                        for i in 0..288 {
                            let (turn, up) = (f64::from(i % 24), f64::from(i / 24) + 0.5);
                            let (sin, cos) = (turn * PI / 12.0).sin_cos();
                            let (across, high) = (up * PI / 12.0).sin_cos();
                            let to = [across * cos, across * sin, high];
                            let near = [0, 1, 2].map(|k| on(k) + 0.1499 * to[k]);
                            assert!(
                                volume.iter().any(|run| inside(run, near)),
                                "{near:?} beside {section:?}, {kind:?}, bend {outer:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// The rib on the root's plane has the members of both halves in it.
#[test]
fn the_shared_root_rib_is_open_on_both_sides() {
    let wing = prism();
    let paired = Half {
        mirrored: false,
        paired: true,
    };
    let places = layout(&wing, &[], paired, &[group(Distribution::Count(2))]).unwrap();
    let shape = RibShape {
        mode: RibMode::Conforming,
        ..shape()
    };
    let seat = seat(&wing, &[], &places.ribs[0], &shape, 0.0, &[]).unwrap();
    // Aft by 30 mm on 500: 0.09 mm on each half of the rib, both ways the
    // same aft.
    let spars = [spar(1, ROD, [0.25, 0.35], 1)];
    let found = cut(&wing, &seat, &shape, &spars, cutout(CutoutKind::Hole));
    let volume = &found[0].volume;
    assert_eq!(volume.len(), 2);
    near(volume[0].from[2], -4.5, 1e-9);
    near(volume[0].to[2], 0.0, 1e-9);
    near(volume[1].from[2], 0.0, 1e-9);
    near(volume[1].to[2], 4.5, 1e-9);
    near(volume[0].from[0], 0.27, 1e-9);
    near(volume[1].to[0], 0.27, 1e-9);
    let points: Vec<Vec2> = outline(&found[0].outline);
    let radius = 6.15 * 30f64.hypot(500.0) / 500.0;
    let [front, rear] = reach(&points, 0);
    near(front, -radius, 1e-3);
    near(rear, 0.09 + radius, 1e-3);
}

#[test]
fn holes_that_meet_are_no_holes_of_a_profile() {
    let wing = prism();
    let seat = seat_at(&wing, 250.0, &shape());
    let at = |number: u32, x: f64| spar(number, ROD, [x / 300.0; 2], 1);
    let spars = [at(1, 75.0), at(2, 85.0), at(3, 120.0)];
    let found = cut(&wing, &seat, &shape(), &spars, cutout(CutoutKind::Hole));
    let inside: Vec<bool> = found.iter().map(|o| o.inside).collect();
    assert_eq!(inside, [false, false, true]);
}

/// The joiner in a tube goes through the tube's hole.
#[test]
fn a_joiner_in_its_tube_needs_no_hole() {
    let wing = prism();
    let tube = SparSection::Tube {
        diameter: 12.0,
        wall: 1.0,
    };
    let joiner = SparSection::Rod { diameter: 10.0 };
    for mode in [RibMode::Flat, RibMode::Conforming] {
        let shape = RibShape { mode, ..shape() };
        let seat = seat_at(&wing, 250.0, &shape);
        for order in [[1, 2], [2, 1]] {
            let spars = order.map(|number: u32| {
                let section = if number == 1 { tube } else { joiner };
                spar(number, section, [0.25, 0.25], 1)
            });
            let found = cut(&wing, &seat, &shape, &spars, cutout(CutoutKind::Hole));
            assert_eq!(found.len(), 1);
            assert_eq!((found[0].spar, found[0].inside), (1, true));
        }
    }
}

#[test]
fn a_spar_along_a_rib_is_refused() {
    let wing = prism();
    let shape = shape();
    let seat = seat_at(&wing, 250.0, &shape);
    let across = SparSpec {
        path: SparPath::Custom(vec![[0.0, 0.0, 250.0], [100.0, 0.0, 250.0]]),
        ..spar(1, ROD, [0.25, 0.25], 1)
    };
    let rib = flat_outline(&wing, &seat, &shape).unwrap();
    let hole = |_: u32| cutout(CutoutKind::Hole);
    let found = all(&wing, &[across]);
    let refused = openings(&seat, &rib, shape.mode, &found, &hole).unwrap_err();
    assert_eq!((refused.spars, refused.groups), (vec![1], vec![]));
    let none = |_: u32| cutout(CutoutKind::None);
    let found = openings(&seat, &rib, shape.mode, &found, &none).unwrap();
    assert!(found.is_empty());
}
