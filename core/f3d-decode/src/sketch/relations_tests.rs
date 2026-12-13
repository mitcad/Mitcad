// SPDX-License-Identifier: MIT
//! Three sketch facts the solver's choice of solution turns on
//! (mitcad#4377), on synthetic streams laid out as the reference models
//! store them: the points the user fixed, the bytes of a tangency relation
//! and the sector of an angular dimension.

use super::*;
use crate::writer::DesignWriter as Doc;

const ROOT: &str = "98542EB9-A4F2-4137-A808-DBB5B3CD6159";
/// A class standing in for the sketch curves and the point usage (any
/// class will do).
const OTHER: &str = "0000AAAA-0000-0000-0000-000000000001";

fn s8(s: &str) -> Vec<u8> {
    let mut v = (s.len() as u32).to_le_bytes().to_vec();
    v.extend(s.as_bytes());
    v
}

fn r(id: u64) -> Vec<u8> {
    let mut v = vec![1];
    v.extend(id.to_le_bytes());
    v.extend([0, 0]);
    v
}

fn u32b(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f64s(v: &[f64]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// The property block with `EntityGenesis`.
fn genesis(value: u64) -> Vec<u8> {
    [
        &[1][..],
        &u32b(1),
        &s8("EntityGenesis"),
        &s8("IntrinsicMetaTypeuint64"),
        &value.to_le_bytes(),
    ]
    .concat()
}

/// A design with a sketch (40), two curves (52, 58) and the classes the
/// tests' records use.
fn design(point_version: u32) -> Doc {
    let mut d = Doc::default();
    for (g, p, v) in [
        (ROOT, "", 0),
        (SKETCH, ROOT, 18),
        (SKETCH_POINT, ROOT, point_version),
        (OTHER, ROOT, 1),
        (SKETCH_CONSTRAINT, ROOT, 3),
        (TANGENCY_CONSTRAINT, SKETCH_CONSTRAINT, 0),
        (SKETCH_DIMENSION, ROOT, 1),
        (ANGULAR_DIMENSION, SKETCH_DIMENSION, 1),
    ] {
        d.class(g, p, v);
    }
    d.obj(40, SKETCH, vec![0, 0]);
    d.obj(52, OTHER, vec![0, 0]);
    d.obj(53, OTHER, vec![0, 0]);
    d.obj(58, OTHER, vec![0, 0]);
    d
}

/// A sketch point with its eight flag bytes.
fn point(flags: [u8; 8], at: [f64; 3]) -> Vec<u8> {
    [
        &[0][..],
        &[1],
        &u32b(1),
        &s8("pt_tag"),
        &s8("IntrinsicMetaTypeuint64"),
        &7u64.to_le_bytes(),
        &r(53),
        &flags,
        &f64s(&at),
        &r(40),
    ]
    .concat()
}

/// The lanes of a fixed point: lane 3 with lanes 4 and 5 clear from class
/// version 11 (the reference model `con_fix`), lanes 3 and 5 on the
/// sketch's origin in every version; a free point's lanes are clear.
#[test]
fn a_point_the_user_fixed_sets_lane_3_alone() {
    let fixed = [0, 0, 0, 1, 0, 0, 0, 0];
    let origin = [0, 0, 0, 1, 0, 1, 0, 0];
    assert!(point_is_fixed(&fixed, 11));
    assert!(point_is_fixed(&origin, 11));
    assert!(point_is_fixed(&origin, 10));
    // Before class version 11 lane 3 alone says nothing known.
    assert!(!point_is_fixed(&fixed, 10));
    assert!(!point_is_fixed(&[0, 0, 0, 1, 1, 0, 0, 0], 11));
    assert!(!point_is_fixed(&[0; 8], 11));
    assert!(!point_is_fixed(&[0, 0, 0, 0, 1, 0, 1, 0], 11));

    let mut d = design(11);
    d.obj(60, SKETCH_POINT, point(fixed, [1.0, 1.0, 0.0]));
    d.obj(61, SKETCH_POINT, point([0; 8], [5.0, 1.0, 0.0]));
    d.obj(62, SKETCH_POINT, point(origin, [0.0, 0.0, 0.0]));
    let pts = points(&d.segment());
    assert!(pts[&60].fixed);
    assert!(!pts[&61].fixed);
    assert!(pts[&62].fixed);
}

/// A relation with its members (`(reference, u32 ordinal)` each), the
/// property block, `own` (the class's own part), the sketch, the mask and
/// the members in semantic order.
fn relation(own: &[u8], mask: u64) -> Vec<u8> {
    [
        &[1][..],
        &u32b(2),
        &r(52),
        &u32b(0),
        &r(58),
        &u32b(0),
        &genesis(2),
        own,
        &r(40),
        &mask.to_le_bytes(),
        &u32b(2),
        &r(58),
        &r(52),
        &[0],
    ]
    .concat()
}

/// The tangency class's three bytes, for the members in their semantic
/// order (the reference model `con_smooth`: `1 0 1`, the spline's start on
/// the arc's end, the directions agreeing); none for the shared class and
/// for bytes that are not 0 or 1.
#[test]
fn a_tangency_relation_names_its_ends_and_direction() {
    let mut d = design(11);
    d.obj(70, TANGENCY_CONSTRAINT, relation(&[1, 0, 1], 0x200));
    d.obj(71, SKETCH_CONSTRAINT, relation(&[], 0x100));
    d.obj(72, TANGENCY_CONSTRAINT, relation(&[2, 0, 1], 0x100));
    let seg = d.segment();
    let read = |id: u64| {
        let c = parse_constraint(&seg, seg.object(id).unwrap()).unwrap();
        (c.mask, c.entities.clone(), tangency_flags(&seg, id, &c))
    };
    assert_eq!(read(70), (0x200, vec![58, 52], Some([1, 0, 1])));
    assert_eq!(read(71), (0x100, vec![58, 52], None));
    assert_eq!(read(72).2, None);
}

/// An angular dimension's record up to its measurement: the reference to
/// record 0 and the two lines with their ordinals, the property block, the
/// measurement, then (unread here) the text frame.
fn angular(angle: f64, quadrant: u32, zero: [u8; 2], points: &[f64]) -> Vec<u8> {
    [
        &[1][..],
        &u32b(3),
        &r(0),
        &u32b(4),
        &r(52),
        &u32b(1),
        &r(58),
        &u32b(0),
        &genesis(0),
        &f64s(&[angle]),
        &u32b(quadrant),
        &zero,
        &u32b(quadrant),
        &f64s(points),
        &[0; 91],
    ]
    .concat()
}

/// The measurement of the reference model `dim_angular` (30°, quadrant 3:
/// the supplement of the angle between `P0 - P1` and `P2 - P3`), read with
/// its points; one whose angle is not what its quadrant says of its
/// points, or whose bytes are not the layout's, is not read.
#[test]
fn an_angular_dimension_keeps_its_quadrant() {
    let rise = 4.0 * 30f64.to_radians().tan();
    let points = [
        4.0, 0.0, 0.0, 0.0, 0.0, 0.0, // first line
        0.0, 0.0, 0.0, 4.0, rise, 0.0, // second line
        1.2045, 0.2815, 0.0, 1.2369, // arc point, arc radius
    ];
    let angle = std::f64::consts::FRAC_PI_6;
    let mut d = design(11);
    d.obj(80, ANGULAR_DIMENSION, angular(angle, 3, [0, 0], &points));
    d.obj(81, ANGULAR_DIMENSION, angular(angle, 0, [0, 0], &points));
    d.obj(82, ANGULAR_DIMENSION, angular(angle, 3, [0, 1], &points));
    d.obj(83, ANGULAR_DIMENSION, angular(angle, 7, [0, 0], &points));
    let seg = d.segment();
    let read = |id: u64| angular_measurement(&seg, seg.object(id).unwrap());
    let m = read(80).expect("the measurement reads");
    assert_eq!((m.quadrant, m.quadrant_word), (Some(3), Some(3)));
    assert_eq!(m.angle, Some(angle));
    assert_eq!(
        m.points,
        Some(vec![
            [4.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [4.0, rise, 0.0],
        ])
    );
    assert_eq!(m.arc_point, Some([1.2045, 0.2815, 0.0]));
    assert_eq!(m.arc_radius, Some(1.2369));
    // Quadrant 0 says 150° of these points.
    assert_eq!(read(81), None);
    assert_eq!(read(82), None);
    assert_eq!(read(83), None);
}
