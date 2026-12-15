// SPDX-License-Identifier: MIT
//! The points and relations of a sketch whose own curves leave its plane
//! (mitcad#4223), from the reported design's decoded values: a square's
//! corners in the plane, two lines up to an apex 225.97 mm above it, a
//! line between two points on them at 145 mm.

use std::collections::{BTreeMap, HashMap};

use mitcad_dump::SketchDetail;
use mitcad_model::EntityUid;
use mitcad_model::sketch::def::SketchDef;
use mitcad_model::sketch::spatial::SpatialConstraintKind;
use mitcad_model::sketch::spatial_convert::spatial_from_planar;
use mitcad_model::sketch::{Constraint, ConstraintKind, ConstraintUid, Entity, EntityKind, Ref};
use serde_json::json;

use super::*;

/// The apex's height, mm.
const APEX: f64 = 225.974_025_974_026;

/// The reported sketch's points and curves as the decoder gives them (cm):
/// the square's corners p4 (6, -6) and p1 (6, 6), the apex p14, the line
/// at 14.5 cm c6 from p9 to p11 with its lone coincident points p8 and
/// p10; c5 and c7 the lines up to the apex; c4 a linked reference line in
/// the plane and c11 one off it, as included geometry.
fn reported() -> SketchDetail {
    let map = json!({
        "points": [{"id": "p1", "xyz": [6.0, 6.0, 0.0]},
                   {"id": "p4", "xyz": [6.0, -6.0, 0.0]},
                   {"id": "p6", "xyz": [2.15, -2.15, 0.0]},
                   {"id": "p7", "xyz": [2.15, 2.15, 0.0]},
                   {"id": "p8", "xyz": [2.15, -2.15, 14.5]},
                   {"id": "p9", "xyz": [2.15, -2.15, 14.5]},
                   {"id": "p10", "xyz": [2.15, 2.15, 14.5]},
                   {"id": "p11", "xyz": [2.15, 2.15, 14.5]},
                   {"id": "p13", "xyz": [0.0, 0.0, 8.881784197001252e-16]},
                   {"id": "p14", "xyz": [4.4e-16, 4.4e-16, 22.5974025974026]},
                   {"id": "p15", "xyz": [1.0, 1.0, 3.0]},
                   {"id": "p16", "xyz": [1.0, 2.0, 3.0]}],
        "curves": [{"id": "c3", "type": "SketchLine",
                    "startSketchPoint": "p4", "endSketchPoint": "p1"},
                   {"id": "c4", "type": "SketchLine", "isReference": true, "isLinked": true,
                    "startSketchPoint": "p6", "endSketchPoint": "p7"},
                   {"id": "c5", "type": "SketchLine",
                    "startSketchPoint": "p4", "endSketchPoint": "p14"},
                   {"id": "c6", "type": "SketchLine",
                    "startSketchPoint": "p9", "endSketchPoint": "p11"},
                   {"id": "c7", "type": "SketchLine",
                    "startSketchPoint": "p14", "endSketchPoint": "p1"},
                   {"id": "c9", "type": "SketchCircle", "isReference": true, "isLinked": true,
                    "centerSketchPoint": "p13"},
                   {"id": "c11", "type": "SketchLine", "isReference": true, "isLinked": true,
                    "startSketchPoint": "p15", "endSketchPoint": "p16"}],
    });
    SketchDetail::from_map(map.as_object().unwrap().clone())
}

/// The file's ids as MitCad's: `p<n>` becomes `p<n + 100>`.
fn ids(detail: &SketchDetail) -> HashMap<String, String> {
    detail
        .points
        .iter()
        .flatten()
        .filter_map(|p| p.id.clone())
        .map(|id| {
            let n: u32 = id[1..].parse().unwrap();
            (id, format!("p{}", n + 100))
        })
        .collect()
}

/// The apex and the points at 14.5 cm, the lone ones too, rise to the
/// file's heights; the square's corners, the linked line's ends in the
/// plane, the circle's centre a rounding error off it and the included
/// line's ends off it stay.
#[test]
fn the_own_points_off_the_plane_rise_to_the_file_s_heights() {
    let detail = reported();
    let lifted = lifted_points(&detail, &ids(&detail));
    let expected: BTreeMap<EntityUid, f64> = [
        (108, 145.0),
        (109, 145.0),
        (110, 145.0),
        (111, 145.0),
        (114, APEX),
    ]
    .into_iter()
    .map(|(n, h)| (EntityUid(n), h))
    .collect();
    assert_eq!(
        lifted.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (id, h) in &expected {
        assert!((lifted[id] - h).abs() < 1e-9, "{id:?}: {lifted:?}");
    }
}

/// Off the plane only through reference geometry (an included line), the
/// sketch stays planar.
#[test]
fn reference_geometry_off_the_plane_lifts_nothing() {
    let map = json!({
        "points": [{"id": "p1", "xyz": [0.0, 0.0, 0.0]},
                   {"id": "p2", "xyz": [1.0, 0.0, 0.0]},
                   {"id": "p3", "xyz": [1.0, 1.0, 3.0]},
                   {"id": "p4", "xyz": [1.0, 2.0, 3.0]},
                   {"id": "p5", "xyz": [5.0, 5.0, 2.0]}],
        "curves": [{"id": "c0", "type": "SketchLine",
                    "startSketchPoint": "p1", "endSketchPoint": "p2"},
                   {"id": "c1", "type": "SketchLine", "isReference": true, "isLinked": true,
                    "startSketchPoint": "p3", "endSketchPoint": "p4"}],
    });
    let detail = SketchDetail::from_map(map.as_object().unwrap().clone());
    assert!(lifted_points(&detail, &ids(&detail)).is_empty());
}

/// Own geometry all at one height off the plane (a lid's sketch whose
/// lines lie 16 mm under its construction plane, on projections of a
/// circuit board's edges 15.54 mm under it): a planar sketch in a plane
/// parallel to its own, which stays planar (mitcad#4223, the corpus's
/// `c3e08097` and `bd57969c`).
#[test]
fn own_geometry_at_one_height_off_the_plane_lifts_nothing() {
    let map = json!({
        "points": [{"id": "p1", "xyz": [0.9, 3.276, -1.6000000000002899]},
                   {"id": "p2", "xyz": [-0.8, 3.276, -1.6000000000000005]},
                   {"id": "p3", "xyz": [-0.8, 1.45, -1.5999999999999994]},
                   {"id": "p5", "xyz": [-0.752, 2.29, -1.5542724224073314]},
                   {"id": "p6", "xyz": [-0.752, 3.63, -1.5542724224073001]},
                   {"id": "p0", "xyz": [0.0, 0.0, 0.0]}],
        "curves": [{"id": "c0", "type": "SketchLine",
                    "startSketchPoint": "p2", "endSketchPoint": "p3"},
                   {"id": "c1", "type": "SketchLine",
                    "startSketchPoint": "p1", "endSketchPoint": "p2"},
                   {"id": "c3", "type": "SketchLine", "isReference": true, "isLinked": true,
                    "startSketchPoint": "p5", "endSketchPoint": "p6"}],
    });
    let detail = SketchDetail::from_map(map.as_object().unwrap().clone());
    assert!(lifted_points(&detail, &ids(&detail)).is_empty());
    // One own point at another height makes it a sketch that leaves the
    // plane parallel to its own.
    let mut map = map;
    map["points"][2]["xyz"][2] = json!(-1.2);
    let detail = SketchDetail::from_map(map.as_object().unwrap().clone());
    assert_eq!(lifted_points(&detail, &ids(&detail)).len(), 3);
}

/// Other saves of that lid (the corpus's `64c09d06` and `8ab68f93`,
/// mitcad#4382) add an own line 0.03 mm long, one end of which the file
/// keeps 2.8e-5 mm higher than every other own point: one height within
/// the import's geometric tolerance, so the sketch stays planar, as its
/// earlier saves do. Own points further apart than the tolerance still
/// lift, and a tolerance set below that rounding lifts them too.
#[test]
fn own_geometry_at_one_height_within_the_geometric_tolerance_lifts_nothing() {
    let map = json!({
        "points": [{"id": "p1", "xyz": [0.9017904597940287, 3.27599996423721, -0.16000000000002899]},
                   {"id": "p2", "xyz": [-0.8017904597937706, 3.27599996423721, -0.16000000000000005]},
                   {"id": "p5", "xyz": [-0.752, 2.293, -0.155_427_242]},
                   {"id": "p6", "xyz": [-0.752, 3.630, -0.155_427_242]},
                   {"id": "p38", "xyz": [-1.2500000178814032, -2.8000000357629066, -0.16000000000000003]},
                   {"id": "p39", "xyz": [-1.2497935773197788, -2.803149448098656, -0.15999717873277042]}],
        "curves": [{"id": "c1", "type": "SketchLine",
                    "startSketchPoint": "p1", "endSketchPoint": "p2"},
                   {"id": "c3", "type": "SketchLine", "isReference": true, "isLinked": true,
                    "startSketchPoint": "p5", "endSketchPoint": "p6"},
                   {"id": "c28", "type": "SketchLine",
                    "startSketchPoint": "p38", "endSketchPoint": "p39"}],
    });
    let detail = SketchDetail::from_map(map.as_object().unwrap().clone());
    assert!(lifted_points(&detail, &ids(&detail)).is_empty());
    {
        let _tight = crate::refs::GeometricTolerance::set(1e-6);
        assert_eq!(lifted_points(&detail, &ids(&detail)).len(), 4);
    }
    // 0.02 mm higher: more than the default tolerance of 0.01 mm.
    let mut map = map;
    map["points"][5]["xyz"][2] = json!(-0.158);
    let detail = SketchDetail::from_map(map.as_object().unwrap().clone());
    assert_eq!(lifted_points(&detail, &ids(&detail)).len(), 4);
}

/// A circle included beside an inclined line has its centre coincident
/// with the line's lower end at the same height (the lamp's Sketch5).
#[test]
fn the_reference_point_at_a_lifted_end_keeps_its_height() {
    let map = json!({
        "points": [{"id":"p1","xyz":[0,0,-2]}, {"id":"p2","xyz":[0,4,-1]},
                   {"id":"p3","xyz":[0,0,-2]}],
        "curves": [{"id":"c1","type":"SketchLine","startSketchPoint":"p1","endSketchPoint":"p2"},
                   {"id":"c2","type":"SketchCircle","isReference":true,"centerSketchPoint":"p3"}],
        "constraints": [{"type":"CoincidentConstraint","refs":{"entities":["p1","p3"]}}]
    });
    let detail = SketchDetail::from_map(map.as_object().unwrap().clone());
    let heights = lifted_points(&detail, &ids(&detail));
    assert_eq!(heights.get(&p(103)), Some(&-20.0));
}

/// Restore the true dimension of a 3-4-5 triangle instead of its
/// flattened measurement. Use the same dimension and the file's value
/// for both a distance between the ends and the length of their line.
#[test]
fn a_lifted_lines_dimension_measures_its_length_in_space() {
    use mitcad_model::sketch::Dimension;
    use mitcad_model::{Parameters, ValueInput, expr::Unit};
    for kind in [
        DimensionKind::Length { line: p(3) },
        DimensionKind::Distance {
            a: mitcad_model::sketch::Ref::Point(p(1)),
            b: mitcad_model::sketch::Ref::Point(p(2)),
        },
    ] {
        let mut params = Parameters::default();
        let owner = FeatureUid(1);
        let value = params
            .add_dimension("4", Unit::MM, "", Some(owner))
            .unwrap();
        let mut planar = SketchDef::default();
        planar.entities.push(Entity::point(p(1), [0.0, 0.0]));
        planar.entities.push(Entity::point(p(2), [4.0, 0.0]));
        planar.entities.push(Entity::new(
            p(3),
            EntityKind::Line {
                start: p(1),
                end: p(2),
                centerline: false,
            },
        ));
        let id = ConstraintUid(1);
        planar
            .dimensions
            .push(Dimension::new(id, kind, Some(value)));
        let def = spatial_from_planar(&planar, None).unwrap().def;
        let mut edit = SpatialEdit::new(def, &mut params, owner, "Sketch");
        edit.release_from_plane(&[p(2)]).unwrap();
        edit.move_point(p(2), [4.0, 0.0, 3.0]).unwrap();
        restore_lengths(
            &mut edit,
            &[FileLength {
                id,
                height: 3.0,
                value: Some(ValueInput::Number(5.0)),
            }],
        )
        .unwrap();
        let (def, _, _) = edit.finish().unwrap();
        let dimension = def.dimension(id).unwrap();
        assert_eq!(dimension.kind, SpatialDimensionKind::Length { line: p(3) });
        assert_eq!(def.measure(&dimension.kind), Some(5.0));
        assert_eq!(params.value(dimension.value.unwrap()), Some(5.0));
    }
}

fn p(n: u32) -> EntityUid {
    EntityUid(n)
}

/// The planar sketch the reported one comes in as (mm, flattened): base
/// line c6 from p1 (60, -60) to p2 (60, 60), c7 up from p1 to the apex p3
/// (at the origin in the plane), c8 down to p2, the top line c9 from p4 to
/// p5 held on c7 and c8 (k10, k11), c7 and c8 equal (k12), and p6 held
/// on c7 at (30, -30), which the line in space does not pass (k13).
fn planar() -> SketchDef {
    let mut def = SketchDef::default();
    for (id, at) in [
        (1, [60.0, -60.0]),
        (2, [60.0, 60.0]),
        (3, [0.0, 0.0]),
        (4, [21.5, -21.5]),
        (5, [21.5, 21.5]),
        (6, [30.0, -30.0]),
    ] {
        def.entities.push(Entity::point(p(id), at));
    }
    for (id, a, b) in [(7, 1, 3), (8, 3, 2), (9, 4, 5), (16, 1, 2)] {
        def.entities.push(Entity::new(
            p(id),
            EntityKind::Line {
                start: p(a),
                end: p(b),
                centerline: false,
            },
        ));
    }
    let on = |point: u32, curve: u32| ConstraintKind::Coincident {
        point: Ref::Point(p(point)),
        entity: Ref::Curve(p(curve)),
    };
    for (id, kind) in [
        (10, on(4, 7)),
        (11, on(5, 8)),
        (12, ConstraintKind::Equal { a: p(7), b: p(8) }),
        (13, on(6, 7)),
        (14, ConstraintKind::Horizontal { line: p(9) }),
    ] {
        def.constraints
            .push(Constraint::new(ConstraintUid(id), kind));
    }
    def
}

/// Converted and lifted to the file's heights, the points held on the
/// rising lines are on them in space, the lines equal in true length; the
/// point the line in space does not pass, and the relation with no form in
/// space, stay in-plane relations.
#[test]
fn relations_on_the_lifted_lines_take_their_forms_in_space() {
    let converted = spatial_from_planar(&planar(), None).unwrap();
    let heights: BTreeMap<EntityUid, f64> = [(p(3), APEX), (p(4), 145.0), (p(5), 145.0)]
        .into_iter()
        .collect();
    let remade = spatial_relations(&converted.def, &heights);
    assert_eq!(
        remade,
        vec![
            (
                ConstraintUid(10),
                SpatialConstraintKind::PointOn {
                    point: p(4),
                    curve: p(7)
                }
            ),
            (
                ConstraintUid(11),
                SpatialConstraintKind::PointOn {
                    point: p(5),
                    curve: p(8)
                }
            ),
            (
                ConstraintUid(12),
                SpatialConstraintKind::Equal { a: p(7), b: p(8) }
            ),
        ]
    );
}

/// The reported panel's loop: the base c3, the lines c5 and c7 up to the
/// apex, cut where the top line c6 ends on them; c5 and c7 each keep the
/// portion below the cut or the one above it, four ways, the panel's (both
/// below) among them; the base and the top line are not cut.
#[test]
fn lines_cut_where_others_end_keep_either_portion() {
    let x = 60.0 * (1.0 - 145.0 / APEX);
    let (p4, p1, apex) = ([60.0, -60.0, 0.0], [60.0, 60.0, 0.0], [0.0, 0.0, APEX]);
    let (p9, p11) = ([x, -x, 145.0], [x, x, 145.0]);
    let lines = vec![
        (p(3), p4, p1),
        (p(5), p4, apex),
        (p(6), p9, p11),
        (p(7), apex, p1),
    ];
    let ways = loop_portions(&lines);
    assert_eq!(ways.len(), 4, "{ways:?}");
    let middle = |a: [f64; 3], b: [f64; 3]| scale(add_scaled(a, b, 1.0), 0.5);
    let panel = vec![(p(5), middle(p4, p9)), (p(7), middle(p11, p1))];
    let near = |a: &[(EntityUid, [f64; 3])], b: &[(EntityUid, [f64; 3])]| {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|((i, x), (j, y))| i == j && distance(*x, *y) < 1e-9)
    };
    assert!(ways.iter().any(|w| near(w, &panel)), "{ways:?}");
    assert!(
        ways.iter()
            .all(|w| w.iter().all(|(c, _)| *c == p(5) || *c == p(7)))
    );
}

/// Lines that meet only at their ends keep no portion: one way.
#[test]
fn lines_meeting_at_their_ends_are_not_cut() {
    let lines = vec![
        (p(1), [0.0, 0.0, 0.0], [10.0, 0.0, 5.0]),
        (p(2), [10.0, 0.0, 5.0], [0.0, 10.0, 0.0]),
        (p(3), [0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
    ];
    assert_eq!(loop_portions(&lines), vec![Vec::new()]);
}
