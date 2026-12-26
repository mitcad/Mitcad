// SPDX-License-Identifier: MIT
//! The thickness of the NACA 6-series and 6A-series profiles (mitcad#6187)
//! by the conformal mapping that defines them (NASA TM X-3069,
//! <https://ntrs.nasa.gov/citations/19740025318>).
//!
//! The mapping takes a circle to a near circle, `z = e^(ψ + iθ)` with
//! `θ = φ - ε`, and that to the airfoil by `z + 1/z`. A family is one pair
//! of functions ψ(φ) and ε(φ); a thickness is one factor of both. So a
//! section of another thickness is the family's own, not a table scaled in
//! height: its leading edge and its pressure change with the thickness.
//!
//! ψ is a cosine series here and ε the sine series of the same
//! coefficients, which are conjugate as the mapping needs them. The reports
//! print ψ and ε only in part, so the coefficients are fitted to the
//! published thickness forms of each family, all its thicknesses at once,
//! by `tools/airfoil-mapping-fit.py`. The largest difference from those
//! tables is 9e-6 of the chord for 63, 64 and 66, 4.5e-5 for 65 (at the
//! rear of the thickest sections, where its table is less even) and 3.2e-5
//! for the 6A families.

use std::f64::consts::{LN_2, PI};

/// A family's functions ψ and ε.
#[derive(Debug, PartialEq)]
pub(super) struct Mapping {
    /// The factor of `(1 - u) ln(1 - u)`, `u = e^(-iφ)`, which gives the
    /// mapped shape an angle at its end; 0 for a sharp trailing edge.
    wedge: f64,
    /// The coefficients of `cos nφ` in ψ and of `sin nφ` in ε, from n = 0.
    waves: &'static [f64],
}

// The tables below are printed by `tools/airfoil-mapping-fit.py`.

pub(super) static SERIES_63: Mapping = Mapping {
    wedge: 0.0,
    waves: &[
        0.0901682, -0.0695048, -0.0205338, -0.0021085, 0.0026280, -0.0015366, 0.0012977,
        -0.0009066, 0.0008791, -0.0007464, 0.0005652, -0.0003937, 0.0003008, -0.0002295, 0.0001554,
        -0.0000960, 0.0000471, -0.0000210, 0.0000074, -0.0000002, 0.0000054, 0.0000009, 0.0000071,
        -0.0000088, 0.0000166, -0.0000147, 0.0000200, -0.0000121, 0.0000123, -0.0000038, 0.0000051,
        -0.0000011, 0.0000013,
    ],
};
pub(super) static SERIES_64: Mapping = Mapping {
    wedge: 0.0,
    waves: &[
        0.0893526, -0.0652938, -0.0221867, -0.0034542, 0.0030686, -0.0019884, 0.0010028,
        -0.0007531, 0.0008522, -0.0006431, 0.0003311, -0.0001512, 0.0001284, -0.0001044,
        -0.0000062, 0.0000511, -0.0001063, 0.0000442, -0.0000858, 0.0000579, -0.0000901, 0.0000327,
        -0.0000369, 0.0000052, -0.0000179, -0.0000039, 0.0000028, -0.0000105, 0.0000046,
        -0.0000038, 0.0000033, -0.0000027, 0.0000015,
    ],
};
pub(super) static SERIES_65: Mapping = Mapping {
    wedge: 0.0,
    waves: &[
        0.0902067, -0.0565859, -0.0242773, -0.0050028, 0.0041016, -0.0011309, 0.0019733,
        -0.0010930, 0.0014159, -0.0009580, 0.0001470, -0.0010306, -0.0004729, -0.0010195,
        -0.0008756, -0.0009343, -0.0009184, -0.0007613, -0.0007895, -0.0005317, -0.0005569,
        -0.0003047, -0.0003027, -0.0001389, -0.0001243, -0.0000323, -0.0000124, -0.0000054,
        0.0000148,
    ],
};
pub(super) static SERIES_66: Mapping = Mapping {
    wedge: 0.0,
    waves: &[
        0.0921620, -0.0501501, -0.0289433, -0.0126356, 0.0007677, -0.0017056, 0.0020372,
        -0.0019731, 0.0008348, -0.0007732, 0.0007135, -0.0002629, 0.0000631, -0.0000757,
        -0.0000473, 0.0001773, -0.0001657, 0.0001277, -0.0002158, 0.0001603, -0.0001213, 0.0001067,
        -0.0000898, 0.0000260, -0.0000249, 0.0000052, 0.0000087, -0.0000147, 0.0000104, -0.0000102,
        0.0000087, -0.0000032, 0.0000031,
    ],
};
pub(super) static SERIES_63A: Mapping = Mapping {
    wedge: -0.000459,
    waves: &[
        0.0955732, -0.0613130, -0.0170335, -0.0034465, 0.0018398, -0.0028541, 0.0009130,
        -0.0015928, 0.0009641, -0.0009660, 0.0008142, -0.0005531, 0.0005107, -0.0003655, 0.0003415,
        -0.0002058, 0.0002130, -0.0000992, 0.0000983, -0.0000528, 0.0000443, -0.0000365, 0.0000077,
        0.0000024, -0.0000405, 0.0000248, -0.0000394, 0.0000105, -0.0000159,
    ],
};
pub(super) static SERIES_64A: Mapping = Mapping {
    wedge: -0.0023898,
    waves: &[
        0.0948030, -0.0603631, -0.0171184, -0.0045841, 0.0029893, -0.0032945, 0.0010803,
        -0.0016919, 0.0011469, -0.0010786, 0.0007574, -0.0004590, 0.0004860, -0.0003486, 0.0003021,
        -0.0001433, 0.0001547, -0.0000890, 0.0000907, -0.0000323, 0.0000121, -0.0000082,
        -0.0000092, 0.0000054, -0.0000400, 0.0000263, -0.0000245, 0.0000016, -0.0000063,
    ],
};
pub(super) static SERIES_65A: Mapping = Mapping {
    wedge: -0.0085152,
    waves: &[
        0.0950762, -0.0601165, -0.0169296, -0.0063611, 0.0032905, -0.0029671, 0.0014244,
        -0.0019270, 0.0012045, -0.0008938, 0.0004919, -0.0003295, 0.0003142, -0.0001021, 0.0001571,
        -0.0001140, 0.0001697, -0.0001470, 0.0001856, -0.0001837, 0.0001888, -0.0001696, 0.0001342,
        -0.0001029, 0.0000360, -0.0000171, -0.0000191, 0.0000126, -0.0000115,
    ],
};

/// The factor's range looked in: 0 is no thickness, 4 over 40 %.
const MOST_FACTOR: f64 = 4.0;
/// The angles between which every family is thickest.
const THICKEST: (f64, f64) = (1.0, 2.5);
/// Closer to the leading edge than this station the thickness is its
/// straight line to rounding.
const NOSE: f64 = 1e-5;

/// The mapping's point at an angle: the section's coordinates before they
/// are brought to a chord of 1, and their derivatives by the angle.
struct Mapped {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
}

impl Mapping {
    /// ψ, ε and their derivatives at `phi`.
    fn functions(&self, phi: f64) -> [f64; 4] {
        let (sin, cos) = phi.sin_cos();
        let [mut psi, mut eps, mut psi_1, mut eps_1] = [0.0f64; 4];
        let (mut c, mut s) = (1.0f64, 0.0f64);
        for (n, a) in self.waves.iter().enumerate() {
            let n = n as f64;
            psi += a * c;
            eps += a * s;
            psi_1 -= n * a * s;
            eps_1 += n * a * c;
            (c, s) = (c * cos - s * sin, s * cos + c * sin);
        }
        if self.wedge != 0.0 && phi > 0.0 {
            // 1 - u in polar form.
            let radius = 2.0 * (0.5 * phi).sin();
            let angle = 0.5 * (PI - phi);
            let (sb, cb) = angle.sin_cos();
            let ln = radius.ln();
            psi += self.wedge * radius * (cb * ln - sb * angle);
            eps -= self.wedge * radius * (sb * ln + cb * angle);
            psi_1 += self.wedge * (sin * (ln + 1.0) - cos * angle);
            eps_1 -= self.wedge * (cos * (ln + 1.0) + sin * angle);
        }
        [psi, eps, psi_1, eps_1]
    }

    /// ψ's second derivative at the leading edge, `φ = π`, where the first
    /// is zero.
    fn nose_bend(&self) -> f64 {
        let mut sign = 1.0f64;
        let mut bend = 0.0f64;
        for (n, a) in self.waves.iter().enumerate() {
            let n = n as f64;
            bend -= sign * n * n * a;
            sign = -sign;
        }
        bend - self.wedge * (LN_2 + 1.5)
    }

    fn at(&self, factor: f64, phi: f64) -> Mapped {
        let [psi, eps, psi_1, eps_1] = self.functions(phi).map(|v| factor * v);
        let (sin, cos) = (phi - eps).sin_cos();
        let turn = 1.0 - eps_1;
        let (sinh, cosh) = (psi.sinh(), psi.cosh());
        Mapped {
            x: 2.0 * cosh * cos,
            y: 2.0 * sinh * sin,
            dx: 2.0 * (sinh * cos * psi_1 - cosh * sin * turn),
            dy: 2.0 * (cosh * sin * psi_1 + sinh * cos * turn),
        }
    }

    /// The x of the leading and the trailing edge.
    fn ends(&self, factor: f64) -> (f64, f64) {
        (self.at(factor, PI).x, self.at(factor, 0.0).x)
    }

    /// The greatest thickness on a chord of 1.
    fn thickness(&self, factor: f64) -> f64 {
        let (front, back) = self.ends(factor);
        let phi = bisected(THICKEST, |phi| self.at(factor, phi).dy < 0.0);
        2.0 * self.at(factor, phi).y / (back - front)
    }
}

/// Where `after` turns from false to true in the range.
fn bisected((mut low, mut high): (f64, f64), after: impl Fn(f64) -> bool) -> f64 {
    loop {
        let middle = 0.5 * (low + high);
        if middle <= low || middle >= high {
            return middle;
        }
        if after(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
}

/// A family's thickness distribution of one thickness, on a chord of 1.
#[derive(Debug, Clone, Copy)]
pub(super) struct MappedThickness {
    mapping: &'static Mapping,
    factor: f64,
    /// The leading edge's x and the chord's length before they are 0 and 1.
    front: f64,
    length: f64,
    /// Half the thickness's derivative by the station at the leading edge.
    nose: f64,
}

impl MappedThickness {
    /// The family's section whose greatest thickness is `thickness`, more
    /// than 0 and at most 30 % of the chord.
    pub(super) fn new(mapping: &'static Mapping, thickness: f64) -> Self {
        let factor = bisected((0.0, MOST_FACTOR), |f| mapping.thickness(f) > thickness);
        let (front, back) = mapping.ends(factor);
        let length = back - front;
        // At the leading edge x starts with the square of the angle from it
        // and y with the angle itself.
        let [psi, _, _, eps_1] = mapping.functions(PI).map(|v| factor * v);
        let turn = 1.0 - eps_1;
        let square = psi.cosh() * turn * turn - psi.sinh() * factor * mapping.nose_bend();
        Self {
            mapping,
            factor,
            front,
            length,
            nose: -mapping.at(factor, PI).dy / (length * square).sqrt(),
        }
    }

    /// Half the thickness at the station `s` and its derivative by `s`
    /// (`ThicknessOnMeanLine::half_thickness`).
    pub(super) fn at(&self, s: f64) -> [f64; 2] {
        if s < NOSE {
            return [self.nose * s, self.nose];
        }
        if s >= 1.0 {
            let end = self.mapping.at(self.factor, 0.0);
            return [end.y / self.length, 0.0];
        }
        // The angle of the station, by Newton's method on the station: it
        // is nearly a straight line of the angle.
        let station = |p: &Mapped| ((p.x - self.front) / self.length).max(0.0).sqrt();
        let mut phi = 2.0 * s.acos();
        for _ in 0..30 {
            let point = self.mapping.at(self.factor, phi);
            let now = station(&point);
            let slope = 0.5 * point.dx / (now * self.length);
            let step = ((now - s) / slope).clamp(-0.2, 0.2);
            if !step.is_finite() {
                break;
            }
            phi = (phi - step).clamp(1e-9, PI - 1e-9);
            if step.abs() < 1e-12 {
                break;
            }
        }
        let point = self.mapping.at(self.factor, phi);
        [point.y / self.length, 2.0 * s * point.dy / point.dx]
    }
}
