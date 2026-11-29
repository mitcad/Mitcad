// SPDX-License-Identifier: MIT
//! Tangent handles of fit point splines (mitcad#2627): a fit point's own
//! tangent at an end and at an inner point, set or by dragging its handle;
//! the curve still passes through its fit points, keeps the tangent, and
//! splines without own tangents keep their shape. Tangent and smooth
//! constraints keep acting, and the tangents go with their points.

use std::collections::BTreeSet;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist, dot, norm, sub};
use crate::ids::FeatureUid;
use crate::modify::Map2;
use crate::parameters::Parameters;
use crate::spline_tangents::{
    FitTangent, HandleDrag, HandleSide, TangentChange, TangentHandle, tangent_handles,
};

const FIT: [P2; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];

fn close(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-6
}

/// An open fit point spline through `places`: the spline and its points.
fn spline(edit: &mut SketchEdit<'_>, places: &[P2], closed: bool) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed,
        tangents: Vec::new(),
    });
    (id, points)
}

fn handles(edit: &SketchEdit<'_>, curve: EntityUid) -> Vec<TangentHandle> {
    let solved = edit.solved().unwrap();
    tangent_handles(&edit.def, &solved, curve)
}

fn own(edit: &SketchEdit<'_>, curve: EntityUid) -> Vec<FitTangent> {
    match &edit.def.entity(curve).unwrap().kind {
        EntityKind::FittedSpline { tangents, .. } => tangents.clone(),
        other => panic!("not a fit point spline: {other:?}"),
    }
}

/// The solved curve passes through every place.
fn passes_through(edit: &SketchEdit<'_>, curve: EntityUid, places: &[P2]) {
    let solved = edit.solved().unwrap();
    let c = &solved.curves[&curve];
    for p in places {
        let (t, _) = c.closest(*p);
        assert!(close(c.eval(t)[0], *p), "{p:?} is off the curve");
    }
}

#[test]
fn an_own_tangent_at_an_inner_point_and_an_end_is_kept_through_the_fit_points() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = spline(&mut edit, &FIT, false);
    let automatic = handles(&edit, c);
    assert_eq!(automatic.len(), 4);
    assert!(
        automatic
            .iter()
            .all(|h| !h.own && h.drag == HandleDrag::Free)
    );
    // Open: no tip before the start, none after the end.
    assert!(automatic[0].before.is_none() && automatic[0].after.is_some());
    assert!(automatic[3].before.is_some() && automatic[3].after.is_none());

    edit.set_spline_tangent(c, points[2], TangentChange::Set([0.0, -2.0]))
        .unwrap();
    edit.set_spline_tangent(c, points[0], TangentChange::Set([1.0, 0.0]))
        .unwrap();
    let h = handles(&edit, c);
    assert!(close(h[2].tangent, [0.0, -2.0]), "{:?}", h[2]);
    assert!(close(h[0].tangent, [1.0, 0.0]), "{:?}", h[0]);
    assert!(h[0].own && h[2].own && !h[1].own && !h[3].own);
    // The point stays, the curve passes through all of them.
    for (h, p) in h.iter().zip(FIT) {
        assert!(close(h.at, p));
    }
    passes_through(&edit, c, &FIT);
    // An inner point's two tips are aligned on its tangent: a third of
    // each neighbouring chord times the tangent.
    let (before, after) = (h[2].before.unwrap(), h[2].after.unwrap());
    let chord_before = dist(FIT[1], FIT[2]);
    let chord_after = dist(FIT[2], FIT[3]);
    assert!(
        close(before, [20.0, 2.0 * chord_before / 3.0]),
        "{before:?}"
    );
    assert!(close(after, [20.0, -2.0 * chord_after / 3.0]), "{after:?}");
    // The curve is C1 there (a double knot), not C2.
    let solved = edit.solved().unwrap();
    let Curve2::Nurbs(n) = &solved.curves[&c] else {
        panic!("a spline");
    };
    assert_eq!(n.knots.len(), 4 + 2 + 1 + 4, "{:?}", n.knots);

    // Automatic again: the shape it had.
    edit.set_spline_tangent(c, points[2], TangentChange::Automatic)
        .unwrap();
    edit.set_spline_tangent(c, points[0], TangentChange::Automatic)
        .unwrap();
    assert!(own(&edit, c).is_empty());
    let again = handles(&edit, c);
    for (a, b) in again.iter().zip(&automatic) {
        assert!(close(a.tangent, b.tangent), "{a:?} {b:?}");
    }
}

#[test]
fn a_dragged_handle_puts_its_tip_where_it_is_dropped_and_mirrors_the_other() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = spline(&mut edit, &FIT, false);
    // The middle point's handle after it, and the end's before it.
    edit.set_spline_tangent(
        c,
        points[1],
        TangentChange::Handle {
            side: HandleSide::After,
            to: [14.0, 14.0],
        },
    )
    .unwrap();
    edit.set_spline_tangent(
        c,
        points[3],
        TangentChange::Handle {
            side: HandleSide::Before,
            to: [30.0, 6.0],
        },
    )
    .unwrap();
    let h = handles(&edit, c);
    assert!(close(h[1].after.unwrap(), [14.0, 14.0]), "{:?}", h[1]);
    assert!(close(h[3].before.unwrap(), [30.0, 6.0]), "{:?}", h[3]);
    // The tip before the middle point is on the other side, aligned.
    let out = sub(h[1].after.unwrap(), h[1].at);
    let back = sub(h[1].before.unwrap(), h[1].at);
    assert!(
        (dot(out, back) + norm(out) * norm(back)).abs() <= 1e-6,
        "{out:?} {back:?}"
    );
    passes_through(&edit, c, &FIT);
    // An open spline's start has no tip before it.
    let error = edit
        .set_spline_tangent(
            c,
            points[0],
            TangentChange::Handle {
                side: HandleSide::Before,
                to: [-3.0, 0.0],
            },
        )
        .unwrap_err();
    assert!(error.contains("start"), "{error}");
    // A tip on the point: a tangent of no length.
    let error = edit
        .set_spline_tangent(
            c,
            points[1],
            TangentChange::Handle {
                side: HandleSide::After,
                to: FIT[1],
            },
        )
        .unwrap_err();
    assert!(error.contains("length"), "{error}");
}

#[test]
fn splines_without_own_tangents_keep_their_natural_shape() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, _) = spline(&mut edit, &FIT, false);
    let solved = edit.solved().unwrap();
    let Curve2::Nurbs(n) = &solved.curves[&c] else {
        panic!("a spline");
    };
    // The interior knots once each, natural (no curvature) ends.
    assert_eq!(n.knots.len(), 4 + 2 + 4, "{:?}", n.knots);
    let (lo, hi) = n.domain();
    assert!(norm(n.eval(lo)[2]) <= 1e-6 && norm(n.eval(hi)[2]) <= 1e-6);
    // Saved without a tangents field, and read back from older files.
    let saved = serde_json::to_value(edit.def.entity(c).unwrap()).unwrap();
    assert!(saved.get("tangents").is_none(), "{saved}");
    let read: Entity = serde_json::from_value(saved).unwrap();
    assert_eq!(&read, edit.def.entity(c).unwrap());
}

#[test]
fn own_tangents_are_saved_and_read_back() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = spline(&mut edit, &FIT, false);
    edit.set_spline_tangent(c, points[1], TangentChange::Set([0.5, 1.5]))
        .unwrap();
    let saved = serde_json::to_value(edit.def.entity(c).unwrap()).unwrap();
    let listed = &saved["tangents"];
    assert_eq!(listed[0]["point"], format!("p{}", points[1].0), "{saved}");
    let read: Entity = serde_json::from_value(saved).unwrap();
    assert_eq!(&read, edit.def.entity(c).unwrap());
    // A tangent at no fit point of it is refused when read.
    let mut def = edit.def.clone();
    if let Some(EntityKind::FittedSpline { tangents, .. }) = def.entity_mut(c).map(|e| &mut e.kind)
    {
        tangents[0].point = EntityUid(999);
    }
    assert!(def.check_definition().is_err());
}

#[test]
fn a_closed_spline_keeps_an_own_tangent_at_its_first_point() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let places = [[0.0, 0.0], [20.0, 0.0], [20.0, 15.0], [0.0, 15.0]];
    let (c, points) = spline(&mut edit, &places, true);
    let h = handles(&edit, c);
    // Closed: every point has both tips.
    assert!(h.iter().all(|h| h.before.is_some() && h.after.is_some()));
    edit.set_spline_tangent(c, points[0], TangentChange::Set([1.0, -1.0]))
        .unwrap();
    edit.set_spline_tangent(c, points[2], TangentChange::Set([-1.0, 0.0]))
        .unwrap();
    let h = handles(&edit, c);
    assert!(close(h[0].tangent, [1.0, -1.0]), "{:?}", h[0]);
    assert!(close(h[2].tangent, [-1.0, 0.0]), "{:?}", h[2]);
    passes_through(&edit, c, &places);
    // Where it closes, both ends of the curve have the tangent.
    let solved = edit.solved().unwrap();
    let curve = &solved.curves[&c];
    let (lo, hi) = curve.domain();
    assert!(close(curve.eval(lo)[1], curve.eval(hi)[1]));
}

/// A fixed line from (-10, 0) to (0, 0) and a spline from there, joined
/// by a tangent constraint (the spline's points fixed) or a smooth one
/// (its start fixed with the line).
fn joined(edit: &mut SketchEdit<'_>, smooth: bool) -> (EntityUid, Vec<EntityUid>) {
    let a = edit.add_point([-10.0, 0.0]);
    let places = [[0.0, 0.0], [10.0, 5.0], [20.0, 0.0]];
    let (c, points) = spline(edit, &places, false);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: points[0],
        centerline: false,
    });
    // A tangency leaves the tangent's length free, so the spline's points
    // may be fixed too. A smooth join to a line also holds the curvature:
    // with every fit point fixed, the curve's sideways freedom would not
    // meet both and the far points, so those stay free.
    let held = if smooth { 1 } else { points.len() };
    for id in [a, line].iter().chain(&points[..held]) {
        edit.def.entity_mut(*id).unwrap().fixed = true;
    }
    let kind = if smooth {
        ConstraintKind::Smooth {
            a: line,
            b: c,
            at: None,
        }
    } else {
        ConstraintKind::Tangent {
            a: line,
            b: c,
            at: None,
        }
    };
    edit.add_constraint(kind);
    (c, points)
}

#[test]
fn a_tangency_keeps_the_direction_and_the_handle_its_length() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = joined(&mut edit, false);
    let h = handles(&edit, c);
    assert_eq!(h[0].drag, HandleDrag::Length);
    assert_eq!(h[2].drag, HandleDrag::Free);
    assert!(
        h[0].tangent[1].abs() <= 1e-6 && h[0].tangent[0] > 0.0,
        "{:?}",
        h[0]
    );
    // Dragged off the line: only the length along it counts.
    edit.set_spline_tangent(
        c,
        points[0],
        TangentChange::Handle {
            side: HandleSide::After,
            to: [3.0, 4.0],
        },
    )
    .unwrap();
    let chord = dist([0.0, 0.0], [10.0, 5.0]);
    let h = handles(&edit, c);
    assert!(close(h[0].tangent, [9.0 / chord, 0.0]), "{:?}", h[0]);
    assert!(close(h[0].after.unwrap(), [3.0, 0.0]), "{:?}", h[0]);
    // Back over the point: refused.
    let error = edit
        .set_spline_tangent(
            c,
            points[0],
            TangentChange::Handle {
                side: HandleSide::After,
                to: [-3.0, 1.0],
            },
        )
        .unwrap_err();
    assert!(error.contains("tangency"), "{error}");
}

#[test]
fn a_smooth_join_holds_its_end() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = joined(&mut edit, true);
    let h = handles(&edit, c);
    assert_eq!(h[0].drag, HandleDrag::Held);
    let error = edit
        .set_spline_tangent(c, points[0], TangentChange::Set([1.0, 0.0]))
        .unwrap_err();
    assert!(error.contains("smooth join"), "{error}");
    // The other end is free.
    edit.set_spline_tangent(c, points[2], TangentChange::Set([1.0, -1.0]))
        .unwrap();
}

#[test]
fn own_tangents_go_with_their_points() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = spline(&mut edit, &FIT, false);
    edit.set_spline_tangent(c, points[1], TangentChange::Set([1.0, 0.0]))
        .unwrap();
    edit.set_spline_tangent(c, points[2], TangentChange::Set([0.0, -1.0]))
        .unwrap();
    // A copy turned a quarter turn: its tangents turn with it, on its own
    // points.
    let copies = edit
        .copy_entities(
            &[Ref::Curve(c)],
            &Map2::rotation([0.0, 0.0], std::f64::consts::FRAC_PI_2),
            &BTreeSet::new(),
            false,
        )
        .unwrap();
    let copy = copies[&c];
    let turned = own(&edit, copy);
    assert_eq!(turned.len(), 2);
    assert_eq!(turned[0].point, copies[&points[1]]);
    assert!(close(turned[0].tangent, [0.0, 1.0]), "{turned:?}");
    assert!(close(turned[1].tangent, [1.0, 0.0]), "{turned:?}");
    // A removed fit point takes its tangent with it.
    edit.remove_spline_point(c, points[2]).unwrap();
    let kept = own(&edit, c);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].point, points[1]);
}
