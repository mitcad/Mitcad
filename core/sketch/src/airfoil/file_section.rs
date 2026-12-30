// SPDX-License-Identifier: MIT
//! A section from a coordinate file as a profile (mitcad#6186): the
//! measured shape of a Selig or Lednicer file, normalized to a chord of 1
//! and kept in the design, so that a recompute and a reopened design need
//! no file.
//!
//! - **Reading** ([`FileSection::read`]) is Insert Points' own reader
//!   ([`crate::point_file`], mitcad#2232) with its layouts and messages,
//!   and its way of placing an airfoil: the leading edge is the point of
//!   the smallest x, the chord runs from there along the file's x axis to
//!   its largest x. The same file therefore lies the same way drawn once or
//!   as a profile.
//! - **What is kept** is the curve fitted to the points
//!   ([`super::file_fit`]), not the points: a later change of the fit does
//!   not change a design.
//! - **No values.** The shape has no numbers to set, so the profile has no
//!   parameters; the chord, the incidence, the pivot and the place are the
//!   placement's as for any profile. No NACA designation is read from the
//!   file's name or shape.
//! - **A section between two others** ([`FileSection::from_curves`],
//!   mitcad#7196) is stored the same way, on the stations of its own curves:
//!   a wing's panel split where one profile blends into another.
//! - **Trailing edge.** `standard` is the file's own: a point where its two
//!   ends are one, else the segment between them. `sharp` and `custom` move
//!   both surfaces by a share that grows with the eighth power of the
//!   station (the fourth of `x`), as the generated profiles do: a wing
//!   needs the same kind of edge at both ends, whatever the file has.

use serde::{Deserialize, Serialize};

use super::definition::{AirfoilDef, AirfoilProfile, ResolvedAirfoil, converted};
use super::file_fit::{SPANS, area, fit, surface_knots};
use super::section::{MAX_CONTROL, UnitSection, meet};
use super::spline::{clamped_knots, curve};
use super::surfaces::{Side, SurfacePoint, Surfaces, UnitTrailingEdge};
use crate::bspline::DEGREE;
use crate::geometry::{Nurbs, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};
use crate::point_file::{self, AirfoilLayout, PointFile};
use crate::values::{ModelError, ValueInput};

/// The fewest points of one surface, its two edges counted.
const MIN_POINTS: usize = 5;
/// The most points of a file: far more than any published section has, and
/// few enough to compare every pair of pieces.
const MAX_POINTS: usize = 2000;
/// The fewest decimals of the coordinates: with fewer their rounding shows
/// in the shape.
const MIN_DECIMALS: u32 = 3;
/// How far x may step back along a surface.
const SLACK: f64 = 1e-6;
/// How near the chord's end each surface has to come.
const NEAR_END: f64 = 0.05;
/// Ends closer than this are one point.
const ONE_POINT: f64 = 1e-9;
/// How many pieces of each surface a crossing is looked for in.
const PIECES: usize = 100;

/// A section read from a file, on a chord from the origin to (1, 0).
///
/// A command gives the file's text, `{"type": "file", "text": "…"}` with an
/// optional `name`, and gets the section; a design file has the section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Input")]
pub struct FileSection {
    /// The airfoil's name as the file's first line gives it, or as the
    /// command does.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// The points the curves were fitted to.
    points: usize,
    /// The largest distance of a point from its curve, a share of the
    /// chord.
    deviation: f64,
    /// The stations the curves have their knots at, from 0 to 1; none for
    /// equal spans, which a file's section has.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stations: Vec<f64>,
    /// Control points from the leading edge to the trailing edge, on the
    /// stations; the lower surface has as many.
    upper: Vec<P2>,
    lower: Vec<P2>,
}

/// What a section is read from: a file's text, or a stored section.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    text: Option<String>,
    name: Option<String>,
    points: Option<usize>,
    deviation: Option<f64>,
    stations: Option<Vec<f64>>,
    upper: Option<Vec<P2>>,
    lower: Option<Vec<P2>>,
}

impl TryFrom<Input> for FileSection {
    type Error = String;

    fn try_from(input: Input) -> Result<Self, String> {
        match input {
            Input {
                text: Some(text),
                name,
                points: None,
                deviation: None,
                stations: None,
                upper: None,
                lower: None,
            } => Ok(Self::read(&text)?.section.named(name)),
            Input {
                text: None,
                name,
                points: Some(points),
                deviation: Some(deviation),
                stations,
                upper: Some(upper),
                lower: Some(lower),
            } => Ok(Self {
                name,
                points,
                deviation,
                stations: stations.unwrap_or_default(),
                upper,
                lower,
            }),
            _ => Err(
                "an airfoil from a file is either the file's text or a stored section with its \
                 points, deviation, upper and lower curve"
                    .to_owned(),
            ),
        }
    }
}

/// A file read as a section.
#[derive(Debug, Clone, PartialEq)]
pub struct FileReading {
    pub section: FileSection,
    /// How the file lists its surfaces.
    pub layout: AirfoilLayout,
    /// What the reader skipped or ignored.
    pub warnings: Vec<String>,
}

impl FileSection {
    /// Reads the text of a `.dat`, `.txt` or `.csv` file with a normalized
    /// airfoil in the Selig or the Lednicer layout. Everything that is
    /// wrong with it is refused here, in words, before a design changes.
    pub fn read(text: &str) -> Result<FileReading, String> {
        let file = point_file::read(text)?;
        let Some(airfoil) = &file.airfoil else {
            return Err(format!("the file is not an airfoil: {}", why_not(&file)));
        };
        if airfoil.profile.len() > MAX_POINTS {
            return Err(format!(
                "the airfoil file has more than {MAX_POINTS} points: leave some out"
            ));
        }
        if file.decimals < MIN_DECIMALS {
            return Err(format!(
                "the coordinates of the airfoil file have fewer than {MIN_DECIMALS} decimals, too \
                 few for its shape"
            ));
        }
        let (upper, lower, scale) = surfaces_of(&airfoil.profile)?;
        let outline = closed_outline(&upper, &lower);
        if crosses(&outline) {
            return Err(
                "the section of the airfoil file touches or crosses itself: its points must run \
                 along one surface and back along the other"
                    .to_owned(),
            );
        }
        if sharp_nose(&upper, &lower) {
            return Err(
                "the leading edge of the airfoil file is sharp: a section needs a round one"
                    .to_owned(),
            );
        }
        let last_place = scale * 10f64.powi(-(file.decimals as i32));
        let fitted = fit(&upper, &lower, last_place)?;
        let section = Self {
            name: file.name.clone(),
            points: upper.len() + lower.len() - 1,
            deviation: fitted.deviation,
            stations: Vec::new(),
            upper: fitted.upper,
            lower: fitted.lower,
        };
        // The curve between the points too.
        FileSurfaces::new(&section, UnitTrailingEdge::AsDefined)?
            .check()
            .map_err(|_| {
                "the smooth curve through the points of the airfoil file crosses itself: the \
                 file needs more points where the section bends"
                    .to_owned()
            })?;
        Ok(FileReading {
            section,
            layout: airfoil.layout,
            warnings: file.warnings,
        })
    }

    /// The section with the curves of `section`, stored as they are: the one
    /// between two profiles ([`UnitSection::between`]), which no designation
    /// names. A wing with it is fitted on the same stations, so its curves
    /// are these to rounding.
    pub fn from_curves(name: Option<String>, section: &UnitSection) -> Result<Self, String> {
        let (stations, _) = section.upper.distinct_knots();
        let made = Self {
            name,
            points: 2 * stations.len() - 1,
            deviation: section.deviation,
            stations,
            upper: section.upper.control.clone(),
            lower: section.lower.control.clone(),
        };
        made.check()?;
        FileSurfaces::new(&made, UnitTrailingEdge::AsDefined)?.check()?;
        Ok(made)
    }

    /// The section of a closed profile someone drew (mitcad#7785): `outline`
    /// are points along it, close together, from one end of the trailing
    /// edge round the leading edge to the other, which is the same point
    /// where it is sharp. The chord runs from the point farthest from the
    /// middle of the trailing edge to that middle; whatever its size, its
    /// angle and its place, the section is that on a chord of 1.
    pub fn from_outline(outline: &[P2]) -> Result<Self, String> {
        let none = || {
            "the closed profile is no airfoil section: it needs a round leading edge, a trailing \
             edge that is a corner or a short straight edge, and two surfaces between them that \
             do not turn back"
                .to_owned()
        };
        let [first, .., last] = outline else {
            return Err(none());
        };
        let tail = [0, 1].map(|k| 0.5 * (first[k] + last[k]));
        let nose = outline
            .iter()
            .copied()
            .max_by(|a, b| dist(*a, tail).total_cmp(&dist(*b, tail)))
            .ok_or_else(none)?;
        let chord = dist(nose, tail);
        if !(chord.is_finite() && chord > ONE_POINT) {
            return Err(none());
        }
        let along = [0, 1].map(|k| (tail[k] - nose[k]) / chord);
        // On a chord of 1 from the origin along x.
        let turned: Vec<P2> = outline
            .iter()
            .map(|p| {
                let (x, y) = ((p[0] - nose[0]) / chord, (p[1] - nose[1]) / chord);
                [x * along[0] + y * along[1], y * along[0] - x * along[1]]
            })
            .collect();
        let (upper, lower, _) = surfaces_of(&turned).map_err(|_| none())?;
        if crosses(&closed_outline(&upper, &lower)) || sharp_nose(&upper, &lower) {
            return Err(none());
        }
        let fitted = fit(&upper, &lower, 0.0).map_err(|_| none())?;
        let made = Self {
            name: None,
            points: upper.len() + lower.len() - 1,
            deviation: fitted.deviation,
            stations: Vec::new(),
            upper: fitted.upper,
            lower: fitted.lower,
        };
        FileSurfaces::new(&made, UnitTrailingEdge::AsDefined)?
            .check()
            .map_err(|_| none())?;
        Ok(made)
    }

    /// The knots of the stored curves.
    fn knots(&self) -> Vec<f64> {
        if self.stations.is_empty() {
            surface_knots(self.upper.len())
        } else {
            clamped_knots(&self.stations)
        }
    }

    /// The airfoil's name, for showing; it is not a designation.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The same section called `name`, or as the file calls it without one.
    pub fn named(self, name: Option<String>) -> Self {
        Self {
            name: name.or(self.name),
            ..self
        }
    }

    /// How many points the file had.
    pub fn points(&self) -> usize {
        self.points
    }

    /// The largest distance of a point of the file from the curves, as a
    /// share of the chord.
    pub fn deviation(&self) -> f64 {
        self.deviation
    }

    /// Whether the stored curves are ones [`FileSection::read`] or
    /// [`FileSection::from_curves`] makes.
    pub fn check(&self) -> Result<(), String> {
        let sizes = SPANS.map(|spans| spans + DEGREE);
        let spaced = if let [first, .., last] = &self.stations[..] {
            *first == 0.0
                && *last == 1.0
                && self.stations.windows(2).all(|w| w[0] < w[1])
                && self.upper.len() == self.stations.len() + DEGREE - 1
                && self.upper.len() <= MAX_CONTROL
        } else {
            self.stations.is_empty() && sizes.contains(&self.upper.len())
        };
        let whole = self.upper.len() == self.lower.len() && spaced;
        let round = || {
            let (up, low) = (self.upper[1], self.lower[1]);
            self.upper[0] == [0.0; 2]
                && self.lower[0] == [0.0; 2]
                && dist(up, [0.0; 2]) > 0.0
                && dist(up, [-low[0], -low[1]]) <= ONE_POINT
        };
        let finite = || {
            self.upper
                .iter()
                .chain(&self.lower)
                .flatten()
                .all(|v| v.is_finite() && v.abs() < 10.0)
        };
        if whole && finite() && round() {
            Ok(())
        } else {
            Err("the stored section of the airfoil file is damaged: choose the file again".into())
        }
    }
}

/// Why a file is not an airfoil: the reader's words, and for one that
/// starts with the surfaces' point counts what is wrong with them.
fn why_not(file: &PointFile) -> String {
    let counts = file.points[0].iter().all(|v| *v >= 2.0 && v.fract() == 0.0);
    match point_file::lednicer(&file.points) {
        Err(why) if counts => why,
        _ => file.not_airfoil.clone(),
    }
}

/// The upper and the lower surface of a profile in the Selig order, each
/// from the leading edge at the origin, on a chord of 1, and the scale.
fn surfaces_of(profile: &[P2]) -> Result<(Vec<P2>, Vec<P2>, f64), String> {
    let nose = point_file::leading_edge(profile);
    let origin = profile[nose];
    let end = profile
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let scale = 1.0 / (end - origin[0]);
    let normal: Vec<P2> = profile
        .iter()
        .map(|p| [(p[0] - origin[0]) * scale, (p[1] - origin[1]) * scale])
        .collect();
    let mut upper: Vec<P2> = normal[..=nose].iter().rev().copied().collect();
    let mut lower: Vec<P2> = normal[nose..].to_vec();
    for surface in [&upper, &lower] {
        if surface.windows(2).any(|w| w[1][0] < w[0][0] - SLACK) {
            return Err(
                "a surface of the airfoil file turns back on its way from the leading edge to \
                 the trailing edge: its points must be in order"
                    .to_owned(),
            );
        }
        if surface[surface.len() - 1][0] < 1.0 - NEAR_END {
            return Err(
                "a surface of the airfoil file ends before the trailing edge: points are missing"
                    .to_owned(),
            );
        }
        if surface.len() < MIN_POINTS {
            return Err(format!(
                "a surface of the airfoil file has fewer than {MIN_POINTS} points, its two edges \
                 counted: too few for its shape"
            ));
        }
    }
    let inside = area(&closed_outline(&upper, &lower));
    if inside.abs() <= ONE_POINT {
        return Err("the section of the airfoil file has no thickness".to_owned());
    }
    // A file may list the lower surface first: the shape is the same, and
    // the surface above is the upper one.
    if inside < 0.0 {
        std::mem::swap(&mut upper, &mut lower);
    }
    Ok((upper, lower, scale))
}

/// The outline from the upper surface's end round the leading edge to the
/// lower one's, each point once.
fn closed_outline(upper: &[P2], lower: &[P2]) -> Vec<P2> {
    let mut outline: Vec<P2> = upper.iter().rev().copied().collect();
    outline.extend_from_slice(&lower[1..]);
    if dist(outline[0], outline[outline.len() - 1]) <= ONE_POINT {
        outline.pop();
    }
    outline
}

/// Whether pieces of the closed outline that are not next to each other
/// cross or touch.
fn crosses(outline: &[P2]) -> bool {
    let n = outline.len();
    let piece = |i: usize| [outline[i], outline[(i + 1) % n]];
    (0..n).any(|i| {
        let apart = if i == 0 { n - 1 } else { n };
        (i + 2..apart).any(|j| meet(piece(i), piece(j)))
    })
}

/// Whether the surfaces leave the leading edge as a wedge: at less than 60
/// degrees to each other, and twice as far from it nearly twice as far
/// apart, where round ones are 1.4 times (the square root).
fn sharp_nose(upper: &[P2], lower: &[P2]) -> bool {
    let (a, b) = (upper[1], lower[1]);
    let narrow = a[0] * b[0] + a[1] * b[1] > 0.5 * dist(a, [0.0; 2]) * dist(b, [0.0; 2]);
    let height = |surface: &[P2], x: f64| {
        let i = surface
            .partition_point(|p| p[0] < x)
            .clamp(1, surface.len() - 1);
        let (p, q) = (surface[i - 1], surface[i]);
        let step = q[0] - p[0];
        if step > 0.0 {
            p[1] + (q[1] - p[1]) * (x - p[0]) / step
        } else {
            q[1]
        }
    };
    let apart = |x: f64| height(upper, x) - height(lower, x);
    let x = a[0].max(b[0]);
    narrow && apart(2.0 * x) > 1.7 * apart(x)
}

/// A stored section's surfaces, with another trailing edge where one is
/// asked for.
pub(super) struct FileSurfaces {
    upper: Nurbs,
    lower: Nurbs,
    /// What the ends of the upper and the lower surface move by.
    change: [P2; 2],
    edge: UnitTrailingEdge,
}

impl FileSurfaces {
    pub(super) fn new(section: &FileSection, edge: UnitTrailingEdge) -> Result<Self, String> {
        section.check()?;
        let surface = |control: &[P2]| curve(control.to_vec(), section.knots());
        let (upper, lower) = (surface(&section.upper), surface(&section.lower));
        let change = match edge {
            UnitTrailingEdge::AsDefined => [[0.0; 2]; 2],
            UnitTrailingEdge::Thick(whole) => {
                let ([a, a_s, _], [b, b_s, _]) = (upper.eval(1.0), lower.eval(1.0));
                // The mean line's direction: between those of the surfaces.
                let unit = |d: P2| d.map(|v| v / d[0].hypot(d[1]));
                let (u, l) = (unit(a_s), unit(b_s));
                let along = unit([u[0] + l[0], u[1] + l[1]]);
                let square = [-along[1], along[0]];
                let to = |sign: f64, from: P2| {
                    [0, 1].map(|k| 0.5 * (a[k] + b[k]) + sign * 0.5 * whole * square[k] - from[k])
                };
                [to(1.0, a), to(-1.0, b)]
            }
        };
        if change.iter().flatten().all(|v| v.is_finite()) {
            Ok(Self {
                upper,
                lower,
                change,
                edge,
            })
        } else {
            Err("the trailing edge of the airfoil file's section has no direction".to_owned())
        }
    }
}

impl Surfaces for FileSurfaces {
    fn at(&self, side: Side, s: f64) -> SurfacePoint {
        let (surface, change) = match side {
            Side::Upper => (&self.upper, self.change[0]),
            Side::Lower => (&self.lower, self.change[1]),
        };
        let [at, derivative, _] = surface.eval(s);
        let (share, slope) = (s.powi(8), 8.0 * s.powi(7));
        SurfacePoint {
            at: [0, 1].map(|k| at[k] + change[k] * share),
            derivative: [0, 1].map(|k| derivative[k] + change[k] * slope),
        }
    }

    /// The knots of the stored curves: with them the section's curves are
    /// the stored ones, not an approximation of them.
    fn breaks(&self) -> Vec<f64> {
        let (stations, _) = self.upper.distinct_knots();
        stations[1..stations.len() - 1].to_vec()
    }

    fn check(&self) -> Result<(), String> {
        let side = |side: Side| -> Vec<P2> {
            (0..=PIECES)
                .map(|i| self.at(side, i as f64 / PIECES as f64).at)
                .collect()
        };
        let (upper, lower) = (side(Side::Upper), side(Side::Lower));
        if let UnitTrailingEdge::Thick(whole) = self.edge {
            let greatest = (0..=PIECES)
                .map(|i| i as f64 / PIECES as f64)
                .map(|s| dist(self.upper.point(s), self.lower.point(s)))
                .fold(0.0, f64::max);
            if whole >= greatest {
                return Err("the trailing edge must be thinner than the airfoil section".to_owned());
            }
        }
        if crosses(&closed_outline(&upper, &lower)) {
            return Err(
                "the section of the airfoil file crosses itself with this trailing edge: choose \
                 the file's own or another thickness"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

impl<P> AirfoilProfile<P> {
    /// The section of a profile from a file; None for a generated one.
    pub fn file(&self) -> Option<&FileSection> {
        match self {
            Self::File(section) => Some(section),
            _ => None,
        }
    }
}

impl AirfoilDef<ParamId> {
    /// The definition as command inputs with another profile: the trailing
    /// edge and the placement keep their parameters by name, so
    /// [`AirfoilDef::resolve`] with this definition as `old` leaves them,
    /// their formulas and what uses them alone.
    pub fn with_profile(
        &self,
        params: &Parameters,
        profile: AirfoilProfile<ValueInput>,
    ) -> AirfoilDef<ValueInput> {
        let mut by_name = |_: &str, id: &ParamId| Ok(ValueInput::Name(params.name(*id)));
        AirfoilDef {
            profile,
            trailing_edge: converted(self.trailing_edge.map_params("", &mut by_name)),
            placement: converted(self.placement.map_params("", &mut by_name)),
        }
    }

    /// Replaces the profile by the section of a file's text, all or
    /// nothing: a file that is refused, or a section the trailing edge does
    /// not suit, leaves `params` and this definition as they are.
    pub fn replaced_by_file(
        &self,
        params: &mut Parameters,
        owner: FeatureUid,
        owner_name: &str,
        prefix: &str,
        text: &str,
    ) -> Result<(ResolvedAirfoil, FileReading), ModelError> {
        let reading = FileSection::read(text).map_err(ModelError::Invalid)?;
        let profile = AirfoilProfile::File(reading.section.clone());
        let made = self.with_profile(params, profile).resolve(
            params,
            owner,
            owner_name,
            prefix,
            Some(self),
        )?;
        Ok((made, reading))
    }
}
