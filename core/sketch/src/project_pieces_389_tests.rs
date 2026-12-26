// SPDX-License-Identifier: MIT
//! The pieces of projections and sections (mitcad#389): pieces end to end
//! joined into one spline, a spline seen edge on, a section's pieces grouped
//! by their faces, and a projection's stored form.

use serde_json::json;

use crate::geometry::Curve2;
use crate::kernel::{Curve3, SectionCurve};
use crate::profile::SketchFrame;
use crate::project::{Projected, join_curves, project, section_groups};
use crate::topo::{FaceName, TopoName};
use crate::{Projection, ProjectionSource};

fn near<const N: usize>(a: &[[f64; N]], b: &[[f64; N]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-6))
}

fn quadratic(poles: [[f64; 3]; 3]) -> Curve3 {
    Curve3::BSpline {
        degree: 2,
        poles: poles.to_vec(),
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    }
}

#[test]
fn pieces_end_to_end_join_into_one_spline() {
    let a = quadratic([[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]);
    // The second runs the other way round: it is turned.
    let b = quadratic([[4.0, 0.0, 0.0], [3.0, -1.0, 0.0], [2.0, 0.0, 0.0]]);
    let Some(Curve3::BSpline {
        degree,
        poles,
        knots,
        ..
    }) = join_curves(&[a.clone(), b.clone()])
    else {
        panic!("not joined");
    };
    assert_eq!(degree, 2);
    let expected = [
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [2.0, 0.0, 0.0],
        [3.0, -1.0, 0.0],
        [4.0, 0.0, 0.0],
    ];
    assert!(near(&poles, &expected), "{poles:?}");
    assert_eq!(knots, vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
    // A line joins raised to the splines' degree.
    let line = Curve3::Line {
        start: [4.0, 0.0, 0.0],
        end: [6.0, 0.0, 0.0],
    };
    let Some(Curve3::BSpline { poles, knots, .. }) = join_curves(&[a.clone(), b.clone(), line])
    else {
        panic!("not joined");
    };
    assert_eq!(poles.len(), 7);
    assert!(near(&poles[5..6], &[[5.0, 0.0, 0.0]]), "{poles:?}");
    assert_eq!(knots.len(), 10);
    // Pieces apart do not join; nor do conics.
    let far = quadratic([[2.1, 0.0, 0.0], [3.0, -1.0, 0.0], [4.0, 0.0, 0.0]]);
    assert!(join_curves(&[a.clone(), far]).is_none());
    let arc = Curve3::Conic {
        center: [3.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [-1.0, 0.0, 0.0],
        major: 1.0,
        minor: 1.0,
        start: 0.0,
        end: std::f64::consts::PI,
        closed: false,
    };
    assert!(join_curves(&[a, arc]).is_none());
}

/// A planar spline seen edge on projects to the line between its extreme
/// points, as a conic does (mitcad#389: a thread's end edge on a sketch
/// through the thread's axis).
#[test]
fn a_spline_seen_edge_on_is_a_line_between_its_extremes() {
    let line = |poles: [[f64; 3]; 3]| match project(&[quadratic(poles)], &SketchFrame::XY).pop() {
        Some(Projected::Curve(Curve2::Line { a, b })) => Some((a, b)),
        _ => None,
    };
    // In the plane x = 0, seen along z: from end to end.
    let (a, b) = line([[0.0, 0.0, 0.0], [0.0, 1.0, 2.0], [0.0, 3.0, 0.0]]).unwrap();
    assert!(near(&[a, b], &[[0.0, 0.0], [0.0, 3.0]]), "{a:?} {b:?}");
    // Turning back inside: to its farthest point, 16/7 at t = 4/7.
    let (a, b) = line([[0.0, 0.0, 0.0], [0.0, 4.0, 2.0], [0.0, 1.0, 0.0]]).unwrap();
    assert!(
        near(&[a, b], &[[0.0, 0.0], [0.0, 16.0 / 7.0]]),
        "{a:?} {b:?}"
    );
    // Not edge on: a spline.
    assert!(line([[0.0, 0.0, 0.0], [1.0, 1.0, 2.0], [0.0, 3.0, 0.0]]).is_none());
}

#[test]
fn a_bodys_pieces_group_by_their_faces() {
    let face = |n: &str| -> FaceName { n.parse().unwrap() };
    let line = |x: f64| Curve3::Line {
        start: [x, 0.0, 0.0],
        end: [x, 1.0, 0.0],
    };
    let spline = quadratic([[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]);
    let groups = section_groups(vec![
        SectionCurve {
            curve: line(0.0),
            faces: vec![face("F2:side(c1)")],
        },
        SectionCurve {
            curve: spline.clone(),
            faces: vec![face("F2:side(c2)"), face("F2:side(c3)")],
        },
        SectionCurve {
            curve: line(1.0),
            faces: vec![],
        },
        SectionCurve {
            curve: line(2.0),
            faces: vec![face("F2:side(c1)")],
        },
    ]);
    assert_eq!(groups.len(), 3, "{groups:?}");
    // Two lines on one face: one section of that face.
    assert_eq!(
        groups[0].source,
        Some(ProjectionSource::Topo(TopoName::Face(face("F2:side(c1)"))))
    );
    assert_eq!(groups[0].curves, vec![line(0.0), line(2.0)]);
    assert!(groups[0].chain.is_empty());
    // A spline joined across two faces: the first's section with the
    // second as its chain.
    assert_eq!(
        groups[1].source,
        Some(ProjectionSource::Topo(TopoName::Face(face("F2:side(c2)"))))
    );
    assert_eq!(groups[1].chain, vec![TopoName::Face(face("F2:side(c3)"))]);
    assert_eq!(groups[1].curves, vec![spline]);
    // Pieces on faces without names: unlinked.
    assert_eq!(groups[2].source, None);
    assert_eq!(groups[2].curves, vec![line(1.0)]);
}

#[test]
fn a_projection_of_model_geometry_is_stored_as_before() {
    // Files of earlier versions: the source is the name's text, read and
    // written unchanged.
    let stored = json!({"source": "F2:end(r{c1})", "entities": ["c3"], "by_geometry": true});
    let projection: Projection = serde_json::from_value(stored.clone()).unwrap();
    assert!(projection.source.topo().is_some());
    assert_eq!(serde_json::to_value(&projection).unwrap(), stored);
    // A sketch's entity in its object form.
    let stored = json!({"source": {"sketch": "F1", "point": "p4"}, "entities": ["p7"]});
    let projection: Projection = serde_json::from_value(stored.clone()).unwrap();
    assert_eq!(projection.source.to_string(), "F1/p4");
    assert_eq!(serde_json::to_value(&projection).unwrap(), stored);
    let wrong =
        json!({"source": {"sketch": "F1", "curve": "c1", "point": "p2"}, "entities": ["c3"]});
    assert!(serde_json::from_value::<Projection>(wrong).is_err());
}
