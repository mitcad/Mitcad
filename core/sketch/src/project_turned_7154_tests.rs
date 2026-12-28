// SPDX-License-Identifier: MIT
//! A linked projection of a square that turns about one of its corners
//! keeps its four corners (mitcad#7154). At 90 degrees the nearest-first
//! pairing puts shared corners in two places, and the order of the lists
//! with each line's nearer direction does too: two of the four lines lost
//! their length and two lay on each other. The lines then follow in the
//! order of the lists, each in its listed direction.

use super::*;
use crate::def::SketchDef;
use crate::geometry::{P2, dist};
use crate::kernel::Curve3;
use crate::profile::SketchFrame;
use crate::project::{Followed, entities, follow_links, project};

/// The square's corners, in the order its lines run.
const CORNERS: [P2; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];

fn line(a: P2, b: P2) -> Curve3 {
    Curve3::Line {
        start: [a[0], a[1], 0.0],
        end: [b[0], b[1], 0.0],
    }
}

/// The closed outline through `corners`.
fn outline(corners: &[P2]) -> Vec<Curve3> {
    (0..corners.len())
        .map(|i| line(corners[i], corners[(i + 1) % corners.len()]))
        .collect()
}

/// `p` turned about the origin by an angle of this cosine and sine.
fn turned(p: P2, (cos, sin): (f64, f64)) -> P2 {
    [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1]]
}

/// A sketch of one linked projection of `curves`, as Project makes it.
fn linked(curves: &[Curve3]) -> SketchDef {
    let mut next = 0;
    let made = entities(&project(curves, &SketchFrame::XY), &mut || {
        next += 1;
        EntityUid(next)
    });
    let mut projection: Projection = serde_json::from_value(serde_json::json!({
        "source": "F2:end(r{c1})",
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    projection.entities = crate::project::refs(&made);
    SketchDef {
        entities: made,
        projections: vec![projection],
        ..SketchDef::default()
    }
}

fn follow(def: &SketchDef, curves: &[Curve3]) -> Followed {
    follow_links(def, &SketchFrame::XY, &mut |_| Ok(curves.to_vec())).unwrap()
}

/// The ends of a sketch's lines, in the order of the lines.
fn ends(def: &SketchDef) -> Vec<[P2; 2]> {
    let index = EntityIndex::new(&def.entities);
    def.entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Line { start, end, .. } => {
                Some([index.point(start).unwrap(), index.point(end).unwrap()])
            }
            _ => None,
        })
        .collect()
}

fn near(p: P2, q: P2) -> bool {
    dist(p, q) <= 1e-9
}

/// Whether `found` has the line between `a` and `b`, either way round.
fn has(found: &[[P2; 2]], a: P2, b: P2) -> bool {
    found
        .iter()
        .any(|[p, q]| (near(*p, a) && near(*q, b)) || (near(*p, b) && near(*q, a)))
}

#[test]
fn a_square_turned_about_a_corner_keeps_its_four_corners() {
    let def = linked(&outline(&CORNERS));
    let exact = [(0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
    let between = (1..24_u32).map(|k| {
        let angle = f64::from(k) * 15.0_f64.to_radians();
        (angle.cos(), angle.sin())
    });
    for turn in exact.into_iter().chain(between) {
        let corners = CORNERS.map(|p| turned(p, turn));
        let followed = follow(&def, &outline(&corners));
        assert!(followed.reports.is_empty(), "{turn:?}: {followed:?}");
        let found = ends(&followed.def.expect("the projection moved"));
        assert_eq!(found.len(), 4, "{turn:?}: {found:?}");
        for (i, a) in corners.into_iter().enumerate() {
            let b = corners[(i + 1) % 4];
            assert!(
                has(&found, a, b),
                "{turn:?}: no line {a:?}-{b:?} in {found:?}"
            );
        }
    }
}

#[test]
fn a_square_turned_90_degrees_about_a_corner_takes_each_corner_along() {
    // Each line goes with its own, not to another line's place.
    let def = linked(&outline(&CORNERS));
    let corners = CORNERS.map(|p| turned(p, (0.0, 1.0)));
    let found = ends(&follow(&def, &outline(&corners)).def.unwrap());
    assert_eq!(found.len(), 4, "{found:?}");
    for (i, [start, end]) in found.iter().enumerate() {
        assert!(
            near(*start, corners[i]) && near(*end, corners[(i + 1) % 4]),
            "line {i}: {found:?}, not through {corners:?}"
        );
    }
}

#[test]
fn a_resized_square_listed_from_another_start_keeps_each_line_its_own() {
    // The nearest pairing keeps the corners together: it stays the one
    // taken, not the order of the lists.
    let def = linked(&outline(&CORNERS));
    let mut curves = outline(&[[0.0, 0.0], [14.0, 0.0], [14.0, 10.0], [0.0, 10.0]]);
    curves.rotate_left(2);
    let found = ends(&follow(&def, &curves).def.unwrap());
    assert!(has(&found[..1], [0.0, 0.0], [14.0, 0.0]), "{found:?}");
    assert!(has(&found[1..2], [14.0, 0.0], [14.0, 10.0]), "{found:?}");
}

#[test]
fn lines_whose_source_came_apart_at_their_shared_end_still_follow() {
    // No pairing keeps the shared corner in one place: the projection
    // follows as before, its corner where the first pair has it.
    let def = linked(&[
        line([0.0, 0.0], [10.0, 0.0]),
        line([10.0, 0.0], [10.0, 10.0]),
    ]);
    let apart = [
        line([0.0, 0.0], [10.0, 0.0]),
        line([12.0, 1.0], [12.0, 10.0]),
    ];
    let followed = follow(&def, &apart);
    assert!(followed.reports.is_empty(), "{followed:?}");
    let found = ends(&followed.def.expect("the projection moved"));
    assert!(near(found[0][0], [0.0, 0.0]), "{found:?}");
    assert!(near(found[1][1], [12.0, 10.0]), "{found:?}");
}
