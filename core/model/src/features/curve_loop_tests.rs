// SPDX-License-Identifier: MIT
//! Curves cut at the joins that close them (mitcad#3212): what is cut,
//! what is left out, the portions chosen, and the pieces of curves.

use super::*;

const PI: f64 = std::f64::consts::PI;

fn line(name: &str, start: [f64; 3], end: [f64; 3]) -> PathCurve {
    PathCurve {
        name: name.to_owned(),
        curve: Curve3::Line { start, end },
    }
}

fn arc(name: &str, center: [f64; 3], radius: f64, start: f64, end: f64) -> PathCurve {
    PathCurve {
        name: name.to_owned(),
        curve: Curve3::Conic {
            center,
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
            start,
            end,
            closed: false,
        },
    }
}

fn circle(name: &str, center: [f64; 3], radius: f64) -> PathCurve {
    PathCurve {
        name: name.to_owned(),
        curve: Curve3::Conic {
            center,
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
            start: 0.0,
            end: TAU,
            closed: true,
        },
    }
}

fn piece(entry: usize, curve: PathCurve) -> Piece {
    Piece { entry, curve }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    distance(a, b) < 1e-6
}

fn ends(piece: &Piece) -> ([f64; 3], [f64; 3]) {
    curve_ends(&piece.curve.curve).expect("an open piece")
}

fn names() -> Vec<String> {
    vec!["Sketch1".to_owned(), "Sketch2".to_owned()]
}

/// The reported case: an arc of one sketch from a line's end to a point
/// inside the longer line of another. The line is cut at the arc's end
/// and its tail beyond the join is left out; the arc stays whole, and the
/// line read from the sketch is not changed.
#[test]
fn an_arc_ending_inside_a_longer_line_keeps_the_line_to_the_join() {
    let long = line("c1", [0.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
    let pieces = vec![
        piece(0, long.clone()),
        piece(1, arc("c4", [10.0, 0.0, 0.0], 10.0, 0.0, PI)),
    ];
    let cut = cut_at_joins(pieces, &[Vec::new(), Vec::new()], &names())
        .unwrap()
        .expect("the line is cut");
    assert_eq!(cut.len(), 2, "{cut:?}");
    let kept = cut
        .iter()
        .find(|p| p.entry == 0)
        .expect("the line's portion");
    let (a, b) = ends(kept);
    assert!(
        near(a, [0.0, 0.0, 0.0]) && near(b, [20.0, 0.0, 0.0]),
        "{kept:?}"
    );
    assert_eq!(kept.curve.name, "c1");
    // The tail from the join to the line's far end is not there.
    assert!(
        !cut.iter()
            .any(|p| p.entry == 0 && ends(p).1[0] > 20.0 + 1e-6),
        "{cut:?}"
    );
    let whole = cut.iter().find(|p| p.entry == 1).expect("the arc");
    let (a, b) = ends(whole);
    assert!(
        near(a, [20.0, 0.0, 0.0]) && near(b, [0.0, 0.0, 0.0]),
        "{whole:?}"
    );
    // The source curve as it was.
    assert_eq!(
        long.curve,
        Curve3::Line {
            start: [0.0, 0.0, 0.0],
            end: [30.0, 0.0, 0.0]
        }
    );
}

/// Curves that meet only at their ends are read as they are; so is a
/// curve whose free end lies on nothing (an open boundary keeps its gap
/// for the loop's own message).
#[test]
fn curves_joined_end_to_end_or_open_are_not_cut() {
    let triangle = vec![
        piece(0, line("c1", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0])),
        piece(0, line("c2", [10.0, 0.0, 0.0], [0.0, 10.0, 0.0])),
        piece(1, line("c1", [0.0, 10.0, 0.0], [0.0, 0.0, 0.0])),
    ];
    assert!(
        cut_at_joins(triangle, &[Vec::new(), Vec::new()], &names())
            .unwrap()
            .is_none()
    );
    let open = vec![
        piece(0, line("c1", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0])),
        piece(1, line("c1", [10.0, 0.0, 0.0], [0.0, 10.0, 0.0])),
    ];
    assert!(
        cut_at_joins(open, &[Vec::new(), Vec::new()], &names())
            .unwrap()
            .is_none()
    );
}

/// A chord across a circle closes with either arc: refused in words
/// until a portion is chosen, then the arc nearest the point is kept.
#[test]
fn a_chord_across_a_circle_needs_the_portion_to_keep() {
    let pieces = || {
        vec![
            piece(0, circle("c1", [0.0, 0.0, 0.0], 10.0)),
            piece(1, line("c2", [-8.0, 6.0, 0.0], [8.0, 6.0, 0.0])),
        ]
    };
    let error = cut_at_joins(pieces(), &[Vec::new(), Vec::new()], &names()).unwrap_err();
    let error = crate::notice::FeatureError::from_text(&error);
    assert!(
        error.message.contains("more than one way")
            && !error.message.contains("Sketch1")
            && !error.message.contains('('),
        "{error:?}"
    );
    assert!(error.agent_text().contains("Sketch1 c1"), "{error:?}");
    // The upper arc, through (0, 10).
    let upper = vec![CurvePortion {
        curve: EntityUid(1),
        at: [0.0, 10.0, 0.0],
    }];
    let cut = cut_at_joins(pieces(), &[upper, Vec::new()], &names())
        .unwrap()
        .expect("cut");
    assert_eq!(cut.len(), 2, "{cut:?}");
    let kept = cut.iter().find(|p| p.entry == 0).unwrap();
    let Curve3::Conic {
        start, end, closed, ..
    } = kept.curve.curve
    else {
        panic!("{kept:?}");
    };
    assert!(!closed);
    let angle = 6f64.atan2(8.0);
    assert!(
        (start - angle).abs() < 1e-6 && (end - (PI - angle)).abs() < 1e-6,
        "{kept:?}"
    );
    // The lower one, through (0, -10).
    let lower = vec![CurvePortion {
        curve: EntityUid(1),
        at: [0.0, -10.0, 0.0],
    }];
    let cut = cut_at_joins(pieces(), &[lower, Vec::new()], &names())
        .unwrap()
        .expect("cut");
    let kept = cut.iter().find(|p| p.entry == 0).unwrap();
    let Curve3::Conic { start, end, .. } = kept.curve.curve else {
        panic!("{kept:?}");
    };
    assert!(
        (start - (PI - angle)).abs() < 1e-6 && (end - (TAU + angle)).abs() < 1e-6,
        "{kept:?}"
    );
}

/// An arc whose both ends lie inside a line: the line's middle between
/// them is kept, both tails left out.
#[test]
fn a_line_longer_than_an_arc_at_both_ends_keeps_its_middle() {
    let pieces = vec![
        piece(0, line("c1", [-5.0, 0.0, 0.0], [25.0, 0.0, 0.0])),
        piece(1, arc("c2", [10.0, 0.0, 0.0], 10.0, 0.0, PI)),
    ];
    let cut = cut_at_joins(pieces, &[Vec::new(), Vec::new()], &names())
        .unwrap()
        .expect("cut");
    let lines: Vec<&Piece> = cut.iter().filter(|p| p.entry == 0).collect();
    assert_eq!(lines.len(), 1, "{cut:?}");
    let (a, b) = ends(lines[0]);
    assert!(
        near(a, [0.0, 0.0, 0.0]) && near(b, [20.0, 0.0, 0.0]),
        "{cut:?}"
    );
}

/// A B-spline cut by knot insertion: the two pieces run through the same
/// points as the curve, rational ones too.
#[test]
fn a_bspline_cut_keeps_its_points() {
    for weights in [Vec::new(), vec![1.0, 2.0, 0.5, 1.0, 1.0]] {
        let poles = vec![
            [0.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [20.0, -10.0, 0.0],
            [30.0, 5.0, 0.0],
            [40.0, 0.0, 0.0],
        ];
        let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
        let curve = Curve3::BSpline {
            degree: 3,
            poles: poles.clone(),
            weights: weights.clone(),
            knots: knots.clone(),
        };
        let (before, after) = split_bspline(3, &poles, &weights, &knots, 0.3).unwrap();
        for (piece, t) in [(&before, 0.1), (&before, 0.3), (&after, 0.3), (&after, 0.8)] {
            let (t0, t1) = range(piece).unwrap();
            assert!(t >= t0 - 1e-12 && t <= t1 + 1e-12, "{t} in {t0}..{t1}");
            assert!(
                near(point_at(piece, t), point_at(&curve, t)),
                "{piece:?} at {t}"
            );
        }
        let (_, end) = curve_ends(&before).unwrap();
        let (start, _) = curve_ends(&after).unwrap();
        assert!(near(end, point_at(&curve, 0.3)) && near(start, end));
        // Cut at an existing knot too.
        let (before, after) = split_bspline(3, &poles, &weights, &knots, 0.5).unwrap();
        assert!(near(point_at(&before, 0.4), point_at(&curve, 0.4)));
        assert!(near(point_at(&after, 0.6), point_at(&curve, 0.6)));
    }
}

/// The nearest point of a curve and whether a point lies inside it.
#[test]
fn a_point_on_a_curve_is_found_inside_it() {
    let arc = arc("c1", [0.0, 0.0, 0.0], 10.0, 0.0, PI).curve;
    let t = interior_parameter(&arc, [0.0, 10.0, 0.0], 1e-6).unwrap();
    assert!((t - PI / 2.0).abs() < 1e-6, "{t}");
    // At an end or off it: no.
    assert!(interior_parameter(&arc, [10.0, 0.0, 0.0], 1e-6).is_none());
    assert!(interior_parameter(&arc, [0.0, 11.0, 0.0], 1e-6).is_none());
}

/// A conic about the reverse of the plane's normal is turned round into a
/// counter-clockwise arc of a segment.
#[test]
fn an_arc_about_the_reverse_normal_turns_round_in_the_plane() {
    let curve = Curve3::Conic {
        center: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, -1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 5.0,
        minor: 5.0,
        start: 0.0,
        end: PI / 2.0,
        closed: false,
    };
    let (geometry, turned) = segment_geometry(&curve, &SketchFrame::XY).unwrap();
    assert!(turned);
    let SegmentGeometry::Arc {
        center,
        radius,
        start_angle,
        end_angle,
    } = geometry
    else {
        panic!("{geometry:?}");
    };
    assert_eq!((center, radius), ([0.0, 0.0], 5.0));
    assert!((start_angle + PI / 2.0).abs() < 1e-12 && end_angle.abs() < 1e-12);
}

#[test]
fn outlines_have_their_areas_and_insides() {
    let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
    assert!((signed_area(&square) - 4.0).abs() < 1e-12);
    let mut clockwise = square;
    clockwise.reverse();
    assert!((signed_area(&clockwise) + 4.0).abs() < 1e-12);
    assert!(contains(&square, [1.0, 1.0]));
    assert!(!contains(&square, [3.0, 1.0]));
}

#[test]
fn portions_are_checked() {
    let at = [0.0, 0.0, 0.0];
    let one = CurvePortion {
        curve: EntityUid(1),
        at,
    };
    assert!(check_portions(std::slice::from_ref(&one), &[EntityUid(1)], false).is_ok());
    assert!(
        check_portions(std::slice::from_ref(&one), &[EntityUid(2)], false)
            .unwrap_err()
            .contains("not among the curves")
    );
    // Chain selection may add the curve.
    assert!(check_portions(std::slice::from_ref(&one), &[EntityUid(2)], true).is_ok());
    let twice = [one.clone(), one];
    assert!(
        check_portions(&twice, &[EntityUid(1)], false)
            .unwrap_err()
            .contains("more than one portion")
    );
    let infinite = CurvePortion {
        curve: EntityUid(1),
        at: [f64::NAN, 0.0, 0.0],
    };
    assert!(check_portions(&[infinite], &[EntityUid(1)], false).is_err());
    // In files: the curve by its id.
    let json = serde_json::to_value(CurvePortion {
        curve: EntityUid(3),
        at: [1.0, 2.0, 3.0],
    })
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({"curve": "c3", "at": [1.0, 2.0, 3.0]})
    );
    let back: CurvePortion = serde_json::from_value(json).unwrap();
    assert_eq!(back.curve, EntityUid(3));
}

/// The reported case of `an_arc_ending_inside_a_longer_line_keeps_the_line_to_the_join`
/// at the origin and 200 km from it (mitcad#3581): the line is cut at the
/// arc's end there too. A share of the largest coordinate (200 mm there)
/// took all the curves' ends for one point: no free end, nothing cut.
#[test]
fn curves_far_from_the_origin_are_cut_by_their_size() {
    for x0 in [0.0, -200_000_000.0] {
        let pieces = vec![
            piece(0, line("c1", [x0, 0.0, 0.0], [x0 + 30.0, 0.0, 0.0])),
            piece(1, arc("c4", [x0 + 10.0, 0.0, 0.0], 10.0, 0.0, PI)),
        ];
        assert!(tolerance_of(&pieces) <= 0.01, "at {x0}");
        let cut = cut_at_joins(pieces, &[Vec::new(), Vec::new()], &names())
            .unwrap()
            .unwrap_or_else(|| panic!("the line is cut at {x0}"));
        assert_eq!(cut.len(), 2, "at {x0}: {cut:?}");
        let kept = cut.iter().find(|p| p.entry == 0).expect("the line");
        let (a, b) = ends(kept);
        assert!(
            near(a, [x0, 0.0, 0.0]) && near(b, [x0 + 20.0, 0.0, 0.0]),
            "at {x0}: {kept:?}"
        );
    }
}

/// How far a profile's points may lie off its plane (mitcad#3581): within
/// 10 m of the origin at least the 1e-5 of the largest coordinate it was;
/// 200 km away by the curves' size, a tenth of a millimetre for a 10 mm
/// square, where that share let a curve 2 m off the plane pass.
#[test]
fn the_plane_tolerance_is_by_the_curves_size() {
    let square = |x0: f64| {
        vec![vec![
            [x0, 0.0, 0.0],
            [x0 + 10.0, 0.0, 0.0],
            [x0 + 10.0, 10.0, 0.0],
            [x0, 10.0, 0.0],
        ]]
    };
    for x0 in [0.0, 500.0, 9000.0] {
        let largest = (x0 + 10.0_f64).max(1.0);
        let old = 1e-5 * largest * (1.0 - 1e-12);
        assert!(plane_tolerance(&square(x0)) >= old, "at {x0}");
    }
    let far = plane_tolerance(&square(-200_000_000.0));
    assert!(far <= 0.1 + 1e-9, "{far}");
}

/// A 3D sketch's loop rising out of its sketch plane (mitcad#4223): the
/// side of a pyramid on XY lies in a plane whose normal is the one nearer
/// +Z, with the sketch's x axis put into it as its x axis and the
/// origin's foot on it as its origin.
#[test]
fn a_loop_out_of_the_sketch_plane_has_the_frame_of_its_own_plane() {
    let apex = 225.974_025_974_026;
    let top = 145.0;
    let x = 60.0 * (1.0 - top / apex);
    let corners = [
        [60.0, -60.0, 0.0],
        [60.0, 60.0, 0.0],
        [x, x, top],
        [x, -x, top],
    ];
    let samples: Vec<Vec<[f64; 3]>> = (0..4)
        .map(|k| vec![corners[k], corners[(k + 1) % 4]])
        .collect();
    // Walked either way round, the frame is the same.
    for loops in [
        vec![vec![(0, true), (1, true), (2, true), (3, true)]],
        vec![vec![(3, false), (2, false), (1, false), (0, false)]],
    ] {
        let frame = loops_frame(&SketchFrame::XY, &samples, &loops).expect("a plane");
        let length = (apex * apex + 60.0 * 60.0).sqrt();
        let normal = frame.normal();
        assert!(
            near(normal, [apex / length, 0.0, 60.0 / length]),
            "{normal:?}"
        );
        assert!(
            near(frame.x_axis, [60.0 / length, 0.0, -apex / length]),
            "{frame:?}"
        );
        // Every corner lies in it.
        for c in corners {
            assert!(dot(sub(c, frame.origin), normal).abs() < 1e-9, "{c:?}");
        }
        // The origin's foot: along the normal from the sketch's origin.
        let back = sub(frame.origin, [0.0; 3]);
        assert!(
            mitcad_vec3::norm(mitcad_vec3::cross(back, normal)) < 1e-9,
            "{frame:?}"
        );
    }
}

/// Points on one line span no plane.
#[test]
fn points_on_one_line_have_no_plane() {
    let samples = vec![
        vec![[0.0, 0.0, 0.0], [0.0, 0.0, 10.0]],
        vec![[0.0, 0.0, 10.0], [0.0, 0.0, 0.0]],
    ];
    let loops = vec![vec![(0, true), (1, true)]];
    assert!(loops_frame(&SketchFrame::XY, &samples, &loops).is_none());
}
