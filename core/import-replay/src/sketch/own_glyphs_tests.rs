// SPDX-License-Identifier: MIT
//! The file's own letters of a text (mitcad#3875), on a reduced fixture of
//! a reported spring generator's plate numbers: "38" laid out with the
//! installed font, whose 3 has its top right shoulder 0.015 mm off the
//! file's and whose 8 is 1.6 µm narrower than the file's (the file was made
//! with another version of the font). The file's letters, as the sketch's
//! plane cuts them from the history's bodies, become the text's own
//! outlines, and the text laid out from them gives the file's letters.

use std::collections::BTreeMap;

use mitcad_model::kernel::{FontGlyphs, Glyph};
use mitcad_model::sketch::SketchText;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::sketch::text;
use mitcad_model::{Curve3, SketchFrame};

use super::*;

/// The installed font: a 3 as a box with a rounded top right shoulder (a
/// cubic piece) and an 8 as a box with two counters; capitals 0.7 em high.
fn installed(content: &str) -> FontGlyphs {
    let three = vec![vec![
        vec![[0.1, 0.0], [0.5, 0.0]],
        vec![[0.5, 0.0], [0.5, 0.5]],
        vec![[0.5, 0.5], [0.5, 0.62], [0.42, 0.7], [0.3, 0.7]],
        vec![[0.3, 0.7], [0.1, 0.7]],
        vec![[0.1, 0.7], [0.1, 0.0]],
    ]];
    let square = |l: f64, b: f64, r: f64, t: f64, ccw: bool| {
        let mut c = [[l, b], [r, b], [r, t], [l, t]];
        if !ccw {
            c.reverse();
        }
        (0..4)
            .map(|i| vec![c[i], c[(i + 1) % 4]])
            .collect::<Vec<_>>()
    };
    let eight = vec![
        square(0.1, 0.0, 0.5, 0.7, true),
        square(0.2, 0.1, 0.4, 0.3, false),
        square(0.2, 0.4, 0.4, 0.6, false),
    ];
    FontGlyphs {
        family: "Plates".into(),
        fallback: false,
        ascender: 0.9,
        descender: -0.2,
        cap_height: 0.7,
        line_spacing: 1.2,
        glyphs: content
            .chars()
            .map(|c| Glyph {
                advance: 0.6,
                contours: match c {
                    '3' => three.clone(),
                    '8' => eight.clone(),
                    _ => Vec::new(),
                },
            })
            .collect(),
    }
}

/// The plate's number: "38", 3.333 mm high (the capitals'), centred in the
/// middle of (12, 4), as the `.f3d` import brings a text in.
fn number() -> SketchText {
    serde_json::from_value(serde_json::json!({
        "id": "t1", "text": "38", "at": [12.0, 4.0], "height": 3.333,
        "font": "Plates", "cap_height": true, "align": "center", "valign": "middle"
    }))
    .unwrap()
}

fn none<T>() -> BTreeMap<mitcad_model::EntityUid, T> {
    BTreeMap::new()
}

/// A placed contour as Bézier pieces.
fn pieces_of(contour: &PlacedContour) -> Vec<Piece> {
    contour.parts.iter().map(curve_points).collect()
}

/// An outline whose every piece is an edge of its own.
fn one_edge_each(pieces: Vec<Piece>) -> Outline {
    Outline {
        runs: vec![1; pieces.len()],
        pieces,
    }
}

/// A cubic piece split in two at its middle (de Casteljau).
fn halves(p: &[[f64; 2]]) -> (Piece, Piece) {
    let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (a, b, c) = (mid(p[0], p[1]), mid(p[1], p[2]), mid(p[2], p[3]));
    let (d, e) = (mid(a, b), mid(b, c));
    let m = mid(d, e);
    (vec![p[0], a, d, m], vec![m, e, c, p[3]])
}

/// The file's letters: the installed ones with the 3's shoulder 0.015 mm
/// further out (its cubic piece's two inner control points move out by
/// 0.015 mm along x and y) and the 8's outer contour 1.6 µm wider to the right;
/// one of them listed against its direction and from another piece; the
/// 3's shoulder one edge of two spans (a B-spline the file keeps as one
/// curve); and the plate's rim around them (its edges are in the plane
/// too).
fn file_outlines(contours: &[PlacedContour]) -> Vec<Outline> {
    let mut out: Vec<Outline> = Vec::new();
    for c in contours {
        let mut o = pieces_of(c);
        let mut runs = vec![1; o.len()];
        let mitcad_model::topo::CurveId::Glyph { glyph, contour, .. } = c.id else {
            panic!("{:?}", c.id);
        };
        match (glyph, contour) {
            (0, 0) => {
                // The shoulder piece (the third) bulges out by 0.015 mm.
                o[2][1][0] += 0.015;
                o[2][1][1] += 0.015;
                o[2][2][0] += 0.015;
                o[2][2][1] += 0.015;
                let (first, second) = halves(&o[2]);
                o.splice(2..3, [first, second]);
                runs = vec![1, 1, 2, 1, 1];
            }
            (1, 0) => {
                // The right side 1.6 µm further right.
                let right = o
                    .iter()
                    .flatten()
                    .map(|p| p[0])
                    .fold(f64::NEG_INFINITY, f64::max);
                for piece in &mut o {
                    for p in piece {
                        if (p[0] - right).abs() < 1e-9 {
                            p[0] += 0.0016;
                        }
                    }
                }
            }
            (1, 2) => {
                let mut r = one_edge_each(o).reversed();
                r.pieces.rotate_left(1);
                r.runs.rotate_left(1);
                out.push(r);
                continue;
            }
            _ => {}
        }
        out.push(Outline { pieces: o, runs });
    }
    out.push(one_edge_each(vec![
        vec![[0.0, 0.0], [24.0, 0.0]],
        vec![[24.0, 0.0], [24.0, 8.0]],
        vec![[24.0, 8.0], [0.0, 8.0]],
        vec![[0.0, 8.0], [0.0, 0.0]],
    ]));
    out.reverse();
    out
}

#[test]
fn a_cubic_bspline_splits_into_its_bezier_pieces_exactly() {
    let poles = vec![
        [0.0, 0.0],
        [1.0, 2.0],
        [2.0, -1.0],
        [3.0, 3.0],
        [4.0, 0.5],
        [5.0, 1.0],
        [6.0, 0.0],
    ];
    // One simple inner knot, one double (the joins of an exact conversion
    // of quadratic runs).
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.25, 0.6, 0.6, 1.0, 1.0, 1.0, 1.0];
    let pieces = bspline_beziers(3, &poles, &knots).unwrap();
    assert_eq!(pieces.len(), 3);
    assert!(pieces.iter().all(|p| p.len() == 4));
    let spline = Nurbs {
        degree: 3,
        control: poles,
        weights: Vec::new(),
        knots,
    };
    let spans = [(0.0, 0.25), (0.25, 0.6), (0.6, 1.0)];
    for (piece, (a, b)) in pieces.iter().zip(spans) {
        for i in 0..=10 {
            let s = i as f64 / 10.0;
            let p = bezier_at(piece, s);
            let q = spline.eval(a + (b - a) * s)[0];
            assert!(dist(p, q) < 1e-12, "{p:?} against {q:?}");
        }
    }
    // A rational curve, a degree above three and a knot vector that does
    // not fit are not Bézier pieces.
    let rational = Curve3::BSpline {
        degree: 2,
        poles: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]],
        weights: vec![1.0, 0.7, 1.0],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    };
    assert!(bezier_pieces(&rational, &SketchFrame::XY).is_none());
    assert!(bspline_beziers(4, &[[0.0, 0.0]; 5], &[0.0; 10]).is_none());
    assert!(bspline_beziers(2, &[[0.0, 0.0]; 3], &[0.0, 0.0, 1.0, 1.0]).is_none());
}

#[test]
fn curves_in_a_parallel_plane_come_in_sketch_coordinates() {
    // A sketch on a plane 2 mm up, its x along the model's y.
    let frame = SketchFrame {
        origin: [1.0, 1.0, 2.0],
        x_axis: [0.0, 1.0, 0.0],
        y_axis: [-1.0, 0.0, 0.0],
    };
    let line = Curve3::Line {
        start: [1.0, 2.0, 2.0],
        end: [0.0, 3.0, 2.0],
    };
    let got = bezier_pieces(&line, &frame).unwrap();
    assert_eq!(got, vec![vec![[1.0, 0.0], [2.0, 1.0]]]);
}

#[test]
fn pieces_end_to_end_close_outlines() {
    // A triangle, one piece against the others' direction, the ends a
    // tenth of a micrometre apart; and a piece that closes nothing.
    // The slanted side is one edge of two pieces.
    let got = outlines(vec![
        vec![vec![[0.0, 0.0], [1.0, 0.0]]],
        vec![
            vec![[0.0, 1.0], [0.5, 0.5]],
            vec![[0.5, 0.5], [1.0, 0.0 + 1e-7]],
        ],
        vec![vec![[0.0, 1.0], [0.0, 0.0]]],
        vec![vec![[5.0, 5.0], [6.0, 5.0]]],
    ]);
    assert_eq!(got.len(), 1, "{got:?}");
    let o = &got[0];
    assert_eq!(o.pieces.len(), 4);
    let mut runs = o.runs.clone();
    runs.sort_unstable();
    assert_eq!(runs, vec![1, 1, 2]);
    for i in 0..4 {
        assert_eq!(*o.pieces[i].last().unwrap(), o.pieces[(i + 1) % 4][0]);
    }
}

#[test]
fn the_files_letters_become_the_texts_own_outlines() {
    let t = number();
    let font = installed(&t.text);
    let contours = installed_contours(&t, &font, &none(), &none()).unwrap();
    assert_eq!(contours.len(), 4);
    let file = file_outlines(&contours);
    // Each contour finds its file outline, the plate's rim none; the 3's
    // shoulder lies beyond the import's 0.01 mm.
    let found = counterparts(&contours, &file, near(t.height)).unwrap();
    let worst = found.iter().map(|(_, d)| *d).fold(0.0, f64::max);
    assert!(worst > 0.01 && worst < 0.03, "{worst}");
    assert!(found.iter().all(|(i, _)| *i != 0), "{found:?}");
    let matched = Matched {
        contours: &contours,
        outlines: found.iter().map(|(i, _)| &file[*i]).collect(),
    };
    let own = own_outlines(&t, &font, &matched, &none(), &none(), 0.001).unwrap();
    assert!(own.own);
    assert_eq!((own.text.as_str(), own.font.as_str()), ("38", "Plates"));
    // Laid out from them (the font installed), the text is the file's
    // letters: the 8's extent 1.6 µm wider moves the centred text by
    // 0.8 µm at most.
    let mut with = t.clone();
    with.glyphs = Some(own);
    let stored = text::stored_glyphs(&with, &font).expect("the text's own outlines");
    let laid = text::layout(&with, &stored, &none(), &none()).unwrap();
    for (c, outline) in contours.iter().zip(&matched.outlines) {
        let again = laid.contours.iter().find(|a| a.id == c.id).unwrap();
        let points: Vec<[f64; 2]> = again.parts.iter().flat_map(curve_points).collect();
        for p in outline.pieces.iter().flatten() {
            let nearest = points
                .iter()
                .map(|q| dist(*p, *q))
                .fold(f64::INFINITY, f64::min);
            // Half the 8's 1.6 µm (0.0016 mm) of extra width.
            assert!(
                nearest <= 0.0008 + 1e-9,
                "{:?}: {p:?} is {nearest} off",
                c.id
            );
        }
        // Each in the installed contour's direction.
        let a = turning(&[c.parts.iter().flat_map(curve_points).collect()]);
        let b = turning(&[points]);
        assert_eq!(a > 0.0, b > 0.0, "{:?}", c.id);
    }
    // The 3's shoulder is one curve of the text: the runs come with the
    // outlines, and the layout joins the run's two pieces into one
    // B-spline through the same control points.
    let own = with.glyphs.as_ref().unwrap();
    assert_eq!(own.glyphs[0].runs, vec![vec![1, 1, 2, 1, 1]]);
    let mut joined = laid.clone();
    text::join_runs(&mut joined, own);
    let three = joined
        .contours
        .iter()
        .find(|c| {
            matches!(
                c.id,
                mitcad_model::topo::CurveId::Glyph {
                    glyph: 0,
                    contour: 0,
                    ..
                }
            )
        })
        .unwrap();
    assert_eq!(three.parts.len(), 5);
    let Curve2::Nurbs(shoulder) = &three.parts[2] else {
        panic!("{:?}", three.parts[2]);
    };
    assert_eq!((shoulder.degree, shoulder.control.len()), (3, 7));
}

#[test]
fn letters_the_file_does_not_have_all_of_leave_the_text_as_it_is() {
    let t = number();
    let font = installed(&t.text);
    let contours = installed_contours(&t, &font, &none(), &none()).unwrap();
    let mut file = file_outlines(&contours);
    // The 8's upper counter is not in the section.
    let upper = contours
        .iter()
        .position(|c| {
            matches!(
                c.id,
                mitcad_model::topo::CurveId::Glyph {
                    glyph: 1,
                    contour: 2,
                    ..
                }
            )
        })
        .unwrap();
    let theirs = counterparts(&contours, &file, near(t.height)).unwrap()[upper].0;
    file.remove(theirs);
    assert!(counterparts(&contours, &file, near(t.height)).is_none());
    // Two outlines near one contour: which is the letter is not known.
    let mut file = file_outlines(&contours);
    let twin = one_edge_each(
        file[1]
            .pieces
            .iter()
            .map(|p| p.iter().map(|q| [q[0] + 0.002, q[1]]).collect())
            .collect(),
    );
    file.push(twin);
    assert!(counterparts(&contours, &file, near(t.height)).is_none());
}

#[test]
fn letters_within_the_tolerance_are_the_installed_fonts() {
    let t = number();
    let font = installed(&t.text);
    let contours = installed_contours(&t, &font, &none(), &none()).unwrap();
    // The installed letters as they are, the section's edges a tenth of a
    // micrometre off.
    let file: Vec<Outline> = contours
        .iter()
        .map(|c| {
            one_edge_each(
                pieces_of(c)
                    .into_iter()
                    .map(|p| p.into_iter().map(|q| [q[0] + 1e-7, q[1]]).collect())
                    .collect(),
            )
        })
        .collect();
    let found = counterparts(&contours, &file, near(t.height)).unwrap();
    let worst = found.iter().map(|(_, d)| *d).fold(0.0, f64::max);
    assert!(worst < 1e-6, "{worst}");
}

#[test]
fn a_text_on_a_path_takes_its_letters_too() {
    // The same number along an arc of radius 20 mm about (0, -20).
    let mut value = serde_json::to_value(number()).unwrap();
    value["path"] = serde_json::json!({"curve": "c1"});
    value.as_object_mut().unwrap().remove("valign");
    let t: SketchText = serde_json::from_value(value).unwrap();
    let curves = BTreeMap::from([(
        mitcad_model::EntityUid(1),
        Curve2::Arc {
            center: [0.0, -20.0],
            radius: 20.0,
            start: 0.5,
            end: 2.5,
        },
    )]);
    let font = installed(&t.text);
    let contours = installed_contours(&t, &font, &none(), &curves).unwrap();
    let file = file_outlines(&contours);
    let found = counterparts(&contours, &file, near(t.height)).unwrap();
    let matched = Matched {
        contours: &contours,
        outlines: found.iter().map(|(i, _)| &file[*i]).collect(),
    };
    let own = own_outlines(&t, &font, &matched, &none(), &curves, 1e-6).unwrap();
    // Along a path the letters are placed by their advances, not by their
    // extent: exactly the file's.
    let mut with = t.clone();
    with.glyphs = Some(own);
    let stored = text::stored_glyphs(&with, &font).unwrap();
    let laid = text::layout(&with, &stored, &none(), &curves).unwrap();
    for (c, outline) in contours.iter().zip(&matched.outlines) {
        let again = laid.contours.iter().find(|a| a.id == c.id).unwrap();
        let points: Vec<[f64; 2]> = again.parts.iter().flat_map(curve_points).collect();
        for p in outline.pieces.iter().flatten() {
            let nearest = points
                .iter()
                .map(|q| dist(*p, *q))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 1e-9, "{:?}: {p:?} is {nearest} off", c.id);
        }
    }
}

#[test]
fn the_letters_are_looked_for_where_the_extrusion_starts_and_ends() {
    // Joined from the sketch's plane 1 mm (0.1 cm) up.
    let one: mitcad_dump::ExtrudeDetail = serde_json::from_value(serde_json::json!({
        "operation": "JoinFeatureOperation",
        "extentOne": {"_type": "DistanceExtentDefinition",
                      "distance": {"kind": "parameter", "name": "d185", "value": 0.1}}
    }))
    .unwrap();
    let got = letter_planes(&one, None);
    assert_eq!(got.len(), 3, "{got:?}");
    for (g, w) in got.iter().zip([0.0, 1.0, -1.0]) {
        assert!((g - w).abs() < 1e-9, "{got:?}");
    }
    // The reported plates' numbers: started from the plate's top face,
    // 1.5 mm off the sketch's plane, whose plane the plates' material
    // crosses: the letters stand as edges only on the plate's top and in
    // the plane of their own tops.
    let got = letter_planes(&one, Some(1.5));
    let want = [0.0, 1.5, 2.5, 0.5];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-9, "{got:?}");
    }
    // Started 0.5 mm off the sketch's plane, two sides.
    let two: mitcad_dump::ExtrudeDetail = serde_json::from_value(serde_json::json!({
        "startExtent": {"_type": "OffsetStartDefinition",
                        "offset": {"kind": "parameter", "name": "d1", "value": 0.05}},
        "extentOne": {"_type": "DistanceExtentDefinition",
                      "distance": {"kind": "parameter", "name": "d2", "value": 0.1}},
        "extentTwo": {"_type": "DistanceExtentDefinition",
                      "distance": {"kind": "parameter", "name": "d3", "value": 0.05}}
    }))
    .unwrap();
    let got = letter_planes(&two, None);
    let want = [0.0, 0.5, 1.5, -0.5, 1.0];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-9, "{got:?}");
    }
}

#[test]
fn the_edges_in_the_letters_plane_make_their_outlines() {
    // A plate 2 mm thick on the sketch's plane and a letter on its top: a
    // triangle whose slanted side is one B-spline edge of two cubic spans
    // (a double knot), its sides up to its top 0.5 mm higher.
    let line = |a: [f64; 3], b: [f64; 3]| Curve3::Line { start: a, end: b };
    let at = |x: f64, y: f64, z: f64| [x, y, z];
    let mut edges = Vec::new();
    for z in [0.0, 2.0] {
        edges.extend([
            line(at(0.0, 0.0, z), at(10.0, 0.0, z)),
            line(at(10.0, 0.0, z), at(10.0, 10.0, z)),
            line(at(10.0, 10.0, z), at(0.0, 10.0, z)),
            line(at(0.0, 10.0, z), at(0.0, 0.0, z)),
        ]);
    }
    let slant = |z: f64| Curve3::BSpline {
        degree: 3,
        poles: vec![
            at(5.0, 2.0, z),
            at(5.5, 3.0, z),
            at(6.0, 4.0, z),
            at(6.5, 5.0, z),
            at(5.0, 6.0, z),
            at(3.0, 4.0, z),
        ],
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0],
    };
    for z in [2.0, 2.5] {
        edges.extend([slant(z), line(at(3.0, 4.0, z), at(5.0, 2.0, z))]);
    }
    // The letter's vertical edges and a circle in another plane.
    edges.push(line(at(5.0, 2.0, 2.0), at(5.0, 2.0, 2.5)));
    edges.push(Curve3::Conic {
        center: at(8.0, 8.0, 1.0),
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 0.5,
        minor: 0.5,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    });
    let frame = SketchFrame::XY;
    // The plate's top: its rim and the letter's footprint.
    let top = plane_outlines(&edges, &frame, 2.0);
    assert_eq!(top.len(), 2, "{top:?}");
    let letter = top
        .iter()
        .find(|o| o.pieces.len() == 3)
        .expect("the letter");
    let mut runs = letter.runs.clone();
    runs.sort_unstable();
    assert_eq!(runs, vec![1, 2]);
    // The letter's top alone; the sketch's plane has the plate's bottom.
    assert_eq!(plane_outlines(&edges, &frame, 2.5).len(), 1);
    let bottom = plane_outlines(&edges, &frame, 0.0);
    assert_eq!(bottom.len(), 1);
    assert_eq!(bottom[0].runs, vec![1, 1, 1, 1]);
    // Between the planes there are no edges.
    assert!(plane_outlines(&edges, &frame, 1.0).is_empty());
}

/// A substitute font (mitcad#5030): the font the text asks for is not
/// installed, and the bundled one draws "38" otherwise: narrower letters
/// (advance 0.5 em against the file's 0.6), the 3 a plain box and the 8's
/// counters of other sizes, listed upper first.
fn substitute(content: &str) -> FontGlyphs {
    let square = |l: f64, b: f64, r: f64, t: f64, ccw: bool| {
        let mut c = [[l, b], [r, b], [r, t], [l, t]];
        if !ccw {
            c.reverse();
        }
        (0..4)
            .map(|i| vec![c[i], c[(i + 1) % 4]])
            .collect::<Vec<_>>()
    };
    let three = vec![square(0.05, 0.0, 0.45, 0.7, true)];
    let eight = vec![
        square(0.05, 0.0, 0.45, 0.7, true),
        square(0.15, 0.42, 0.35, 0.6, false),
        square(0.15, 0.08, 0.35, 0.3, false),
    ];
    FontGlyphs {
        family: "Bundled".into(),
        fallback: true,
        ascender: 0.9,
        descender: -0.2,
        cap_height: 0.7,
        line_spacing: 1.2,
        glyphs: content
            .chars()
            .map(|c| Glyph {
                advance: 0.5,
                contours: match c {
                    '3' => three.clone(),
                    '8' => eight.clone(),
                    _ => Vec::new(),
                },
            })
            .collect(),
    }
}

/// The plate's number along an arc of radius 20 mm about (0, -20), as
/// `a_text_on_a_path_takes_its_letters_too` has it.
fn number_on_arc() -> (SketchText, BTreeMap<mitcad_model::EntityUid, Curve2>) {
    let mut value = serde_json::to_value(number()).unwrap();
    value["path"] = serde_json::json!({"curve": "c1"});
    value.as_object_mut().unwrap().remove("valign");
    let t: SketchText = serde_json::from_value(value).unwrap();
    let curves = BTreeMap::from([(
        mitcad_model::EntityUid(1),
        Curve2::Arc {
            center: [0.0, -20.0],
            radius: 20.0,
            start: 0.5,
            end: 2.5,
        },
    )]);
    (t, curves)
}

/// The glyph and contour numbers of a placed contour.
fn glyph_contour(c: &PlacedContour) -> (u32, u32) {
    let mitcad_model::topo::CurveId::Glyph { glyph, contour, .. } = c.id else {
        panic!("{:?}", c.id);
    };
    (glyph, contour)
}

#[test]
fn a_text_whose_font_is_not_installed_takes_the_files_letters_in_order() {
    let (t, curves) = number_on_arc();
    // The file's letters: the font the file was made with ("Plates"),
    // listed backwards, with the plate's rim far round them.
    let theirs = installed_contours(&t, &installed(&t.text), &none(), &curves).unwrap();
    let mut file: Vec<Outline> = theirs.iter().map(|c| one_edge_each(pieces_of(c))).collect();
    file.push(one_edge_each(vec![
        vec![[-60.0, -60.0], [60.0, -60.0]],
        vec![[60.0, -60.0], [60.0, 60.0]],
        vec![[60.0, 60.0], [-60.0, 60.0]],
        vec![[-60.0, 60.0], [-60.0, -60.0]],
    ]));
    file.reverse();
    // (The rim is the first outline, the file's letters follow backwards.)
    let file_id = |i: usize| glyph_contour(&theirs[theirs.len() - i]);
    // The substitute font lays the letters out elsewhere: none of the
    // file's outlines lies near its contours.
    let font = substitute(&t.text);
    let contours = installed_contours(&t, &font, &none(), &curves).unwrap();
    assert_eq!(contours.len(), 4);
    assert!(counterparts(&contours, &file, near(t.height)).is_none());
    // In their order along the text each contour finds the file's of the
    // same glyph, the 8's counters each by its place (upper and lower).
    let found = in_order_counterparts(&contours, &file, t.height).expect("the file's letters");
    for (c, (i, _)) in contours.iter().zip(&found) {
        let (glyph, contour) = glyph_contour(c);
        let expected = match (glyph, contour) {
            (1, 1) => (1, 2),
            (1, 2) => (1, 1),
            other => other,
        };
        assert_eq!(file_id(*i), expected, "{:?}", c.id);
    }
    // In the substitute glyphs' frames the text laid out again is the
    // file's letters exactly.
    let matched = Matched {
        contours: &contours,
        outlines: found.iter().map(|(i, _)| &file[*i]).collect(),
    };
    let own = own_outlines(&t, &font, &matched, &none(), &curves, 1e-6).unwrap();
    assert!(own.own);
    assert_eq!(own.font, t.font);
    let mut with = t.clone();
    with.glyphs = Some(own);
    let stored = text::stored_glyphs(&with, &font).expect("the text's own outlines");
    let laid = text::layout(&with, &stored, &none(), &curves).unwrap();
    for (c, outline) in contours.iter().zip(&matched.outlines) {
        let again = laid.contours.iter().find(|a| a.id == c.id).unwrap();
        let points: Vec<[f64; 2]> = again.parts.iter().flat_map(curve_points).collect();
        for p in outline.pieces.iter().flatten() {
            let nearest = points
                .iter()
                .map(|q| dist(*p, *q))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 1e-9, "{:?}: {p:?} is {nearest} off", c.id);
        }
    }
}

#[test]
fn letters_of_a_substitute_font_the_file_does_not_have_all_of_stay_as_they_are() {
    let (t, curves) = number_on_arc();
    let theirs = installed_contours(&t, &installed(&t.text), &none(), &curves).unwrap();
    let font = substitute(&t.text);
    let contours = installed_contours(&t, &font, &none(), &curves).unwrap();
    // The 8's upper counter is not in the section: the 8 has one counter
    // where the substitute's has two.
    let file: Vec<Outline> = theirs
        .iter()
        .filter(|c| glyph_contour(c) != (1, 2))
        .map(|c| one_edge_each(pieces_of(c)))
        .collect();
    assert!(in_order_counterparts(&contours, &file, t.height).is_none());
    // A letter more than the text has (another outline beside it).
    let mut file: Vec<Outline> = theirs.iter().map(|c| one_edge_each(pieces_of(c))).collect();
    let shifted: Vec<Piece> = pieces_of(&theirs[0])
        .into_iter()
        .map(|p| p.into_iter().map(|q| [q[0], q[1] + 4.0]).collect())
        .collect();
    file.push(one_edge_each(shifted));
    assert!(in_order_counterparts(&contours, &file, t.height).is_none());
    // A letter far smaller than the substitute's is no counterpart.
    let file: Vec<Outline> = theirs
        .iter()
        .map(|c| {
            let pieces = pieces_of(c);
            if glyph_contour(c) != (0, 0) {
                return one_edge_each(pieces);
            }
            let m = middle(&pieces.iter().flatten().copied().collect::<Vec<_>>());
            one_edge_each(
                pieces
                    .into_iter()
                    .map(|p| {
                        p.into_iter()
                            .map(|q| [m[0] + (q[0] - m[0]) * 0.3, m[1] + (q[1] - m[1]) * 0.3])
                            .collect()
                    })
                    .collect(),
            )
        })
        .collect();
    assert!(in_order_counterparts(&contours, &file, t.height).is_none());
}

#[test]
fn places_along_a_line_of_glyph_middles_order_the_letters() {
    let line = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    // Before the start, on the first and second segments, past the end.
    assert!((along([-0.5, 0.1], &line) + 0.5).abs() < 1e-12);
    assert!((along([0.4, -0.2], &line) - 0.4).abs() < 1e-12);
    assert!((along([1.2, 0.5], &line) - 1.5).abs() < 1e-12);
    assert!((along([1.0, 1.75], &line) - 2.75).abs() < 1e-12);
    // Places in a group: the order of the least sum of distances.
    let ours = [[0.0, 1.0], [0.0, -1.0]];
    let theirs = [[5.0, -0.8], [5.0, 1.2]];
    assert_eq!(
        by_places(&ours, [0.0, 0.0], &theirs, [5.0, 0.0]),
        Some(vec![1, 0])
    );
    assert_eq!(by_places(&ours, [0.0, 0.0], &theirs[..1], [5.0, 0.0]), None);
    assert_eq!(by_places(&[], [0.0, 0.0], &[], [0.0, 0.0]), Some(vec![]));
}
