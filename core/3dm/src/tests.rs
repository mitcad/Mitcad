// SPDX-License-Identifier: MIT
//! The reader and the conversion on the sample model ([`testfile`]) and,
//! when `MITCAD_3DM_CORPUS` names a folder, on the `.3dm` files in it.

use crate::convert::{self, Converted};
use crate::geom::{Curve, Geometry};
use crate::model::ColorSource;
use crate::nurbs::Spline;
use crate::testfile;
use crate::{File3dm, archive};
use mitcad_asm::brep::{self, Body};
use mitcad_vec3::{add, cross, dot, norm, scale, sub};

fn sample() -> File3dm {
    File3dm::read(&testfile::sample()).expect("the sample reads")
}

fn object<'a>(file: &'a File3dm, name: &str) -> &'a Geometry {
    &file
        .objects
        .iter()
        .find(|o| o.attributes.name == name)
        .unwrap_or_else(|| panic!("an object named {name}"))
        .geometry
}

/// The start vertex of a coedge.
fn start(body: &Body, c: brep::Coedge) -> usize {
    let v = body.edges[c.edge].vertices;
    if c.forward { v[0] } else { v[1] }
}

fn end(body: &Body, c: brep::Coedge) -> usize {
    let v = body.edges[c.edge].vertices;
    if c.forward { v[1] } else { v[0] }
}

/// Every loop closes; the body is a closed solid by its own check.
fn assert_closed(c: &Converted) {
    assert!(c.issues.is_empty(), "{:?}", c.issues);
    let body = &c.body;
    for (fi, f) in body.faces.iter().enumerate() {
        for lp in &f.loops {
            for k in 0..lp.len() {
                assert_eq!(
                    end(body, lp[k]),
                    start(body, lp[(k + 1) % lp.len()]),
                    "face {fi}: its loop is not a chain"
                );
            }
        }
    }
    let check = body.check(1e-6);
    assert_eq!(check.free_edges, 0, "{check:?}");
    assert_eq!(check.unpaired_coedges, 0, "{check:?}");
    assert_eq!(check.vertex_mismatches, 0, "{check:?}");
    assert!(body.is_solid(), "not a solid");
}

/// A planar face's outward normal (its plane's, turned by `reversed`).
fn plane_normal(body: &Body, f: &brep::Face) -> Option<[f64; 3]> {
    match &body.surfaces[f.surface] {
        brep::Surface::Plane { normal, .. } => Some(if f.reversed {
            scale(*normal, -1.0)
        } else {
            *normal
        }),
        _ => None,
    }
}

/// The outer loop's area about the face's normal, from its vertices.
fn loop_area(body: &Body, lp: &[brep::Coedge], n: [f64; 3]) -> f64 {
    let pts: Vec<[f64; 3]> = lp
        .iter()
        .map(|&c| body.vertices[start(body, c)].point)
        .collect();
    let mut a = [0.0; 3];
    for k in 0..pts.len() {
        a = add(a, cross(pts[k], pts[(k + 1) % pts.len()]));
    }
    dot(a, n) / 2.0
}

#[test]
fn reads_the_header_settings_and_layers() {
    let file = sample();
    assert_eq!(file.version, 70);
    assert_eq!(file.writer, 2_382_395_020);
    assert_eq!(file.application, "MitCad test file");
    assert_eq!(file.units.name, "centimeters");
    assert_eq!(file.units.mm, 10.0);
    assert_eq!(file.units.symbol(), Some("cm"));
    assert_eq!(file.tolerance, 0.001);
    let names: Vec<&str> = file.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Default", "Solids", "Meshes"]);
    assert_eq!(file.layer_path(1), "Solids");
    assert_eq!(file.layers[1].color, 0x0000_00FF);
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    assert!(file.warnings.is_empty(), "{:?}", file.warnings);
    assert_eq!(file.objects.len(), 9);
    assert_eq!(file.definitions.len(), 1);
    assert_eq!(file.definitions[0].name, "Bolt");
    assert_eq!(
        file.definitions[0].objects,
        [testfile::record_id("bolt head")]
    );
}

#[test]
fn reads_the_attributes() {
    let file = sample();
    let cyl = file
        .objects
        .iter()
        .find(|o| o.attributes.name == "cylinder")
        .expect("the cylinder");
    assert_eq!(cyl.attributes.layer, 1);
    assert_eq!(cyl.attributes.color_source, ColorSource::Object);
    assert_eq!(file.object_color(&cyl.attributes, None), Some(0x0000_FFFF));
    let b = file
        .objects
        .iter()
        .find(|o| o.attributes.name == "box")
        .expect("the box");
    assert_eq!(file.object_color(&b.attributes, None), Some(0x0000_00FF));
    let head = file
        .objects
        .iter()
        .find(|o| o.attributes.name == "bolt head")
        .expect("the bolt head");
    assert_eq!(head.attributes.mode, 3);
    assert_eq!(head.attributes.id, testfile::record_id("bolt head"));
}

#[test]
fn a_damaged_file_is_read_as_far_as_it_goes() {
    let data = testfile::sample();
    // Cut short in the object table: the objects before the cut, and a
    // warning.
    let cut = File3dm::read(&data[..data.len() - 300]).expect("the start reads");
    assert!(cut.objects.len() < 9);
    assert!(
        cut.warnings
            .iter()
            .any(|w| w.0.contains("the object table ends early")),
        "{:?}",
        cut.warnings
    );
    assert_words_only(&cut);
    // Any byte changed: an error, a failed object or other values, never a
    // panic, in the reader or in the conversion of what it read.
    for at in (40..data.len()).step_by(7) {
        let mut d = data.clone();
        d[at] ^= 0xA5;
        if let Ok(file) = File3dm::read(&d) {
            assert_words_only(&file);
            convert_all(&file);
        }
    }
    assert!(File3dm::read(b"not a model").is_err());
}

/// The words of the file's warnings and failed objects, which a person
/// reads in the import report, hold no place: no offsets, byte counts,
/// typecodes or class ids (docs/ui-conventions.md, "What a message
/// says"); those are in the detail.
fn assert_words_only(file: &File3dm) {
    let words = file
        .warnings
        .iter()
        .chain(file.failed.iter().map(|f| &f.error))
        .map(|e| e.0.as_str());
    for w in words {
        // A typecode or a class id: a run of 8 hexadecimal digits or more.
        let hex = w
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t.len() >= 8 && t.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(
            !w.contains("offset") && !w.contains(" bytes") && !hex,
            "a place in a warning's words: {w}"
        );
    }
}

/// Every object of the file converted as the import converts it (no
/// OCCT): B-reps and their render meshes, extrusions, surfaces, meshes and
/// curves.
fn convert_all(file: &File3dm) {
    let s = file.units.mm;
    for o in &file.objects {
        match &o.geometry {
            Geometry::Brep(b) => {
                let _ = convert::brep_body(b, s);
                let _ = convert::render_mesh(b).map(|m| m.triangles());
            }
            Geometry::Extrusion(e) => {
                let _ = convert::extrusion_body(e, s);
            }
            Geometry::Surface(srf) => {
                let _ = convert::surface_body(srf, s);
            }
            Geometry::Mesh(m) => {
                let _ = m.triangles();
            }
            Geometry::Curve(c) => {
                let _ = convert::to_spline(c).map(|spline| spline.to_brep(s));
            }
            Geometry::SubD(d) => {
                let _ = crate::subd::subd_cage(d, s);
            }
            Geometry::Instance(_) | Geometry::Other(_) => {}
        }
    }
}

/// The models of the test writer cut short at every length, and with
/// bytes overwritten by values that make lengths and counts large, and
/// floats not numbers: each is read as far as it goes or refused, and
/// what is read converts, without a panic (the reader gets untrusted
/// files).
#[test]
fn cut_short_and_damaged_models_never_panic() {
    for data in [
        testfile::sample(),
        testfile::block_in_itself(),
        testfile::subd(80),
        testfile::pole_faces(),
    ] {
        for len in (0..data.len()).step_by(3) {
            if let Ok(file) = File3dm::read(&data[..len]) {
                assert_words_only(&file);
                convert_all(&file);
            }
        }
        for at in (32..data.len()).step_by(5) {
            for value in [0xFF_u8, 0x7F, 0x80, 0x00] {
                let mut d = data.clone();
                d[at] = value;
                if let Ok(file) = File3dm::read(&d) {
                    assert_words_only(&file);
                    convert_all(&file);
                }
            }
            // Eight bytes at once: an i64 length, an f64 (NaN, infinity).
            for word in [u64::MAX, 0x7FF8_0000_0000_0000, 0x7FF0_0000_0000_0000] {
                if at + 8 <= data.len() {
                    let mut d = data.clone();
                    d[at..at + 8].copy_from_slice(&word.to_le_bytes());
                    if let Ok(file) = File3dm::read(&d) {
                        assert_words_only(&file);
                        convert_all(&file);
                    }
                }
            }
        }
    }
}

/// A curve written alone (a class chunk), read back.
fn read_back(c: &testfile::C) -> Result<Curve, archive::Error> {
    let mut w = testfile::Writer::default();
    testfile::write_curve(&mut w, c);
    let mut r = archive::Reader::new(&w.buf, 70);
    crate::geom::read_curve_object(&mut r).map(|c| c.expect("a curve"))
}

/// Polycurves nested 100 deep are refused where the chunks nest deeper
/// than the reader takes, instead of recursing without end.
#[test]
fn deeply_nested_curves_are_refused() {
    let mut c = testfile::C::Line([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0]);
    for _ in 0..100 {
        c = testfile::C::Poly(vec![c], vec![0.0, 1.0]);
    }
    let e = read_back(&c).expect_err("refused");
    assert!(e.0.contains("nested"), "{e}");
    // Ten deep is read.
    let mut c = testfile::C::Line([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0]);
    for _ in 0..10 {
        c = testfile::C::Poly(vec![c], vec![0.0, 1.0]);
    }
    assert!(matches!(read_back(&c), Ok(Curve::Poly { .. })));
}

/// Values the B-spline code relies on are checked as they are read: an
/// arc of more than a full turn (its spans would be counted in the
/// billions), knots that decrease or repeat more often than the degree,
/// an order OCCT does not take, polycurve parameters that do not
/// increase.
#[test]
fn invalid_curves_are_refused() {
    let arc = |angles: [f64; 2], domain: [f64; 2]| {
        testfile::C::Arc(
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            angles,
            domain,
        )
    };
    assert!(read_back(&arc([0.0, std::f64::consts::PI], [0.0, 1.0])).is_ok());
    assert!(read_back(&arc([0.0, 1e300], [0.0, 1.0])).is_err());
    assert!(read_back(&arc([0.0, f64::NAN], [0.0, 1.0])).is_err());
    assert!(read_back(&arc([1.0, 0.0], [0.0, 1.0])).is_err());
    assert!(read_back(&arc([0.0, 1.0], [1.0, 1.0])).is_err());
    let points = vec![[0.0; 3], [1.0, 1.0, 0.0], [2.0, 1.0, 0.0], [3.0, 0.0, 0.0]];
    let nurbs = |order: usize, knots: Vec<f64>, cvs: Vec<[f64; 3]>| {
        read_back(&testfile::C::Nurbs(order, knots, cvs))
    };
    assert!(nurbs(4, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], points.clone()).is_ok());
    assert!(nurbs(4, vec![0.0, 0.0, 0.0, 1.0, 0.5, 1.0], points.clone()).is_err());
    assert!(nurbs(4, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0], points.clone()).is_err());
    assert!(nurbs(4, vec![0.0; 6], points.clone()).is_err());
    assert!(
        nurbs(
            4,
            vec![0.0, 0.0, 0.0, f64::INFINITY, 1.0, 1.0],
            points.clone()
        )
        .is_err()
    );
    let many: Vec<[f64; 3]> = (0..30).map(|i| [f64::from(i), 0.0, 0.0]).collect();
    let knots: Vec<f64> = (0..28 + 30 - 2).map(f64::from).collect();
    assert!(nurbs(28, knots, many).is_err());
    let line = testfile::C::Line([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0]);
    let poly =
        |params: Vec<f64>| read_back(&testfile::C::Poly(vec![line.clone(), line.clone()], params));
    assert!(poly(vec![0.0, 1.0, 2.0]).is_ok());
    assert!(poly(vec![0.0, 2.0, 1.0]).is_err());
    assert!(poly(vec![0.0, 1.0]).is_err());
    assert!(read_back(&testfile::C::Poly(Vec::new(), vec![0.0])).is_err());
}

/// The file's own normal of a face whose outer loop runs along lines
/// (twice its area): the loop's sense by the vertices of its trims
/// (counterclockwise about the surface's normal in the format), turned
/// round where the face is reversed. It does not depend on how the
/// surface's frame or extents are read. None for a face whose outer loop
/// has a curved edge or no area.
fn straight_file_normal(b: &crate::geom::Brep, f: &crate::geom::BrepFace) -> Option<[f64; 3]> {
    use crate::geom::LoopType;
    let lp = f
        .loops
        .iter()
        .filter_map(|&l| b.loops.get(usize::try_from(l).ok()?))
        .find(|lp| lp.kind == LoopType::Outer)?;
    let mut n = [0.0; 3];
    let mut reach: f64 = 0.0;
    for &ti in &lp.trims {
        let t = b.trims.get(usize::try_from(ti).ok()?)?;
        let e = b.edges.get(usize::try_from(t.edge).ok()?)?;
        let curve = b.curves.get(usize::try_from(e.curve).ok()?)?.as_deref()?;
        if !matches!(curve, Curve::Line { .. }) {
            return None;
        }
        let p = b.vertices.get(usize::try_from(t.vertices[0]).ok()?)?.point;
        let q = b.vertices.get(usize::try_from(t.vertices[1]).ok()?)?.point;
        n = add(n, cross(p, q));
        reach = reach.max(norm(p)).max(norm(q));
    }
    if norm(n) <= 1e-9 * (1.0 + reach * reach) {
        return None;
    }
    Some(if f.reversed { scale(n, -1.0) } else { n })
}

/// A plane surface drawn facing up comes in facing up in each of the
/// forms the file may keep it in (mitcad#1738, `testfile::plane_brep`),
/// its loop counterclockwise about its normal: the face, not only its
/// surface, says which way it faces.
#[test]
fn a_plane_surface_faces_as_the_file_means() {
    let file = File3dm::read(&testfile::plane_surfaces()).expect("it reads");
    assert_eq!(file.objects.len(), 3);
    for form in 0..3 {
        let Geometry::Brep(b) = object(&file, &format!("sheet {form}")) else {
            panic!("a B-rep")
        };
        let means = straight_file_normal(b, &b.faces[0]).expect("a straight loop");
        assert!(means[2] > 0.0, "form {form}: the file's face faces down");
        let c = convert::brep_body(b, file.units.mm);
        assert!(c.issues.is_empty(), "form {form}: {:?}", c.issues);
        let body = &c.body;
        assert_eq!(body.faces.len(), 1);
        let n = plane_normal(body, &body.faces[0]).expect("a plane");
        assert!(n[2] > 0.5, "form {form}: it comes in facing down ({n:?})");
        assert!(
            loop_area(body, &body.faces[0].loops[0], n) > 0.0,
            "form {form}: its loop runs clockwise about its normal"
        );
    }
}

/// An untrimmed plane surface faces along its surface's normal: its
/// plane's normal, against it where an extent runs against its domain.
#[test]
fn an_untrimmed_plane_surface_faces_along_its_surface() {
    for (extents, up) in [
        ([[0.0, 2.0], [0.0, 3.0]], true),
        ([[2.0, 0.0], [0.0, 3.0]], false),
        ([[2.0, 0.0], [3.0, 0.0]], true),
    ] {
        let srf = crate::geom::Surface::Plane {
            plane: crate::geom::Plane {
                origin: [0.0; 3],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
                z: [0.0, 0.0, 1.0],
            },
            domain: [[0.0, 1.0], [0.0, 1.0]],
            extents,
        };
        let c = convert::surface_body(&srf, 10.0).expect("it converts");
        let body = &c.body;
        let n = plane_normal(body, &body.faces[0]).expect("a plane");
        assert_eq!(n[2] > 0.0, up, "extents {extents:?}: {n:?}");
        assert!(
            loop_area(body, &body.faces[0].loops[0], n) > 0.0,
            "extents {extents:?}: its loop runs clockwise about its normal"
        );
        let check = body.check(1e-6);
        assert_eq!(check.vertex_mismatches, 0, "{check:?}");
    }
}

#[test]
fn an_extruded_plate_with_a_hole() {
    let file = sample();
    let Geometry::Extrusion(e) = object(&file, "plate") else {
        panic!("an extrusion")
    };
    assert_eq!(e.profile_count, 2);
    assert_eq!(e.cap, [true, true]);
    let c = convert::extrusion_body(e, file.units.mm).expect("it converts");
    assert_closed(&c);
    let body = &c.body;
    // Four sides, the hole's side and two caps.
    assert_eq!(body.faces.len(), 7);
    let center = [120.0, 15.0, 2.5];
    for f in &body.faces {
        if let Some(n) = plane_normal(body, f)
            && n[2].abs() > 0.5
        {
            // A cap: outward, its outer loop counterclockwise, its hole
            // clockwise.
            let p = body.vertices[start(body, f.loops[0][0])].point;
            assert!(dot(sub(p, center), n) > 0.0);
            assert_eq!(f.loops.len(), 2);
            assert!(loop_area(body, &f.loops[0], n) > 0.0);
        }
    }
    // The hole's side faces into the hole.
    let hole = body
        .faces
        .iter()
        .find(|f| match &body.surfaces[f.surface] {
            brep::Surface::Extrusion { curve, .. } => matches!(curve, brep::Curve::Ellipse { .. }),
            _ => false,
        })
        .expect("the hole's side");
    assert!(hole.reversed);
}

#[test]
fn polycurve_edges_split_into_segments() {
    // A loop of two edges: a polycurve of a line and an arc, and a line
    // back: three neutral edges.
    let line = Curve::Line {
        from: [0.0, 0.0, 0.0],
        to: [1.0, 0.0, 0.0],
        domain: [0.0, 1.0],
    };
    let arc = Curve::Arc {
        plane: crate::geom::Plane {
            origin: [1.0, 1.0, 0.0],
            x: [0.0, -1.0, 0.0],
            y: [1.0, 0.0, 0.0],
            z: [0.0, 0.0, 1.0],
        },
        radius: 1.0,
        angles: [0.0, std::f64::consts::FRAC_PI_2],
        domain: [0.0, 1.0],
    };
    let poly = Curve::Poly {
        segments: vec![line, arc],
        params: vec![0.0, 1.0, 2.0],
    };
    let mut out = Vec::new();
    convert::pieces(&poly, 0.5, 2.0, 1.0, &mut out).expect("pieces");
    assert_eq!(out.len(), 2);
    let a = out[0].curve.eval(out[0].t[0]);
    assert!((a[0] - 0.5).abs() < 1e-12 && a[1].abs() < 1e-12);
    let b = out[1].curve.eval(out[1].t[1]);
    assert!(
        (b[0] - 2.0).abs() < 1e-12 && (b[1] - 1.0).abs() < 1e-12,
        "{b:?}"
    );
}

#[test]
fn unclamped_curves_are_clamped_in_place() {
    // A periodic-style uniform cubic: the format's knots 0..=6, 5 points.
    let cvs = vec![
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 2.0, 0.0, 1.0],
        [3.0, 2.0, 0.0, 1.0],
        [4.0, 0.0, 0.0, 1.0],
        [5.0, -1.0, 0.0, 1.0],
    ];
    let n = crate::geom::NurbsCurve {
        dim: 3,
        rational: false,
        order: 4,
        knots: vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        cvs: cvs.clone(),
    };
    // The curve before clamping, by de Boor on the full knot vector.
    let full = Spline {
        degree: 3,
        knots: crate::nurbs::full_knots(&n.knots),
        cvs,
    };
    let clamped = Spline::from_nurbs(&n);
    assert_eq!(clamped.domain(), (2.0, 4.0));
    assert_eq!(&clamped.knots[..4], &[2.0; 4]);
    for t in [2.0, 2.3, 3.0, 3.7, 4.0] {
        let (a, b) = (full.eval(t), clamped.eval(t));
        assert!(norm(sub(a, b)) < 1e-12, "at {t}: {a:?} and {b:?}");
    }
    let b = clamped.to_brep(1.0);
    assert!(b.is_valid());
}

#[test]
fn polycurves_join_with_raised_degrees() {
    let arc = Spline::arc(
        &crate::geom::Plane {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            z: [0.0, 0.0, 1.0],
        },
        2.0,
        [0.0, std::f64::consts::PI],
        [0.0, 1.0],
    );
    for t in [0.0, 0.25, 0.6, 1.0] {
        assert!((norm(arc.eval(t)) - 2.0).abs() < 1e-12);
    }
    let line = Spline::line([-2.0, 0.0, 0.0], [-2.0, -3.0, 0.0], 0.0, 3.0);
    let joined = Spline::join(vec![arc.clone(), line]).expect("joined");
    assert_eq!(joined.degree, 2);
    assert!(joined.to_brep(1.0).is_valid());
    // The arc's half still lies on the circle, the line's on the line.
    for t in [0.1, 0.5, 0.9] {
        assert!((norm(joined.eval(t)) - 2.0).abs() < 1e-12);
    }
    let p = joined.eval(2.5);
    assert!((p[0] + 2.0).abs() < 1e-12 && p[1] < 0.0);
    let elevated = arc.elevated(1);
    for t in [0.0, 0.3, 0.8] {
        assert!(norm(sub(elevated.eval(t), arc.eval(t))) < 1e-12);
    }
}

/// A block definition of format version 8 keeps its id and name in a
/// chunk of another typecode, as flagged fields; it reads as the older
/// form does.
#[test]
fn a_version_8_block_definition_reads() {
    let file = File3dm::read(&testfile::sample_v8_block()).expect("it reads");
    assert!(file.warnings.is_empty(), "{:?}", file.warnings);
    assert_eq!(file.definitions.len(), 1);
    assert_eq!(file.definitions[0].id, testfile::BOLT);
    assert_eq!(file.definitions[0].name, "Bolt");
    assert_eq!(
        file.definitions[0].objects,
        [testfile::record_id("bolt head")]
    );
}

/// A sphere as files keep it: a half circle turned about the axis, one
/// face whose loop is its seam from pole to pole and back with a singular
/// trim at each pole. It is all of its surface: one face without loops on
/// the exact B-spline of the revolution, whose edge poles are the
/// sphere's poles and whose first column is the half circle.
#[test]
fn a_sphere_is_its_whole_surface() {
    use crate::geom::{
        Brep, BrepEdge, BrepFace, BrepLoop, BrepTrim, BrepVertex, LoopType, Plane, Surface,
        TrimType,
    };
    let pi = std::f64::consts::PI;
    let r = 2.0;
    let arc = Curve::Arc {
        plane: Plane {
            origin: [0.0; 3],
            x: [0.0, 0.0, -1.0],
            y: [1.0, 0.0, 0.0],
            z: [0.0, -1.0, 0.0],
        },
        radius: r,
        angles: [0.0, pi],
        domain: [0.0, pi * r],
    };
    let trim = |edge: i32, vertices: [i32; 2], reversed_3d: bool, kind: TrimType| BrepTrim {
        edge,
        vertices,
        reversed_3d,
        kind,
        face_loop: 0,
    };
    let b = Brep {
        curves: vec![Some(Box::new(arc.clone()))],
        surfaces: vec![Some(Box::new(Surface::Revolution {
            axis: [[0.0; 3], [0.0, 0.0, 1.0]],
            angles: [0.0, 2.0 * pi],
            transposed: false,
            curve: Box::new(arc),
        }))],
        vertices: vec![
            BrepVertex {
                point: [0.0, 0.0, -r],
                tolerance: 0.0,
            },
            BrepVertex {
                point: [0.0, 0.0, r],
                tolerance: 0.0,
            },
        ],
        edges: vec![BrepEdge {
            curve: 0,
            reversed: false,
            proxy: [0.0, pi * r],
            vertices: [0, 1],
            tolerance: 0.0,
        }],
        trims: vec![
            trim(-1, [0, 0], false, TrimType::Singular),
            trim(0, [0, 1], false, TrimType::Seam),
            trim(-1, [1, 1], false, TrimType::Singular),
            trim(0, [1, 0], true, TrimType::Seam),
        ],
        loops: vec![BrepLoop {
            trims: vec![0, 1, 2, 3],
            kind: LoopType::Outer,
            face: 0,
        }],
        faces: vec![BrepFace {
            loops: vec![0],
            surface: 0,
            reversed: false,
        }],
        is_solid: 1,
        render_meshes: Vec::new(),
    };
    let c = convert::brep_body(&b, 1.0);
    assert!(c.issues.is_empty(), "{:?}", c.issues);
    assert_eq!((c.skipped_faces, c.body.faces.len()), (0, 1));
    let face = &c.body.faces[0];
    assert!(face.loops.is_empty() && !face.reversed);
    let brep::Surface::BSpline(s) = &c.body.surfaces[face.surface] else {
        panic!("a B-spline")
    };
    assert!(s.is_valid());
    // u the angle, v along the half circle: the first and last pole of
    // each row are the poles; at u = 0 the row is the half circle's own.
    for i in 0..s.nu {
        let row = &s.poles[i * s.nv..(i + 1) * s.nv];
        assert!(norm(sub(row[0], [0.0, 0.0, -r])) < 1e-12, "{row:?}");
        assert!(norm(sub(row[s.nv - 1], [0.0, 0.0, r])) < 1e-12, "{row:?}");
    }
    let first: Vec<f64> = s.poles[..s.nv].iter().map(|p| p[1]).collect();
    assert!(first.iter().all(|y| y.abs() < 1e-12), "{first:?}");
}

/// A face that runs to a pole and has another edge (mitcad#8190: a cone to
/// its apex came in with its base circle alone, which bounds either side of
/// it) keeps the pole as a point loop beside its boundary, on a surface of
/// revolution and on a NURBS surface with a side that is one point; a ball
/// with a flat keeps both its poles.
#[test]
fn a_face_to_a_pole_keeps_the_pole() {
    let file = File3dm::read(&testfile::pole_faces()).expect("the model reads");
    for (name, poles, spline) in [
        ("turned cone", vec![1], false),
        ("NURBS cone", vec![1], true),
        ("flat ball", vec![0, 1], true),
    ] {
        let Geometry::Brep(b) = object(&file, name) else {
            panic!("{name}: a B-rep")
        };
        let c = convert::brep_body(b, file.units.mm);
        assert_closed(&c);
        assert_eq!((c.skipped_faces, c.body.faces.len()), (0, 2), "{name}");
        let face = &c.body.faces[0];
        assert_eq!(face.point_loops, poles, "{name}");
        assert_eq!(face.loops.len(), 1, "{name}: {:?}", face.loops);
        assert_eq!(face.loops[0].len(), 1, "{name}: {:?}", face.loops);
        assert!(c.body.faces[1].point_loops.is_empty(), "{name}");
        // Closed round the axis, where the builder puts the seam.
        match &c.body.surfaces[face.surface] {
            brep::Surface::BSpline(s) => {
                assert!(
                    spline && s.is_valid() && s.u_closed && !s.v_closed,
                    "{name}"
                );
            }
            other => assert!(!spline, "{name}: {}", other.kind()),
        }
    }
}

/// The SubD object of a test model, read.
fn subd_of(data: &[u8]) -> (File3dm, crate::subd::SubD) {
    let file = File3dm::read(data).expect("the model reads");
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let Geometry::SubD(subd) = object(&file, "blob").clone() else {
        panic!("the SubD object is read as a SubD");
    };
    (file, *subd)
}

/// Each face of a closed cage points out of it: its normal away from the
/// cage's middle.
fn assert_faces_out(cage: &mitcad_subdiv::Cage) {
    let n = cage.vertices.len() as f64;
    let middle = cage
        .vertices
        .iter()
        .fold([0.0; 3], |m, v| add(m, scale(v.at, 1.0 / n)));
    for face in &cage.faces {
        let (normal, center) = cage.face_normal(face);
        assert!(dot(normal, sub(center, middle)) > 0.0, "{face:?}");
    }
}

/// Archive version 7 keeps no sharpness of smooth edges: only the creased
/// edge is creased.
#[test]
fn a_version_7_subd_has_its_creases() {
    let (file, subd) = subd_of(&testfile::subd(70));
    assert!(subd.edges.iter().all(|e| e.sharpness.is_none()));
    let made = crate::subd::subd_cage(&subd, file.units.mm).expect("a cage");
    assert_eq!(made.cage.creases.len(), 1);
    assert_eq!(made.cage.crease(12, 13), Some(f64::INFINITY));
    assert!(!made.notes.iter().any(|n| n.contains("mean")));
}

/// A face that runs against its neighbours is turned round; a closed net
/// whose faces all point in is turned out; a face that does not go round
/// its edges in order, or an edge of three faces, is refused in words.
#[test]
fn a_subd_net_is_oriented_or_refused() {
    let (file, subd) = subd_of(&testfile::subd(80));
    let reversed = |face: &mut crate::subd::SubDFace| {
        face.edges.reverse();
        for e in &mut face.edges {
            e.1 = !e.1;
        }
    };
    let mut one = subd.clone();
    reversed(&mut one.faces[2]);
    let made = crate::subd::subd_cage(&one, file.units.mm).expect("a cage");
    assert_faces_out(&made.cage);
    // The semi-sharp edge with the mean of its ends' sharpness.
    assert_eq!(made.cage.crease(15, 16), Some(1.5));
    let mut all = subd.clone();
    for face in &mut all.faces {
        reversed(face);
    }
    let made = crate::subd::subd_cage(&all, file.units.mm).expect("a cage");
    assert_faces_out(&made.cage);
    made.cage.check().unwrap();

    let mut broken = subd.clone();
    broken.faces[0].edges.swap(0, 1);
    let error = crate::subd::subd_cage(&broken, file.units.mm).unwrap_err();
    assert!(error.contains("in order"), "{error}");
    let mut three = subd.clone();
    let extra = three.faces[0].clone();
    three.faces.push(extra);
    let error = crate::subd::subd_cage(&three, file.units.mm).unwrap_err();
    assert!(error.contains("more than two faces"), "{error}");
    let error = crate::subd::subd_cage(&crate::subd::SubD::default(), 1.0).unwrap_err();
    assert!(error.contains("no faces"), "{error}");
}

/// Crafted surfaces that would ask for tens of gigabytes are refused in
/// words before anything is allocated for them (mitcad#1837). A surface
/// of revolution turned a billion radians (its whole surface would have
/// hundreds of millions of spans) fails its object, which is listed as
/// not built. A sum surface of two long polylines (tens of millions of
/// control points from a file of a few hundred kilobytes) leaves its
/// face out with the reason. An ordinary sum surface still builds (the
/// ordinary surfaces of revolution: the cylinder and sphere tests).
#[test]
fn surfaces_too_large_to_build_are_refused() {
    use crate::geom::Surface;
    use crate::nurbs::{MAX_ARC_SPANS, MAX_SURFACE_POLES};

    // The cylinder's side turned a billion radians, and other angles a
    // surface of revolution cannot have.
    for angles in [[0.0, 1e9], [0.0, f64::NAN], [1.0, 1.0], [1.0, 0.0]] {
        let mut b = testfile::cylinder_brep(1.0, 2.0);
        let testfile::S::Rev(_, a, ..) = &mut b.surfaces[0] else {
            panic!("the side is a surface of revolution")
        };
        *a = angles;
        let file = File3dm::read(&testfile::one_brep("turned", &b)).expect("it reads");
        assert!(file.objects.is_empty(), "{angles:?}");
        assert_eq!(file.failed.len(), 1, "{angles:?}: {:?}", file.failed);
        let e = &file.failed[0].error;
        assert!(
            e.0.contains("a surface of revolution whose angles are not valid"),
            "{e}"
        );
    }
    // A full turn still reads.
    let file = File3dm::read(&testfile::one_brep(
        "cylinder",
        &testfile::cylinder_brep(1.0, 2.0),
    ))
    .expect("it reads");
    assert!(file.failed.is_empty(), "{:?}", file.failed);

    // Two polylines of 5 000 points each: 25 million control points.
    let polyline = |dir: [f64; 3]| {
        let n = 5_000;
        testfile::C::Polyline(
            (0..n).map(|i| scale(dir, f64::from(i))).collect(),
            (0..n).map(f64::from).collect(),
        )
    };
    let sum = testfile::S::Sum(
        [0.0; 3],
        polyline([1.0, 0.0, 0.0]),
        polyline([0.0, 1.0, 0.0]),
    );
    let b = testfile::B {
        surfaces: vec![sum],
        faces: vec![(Vec::new(), 0, false)],
        ..Default::default()
    };
    let file = File3dm::read(&testfile::one_brep("sum", &b)).expect("it reads");
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let Geometry::Brep(sum_brep) = object(&file, "sum") else {
        panic!("a B-rep")
    };
    let Some(srf) = sum_brep.surfaces[0].as_deref() else {
        panic!("its surface")
    };
    assert!(matches!(srf, Surface::Sum { .. }), "{srf:?}");
    let e = convert::surface(srf, 1.0).expect_err("refused");
    assert_eq!(e, "a surface with more control points than MitCad builds");
    let c = convert::brep_body(sum_brep, 1.0);
    assert!(c.issues.contains(&format!("face 0: {e}")), "{:?}", c.issues);
    assert!(c.skipped_faces > 0 && c.body.faces.is_empty());

    // An ordinary sum surface: a line along x plus a line along y, moved
    // up by its base, is the unit square at z 1.
    let line = |to: [f64; 3]| testfile::C::Line([0.0; 3], to, [0.0, 1.0]);
    let mut w = testfile::Writer::default();
    testfile::write_surface(
        &mut w,
        &testfile::S::Sum(
            [0.0, 0.0, 1.0],
            line([1.0, 0.0, 0.0]),
            line([0.0, 1.0, 0.0]),
        ),
    );
    let mut r = archive::Reader::new(&w.buf, 70);
    let srf = crate::geom::read_surface_object(&mut r)
        .expect("it reads")
        .expect("a surface");
    let (brep::Surface::BSpline(s), false) = convert::surface(&srf, 10.0).expect("it builds")
    else {
        panic!("a B-spline facing as the file's")
    };
    assert!(s.is_valid());
    assert_eq!((s.nu, s.nv), (2, 2));
    assert_eq!(
        s.poles,
        [
            [0.0, 0.0, 10.0],
            [0.0, 10.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0]
        ]
    );

    // Past the reader: an arc's spans are capped, and a whole surface of
    // revolution over the pole limit is refused.
    let plane = crate::geom::Plane {
        origin: [0.0; 3],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
        z: [0.0, 0.0, 1.0],
    };
    let arc = Spline::arc(&plane, 1.0, [0.0, 1e9], [0.0, 1.0]);
    assert_eq!(arc.cvs.len(), 2 * MAX_ARC_SPANS + 1);
    let n = MAX_SURFACE_POLES / 9 + 1;
    let points: Vec<[f64; 3]> = (0..n).map(|i| [1.0, 0.0, i as f64]).collect();
    let params: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let profile = Spline::polyline(&points, &params);
    let turned = crate::nurbs::revolution_surface(
        &profile,
        [0.0; 3],
        [0.0, 0.0, 1.0],
        [0.0, std::f64::consts::TAU],
        1.0,
    );
    assert!(turned.is_err());
}
