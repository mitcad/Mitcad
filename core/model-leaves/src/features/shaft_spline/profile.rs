// SPDX-License-Identifier: MIT
//! The outlines of shaft splines (mitcad#2646; reference/holes-machine-elements.md "Shaft
//! splines"), worked out here without a geometry kernel: the sizes the
//! standards give, and the closed loop of named segments a Shaft Spline
//! feature sweeps along its shaft or bore.
//!
//! - **ISO 4156** (involute, module m, z teeth, pressure angle 30, 37.5 or
//!   45 degrees, flat or fillet root): pitch diameter m z, the teeth's and
//!   spaces' arc width at the pitch circle half the circular pitch (π m /
//!   2). Major and minor diameters of the basic profile: external
//!   m (z + 1), m (z + 0.9), m (z + 0.8) and m (z - 1.5) (30 degrees, flat
//!   root), m (z - 1.8) (30, fillet root), m (z - 1.4) (37.5), m (z - 1.2)
//!   (45); internal m (z + 1.5), m (z + 1.8), m (z + 1.4), m (z + 1.2) and
//!   m (z - 1), m (z - 0.9), m (z - 0.8). Root fillets 0.2 m (flat root),
//!   0.4 m, 0.3 m, 0.25 m (fillet root).
//! - **DIN 5480** (involute, 30 degrees, reference diameter d_B, module m,
//!   z teeth): pitch diameter m z, profile shift x m = (d_B - m z - 1.1 m)
//!   / 2 (x from -0.05 to 0.45, which picks one or two tooth counts for a
//!   size), the tooth's (and the hub's space's) arc width at the pitch circle π m / 2 + 2 x m tan
//!   30°; shaft d_B - 0.2 m and d_B - 2.2 m, hub d_B and d_B - 2 m; root
//!   fillets 0.16 m.
//! - **ISO 14** (straight-sided, centred on the minor diameter): the light
//!   and medium series' sizes N x d x D with their key width B
//!   ([`ISO_14`]); the keys' sides parallel to their middle, sharp corners.
//!
//! A fit class's deviation (`h`, `f`, `e`, `d`: ISO 286's fundamental
//! deviation of a shaft, [`deviation`]) thins only the external spline: an
//! involute tooth by the deviation at the pitch circle, its major and minor
//! diameters by the deviation over tan α (as a profile shift does); a
//! straight-sided key's width, minor and major diameters each by the
//! deviation of their own size. The internal spline is H: its basic
//! profile.
//!
//! An involute flank is the involute of the base circle (m z cos α),
//! fitted as a B-spline within [`FIT_TOLERANCE`]; below the base circle it
//! goes on as the radial line the involute starts along. Each root corner
//! is a circular fillet of the standard's radius tangent to the flank and
//! to the root circle; where a space has no room for two, one full round
//! tangent to both flanks touches the root circle at the space's middle (a
//! fillet root's usual shape).
//!
//! Outlines are in the spline's plane coordinates, the axis at the origin:
//! an external spline's tooth k (from 1) centred at `phase + (k - 1) 2π /
//! z` from the x axis, an internal spline's space there (so that the
//! internal spline takes its mate's teeth). Segment names are the faces'
//! roles: `tip(k)` and `root(k)` the arcs at the tips and roots (an
//! internal spline's tips on its minor circle, its roots on its major
//! one), `flank_a(k)` on the clockwise side of tooth or space k seen along
//! the axis and `flank_b(k)` on the other, `form_a(k)`, `form_b(k)` the
//! radial lines below the base circle, `fillet_a(k)`, `fillet_b(k)` the
//! root fillets.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::features::gear_profile::{FIT_TOLERANCE, fit, involute, placed};
use crate::profile::SegmentGeometry;
use mitcad_model_base::segments::NamedSegment;

/// The fewest and most teeth of an involute spline.
pub const MIN_TEETH: f64 = 6.0;
pub const MAX_TEETH: f64 = 100.0;

/// Which standard a spline follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplineStandard {
    /// Involute splines by module (30, 37.5 or 45 degrees).
    #[serde(rename = "iso_4156")]
    Iso4156,
    /// Involute splines by reference diameter (30 degrees).
    #[serde(rename = "din_5480")]
    Din5480,
    /// Straight-sided splines of the light and medium series.
    #[serde(rename = "iso_14")]
    Iso14,
}

impl SplineStandard {
    /// As a callout writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Iso4156 => "ISO 4156",
            Self::Din5480 => "DIN 5480",
            Self::Iso14 => "ISO 14",
        }
    }
}

/// An ISO 4156 spline's root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplineRoot {
    /// A flat root with small fillets (30 degrees only).
    Flat,
    /// A full round root.
    Fillet,
}

/// The fit class of the external spline (the internal one is H).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplineFit {
    /// No clearance: the basic profile.
    #[default]
    H,
    F,
    E,
    D,
}

impl SplineFit {
    pub fn letter(self) -> &'static str {
        match self {
            Self::H => "h",
            Self::F => "f",
            Self::E => "e",
            Self::D => "d",
        }
    }
}

/// ISO 286's fundamental deviations of shafts d, e and f (µm) for nominal
/// sizes up to each first value (mm).
const ISO_286: &[(f64, [f64; 3])] = &[
    (3.0, [-20.0, -14.0, -6.0]),
    (6.0, [-30.0, -20.0, -10.0]),
    (10.0, [-40.0, -25.0, -13.0]),
    (18.0, [-50.0, -32.0, -16.0]),
    (30.0, [-65.0, -40.0, -20.0]),
    (50.0, [-80.0, -50.0, -25.0]),
    (80.0, [-100.0, -60.0, -30.0]),
    (120.0, [-120.0, -72.0, -36.0]),
    (180.0, [-145.0, -85.0, -43.0]),
    (250.0, [-170.0, -100.0, -50.0]),
    (315.0, [-190.0, -110.0, -56.0]),
    (400.0, [-210.0, -125.0, -62.0]),
    (500.0, [-230.0, -135.0, -68.0]),
];

/// A fit class's deviation for a size (mm; 0 or negative): ISO 286's
/// fundamental deviation of a shaft of that nominal size.
pub fn deviation(fit: SplineFit, size: f64) -> Result<f64, String> {
    let column = match fit {
        SplineFit::H => return Ok(0.0),
        SplineFit::D => 0,
        SplineFit::E => 1,
        SplineFit::F => 2,
    };
    ISO_286
        .iter()
        .find(|(most, _)| size <= *most + 1.0e-9)
        .map(|(_, row)| row[column] / 1000.0)
        .ok_or_else(|| {
            "fit classes other than h are tabulated up to 500 mm: use h for so large a spline"
                .to_owned()
        })
}

/// A size of ISO 14: N keys, minor diameter d, major diameter D, key width
/// B (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Iso14Size {
    pub count: usize,
    pub minor: f64,
    pub major: f64,
    pub width: f64,
}

const fn iso14(count: usize, minor: f64, major: f64, width: f64) -> Iso14Size {
    Iso14Size {
        count,
        minor,
        major,
        width,
    }
}

/// ISO 14's light series, then its medium series.
pub const ISO_14: &[Iso14Size] = &[
    iso14(6, 23.0, 26.0, 6.0),
    iso14(6, 26.0, 30.0, 6.0),
    iso14(6, 28.0, 32.0, 7.0),
    iso14(8, 32.0, 36.0, 6.0),
    iso14(8, 36.0, 40.0, 7.0),
    iso14(8, 42.0, 46.0, 8.0),
    iso14(8, 46.0, 50.0, 9.0),
    iso14(8, 52.0, 58.0, 10.0),
    iso14(8, 56.0, 62.0, 10.0),
    iso14(8, 62.0, 68.0, 12.0),
    iso14(10, 72.0, 78.0, 12.0),
    iso14(10, 82.0, 88.0, 12.0),
    iso14(10, 92.0, 98.0, 14.0),
    iso14(10, 102.0, 108.0, 16.0),
    iso14(10, 112.0, 120.0, 18.0),
    iso14(6, 11.0, 14.0, 3.0),
    iso14(6, 13.0, 16.0, 3.5),
    iso14(6, 16.0, 20.0, 4.0),
    iso14(6, 18.0, 22.0, 5.0),
    iso14(6, 21.0, 25.0, 5.0),
    iso14(6, 23.0, 28.0, 6.0),
    iso14(6, 26.0, 32.0, 6.0),
    iso14(6, 28.0, 34.0, 7.0),
    iso14(8, 32.0, 38.0, 6.0),
    iso14(8, 36.0, 42.0, 7.0),
    iso14(8, 42.0, 48.0, 8.0),
    iso14(8, 46.0, 54.0, 9.0),
    iso14(8, 52.0, 60.0, 10.0),
    iso14(8, 56.0, 65.0, 10.0),
    iso14(8, 62.0, 72.0, 12.0),
    iso14(10, 72.0, 82.0, 12.0),
    iso14(10, 82.0, 92.0, 12.0),
    iso14(10, 92.0, 102.0, 14.0),
    iso14(10, 102.0, 112.0, 16.0),
    iso14(10, 112.0, 125.0, 18.0),
];

/// A number of a designation as it is written: `3.5`, `26`.
fn short(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Iso14Size {
    /// `6x23x26`.
    pub fn designation(&self) -> String {
        format!("{}x{}x{}", self.count, short(self.minor), short(self.major))
    }
}

/// The ISO 14 size a designation names: `6x23x26` (count x minor x major;
/// spaces, `X` and `×` are taken too).
pub fn iso14_size(designation: &str) -> Result<Iso14Size, String> {
    let normal: String = designation
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == 'X' || c == '×' { 'x' } else { c })
        .collect();
    let numbers: Vec<f64> = normal
        .split('x')
        .map(|part| part.parse::<f64>())
        .collect::<Result<_, _>>()
        .unwrap_or_default();
    let not_one = || {
        "ISO 14 has no such size: give the number of keys, the minor and the major \
         diameter of its light or medium series, as 6x23x26"
            .to_owned()
    };
    if numbers.len() != 3 {
        return Err(not_one());
    }
    ISO_14
        .iter()
        .find(|s| {
            (s.count as f64 - numbers[0]).abs() < 1.0e-9
                && (s.minor - numbers[1]).abs() < 1.0e-9
                && (s.major - numbers[2]).abs() < 1.0e-9
        })
        .copied()
        .ok_or_else(not_one)
}

// ---------------------------------------------------------------------------
// The forms

/// An involute spline's basic profile (mm, radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvoluteSpline {
    pub module: f64,
    pub teeth: usize,
    pub pressure_angle: f64,
    /// The external teeth's (and the internal spaces') arc width at the
    /// pitch circle.
    pub thickness: f64,
    pub external_major: f64,
    pub external_minor: f64,
    pub internal_major: f64,
    pub internal_minor: f64,
    /// The root fillets' radius.
    pub fillet: f64,
}

/// A whole count of teeth from a value.
fn tooth_count(teeth: f64) -> Result<usize, String> {
    if !teeth.is_finite()
        || (teeth - teeth.round()).abs() > 1.0e-9
        || !(MIN_TEETH..=MAX_TEETH).contains(&teeth.round())
    {
        return Err(mitcad_model_base::internal::parameters::count_error(
            format!(
                "a spline has a whole number of teeth from {MIN_TEETH} to {MAX_TEETH}, got {teeth}"
            ),
            teeth,
        ));
    }
    Ok(teeth.round() as usize)
}

fn positive_module(module: f64) -> Result<(), String> {
    if !module.is_finite() || module <= 0.0 {
        return Err(format!(
            "the module must be greater than zero, got {module}"
        ));
    }
    Ok(())
}

impl InvoluteSpline {
    /// ISO 4156: `pressure_angle` 30, 37.5 or 45 degrees (radians), a flat
    /// root at 30 degrees only.
    pub fn iso_4156(
        module: f64,
        teeth: f64,
        pressure_angle: f64,
        root: SplineRoot,
    ) -> Result<Self, String> {
        positive_module(module)?;
        let z = tooth_count(teeth)?;
        let degrees = pressure_angle.to_degrees();
        let near = |a: f64| (degrees - a).abs() < 1.0e-6;
        // Addenda and dedenda of the basic profile (in modules): external
        // major, external minor, internal major, internal minor; the root
        // fillet's radius.
        let (ee, ie, ei, ii, fillet) = if near(30.0) {
            match root {
                SplineRoot::Flat => (1.0, 1.5, 1.5, 1.0, 0.2),
                SplineRoot::Fillet => (1.0, 1.8, 1.8, 1.0, 0.4),
            }
        } else if near(37.5) || near(45.0) {
            if root == SplineRoot::Flat {
                return Err("ISO 4156 splines of 37.5 and 45 degrees have a fillet root".to_owned());
            }
            if near(37.5) {
                (0.9, 1.4, 1.4, 0.9, 0.3)
            } else {
                (0.8, 1.2, 1.2, 0.8, 0.25)
            }
        } else {
            return Err(format!(
                "ISO 4156 splines have a pressure angle of 30, 37.5 or 45 degrees, got {} degrees",
                short(degrees)
            ));
        };
        let zf = z as f64;
        Ok(Self {
            module,
            teeth: z,
            pressure_angle,
            thickness: PI * module / 2.0,
            external_major: module * (zf + ee),
            external_minor: module * (zf - ie),
            internal_major: module * (zf + ei),
            internal_minor: module * (zf - ii),
            fillet: fillet * module,
        })
    }

    /// DIN 5480: the reference diameter, the module and the teeth (`W
    /// 25x1.25x18`).
    pub fn din_5480(reference: f64, module: f64, teeth: f64) -> Result<Self, String> {
        positive_module(module)?;
        let z = tooth_count(teeth)?;
        if !reference.is_finite() || reference <= 0.0 {
            return Err(format!(
                "the reference diameter must be greater than zero, got {reference}"
            ));
        }
        let m = module;
        let x = (reference - m * z as f64 - 1.1 * m) / (2.0 * m);
        if !(-0.05 - 1.0e-9..=0.45 + 1.0e-9).contains(&x) {
            let most = (reference / m - 1.0 + 1.0e-9).floor();
            let least = (reference / m - 2.0 - 1.0e-9).ceil();
            let counts = if most < MIN_TEETH {
                "the module is too large for the reference diameter".to_owned()
            } else if least >= most {
                format!("DIN 5480 takes {} teeth for it", short(most))
            } else {
                format!(
                    "DIN 5480 takes {} or {} teeth for it",
                    short(least.max(MIN_TEETH)),
                    short(most)
                )
            };
            return Err(format!(
                "{z} teeth do not fit a reference diameter of {} mm with module {}: {counts}",
                short(reference),
                short(m)
            ));
        }
        let alpha = 30f64.to_radians();
        Ok(Self {
            module: m,
            teeth: z,
            pressure_angle: alpha,
            thickness: PI * m / 2.0 + 2.0 * x * m * alpha.tan(),
            external_major: reference - 0.2 * m,
            external_minor: reference - 2.2 * m,
            internal_major: reference,
            internal_minor: reference - 2.0 * m,
            fillet: 0.16 * m,
        })
    }

    pub fn pitch_diameter(&self) -> f64 {
        self.module * self.teeth as f64
    }

    pub fn base_diameter(&self) -> f64 {
        self.pitch_diameter() * self.pressure_angle.cos()
    }

    /// The external teeth with a fit's deviation `es` (mm, not positive).
    pub fn external(&self, es: f64) -> Teeth {
        let shift = es / self.pressure_angle.tan();
        Teeth {
            count: self.teeth,
            base: self.base_diameter() / 2.0,
            half_base: self.half_base(self.thickness + es),
            low: (self.external_minor + shift) / 2.0,
            high: (self.external_major + shift) / 2.0,
            fillet: self.fillet,
        }
    }

    /// The internal spaces (H: the basic profile, as wide at the pitch
    /// circle as the external basic teeth, which they take).
    pub fn internal(&self) -> Teeth {
        Teeth {
            count: self.teeth,
            base: self.base_diameter() / 2.0,
            half_base: self.half_base(self.thickness),
            low: self.internal_minor / 2.0,
            high: self.internal_major / 2.0,
            fillet: self.fillet,
        }
    }

    /// The half-angle at the base circle of a tooth (or space) `width`
    /// wide at the pitch circle.
    fn half_base(&self, width: f64) -> f64 {
        width / self.pitch_diameter() + involute(self.pressure_angle)
    }
}

/// Involute teeth (an external spline's) or spaces (an internal one's)
/// between two radii, `low` and `high`: the tooth's or space's half-angle
/// at the base circle and the root fillets' radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Teeth {
    pub count: usize,
    pub base: f64,
    pub half_base: f64,
    pub low: f64,
    pub high: f64,
    pub fillet: f64,
}

/// A straight-sided spline (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StraightSpline {
    pub count: usize,
    pub minor: f64,
    pub major: f64,
    pub width: f64,
}

impl StraightSpline {
    pub fn of(size: &Iso14Size) -> Self {
        Self {
            count: size.count,
            minor: size.minor,
            major: size.major,
            width: size.width,
        }
    }

    /// The external keys with a fit: each size thinned by its own
    /// deviation.
    pub fn external(&self, fit: SplineFit) -> Result<Self, String> {
        Ok(Self {
            count: self.count,
            minor: self.minor + deviation(fit, self.minor)?,
            major: self.major + deviation(fit, self.major)?,
            width: self.width + deviation(fit, self.width)?,
        })
    }
}

// ---------------------------------------------------------------------------
// Involute flanks

/// The clockwise flank of a tooth (or space) along +x: at radius r it lies
/// at the angle `-half(r)`.
#[derive(Debug, Clone, Copy)]
struct Flank {
    base: f64,
    half_base: f64,
}

impl Flank {
    fn half(&self, r: f64) -> f64 {
        if r <= self.base {
            self.half_base
        } else {
            self.half_base - involute((self.base / r).min(1.0).acos())
        }
    }

    fn point(&self, r: f64) -> [f64; 2] {
        let h = self.half(r);
        [r * h.cos(), -r * h.sin()]
    }

    /// The flank's point between radii `lo` and `hi` nearest `p`: its
    /// distance and its radius.
    fn nearest(&self, p: [f64; 2], lo: f64, hi: f64) -> (f64, f64) {
        let distance = |r: f64| {
            let q = self.point(r);
            (p[0] - q[0]).hypot(p[1] - q[1])
        };
        let mut best = (f64::INFINITY, lo);
        // The radial line below the base circle.
        if lo < self.base {
            let top = hi.min(self.base);
            let u = [self.half_base.cos(), -self.half_base.sin()];
            let r = (p[0] * u[0] + p[1] * u[1]).clamp(lo, top);
            best = (distance(r), r);
        }
        if hi > self.base {
            let (a, b) = (lo.max(self.base), hi);
            const SAMPLES: usize = 256;
            let at = |i: usize| a + (b - a) * i as f64 / SAMPLES as f64;
            let mut index = 0;
            let mut least = f64::INFINITY;
            for i in 0..=SAMPLES {
                let d = distance(at(i));
                if d < least {
                    least = d;
                    index = i;
                }
            }
            let (mut x0, mut x1) = (at(index.saturating_sub(1)), at((index + 1).min(SAMPLES)));
            // Golden section search on the bracket.
            let g = (5f64.sqrt() - 1.0) / 2.0;
            for _ in 0..200 {
                if x1 - x0 <= 1.0e-15 * hi {
                    break;
                }
                let c = x1 - g * (x1 - x0);
                let d = x0 + g * (x1 - x0);
                if distance(c) < distance(d) {
                    x1 = d;
                } else {
                    x0 = c;
                }
            }
            let r = (x0 + x1) / 2.0;
            let d = distance(r);
            if d < best.0 {
                best = (d, r);
            }
        }
        best
    }

    /// The flank between two radii: the radial line below the base circle
    /// and the involute above it, each where it has a length.
    fn pieces(&self, from: f64, to: f64) -> (Option<SegmentGeometry>, Option<SegmentGeometry>) {
        let line = (from < self.base - 1.0e-12).then(|| {
            let top = to.min(self.base);
            SegmentGeometry::Line {
                start: self.point(from),
                end: self.point(top),
            }
        });
        let curve = (to > self.base + 1.0e-12).then(|| {
            let flank = *self;
            fit(
                &move |r| flank.point(r),
                from.max(self.base),
                to,
                FIT_TOLERANCE,
            )
        });
        (line, curve)
    }
}

/// A root fillet: its centre and radius, its point on the root circle and
/// on the flank (and that point's radius).
#[derive(Debug, Clone, Copy)]
struct Corner {
    center: [f64; 2],
    radius: f64,
    on_circle: [f64; 2],
    on_flank: [f64; 2],
    flank_radius: f64,
}

impl Corner {
    /// The fillet's arc, the short way between its two points.
    fn arc(&self) -> SegmentGeometry {
        let angle = |p: [f64; 2]| (p[1] - self.center[1]).atan2(p[0] - self.center[0]);
        let a = angle(self.on_circle);
        let mut b = angle(self.on_flank);
        while b - a > PI {
            b -= TAU;
        }
        while a - b > PI {
            b += TAU;
        }
        let (start_angle, end_angle) = if a <= b { (a, b) } else { (b, a) };
        SegmentGeometry::Arc {
            center: self.center,
            radius: self.radius,
            start_angle,
            end_angle,
        }
    }
}

/// Where a root fillet goes: the root circle `circle`, the fillet's
/// centre at `circle + rho` (`outward`, an external spline's root) or
/// `circle - rho` (an internal spline's root on its major circle), on the
/// space's side of the flank (`space` +1: towards smaller angles, an
/// external tooth's space; -1: towards larger ones, inside an internal
/// spline's space), whose middle lies at the angle `-middle`.
#[derive(Debug, Clone, Copy)]
struct RootCorner {
    circle: f64,
    outward: bool,
    space: f64,
    middle: f64,
    rho: f64,
}

/// The fillet of radius `rho` in the corner of the space beside a flank
/// (lying between radii `lo` and `hi`) and the root circle; where the
/// space has no room for it, the full round centred on the middle.
fn corner(flank: Flank, lo: f64, hi: f64, root: RootCorner) -> Result<Corner, String> {
    let RootCorner {
        circle,
        outward,
        space,
        middle,
        rho,
    } = root;
    let centre_radius = |rho: f64| if outward { circle + rho } else { circle - rho };
    let at = |radius: f64, angle: f64| [radius * angle.cos(), radius * angle.sin()];
    let rc = centre_radius(rho);
    if !(lo < rc && rc < hi) {
        return Err("the root fillets do not fit the teeth's height".to_owned());
    }
    let start = flank.half(rc);
    let room = (middle - start) * space;
    if room <= 0.0 {
        return Err("the teeth leave no space between them at the root".to_owned());
    }
    let gap = |u: f64| {
        let c = at(rc, -(start + space * u));
        flank.nearest(c, lo, hi).0 - rho
    };
    let (center, radius) = if gap(room) > 0.0 {
        let (mut a, mut b) = (0.0, room);
        for _ in 0..200 {
            let m = (a + b) / 2.0;
            if gap(m) > 0.0 {
                b = m;
            } else {
                a = m;
            }
        }
        (at(rc, -(start + space * (a + b) / 2.0)), rho)
    } else {
        // One full round in the middle of the space.
        let full = |r: f64| flank.nearest(at(centre_radius(r), -middle), lo, hi).0 - r;
        let (mut a, mut b) = (0.0, rho);
        for _ in 0..200 {
            let m = (a + b) / 2.0;
            if full(m) > 0.0 {
                a = m;
            } else {
                b = m;
            }
        }
        let r = (a + b) / 2.0;
        (at(centre_radius(r), -middle), r)
    };
    let (_, flank_radius) = flank.nearest(center, lo, hi);
    let length = center[0].hypot(center[1]);
    Ok(Corner {
        center,
        radius,
        on_circle: [center[0] * circle / length, center[1] * circle / length],
        on_flank: flank.point(flank_radius),
        flank_radius,
    })
}

fn named(role: &str, index: usize, geometry: SegmentGeometry) -> NamedSegment {
    NamedSegment {
        name: format!("{role}({index})"),
        geometry,
    }
}

fn arc(radius: f64, start_angle: f64, end_angle: f64) -> SegmentGeometry {
    SegmentGeometry::Arc {
        center: [0.0, 0.0],
        radius,
        start_angle,
        end_angle,
    }
}

/// The angle of a point below the x axis, as a positive number.
fn below(p: [f64; 2]) -> f64 {
    (-p[1]).atan2(p[0])
}

/// An external involute spline's closed outline, tooth 1 centred at
/// `phase`.
pub fn external_outline(teeth: &Teeth, phase: f64) -> Result<Vec<NamedSegment>, String> {
    let flank = Flank {
        base: teeth.base,
        half_base: teeth.half_base,
    };
    let (root, tip) = (teeth.low, teeth.high);
    if root <= 0.0 {
        return Err("the spline has too few teeth for its module".to_owned());
    }
    let step = TAU / teeth.count as f64;
    let tip_half = flank.half(tip);
    if tip_half <= 1.0e-9 {
        return Err("the teeth come to a point below the major diameter".to_owned());
    }
    let fillet = corner(
        flank,
        root,
        tip,
        RootCorner {
            circle: root,
            outward: true,
            space: 1.0,
            middle: step / 2.0,
            rho: teeth.fillet,
        },
    )?;
    if fillet.flank_radius >= tip {
        return Err("the root fillets take the whole flank".to_owned());
    }
    let round = fillet.arc();
    let (form, curve) = flank.pieces(fillet.flank_radius, tip);
    let root_half = below(fillet.on_circle);
    let mut segments = Vec::with_capacity(8 * teeth.count);
    for i in 0..teeth.count {
        let k = i + 1;
        let c = phase + step * i as f64;
        segments.push(named("fillet_a", k, placed(&round, c, false)));
        if let Some(line) = &form {
            segments.push(named("form_a", k, placed(line, c, false)));
        }
        if let Some(curve) = &curve {
            segments.push(named("flank_a", k, placed(curve, c, false)));
        }
        segments.push(named("tip", k, arc(tip, c - tip_half, c + tip_half)));
        if let Some(curve) = &curve {
            segments.push(named("flank_b", k, placed(curve, c, true)));
        }
        if let Some(line) = &form {
            segments.push(named("form_b", k, placed(line, c, true)));
        }
        segments.push(named("fillet_b", k, placed(&round, c, true)));
        let (from, to) = (c + root_half, c + step - root_half);
        if to - from > 1.0e-9 {
            segments.push(named("root", k, arc(root, from, to)));
        }
    }
    Ok(segments)
}

/// An internal involute spline's closed outline, space 1 centred at
/// `phase`: the hub's teeth's tips on its minor circle, the spaces' roots
/// on its major circle.
pub fn internal_outline(spaces: &Teeth, phase: f64) -> Result<Vec<NamedSegment>, String> {
    let flank = Flank {
        base: spaces.base,
        half_base: spaces.half_base,
    };
    let (minor, major) = (spaces.low, spaces.high);
    let step = TAU / spaces.count as f64;
    if flank.half(minor) >= step / 2.0 - 1.0e-9 {
        return Err("the internal teeth come to a point above the minor diameter".to_owned());
    }
    let fillet = corner(
        flank,
        minor,
        major,
        RootCorner {
            circle: major,
            outward: false,
            space: -1.0,
            middle: 0.0,
            rho: spaces.fillet,
        },
    )?;
    if fillet.flank_radius <= minor {
        return Err("the root fillets take the whole flank".to_owned());
    }
    let round = fillet.arc();
    let (form, curve) = flank.pieces(minor, fillet.flank_radius);
    let root_half = below(fillet.on_circle);
    let tip_half = flank.half(minor);
    let mut segments = Vec::with_capacity(8 * spaces.count);
    for i in 0..spaces.count {
        let k = i + 1;
        let c = phase + step * i as f64;
        if let Some(line) = &form {
            segments.push(named("form_a", k, placed(line, c, false)));
        }
        if let Some(curve) = &curve {
            segments.push(named("flank_a", k, placed(curve, c, false)));
        }
        segments.push(named("fillet_a", k, placed(&round, c, false)));
        if root_half > 1.0e-9 {
            segments.push(named("root", k, arc(major, c - root_half, c + root_half)));
        }
        segments.push(named("fillet_b", k, placed(&round, c, true)));
        if let Some(curve) = &curve {
            segments.push(named("flank_b", k, placed(curve, c, true)));
        }
        if let Some(line) = &form {
            segments.push(named("form_b", k, placed(line, c, true)));
        }
        segments.push(named(
            "tip",
            k,
            arc(minor, c + tip_half, c + step - tip_half),
        ));
    }
    Ok(segments)
}

/// A straight-sided spline's closed outline, key (or groove) 1 centred at
/// `phase`: the same lines and arcs inside and out; an internal spline's
/// tips are on its minor circle, an external one's on its major one.
pub fn straight_outline(
    spline: &StraightSpline,
    internal: bool,
    phase: f64,
) -> Result<Vec<NamedSegment>, String> {
    let b = spline.width / 2.0;
    let (minor, major) = (spline.minor / 2.0, spline.major / 2.0);
    if b <= 0.0 || minor <= b || major <= minor {
        return Err("the keys' width and diameters do not make a spline".to_owned());
    }
    let step = TAU / spline.count as f64;
    let (low_half, high_half) = ((b / minor).asin(), (b / major).asin());
    if 2.0 * low_half >= step - 1.0e-9 {
        return Err("the keys are too wide for their count around the minor diameter".to_owned());
    }
    let side = SegmentGeometry::Line {
        start: [(minor * minor - b * b).sqrt(), -b],
        end: [(major * major - b * b).sqrt(), -b],
    };
    let (outer, inner) = if internal {
        ("root", "tip")
    } else {
        ("tip", "root")
    };
    let mut segments = Vec::with_capacity(4 * spline.count);
    for i in 0..spline.count {
        let k = i + 1;
        let c = phase + step * i as f64;
        segments.push(named("flank_a", k, placed(&side, c, false)));
        segments.push(named(outer, k, arc(major, c - high_half, c + high_half)));
        segments.push(named("flank_b", k, placed(&side, c, true)));
        segments.push(named(
            inner,
            k,
            arc(minor, c + low_half, c + step - low_half),
        ));
    }
    Ok(segments)
}

#[cfg(test)]
mod tests;
