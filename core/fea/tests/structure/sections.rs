// SPDX-License-Identifier: MIT
//! The cross-section solver against closed-form section properties:
//! a rectangle's torsion constant (Saint-Venant's series) and shear areas,
//! a round tube's, a thin channel's shear centre, a rotated section's
//! principal axes.

use mitcad_fea::{Control, SectionShape, section_properties};

use crate::common::relative;

/// Saint-Venant's torsion constant of an `a` by `b` rectangle (`a ≥ b`):
/// `(a b³ / 3) (1 − (192 / π⁵)(b / a) Σ tanh(n π a / 2b) / n⁵)`, n odd.
fn rectangle_torsion(a: f64, b: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let sum: f64 = (0..200)
        .map(|k| {
            let n = (2 * k + 1) as f64;
            (n * pi * a / (2.0 * b)).tanh() / n.powi(5)
        })
        .sum();
    a * b.powi(3) / 3.0 * (1.0 - 192.0 / pi.powi(5) * (b / a) * sum)
}

/// A 20 by 10 rectangle: area and second moments exact, the torsion
/// constant within 1 % of the series on the finest mesh and closer than
/// on a coarse one, the shear areas 5/6 of the area, the shear centre at
/// the centroid, the principal axes along y and z.
#[test]
fn rectangle() {
    let shape = SectionShape::rectangle(20.0, 10.0);
    let expected = rectangle_torsion(20.0, 10.0);
    let coarse = section_properties(&shape, Some(5.0), &Control::none()).expect("coarse");
    let fine = section_properties(&shape, Some(0.5), &Control::none()).expect("fine");
    let default = section_properties(&shape, None, &Control::none()).expect("default");
    assert!(relative(fine.area, 200.0) < 1e-12, "area {}", fine.area);
    assert!(
        relative(fine.i_y, 20.0 * 1000.0 / 12.0) < 1e-10,
        "I_y {}",
        fine.i_y
    );
    assert!(
        relative(fine.i_z, 10.0 * 8000.0 / 12.0) < 1e-10,
        "I_z {}",
        fine.i_z
    );
    assert!(fine.i_yz.abs() < 1e-8, "I_yz {}", fine.i_yz);
    let fine_error = relative(fine.torsion_constant, expected);
    let coarse_error = relative(coarse.torsion_constant, expected);
    assert!(
        fine_error < 0.01,
        "J {} against {expected}",
        fine.torsion_constant
    );
    assert!(
        fine_error < coarse_error,
        "errors {coarse_error} (coarse), {fine_error} (fine)"
    );
    assert!(
        relative(default.torsion_constant, expected) < 0.01,
        "J {} on the default mesh",
        default.torsion_constant
    );
    for area in fine.shear_areas {
        assert!(
            relative(area, 200.0 * 5.0 / 6.0) < 0.01,
            "shear area {area}"
        );
    }
    // The centroid exactly, the shear centre within the mesh's error (the
    // mesh is not symmetric).
    for c in fine.centroid {
        assert!(c.abs() < 1e-9, "centroid {:?}", fine.centroid);
    }
    for c in fine.shear_centre {
        assert!(c.abs() < 0.02, "shear centre {:?}", fine.shear_centre);
    }
    // Principal axis 1 along y (the larger ∫ y² dA): bending about it
    // takes ∫ z² dA.
    assert!(fine.principal_angle.abs() < 1e-9);
    assert!(relative(fine.principal[0], fine.i_y) < 1e-12);
    assert!(relative(fine.principal[1], fine.i_z) < 1e-12);
    // The largest torsional shear stress: in the middle of the long side,
    // T / (k a b²) with k = 0.246 for a / b = 2 (Timoshenko and Goodier,
    // table 10.1).
    let tau = 1.0 / (0.246 * 20.0 * 100.0);
    assert!(
        relative(fine.torsion_stress, tau) < 0.03,
        "torsion stress {} against {tau}",
        fine.torsion_stress
    );
}

/// A round tube's torsion constant is its polar moment, its shear centre
/// its centre.
#[test]
fn round_tube() {
    let shape = SectionShape::tube(50.0, 40.0, 180);
    let properties = section_properties(&shape, None, &Control::none()).expect("tube");
    let polar = properties.i_y + properties.i_z;
    assert!(
        relative(properties.torsion_constant, polar) < 0.01,
        "J {} against I_p {polar}",
        properties.torsion_constant
    );
    let exact = std::f64::consts::PI / 2.0 * (50f64.powi(4) - 40f64.powi(4));
    assert!(relative(polar, exact) < 0.01, "I_p {polar} against {exact}");
    for c in properties.shear_centre {
        assert!(c.abs() < 0.05, "shear centre {:?}", properties.shear_centre);
    }
}

/// A thin channel's shear centre lies outside its web, at
/// `e = 3 b² / (6 b + h)` from the web's middle line (thin-walled
/// theory), and its torsion constant is about `Σ b t³ / 3`.
#[test]
fn channel_shear_centre() {
    let (h, b, t): (f64, f64, f64) = (100.0, 50.0, 1.0);
    let (w, f) = (t / 2.0, h / 2.0);
    let shape = SectionShape {
        outer: vec![
            [-w, -f - w],
            [b, -f - w],
            [b, -f + w],
            [w, -f + w],
            [w, f - w],
            [b, f - w],
            [b, f + w],
            [-w, f + w],
        ],
        holes: Vec::new(),
    };
    let properties = section_properties(&shape, None, &Control::none()).expect("channel");
    let e = 3.0 * b * b / (6.0 * b + h);
    assert!(
        relative(-properties.shear_centre[0], e) < 0.04,
        "shear centre {:?}, expected y = {}",
        properties.shear_centre,
        -e
    );
    assert!(properties.shear_centre[1].abs() < 0.05);
    let thin = (h + 2.0 * b) * t.powi(3) / 3.0;
    assert!(
        relative(properties.torsion_constant, thin) < 0.1,
        "J {} against {thin}",
        properties.torsion_constant
    );
}

/// The same rectangle turned by 30°: the same principal values, the
/// principal angle 30°, the same torsion constant.
#[test]
fn rotated_rectangle() {
    let straight = section_properties(&SectionShape::rectangle(20.0, 10.0), None, &Control::none())
        .expect("straight");
    let (s, c) = 30f64.to_radians().sin_cos();
    let turned = SectionShape {
        outer: SectionShape::rectangle(20.0, 10.0)
            .outer
            .iter()
            .map(|p| [c * p[0] - s * p[1] + 7.0, s * p[0] + c * p[1] - 3.0])
            .collect(),
        holes: Vec::new(),
    };
    let turned = section_properties(&turned, None, &Control::none()).expect("turned");
    assert!((turned.principal_angle - 30f64.to_radians()).abs() < 1e-9);
    assert!(relative(turned.principal[0], straight.principal[0]) < 1e-9);
    assert!(relative(turned.principal[1], straight.principal[1]) < 1e-9);
    assert!((turned.centroid[0] - 7.0).abs() < 1e-9 && (turned.centroid[1] + 3.0).abs() < 1e-9);
    assert!(relative(turned.torsion_constant, straight.torsion_constant) < 0.01);
}

/// A section that cannot be used is refused in words.
#[test]
fn refusals() {
    let flat = SectionShape {
        outer: vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]],
        holes: Vec::new(),
    };
    let error = section_properties(&flat, None, &Control::none()).expect_err("flat");
    assert_eq!(error.to_string(), "the section's outline encloses no area");
    let outside = SectionShape {
        holes: vec![vec![[30.0, 0.0], [31.0, 0.0], [31.0, 1.0]]],
        ..SectionShape::rectangle(20.0, 10.0)
    };
    let error = section_properties(&outside, None, &Control::none()).expect_err("outside");
    assert_eq!(
        error.to_string(),
        "a hole of the section is not inside its outline"
    );
}
