// SPDX-License-Identifier: MIT
//! Projected geometry far from the sketch's origin keeps its distinct
//! curves (mitcad#3422, GitHub mitcad/Mitcad#1155). The tolerances that
//! tell whether two projected curves or points are the same are of the
//! size of the geometry, plus a floating-point allowance of its distance
//! from the origin ([`crate::project::tolerance`]); they were a share of
//! that distance, so that 215 km from the origin a 10 mm rectangle became
//! one line and new edges were taken for those already projected. Each
//! case runs at the origin and 215 km from it, with the same results.

use std::collections::BTreeSet;

use crate::def::{SketchDef, SketchPlane};
use crate::geometry::{Curve2, P2, dist};
use crate::ids::EntityUid;
use crate::kernel::Curve3;
use crate::profile::SketchFrame;
use crate::project::{
    FRESH, Projected, distinct, entities, join_existing, joinable, project, renumber,
};
use crate::{Entity, EntityKind};

/// The reported distance from the sketch's origin, and none.
const PLACES: [f64; 2] = [0.0, -215_000_000.0];

fn line3(a: [f64; 3], b: [f64; 3]) -> Curve3 {
    Curve3::Line { start: a, end: b }
}

/// The four edges of a `size` square on XY at `z`, its corner at (x0, 0).
fn square(x0: f64, size: f64, z: f64) -> Vec<Curve3> {
    let p = |x: f64, y: f64| [x0 + x, y, z];
    vec![
        line3(p(0.0, 0.0), p(size, 0.0)),
        line3(p(size, 0.0), p(size, size)),
        line3(p(size, size), p(0.0, size)),
        line3(p(0.0, size), p(0.0, 0.0)),
    ]
}

fn lines(projected: &[Projected]) -> Vec<(P2, P2)> {
    projected
        .iter()
        .filter_map(|p| match p {
            Projected::Curve(Curve2::Line { a, b }) => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

fn near(p: P2, q: P2) -> bool {
    dist(p, q) <= 1e-6
}

/// Whether `found` has the line from `a` to `b`, either way round.
fn has_line(found: &[(P2, P2)], a: P2, b: P2) -> bool {
    found
        .iter()
        .any(|(p, q)| (near(*p, a) && near(*q, b)) || (near(*p, b) && near(*q, a)))
}

#[test]
fn a_small_square_far_from_the_origin_keeps_its_four_lines() {
    for x0 in PLACES {
        // Its edges, and the first one again the other way round (a curve
        // a face lists twice): that one only is a repeat.
        let mut curves = square(x0, 10.0, 0.0);
        curves.push(line3([x0 + 10.0, 0.0, 0.0], [x0, 0.0, 0.0]));
        let out = distinct(project(&curves, &SketchFrame::XY));
        let found = lines(&out);
        assert_eq!(found.len(), 4, "at {x0}: {out:?}");
        for (a, b) in [
            ([x0, 0.0], [x0 + 10.0, 0.0]),
            ([x0 + 10.0, 0.0], [x0 + 10.0, 10.0]),
            ([x0 + 10.0, 10.0], [x0, 10.0]),
            ([x0, 10.0], [x0, 0.0]),
        ] {
            assert!(has_line(&found, a, b), "at {x0}: no {a:?}-{b:?} in {out:?}");
        }
    }
}

#[test]
fn a_tube_seen_from_the_side_far_from_the_origin_is_its_rectangle() {
    // A bore 16 mm across along Z, seen from the side (the XZ plane's
    // frame: x = X, y = -Z): its two rims seen edge on and its two
    // silhouettes, 16 mm apart.
    for x0 in PLACES {
        let frame = SketchFrame {
            origin: [0.0, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, -1.0],
        };
        let rim = |z: f64| Curve3::Conic {
            center: [x0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
            x_axis: [0.0, -1.0, 0.0],
            major: 8.0,
            minor: 8.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        let curves = vec![
            rim(0.0),
            rim(50.0),
            line3([x0 - 8.0, 0.0, 0.0], [x0 - 8.0, 0.0, 50.0]),
            line3([x0 + 8.0, 0.0, 0.0], [x0 + 8.0, 0.0, 50.0]),
        ];
        let out = distinct(project(&curves, &frame));
        let found = lines(&out);
        assert_eq!(out.len(), 4, "at {x0}: {out:?}");
        for (a, b) in [
            ([x0 - 8.0, 0.0], [x0 + 8.0, 0.0]),
            ([x0 - 8.0, -50.0], [x0 + 8.0, -50.0]),
            ([x0 - 8.0, 0.0], [x0 - 8.0, -50.0]),
            ([x0 + 8.0, 0.0], [x0 + 8.0, -50.0]),
        ] {
            assert!(has_line(&found, a, b), "at {x0}: no {a:?}-{b:?} in {out:?}");
        }
        // The rectangle's corners shared, there as here.
        let made = entities(&out, &mut fresh_ids());
        let points = made.iter().filter(|e| e.is_point()).count();
        assert_eq!(points, 4, "at {x0}: {made:?}");
    }
}

#[test]
fn a_short_line_far_from_the_origin_stays_a_line_and_one_seen_end_on_is_a_point() {
    for x0 in PLACES {
        // 0.05 mm long: a line, not a point (it was one at 215 km).
        let short = project(
            &[line3([x0, 0.0, 0.0], [x0 + 0.05, 0.0, 0.0])],
            &SketchFrame::XY,
        );
        assert!(
            matches!(short.as_slice(), [Projected::Curve(Curve2::Line { .. })]),
            "at {x0}: {short:?}"
        );
        // An edge along the view direction: a point.
        let end_on = project(
            &[line3([x0 + 10.0, 5.0, 0.0], [x0 + 10.0, 5.0, 20.0])],
            &SketchFrame::XY,
        );
        assert!(
            matches!(end_on.as_slice(), [Projected::Point(at)] if near(*at, [x0 + 10.0, 5.0])),
            "at {x0}: {end_on:?}"
        );
    }
}

#[test]
fn ends_that_meet_within_rounding_far_from_the_origin_share_points() {
    // A square whose corners differ by a few units of the last place of
    // their numbers (1e-7 mm 215 km from the origin), as an edge's ends and
    // the next one's do after a model's arithmetic: four corners, not
    // eight.
    for (x0, wobble) in PLACES.into_iter().zip([1e-12, 1e-7]) {
        let curves = [
            line3([x0, 0.0, 0.0], [x0 + 10.0, 0.0, 0.0]),
            line3([x0 + 10.0 + wobble, 0.0, 0.0], [x0 + 10.0, 10.0, 0.0]),
            line3([x0 + 10.0, 10.0, 0.0], [x0 - wobble, 10.0, 0.0]),
            line3([x0, 10.0, 0.0], [x0 + wobble, 0.0, 0.0]),
        ];
        let made = entities(&project(&curves, &SketchFrame::XY), &mut fresh_ids());
        let points = made.iter().filter(|e| e.is_point()).count();
        assert_eq!(points, 4, "at {x0}: {made:?}");
        assert_eq!(made.len() - points, 4, "at {x0}: {made:?}");
        assert!(
            made.iter().all(|e| e.fixed && e.reference),
            "at {x0}: {made:?}"
        );
    }
}

/// Ids above [`FRESH`], as the model gives a new projection's entities.
fn fresh_ids() -> impl FnMut() -> EntityUid {
    let mut next = FRESH;
    move || {
        next += 1;
        EntityUid(next)
    }
}

/// Projects `curves` into `def` as Project does without a link: joined to
/// the projected geometry already there. The curves left out as already
/// in the sketch.
fn project_into(def: &mut SketchDef, curves: &[Curve3]) -> usize {
    let projected = distinct(project(curves, &SketchFrame::XY));
    let fresh = entities(&projected, &mut fresh_ids());
    let joined = join_existing(def, &joinable(def, None, None), fresh, false);
    let mut added = joined.entities;
    let top = def.entities.iter().map(|e| e.id.0).max().unwrap_or(0);
    let ids: Vec<EntityUid> = (1..=added.len() as u32)
        .map(|k| EntityUid(top + k))
        .collect();
    renumber(&mut added, &ids);
    def.entities.extend(added);
    joined.same.len()
}

fn sketch_lines(def: &SketchDef) -> Vec<(P2, P2)> {
    let at = |id: EntityUid| match def.entity(id).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => *at,
        other => panic!("no point {id:?}: {other:?}"),
    };
    def.entities
        .iter()
        .filter_map(|e: &Entity| match e.kind {
            EntityKind::Line { start, end, .. } => Some((at(start), at(end))),
            _ => None,
        })
        .collect()
}

#[test]
fn edges_projected_one_at_a_time_far_from_the_origin_each_come_in_once() {
    // The far face's edges of a 10 mm extrusion picked one at a time (each
    // was taken for the first one 215 km from the origin and left out as
    // in the sketch already), then its side edges (seen end on: points on
    // the corners there already), then the same edges again: nothing new.
    for x0 in PLACES {
        let mut def = SketchDef::new(SketchPlane::Xy);
        for edge in square(x0, 10.0, 20.0) {
            let left_out = project_into(&mut def, std::slice::from_ref(&edge));
            assert_eq!(left_out, 0, "at {x0}: {edge:?} left out of {def:?}");
        }
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)] {
            let side = line3([x0 + x, y, 0.0], [x0 + x, y, 20.0]);
            assert_eq!(project_into(&mut def, &[side]), 0, "at {x0}");
        }
        for edge in square(x0, 10.0, 20.0) {
            let left_out = project_into(&mut def, std::slice::from_ref(&edge));
            assert_eq!(left_out, 1, "at {x0}: {edge:?} projected again in {def:?}");
        }
        // The whole outline at once (a face projected again): every curve
        // left out, none counted beside its twin neighbours.
        let left_out = project_into(&mut def, &square(x0, 10.0, 20.0));
        assert_eq!(left_out, 4, "at {x0}: outline projected again in {def:?}");
        let found = sketch_lines(&def);
        assert_eq!(found.len(), 4, "at {x0}: {def:?}");
        for (a, b) in [
            ([x0, 0.0], [x0 + 10.0, 0.0]),
            ([x0 + 10.0, 0.0], [x0 + 10.0, 10.0]),
            ([x0 + 10.0, 10.0], [x0, 10.0]),
            ([x0, 10.0], [x0, 0.0]),
        ] {
            assert!(has_line(&found, a, b), "at {x0}: no {a:?}-{b:?} in {def:?}");
        }
        // The corners shared by the lines that meet there; no others.
        let points: BTreeSet<EntityUid> = def
            .entities
            .iter()
            .filter(|e| e.is_point())
            .map(|e| e.id)
            .collect();
        assert_eq!(points.len(), 4, "at {x0}: {def:?}");
    }
}
