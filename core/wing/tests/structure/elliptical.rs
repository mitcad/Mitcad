// SPDX-License-Identifier: MIT
//! Ribs and spars where the chord goes along an arc of an ellipse
//! (`docs/wings.md`, "Chord distribution"): 0012 on the ellipse's own chord.

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_vec3::vec2::Vec2;
use mitcad_vec3::{distance, dot, norm, sub};
use mitcad_wing::checks::member_findings;
use mitcad_wing::envelope::{RibSurface, conforming, flat_outline};
use mitcad_wing::layout::{Half, layout, seat};
use mitcad_wing::openings::openings;
use mitcad_wing::spars::{Allowances, Member, Run, RunSection, members};
use mitcad_wing::{
    ChordLaw, Cutout, CutoutKind, Distribution, Orientation, RibMode, RibShape, Side, SparPath,
    SparSection, SparSpec, Wing,
};

use crate::support::{
    arc_chord, arched, away, dots, exact, group, near, off_plane, outline, seat_at, shape, spar,
    wing_spec,
};

/// Curves are drawn within 0.000 002 of the chord.
const DRAWN: f64 = 0.0007;

/// The closed section at z.
fn section(z: f64) -> Vec<Vec2> {
    let mut section = exact(arc_chord(z));
    section.push(section[0]);
    section
}

/// The trailing edge is `0.75 (c(400) - c(401.5))` = 0.563 666 mm farther
/// forward on the rib's outer face; that times the cosine of the edge's
/// angle there, whose tangent is `0.75 c'(401.5)`, is how far the rib stands
/// out of it.
#[test]
fn a_flat_rib_is_the_section_and_stands_out_of_the_bend() {
    let wing = arched(0.25);
    let rib = flat_outline(&wing, &seat_at(&wing, 400.0, &shape()), &shape()).unwrap();
    let section = section(400.0);
    for p in outline(&rib.segments).iter().step_by(7) {
        near(away(&section, *p), 0.0, DRAWN);
    }
    near(rib.edge_excess, 0.52741, 1e-4);
    // Under a skin it is as far inside all round.
    let skin = RibShape {
        upper_allowance: 1.5,
        lower_allowance: 1.5,
        ..shape()
    };
    let rib = flat_outline(&wing, &seat_at(&wing, 400.0, &skin), &skin).unwrap();
    for p in outline(&rib.segments).iter().step_by(7) {
        // Square to the surface, which leans by an eighth at the nose: the
        // way in the rib's plane is longer by less than 1 %.
        let depth = away(&section, *p);
        assert!((1.5 - DRAWN..1.52).contains(&depth), "{depth}");
    }
}

#[test]
fn a_conforming_rib_bends_with_the_wing() {
    let shape = RibShape {
        thickness: 12.0,
        mode: RibMode::Conforming,
        ..shape()
    };
    let wing = arched(0.25);
    let solid = conforming(&wing, &seat_at(&wing, 400.0, &shape), &shape).unwrap();
    assert!(solid.deviation <= DRAWN);
    for (face, z) in solid.faces.iter().zip([394.0, 406.0]) {
        near(face.plane.origin[2], z, 1e-9);
        let section = section(z);
        for p in outline(&face.outline).iter().step_by(7) {
            near(away(&section, *p), 0.0, DRAWN);
        }
    }
    // Midway a straight line would be 0.04 mm inside.
    let edge = solid
        .surfaces
        .iter()
        .find(|s| s.name == "trailing_edge")
        .unwrap();
    assert_eq!((edge.v_degree, edge.nv), (3, 4));
    for row in edge.poles.chunks(edge.nv) {
        let middle = |k: usize| (row[0][k] + 3.0 * (row[1][k] + row[2][k]) + row[3][k]) / 8.0;
        near(middle(2), 400.0, 1e-9);
        near(middle(0), 0.75 * arc_chord(400.0), DRAWN);
    }
}

/// 300 to 240 mm on 300 mm, then along an arc of an ellipse to 90 mm on
/// 400 mm more.
fn narrowing() -> Wing {
    let mut spec = wing_spec(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[300.0, 0.0, 0.0, 240.0], [400.0, 0.0, 0.0, 90.0]],
    );
    spec.panels[1].chord_law = ChordLaw::Elliptical { arc: None };
    Wing::new(&spec).unwrap()
}

fn narrowing_chord(z: f64) -> f64 {
    if z <= 300.0 {
        return 300.0 - 0.2 * z;
    }
    let t = (z - 300.0) / 400.0;
    ((1.0 - t * t) * 57_600.0 + t * t * 8_100.0).sqrt()
}

/// A surface's line across the wing at a share of its thickness, and where
/// that is along z: its control points there are those of a Bézier curve in
/// the other direction.
fn line_at(surface: &RibSurface, share: f64) -> (Vec<Vec2>, f64) {
    let rows: Vec<[f64; 3]> = surface
        .poles
        .chunks(surface.nv)
        .map(|row| {
            let mut row = row.to_vec();
            while row.len() > 1 {
                row = row
                    .windows(2)
                    .map(|w| [0, 1, 2].map(|k| w[0][k] + share * (w[1][k] - w[0][k])))
                    .collect();
            }
            row[0]
        })
        .collect();
    let line = SegmentGeometry::BSpline {
        degree: surface.u_degree,
        poles: rows.iter().map(|p| [p[0], p[1]]).collect(),
        weights: Vec::new(),
        knots: surface.u_knots.clone(),
        multiplicities: surface.u_mults.clone(),
        periodic: false,
    };
    (dots(&line, 40), rows[0][2])
}

/// The upper and the lower side of a rib of 20 mm lie on the wing's section
/// all through its thickness, not only in its faces.
fn check_sides(wing: &Wing, z: f64, section: &dyn Fn(f64) -> Vec<Vec2>) -> Vec<RibSurface> {
    let shape = RibShape {
        thickness: 20.0,
        mode: RibMode::Conforming,
        ..shape()
    };
    let solid = conforming(wing, &seat_at(wing, z, &shape), &shape).unwrap();
    let sides = |s: &&RibSurface| s.name.starts_with("upper") || s.name.starts_with("lower");
    let mut reached = [f64::INFINITY, f64::NEG_INFINITY];
    for surface in solid.surfaces.iter().filter(sides) {
        for share in [0.0, 0.2, 0.5, 0.8, 1.0] {
            let (line, at) = line_at(surface, share);
            reached = [reached[0].min(at), reached[1].max(at)];
            let section = section(at);
            for p in line {
                near(away(&section, p), 0.0, 0.0012);
            }
        }
    }
    near(reached[0], z - 10.0, 1e-9);
    near(reached[1], z + 10.0, 1e-9);
    solid.surfaces
}

/// Near the narrow end the chord bends by 0.4 mm across the rib, and at the
/// inner end of the panel the straight panel goes on in the arc.
#[test]
fn a_conforming_rib_follows_the_arc_all_through() {
    let wing = narrowing();
    let section = |z: f64| {
        let mut section = exact(narrowing_chord(z));
        section.push(section[0]);
        section
    };
    for z in [660.0, 300.0] {
        let surfaces = check_sides(&wing, z, &section);
        for edge in surfaces
            .iter()
            .filter(|s| s.name.starts_with("trailing_edge"))
        {
            for share in [0.0, 0.3, 0.5, 0.7, 1.0] {
                let (line, at) = line_at(edge, share);
                for p in line {
                    near(p[0], 0.75 * narrowing_chord(at), 0.0012);
                }
            }
        }
    }
}

/// From 0 to 30° on 500 mm: the section at z is turned by its share of it,
/// its trailing edge down. A straight line across the rib would be 0.012 mm
/// off there.
#[test]
fn a_conforming_rib_follows_the_twist_all_through() {
    let mut spec = wing_spec(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[500.0, 0.0, 0.0, 300.0]],
    );
    spec.panels[0].outer.incidence = 30f64.to_radians();
    let wing = Wing::new(&spec).unwrap();
    let section = |z: f64| -> Vec<Vec2> {
        let (sin, cos) = (30f64.to_radians() * z / 500.0).sin_cos();
        let mut section: Vec<Vec2> = exact(300.0)
            .iter()
            .map(|[x, y]| [x * cos + y * sin, y * cos - x * sin])
            .collect();
        section.push(section[0]);
        section
    };
    check_sides(&wing, 250.0, &section);
}

/// A half rib ends at half the chord of every place, which goes along the
/// arc too.
#[test]
fn the_cut_end_of_a_conforming_rib_follows_the_arc() {
    let shape = RibShape {
        thickness: 20.0,
        mode: RibMode::Conforming,
        chord_end_ratio: 0.5,
        ..shape()
    };
    let wing = narrowing();
    let solid = conforming(&wing, &seat_at(&wing, 660.0, &shape), &shape).unwrap();
    let ends: Vec<_> = solid
        .surfaces
        .iter()
        .filter(|s| s.name.starts_with("rear"))
        .collect();
    assert!(!ends.is_empty());
    for surface in ends {
        for share in [0.0, 0.3, 0.5, 0.7, 1.0] {
            let (line, at) = line_at(surface, share);
            for p in line {
                near(p[0], 0.25 * narrowing_chord(at), 0.0012);
            }
        }
    }
}

/// With the leading edge straight the quarter chord goes along
/// `0.25 c(z) - 75`: the ribs are square to the straight line between its
/// ends, and the last one's outer face goes through its end.
#[test]
fn ribs_square_to_the_span_are_parallel() {
    let wing = arched(0.0);
    let shape = RibShape {
        orientation: Orientation::Span,
        ..shape()
    };
    let places = layout(
        &wing,
        &[],
        Half::default(),
        &[group(Distribution::Count(3))],
    )
    .unwrap();
    let line = [-37.5, 0.0, 500.0];
    let normal = line.map(|v| v / norm(line));
    let quarter = |z: f64| [0.25 * arc_chord(z) - 75.0, 0.0, z];
    let seats: Vec<_> = places
        .ribs
        .iter()
        .map(|place| seat(&wing, &[], place, &shape, 0.0, &[]).unwrap())
        .collect();
    assert_eq!(seats.len(), 3);
    for seat in &seats {
        assert!(distance(seat.normal, normal) < 1e-9, "{:?}", seat.normal);
        assert!(distance(seat.at, quarter(seat.at[2])) < 1e-9);
    }
    let last = seats
        .iter()
        .map(|s| s.at)
        .fold([0.0; 3], |a, b| if b[2] > a[2] { b } else { a });
    near(dot(sub(quarter(500.0), last), normal), 1.5, 1e-8);
}

const FOLLOW: SparPath = SparPath::Follow {
    sweep: true,
    dihedral: true,
    twist: true,
};

fn following(wing: &Wing, section: SparSection, chord: f64) -> Member {
    let spec = SparSpec {
        path: FOLLOW,
        ..spar(1, section, [chord; 2], 1)
    };
    let mut made = members(wing, &[], &spec, Allowances::default()).unwrap();
    assert_eq!(made.len(), 1);
    made.remove(0)
}

/// At 60 % of the chord the axis goes along `0.35 c(z)`; on the straight
/// quarter chord it is one run.
#[test]
fn a_rod_follows_the_bend() {
    let wing = arched(0.25);
    let rod = SparSection::Rod { diameter: 8.0 };
    let straight = following(&wing, rod, 0.25);
    assert_eq!(straight.runs.len(), 1);
    let bent = following(&wing, rod, 0.6);
    assert!(bent.runs.len() > 2, "{}", bent.runs.len());
    for run in &bent.runs {
        for share in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let p = [0, 1, 2].map(|k| run.from[k] + share * (run.to[k] - run.from[k]));
            near(p[0], 0.35 * arc_chord(p[2]), 0.007);
            near(p[1], 0.0, 1e-9);
        }
    }
    for member in [straight, bent] {
        let found = member_findings(&wing, Allowances::default(), &[member]).unwrap();
        assert!(found.is_empty(), "{found:?}");
    }
}

/// The surfaces bend also over a straight axis: the cap's outer corners stay
/// at them between its bends too.
#[test]
fn a_cap_follows_the_surface() {
    let wing = arched(0.25);
    let cap = SparSection::Cap {
        side: Side::Upper,
        width: 6.0,
        thickness: 1.0,
    };
    let member = following(&wing, cap, 0.25);
    assert!(member.runs.len() > 1);
    for run in &member.runs {
        let RunSection::Corners { outer: ends, .. } = run.section else {
            panic!("a cap has corners");
        };
        for corner in [0, 1] {
            let [a, b] = [ends[0][corner], ends[1][corner]];
            for share in [0.0, 0.3, 0.5, 0.8, 1.0] {
                let p = [0, 1, 2].map(|k| a[k] + share * (b[k] - a[k]));
                near(away(&section(p[2]), [p[0], p[1]]), 0.0, 0.01);
            }
        }
    }
}

/// The recess of a cap that follows the surface bends with it inside a rib
/// of 20 mm. Its pieces have the very same corners in the plane they share,
/// so nothing is between them, and the floor and the walls there are the
/// clearance away from both of the cap's own pieces.
#[test]
fn the_pieces_of_a_bent_recess_share_their_corners() {
    let wing = arched(0.25);
    let shape = RibShape {
        thickness: 20.0,
        mode: RibMode::Conforming,
        ..shape()
    };
    let seat = seat_at(&wing, 400.0, &shape);
    let rib = flat_outline(&wing, &seat, &shape).unwrap();
    for (side, kind) in [
        (Side::Upper, CutoutKind::RecessUpper),
        (Side::Lower, CutoutKind::RecessLower),
    ] {
        let cap = SparSection::Cap {
            side,
            width: 10.0,
            thickness: 2.0,
        };
        let member = following(&wing, cap, 0.3);
        let cutout = Cutout {
            kind,
            clearance: 0.15,
        };
        let members = [member];
        let found = openings(&seat, &rib, shape.mode, &members, &|_| cutout).unwrap();
        let volume = &found[0].volume;
        assert!(volume.len() > 1, "{}", volume.len());
        // The corners inside the rib, and beside each the one that goes out.
        let (inner, away) = match side {
            Side::Upper => ([3, 2], [0, 1]),
            Side::Lower => ([0, 1], [3, 2]),
        };
        let corners = |run: &Run| {
            let RunSection::Corners { outer, .. } = run.section else {
                panic!("a cap has corners");
            };
            outer
        };
        for pair in volume.windows(2) {
            let shared = corners(&pair[0])[1];
            assert_eq!(shared, corners(&pair[1])[0]);
            let beside = |end: usize| {
                members[0]
                    .runs
                    .iter()
                    .find(|run| (corners(run)[end][0][2] - shared[0][2]).abs() < 1e-9)
                    .unwrap()
            };
            for (end, run) in [(1, beside(1)), (0, beside(0))] {
                let own = corners(run);
                for (k, out) in inner.into_iter().zip(away) {
                    let floor = [own[end][inner[0]], own[end][inner[1]], own[1 - end][k]];
                    near(off_plane(shared[k], floor), 0.15, 1e-4);
                    let wall = [own[end][k], own[end][out], own[1 - end][k]];
                    near(off_plane(shared[k], wall), 0.15, 1e-4);
                }
            }
        }
    }
}
