// SPDX-License-Identifier: MIT
//! The conversion on the test bodies of [`crate::testdata`].

use mitcad_asm::brep::{BlendSupport, Curve, Surface};

use crate::convert::{BodyKind, Options, bodies};
use crate::read::{TransmitKind, Value, XtFile};
use crate::schema::node;
use crate::testdata;
use crate::write::{Writer, base_node};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The edges on their own (as a wire body's are read): the cube's twelve
/// lines, each between two of its corners (mm).
#[test]
fn a_file_s_edges_convert_on_their_own() {
    let data = testdata::cube(0.01, true);
    let file = XtFile::parse(&data).unwrap();
    let (body, issues) = crate::convert::edges(&file, &Options::default());
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(body.edges.len(), 12);
    assert_eq!(body.vertices.len(), 8);
    for e in &body.edges {
        assert!(matches!(body.curves[e.curve], Curve::Line { .. }));
        let [a, b] = e.vertices.map(|v| body.vertices[v].point);
        let length = ((0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>()).sqrt();
        assert!(near(length, 10.0), "{a:?} {b:?}");
    }
}

/// Modeller version 13 embeds no schema and writes a BODY without the
/// fields later versions appended (mitcad#2929): read as it wrote it, the
/// nodes after the body read and the cube converts.
#[test]
fn a_version_13_cube_converts() {
    let data = testdata::version_13_cube(0.01);
    let file = XtFile::parse(&data).unwrap();
    assert_eq!(file.header.version, Some(1_300_243));
    assert_eq!(file.header.base_schema, None);
    assert_eq!(file.length, data.len());
    let converted = bodies(&file, &Options::default());
    assert_eq!(converted.len(), 1);
    assert!(converted[0].issues.is_empty(), "{:?}", converted[0].issues);
    assert_eq!(converted[0].body.faces.len(), 6);
    // Its BODY is the base's, as the file's own schema has it.
    let body = file.node(1).unwrap();
    assert_eq!(body.type_name(), "BODY");
    assert_eq!(
        file.schemas[&node::BODY],
        crate::schema::base()[&node::BODY]
    );
    assert_eq!(body.get("index_map"), None);
}

/// A version between 14 and 23 embeds its schema and may give a node type
/// as the base's (the byte 255), the BODY too, which then has none of the
/// fields the newer versions append (mitcad#4887). Read with those
/// fields, the bytes of the node after the BODY were taken for them and
/// the read stopped at a zero where a pointer was due ("a negative node
/// index"): the stored body of a part saved by an older program did not
/// come in. Now the part and the partition read to their terminators and
/// convert.
#[test]
fn a_version_17_cube_with_the_base_body_converts() {
    for partition in [false, true] {
        let data = testdata::version_17_cube(0.01, partition);
        let file = XtFile::parse(&data).unwrap();
        assert_eq!(file.header.version, Some(1_700_229));
        assert_eq!(file.header.base_schema, Some(13006));
        assert_eq!(file.length, data.len(), "read to its terminator");
        assert_eq!(
            file.schemas[&node::BODY],
            crate::schema::base()[&node::BODY]
        );
        let converted = bodies(&file, &Options::default());
        assert_eq!(converted.len(), 1, "partition {partition}");
        let b = &converted[0];
        assert_eq!(b.kind, BodyKind::Solid);
        assert!(b.issues.is_empty(), "{:?}", b.issues);
        assert_eq!(b.body.faces.len(), 6);
        assert_eq!(b.check.free_edges, 0);
        let (lo, hi) = b.geometry_box.unwrap();
        assert!(lo.iter().all(|&x| near(x, 0.0)), "{lo:?}");
        assert!(hi.iter().all(|&x| near(x, 10.0)), "{hi:?}");
    }
    // The synthetic version-17 cube does not stand for a real transmit.
    // The reported partition confirms only its exact 16.01.267 version.
    assert!(!crate::schema::version_checked(1_700_229));
    assert!(crate::schema::version_checked(1_300_243));
    assert!(crate::schema::version_checked(1_601_267));
    assert!(!crate::schema::version_checked(1_601_268));
    assert!(crate::schema::version_checked(2_501_213));
    assert!(crate::schema::version_checked(3_500_102));
    assert!(!crate::schema::version_checked(3_600_000));
}

/// The newer versions append the index maps and the schema embedding map
/// to the base's BODY (`A` after the base's last field): the test bodies'
/// BODY is written so, and its appended fields read by name.
#[test]
fn a_newer_body_appends_its_fields_to_the_base_s() {
    let data = testdata::cube(0.01, false);
    let file = XtFile::parse(&data).unwrap();
    assert_eq!(file.length, data.len());
    let base = crate::schema::base()[&node::BODY].fields.len();
    let body = &file.schemas[&node::BODY];
    assert_eq!(body.fields.len(), base + crate::schema::BODY_APPENDED.len());
    for (k, (name, _, _)) in crate::schema::BODY_APPENDED.iter().enumerate() {
        assert_eq!(body.position(name), Some(base + k), "{name}");
    }
    let root = file.node(1).unwrap();
    assert_eq!(root.get("index_map"), Some(&Value::Ptr(0)));
    assert_eq!(root.get("index_map_offset"), Some(&Value::Int(0)));
}

#[test]
fn a_cube_converts_closed_with_its_face_colour() {
    for partition in [false, true] {
        let data = testdata::cube(0.01, partition);
        let file = XtFile::parse(&data).unwrap();
        assert_eq!(
            file.header.kind,
            if partition {
                TransmitKind::Partition
            } else {
                TransmitKind::Part
            }
        );
        let converted = bodies(&file, &Options::default());
        assert_eq!(converted.len(), 1);
        let b = &converted[0];
        assert_eq!(b.kind, BodyKind::Solid);
        assert!(b.issues.is_empty(), "{:?}", b.issues);
        assert_eq!(b.body.faces.len(), 6);
        assert_eq!(b.body.edges.len(), 12);
        assert_eq!(b.body.vertices.len(), 8);
        assert_eq!(b.body.lumps.len(), 1);
        assert_eq!(b.check.free_edges, 0);
        assert_eq!(b.check.unpaired_coedges, 0);
        assert_eq!(b.check.open_loops, 0);
        assert_eq!(b.check.vertex_mismatches, 0);
        assert_eq!(b.check.off_surface_vertices, 0);
        // Millimetres.
        let (lo, hi) = b.geometry_box.unwrap();
        assert!(lo.iter().all(|&x| near(x, 0.0)), "{lo:?}");
        assert!(hi.iter().all(|&x| near(x, 10.0)), "{hi:?}");
        // Only the +z face is red.
        let coloured: Vec<_> = b.face_colours.iter().filter(|c| c.is_some()).collect();
        assert_eq!(coloured, vec![&Some([1.0, 0.0, 0.0])]);
        // And only it has ids, two (a later feature's name and the earlier
        // one): the integers of each id attribute's first integer field
        // (mitcad#2930).
        assert_eq!(b.face_ids.len(), 6);
        let with_id: Vec<(usize, &Vec<Vec<i64>>)> = b
            .face_ids
            .iter()
            .enumerate()
            .filter(|(_, ids)| !ids.is_empty())
            .collect();
        assert_eq!(with_id.len(), 1);
        assert_eq!(
            with_id[0].1,
            &vec![
                vec![81, 214, 1_363_824_034, 0, 0, 0, 0],
                vec![74, 30, 1_718_509_253, 0, 4]
            ]
        );
        assert_eq!(b.face_colours[with_id[0].0], Some([1.0, 0.0, 0.0]));
        // Every edge runs along its line from its first vertex.
        for e in &b.body.edges {
            let c = &b.body.curves[e.curve];
            assert!(e.t[0] < e.t[1]);
            let p0 = c.eval(e.t[0]);
            let v0 = b.body.vertices[e.vertices[0]].point;
            assert!((0..3).all(|k| near(p0[k], v0[k])), "{p0:?} {v0:?}");
        }
    }
}

#[test]
fn a_cylinder_has_ring_edges_round_its_circles() {
    let file = XtFile::parse(&testdata::cylinder(0.005, 0.02, false)).unwrap();
    let converted = bodies(&file, &Options::default());
    let b = &converted[0];
    assert!(b.issues.is_empty(), "{:?}", b.issues);
    assert_eq!(b.body.faces.len(), 3);
    assert_eq!(b.body.edges.len(), 2);
    // A vertex made on each ring edge, where its circle starts.
    assert_eq!(b.body.vertices.len(), 2);
    for e in &b.body.edges {
        assert_eq!(e.vertices[0], e.vertices[1]);
        assert!(near(e.t[1] - e.t[0], std::f64::consts::TAU));
        assert!(matches!(b.body.curves[e.curve], Curve::Ellipse { major, .. } if near(major, 5.0)));
    }
    assert!(matches!(
        b.body.surfaces[b.body.faces[2].surface],
        Surface::Cone { radius, half_angle, .. } if near(radius, 5.0) && half_angle == 0.0
    ));
    assert_eq!(b.check.unpaired_coedges, 0);
    assert_eq!(b.check.open_loops, 0);
    let (lo, hi) = b.geometry_box.unwrap();
    assert!(
        near(lo[0], -5.0) && near(hi[0], 5.0) && near(hi[2], 20.0),
        "{lo:?} {hi:?}"
    );
}

/// The point of a neutral cone (OCCT's conical surface) at (u, v).
fn occt_cone(s: &Surface, u: f64, v: f64) -> [f64; 3] {
    let Surface::Cone {
        origin,
        axis,
        ref_dir,
        radius,
        half_angle,
    } = s
    else {
        panic!("a cone");
    };
    let y = crate::geom::cross(*axis, *ref_dir);
    let rho = radius + v * half_angle.sin();
    let h = v * half_angle.cos();
    (0..3)
        .map(|k| origin[k] + rho * (u.cos() * ref_dir[k] + u.sin() * y[k]) + h * axis[k])
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[test]
fn a_cone_maps_its_parameters_to_the_neutral_cone() {
    // A cone of half angle 30 degrees widening along its axis.
    let mut w = Writer::part(true);
    w.node(base_node(
        node::CONE,
        2,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("pvec", Value::Vector([0.01, 0.0, 0.0])),
            ("axis", Value::Vector([0.0, 0.0, 1.0])),
            ("radius", Value::Real(0.01)),
            ("sin_half_angle", Value::Real(0.5)),
            ("cos_half_angle", Value::Real(0.75f64.sqrt())),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
        ],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let (surface, map) = crate::convert::surface_for_test(&file, 2).unwrap();
    assert_eq!(map.sign, 1.0);
    // The file's cone widens along its axis: 2 mm up, its radius is
    // 10 + 2 tan 30° mm.
    let up = crate::geom::surface_point(&file, 2, 0.0, 0.002).unwrap();
    assert!(
        (up[0] - (0.02 + 0.002 * 30f64.to_radians().tan())).abs() < 1e-12
            && (up[2] - 0.002).abs() < 1e-12
    );
    for (u, v) in [(0.3, 0.004), (2.0, -0.002), (5.0, 0.0)] {
        let xt = crate::geom::surface_point(&file, 2, u, v).unwrap();
        let (nu, nv) = (map.su * u, map.sv * v);
        let p = occt_cone(&surface, nu, nv);
        for k in 0..3 {
            assert!((p[k] - xt[k] * 1000.0).abs() < 1e-9, "{p:?} {xt:?}");
        }
    }
}

/// A spun surface of a profile (node 3, written by `profile`) about z.
fn spun(profile: crate::write::BaseNode) -> XtFile {
    let mut w = Writer::part(true);
    w.node(profile);
    w.node(base_node(
        node::SPUN_SURF,
        2,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("profile", Value::Ptr(3)),
            ("base", Value::Vector([0.0; 3])),
            ("axis", Value::Vector([0.0, 0.0, 1.0])),
        ],
    ));
    XtFile::parse(&w.finish()).unwrap()
}

#[test]
fn spun_lines_and_circles_are_their_analytic_surfaces() {
    // A line from (0.01, 0, 0) up z spun about z: a cylinder of 10 mm,
    // whose outward normal runs against the file's (the line's direction
    // crossed with the turn's).
    let file = spun(base_node(
        node::LINE,
        3,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("pvec", Value::Vector([0.01, 0.0, 0.0])),
            ("direction", Value::Vector([0.0, 0.0, 1.0])),
        ],
    ));
    let xt = crate::geom::surface_point(&file, 2, 0.005, std::f64::consts::FRAC_PI_2).unwrap();
    assert!(
        near(xt[0], 0.0) && near(xt[1], 0.01) && near(xt[2], 0.005),
        "{xt:?}"
    );
    let (surface, map) = crate::convert::surface_for_test(&file, 2).unwrap();
    assert!(
        matches!(surface, Surface::Cone { radius, half_angle, .. } if near(radius, 10.0) && half_angle == 0.0),
        "{surface:?}"
    );
    assert_eq!(map.sign, -1.0);
    // A line at 45 degrees through the axis: a cone of half angle 45.
    let file = spun(base_node(
        node::LINE,
        3,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("pvec", Value::Vector([0.01, 0.0, 0.0])),
            (
                "direction",
                Value::Vector([0.5f64.sqrt(), 0.0, 0.5f64.sqrt()]),
            ),
        ],
    ));
    let (surface, _) = crate::convert::surface_for_test(&file, 2).unwrap();
    assert!(
        matches!(surface, Surface::Cone { radius, half_angle, .. }
            if near(radius, 10.0) && near(half_angle, std::f64::consts::FRAC_PI_4)),
        "{surface:?}"
    );
    // A circle about the origin in the xz plane: a sphere of 5 mm.
    let file = spun(base_node(
        node::CIRCLE,
        3,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("centre", Value::Vector([0.0; 3])),
            ("normal", Value::Vector([0.0, 1.0, 0.0])),
            ("x_axis", Value::Vector([0.0, 0.0, 1.0])),
            ("radius", Value::Real(0.005)),
        ],
    ));
    let (surface, map) = crate::convert::surface_for_test(&file, 2).unwrap();
    assert!(
        matches!(surface, Surface::Sphere { radius, .. } if near(radius, 5.0)),
        "{surface:?}"
    );
    assert_eq!(map.sign.abs(), 1.0);
    // Off the axis: a torus of major radius 20 mm.
    let file = spun(base_node(
        node::CIRCLE,
        3,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("centre", Value::Vector([0.02, 0.0, 0.0])),
            ("normal", Value::Vector([0.0, 1.0, 0.0])),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ("radius", Value::Real(0.005)),
        ],
    ));
    let (surface, _) = crate::convert::surface_for_test(&file, 2).unwrap();
    assert!(
        matches!(surface, Surface::Torus { major, minor, .. } if near(major, 20.0) && near(minor, 5.0)),
        "{surface:?}"
    );
}

#[test]
fn a_spun_curve_of_no_analytic_form_is_a_revolution_angle_first() {
    // A B-curve would do; an ellipse in a plane of the axis is none of
    // the analytic forms.
    let file = spun(base_node(
        node::ELLIPSE,
        3,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("centre", Value::Vector([0.02, 0.0, 0.0])),
            ("normal", Value::Vector([0.0, 1.0, 0.0])),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ("major_radius", Value::Real(0.005)),
            ("minor_radius", Value::Real(0.003)),
        ],
    ));
    let (surface, map) = crate::convert::surface_for_test(&file, 2).unwrap();
    assert!(matches!(surface, Surface::Revolution { .. }));
    assert!(map.swap);
    assert_eq!(map.sign, -1.0);
}

#[test]
fn foreign_geometry_is_an_issue_in_words() {
    let mut w = Writer::part(true);
    w.node(base_node(
        node::PE_SURF,
        2,
        &[("sense", Value::Int(i64::from(b'+')))],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let e = crate::convert::surface_for_test(&file, 2).unwrap_err();
    assert_eq!(e, "foreign geometry");
}

#[test]
fn a_closed_intersection_is_one_closed_wrapping_bspline() {
    // 24 points round a circle of 10 mm, the first again at the end.
    let mut points: Vec<[f64; 3]> = (0..24)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 24.0;
            [10.0 * a.cos(), 10.0 * a.sin(), 0.0]
        })
        .collect();
    points.push(points[0]);
    let Curve::BSpline(b) = crate::convert::closed_curve(points.clone()).unwrap() else {
        panic!("a B-spline");
    };
    assert!(b.periodic && b.is_valid());
    assert_eq!(b.degree, 3);
    // Closed: its ends meet at the first point.
    let (lo, hi) = b.range();
    let (start, end) = (b.eval(lo), b.eval(hi));
    assert!((0..3).all(|k| near(start[k], end[k]) && near(start[k], points[0][k])));
    // On the circle between its points too (a cubic through 24 points of
    // it deviates by well under a hundredth of a millimetre).
    for i in 0..=96 {
        let p = b.eval(lo + (hi - lo) * f64::from(i) / 96.0);
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        assert!((r - 10.0).abs() < 0.01, "{r} at {i}");
    }
    // Points a picometre to a nanometre after others (exact points that
    // came out on top of each other) are dropped, the curve the same; one
    // so near the closing point keeps the curve closed at the first point.
    let mut crowded = Vec::new();
    for (i, p) in points.iter().enumerate() {
        crowded.push(*p);
        if i % 5 == 1 {
            crowded.push([p[0] + 1e-9, p[1], p[2]]);
            crowded.push([p[0], p[1] + 1e-6, p[2]]);
        }
    }
    crowded.insert(crowded.len() - 1, [points[0][0], points[0][1] + 1e-5, 0.0]);
    let Curve::BSpline(c) = crate::convert::closed_curve(crowded).unwrap() else {
        panic!("a B-spline");
    };
    assert_eq!(c.poles.len(), b.poles.len());
    let (lo, hi) = c.range();
    assert!((0..3).all(|k| near(c.eval(lo)[k], points[0][k]) && near(c.eval(hi)[k], points[0][k])));
}

#[test]
fn a_closed_intersection_of_many_points_goes_through_each() {
    // 1400 points unevenly round a wavy closed curve (the most a closed
    // intersection gets is 1500), the first again at the end: the
    // interpolation's banded solve (mitcad#2929) puts the curve through
    // every one of them at its chord length.
    let n = 1400;
    let mut points: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            let s = f64::from(i) / f64::from(n);
            let a = std::f64::consts::TAU * (s + 0.03 * (3.0 * std::f64::consts::TAU * s).sin());
            let r = 20.0 + 2.0 * (5.0 * a).cos();
            [r * a.cos(), r * a.sin(), 1.5 * (2.0 * a).sin()]
        })
        .collect();
    points.push(points[0]);
    let Curve::BSpline(b) = crate::convert::closed_curve(points.clone()).unwrap() else {
        panic!("a B-spline");
    };
    assert!(b.periodic && b.is_valid());
    assert_eq!(b.poles.len(), points.len());
    let (lo, _) = b.range();
    let mut t = lo;
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            let q = points[i - 1];
            t += ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        }
        let e = b.eval(t);
        let off = ((e[0] - p[0]).powi(2) + (e[1] - p[1]).powi(2) + (e[2] - p[2]).powi(2)).sqrt();
        assert!(off < 1e-7, "{off} at {i}");
    }
}

/// A blend's arc round a closed spine (mitcad#2929): judged by points along
/// the face's edges, not by its vertices alone.
#[test]
fn a_blend_s_arc_across_its_spine_s_seam() {
    use std::f64::consts::{PI, TAU};
    let along = |a: f64, b: f64| -> Vec<f64> {
        (0..=16)
            .map(|i| (a + (b - a) * f64::from(i) / 16.0).rem_euclid(TAU))
            .collect()
    };
    // Half round, its vertices at (just past) 0 and a half period, its
    // edges over the second half: the second half, not [0, pi].
    let (lo, hi) =
        crate::convert::arc_across_seam(&[1e-4, PI, 1e-4, PI], &along(PI, TAU + 1e-4), TAU)
            .unwrap();
    assert!(near(lo, PI) && near(hi, TAU + 1e-4), "{lo} {hi}");
    // Across the seam from 5.5 to 0.5.
    let (lo, hi) =
        crate::convert::arc_across_seam(&[5.5, 0.5], &along(5.5, TAU + 0.5), TAU).unwrap();
    assert!(near(lo, 5.5) && near(hi, TAU + 0.5), "{lo} {hi}");
    // Not across it: as the vertices give it.
    assert_eq!(
        crate::convert::arc_across_seam(&[1.0, 2.0], &along(1.0, 2.0), TAU),
        None
    );
    // The first half, with its vertices as above: not across it either.
    assert_eq!(
        crate::convert::arc_across_seam(&[1e-4, PI], &along(1e-4, PI), TAU),
        None
    );
}

/// A sphere's frame off the poles its face's boundary comes near
/// (mitcad#2929): a corner patch of a 3.2 mm sphere, one of its arcs over
/// the pole of the stored frame, gets an axis square to the patch's
/// direction, the patch half a turn from the seam; one away from the poles
/// keeps the stored frame.
#[test]
fn a_sphere_s_frame_keeps_its_face_off_the_poles() {
    let r = 3.2;
    let at = |theta: f64, phi: f64| -> [f64; 3] {
        // Polar angle theta from +z, azimuth phi.
        [
            r * theta.sin() * phi.cos(),
            r * theta.sin() * phi.sin(),
            r * theta.cos(),
        ]
    };
    // An arc from 60° down one side over the pole to 1° past it, and
    // points about it.
    let mut points: Vec<[f64; 3]> = (0..=64)
        .map(|i| {
            at(
                (60.0 - 61.0 * f64::from(i) / 64.0).to_radians().abs(),
                if i <= 63 { 0.0 } else { std::f64::consts::PI },
            )
        })
        .collect();
    points.push(at(50.0_f64.to_radians(), 0.6));
    let (axis, ref_dir) =
        crate::convert::sphere_frame_for(&points, [0.0; 3], [0.0, 0.0, 1.0], r).unwrap();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    assert!(near(dot(axis, axis), 1.0) && near(dot(ref_dir, ref_dir), 1.0));
    assert!(dot(axis, ref_dir).abs() < 1e-9);
    // Every point well off the new poles and on the far side from the
    // reference direction.
    for p in &points {
        let along = dot(*p, axis) / r;
        assert!(along.abs() < 0.9, "{p:?}");
        assert!(dot(*p, ref_dir) < 0.0, "{p:?}");
    }
    // Away from the poles: the stored frame.
    let equator: Vec<[f64; 3]> = (0..=16)
        .map(|i| at(90.0_f64.to_radians(), 0.1 * f64::from(i)))
        .collect();
    assert_eq!(
        crate::convert::sphere_frame_for(&equator, [0.0; 3], [0.0, 0.0, 1.0], r),
        None
    );
}

#[test]
fn a_cliff_edge_blend_rolls_against_its_edge() {
    // A ball of 2 mm between the floor z = 0 and an edge along y at
    // (0, y, 4 mm), the edge a blend of no extent whose spine is the edge's
    // curve; the spine a line segment (a B-curve) at (0, y, 2 mm).
    let mut w = Writer::part(true);
    let ch = |c: u8| Value::Int(i64::from(c));
    w.node(base_node(
        node::BLENDED_EDGE,
        2,
        &[
            ("sense", ch(b'+')),
            ("blend_type", ch(b'E')),
            ("surface", Value::Ptrs(vec![3, 4])),
            ("spine", Value::Ptr(6)),
            ("range", Value::Reals(vec![0.002, 0.0])),
            ("thumb_weight", Value::Reals(vec![1.0, 1.0])),
            ("boundary", Value::Ptrs(vec![0, 0])),
        ],
    ));
    w.node(base_node(
        node::PLANE,
        3,
        &[
            ("sense", ch(b'+')),
            ("pvec", Value::Vector([0.0; 3])),
            ("normal", Value::Vector([0.0, 0.0, 1.0])),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
        ],
    ));
    w.node(base_node(
        node::BLENDED_EDGE,
        4,
        &[
            ("sense", ch(b'+')),
            ("blend_type", ch(b'R')),
            ("surface", Value::Ptrs(vec![3, 3])),
            ("spine", Value::Ptr(5)),
            ("range", Value::Reals(vec![0.0, 0.0])),
            ("thumb_weight", Value::Reals(vec![1.0, 1.0])),
            ("boundary", Value::Ptrs(vec![0, 0])),
        ],
    ));
    w.node(base_node(
        node::LINE,
        5,
        &[
            ("sense", ch(b'+')),
            ("pvec", Value::Vector([0.0, 0.0, 0.004])),
            ("direction", Value::Vector([0.0, 1.0, 0.0])),
        ],
    ));
    w.node(base_node(
        node::B_CURVE,
        6,
        &[("sense", ch(b'+')), ("nurbs", Value::Ptr(7))],
    ));
    w.node(base_node(
        node::NURBS_CURVE,
        7,
        &[
            ("degree", Value::Int(1)),
            ("n_vertices", Value::Int(2)),
            ("vertex_dim", Value::Int(3)),
            ("n_knots", Value::Int(2)),
            ("knot_type", Value::Int(1)),
            ("periodic", Value::Int(0)),
            ("closed", Value::Int(0)),
            ("rational", Value::Int(0)),
            ("curve_form", Value::Int(1)),
            ("bspline_vertices", Value::Ptr(8)),
            ("knot_mult", Value::Ptr(9)),
            ("knots", Value::Ptr(10)),
        ],
    ));
    w.node(base_node(
        node::BSPLINE_VERTICES,
        8,
        &[(
            "vertices",
            Value::Reals(vec![0.0, 0.0, 0.002, 0.0, 0.01, 0.002]),
        )],
    ));
    w.node(base_node(
        node::KNOT_MULT,
        9,
        &[("mult", Value::Ints(vec![2, 2]))],
    ));
    w.node(base_node(
        node::KNOT_SET,
        10,
        &[("knots", Value::Reals(vec![0.0, 1.0]))],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let (surface, _) = crate::convert::surface_for_test(&file, 2).unwrap();
    let Surface::RollingBall {
        supports, radius, ..
    } = surface
    else {
        panic!("a rolling ball: {surface:?}");
    };
    assert!(near(radius, 2.0), "{radius}");
    assert!(matches!(
        supports[0],
        BlendSupport::Surface(Surface::Plane { .. })
    ));
    assert!(
        matches!(supports[1], BlendSupport::Curve(Curve::Line { .. })),
        "{:?}",
        supports[1]
    );
    // An 'E' blend without its edge is said so.
    let mut w = Writer::part(true);
    w.node(base_node(
        node::BLENDED_EDGE,
        2,
        &[
            ("sense", ch(b'+')),
            ("blend_type", ch(b'E')),
            ("surface", Value::Ptrs(vec![3, 3])),
            ("spine", Value::Ptr(0)),
            ("range", Value::Reals(vec![0.002, 0.002])),
        ],
    ));
    w.node(base_node(
        node::PLANE,
        3,
        &[
            ("sense", ch(b'+')),
            ("pvec", Value::Vector([0.0; 3])),
            ("normal", Value::Vector([0.0, 0.0, 1.0])),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
        ],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let e = crate::convert::surface_for_test(&file, 2).unwrap_err();
    assert_eq!(e, "a cliff-edge blend without its edge");
}

/// A blend round a closed ellipse no vertex lies on (mitcad#2930): an
/// ellipse has no parameter range of its own, and the blend runs its whole
/// turn, where it was "a blend whose extent along its spine is unknown" and
/// the body came in without the face.
#[test]
fn a_blend_round_a_whole_ellipse_runs_its_whole_turn() {
    let ch = |c: u8| Value::Int(i64::from(c));
    let mut w = Writer::part(true);
    w.node(base_node(
        node::BLENDED_EDGE,
        2,
        &[
            ("sense", ch(b'+')),
            ("blend_type", ch(b'R')),
            ("surface", Value::Ptrs(vec![3, 4])),
            ("spine", Value::Ptr(5)),
            ("range", Value::Reals(vec![0.002, -0.002])),
            ("thumb_weight", Value::Reals(vec![1.0, 1.0])),
            ("boundary", Value::Ptrs(vec![0, 0])),
        ],
    ));
    for (index, height) in [(3, 0.0), (4, 0.004)] {
        w.node(base_node(
            node::PLANE,
            index,
            &[
                ("sense", ch(b'+')),
                ("pvec", Value::Vector([0.0, 0.0, height])),
                ("normal", Value::Vector([0.0, 0.0, 1.0])),
                ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ],
        ));
    }
    w.node(base_node(
        node::ELLIPSE,
        5,
        &[
            ("sense", ch(b'+')),
            ("centre", Value::Vector([0.0, 0.0, 0.002])),
            ("normal", Value::Vector([0.0, 0.0, 1.0])),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
            ("major_radius", Value::Real(0.05)),
            ("minor_radius", Value::Real(0.04)),
        ],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let (surface, _) = crate::convert::surface_for_test(&file, 2).unwrap();
    let Surface::RollingBall { range, needed, .. } = surface else {
        panic!("a rolling ball: {surface:?}");
    };
    assert_eq!(range, [0.0, std::f64::consts::TAU]);
    assert_eq!(needed, range);
}

#[test]
fn a_transmit_kind_needs_only_the_modeller_text() {
    use crate::read::transmit_kind;
    // A deltas transmit cut after its modeller's text: still known.
    let deltas = b"PS\0\0\0\x08(deltas)";
    assert_eq!(transmit_kind(deltas), Some(TransmitKind::Deltas));
    assert_eq!(
        transmit_kind(b"PS\0\0\0\x0b(partition)"),
        Some(TransmitKind::Partition)
    );
    assert_eq!(
        transmit_kind(b"PS\0\0\0\x08modeller"),
        Some(TransmitKind::Part)
    );
    // Cut inside the text, or another form: not neutral binary XT.
    assert_eq!(transmit_kind(b"PS\0\0\0\x20(del"), None);
    assert_eq!(transmit_kind(b"**ABC"), None);
}

#[test]
fn a_lemon_torus_is_its_meridian_spun() {
    // Major radius -3 mm, minor 5 mm about z: the meridian circle, centred
    // 3 mm along -x, meets the axis 4 mm above and below the centre.
    let mut w = Writer::part(true);
    w.node(base_node(
        node::TORUS,
        2,
        &[
            ("sense", Value::Int(i64::from(b'+'))),
            ("centre", Value::Vector([0.0; 3])),
            ("axis", Value::Vector([0.0, 0.0, 1.0])),
            ("major_radius", Value::Real(-0.003)),
            ("minor_radius", Value::Real(0.005)),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
        ],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let (surface, map) = crate::convert::surface_for_test(&file, 2).unwrap();
    let Surface::Revolution {
        curve,
        origin,
        axis,
    } = &surface
    else {
        panic!("{surface:?}");
    };
    assert_eq!((map.swap, map.su, map.sv, map.sign), (false, 1.0, 1.0, 1.0));
    assert_eq!((*origin, *axis), ([0.0; 3], [0.0, 0.0, 1.0]));
    // The torus at (u, v): the meridian's point at v turned by u about z.
    for (u, v) in [(0.0, 0.5), (1.2, 1.0), (4.0, -0.9)] {
        let xt = crate::geom::surface_point(&file, 2, u, v).unwrap();
        let m = curve.eval(v);
        let p = [
            m[0] * f64::cos(u) - m[1] * f64::sin(u),
            m[0] * f64::sin(u) + m[1] * f64::cos(u),
            m[2],
        ];
        for k in 0..3 {
            assert!(near(p[k], xt[k] * 1000.0), "{u} {v}: {p:?} {xt:?}");
        }
    }
}

/// A trimmed curve (node 2) over a straight B-curve from the origin to
/// (10, 0, 0) mm on [0, 1], trimmed from 0 to `parm_2` and stored ending at
/// `point_2` (metres).
fn trimmed_line(parm_2: f64, point_2: [f64; 3]) -> XtFile {
    let mut w = Writer::part(true);
    let ch = |c: u8| Value::Int(i64::from(c));
    w.node(base_node(
        node::TRIMMED_CURVE,
        2,
        &[
            ("sense", ch(b'+')),
            ("basis_curve", Value::Ptr(3)),
            ("point_1", Value::Vector([0.0; 3])),
            ("point_2", Value::Vector(point_2)),
            ("parm_1", Value::Real(0.0)),
            ("parm_2", Value::Real(parm_2)),
        ],
    ));
    w.node(base_node(
        node::B_CURVE,
        3,
        &[("sense", ch(b'+')), ("nurbs", Value::Ptr(4))],
    ));
    w.node(base_node(
        node::NURBS_CURVE,
        4,
        &[
            ("degree", Value::Int(1)),
            ("n_vertices", Value::Int(2)),
            ("vertex_dim", Value::Int(3)),
            ("n_knots", Value::Int(2)),
            ("bspline_vertices", Value::Ptr(5)),
            ("knot_mult", Value::Ptr(6)),
            ("knots", Value::Ptr(7)),
        ],
    ));
    w.node(base_node(
        node::BSPLINE_VERTICES,
        5,
        &[(
            "vertices",
            Value::Reals(vec![0.0, 0.0, 0.0, 0.01, 0.0, 0.0]),
        )],
    ));
    w.node(base_node(
        node::KNOT_MULT,
        6,
        &[("mult", Value::Ints(vec![2, 2]))],
    ));
    w.node(base_node(
        node::KNOT_SET,
        7,
        &[("knots", Value::Reals(vec![0.0, 1.0]))],
    ));
    XtFile::parse(&w.finish()).unwrap()
}

#[test]
fn a_trim_rounding_past_its_curves_end_is_its_end() {
    // Stored 2e-6 past the end, its end point on the curve's end: the end.
    let file = trimmed_line(1.0 + 2e-6, [0.01, 0.0, 0.0]);
    let (t, issues) =
        crate::convert::edge_range_for_test(&file, 2, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
    assert_eq!(t, [0.0, 1.0], "{issues:?}");
    // Far past it, its end point off the curve's end: kept as stored.
    let file = trimmed_line(1.5, [0.015, 0.0, 0.0]);
    let (t, _) = crate::convert::edge_range_for_test(&file, 2, [0.0; 3], [15.0, 0.0, 0.0]).unwrap();
    assert_eq!(t, [0.0, 1.5]);
}

#[test]
fn a_curve_ending_where_its_surface_collapses_is_found() {
    // A triangle as a bilinear B-surface (node 3) whose side u = 0 is the
    // origin; SP-curves on it: node 2 along v = 0.5 from u = 0 to 1, node
    // 15 along u = 0.5, node 19 node 2 trimmed to u in [0.5, 1].
    let mut w = Writer::part(true);
    let ch = |c: u8| Value::Int(i64::from(c));
    let sp = |w: &mut Writer, i: u32, curve: u32| {
        w.node(base_node(
            node::SP_CURVE,
            i,
            &[
                ("sense", ch(b'+')),
                ("surface", Value::Ptr(3)),
                ("b_curve", Value::Ptr(curve)),
            ],
        ));
    };
    let line_2d = |w: &mut Writer, i: u32, from: [f64; 2], to: [f64; 2]| {
        w.node(base_node(
            node::B_CURVE,
            i,
            &[("sense", ch(b'+')), ("nurbs", Value::Ptr(i + 1))],
        ));
        w.node(base_node(
            node::NURBS_CURVE,
            i + 1,
            &[
                ("degree", Value::Int(1)),
                ("n_vertices", Value::Int(2)),
                ("vertex_dim", Value::Int(2)),
                ("n_knots", Value::Int(2)),
                ("bspline_vertices", Value::Ptr(i + 2)),
                ("knot_mult", Value::Ptr(13)),
                ("knots", Value::Ptr(14)),
            ],
        ));
        w.node(base_node(
            node::BSPLINE_VERTICES,
            i + 2,
            &[(
                "vertices",
                Value::Reals(vec![from[0], from[1], to[0], to[1]]),
            )],
        ));
    };
    sp(&mut w, 2, 10);
    w.node(base_node(
        node::B_SURFACE,
        3,
        &[("sense", ch(b'+')), ("nurbs", Value::Ptr(4))],
    ));
    w.node(base_node(
        node::NURBS_SURF,
        4,
        &[
            ("u_degree", Value::Int(1)),
            ("v_degree", Value::Int(1)),
            ("n_u_vertices", Value::Int(2)),
            ("n_v_vertices", Value::Int(2)),
            ("vertex_dim", Value::Int(3)),
            ("n_u_knots", Value::Int(2)),
            ("n_v_knots", Value::Int(2)),
            ("bspline_vertices", Value::Ptr(5)),
            ("u_knot_mult", Value::Ptr(13)),
            ("u_knots", Value::Ptr(14)),
            ("v_knot_mult", Value::Ptr(13)),
            ("v_knots", Value::Ptr(14)),
        ],
    ));
    w.node(base_node(
        node::BSPLINE_VERTICES,
        5,
        &[(
            "vertices",
            Value::Reals(vec![
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.01, 0.01, 0.0,
            ]),
        )],
    ));
    line_2d(&mut w, 10, [0.0, 0.5], [1.0, 0.5]);
    w.node(base_node(
        node::KNOT_MULT,
        13,
        &[("mult", Value::Ints(vec![2, 2]))],
    ));
    w.node(base_node(
        node::KNOT_SET,
        14,
        &[("knots", Value::Reals(vec![0.0, 1.0]))],
    ));
    sp(&mut w, 15, 16);
    line_2d(&mut w, 16, [0.5, 0.0], [0.5, 1.0]);
    w.node(base_node(
        node::TRIMMED_CURVE,
        19,
        &[
            ("sense", ch(b'+')),
            ("basis_curve", Value::Ptr(2)),
            ("point_1", Value::Vector([0.005, 0.0025, 0.0])),
            ("point_2", Value::Vector([0.01, 0.005, 0.0])),
            ("parm_1", Value::Real(0.5)),
            ("parm_2", Value::Real(1.0)),
        ],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    assert!(crate::convert::ends_at_pole_for_test(&file, 2));
    assert!(!crate::convert::ends_at_pole_for_test(&file, 15));
    assert!(!crate::convert::ends_at_pole_for_test(&file, 19));
}

/// A ring edge on a trimmed curve once round a circle runs as the trimmed
/// curve's sense, its basis's counted, says (mitcad#2929): a circle of
/// sense `-` trimmed from 0.262 down a turn runs against the circle; one
/// of sense `+` trimmed from 0.262 up a turn along it; the circle itself
/// as its sense says.
#[test]
fn a_ring_edge_on_a_trimmed_circle_runs_as_its_senses_say() {
    let ch = |c: u8| Value::Int(i64::from(c));
    use std::f64::consts::TAU;
    for (basis_sense, along, turn) in [(b'-', false, -TAU), (b'+', true, TAU)] {
        let mut w = Writer::part(true);
        w.node(base_node(
            node::CIRCLE,
            2,
            &[
                ("sense", ch(basis_sense)),
                ("centre", Value::Vector([0.0; 3])),
                ("normal", Value::Vector([0.0, 0.0, 1.0])),
                ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
                ("radius", Value::Real(0.003)),
            ],
        ));
        let p = [0.003 * 0.262_f64.cos(), 0.003 * 0.262_f64.sin(), 0.0];
        w.node(base_node(
            node::TRIMMED_CURVE,
            3,
            &[
                ("sense", ch(b'+')),
                ("basis_curve", Value::Ptr(2)),
                ("point_1", Value::Vector(p)),
                ("point_2", Value::Vector(p)),
                ("parm_1", Value::Real(0.262)),
                ("parm_2", Value::Real(0.262 + turn)),
            ],
        ));
        let file = XtFile::parse(&w.finish()).unwrap();
        assert_eq!(
            crate::convert::ring_edge_along_for_test(&file, 3),
            Ok(along),
            "basis {}",
            char::from(basis_sense)
        );
        assert_eq!(
            crate::convert::ring_edge_along_for_test(&file, 2),
            Ok(basis_sense == b'+')
        );
    }
}

#[test]
fn an_sp_curve_gets_the_points_its_surface_needs() {
    // A straight line in the parameters of a cylinder of 10 mm, once round
    // it at 2 mm high: one span of its parameter curve, sampled by that
    // alone at 16 points 22.5 degrees apart (0.19 mm from their chords).
    let mut w = Writer::part(true);
    let ch = |c: u8| Value::Int(i64::from(c));
    w.node(base_node(
        node::SP_CURVE,
        2,
        &[
            ("sense", ch(b'+')),
            ("surface", Value::Ptr(3)),
            ("b_curve", Value::Ptr(4)),
        ],
    ));
    w.node(base_node(
        node::CYLINDER,
        3,
        &[
            ("sense", ch(b'+')),
            ("pvec", Value::Vector([0.0; 3])),
            ("axis", Value::Vector([0.0, 0.0, 1.0])),
            ("radius", Value::Real(0.01)),
            ("x_axis", Value::Vector([1.0, 0.0, 0.0])),
        ],
    ));
    w.node(base_node(
        node::B_CURVE,
        4,
        &[("sense", ch(b'+')), ("nurbs", Value::Ptr(5))],
    ));
    w.node(base_node(
        node::NURBS_CURVE,
        5,
        &[
            ("degree", Value::Int(1)),
            ("n_vertices", Value::Int(2)),
            ("vertex_dim", Value::Int(2)),
            ("n_knots", Value::Int(2)),
            ("bspline_vertices", Value::Ptr(6)),
            ("knot_mult", Value::Ptr(7)),
            ("knots", Value::Ptr(8)),
        ],
    ));
    let turn = 2.0 * std::f64::consts::PI;
    w.node(base_node(
        node::BSPLINE_VERTICES,
        6,
        &[("vertices", Value::Reals(vec![0.0, 0.002, turn, 0.002]))],
    ));
    w.node(base_node(
        node::KNOT_MULT,
        7,
        &[("mult", Value::Ints(vec![2, 2]))],
    ));
    w.node(base_node(
        node::KNOT_SET,
        8,
        &[("knots", Value::Reals(vec![0.0, 1.0]))],
    ));
    let file = XtFile::parse(&w.finish()).unwrap();
    let Curve::Interpolated { params, points } = crate::convert::curve_for_test(&file, 2).unwrap()
    else {
        panic!("an interpolated curve");
    };
    assert!(points.len() > 17, "{}", points.len());
    // Every point on the circle, and every chord's middle within a
    // micrometre of the circle's point between its ends.
    for (k, p) in points.iter().enumerate() {
        assert!(
            near((p[0] * p[0] + p[1] * p[1]).sqrt(), 10.0) && near(p[2], 2.0),
            "{k}: {p:?}"
        );
    }
    for i in 0..params.len() - 1 {
        let a = turn * 0.5 * (params[i] + params[i + 1]);
        let on = [10.0 * a.cos(), 10.0 * a.sin(), 2.0];
        let mid: Vec<f64> = (0..3)
            .map(|k| 0.5 * (points[i][k] + points[i + 1][k]))
            .collect();
        let off = (0..3).map(|k| (mid[k] - on[k]).powi(2)).sum::<f64>().sqrt();
        assert!(off <= 1e-3, "{i}: {off}");
    }
}

/// The attributes another format gives a body and its faces, read by their
/// names, and the face each belongs to (mitcad#6766).
#[test]
fn a_body_s_and_a_face_s_attributes_read() {
    use crate::convert::{Attribute, attributes};
    let of = |name: &str, ints: &[i64], reals: &[f64], text: &str| Attribute {
        name: name.into(),
        ints: ints.to_vec(),
        reals: reals.to_vec(),
        text: text.into(),
    };
    let body = [
        of("OWN/ID", &[], &[3.0, 1.0], "TEXT 86"),
        of("OWN/STYLE", &[2, -7, 0], &[], ""),
    ];
    let face = [of("OWN/STYLE", &[2, 9, 0], &[], "")];
    let data = testdata::cube_with_attributes(0.01, true, &body, &face);
    let file = XtFile::read(&data).unwrap();
    let read = bodies(&file, &Options::default());
    assert_eq!(read.len(), 1);
    assert_eq!(attributes(file.node(read[0].node).unwrap()), body);
    assert_eq!(read[0].face_nodes.len(), read[0].body.faces.len());
    let with: Vec<usize> = read[0]
        .face_nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| attributes(file.node(**n).unwrap()) == face)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(with, [1]);
}

/// A surface body of one face: its square's four lines and corners.
#[test]
fn a_square_surface_body_converts() {
    let data = testdata::square_with_attributes(0.02, &[]);
    let file = XtFile::read(&data).unwrap();
    let read = bodies(&file, &Options::default());
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].kind, BodyKind::Sheet);
    assert!(read[0].issues.is_empty(), "{:?}", read[0].issues);
    assert_eq!(read[0].body.faces.len(), 1);
    assert_eq!(read[0].body.edges.len(), 4);
    assert_eq!(read[0].check.open_loops, 0);
    let (lo, hi) = read[0].geometry_box.expect("a box");
    assert!(near(lo[0], 0.0) && near(hi[0], 20.0) && near(hi[1], 20.0) && near(hi[2], 0.0));
}

/// Whether the changes beside a partition lead back from it, so that the
/// partition is the last state (mitcad#6766).
#[test]
fn a_partition_s_changes_say_which_way_they_lead() {
    use crate::read::deltas_lead_back;
    assert_eq!(deltas_lead_back(&Writer::deltas(true)), Ok(true));
    assert_eq!(deltas_lead_back(&Writer::deltas(false)), Ok(false));
    // Cut short, or no changes at all: an error, not an answer.
    let whole = Writer::deltas(true);
    assert!(deltas_lead_back(&whole[..whole.len() - 20]).is_err());
    assert!(deltas_lead_back(&testdata::cube(0.01, true)).is_err());
}
