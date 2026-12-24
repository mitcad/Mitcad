// SPDX-License-Identifier: MIT
//! Dimensions from the midpoint of a line or an arc (mitcad#4587): `c4:mid`
//! in the point slots of the distances between points and of a point to
//! line distance, as constraints take it (mitcad#3356). A slot's dashed
//! centre line gives its middle and its rounded ends their tips, so the
//! slot is positioned from its middle and its overall length is measured
//! tip to tip, driven or driving. The dimensions follow the curves, are
//! read and written as they were made, and go with a removed or split
//! curve. Convert to 3D Sketch carries them from points held at the
//! midpoints (mitcad#4724).

use serde_json::json;

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::modify::{BreakAt, BreakMode, Item};
use crate::parameters::Parameters;
use crate::tools::SlotMode;
use crate::values::ValueInput;
use crate::{ConstraintUid, DimensionKind, EntityKind, Ref};

/// A straight slot's rounded ends and its construction centre line.
struct Slot {
    /// The end arcs: around the first centre, then around the second.
    arcs: [EntityUid; 2],
    centre_line: EntityUid,
}

/// A slot between the centres `a` and `b`, `width` wide.
fn slot(edit: &mut SketchEdit, a: P2, b: P2, width: f64) -> Slot {
    let curves = edit
        .slot(
            SlotMode::CenterToCenter {
                a: PointInput::At(a),
                b: PointInput::At(b),
            },
            width,
            false,
        )
        .unwrap();
    let centre_line = edit
        .def
        .entities
        .iter()
        .rev()
        .find(|e| e.construction && matches!(e.kind, EntityKind::Line { .. }))
        .map(|e| e.id)
        .unwrap();
    // The outline: top, the arc at b, bottom, the arc at a.
    Slot {
        arcs: [curves[3], curves[1]],
        centre_line,
    }
}

fn fixed_point(edit: &mut SketchEdit, at: P2) -> EntityUid {
    let p = edit.add_point(at);
    edit.def.entity_mut(p).unwrap().fixed = true;
    p
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-6
}

fn kind(value: serde_json::Value) -> Result<DimensionKind, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// A driven dimension's value as the solve measures it.
fn driven(edit: &mut SketchEdit, kind: DimensionKind) -> f64 {
    let id = edit.add_dimension(kind, None, true, None).unwrap();
    edit.solved().unwrap().status.driven[&id]
}

fn driving(edit: &mut SketchEdit, kind: DimensionKind, value: f64) -> ConstraintUid {
    edit.add_dimension(kind, Some(&ValueInput::Number(value)), false, None)
        .unwrap()
}

fn solved_middle(edit: &SketchEdit, curve: EntityUid) -> P2 {
    edit.solved().unwrap().curves[&curve].middle().unwrap()
}

#[test]
fn midpoint_ids_are_read_and_written_in_the_point_slots_of_distances() {
    let read = [
        json!({"type": "distance", "a": "c4:mid", "b": "p3"}),
        json!({"type": "distance", "a": "c4:mid", "b": "c9:mid"}),
        json!({"type": "horizontal_distance", "a": "p3", "b": "c4:mid"}),
        json!({"type": "vertical_distance", "a": "p3", "b": "c4:mid", "signed": true}),
        json!({"type": "point_line_distance", "point": "c4:mid", "line": "c9"}),
    ];
    for value in read {
        let k = kind(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert!(k.names_mid(), "{value}");
        assert!(k.holds_middle_of(EntityUid(4)), "{value}");
        assert_eq!(serde_json::to_value(&k).unwrap(), value, "written as read");
    }
    // Older designs' points read as before.
    assert_eq!(
        kind(json!({"type": "distance", "a": "p3", "b": "p5"})).unwrap(),
        DimensionKind::Distance {
            a: Ref::Point(EntityUid(3)),
            b: Ref::Point(EntityUid(5)),
        }
    );
    // A curve is no point, and the other slots take no midpoint.
    for value in [
        json!({"type": "distance", "a": "c4", "b": "p3"}),
        json!({"type": "point_line_distance", "point": "p3", "line": "c4:mid"}),
        json!({"type": "radius", "curve": "c4:mid"}),
        json!({"type": "tangent_point_distance", "circle": "c4", "point": "c5:mid"}),
    ] {
        assert!(kind(value.clone()).is_err(), "{value} is refused");
    }
}

#[test]
fn a_slot_gives_its_middle_and_its_full_rounded_span() {
    // Horizontal, vertical and slanted.
    for (a, b) in [
        ([0.0, 0.0], [20.0, 0.0]),
        ([5.0, 5.0], [5.0, -15.0]),
        ([0.0, 0.0], [12.0, 16.0]),
    ] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let s = slot(&mut edit, a, b, 6.0);
        let length = dist(a, b);
        let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
        let centre = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        assert!(near(
            edit.position(Ref::Mid(s.centre_line)).unwrap(),
            centre
        ));
        // The rounded ends' tips, on the slot's axis beyond its centres.
        let tip_a = [a[0] - 3.0 * along[0], a[1] - 3.0 * along[1]];
        let tip_b = [b[0] + 3.0 * along[0], b[1] + 3.0 * along[1]];
        assert!(near(solved_middle(&edit, s.arcs[0]), tip_a), "{a:?} {b:?}");
        assert!(near(solved_middle(&edit, s.arcs[1]), tip_b), "{a:?} {b:?}");
        let span = driven(
            &mut edit,
            DimensionKind::Distance {
                a: Ref::Mid(s.arcs[0]),
                b: Ref::Mid(s.arcs[1]),
            },
        );
        assert!((span - (length + 6.0)).abs() < 1e-6, "{span}");
        let origin = fixed_point(&mut edit, [0.0, 0.0]);
        let x = driven(
            &mut edit,
            DimensionKind::HorizontalDistance {
                a: Ref::Point(origin),
                b: Ref::Mid(s.centre_line),
                signed: true,
                reversed: false,
            },
        );
        assert!((x - centre[0]).abs() < 1e-6, "{x}");
        edit.def.check_definition().unwrap();
    }
}

#[test]
fn driving_the_middle_and_the_tip_span_moves_and_sizes_the_slot() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let origin = fixed_point(&mut edit, [0.0, 0.0]);
    let s = slot(&mut edit, [10.0, 5.0], [30.0, 5.0], 6.0);
    driving(&mut edit, DimensionKind::Diameter { curve: s.arcs[1] }, 6.0);
    driving(
        &mut edit,
        DimensionKind::Distance {
            a: Ref::Mid(s.arcs[0]),
            b: Ref::Mid(s.arcs[1]),
        },
        40.0,
    );
    driving(
        &mut edit,
        DimensionKind::HorizontalDistance {
            a: Ref::Point(origin),
            b: Ref::Mid(s.centre_line),
            signed: false,
            reversed: false,
        },
        25.0,
    );
    driving(
        &mut edit,
        DimensionKind::VerticalDistance {
            a: Ref::Point(origin),
            b: Ref::Mid(s.centre_line),
            signed: false,
            reversed: false,
        },
        10.0,
    );
    edit.def.check_definition().unwrap();
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.conflicts.is_empty(),
        "{:?}",
        solved.status.conflicts
    );
    let middle = solved.curves[&s.centre_line].middle().unwrap();
    assert!(near(middle, [25.0, 10.0]), "{middle:?}");
    let tips = [
        solved.curves[&s.arcs[0]].middle().unwrap(),
        solved.curves[&s.arcs[1]].middle().unwrap(),
    ];
    assert!((dist(tips[0], tips[1]) - 40.0).abs() < 1e-6, "{tips:?}");
    // The tips are where the centres and the radius put them.
    let line = solved.curves[&s.centre_line].clone();
    let crate::geometry::Curve2::Line { a, b } = line else {
        panic!("{line:?}");
    };
    assert!((dist(a, b) - 34.0).abs() < 1e-6);
    // No point was made for a midpoint.
    let points = edit.def.entities.iter().filter(|e| e.is_point()).count();
    assert_eq!(points, 1 + 6, "the origin and the slot's own six");
}

#[test]
fn a_midpoint_is_measured_from_a_line_and_not_from_its_own() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (top, bottom) = (
        fixed_point(&mut edit, [-5.0, 50.0]),
        fixed_point(&mut edit, [-5.0, -50.0]),
    );
    let wall = edit.add_curve(EntityKind::Line {
        start: bottom,
        end: top,
        centerline: false,
    });
    let s = slot(&mut edit, [10.0, 5.0], [30.0, 5.0], 6.0);
    let gap = driven(
        &mut edit,
        DimensionKind::PointLineDistance {
            point: Ref::Mid(s.centre_line),
            line: wall,
        },
    );
    assert!((gap - 25.0).abs() < 1e-6, "{gap}");
    edit.def.check_definition().unwrap();
    // The midpoint of a curve that has none, refused before any solve.
    let circle_centre = edit.add_point([0.0, 30.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center: circle_centre,
        radius: 4.0,
        start: 0.0,
    });
    let error = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Mid(circle),
                b: Ref::Point(top),
            },
            None,
            true,
            None,
        )
        .unwrap_err();
    // As for a constraint (mitcad#3356): `k9: c9 is not a line or an arc`.
    assert!(error.contains("is not a line or an arc"), "{error}");
    // A line's midpoint from the line itself measures nothing.
    edit.add_dimension(
        DimensionKind::PointLineDistance {
            point: Ref::Mid(wall),
            line: wall,
        },
        None,
        true,
        None,
    )
    .unwrap();
    let error = edit.def.check_definition().unwrap_err();
    assert!(error.contains("no distance from the line"), "{error}");
}

#[test]
fn a_dimension_from_a_midpoint_follows_the_curve() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let origin = fixed_point(&mut edit, [0.0, 0.0]);
    // Fixed centres and a fixed width: only the stored end moves it.
    let (a, b) = (
        fixed_point(&mut edit, [10.0, 0.0]),
        fixed_point(&mut edit, [30.0, 0.0]),
    );
    let curves = edit
        .slot(
            SlotMode::CenterToCenter {
                a: PointInput::Existing(a),
                b: PointInput::Existing(b),
            },
            6.0,
            false,
        )
        .unwrap();
    let tip = curves[1];
    driving(&mut edit, DimensionKind::Diameter { curve: tip }, 6.0);
    let id = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(origin),
                b: Ref::Mid(tip),
            },
            None,
            true,
            None,
        )
        .unwrap();
    assert!((edit.solved().unwrap().status.driven[&id] - 33.0).abs() < 1e-6);
    // The slot made longer: the driven value follows its tip.
    edit.def.entity_mut(b).unwrap().kind = EntityKind::Point { at: [40.0, 0.0] };
    let value = edit.solved().unwrap().status.driven[&id];
    assert!((value - 43.0).abs() < 1e-6, "{value}");
}

#[test]
fn removing_or_splitting_the_curve_takes_its_midpoint_s_dimensions() {
    // Removed: the dimension goes with it, the point stays.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let p = fixed_point(&mut edit, [0.0, 20.0]);
    let s = slot(&mut edit, [10.0, 0.0], [30.0, 0.0], 6.0);
    let held = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(p),
                b: Ref::Mid(s.centre_line),
            },
            None,
            true,
            None,
        )
        .unwrap();
    edit.remove(&[Item::Entity(Ref::Curve(s.centre_line))])
        .unwrap();
    assert!(edit.def.dimensions.iter().all(|d| d.id != held));
    assert!(edit.def.entity(p).is_some(), "the point stays");
    edit.def.check_definition().unwrap();

    // Split: no piece has the old middle.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let p = fixed_point(&mut edit, [15.0, 8.0]);
    let (a, b) = (edit.add_point([0.0, 0.0]), edit.add_point([30.0, 0.0]));
    let l = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let held = edit
        .add_dimension(
            DimensionKind::VerticalDistance {
                a: Ref::Point(p),
                b: Ref::Mid(l),
                signed: false,
                reversed: false,
            },
            None,
            true,
            None,
        )
        .unwrap();
    edit.break_curve(l, BreakAt::At([5.0, 0.0]), BreakMode::Point)
        .unwrap();
    assert!(edit.def.dimensions.iter().all(|d| d.id != held));
    let notes = edit.report.notes.join(" | ");
    assert!(
        notes.contains("dimension from the split curve's midpoint"),
        "{notes}"
    );
    edit.def.check_definition().unwrap();
}

#[test]
fn a_copy_names_its_own_curve_s_midpoint() {
    let mut kind = DimensionKind::Distance {
        a: Ref::Mid(EntityUid(4)),
        b: Ref::Point(EntityUid(3)),
    };
    let copies = [(EntityUid(4), EntityUid(14)), (EntityUid(3), EntityUid(13))]
        .into_iter()
        .collect();
    crate::cleanup::remap_dimension(&mut kind, &copies);
    assert_eq!(
        kind,
        DimensionKind::Distance {
            a: Ref::Mid(EntityUid(14)),
            b: Ref::Point(EntityUid(13)),
        }
    );
}

/// mitcad#4724: Convert to 3D Sketch carries the dimensions from midpoints.
/// A slot positioned from its centre line's middle and sized tip to tip
/// converts with every dimension's value and driving state; each midpoint
/// becomes a point held there by a 3D Midpoint relation, the 3D solve puts
/// every point where the planar solve had it with the same freedom, the
/// driven one measures the same, and the span still drives the slot.
#[test]
fn a_slot_dimensioned_from_midpoints_converts_and_solves_to_the_same_places() {
    use crate::spatial::{SpatialConstraintKind, SpatialDimensionKind};
    use crate::spatial_convert::spatial_from_planar;
    use std::collections::BTreeMap;
    let mut params = Parameters::default();
    let (def, planar, s, span, reach) = {
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let origin = fixed_point(&mut edit, [0.0, 0.0]);
        let s = slot(&mut edit, [10.0, 5.0], [30.0, 5.0], 6.0);
        driving(&mut edit, DimensionKind::Diameter { curve: s.arcs[1] }, 6.0);
        let span = driving(
            &mut edit,
            DimensionKind::Distance {
                a: Ref::Mid(s.arcs[0]),
                b: Ref::Mid(s.arcs[1]),
            },
            40.0,
        );
        driving(
            &mut edit,
            DimensionKind::HorizontalDistance {
                a: Ref::Point(origin),
                b: Ref::Mid(s.centre_line),
                signed: false,
                reversed: false,
            },
            25.0,
        );
        driving(
            &mut edit,
            DimensionKind::VerticalDistance {
                a: Ref::Point(origin),
                b: Ref::Mid(s.centre_line),
                signed: false,
                reversed: false,
            },
            10.0,
        );
        let reach = edit
            .add_dimension(
                DimensionKind::Distance {
                    a: Ref::Point(origin),
                    b: Ref::Mid(s.centre_line),
                },
                None,
                true,
                None,
            )
            .unwrap();
        let planar = edit.solved().unwrap();
        (edit.def.clone(), planar, s, span, reach)
    };
    assert!(planar.status.conflicts.is_empty());
    let converted = spatial_from_planar(&def, Some(&planar)).unwrap();
    let spatial = &converted.def;

    // One point per curve, at its solved middle, held by a Midpoint.
    let mut held: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
    for (point, curve, relation) in &converted.midpoints {
        let kind = &spatial.constraint(*relation).unwrap().kind;
        assert_eq!(
            *kind,
            SpatialConstraintKind::Midpoint {
                point: *point,
                curve: *curve
            }
        );
        assert!(def.entity(*point).is_none(), "a new point");
        let at = spatial.point(*point).unwrap().at;
        let middle = planar.curves[curve].middle().unwrap();
        assert!(near([at[0], at[1]], middle) && at[2] == 0.0, "{at:?}");
        held.insert(*curve, *point);
    }
    let mut curves: Vec<EntityUid> = held.keys().copied().collect();
    let mut expected = vec![s.centre_line, s.arcs[0], s.arcs[1]];
    curves.sort();
    expected.sort();
    assert_eq!(curves, expected);

    // Every dimension kept with its value and state, from the points.
    assert_eq!(spatial.dimensions.len(), def.dimensions.len());
    for d in &def.dimensions {
        let kept = spatial.dimension(d.id).unwrap();
        assert_eq!(kept.value, d.value, "{}", d.id);
        let SpatialDimensionKind::InPlane { dimension, .. } = &kept.kind else {
            panic!("{:?}", kept.kind);
        };
        assert!(!dimension.names_mid(), "{dimension:?}");
        let mut planar_kind = d.kind.clone();
        for r in planar_kind.positions_mut() {
            if let Ref::Mid(curve) = *r {
                *r = Ref::Point(held[&curve]);
            }
        }
        assert_eq!(*dimension, planar_kind);
    }
    assert!(spatial.dimension(reach).unwrap().value.is_none(), "driven");
    assert!(converted.in_plane.contains(&span));

    // Solved in 3D: the same places, freedom and driven value.
    let span_param = def
        .dimensions
        .iter()
        .find(|d| d.id == span)
        .and_then(|d| d.value);
    let value_of =
        |params: &Parameters, id: crate::parameters::ParamId, wanted: Option<f64>| match wanted {
            Some(v) if Some(id) == span_param => Ok(v),
            _ => params.value(id).ok_or_else(|| "no value".to_owned()),
        };
    let solve = |wanted: Option<f64>| {
        let mut value = |id| value_of(&params, id, wanted);
        spatial
            .build(&mut value, &BTreeMap::new())
            .and_then(|mut model| model.solve())
            .unwrap()
    };
    let solved = solve(None);
    for (id, at) in &planar.points {
        let p = solved.points[id];
        assert!(near([p[0], p[1]], *at) && p[2].abs() < 1e-9, "p{}", id.0);
    }
    for (curve, point) in &held {
        let p = solved.points[point];
        let middle = planar.curves[curve].middle().unwrap();
        assert!(near([p[0], p[1]], middle) && p[2].abs() < 1e-9);
    }
    assert_eq!(solved.status.dof, planar.status.dof, "{:?}", solved.status);
    assert!(solved.status.redundant.is_empty(), "{:?}", solved.status);
    let measured = solved.status.measured[&reach];
    assert!((measured - planar.status.driven[&reach]).abs() < 1e-6);
    assert!((measured - 25.0f64.hypot(10.0)).abs() < 1e-6, "{measured}");

    // The span still drives the slot, tip to tip.
    let wider = solve(Some(50.0));
    let tip = |k: usize| {
        let p = wider.points[&held[&s.arcs[k]]];
        [p[0], p[1]]
    };
    assert!((dist(tip(0), tip(1)) - 50.0).abs() < 1e-6);
    let centre = wider.points[&held[&s.centre_line]];
    assert!(near([centre[0], centre[1]], [25.0, 10.0]), "{centre:?}");
}

/// mitcad#4724: a point a planar Midpoint holds at the curve's middle is
/// the one the converted dimension measures from (no new point), and a
/// midpoint of something that is no line or arc of the sketch is refused
/// in words.
#[test]
fn a_point_held_at_the_midpoint_is_taken_and_another_curve_refused() {
    use crate::ConstraintKind;
    use crate::spatial::SpatialDimensionKind;
    use crate::spatial_convert::spatial_from_planar;
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let origin = fixed_point(&mut edit, [0.0, 20.0]);
    let s = slot(&mut edit, [10.0, 0.0], [30.0, 0.0], 6.0);
    let centre = edit.add_point([20.0, 0.0]);
    edit.add_constraint(ConstraintKind::Midpoint {
        point: centre,
        curve: s.centre_line,
    });
    let reach = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(origin),
                b: Ref::Mid(s.centre_line),
            },
            None,
            true,
            None,
        )
        .unwrap();
    let converted = spatial_from_planar(&edit.def, None).unwrap();
    assert!(converted.midpoints.is_empty());
    let kind = &converted.def.dimension(reach).unwrap().kind;
    assert_eq!(
        *kind,
        SpatialDimensionKind::InPlane {
            dimension: DimensionKind::Distance {
                a: Ref::Point(origin),
                b: Ref::Point(centre),
            },
            normal: crate::spatial::SpatialAxis::Z,
        }
    );

    // A midpoint of a curve the sketch does not have.
    let mut def = edit.def.clone();
    def.dimensions
        .iter_mut()
        .find(|d| d.id == reach)
        .unwrap()
        .kind = DimensionKind::Distance {
        a: Ref::Point(origin),
        b: Ref::Mid(EntityUid(999)),
    };
    let error = spatial_from_planar(&def, None).unwrap_err();
    assert!(
        error.contains("midpoint of a curve that is not a line or an arc of the sketch"),
        "{error}"
    );
}
