// SPDX-License-Identifier: MIT
//! Tests of Edit Polyline's edits (mitcad#5221): fit and spline-fit
//! polylines written to DXF with their frame and read back (and
//! decurved), a file's fitted polyline read, Ltype gen kept, a closed
//! polyline's tangents reversed and broken, and the model's
//! `edit_polylines` refusing what it cannot do.

use std::f64::consts::FRAC_PI_2;

use mitcad_geom2d::geometry::{P2, dist};

use super::*;
use crate::dxf::{WriteOptions, read, write};
use crate::entity::{Line, Polyline, PolylineFit, Vertex};
use crate::space::{Drafting, SpaceId};

/// A DXF file of groups written `code|value|code|value…` over lines.
fn dxf(text: &str) -> Vec<u8> {
    let flat = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    let parts: Vec<&str> = flat.split('|').collect();
    assert_eq!(parts.len() % 2, 0, "groups come in pairs");
    let mut out = String::new();
    for pair in parts.chunks(2) {
        out.push_str(&format!("{:>3}\n{}\n", pair[0], pair[1]));
    }
    out.into_bytes()
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, kind).unwrap()
}

fn polyline_of(points: &[P2], closed: bool) -> Polyline {
    Polyline::new(points.iter().map(|p| Vertex::at(*p)).collect(), closed)
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-9
}

fn same(a: &[Vertex], b: &[Vertex]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            near(x.at, y.at)
                && (x.bulge - y.bulge).abs() < 1e-9
                && (x.start_width - y.start_width).abs() < 1e-9
                && (x.end_width - y.end_width).abs() < 1e-9
        })
}

/// The only polyline of a drawing's model space.
fn the_polyline(d: &Drafting) -> Polyline {
    let found: Vec<Polyline> = d
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Polyline(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

/// The drawing written to DXF and read back.
fn round_trip(d: &Drafting) -> (String, Drafting) {
    let text = write(d, &WriteOptions::default());
    let back = read(text.as_bytes()).expect("read back").drafting;
    (text, back)
}

const FRAME: [P2; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];

#[test]
fn a_curve_fit_is_written_with_its_frame_and_read_back() {
    let mut d = Drafting::new();
    let mut p = polyline_of(&FRAME, false);
    set_tangent(&mut p, 0, FRAC_PI_2).unwrap();
    fit(&mut p);
    assert_eq!(fit_of(&p), Some(PolylineFit::Curve));
    assert_eq!(p.vertices.len(), 7);
    add(&mut d, EntityKind::Polyline(p.clone()));
    let (text, back) = round_trip(&d);
    assert!(text.contains("AcDb2dPolyline"), "a 2D POLYLINE");
    assert!(text.contains("SEQEND"));
    let read = the_polyline(&back);
    assert_eq!(fit_of(&read), Some(PolylineFit::Curve));
    assert!(same(&read.vertices, &p.vertices), "{read:?}");
    assert!(same(frame(&read), frame(&p)));
    let t = tangent(&read, 0).expect("the tangent read back");
    assert!((t - FRAC_PI_2).abs() < 1e-9, "{t}");
    // Decurve gives the frame back, the tangent kept.
    let mut flat = read.clone();
    decurve(&mut flat);
    let points: Vec<P2> = flat.vertices.iter().map(|v| v.at).collect();
    assert!(points.iter().zip(FRAME).all(|(a, b)| near(*a, b)) && points.len() == 4);
    assert!(fit_of(&flat).is_none());
    assert!(tangent(&flat, 0).is_some());
}

#[test]
fn a_spline_fit_is_written_with_its_frame_and_read_back() {
    for (kind, curve_type) in [
        (PolylineFit::Quadratic, " 75\n5\n"),
        (PolylineFit::Cubic, " 75\n6\n"),
    ] {
        let mut p = polyline_of(&FRAME, true);
        spline(&mut p, kind, 4);
        assert_eq!(p.vertices.len(), 16, "4 points to each of 4 frame segments");
        let mut d = Drafting::new();
        add(&mut d, EntityKind::Polyline(p.clone()));
        let (text, back) = round_trip(&d);
        assert!(text.contains(curve_type), "{kind:?}");
        let read = the_polyline(&back);
        assert_eq!(fit_of(&read), Some(kind));
        assert!(read.closed);
        assert!(same(&read.vertices, &p.vertices));
        assert!(same(frame(&read), frame(&p)));
        let mut flat = read;
        decurve(&mut flat);
        assert_eq!(flat.vertices.len(), 4);
        assert!(flat.vertices.iter().zip(FRAME).all(|(v, f)| near(v.at, f)));
    }
}

#[test]
fn a_files_fitted_polylines_are_read_with_their_frame() {
    // A curve fit of three frame vertices (70 = 0, the tangent of the
    // first 70 = 2) with the vertices the fit added (70 = 1); a spline
    // fit's control points (70 = 16) and its points (70 = 8).
    let bytes = dxf("0|SECTION|2|ENTITIES
        0|POLYLINE|5|20|8|0|100|AcDbEntity|100|AcDb2dPolyline|66|1|10|0|20|0|30|0|70|130
        0|VERTEX|5|21|8|0|10|0|20|0|30|0|42|0.2|70|2|50|90
        0|VERTEX|5|22|8|0|10|5|20|5|30|0|42|-0.2|70|1
        0|VERTEX|5|23|8|0|10|10|20|0|30|0|42|0.2|70|0
        0|VERTEX|5|24|8|0|10|15|20|-5|30|0|42|-0.2|70|1
        0|VERTEX|5|25|8|0|10|20|20|0|30|0|70|0
        0|SEQEND|5|26|8|0
        0|POLYLINE|5|30|8|0|10|0|20|0|30|0|70|4|75|5
        0|VERTEX|5|31|8|0|10|0|20|50|30|0|70|16
        0|VERTEX|5|32|8|0|10|10|20|60|30|0|70|16
        0|VERTEX|5|33|8|0|10|20|20|50|30|0|70|16
        0|VERTEX|5|34|8|0|10|0|20|50|30|0|70|8
        0|VERTEX|5|35|8|0|10|10|20|55|30|0|70|8
        0|VERTEX|5|36|8|0|10|20|20|50|30|0|70|8
        0|SEQEND|5|37|8|0
        0|ENDSEC|0|EOF");
    let d = read(&bytes).unwrap().drafting;
    let found: Vec<Polyline> = d
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Polyline(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 2);
    let curve = &found[0];
    assert_eq!(fit_of(curve), Some(PolylineFit::Curve));
    assert!(curve.linetype_gen, "70 bit 128");
    assert_eq!(curve.vertices.len(), 5);
    let f: Vec<P2> = frame(curve).iter().map(|v| v.at).collect();
    assert!(near(f[0], [0.0, 0.0]) && near(f[1], [10.0, 0.0]) && near(f[2], [20.0, 0.0]));
    assert!(frame(curve).iter().all(|v| v.bulge == 0.0));
    assert!(tangent(curve, 0).is_some_and(|t| (t - FRAC_PI_2).abs() < 1e-12));
    let spline_fit = &found[1];
    assert_eq!(fit_of(spline_fit), Some(PolylineFit::Quadratic));
    assert_eq!(
        spline_fit.vertices.len(),
        3,
        "the control points are not on the curve"
    );
    assert_eq!(frame(spline_fit).len(), 3);
    let mut flat = spline_fit.clone();
    decurve(&mut flat);
    assert!(near(flat.vertices[1].at, [10.0, 60.0]));
}

#[test]
fn ltype_gen_is_kept_in_a_light_polyline() {
    let mut d = Drafting::new();
    let mut p = polyline_of(&FRAME, false);
    p.linetype_gen = true;
    add(&mut d, EntityKind::Polyline(p));
    let (text, back) = round_trip(&d);
    assert!(text.contains("AcDbPolyline") && !text.contains("AcDb2dPolyline"));
    let read = the_polyline(&back);
    assert!(read.linetype_gen && read.curve.is_none());
}

#[test]
fn a_closed_polylines_tangents_reverse_and_it_breaks_open() {
    let mut p = polyline_of(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], true);
    set_tangent(&mut p, 1, FRAC_PI_2).unwrap();
    reverse(&mut p);
    // Vertex 1 is vertex 3 now, its tangent turned half a turn.
    assert!(near(p.vertices[3].at, [10.0, 0.0]));
    assert!(tangent(&p, 3).is_some_and(|t| (t - 3.0 * FRAC_PI_2).abs() < 1e-12));
    assert!(tangent(&p, 1).is_none());
    // Break from vertex 1 to vertex 2 of the closed polyline: the rest,
    // from vertex 2 round to vertex 1, open.
    let pieces = break_at(&p, 1, 2).unwrap();
    assert_eq!(pieces.len(), 1);
    let piece = &pieces[0];
    assert!(!piece.closed);
    let points: Vec<P2> = piece.vertices.iter().map(|v| v.at).collect();
    assert_eq!(points.len(), 4);
    assert!(near(points[0], p.vertices[2].at) && near(points[3], p.vertices[1].at));
}

#[test]
fn the_models_edits_refuse_in_words() {
    let mut d = Drafting::new();
    let a = add(
        &mut d,
        EntityKind::Polyline(polyline_of(&[[0.0, 0.0], [10.0, 0.0]], false)),
    );
    let b = add(
        &mut d,
        EntityKind::Polyline(polyline_of(&[[0.0, 5.0], [10.0, 5.0]], false)),
    );
    let l = add(
        &mut d,
        EntityKind::Line(Line {
            start: [10.0, 0.5],
            end: [20.0, 0.5],
        }),
    );
    let model = SpaceId::Model;
    let values = EditValues::default();
    let err = edit_polylines(&mut d, &model, &[a, b], "insert_vertex", &values, true).unwrap_err();
    assert_eq!(err, "A vertex edit takes one polyline.");
    let err = edit_polylines(&mut d, &model, &[a], "move_vertex", &values, true).unwrap_err();
    assert_eq!(err, "The operation needs a vertex.");
    let err = edit_polylines(&mut d, &model, &[l], "close", &values, false).unwrap_err();
    assert!(err.contains("line or an arc"), "{err}");
    let err = edit_polylines(&mut d, &model, &[a], "bend", &values, true).unwrap_err();
    assert_eq!(err, "Edit Polyline has no such operation.");
    // Join with a fuzz distance: the line half a unit off a's end, added
    // by a straight segment (its line and a's are parallel).
    let join = EditValues {
        objects: vec![l],
        fuzz: Some(1.0),
        join_type: Some("both".to_string()),
        ..EditValues::default()
    };
    let done = edit_polylines(&mut d, &model, &[a], "join", &join, true).unwrap();
    assert_eq!(done.polylines, vec![a]);
    assert_eq!(done.erased, vec![l]);
    let p = match &d.model.get(a).unwrap().kind {
        EntityKind::Polyline(p) => p.clone(),
        other => panic!("{other:?}"),
    };
    let points: Vec<P2> = p.vertices.iter().map(|v| v.at).collect();
    assert_eq!(points.len(), 4);
    assert!(near(points[2], [10.0, 0.5]) && near(points[3], [20.0, 0.5]));
}
