// SPDX-License-Identifier: MIT
//! Extend to Meet with projected picks (mitcad#2840, GitHub
//! mitcad/Mitcad#906), on the layout of the reported sketch: a projected
//! body edge (reference geometry its projection lists, ending on projected
//! points), an ordinary line drawn over it from one of its projected points
//! to the other, and an ordinary line across. A projected pick is refused
//! in words that say which pick it is; Convert to Unlinked Sketch Geometry
//! takes it and Extend to Meet then extends it; the ordinary line drawn
//! over the edge extends as it is. A curve a projection lists without the
//! reference flag is projected as well, and converts.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::{EntityKind, Projection, Ref};
use mitcad_model_base::notice::FeatureError;

fn line(edit: &mut SketchEdit, a: P2, b: P2) -> EntityUid {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    line_between(edit, start, end)
}

fn line_between(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

fn ends(edit: &SketchEdit, curve: EntityUid) -> (EntityUid, EntityUid) {
    edit.def.entity(curve).unwrap().kind.ends().unwrap()
}

fn solved_ends(edit: &SketchEdit, curve: EntityUid) -> (P2, P2) {
    edit.solved().unwrap().curves[&curve]
        .clone()
        .ends()
        .unwrap()
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-7
}

/// A linked projection of a body edge (as the reported sketch's are, by
/// geometry) listing `entities`.
fn projection(source: &str, entities: Vec<Ref>) -> Projection {
    let mut p: Projection = serde_json::from_value(serde_json::json!({
        "source": source,
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    p.entities = entities;
    p
}

/// Marks an entity as projected reference geometry, fixed where its
/// source puts it.
fn reference(edit: &mut SketchEdit, id: EntityUid) {
    let e = edit.def.entity_mut(id).unwrap();
    e.reference = true;
    e.fixed = true;
}

/// The reported layout.
struct Layout {
    /// The projected edge from (0, 0) to (40, 0).
    edge: EntityUid,
    /// The ordinary line drawn over it, from its end to its start.
    over: EntityUid,
    /// An ordinary line across, from (60, 5) to (60, 15).
    across: EntityUid,
}

fn layout(edit: &mut SketchEdit) -> Layout {
    let edge = line(edit, [0.0, 0.0], [40.0, 0.0]);
    let (s, e) = ends(edit, edge);
    for id in [s, e, edge] {
        reference(edit, id);
    }
    edit.def.projections.push(projection(
        "E{F2:import(14)|F2:import(5)}",
        vec![Ref::Point(s), Ref::Point(e), Ref::Curve(edge)],
    ));
    let over = line_between(edit, e, s);
    let across = line(edit, [60.0, 5.0], [60.0, 15.0]);
    Layout { edge, over, across }
}

/// What a person reads of a refusal: in words, no curve names in it.
fn shown(error: &str) -> String {
    let message = FeatureError::from_text(error).message;
    assert!(
        !message
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w.len() > 1
                && (w.starts_with('c') || w.starts_with('p'))
                && w[1..].chars().all(|c| c.is_ascii_digit())),
        "{message}"
    );
    message
}

#[test]
fn a_projected_pick_is_refused_naming_which_pick_it_is() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch1");
    let l = layout(&mut edit);
    let before = edit.def.clone();
    let first = edit
        .extend_to_meet(l.edge, [10.0, 0.0], l.across, [60.0, 12.0], 0)
        .unwrap_err();
    assert_eq!(edit.def, before, "nothing changed");
    let first = shown(&first);
    assert!(
        first.contains("first picked curve is projected")
            && first.contains("Convert to Unlinked Sketch Geometry"),
        "{first}"
    );
    let second = edit
        .extend_to_meet(l.across, [60.0, 12.0], l.edge, [10.0, 0.0], 0)
        .unwrap_err();
    assert_eq!(edit.def, before, "nothing changed");
    let second = shown(&second);
    assert!(
        second.contains("second picked curve is projected"),
        "{second}"
    );
    // The agents' detail still names the curve.
    let detail = FeatureError::from_text(
        &edit
            .extend_to_meet(l.edge, [10.0, 0.0], l.across, [60.0, 12.0], 0)
            .unwrap_err(),
    )
    .detail;
    assert!(detail.contains(&format!("c{}", l.edge.0)), "{detail}");
}

#[test]
fn the_ordinary_line_over_the_projected_edge_meets_as_it_is() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch1");
    let l = layout(&mut edit);
    let (edge_start, edge_end) = ends(&edit, l.edge);
    edit.extend_to_meet(l.over, [10.0, 0.0], l.across, [60.0, 12.0], 0)
        .unwrap();
    // The line ends at the meeting point; the projected edge keeps its
    // points where its source puts them.
    let (s, e) = solved_ends(&edit, l.over);
    assert!(near(s, [60.0, 0.0]) && near(e, [0.0, 0.0]), "{s:?} {e:?}");
    assert_eq!(ends(&edit, l.edge), (edge_start, edge_end));
    let (s, e) = solved_ends(&edit, l.edge);
    assert!(near(s, [0.0, 0.0]) && near(e, [40.0, 0.0]), "{s:?} {e:?}");
    let (s, e) = solved_ends(&edit, l.across);
    assert!(near(s, [60.0, 0.0]) && near(e, [60.0, 15.0]), "{s:?} {e:?}");
    assert!(edit.def.entity(edge_end).unwrap().reference);
}

#[test]
fn the_projected_pick_converts_and_then_meets() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch1");
    let l = layout(&mut edit);
    let converted = edit.convert_projected(&[Ref::Curve(l.edge)]).unwrap();
    assert!(
        converted.converted.contains(&Ref::Curve(l.edge)),
        "{converted:?}"
    );
    assert!(!edit.def.entity(l.edge).unwrap().reference);
    assert!(
        edit.def.projections.is_empty(),
        "{:?}",
        edit.def.projections
    );
    edit.extend_to_meet(l.edge, [10.0, 0.0], l.across, [60.0, 12.0], 0)
        .unwrap();
    let (s, e) = solved_ends(&edit, l.edge);
    assert!(near(s, [0.0, 0.0]) && near(e, [60.0, 0.0]), "{s:?} {e:?}");
    let (s, e) = solved_ends(&edit, l.across);
    assert!(near(s, [60.0, 0.0]) && near(e, [60.0, 15.0]), "{s:?} {e:?}");
}

#[test]
fn a_curve_listed_without_the_reference_flag_is_projected_and_converts() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch1");
    let l = layout(&mut edit);
    // Listed by a projection, the curve and its start, without the flag.
    let unflagged = line(&mut edit, [0.0, 20.0], [40.0, 20.0]);
    let (start, _) = ends(&edit, unflagged);
    edit.def.projections.push(projection(
        "E{F2:import(5)|F2:import(7)}",
        vec![Ref::Point(start), Ref::Curve(unflagged)],
    ));
    let refused = edit
        .extend_to_meet(unflagged, [10.0, 20.0], l.across, [60.0, 12.0], 0)
        .unwrap_err();
    assert!(
        shown(&refused).contains("first picked curve is projected"),
        "{refused}"
    );
    let converted = edit.convert_projected(&[Ref::Curve(unflagged)]).unwrap();
    assert!(
        converted.converted.contains(&Ref::Curve(unflagged))
            && converted.converted.contains(&Ref::Point(start)),
        "{converted:?}"
    );
    edit.extend_to_meet(unflagged, [10.0, 20.0], l.across, [60.0, 12.0], 0)
        .unwrap();
    let (s, e) = solved_ends(&edit, unflagged);
    assert!(near(s, [0.0, 20.0]) && near(e, [60.0, 20.0]), "{s:?} {e:?}");
}

#[test]
fn a_point_listed_without_the_reference_flag_converts_alone() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch1");
    let point = edit.add_point([20.0, 30.0]);
    edit.def.projections.push(projection(
        "E{F2:import(15)|F2:import(5)}",
        vec![Ref::Point(point)],
    ));
    let converted = edit.convert_projected(&[Ref::Point(point)]).unwrap();
    assert_eq!(converted.converted, vec![Ref::Point(point)]);
    assert!(edit.def.projections.is_empty());
}

#[test]
fn ordinary_geometry_is_not_converted() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch1");
    let l = layout(&mut edit);
    let before = edit.def.clone();
    // The line drawn over the projected edge, ending on its projected
    // points, is the sketch's own: nothing to convert.
    let refused = edit
        .convert_projected(&[Ref::Curve(l.over), Ref::Curve(l.across)])
        .unwrap_err();
    assert!(refused.contains("nothing to convert"), "{refused}");
    assert_eq!(edit.def, before);
}
