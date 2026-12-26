// SPDX-License-Identifier: MIT
//! Simplify Spline (mitcad#5550, GitHub mitcad/Mitcad#1373): the issue's
//! acceptance cases on the sketch edit. Knots inserted exactly go again
//! exactly; a rational quadratic stays rational of degree 2; collinear fit
//! points leave the ends only; a sine keeps its end directions or not;
//! constrained, fixed, shared and own-tangent points stay unless Keep
//! Constrained Points is off; a corner stays where it is with its
//! directions; a closed spline stays closed; nothing to simplify says why;
//! the refusals.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, Nurbs, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::simplify_spline::{Simplified, SimplifyOptions, Unchanged};
use mitcad_model_base::notice::FeatureError;

/// What a person reads of a refusal.
fn shown(error: &str) -> String {
    FeatureError::from_text(error).message
}

fn options(tolerance: f64) -> SimplifyOptions {
    SimplifyOptions {
        tolerance,
        ..SimplifyOptions::default()
    }
}

/// A fit point spline through `places`: the spline and its points.
fn fitted(edit: &mut SketchEdit<'_>, places: &[P2], closed: bool) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed,
        tangents: Vec::new(),
    });
    (id, points)
}

/// A spline by control points.
fn by_control(
    edit: &mut SketchEdit<'_>,
    degree: u32,
    places: &[P2],
    weights: Vec<f64>,
    knots: Vec<f64>,
) -> (EntityUid, Vec<EntityUid>) {
    let control: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let id = edit.add_curve(EntityKind::Spline {
        degree,
        control: control.clone(),
        weights,
        knots,
    });
    (id, control)
}

/// The solved curve of a spline.
fn curve(edit: &SketchEdit<'_>, id: EntityUid) -> Nurbs {
    match edit.solved().unwrap().curves.get(&id).cloned() {
        Some(Curve2::Nurbs(n)) => n,
        other => panic!("not a spline: {other:?}"),
    }
}

/// The points the spline lists.
fn listed(edit: &SketchEdit<'_>, id: EntityUid) -> Vec<EntityUid> {
    match &edit.def.entity(id).unwrap().kind {
        EntityKind::FittedSpline { points, .. } => points.clone(),
        EntityKind::Spline { control, .. } => control.clone(),
        other => panic!("not a spline: {other:?}"),
    }
}

/// The largest distance of points along `a` from `b`, and back.
fn apart(a: &Nurbs, b: &Nurbs) -> f64 {
    let one_way = |x: &Nurbs, y: &Nurbs| {
        let (lo, hi) = x.domain();
        let y = Curve2::Nurbs(y.clone());
        (0..=400)
            .map(|i| {
                let t = lo + (hi - lo) * i as f64 / 400.0;
                y.closest(x.eval(t)[0]).1
            })
            .fold(0.0, f64::max)
    };
    one_way(a, b).max(one_way(b, a))
}

/// The angle between two directions, radians.
fn turn(a: P2, b: P2) -> f64 {
    (a[0] * b[1] - a[1] * b[0])
        .atan2(a[0] * b[0] + a[1] * b[1])
        .abs()
}

/// Inserts points on a spline at the parameters `at` of its solved curve.
fn insert_at(edit: &mut SketchEdit<'_>, id: EntityUid, at: &[f64]) {
    for t in at {
        let place = curve(edit, id).eval(*t)[0];
        edit.insert_spline_point(id, place).unwrap();
    }
}

fn simplify(edit: &mut SketchEdit<'_>, id: EntityUid, options: &SimplifyOptions) -> Simplified {
    edit.simplify_spline(id, options).unwrap()
}

#[test]
fn knots_inserted_exactly_go_again_exactly() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let places = [
        [0.0, 0.0],
        [10.0, 20.0],
        [30.0, 25.0],
        [45.0, 0.0],
        [60.0, 15.0],
    ];
    let (id, control) = by_control(&mut edit, 3, &places, Vec::new(), Vec::new());
    let original = curve(&edit, id);
    insert_at(&mut edit, id, &[0.2, 0.45, 0.7, 0.9]);
    assert_eq!(listed(&edit, id).len(), 9);
    let made = simplify(&mut edit, id, &SimplifyOptions::default());
    assert_eq!((made.before, made.after), (9, 5), "{made:?}");
    assert_eq!(made.removed.len(), 4);
    assert!(made.unchanged.is_none());
    assert!(made.deviation <= 1e-6, "{}", made.deviation);
    // The spline is the one before the insertions: its kind, its degree,
    // its first and last point; its shape within rounding.
    let after = curve(&edit, id);
    assert_eq!(after.degree, 3);
    assert!(apart(&after, &original) <= 1e-6);
    let now = listed(&edit, id);
    assert_eq!(now.first(), control.first());
    assert_eq!(now.last(), control.last());
    assert!(matches!(
        edit.def.entity(id).unwrap().kind,
        EntityKind::Spline { degree: 3, .. }
    ));
}

#[test]
fn a_rational_quadratic_stays_rational_of_degree_two() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // A quarter of a circle of radius 20 about the origin.
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let (id, _) = by_control(
        &mut edit,
        2,
        &[[20.0, 0.0], [20.0, 20.0], [0.0, 20.0]],
        vec![1.0, w, 1.0],
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    );
    insert_at(&mut edit, id, &[0.3, 0.6]);
    assert_eq!(listed(&edit, id).len(), 5);
    let made = simplify(&mut edit, id, &SimplifyOptions::default());
    assert_eq!((made.before, made.after), (5, 3), "{made:?}");
    let EntityKind::Spline {
        degree, weights, ..
    } = &edit.def.entity(id).unwrap().kind
    else {
        panic!("still a spline by control points");
    };
    assert_eq!(*degree, 2);
    assert_eq!(weights.len(), 3, "rational still");
    // Still on the circle.
    let after = curve(&edit, id);
    for i in 0..=50 {
        let p = after.eval(i as f64 / 50.0)[0];
        assert!((p[0].hypot(p[1]) - 20.0).abs() <= 1e-6, "{p:?}");
    }
}

#[test]
fn collinear_fit_points_leave_the_ends_only() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let places: Vec<P2> = (0..7).map(|i| [10.0 * i as f64, 5.0 * i as f64]).collect();
    let (id, points) = fitted(&mut edit, &places, false);
    let made = simplify(&mut edit, id, &SimplifyOptions::default());
    assert_eq!((made.before, made.after), (7, 2), "{made:?}");
    assert_eq!(listed(&edit, id), vec![points[0], points[6]]);
    assert!(made.deviation <= 1e-6, "{}", made.deviation);
    // The removed points are gone from the sketch.
    for p in &points[1..6] {
        assert!(edit.def.entity(*p).is_none());
    }
}

/// A sine through 41 fit points over one period, amplitude 10, 60 long.
fn sine() -> Vec<P2> {
    (0..=40)
        .map(|i| {
            let x = 1.5 * i as f64;
            [x, 10.0 * (x / 60.0 * std::f64::consts::TAU).sin()]
        })
        .collect()
}

#[test]
fn a_sine_keeps_its_end_directions_when_asked() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (id, _) = fitted(&mut edit, &sine(), false);
    let original = curve(&edit, id);
    let made = simplify(&mut edit, id, &options(0.01));
    assert!(made.after < made.before, "{made:?}");
    assert!(made.deviation <= 0.01, "{}", made.deviation);
    let after = curve(&edit, id);
    assert!(apart(&after, &original) <= 0.012);
    let (lo, hi) = original.domain();
    let (alo, ahi) = after.domain();
    assert!(turn(original.eval(lo)[1], after.eval(alo)[1]) <= 1e-9);
    assert!(turn(original.eval(hi)[1], after.eval(ahi)[1]) <= 1e-9);
    // The ends hold their directions as their own tangents.
    let EntityKind::FittedSpline {
        points, tangents, ..
    } = &edit.def.entity(id).unwrap().kind
    else {
        panic!("still a fit point spline");
    };
    let ends = [points[0], points[points.len() - 1]];
    assert_eq!(tangents.len(), 2);
    assert!(tangents.iter().all(|t| ends.contains(&t.point)));
}

#[test]
fn a_sine_without_end_directions_gets_no_own_tangents() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (id, _) = fitted(&mut edit, &sine(), false);
    let original = curve(&edit, id);
    let free = SimplifyOptions {
        keep_end_directions: false,
        ..options(0.01)
    };
    let made = simplify(&mut edit, id, &free);
    assert!(made.after < made.before, "{made:?}");
    assert!(made.deviation <= 0.01, "{}", made.deviation);
    assert!(apart(&curve(&edit, id), &original) <= 0.012);
    let EntityKind::FittedSpline { tangents, .. } = &edit.def.entity(id).unwrap().kind else {
        panic!("still a fit point spline");
    };
    assert!(tangents.is_empty());
}

/// The sine with p[4] fixed, p[8] at a driving distance from p[0], p[12]
/// with its own tangent and p[16] shared with a line.
struct Protected {
    id: EntityUid,
    points: Vec<EntityUid>,
    distance: ConstraintUid,
}

fn protected(edit: &mut SketchEdit<'_>) -> Protected {
    let (id, points) = fitted(edit, &sine(), false);
    edit.set_fixed(&[Ref::Point(points[4])], true).unwrap();
    let distance = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(points[0]),
                b: Ref::Point(points[8]),
            },
            None,
            false,
            None,
        )
        .unwrap();
    let solved = edit.solved().unwrap();
    let Curve2::Nurbs(n) = &solved.curves[&id] else {
        panic!("a spline");
    };
    // Its own tangent as the curve has it there.
    let at = solved.points[&points[12]];
    let (t, _) = Curve2::Nurbs(n.clone()).closest(at);
    let d = n.eval(t)[1];
    let length = d[0].hypot(d[1]);
    if let Some(EntityKind::FittedSpline { tangents, .. }) =
        edit.def.entity_mut(id).map(|e| &mut e.kind)
    {
        tangents.push(crate::spline_tangents::FitTangent {
            point: points[12],
            tangent: [d[0] / length, d[1] / length],
        });
    }
    let end = edit.add_point([48.0, -20.0]);
    edit.add_curve(EntityKind::Line {
        start: points[16],
        end,
        centerline: false,
    });
    Protected {
        id,
        points,
        distance,
    }
}

#[test]
fn constrained_fixed_shared_and_own_tangent_points_stay() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let p = protected(&mut edit);
    let made = simplify(&mut edit, p.id, &options(0.05));
    assert!(made.after < made.before, "{made:?}");
    let now = listed(&edit, p.id);
    for kept in [0, 4, 8, 12, 16, 40] {
        assert!(now.contains(&p.points[kept]), "p[{kept}] went: {made:?}");
    }
    assert!(made.removed_conditions.is_empty());
    assert!(edit.def.dimensions.iter().any(|d| d.id == p.distance));
}

#[test]
fn without_keep_constrained_points_their_conditions_go_with_them() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let p = protected(&mut edit);
    let loose = SimplifyOptions {
        keep_constrained: false,
        ..options(0.05)
    };
    let made = simplify(&mut edit, p.id, &loose);
    let now = listed(&edit, p.id);
    // Shared points and the ends stay whatever the option says.
    for kept in [0, 16, 40] {
        assert!(now.contains(&p.points[kept]), "p[{kept}] went: {made:?}");
    }
    assert!(!made.removed.is_empty());
    assert!(made.deviation <= 0.05);

    // On a straight spline a point with a dimension goes, and its dimension
    // with it, listed.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let places: Vec<P2> = (0..7).map(|i| [10.0 * i as f64, 5.0 * i as f64]).collect();
    let (id, points) = fitted(&mut edit, &places, false);
    let distance = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(points[0]),
                b: Ref::Point(points[3]),
            },
            None,
            false,
            None,
        )
        .unwrap();
    let loose = SimplifyOptions {
        keep_constrained: false,
        ..SimplifyOptions::default()
    };
    let made = simplify(&mut edit, id, &loose);
    assert!(made.removed.contains(&points[3]), "{made:?}");
    assert!(made.removed_conditions.contains(&distance), "{made:?}");
    assert!(edit.def.dimensions.iter().all(|d| d.id != distance));
}

#[test]
fn a_corner_stays_where_it_is_with_its_directions() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // A cubic with a corner at its middle knot (there three times): two
    // arcs of control points that meet at (40, 0) at an angle.
    let places = [
        [0.0, 0.0],
        [10.0, 12.0],
        [20.0, 15.0],
        [40.0, 0.0],
        [55.0, 18.0],
        [70.0, 16.0],
        [80.0, 0.0],
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0];
    let (id, control) = by_control(&mut edit, 3, &places, Vec::new(), knots);
    // Points inserted on both sides of the corner, exactly.
    insert_at(&mut edit, id, &[0.15, 0.3, 0.7, 0.85]);
    let before = curve(&edit, id);
    let made = simplify(&mut edit, id, &SimplifyOptions::default());
    assert!(made.changed(), "{made:?}");
    let after = curve(&edit, id);
    // The corner's point is still listed and where it was.
    let now = listed(&edit, id);
    assert!(now.contains(&control[3]), "{made:?}");
    let at = edit.at(control[3]).unwrap();
    assert!(dist(at, [40.0, 0.0]) <= 1e-9);
    // Its knot still three times, and the curve turns there as before.
    let (knots, mults) = after.distinct_knots();
    let i = knots
        .iter()
        .position(|k| *k == 0.5)
        .expect("the corner knot");
    assert_eq!(mults[i], 3);
    let c = now.iter().position(|p| *p == control[3]).unwrap();
    let b = before
        .control
        .iter()
        .position(|p| dist(*p, [40.0, 0.0]) <= 1e-9)
        .unwrap();
    let sub = |a: P2, b: P2| [a[0] - b[0], a[1] - b[1]];
    let (o, t) = (&before.control, &after.control);
    assert!(turn(sub(o[b], o[b - 1]), sub(t[c], t[c - 1])) <= 1e-8);
    assert!(turn(sub(o[b + 1], o[b]), sub(t[c + 1], t[c])) <= 1e-8);
}

#[test]
fn a_closed_spline_stays_closed() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Thirty-two points on a circle of radius 30.
    let places: Vec<P2> = (0..32)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 32.0;
            [30.0 * a.cos(), 30.0 * a.sin()]
        })
        .collect();
    let (id, _) = fitted(&mut edit, &places, true);
    let original = curve(&edit, id);
    let made = simplify(&mut edit, id, &options(0.1));
    assert!(made.after < made.before && made.after >= 3, "{made:?}");
    let EntityKind::FittedSpline { closed, .. } = &edit.def.entity(id).unwrap().kind else {
        panic!("still a fit point spline");
    };
    assert!(*closed);
    let after = curve(&edit, id);
    let (lo, hi) = after.domain();
    assert!(dist(after.eval(lo)[0], after.eval(hi)[0]) <= 1e-9);
    assert!(apart(&after, &original) <= 0.12);
}

#[test]
fn nothing_to_simplify_says_why() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Two fit points: the fewest.
    let (two, _) = fitted(&mut edit, &[[0.0, 0.0], [10.0, 5.0]], false);
    let made = simplify(&mut edit, two, &SimplifyOptions::default());
    assert_eq!(made.unchanged, Some(Unchanged::Fewest));
    assert!(!made.changed());
    // A sharp bend through three points: none within 0.01 mm.
    let (bend, points) = fitted(
        &mut edit,
        &[[0.0, 20.0], [20.0, 40.0], [40.0, 20.0], [60.0, 40.0]],
        false,
    );
    let before = edit.def.entity(bend).unwrap().kind.clone();
    let made = simplify(&mut edit, bend, &SimplifyOptions::default());
    assert_eq!(made.unchanged, Some(Unchanged::NoneWithin));
    assert_eq!(edit.def.entity(bend).unwrap().kind, before, "unchanged");
    // Every inner point fixed: all kept.
    edit.set_fixed(&[Ref::Point(points[1]), Ref::Point(points[2])], true)
        .unwrap();
    let made = simplify(&mut edit, bend, &options(100.0));
    assert_eq!(made.unchanged, Some(Unchanged::AllKept));
    for reason in [Unchanged::Fewest, Unchanged::AllKept, Unchanged::NoneWithin] {
        assert!(!reason.reason().is_empty());
    }
}

#[test]
fn what_it_does_not_take_is_refused_in_words() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let a = edit.add_point([0.0, 0.0]);
    let b = edit.add_point([10.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let error = edit
        .simplify_spline(line, &SimplifyOptions::default())
        .unwrap_err();
    assert_eq!(shown(&error), "Simplify Spline takes a spline");
    let (id, _) = fitted(&mut edit, &sine(), false);
    for tolerance in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let error = edit.simplify_spline(id, &options(tolerance)).unwrap_err();
        assert_eq!(
            shown(&error),
            "the tolerance must be a number greater than 0",
            "{tolerance}"
        );
    }
    edit.set_fixed(&[Ref::Curve(id)], true).unwrap();
    let error = edit
        .simplify_spline(id, &SimplifyOptions::default())
        .unwrap_err();
    assert!(shown(&error).contains("fixed"), "{error}");
    edit.set_fixed(&[Ref::Curve(id)], false).unwrap();
    // Projected geometry keeps its source's shape.
    edit.def.entity_mut(id).unwrap().reference = true;
    let error = edit
        .simplify_spline(id, &SimplifyOptions::default())
        .unwrap_err();
    assert!(error.contains("projected"), "{error}");
}
