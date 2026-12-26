// SPDX-License-Identifier: MIT
//! Airfoils of a sketch (mitcad#6184): what is drawn and where, the ids
//! that stay while the values change, every way of ending the section, the
//! edits refused with nothing changed, and an airfoil deleted or made
//! ordinary geometry whole. The commands, undo and the file are tested
//! through the JSON api (`core/model-tests/sketch-curves`).

use serde_json::{Value, json};

use super::*;
use crate::airfoil::AirfoilDef;
use crate::def::SketchDef;
use crate::edit::{EditReport, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::modify::{DragTarget, Item, Map2};
use crate::parameters::Parameters;
use crate::sketch_airfoil::{AirfoilMade, FOLLOWS, INNER, UNLINKED};
use crate::values::ValueInput;
use mitcad_model_base::notice::FeatureError;

fn edit_of(def: SketchDef, params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(def, params, FeatureUid(1), "Sketch1")
}

/// What a person reads of a refusal or a note.
fn shown(error: &str) -> String {
    FeatureError::from_text(error).message
}

/// A section of a 100 mm chord from the origin, with `changes` to it.
fn input(changes: Value) -> AirfoilDef<ValueInput> {
    let mut value = json!({
        "profile": {"type": "naca_four_digit", "camber_ratio": 0.02,
                    "camber_position_ratio": 0.4, "thickness_ratio": 0.12},
        "trailing_edge": {"type": "standard"},
        "placement": {"chord": 100, "incidence_angle": 0, "pivot_ratio": 0, "x": 0, "y": 0},
    });
    for (group, fields) in changes.as_object().unwrap() {
        if group == "trailing_edge" {
            value[group.as_str()] = fields.clone();
            continue;
        }
        for (field, v) in fields.as_object().unwrap() {
            value[group.as_str()][field.as_str()] = v.clone();
        }
    }
    serde_json::from_value(value).unwrap()
}

/// A sketch with the airfoil alone.
fn drawn(params: &mut Parameters, changes: Value) -> (SketchDef, AirfoilMade) {
    let mut edit = edit_of(SketchDef::default(), params);
    let made = edit.airfoil(&input(changes)).unwrap();
    let (def, _) = edit.finish().unwrap();
    (def, made)
}

/// The airfoil changed to the whole definition `changes` gives.
fn edited(
    def: SketchDef,
    params: &mut Parameters,
    id: ConstraintUid,
    changes: Value,
) -> (SketchDef, AirfoilMade, EditReport) {
    let mut edit = edit_of(def, params);
    let made = edit.edit_airfoil(id, &input(changes)).unwrap();
    let (def, report) = edit.finish().unwrap();
    (def, made, report)
}

fn at(def: &SketchDef, id: EntityUid) -> P2 {
    match def.entity(id).unwrap().kind {
        EntityKind::Point { at } => at,
        ref other => panic!("{id:?} is {other:?}"),
    }
}

#[track_caller]
fn near(actual: P2, expected: P2) {
    assert!(dist(actual, expected) < 1e-6, "{actual:?}, {expected:?}");
}

#[test]
fn a_section_is_drawn_with_its_reference_points() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let a = &made.airfoil;
    assert_eq!(def.airfoils, vec![a.clone()]);
    near(at(&def, made.parts.leading_edge), [0.0, 0.0]);
    near(at(&def, made.parts.chord_end), [100.0, 0.0]);
    near(at(&def, a.pivot), [0.0, 0.0]);
    near(at(&def, a.quarter_chord), [25.0, 0.0]);
    // The standard trailing edge is 0.0021 * 5 * 0.12 on each side.
    let (upper, lower) = (made.parts.upper_end(), made.parts.lower_end());
    assert!((dist(at(&def, upper), at(&def, lower)) - 0.252).abs() < 1e-6);
    // Its curves: two surfaces and the edge that bound, the chord that does
    // not; every point held.
    for curve in [a.upper, a.lower, a.trailing_edge.unwrap()] {
        assert!(!def.entity(curve).unwrap().construction);
    }
    for mark in [a.chord, a.pivot, a.quarter_chord] {
        assert!(def.entity(mark).unwrap().construction);
    }
    assert!(
        def.entities
            .iter()
            .filter(|e| e.is_point())
            .all(|e| e.fixed)
    );
    assert!(made.deviation <= 100.0 * 2e-6, "{}", made.deviation);
    // Every value is a parameter with its unit, a plain number too.
    let values = a.section.values(&params).unwrap();
    assert_eq!(values.placement.chord, 100.0);
    assert_eq!(values.profile.designation().as_deref(), Some("NACA 2412"));
}

#[test]
fn a_symmetric_profile_has_mirrored_surfaces() {
    let mut params = Parameters::default();
    let symmetric = json!({"profile": {"camber_ratio": 0, "camber_position_ratio": 0}});
    let (def, made) = drawn(&mut params, symmetric);
    assert_eq!(made.parts.upper.len(), made.parts.lower.len());
    for (upper, lower) in made.parts.upper.iter().zip(&made.parts.lower) {
        let (u, l) = (at(&def, *upper), at(&def, *lower));
        near(u, [l[0], -l[1]]);
    }
}

#[test]
fn incidence_turns_about_the_pivot_wherever_it_is() {
    let turned = 10f64.to_radians();
    for share in [0.0, 0.25, 0.375, 1.0] {
        let mut params = Parameters::default();
        let (def, made) = drawn(
            &mut params,
            json!({"placement": {"incidence_angle": "10 deg", "pivot_ratio": share, "x": 5, "y": 7}}),
        );
        near(at(&def, made.airfoil.pivot), [5.0, 7.0]);
        // The leading edge rises, the trailing edge falls.
        let along = |s: f64| {
            let d = 100.0 * (s - share);
            [5.0 + d * turned.cos(), 7.0 - d * turned.sin()]
        };
        near(at(&def, made.parts.leading_edge), along(0.0));
        near(at(&def, made.airfoil.quarter_chord), along(0.25));
        near(at(&def, made.parts.chord_end), along(1.0));
    }
}

#[test]
fn every_id_stays_while_the_values_change() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let chord = made.airfoil.section.placement.chord;
    // A parameter changed elsewhere: the next edit finds the curves there.
    params.set_value(chord, 250.0).unwrap();
    let edit = edit_of(def, &mut params);
    near(at(&edit.def, made.parts.chord_end), [250.0, 0.0]);
    let (def, _) = edit.finish().unwrap();
    // A new shape by the command: the ids and the parameters stay.
    let (def, after, _) = edited(
        def,
        &mut params,
        made.airfoil.id,
        json!({"profile": {"camber_ratio": 0.09, "camber_position_ratio": 0.2,
                           "thickness_ratio": "21 %"},
               "placement": {"chord": 80, "pivot_ratio": "25 %", "x": 3}}),
    );
    assert_eq!(after.airfoil, made.airfoil);
    assert_eq!(after.parts.leading_edge, made.parts.leading_edge);
    assert_eq!(after.parts.upper_end(), made.parts.upper_end());
    assert_eq!(after.parts.lower_end(), made.parts.lower_end());
    assert_eq!(after.parts.chord_end, made.parts.chord_end);
    near(at(&def, after.airfoil.pivot), [3.0, 0.0]);
    assert_eq!(params.value(chord), Some(80.0));
    let thickness = after.airfoil.section.values(&params).unwrap();
    assert_eq!(
        thickness.profile.designation().as_deref(),
        Some("NACA 9221")
    );
}

#[test]
fn inner_control_points_come_and_go_and_none_is_left_over() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let counts = |def: &SketchDef| {
        let parts = def.airfoils[0]
            .parts(&EntityIndex::new(&def.entities))
            .unwrap();
        let points = def.entities.iter().filter(|e| e.is_point()).count();
        // The ends of the surfaces and of the chord, the pivot, the quarter
        // chord, and the inner points of the two surfaces.
        assert_eq!(points, 6 + parts.inner().count());
        parts.upper.len()
    };
    let first = counts(&def);
    let strong = json!({"profile": {"camber_ratio": 0.09, "camber_position_ratio": 0.2,
                                    "thickness_ratio": 0.21}});
    let (def, _, _) = edited(def, &mut params, made.airfoil.id, strong);
    let second = counts(&def);
    assert_ne!(first, second, "the shapes need other numbers of points");
    let (def, _, _) = edited(def, &mut params, made.airfoil.id, json!({}));
    assert_eq!(counts(&def), first);
}

#[test]
fn every_trailing_edge_is_drawn_and_can_be_changed() {
    let mut params = Parameters::default();
    let (def, made) = drawn(
        &mut params,
        json!({"trailing_edge": {"type": "custom", "thickness": 1.5}}),
    );
    let id = made.airfoil.id;
    let gap = |def: &SketchDef, made: &AirfoilMade| {
        dist(
            at(def, made.parts.upper_end()),
            at(def, made.parts.lower_end()),
        )
    };
    assert!((gap(&def, &made) - 1.5).abs() < 1e-6);
    // Finite to finite: the line and the ends stay.
    let (def, standard, _) = edited(def, &mut params, id, json!({}));
    assert_eq!(standard.airfoil.trailing_edge, made.airfoil.trailing_edge);
    assert_eq!(standard.parts.lower_end(), made.parts.lower_end());
    // Sharp: one point, no line; the surfaces and the upper end stay.
    let sharp = json!({"trailing_edge": {"type": "sharp"}});
    let (def, sharp, report) = edited(def, &mut params, id, sharp);
    assert_eq!(sharp.airfoil.trailing_edge, None);
    assert_eq!(sharp.parts.upper_end(), made.parts.upper_end());
    assert_eq!(sharp.parts.lower_end(), sharp.parts.upper_end());
    assert_eq!(
        (sharp.airfoil.upper, sharp.airfoil.lower),
        (made.airfoil.upper, made.airfoil.lower)
    );
    assert!(def.entity(made.parts.lower_end()).is_none());
    let line = Ref::Curve(made.airfoil.trailing_edge.unwrap()).to_string();
    assert!(report.removed.contains(&line), "{:?}", report.removed);
    // And finite again, with a new line.
    let (def, again, _) = edited(def, &mut params, id, json!({}));
    assert!(again.airfoil.trailing_edge.is_some());
    assert_eq!(again.parts.upper_end(), made.parts.upper_end());
    assert!((gap(&def, &again) - 0.252).abs() < 1e-6);
}

#[test]
fn a_value_that_gives_no_section_changes_nothing() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let before = params.clone();
    let mut edit = edit_of(def.clone(), &mut params);
    let kept = edit.def.clone();
    for (changes, words) in [
        (json!({"placement": {"chord": 0}}), "chord length"),
        (json!({"placement": {"chord": "2 s"}}), ""),
        (json!({"placement": {"chord": "Missing * 2"}}), ""),
        (json!({"profile": {"thickness_ratio": 12}}), "thickness"),
        (json!({"profile": {"camber_ratio": 0.7}}), "camber"),
        (
            json!({"trailing_edge": {"type": "custom", "thickness": 0}}),
            "greater than zero",
        ),
    ] {
        let refused = edit
            .edit_airfoil(made.airfoil.id, &input(changes.clone()))
            .unwrap_err();
        assert!(shown(&refused).contains(words), "{changes}: {refused}");
        let refused = edit.airfoil(&input(changes.clone())).unwrap_err();
        assert!(shown(&refused).contains(words), "{changes}: {refused}");
        assert_eq!(edit.def, kept, "{changes}");
    }
    drop(edit);
    assert_eq!(params, before);
    // A value changed elsewhere: told when the sketch is next edited, and
    // the definition is there to be mended.
    let chord = made.airfoil.section.placement.chord;
    params.set_value(chord, -1.0).unwrap();
    let refused = edit_of(def.clone(), &mut params).finish().unwrap_err();
    assert!(shown(&refused).contains("chord length"), "{refused}");
    let (def, _, _) = edited(def, &mut params, made.airfoil.id, json!({}));
    near(at(&def, made.parts.chord_end), [100.0, 0.0]);
}

#[test]
fn edits_that_would_break_the_airfoil_are_refused() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let a = made.airfoil.clone();
    let mut edit = edit_of(def, &mut params);
    let axis = {
        let start = edit.add_point([0.0, -50.0]);
        let end = edit.add_point([10.0, -50.0]);
        edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        })
    };
    let kept = edit.def.clone();
    let upper = Ref::Curve(a.upper);
    let refusals = [
        edit.trim(a.upper, [50.0, 8.0]),
        edit.set_construction(&[a.lower], true),
        edit.set_construction(&[a.chord], false),
        edit.set_centerline(&[a.chord], true),
        edit.set_fixed(&[Ref::Point(made.parts.leading_edge)], false),
        edit.move_entities(&[upper], &Map2::translation([1.0, 0.0])),
        edit.mirror(&[upper], axis).map(|_| ()),
        edit.fillet(a.upper, a.trailing_edge.unwrap(), &ValueInput::Number(0.1))
            .map(|_| ()),
    ];
    for (i, refused) in refusals.into_iter().enumerate() {
        let Err(refused) = refused else {
            panic!("edit {i} was not refused");
        };
        assert_eq!(shown(&refused), FOLLOWS, "edit {i}: {refused}");
    }
    let refused = edit.scale(2.0, [0.0, 0.0]).unwrap_err();
    assert!(shown(&refused).contains("chord length"), "{refused}");
    // One of its points alone is not deleted.
    let pivot = Item::Entity(Ref::Point(a.pivot));
    assert!(
        shown(&edit.remove(&[pivot]).unwrap_err()).contains("delete one of its curves"),
        "the pivot"
    );
    assert_eq!(edit.def, kept);
    // A drag leaves it where it is.
    let _ = edit.drag(&[DragTarget::By(a.upper, [5.0, 5.0])]);
    near(at(&edit.def, made.parts.leading_edge), [0.0, 0.0]);
    assert_eq!(edit.def.airfoils, kept.airfoils);
}

#[test]
fn its_own_curves_and_ends_may_be_constrained_but_no_inner_point() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let mut edit = edit_of(def.clone(), &mut params);
    let start = edit.add_point([110.0, 5.0]);
    let end = edit.add_point([150.0, 5.0]);
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(start),
        entity: Ref::Point(made.parts.chord_end),
    });
    let (joined, _) = edit.finish().unwrap();
    // The line follows the chord's end.
    let chord = made.airfoil.section.placement.chord;
    let mut wider = params.clone();
    wider.set_value(chord, 200.0).unwrap();
    let (moved, _) = edit_of(joined, &mut wider).finish().unwrap();
    let EntityKind::Line { start, .. } = moved.entity(line).unwrap().kind else {
        panic!("a line");
    };
    near(at(&moved, start), [200.0, 0.0]);
    // An inner control point has no name of its own.
    let mut edit = edit_of(def, &mut params);
    let free = edit.add_point([1.0, 1.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(free),
        entity: Ref::Point(made.parts.upper[2]),
    });
    let refused = edit.finish().unwrap_err();
    assert_eq!(shown(&refused), INNER, "{refused}");
}

#[test]
fn a_deleted_curve_takes_the_airfoil_along_and_leaves_the_users_own() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let mut edit = edit_of(def, &mut params);
    let end = edit.add_point([150.0, 5.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: made.parts.chord_end,
        end,
        centerline: false,
    });
    let (whole, _) = edit.finish().unwrap();
    // By one of its curves, or by its own id.
    for item in [
        Item::Entity(Ref::Curve(made.airfoil.lower)),
        Item::Constraint(made.airfoil.id),
    ] {
        let mut edit = edit_of(whole.clone(), &mut params);
        edit.remove(&[item]).unwrap();
        let (def, report) = edit.finish().unwrap();
        assert!(def.airfoils.is_empty());
        let left: Vec<EntityUid> = def.entities.iter().map(|e| e.id).collect();
        assert_eq!(left, vec![made.parts.chord_end, end, line]);
        assert!(!def.entity(made.parts.chord_end).unwrap().fixed);
        assert!(report.removed.contains(&made.airfoil.id.to_string()));
    }
}

#[test]
fn an_unlinked_airfoil_is_ordinary_geometry() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let entities = def.entities.len();
    let mut edit = edit_of(def, &mut params);
    let done = edit
        .convert_projected(&[Ref::Curve(made.airfoil.upper)])
        .unwrap();
    assert_eq!(done.airfoils, vec![made.airfoil.id]);
    assert_eq!(done.converted.len(), 4);
    let (def, report) = edit.finish().unwrap();
    assert!(report.notes.iter().any(|n| shown(n) == UNLINKED));
    assert!(def.airfoils.is_empty());
    assert_eq!(def.entities.len(), entities);
    assert!(def.entities.iter().all(|e| !e.fixed));
    // It follows nothing and is edited as any curve.
    params
        .set_value(made.airfoil.section.placement.chord, 300.0)
        .unwrap();
    let mut edit = edit_of(def, &mut params);
    near(at(&edit.def, made.parts.chord_end), [100.0, 0.0]);
    edit.set_construction(&[made.airfoil.upper], true).unwrap();
}

/// A 3D sketch has no airfoils: Convert to 3D Sketch keeps the curves and
/// says that they no longer follow the values (mitcad#6467).
#[test]
fn an_airfoil_in_a_3d_sketch_is_told_as_ordinary_curves() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    let converted = crate::spatial_convert::spatial_from_planar(&def, None).unwrap();
    let [told] = converted.not_kept.as_slice() else {
        panic!("{:?}", converted.not_kept);
    };
    assert_eq!(
        shown(told),
        "airfoils became ordinary curves of the shape they have now, without their values"
    );
    let upper = Ref::Curve(made.airfoil.upper).to_string();
    assert!(FeatureError::from_text(told).agent_text().contains(&upper));
}

#[test]
fn a_record_without_its_geometry_is_no_sketch() {
    let mut params = Parameters::default();
    let (def, made) = drawn(&mut params, json!({}));
    assert_eq!(def.check_definition(), Ok(()));
    let mut lost = def.clone();
    lost.entities.retain(|e| e.id != made.airfoil.quarter_chord);
    assert!(lost.check_definition().is_err());
    let mut opened = def.clone();
    opened.airfoils[0].trailing_edge = None;
    assert!(opened.check_definition().is_err());
    let mut twice = def;
    twice.airfoils.push(twice.airfoils[0].clone());
    assert!(twice.check_definition().is_err());
}
