// SPDX-License-Identifier: MIT
//! A triangle of 3e-9 mm² that an arc and two lines meeting just outside
//! it bound is a region of a sketch on a face too (mitcad#5975,
//! [`own_area_regions`]).
//!
//! The curves are a reported design's sketch as the model solved it (the
//! import's trace, every curve that bounds profiles): a half ring 1.8e-4 mm
//! wide between the arc `c70` (radius 49) and the circle `c71` (radius
//! 49.00018), crossed at its left end by the line `c80` from the centre and
//! the line `c82`, whose corner lies 9e-5 mm outside the arc. The arc and
//! the two lines bound a triangle with sides of 6.4e-5, 9e-5 and 1.2e-4 mm.
//! The arrangement of the curves has it as a face; on a face, where the
//! face's edges are automatic boundaries, each piece was given the first
//! own area whose sampled outline holds a point inside it, and the outline
//! of the area beyond the circle (its arc sampled every 5 degrees, the
//! chords up to 0.04 mm inside the circle) held the triangle's point: the
//! triangle was taken for a piece of that area and was no region at all.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::geometry::Curve2;
use crate::ids::{EntityUid, FeatureUid};
use crate::regions::{Region, RegionCurve, own_area_regions, regions};
use crate::topo::{CurveId, EdgeName, FaceName};

fn line(id: u32, a: [f64; 2], b: [f64; 2]) -> RegionCurve {
    RegionCurve::new(EntityUid(id), Curve2::Line { a, b })
}

fn arc(id: u32, center: [f64; 2], radius: f64, start: f64, end: f64) -> RegionCurve {
    RegionCurve::new(
        EntityUid(id),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        },
    )
}

fn circle(id: u32, center: [f64; 2], radius: f64) -> RegionCurve {
    RegionCurve::new(
        EntityUid(id),
        Curve2::Circle {
            center,
            radius,
            start: 0.0,
        },
    )
}

/// The sketch's curves that bound profiles, at the solved positions the
/// import's trace gives (its construction lines left out).
pub(crate) fn sketch() -> Vec<RegionCurve> {
    let origin = [-3.623699354268728e-15, -4.17755059652776e-14];
    vec![
        line(
            60,
            [48.99990833917126, -30.0],
            [48.99990833917121, -0.09477738556899508],
        ),
        line(61, [48.999908339171256, -30.0], [51.750000000000014, -30.0]),
        arc(
            62,
            [51.750000000000014, -20.000000000000007],
            9.999999999999993,
            -FRAC_PI_2,
            0.0,
        ),
        line(
            63,
            [61.750000000000014, -20.000000000000007],
            [61.75000000000001, -8.917650485828207e-15],
        ),
        arc(
            64,
            origin,
            61.750000000000014,
            5.321110199101115e-16,
            3.1415926535897922,
        ),
        line(
            65,
            [-61.75000000000001, 1.6948183510607676e-31],
            [-61.75000000000001, -20.000000000000007],
        ),
        arc(
            66,
            [-51.750000000000014, -20.000000000000007],
            9.999999999999993,
            PI,
            4.71238898038469,
        ),
        line(
            67,
            [-51.750000000000014, -30.0],
            [-49.000091660828744, -30.0],
        ),
        line(
            68,
            [-49.000091660790716, -0.09477738556892164],
            [-49.000091660828744, -30.000000000000004],
        ),
        line(
            69,
            [-48.999908339171235, -0.09477738556898314],
            [-49.000091660790716, -0.09477738556892164],
        ),
        arc(
            70,
            origin,
            48.999999999999964,
            -0.0019342335646281208,
            3.143526887154421,
        ),
        circle(
            71,
            [-4.7165253727480235e-12, 1.3789521565531467e-12],
            49.0001833212576,
        ),
        circle(
            73,
            [3.3828277011509164e-13, 1.2429494863618243e-13],
            44.50000000000006,
        ),
        circle(
            74,
            [7.196691444127437e-13, 4.0290064110518576e-13],
            47.000000000000036,
        ),
        line(
            75,
            [30.369224513257247, 35.87074298733537],
            [-30.369224513255276, 35.87074298733546],
        ),
        line(
            76,
            [8.304983429480807e-13, 4.85563827481002e-13],
            [30.369224513257247, 35.87074298733537],
        ),
        line(
            77,
            [30.369224513257247, 35.87074298733537],
            [31.66153193935249, 37.39715758254019],
        ),
        line(
            80,
            [-0.00013952054040549611, 4.0226469258910606e-13],
            [-31.661671459892094, 37.3971575825402],
        ),
        line(
            81,
            [31.66153193935249, 37.39715758254019],
            [31.66153193935242, 31.269752081739014],
        ),
        line(
            82,
            [-31.661671459892094, 37.3971575825402],
            [-31.661671459892116, 31.269610812510013],
        ),
        line(
            83,
            [-1.0848340433181847e-12, 2.277682586517036e-12],
            [-31.6616714598921, 34.73526393113837],
        ),
        line(
            84,
            [-0.00013952053923929457, 2.471289580828518e-12],
            [31.66153193935255, 34.73526393113833],
        ),
        line(
            85,
            [-49.00018332125138, -1.1630417307656403e-11],
            [-49.00018332124398, -30.000000000013],
        ),
        line(
            86,
            [-49.00018332124398, -30.000000000013],
            [-44.499899070077966, -30.00000000001368],
        ),
        line(
            87,
            [-44.499899070077966, -30.00000000001368],
            [-44.499899070078094, -0.09477738556899341],
        ),
        line(
            88,
            [44.50000000000056, -7.875516496443049e-12],
            [48.99990833917126, -8.026795745888965e-12],
        ),
        line(
            89,
            [48.99990833917126, -8.026795745888965e-12],
            [48.99990833917126, -30.000000000008136],
        ),
        line(
            90,
            [48.99990833917126, -30.000000000008136],
            [44.49999999999686, -30.00000000000806],
        ),
        line(
            91,
            [44.49999999999686, -30.00000000000806],
            [44.50000000000056, -7.875516496443049e-12],
        ),
        line(
            92,
            [-31.661671459892116, 31.269610812510013],
            [-31.6616714598921, 25.88841296602705],
        ),
        line(
            93,
            [-35.66167145989207, 18.96020973575156],
            [-41.72921971060649, 15.457109119880583],
        ),
        line(
            94,
            [-31.661671459892077, 21.26961081251001],
            [-19.94957924981374, 21.269610812509963],
        ),
        line(
            95,
            [31.661531939352702, 31.269610812509956],
            [31.66521174177796, 25.811805143084392],
        ),
        line(
            96,
            [35.725150374257815, 18.85473310888124],
            [41.72908019006655, 15.457109119880466],
        ),
        arc(
            97,
            [39.665209923447996, 25.81719896149674],
            8.00000000000006,
            -3.140918426237168,
            -2.085764837225413,
        ),
        arc(
            98,
            [-39.66167145989202, 25.888412966027044],
            7.999999999999952,
            -1.0471975511966014,
            8.881784197001343e-16,
        ),
        line(
            99,
            [41.72908019006655, 15.457109119880466],
            [41.72925671272545, 15.457009225704669],
        ),
        line(
            100,
            [31.661531939352702, 31.269610812509956],
            [31.66153193935249, 37.39715758254019],
        ),
        line(
            101,
            [41.72925671272545, 15.457009225704669],
            [35.61921589199782, 18.91575474325732],
        ),
        line(
            102,
            [-35.66167145989207, 18.96020973575156],
            [-41.72921971060649, 15.457109119880583],
        ),
    ]
}

/// The automatic boundary of the face the sketch lies on: an edge round
/// all of the sketch's curves (standing in for the face's own edges).
pub(crate) fn face_edge() -> RegionCurve {
    let edge = EdgeName::new(
        FaceName::new(FeatureUid(2), "end", None),
        FaceName::new(FeatureUid(2), "side", None),
    )
    .with_index(0);
    let mut curve = circle(0, [0.0, 0.0], 100.0);
    curve.uid = CurveId::FaceEdge(Box::new(edge.into()));
    curve
}

/// The corner of `c80` and `c82`, 9e-5 mm outside the arc `c70`.
const CORNER: [f64; 2] = [-31.661671459892094, 37.3971575825402];

/// The region of 1e-9 to 1e-8 mm² at the corner, with the curves of its
/// key.
fn triangle(found: &[Region]) -> Option<(&Region, Vec<String>)> {
    found
        .iter()
        .filter(|r| r.area > 1e-9 && r.area < 1e-8)
        .find(|r| {
            r.outline
                .iter()
                .all(|p| (p[0] - CORNER[0]).hypot(p[1] - CORNER[1]) < 1e-3)
        })
        .map(|r| {
            let mut curves: Vec<String> = r
                .profile
                .key
                .segments()
                .map(|s| s.curve.to_string())
                .collect();
            curves.sort();
            curves.dedup();
            (r, curves)
        })
}

#[test]
fn the_curves_bound_the_triangle_beside_the_half_ring() {
    let own = sketch();
    let plain = regions(&own);
    let (_, curves) = triangle(&plain).expect("the arrangement's triangle at the corner");
    assert_eq!(curves, ["c70", "c80", "c82"]);
}

#[test]
fn on_a_face_the_triangle_stays_a_region_of_its_own() {
    let own = sketch();
    let plain = regions(&own);
    let found = own_area_regions(&own, &[face_edge()]);
    let (region, curves) =
        triangle(&found.regions).expect("the triangle at the corner, a region on the face");
    assert_eq!(curves, ["c70", "c80", "c82"]);
    let (expected, _) = triangle(&plain).expect("the arrangement's triangle");
    assert_eq!(region.profile.key, expected.profile.key);
    // The face's edge cuts no own area: every region of the sketch's own
    // curves is a region on the face, as it is.
    for area in &plain {
        assert!(
            found
                .regions
                .iter()
                .any(|r| r.profile.key == area.profile.key),
            "the area {} of {:.3e} mm² is no region on the face",
            area.profile.key,
            area.area
        );
    }
}
