// SPDX-License-Identifier: MIT
//! Trim, Extend, Break and Offset of 3D sketch curves (mitcad#6979) without
//! the document: ids kept, ends held on what cut them, relations of a piece
//! that goes gone and the others kept, and the refusals in words.

use std::collections::BTreeMap;

use mitcad_vec3::distance;

use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::profile::SketchFrame;
use crate::spatial::*;
use crate::spatial_edit::*;
use crate::values::ValueInput;

use SpatialPointInput::{At, Existing};

type V3 = [f64; 3];

const TOL: f64 = 1e-5;

fn edit(def: SpatialSketchDef, params: &mut Parameters) -> SpatialEdit<'_> {
    SpatialEdit::new(def, params, FeatureUid(1), "3DSketch1")
}

/// The sketch solved, as the document would have it shown.
fn output(def: &SpatialSketchDef, params: &Parameters) -> SpatialSketchOutput {
    let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
    let solved = def
        .build_with(&mut value, &SpatialInputs::default())
        .and_then(|mut model| model.solve())
        .unwrap_or_else(|e| panic!("{e}"));
    SpatialSketchOutput {
        frame: Some(SketchFrame::XY),
        curves: def.curves.iter().map(|c| (c.id, c.clone())).collect(),
        targets: BTreeMap::new(),
        references: BTreeMap::new(),
        surfaces: BTreeMap::new(),
        patterns: BTreeMap::new(),
        solved: Some(solved),
        failure: None,
    }
}

/// Makes `change` to `def` as shown, and solves the result: it must solve
/// and have no more redundant relations than before.
fn change<T>(
    def: &mut SpatialSketchDef,
    params: &mut Parameters,
    change: impl FnOnce(&mut SpatialEdit<'_>, &mut ShownSketch) -> Result<T, String>,
) -> Result<(T, SpatialEditReport), String> {
    let before = output(def, params);
    let mut shown = ShownSketch::of(Some(&before))?;
    let mut e = edit(def.clone(), params);
    e.start_from(Some(&before));
    let made = change(&mut e, &mut shown)?;
    let (mut after, report, _) = e.finish()?;
    let solved = output(&after, params).solved.unwrap();
    let redundant = |s: &SpatialSolved| s.status.redundant.len();
    assert!(
        redundant(&solved) <= redundant(before.solved.as_ref().unwrap()),
        "{:?}",
        solved.status.redundant
    );
    after.store_solved(&solved);
    *def = after;
    Ok((made, report))
}

fn sketch(
    params: &mut Parameters,
    draw: impl FnOnce(&mut SpatialEdit<'_>) -> Vec<EntityUid>,
) -> (SpatialSketchDef, Vec<EntityUid>) {
    let mut e = edit(SpatialSketchDef::default(), params);
    let ids = draw(&mut e);
    let (def, _, _) = e.finish().unwrap();
    (def, ids)
}

fn ends(def: &SpatialSketchDef, curve: EntityUid) -> [V3; 2] {
    def.curve(curve)
        .unwrap()
        .ends()
        .unwrap()
        .map(|p| def.position(p).unwrap())
}

fn near(a: V3, b: V3) -> bool {
    distance(a, b) <= TOL
}

fn pick(curve: EntityUid, at: V3) -> [TrimPick; 1] {
    [TrimPick { curve, at }]
}

/// A line along X at height 7 with two crossing it at 10 and 30.
fn crossed(e: &mut SpatialEdit<'_>) -> Vec<EntityUid> {
    let long = e
        .add_line(At([0.0, 0.0, 7.0]), At([40.0, 0.0, 7.0]), false)
        .unwrap();
    let one = e
        .add_line(At([10.0, -5.0, 2.0]), At([10.0, 5.0, 12.0]), false)
        .unwrap();
    let two = e
        .add_line(At([30.0, -5.0, 7.0]), At([30.0, 5.0, 7.0]), false)
        .unwrap();
    vec![long, one, two]
}

#[test]
fn a_line_is_trimmed_at_its_end_and_in_its_middle() {
    let mut params = Parameters::default();
    let (start, ids) = sketch(&mut params, crossed);
    let long = ids[0];

    let mut def = start.clone();
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.trim(s, &pick(long, [35.0, 0.0, 7.0]))
    })
    .unwrap();
    assert_eq!(made[0].pieces, [long]);
    let [a, b] = ends(&def, long);
    assert!(
        near(a, [0.0, 0.0, 7.0]) && near(b, [30.0, 0.0, 7.0]),
        "{b:?}"
    );
    // The new end lies on the line that cut it: one more relation.
    assert_eq!(def.constraints.len(), 1, "{:?}", def.constraints);
    // The old end went with its piece.
    assert_eq!(def.points.len(), start.points.len());

    let mut def = start;
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.trim(s, &pick(long, [20.0, 0.0, 7.0]))
    })
    .unwrap();
    assert_eq!(made[0].pieces.len(), 2);
    assert_eq!(made[0].pieces[0], long);
    let (first, second) = (ends(&def, long), ends(&def, made[0].pieces[1]));
    assert!(near(first[0], [0.0, 0.0, 7.0]) && near(first[1], [10.0, 0.0, 7.0]));
    assert!(near(second[0], [30.0, 0.0, 7.0]) && near(second[1], [40.0, 0.0, 7.0]));
}

#[test]
fn several_pieces_go_in_one_edit_and_an_uncut_curve_is_deleted() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, crossed);
    let long = ids[0];
    change(&mut def, &mut params, |e, s| {
        e.trim(
            s,
            &[
                TrimPick {
                    curve: long,
                    at: [5.0, 0.0, 7.0],
                },
                // Beside the curve, as a pointer may give it.
                TrimPick {
                    curve: long,
                    at: [38.0, 0.4, 7.3],
                },
            ],
        )
    })
    .unwrap();
    let [a, b] = ends(&def, long);
    assert!(
        near(a, [10.0, 0.0, 7.0]) && near(b, [30.0, 0.0, 7.0]),
        "{a:?} {b:?}"
    );

    // Alone in the sketch nothing cuts it.
    let (mut def, ids) = sketch(&mut params, |e| {
        vec![
            e.add_line(At([0.0, 0.0, 0.0]), At([9.0, 0.0, 4.0]), false)
                .unwrap(),
        ]
    });
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.trim(s, &pick(ids[0], [3.0, 0.0, 1.0]))
    })
    .unwrap();
    assert!(made[0].pieces.is_empty() && def.curves.is_empty() && def.points.is_empty());
}

/// A spline through four points off any plane, and a line through it.
fn spline_and_line(e: &mut SpatialEdit<'_>) -> Vec<EntityUid> {
    let spline = e
        .add_spline(&SplineRequest::fit(vec![
            At([0.0, 0.0, 0.0]),
            At([15.0, 12.0, 4.0]),
            At([30.0, -6.0, 12.0]),
            At([45.0, 5.0, 20.0]),
        ]))
        .unwrap()
        .spline;
    // Through its third fit point.
    let line = e
        .add_line(At([30.0, -6.0, 2.0]), At([30.0, -6.0, 22.0]), false)
        .unwrap();
    vec![spline, line]
}

#[test]
fn a_spline_trimmed_where_a_line_crosses_it_keeps_its_id_and_its_shape() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, spline_and_line);
    let before = output(&def, &params);
    let whole = crate::space_curve::SpaceCurve::of(&before.local_curve(ids[0]).unwrap()).unwrap();
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.trim(s, &pick(ids[0], [44.0, 5.0, 19.0]))
    })
    .unwrap();
    assert_eq!(made[0].pieces, [ids[0]]);
    let after = output(&def, &params);
    let part = crate::space_curve::SpaceCurve::of(&after.local_curve(ids[0]).unwrap()).unwrap();
    let [a, b] = ends(&def, ids[0]);
    assert!(
        near(a, [0.0, 0.0, 0.0]) && near(b, [30.0, -6.0, 12.0]),
        "{b:?}"
    );
    for t in part.params() {
        assert!(whole.closest(part.point(t)).1 <= 1e-4);
    }
}

#[test]
fn a_circle_trimmed_between_two_lines_becomes_an_arc_with_its_id() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, |e| {
        let circle = e
            .add_circle(At([0.0, 0.0, 3.0]), 10.0, [0.0, 0.0, 1.0], None, false)
            .unwrap();
        let one = e
            .add_line(At([5.0, 0.0, 3.0]), At([20.0, 0.0, 3.0]), false)
            .unwrap();
        let two = e
            .add_line(At([0.0, 5.0, 3.0]), At([0.0, 20.0, 3.0]), false)
            .unwrap();
        vec![circle, one, two]
    });
    change(&mut def, &mut params, |e, s| {
        e.trim(s, &pick(ids[0], [7.1, 7.1, 3.0]))
    })
    .unwrap();
    assert!(matches!(
        def.curve(ids[0]).unwrap().kind,
        SpatialCurveKind::Arc { .. }
    ));
    // Counter-clockwise from the cut after the piece to the one before it.
    let [a, b] = ends(&def, ids[0]);
    assert!(
        near(a, [0.0, 10.0, 3.0]) && near(b, [10.0, 0.0, 3.0]),
        "{a:?} {b:?}"
    );
}

#[test]
fn what_measured_the_whole_line_goes_and_a_point_on_the_kept_piece_stays() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, |e| {
        let mut ids = crossed(e);
        e.add_dimension(
            SpatialDimensionKind::Length { line: ids[0] },
            Some(&ValueInput::Number(40.0)),
            false,
        )
        .unwrap();
        let on = e.add_point([5.0, 0.0, 7.0]).unwrap();
        e.point_on(on, ids[0]).unwrap();
        let gone = e.add_point([35.0, 0.0, 7.0]).unwrap();
        e.point_on(gone, ids[0]).unwrap();
        ids.extend([on, gone]);
        ids
    });
    let (_, report) = change(&mut def, &mut params, |e, s| {
        // From the crossing at 30 on past the point at 35: up to it.
        e.trim(s, &pick(ids[0], [38.0, 0.0, 7.0]))
    })
    .unwrap();
    assert!(near(ends(&def, ids[0])[1], [35.0, 0.0, 7.0]));
    assert!(def.dimensions.is_empty(), "{:?}", def.dimensions);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("measured the whole")),
        "{:?}",
        report.notes
    );
    assert!(def.constraints.iter().any(|c| c.kind
        == SpatialConstraintKind::PointOn {
            point: ids[3],
            curve: ids[0]
        }));
    // The point that ends the line now is not on it by a relation too.
    assert!(!def.constraints.iter().any(|c| c.kind.points() == [ids[4]]));
}

#[test]
fn an_arc_and_a_spline_break_into_pieces_on_themselves() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, |e| {
        let mut ids = spline_and_line(e);
        ids.push(
            e.add_arc(&ArcRequest::new(
                At([100.0, 0.0, 0.0]),
                At([90.0, 10.0, 0.0]),
                ArcPlacement::Centre {
                    center: At([90.0, 0.0, 0.0]),
                    normal: [0.0, 0.0, 1.0],
                },
            ))
            .unwrap()
            .arc,
        );
        ids
    });
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.break_curve(s, ids[0], SpatialBreakAt::Crossings([15.0, 12.0, 4.0]))
    })
    .unwrap();
    assert_eq!(made.pieces.len(), 2);
    assert!(near(ends(&def, made.pieces[1])[1], [45.0, 5.0, 20.0]));
    let half = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.break_curve(s, ids[2], SpatialBreakAt::At([90.0 + half, half, 0.0]))
    })
    .unwrap();
    assert_eq!(made.pieces.len(), 2);
    let [a, b] = ends(&def, ids[2]);
    assert!(
        near(a, [100.0, 0.0, 0.0]) && near(b, [90.0 + half, half, 0.0]),
        "{b:?}"
    );
}

#[test]
fn a_line_an_arc_and_a_spline_extend() {
    let mut params = Parameters::default();
    // A line to the next line, which holds its end.
    let (mut def, ids) = sketch(&mut params, |e| {
        let short = e
            .add_line(At([0.0, 0.0, 4.0]), At([10.0, 0.0, 4.0]), false)
            .unwrap();
        let wall = e
            .add_line(At([25.0, -5.0, 0.0]), At([25.0, 5.0, 8.0]), false)
            .unwrap();
        vec![short, wall]
    });
    let (made, _) = change(&mut def, &mut params, |e, s| {
        e.extend(s, ids[0], [9.0, 0.0, 4.0], None)
    })
    .unwrap();
    assert_eq!(made.reached, Some(ids[1]));
    assert!(near(ends(&def, ids[0])[1], [25.0, 0.0, 4.0]));
    assert_eq!(def.constraints.len(), 1);

    // To a plane of the frame, from the start.
    let plane = SpatialExtendTo::Plane(SpatialPlaneRef::Frame(SpatialAxis::X));
    let (mut def, ids) = sketch(&mut params, |e| {
        vec![
            e.add_line(At([5.0, 1.0, 2.0]), At([10.0, 2.0, 4.0]), false)
                .unwrap(),
        ]
    });
    let (made, _) = change(&mut def, &mut params, |e, s| {
        let place = extension(&e.def, s, ids[0], [5.0, 1.0, 2.0])?
            .first_on(&SpatialPlaneRef::frame_surface(SpatialAxis::X))
            .ok_or("missed")?;
        e.extend(s, ids[0], [5.0, 1.0, 2.0], Some((&plane, place)))
    })
    .unwrap();
    assert!(near(ends(&def, ids[0])[0], [0.0, 0.0, 0.0]));
    assert_eq!(
        def.constraints[0].kind,
        SpatialConstraintKind::OnPlane {
            points: vec![made.end.unwrap()],
            plane: SpatialPlaneRef::Frame(SpatialAxis::X)
        }
    );

    // An arc along its circle, and a spline along its end.
    let (mut def, ids) = sketch(&mut params, |e| {
        let arc = e
            .add_arc(&ArcRequest::new(
                At([10.0, 0.0, 0.0]),
                At([0.0, 10.0, 0.0]),
                ArcPlacement::Centre {
                    center: At([0.0, 0.0, 0.0]),
                    normal: [0.0, 0.0, 1.0],
                },
            ))
            .unwrap()
            .arc;
        let stop = e
            .add_line(At([-5.0, 0.0, 0.0]), At([-20.0, 0.0, 0.0]), false)
            .unwrap();
        let spline = e
            .add_spline(&SplineRequest::control(
                vec![
                    At([0.0, 50.0, 0.0]),
                    At([5.0, 60.0, 0.0]),
                    At([10.0, 50.0, 5.0]),
                    At([20.0, 50.0, 5.0]),
                ],
                3,
            ))
            .unwrap()
            .spline;
        let far = e
            .add_line(At([33.0, 40.0, 5.0]), At([33.0, 60.0, 5.0]), false)
            .unwrap();
        vec![arc, stop, spline, far]
    });
    change(&mut def, &mut params, |e, s| {
        e.extend(s, ids[0], [0.0, 10.0, 0.0], None)?;
        e.extend(s, ids[2], [20.0, 50.0, 5.0], None)
    })
    .unwrap();
    assert!(near(ends(&def, ids[0])[1], [-10.0, 0.0, 0.0]));
    assert!(near(ends(&def, ids[2])[1], [33.0, 50.0, 5.0]));
}

#[test]
fn a_joined_end_stays_where_it_is_when_its_line_extends() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, |e| {
        let first = e
            .add_line(At([0.0, 0.0, 0.0]), At([10.0, 0.0, 0.0]), false)
            .unwrap();
        let [_, joint] = e.def.line(first).unwrap();
        let up = e
            .add_line(Existing(joint), At([10.0, 0.0, 9.0]), false)
            .unwrap();
        let wall = e
            .add_line(At([20.0, -5.0, 0.0]), At([20.0, 5.0, 0.0]), false)
            .unwrap();
        vec![first, up, wall, joint]
    });
    change(&mut def, &mut params, |e, s| {
        e.extend(s, ids[0], [10.0, 0.0, 0.0], None)
    })
    .unwrap();
    assert!(near(ends(&def, ids[0])[1], [20.0, 0.0, 0.0]));
    assert!(near(ends(&def, ids[1])[0], [10.0, 0.0, 0.0]));
    assert!(def.constraints.iter().any(|c| c.kind
        == SpatialConstraintKind::PointOn {
            point: ids[3],
            curve: ids[0]
        }));
}

#[test]
fn a_chain_in_a_slanted_plane_is_offset_in_it() {
    let mut params = Parameters::default();
    // In the plane y = z: along x, then up the slope.
    let (mut def, ids) = sketch(&mut params, |e| {
        let a = e
            .add_line(At([0.0, 0.0, 0.0]), At([30.0, 0.0, 0.0]), false)
            .unwrap();
        let [_, joint] = e.def.line(a).unwrap();
        let b = e
            .add_line(Existing(joint), At([30.0, 20.0, 20.0]), false)
            .unwrap();
        vec![a, b]
    });
    let start = def.clone();
    let request = SpatialOffsetRequest {
        curves: ids.clone(),
        distance: ValueInput::Number(5.0),
        round: false,
        toward: None,
    };
    let (made, _) = change(&mut def, &mut params, |e, s| e.offset(s, &request)).unwrap();
    assert_eq!(made.curves.len(), 2);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    assert!(near(made.normal, [0.0, -s, s]), "{:?}", made.normal);
    // To the right of the chain seen against the normal: down the slope.
    let d = 5.0 * s;
    let [a, b] = ends(&def, made.curves[0]);
    assert!(
        near(a, [0.0, -d, -d]) && near(b, [35.0, -d, -d]),
        "{a:?} {b:?}"
    );
    let [b, c] = ends(&def, made.curves[1]);
    assert!(
        near(b, [35.0, -d, -d]) && near(c, [35.0, 20.0, 20.0]),
        "{b:?} {c:?}"
    );
    // Toward a place up the slope: the other side, whatever the direction
    // the chain runs in; a distance below zero goes away from the place.
    for (distance, up) in [(5.0, d), (-5.0, -d)] {
        let mut copy = def.clone();
        let request = SpatialOffsetRequest {
            curves: vec![ids[1], ids[0]],
            distance: ValueInput::Number(distance),
            round: false,
            toward: Some([12.0, 3.0, 3.0]),
        };
        let (made, _) = change(&mut copy, &mut params, |e, s| e.offset(s, &request)).unwrap();
        let [_, b] = made
            .curves
            .iter()
            .map(|c| ends(&copy, *c))
            .find(|[a, b]| (a[2] - b[2]).abs() <= TOL)
            .unwrap();
        assert!((b[2] - up).abs() <= TOL, "{b:?}");
    }
    // The source as it was, no parameter left over.
    assert_eq!(def.curves[..2], start.curves[..]);
    assert!(def.dimensions.is_empty());

    // A circle outward, bound to the frame plane it is in.
    let (mut def, ids) = sketch(&mut params, |e| {
        vec![
            e.add_circle(At([0.0, 0.0, 3.0]), 10.0, [0.0, 0.0, 1.0], None, false)
                .unwrap(),
        ]
    });
    let request = SpatialOffsetRequest {
        curves: ids,
        distance: ValueInput::Number(2.0),
        round: false,
        toward: None,
    };
    let (made, _) = change(&mut def, &mut params, |e, s| e.offset(s, &request)).unwrap();
    let SpatialCurveKind::Circle { radius, .. } = def.curve(made.curves[0]).unwrap().kind else {
        panic!("not a circle");
    };
    assert!((radius - 12.0).abs() <= TOL, "{radius}");
}

/// The refusals say why in words, without ids, and change nothing.
#[test]
fn what_cannot_be_done_is_refused_in_words() {
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, |e| {
        let a = e
            .add_line(At([0.0, 0.0, 0.0]), At([30.0, 0.0, 0.0]), false)
            .unwrap();
        let [_, joint] = e.def.line(a).unwrap();
        let b = e
            .add_line(Existing(joint), At([30.0, 20.0, 0.0]), false)
            .unwrap();
        let [_, joint] = e.def.line(b).unwrap();
        let c = e
            .add_line(Existing(joint), At([30.0, 20.0, 15.0]), false)
            .unwrap();
        let circle = e
            .add_circle(At([80.0, 0.0, 0.0]), 5.0, [0.0, 0.0, 1.0], None, false)
            .unwrap();
        vec![a, b, c, circle]
    });
    let start = def.clone();
    let words =
        |refused: String| mitcad_model_base::notice::FeatureError::from_text(&refused).message;
    let request = SpatialOffsetRequest {
        curves: ids[..3].to_vec(),
        distance: ValueInput::Number(5.0),
        round: false,
        toward: None,
    };
    let refused = words(change(&mut def, &mut params, |e, s| e.offset(s, &request)).unwrap_err());
    assert!(
        refused.contains("do not lie in one plane") && refused.contains("Offset Curve"),
        "{refused}"
    );
    let refused = words(
        change(&mut def, &mut params, |e, s| {
            e.extend(s, ids[0], [0.0, 0.0, 0.0], None)
        })
        .unwrap_err(),
    );
    assert!(
        refused.contains("no curve of the sketch crosses"),
        "{refused}"
    );
    let refused = words(
        change(&mut def, &mut params, |e, s| {
            e.extend(s, ids[3], [85.0, 0.0, 0.0], None)
        })
        .unwrap_err(),
    );
    assert!(refused.contains("no end to extend"), "{refused}");
    let refused = words(
        change(&mut def, &mut params, |e, s| {
            e.break_curve(s, ids[0], SpatialBreakAt::Crossings([9.0, 0.0, 0.0]))
        })
        .unwrap_err(),
    );
    assert!(refused.contains("nowhere to break it"), "{refused}");
    assert_eq!(def, start);
}

#[test]
fn an_extension_stays_with_the_piece_that_has_its_point_and_its_end() {
    // Through (0, 0, 7) and (50, 0, 7), 3 and 7 past them (mitcad#8106).
    let mut params = Parameters::default();
    let (mut def, ids) = sketch(&mut params, |e| {
        let made = e
            .add_segment(&SegmentRequest {
                extensions: [Some(ValueInput::Number(3.0)), Some(ValueInput::Number(7.0))],
                ..SegmentRequest::new(At([0.0, 0.0, 7.0]), At([50.0, 0.0, 7.0]))
            })
            .unwrap();
        vec![made.line]
    });
    let long = ids[0];
    let held = |def: &SpatialSketchDef| -> Vec<(EntityUid, SpatialCurveEnd, f64)> {
        def.dimensions
            .iter()
            .filter_map(|d| match d.kind {
                SpatialDimensionKind::Extension { line, end, .. } => {
                    Some((line, end, def.measure(&d.kind)?.round()))
                }
                _ => None,
            })
            .collect()
    };
    let both = |line| {
        [
            (line, SpatialCurveEnd::Start, 3.0),
            (line, SpatialCurveEnd::End, 7.0),
        ]
    };
    assert_eq!(held(&def), both(long));
    // Broken, both stay with the line from end to end, as a length does.
    let (mut broken, mut values) = (def.clone(), params.clone());
    change(&mut broken, &mut values, |e, s| {
        e.break_curve(s, long, SpatialBreakAt::At([20.0, 0.0, 7.0]))
    })
    .unwrap();
    let full = broken.curves.iter().find(|c| c.construction).unwrap().id;
    assert_eq!(held(&broken), both(full));
    // Trimmed back to its point, the line has no extension there any more.
    change(&mut def, &mut params, |e, s| {
        e.trim(s, &pick(long, [-2.0, 0.0, 7.0]))
    })
    .unwrap();
    assert!(near(ends(&def, long)[0], [0.0, 0.0, 7.0]));
    assert_eq!(held(&def), [(long, SpatialCurveEnd::End, 7.0)]);
}
