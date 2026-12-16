// SPDX-License-Identifier: MIT
//! Mirror, Rectangular Pattern and Circular Pattern of a 3D sketch
//! (mitcad#4707), without the document: copies of points, lines, arcs,
//! circles and splines at different heights where the transforms put them,
//! a reflected arc's sense, shared points kept in each copy, copies that
//! follow their originals and the pattern's values, no new degrees of
//! freedom, new and fewer instances, deletions, the file form read back and
//! the refusals in words.

use crate::Ref;
use crate::def::SketchPlane;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::spatial::*;
use crate::spatial_edit::*;
use crate::spatial_pattern::*;
use crate::values::ValueInput;

use SpatialPointInput::{At, Existing};
use mitcad_solver::SpatialMap;

const TOL: f64 = 1e-6;

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

fn solve(def: &SpatialSketchDef, params: &Parameters) -> SpatialSolved {
    let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
    def.build_with(&mut value, &SpatialInputs::default())
        .and_then(|mut model| model.solve())
        .unwrap_or_else(|e| panic!("{e}"))
}

fn edit<'a>(def: SpatialSketchDef, params: &'a mut Parameters) -> SpatialEdit<'a> {
    SpatialEdit::new(def, params, FeatureUid(1), "3DSketch1")
}

/// Solves `def` and keeps where the solve put everything.
fn settle(def: &mut SpatialSketchDef, params: &Parameters) -> SpatialSolved {
    let solved = solve(def, params);
    def.store_solved(&solved);
    solved
}

fn number(v: f64) -> Option<ValueInput> {
    Some(ValueInput::Number(v))
}

/// A sketch with a line rising from the sketch plane, an arc joined to its
/// end in a tilted plane, a circle off the plane and a fit-point spline
/// through points at three heights from the arc's end.
struct Shapes {
    line: EntityUid,
    arc: EntityUid,
    circle: EntityUid,
    spline: EntityUid,
    joint: EntityUid,
}

fn shapes(e: &mut SpatialEdit<'_>) -> Shapes {
    let line = e
        .add_line(At([10.0, 2.0, 0.0]), At([20.0, 4.0, 6.0]), false)
        .unwrap();
    let [_, joint] = e.def.line(line).unwrap();
    let arc = e
        .add_arc(&ArcRequest::new(
            Existing(joint),
            At([26.0, 10.0, 9.0]),
            ArcPlacement::Centre {
                center: At([26.0, 4.0, 6.0]),
                normal: [0.3, 0.5, 1.0],
            },
        ))
        .unwrap();
    let circle = e
        .add_circle(At([15.0, -10.0, 12.0]), 4.0, [0.2, 0.0, 1.0], None, false)
        .unwrap();
    let spline = e
        .add_spline(&SplineRequest::fit(vec![
            Existing(arc.end),
            At([32.0, 14.0, 3.0]),
            At([38.0, 10.0, 15.0]),
        ]))
        .unwrap();
    Shapes {
        line,
        arc: arc.arc,
        circle,
        spline: spline.spline,
        joint,
    }
}

fn copy(def: &SpatialSketchDef, pattern: usize, index: [u32; 3], original: Ref) -> EntityUid {
    def.patterns[pattern]
        .copy_of(index, original)
        .unwrap_or_else(|| panic!("no copy of {original} in {index:?}"))
        .uid()
}

/// Every copied point of instance `index` where `map` takes its original.
fn assert_images(
    def: &SpatialSketchDef,
    solved: &SpatialSolved,
    pattern: usize,
    index: [u32; 3],
    map: &SpatialMap,
) {
    let (points, _) = def.patterns[pattern].patterned(def);
    assert!(!points.is_empty());
    for p in points {
        let q = copy(def, pattern, index, Ref::Point(p));
        let want = map.apply(solved.points[&p]);
        assert!(
            near(solved.points[&q], want),
            "p{} of {index:?} at {:?}, wanted {want:?}",
            q.0,
            solved.points[&q]
        );
    }
}

fn round_normal(solved: &SpatialSolved, curve: EntityUid) -> [f64; 3] {
    match &solved.curves[&curve] {
        SolvedCurve::Round { normal, .. } => *normal,
        other => panic!("{other:?}"),
    }
}

fn round_radius(solved: &SpatialSolved, curve: EntityUid) -> f64 {
    match &solved.curves[&curve] {
        SolvedCurve::Round { radius, .. } => *radius,
        other => panic!("{other:?}"),
    }
}

fn mirror_across_yz() -> SpatialPatternKind<ValueInput> {
    SpatialPatternKind::Mirror {
        plane: SpatialPatternRef::Frame(SpatialAxis::X),
    }
}

#[test]
fn a_mirror_copies_points_lines_arcs_circles_and_splines_across_a_plane() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let s = shapes(&mut e);
    let free = e.add_point([5.0, 5.0, 5.0]).unwrap();
    let originals = [
        Ref::Curve(s.line),
        Ref::Curve(s.arc),
        Ref::Curve(s.circle),
        Ref::Curve(s.spline),
        Ref::Point(free),
    ];
    let before = solve(&e.def.clone(), e.params()).status.dof;
    let id = e.add_pattern(&mirror_across_yz(), &originals).unwrap();
    let (mut def, report, _) = e.finish().unwrap();
    assert_eq!(report.constraints, vec![id]);
    let solved = settle(&mut def, &params);
    // The copies add no freedom: each is its original's image.
    assert_eq!(solved.status.dof, before);
    let map = SpatialMap::mirror([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
    assert_images(&def, &solved, 0, [1, 0, 0], &map);
    // The line's end, the arc's start: one point in the copy too.
    let line_copy = copy(&def, 0, [1, 0, 0], Ref::Curve(s.line));
    let arc_copy = copy(&def, 0, [1, 0, 0], Ref::Curve(s.arc));
    let joint_copy = copy(&def, 0, [1, 0, 0], Ref::Point(s.joint));
    assert_eq!(def.line(line_copy).unwrap()[1], joint_copy);
    // A reflection turns the arc's sense: the copy runs from the image of
    // the end to the image of the start, about the image of the normal.
    let SpatialCurveKind::Arc { start, end, .. } = def.curve(s.arc).unwrap().kind else {
        panic!()
    };
    let SpatialCurveKind::Arc {
        start: copy_start,
        end: copy_end,
        ..
    } = def.curve(arc_copy).unwrap().kind
    else {
        panic!()
    };
    assert_eq!(copy_start, copy(&def, 0, [1, 0, 0], Ref::Point(end)));
    assert_eq!(copy_end, copy(&def, 0, [1, 0, 0], Ref::Point(start)));
    assert!(near(
        round_normal(&solved, arc_copy),
        map.turn(round_normal(&solved, s.arc))
    ));
    // The circle: its radius and the image of its normal.
    let circle_copy = copy(&def, 0, [1, 0, 0], Ref::Curve(s.circle));
    assert!((round_radius(&solved, circle_copy) - 4.0).abs() <= TOL);
    let (n, m) = (
        map.turn(round_normal(&solved, s.circle)),
        round_normal(&solved, circle_copy),
    );
    assert!(near(n, m) || near(n, m.map(|v| -v)), "{n:?} {m:?}");
    // The spline's copy has the images of its points and end tangents.
    let spline_copy = copy(&def, 0, [1, 0, 0], Ref::Curve(s.spline));
    let (SolvedCurve::Spline(a), SolvedCurve::Spline(b)) =
        (&solved.curves[&s.spline], &solved.curves[&spline_copy])
    else {
        panic!()
    };
    for end in 0..2 {
        let (ta, tb) = (
            spline_end_tangent(a, end).unwrap(),
            spline_end_tangent(b, end).unwrap(),
        );
        assert!(near(tb, map.turn(ta)), "{end}: {ta:?} {tb:?}");
    }
}

#[test]
fn copies_follow_their_originals() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let s = shapes(&mut e);
    e.add_pattern(
        &mirror_across_yz(),
        &[Ref::Curve(s.line), Ref::Curve(s.arc), Ref::Curve(s.spline)],
    )
    .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    let before = settle(&mut def, &params);
    // The original's joint moves (as a drag or an edit leaves it). The
    // joint is also the arc's start, so the solve keeps the new place only
    // as far as the arc allows: where it ends is the solve's, and its copy
    // is wherever the mirror takes that.
    let mut e = edit(def, &mut params);
    e.move_point(s.joint, [18.0, 1.0, 9.0]).unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    let solved = settle(&mut def, &params);
    let moved = solved.points[&s.joint];
    assert!(
        !near(moved, before.points[&s.joint]),
        "the joint stayed at {moved:?}"
    );
    let map = SpatialMap::mirror([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
    assert_images(&def, &solved, 0, [1, 0, 0], &map);
    let joint_copy = copy(&def, 0, [1, 0, 0], Ref::Point(s.joint));
    let mirrored = [-moved[0], moved[1], moved[2]];
    assert!(
        near(solved.points[&joint_copy], mirrored),
        "the joint's copy at {:?}, wanted {mirrored:?}",
        solved.points[&joint_copy]
    );
}

#[test]
fn a_rectangular_pattern_follows_its_values_and_counts() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let line = e
        .add_line(At([0.0, 0.0, 0.0]), At([4.0, 3.0, 2.0]), false)
        .unwrap();
    let kind = SpatialPatternKind::Rectangular {
        directions: vec![
            SpatialPatternDirection {
                along: SpatialPatternRef::Frame(SpatialAxis::X),
                count: 3,
                distance: ValueInput::Number(10.0),
                extent: false,
                symmetric: false,
            },
            // Layers along Z, 30 mm from the first to the last.
            SpatialPatternDirection {
                along: SpatialPatternRef::Frame(SpatialAxis::Z),
                count: 4,
                distance: ValueInput::Number(30.0),
                extent: true,
                symmetric: false,
            },
        ],
    };
    let id = e.add_pattern(&kind, &[Ref::Curve(line)]).unwrap();
    let (mut def, report, _) = e.finish().unwrap();
    assert_eq!(report.parameters.len(), 2, "{report:?}");
    assert_eq!(def.patterns[0].copies.len(), 11);
    let solved = settle(&mut def, &params);
    for index in def.patterns[0].instances() {
        let t = [10.0 * f64::from(index[0]), 0.0, 10.0 * f64::from(index[1])];
        assert_images(&def, &solved, 0, index, &SpatialMap::translation(t));
    }
    // A new spacing and one column less: the copies that stay keep their
    // ids, the last column's go.
    let kept = copy(&def, 0, [1, 1, 0], Ref::Curve(line));
    let gone = copy(&def, 0, [2, 1, 0], Ref::Curve(line));
    let mut e = edit(def, &mut params);
    let change = SpatialPatternKind::Rectangular {
        directions: vec![
            SpatialPatternDirection {
                along: SpatialPatternRef::Frame(SpatialAxis::X),
                count: 2,
                distance: number(-7.5),
                extent: false,
                symmetric: false,
            },
            SpatialPatternDirection {
                along: SpatialPatternRef::Frame(SpatialAxis::Z),
                count: 4,
                distance: None,
                extent: true,
                symmetric: false,
            },
        ],
    };
    e.edit_pattern(id, &change).unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    assert_eq!(copy(&def, 0, [1, 1, 0], Ref::Curve(line)), kept);
    assert!(def.curve(gone).is_none());
    assert_eq!(def.patterns[0].copies.len(), 7);
    let solved = settle(&mut def, &params);
    assert_images(
        &def,
        &solved,
        0,
        [1, 3, 0],
        &SpatialMap::translation([-7.5, 0.0, 30.0]),
    );
}

#[test]
fn a_circular_pattern_turns_about_an_axis_and_a_second_one() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let arc = e
        .add_arc(&ArcRequest::new(
            At([20.0, 0.0, 5.0]),
            At([20.0, 6.0, 11.0]),
            ArcPlacement::Centre {
                center: At([20.0, 0.0, 11.0]),
                normal: [1.0, 0.0, 0.0],
            },
        ))
        .unwrap();
    let kind = SpatialPatternKind::Circular {
        axes: vec![
            SpatialPatternAxis {
                axis: SpatialPatternRef::Frame(SpatialAxis::Z),
                count: 4,
                angle: ValueInput::Number(std::f64::consts::TAU),
                symmetric: false,
            },
            SpatialPatternAxis {
                axis: SpatialPatternRef::Frame(SpatialAxis::X),
                count: 3,
                angle: ValueInput::Number(std::f64::consts::FRAC_PI_2),
                symmetric: true,
            },
        ],
    };
    let before = solve(&e.def.clone(), e.params()).status.dof;
    e.add_pattern(&kind, &[Ref::Curve(arc.arc)]).unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    // The originals are the middle of the symmetric second axis.
    assert_eq!(def.patterns[0].original_index(), [0, 1, 0]);
    assert_eq!(def.patterns[0].copies.len(), 11);
    let solved = settle(&mut def, &params);
    assert_eq!(solved.status.dof, before);
    let quarter = std::f64::consts::FRAC_PI_2;
    let first = SpatialMap::rotation([0.0; 3], [0.0, 0.0, 1.0], quarter).unwrap();
    let second = SpatialMap::rotation([0.0; 3], [1.0, 0.0, 0.0], -quarter / 2.0).unwrap();
    assert_images(&def, &solved, 0, [1, 0, 0], &second.after(&first));
    // A turn keeps the arc's sense: its normal turns with it.
    let copied = copy(&def, 0, [1, 1, 0], Ref::Curve(arc.arc));
    assert!(near(
        round_normal(&solved, copied),
        first.turn(round_normal(&solved, arc.arc))
    ));
}

#[test]
fn deleting_an_original_takes_its_copies_and_a_copy_leaves_its_instance() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let a = e
        .add_line(At([1.0, 0.0, 0.0]), At([3.0, 1.0, 4.0]), false)
        .unwrap();
    let b = e
        .add_line(At([1.0, 5.0, 0.0]), At([3.0, 6.0, 4.0]), false)
        .unwrap();
    let kind = SpatialPatternKind::Rectangular {
        directions: vec![SpatialPatternDirection {
            along: SpatialPatternRef::Frame(SpatialAxis::Y),
            count: 3,
            distance: ValueInput::Number(20.0),
            extent: false,
            symmetric: false,
        }],
    };
    let id = e
        .add_pattern(&kind, &[Ref::Curve(a), Ref::Curve(b)])
        .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    settle(&mut def, &params);
    let a1 = copy(&def, 0, [1, 0, 0], Ref::Curve(a));
    let b2 = copy(&def, 0, [2, 0, 0], Ref::Curve(b));
    let mut e = edit(def, &mut params);
    e.delete_curve(a).unwrap();
    e.delete_curve(b2).unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    assert!(def.curve(a1).is_none(), "an original's copies go with it");
    assert_eq!(def.patterns[0].originals, vec![Ref::Curve(b)]);
    assert!(def.patterns[0].copy_of([2, 0, 0], Ref::Curve(b)).is_none());
    settle(&mut def, &params);
    // The pattern removed: its copies stay, unbound.
    let b1 = copy(&def, 0, [1, 0, 0], Ref::Curve(b));
    let mut e = edit(def, &mut params);
    e.remove_relation(id).unwrap();
    let (def, _, _) = e.finish().unwrap();
    assert!(def.patterns.is_empty());
    assert!(def.curve(b1).is_some());
}

#[test]
fn a_pattern_reads_back_from_its_file_form() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::new(SketchPlane::Xz), &mut params);
    let s = shapes(&mut e);
    e.add_pattern(&mirror_across_yz(), &[Ref::Curve(s.arc)])
        .unwrap();
    let kind = SpatialPatternKind::Circular {
        axes: vec![SpatialPatternAxis {
            axis: SpatialPatternRef::Reference(serde_json::json!("z")),
            count: 3,
            angle: ValueInput::Name("120 deg".to_owned()),
            symmetric: false,
        }],
    };
    e.add_pattern(&kind, &[Ref::Curve(s.line)]).unwrap();
    let (def, _, _) = e.finish().unwrap();
    let written: SpatialSketchDef<String> = def
        .map_params(&mut |_: &str, id: &crate::parameters::ParamId| Ok::<_, ()>(params.name(*id)))
        .unwrap();
    let json = serde_json::to_value(&written).unwrap();
    assert_eq!(json["patterns"][0]["type"], "mirror", "{json}");
    assert_eq!(
        json["patterns"][1]["axes"][0]["axis"]["reference"], "z",
        "{json}"
    );
    let read: SpatialSketchDef<String> = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(read, written, "{json}");
    // A reference the model finds is not there without the model: said.
    let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
    let failure = def
        .build_with(&mut value, &SpatialInputs::default())
        .expect_err("the axis is the model's to find");
    assert_eq!(failure.kind, SpatialFailureKind::Reference);
}

#[test]
fn refusals_say_what_is_wrong() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let line = e
        .add_line(At([0.0, 0.0, 0.0]), At([4.0, 3.0, 2.0]), false)
        .unwrap();
    let even = SpatialPatternKind::Rectangular {
        directions: vec![SpatialPatternDirection {
            along: SpatialPatternRef::Frame(SpatialAxis::X),
            count: 4,
            distance: ValueInput::Number(10.0),
            extent: false,
            symmetric: true,
        }],
    };
    e.add_pattern(&even, &[Ref::Curve(line)]).unwrap();
    let error = e.finish().unwrap_err();
    assert!(error.contains("odd quantity"), "{error}");

    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let ellipse = e
        .add_ellipse(
            At([0.0; 3]),
            At([10.0, 0.0, 0.0]),
            4.0,
            SpatialAxis::Z,
            false,
        )
        .unwrap();
    let error = e
        .add_pattern(&mirror_across_yz(), &[Ref::Curve(ellipse)])
        .unwrap_err();
    assert!(
        error.contains("points, lines, arcs, circles and splines"),
        "{error}"
    );
    // What is copied, not the curve's kind as a value (mitcad#5051).
    assert!(
        error.contains("is not a line, an arc, a circle or a spline"),
        "{error}"
    );
    assert!(!error.contains("ellipse"), "{error}");
    let error = e.add_pattern(&mirror_across_yz(), &[]).unwrap_err();
    assert!(error.contains("pick points or curves"), "{error}");
}

/// The refusals of a curve the patterns do not copy and of a pattern
/// edited to another kind name no kind as a value (mitcad#5051): what is
/// copied, or one whole message for each kind.
#[test]
fn kind_refusals_name_no_kind_as_a_value() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let line = e
        .add_line(At([0.0, 0.0, 0.0]), At([4.0, 3.0, 2.0]), false)
        .unwrap();
    let ellipse = e
        .add_ellipse(
            At([0.0, 40.0, 0.0]),
            At([10.0, 40.0, 0.0]),
            4.0,
            SpatialAxis::Z,
            false,
        )
        .unwrap();
    let id = e
        .add_pattern(&mirror_across_yz(), &[Ref::Curve(line)])
        .unwrap();
    // A mirror stays a mirror: said for its own kind.
    let rows = SpatialPatternKind::Rectangular {
        directions: vec![SpatialPatternDirection {
            along: SpatialPatternRef::Frame(SpatialAxis::X),
            count: 2,
            distance: number(10.0),
            extent: false,
            symmetric: false,
        }],
    };
    let error = e.edit_pattern(id, &rows).unwrap_err();
    assert!(error.contains("a mirror stays a mirror"), "{error}");
    assert!(error.contains("is a mirror; it stays a mirror"), "{error}");
    let (mut def, _, _) = e.finish().unwrap();
    // A stored pattern whose originals name the ellipse: its check says
    // what Mirror copies.
    def.patterns[0].originals.push(Ref::Curve(ellipse));
    let error = def.patterns[0].check(&def).unwrap_err();
    assert!(
        error.contains("is not a line, an arc, a circle or a spline"),
        "{error}"
    );
    assert!(!error.contains("ellipse"), "{error}");
}
