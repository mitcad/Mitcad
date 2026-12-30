// SPDX-License-Identifier: MIT
//! The evaluated wing (`docs/wings.md`): its stations and panels in
//! numbers, the airfoil section at any place along the span and any point
//! of the two surfaces with its derivatives.
//!
//! Every section lies parallel to the root. On a panel, at the share `s` of
//! its span,
//!
//! - the quarter chord of the untwisted chord goes along a straight line
//!   between those of the two stations, and so does every other point of the
//!   untwisted chord: the sweep of the point at `sweep_reference_ratio`
//!   settles where the quarter chord is;
//! - the chord, the incidence and the point of the chord the incidence turns
//!   it about change evenly;
//! - the shape is the straight blend of the two end sections at their own
//!   sizes, what a ruled surface between them has there. On a chord of 1 the
//!   outer one's part of it is `s outer / chord`.
//!
//! On an elliptical panel the chord goes along an arc of an ellipse
//! (`law.rs`), the line of the point at `sweep_reference_ratio` stays
//! straight, so that the quarter chord's bends, and the outer section's part
//! on a chord of 1 is `s`.
//!
//! On a panel that goes over into its neighbor without an edge
//! (`ChordLaw::Joined`, `flow.rs`) the quarter chord's place, the chord, the
//! incidence, the pivot and every point of the section at its own size are
//! cubics of `s` instead.
//!
//! **Faces.** Without a twist every point of a section goes along a straight
//! line and the face between two stations is ruled. With one it goes round
//! the twist axis: the face is then a cubic spline along the span (C2)
//! through as many exact sections as keep it within [`FIT_TOLERANCE`] of the
//! wing's longest chord, with the exact derivatives at the two stations. So is
//! that of an elliptical panel, whose sections lie the closer together the
//! more the chord bends, and that of a panel without an edge to its neighbor.
//! Both the face and the panel's true section are splines on the sections' knots,
//! so no point of one is farther from the other at the same place than their
//! control points are, and those are compared.

use mitcad_sketch::airfoil::{
    AirfoilProfile, AirfoilSection, FIT_TOLERANCE, FileSection, Placement, UnitSection,
    UnitTrailingEdge, interpolate,
};
use mitcad_sketch::geometry::{Nurbs, P2, dist};
use mitcad_vec3::{Vec3, add_scaled, distance, norm};

use crate::flow::{self, Cubic, Flow, PlaceSlope};
use crate::law::{ChordArc, Spread};
use crate::measure::greatest_thickness;
use crate::spec::{
    ChordLaw, EndProfile, PanelSpec, QUARTER, Side, Station, TipSpec, Transition, WingSpec,
};
use crate::spline::{Basis, clamped, flat, larger};
use crate::tips::{self, Tip};

/// The shortest span, mm: twice the distance the kernel takes two points for
/// one at.
pub(crate) const MIN_SPAN: f64 = 0.02;

/// The shortest trailing edge with two corners is twice this, mm, or twice
/// [`CORNER_SHARE`] of the wing's size where that is more.
const CORNER: f64 = 1e-4;

/// See [`CORNER`].
const CORNER_SHARE: f64 = 1e-6;

/// The most sections a panel's faces go through.
const MAX_SECTIONS: usize = 64;

/// The same of an elliptical one: the narrow end may have about a
/// two-thousandth of the wide one's chord.
const MAX_BENT_SECTIONS: usize = 100;

/// How far past the wing's ends a place still counts as the end, mm.
const SLACK: f64 = 1e-6;

/// One end of a panel, where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationPlace {
    pub z: f64,
    /// The quarter chord of the chord without its incidence.
    pub x: f64,
    pub y: f64,
    pub chord: f64,
    pub incidence: f64,
    pub pivot_ratio: f64,
}

/// A panel, where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// Of its id: 2 of `p2`.
    pub number: u32,
    pub name: String,
    /// Along z.
    pub start: f64,
    pub end: f64,
    /// The places along z of the exact sections its faces go through.
    sections: Vec<f64>,
    /// An elliptical one's.
    bend: Option<Bend>,
    /// Of one that goes over into a neighbor without an edge.
    flow: Option<Flow>,
}

/// How the chord of an elliptical panel goes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bend {
    arc: ChordArc,
    /// How far behind the quarter chord the straight line is, as a share of
    /// the chord.
    behind: f64,
}

/// A point of a surface with its derivatives by the section curves'
/// parameter and by z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePoint {
    pub at: Vec3,
    pub du: Vec3,
    pub dz: Vec3,
}

/// The section at a share of the chord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChordPoint {
    /// The surfaces' points above and below, square to the chord.
    pub upper: Vec3,
    pub lower: Vec3,
    /// The camber line's: midway between the two surfaces' points with one
    /// parameter, which on a NACA section is the mean line exactly, where the
    /// thickness is laid off from. On a section from a file it is the line
    /// midway between them.
    pub camber: Vec3,
    pub chord_line: Vec3,
}

/// A station between a panel's two: what a panel split there gets.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitStation {
    pub chord: f64,
    pub incidence: f64,
    pub pivot_ratio: f64,
    /// The section there, to be used with the trailing edge
    /// [`Standard`](mitcad_sketch::airfoil::TrailingEdge::Standard); None
    /// where both of the panel's stations have the same profile and the same
    /// trailing edge, which the new one then has too. On an elliptical panel
    /// two trailing edges of one thickness on different chords are not the
    /// same: what is between them has another, which this section then has.
    pub profile: Option<FileSection>,
    /// What of the arc the inner and the outer part have
    /// ([`ChordLaw::Elliptical`]); None on a linear panel.
    pub arcs: Option<[[f64; 2]; 2]>,
}

/// A wing's half, evaluated.
#[derive(Debug, Clone)]
pub struct Wing {
    spec: WingSpec,
    stations: Vec<StationPlace>,
    panels: Vec<Panel>,
    /// On a chord of 1, a station each, all on the same knots.
    sections: Vec<UnitSection>,
    /// The section at the end of a wingtip that has one of its own.
    end_section: Option<UnitSection>,
    /// The knots of the section curves.
    stations_u: Vec<f64>,
    tolerance: f64,
    least_edge: f64,
    tip: Option<Tip>,
}

/// The poles of a section in space, the upper curve's and the lower one's.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub upper: Vec<Vec3>,
    pub lower: Vec<Vec3>,
}

impl Row {
    pub fn of(section: &AirfoilSection, z: f64) -> Self {
        let rise = |spline: &Nurbs| spline.control.iter().map(|p| [p[0], p[1], z]).collect();
        Self {
            upper: rise(&section.upper),
            lower: rise(&section.lower),
        }
    }

    pub fn side(&self, side: Side) -> &[Vec3] {
        match side {
            Side::Upper => &self.upper,
            Side::Lower => &self.lower,
        }
    }

    pub fn is_sharp(&self) -> bool {
        self.upper.last() == self.lower.last()
    }

    /// Each pole of the two rows put together by `f`.
    pub fn with(&self, other: &Self, f: impl Fn(Vec3, Vec3) -> Vec3) -> Self {
        let join = |a: &[Vec3], b: &[Vec3]| a.iter().zip(b).map(|(a, b)| f(*a, *b)).collect();
        Self {
            upper: join(&self.upper, &other.upper),
            lower: join(&self.lower, &other.lower),
        }
    }

    /// The farthest pole of one from the same pole of the other.
    pub fn far(&self, other: &Self) -> f64 {
        let all = |row: &Self| -> Vec<Vec3> { [&row.upper[..], &row.lower[..]].concat() };
        all(self)
            .iter()
            .zip(all(other))
            .map(|(a, b)| distance(*a, b))
            .fold(0.0, larger)
    }
}

/// Rows of poles along the span: a face's in the second direction.
#[derive(Debug, Clone)]
pub(crate) struct Skin {
    pub degree: u32,
    pub knots: Vec<f64>,
    pub mults: Vec<u32>,
    pub rows: Vec<Row>,
}

impl Skin {
    /// Straight from one row to another.
    pub fn ruled(from: f64, to: f64, rows: [Row; 2]) -> Self {
        Self {
            degree: 1,
            knots: vec![from, to],
            mults: clamped(2, 1),
            rows: rows.into(),
        }
    }

    /// The cubic spline through sections at `at`, with the derivatives
    /// `start` and `end` at its ends.
    pub fn through(at: &[f64], sections: &[Row], start: &Row, end: &Row) -> Self {
        let count = at.len() + 2;
        let side = |side: Side| -> Vec<Vec<Vec3>> {
            let mut rows = vec![Vec::new(); count];
            for i in 0..start.side(side).len() {
                let points: Vec<Vec3> = sections.iter().map(|s| s.side(side)[i]).collect();
                let poles = interpolate(at, &points, start.side(side)[i], end.side(side)[i]);
                for (row, pole) in rows.iter_mut().zip(poles) {
                    row.push(pole);
                }
            }
            rows
        };
        let rows = side(Side::Upper)
            .into_iter()
            .zip(side(Side::Lower))
            .map(|(upper, lower)| Row { upper, lower })
            .collect();
        Self {
            degree: 3,
            knots: at.to_vec(),
            mults: clamped(at.len(), 3),
            rows,
        }
    }

    /// The row of poles of the curves at `v`.
    pub fn at(&self, v: f64) -> Row {
        let degree = self.degree as usize;
        let knots = flat(&self.knots, &self.mults);
        let basis = Basis::at(degree, &knots, self.rows.len(), v);
        let rows = &self.rows[basis.first..=basis.first + degree];
        let side = |side: Side| {
            (0..rows[0].side(side).len())
                .map(|i| {
                    rows.iter()
                        .zip(basis.values)
                        .fold([0.0; 3], |sum, (row, value)| {
                            add_scaled(sum, row.side(side)[i], value)
                        })
                })
                .collect()
        };
        Row {
            upper: side(Side::Upper),
            lower: side(Side::Lower),
        }
    }
}

/// How a panel carries a point of the section curves on a chord of 1 to its
/// place, at one share of its span, and how that changes along z.
struct Motion {
    share: f64,
    length: f64,
    z: f64,
    chords: [f64; 2],
    /// The pivot, and how it moves along z.
    pivot: P2,
    pivot_slope: P2,
    /// From the leading edge to the pivot, along the chord.
    ahead: f64,
    ahead_slope: f64,
    sin: f64,
    cos: f64,
    turn: f64,
    /// The chord and how it changes along z where the profile goes by the
    /// share: on an elliptical panel.
    own: Option<(f64, f64)>,
    /// On a panel without an edge to its neighbor.
    cubic: Option<OnCubic>,
}

/// Where on its cubics a panel without an edge to its neighbor is.
#[derive(Clone, Copy)]
struct OnCubic {
    at: Cubic,
    /// The chord there.
    chord: f64,
    /// How the chord changes along z at the panel's two ends.
    ends: [f64; 2],
}

/// How a point or a direction of the section at its own size changes along z
/// at the panel's two ends; only asked for on a panel without an edge to its
/// neighbor.
type Slopes = [P2; 2];

const NO_SLOPES: Slopes = [[0.0; 2]; 2];

impl Motion {
    /// A vector in the chord's own directions and its derivative, turned by
    /// the incidence.
    fn turned(&self, w: P2, dw: P2) -> (Vec3, Vec3) {
        let (sin, cos) = (self.sin, self.cos);
        let (x, y) = (cos * w[0] + sin * w[1], cos * w[1] - sin * w[0]);
        (
            [x, y, 0.0],
            [
                cos * dw[0] + sin * dw[1] + self.turn * y,
                cos * dw[1] - sin * dw[0] - self.turn * x,
                0.0,
            ],
        )
    }

    /// How far along a chord of 1 a point of the section is that is so far at
    /// the two ends.
    fn along(&self, inner: f64, outer: f64, slopes: [f64; 2]) -> f64 {
        if let Some(cubic) = &self.cubic {
            let ends = [self.chords[0] * inner, self.chords[1] * outer];
            return cubic.at.of(ends, slopes).0 / cubic.chord;
        }
        let part = if self.own.is_some() {
            self.share
        } else {
            let chord = self.chords[0] + self.share * (self.chords[1] - self.chords[0]);
            self.share * self.chords[1] / chord
        };
        inner + part * (outer - inner)
    }

    /// The blend of the inner and the outer end's vector at their own sizes,
    /// or on a chord of 1 and then at the chord's.
    fn blend(&self, inner: P2, outer: P2, slopes: Slopes) -> (P2, P2) {
        if let Some(cubic) = &self.cubic {
            let [x, y] = [0, 1].map(|k| {
                cubic.at.of(
                    [self.chords[0] * inner[k], self.chords[1] * outer[k]],
                    [slopes[0][k], slopes[1][k]],
                )
            });
            return ([x.0, y.0], [x.1, y.1]);
        }
        if let Some((chord, slope)) = self.own {
            let on = [0, 1].map(|k| inner[k] + self.share * (outer[k] - inner[k]));
            return (
                on.map(|v| chord * v),
                [0, 1].map(|k| slope * on[k] + chord * (outer[k] - inner[k]) / self.length),
            );
        }
        let from = inner.map(|v| self.chords[0] * v);
        let to = outer.map(|v| self.chords[1] * v);
        (
            [0, 1].map(|k| from[k] + self.share * (to[k] - from[k])),
            [0, 1].map(|k| (to[k] - from[k]) / self.length),
        )
    }

    /// The slopes of the point of the chord at `ratio`.
    fn on_chord(&self, ratio: f64) -> Slopes {
        self.cubic.map_or(NO_SLOPES, |cubic| {
            cubic.ends.map(|slope| [ratio * slope, 0.0])
        })
    }

    /// The point of the chord at `ratio`.
    fn chord_point(&self, ratio: f64) -> (Vec3, Vec3) {
        self.point([ratio, 0.0], [ratio, 0.0], self.on_chord(ratio))
    }

    /// A direction of the section curves.
    fn vector(&self, inner: P2, outer: P2, slopes: Slopes) -> (Vec3, Vec3) {
        let (w, dw) = self.blend(inner, outer, slopes);
        self.turned(w, dw)
    }

    /// A point of the section curves.
    fn point(&self, inner: P2, outer: P2, slopes: Slopes) -> (Vec3, Vec3) {
        let (w, dw) = self.blend(inner, outer, slopes);
        let (at, slope) = self.turned([w[0] - self.ahead, w[1]], [dw[0] - self.ahead_slope, dw[1]]);
        (
            [self.pivot[0] + at[0], self.pivot[1] + at[1], self.z],
            [
                self.pivot_slope[0] + slope[0],
                self.pivot_slope[1] + slope[1],
                1.0,
            ],
        )
    }
}

impl StationPlace {
    pub fn placement(&self) -> Placement<f64> {
        Placement {
            chord: self.chord,
            incidence_angle: self.incidence,
            pivot_ratio: self.pivot_ratio,
            x: self.x + (self.pivot_ratio - QUARTER) * self.chord,
            y: self.y,
        }
    }

    /// What changes along the span but the place along it.
    fn values(&self) -> PlaceSlope {
        PlaceSlope {
            x: self.x,
            y: self.y,
            chord: self.chord,
            incidence: self.incidence,
            pivot_ratio: self.pivot_ratio,
        }
    }

    /// The place `share` of the way to `outer`.
    fn towards(&self, outer: &Self, share: f64) -> Self {
        let mix = |a: f64, b: f64| a + share * (b - a);
        Self {
            z: mix(self.z, outer.z),
            x: mix(self.x, outer.x),
            y: mix(self.y, outer.y),
            chord: mix(self.chord, outer.chord),
            incidence: mix(self.incidence, outer.incidence),
            pivot_ratio: mix(self.pivot_ratio, outer.pivot_ratio),
        }
    }
}

fn acute(value: f64, message: impl Fn() -> String) -> Result<(), String> {
    if value.is_finite() && value.abs() < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(message())
    }
}

/// The values of a station on their own; the root's, with one panel the
/// tip's, or one of several.
fn check_station(station: &Station, which: Which) -> Result<(), String> {
    if !(station.chord.is_finite() && station.chord > 0.0) {
        return Err(match which {
            Which::Root => "the wing's root chord must be greater than zero".to_owned(),
            Which::OnlyTip => "the wing's tip chord must be greater than zero".to_owned(),
            Which::Section => format!(
                "the chord of the section “{}” must be greater than zero",
                station.name
            ),
        });
    }
    acute(station.incidence, || match which {
        Which::Root => "the wing's root incidence must be less than 90 degrees either way: beyond \
                        that the section is the wrong way round"
            .to_owned(),
        Which::OnlyTip => "the root incidence and the twist together must be less than 90 degrees \
                           either way: beyond that the tip is the wrong way round"
            .to_owned(),
        Which::Section => format!(
            "the incidence of the section “{}”, with the twists before it, must be less than 90 \
             degrees either way: beyond that it is the wrong way round",
            station.name
        ),
    })?;
    if !(0.0..=1.0).contains(&station.pivot_ratio) {
        return Err(
            "the twist axis must lie on the chord, from 0 % at the leading edge to 100 % at the \
             trailing edge"
                .to_owned(),
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Root,
    OnlyTip,
    Section,
}

/// The values of a panel on their own; `only` when the wing has no other.
fn check_panel(panel: &PanelSpec, only: bool) -> Result<(), String> {
    if !(panel.span.is_finite() && panel.span >= MIN_SPAN) {
        return Err(if only {
            "the wing's span is zero or too short to model: a negative span runs to the other side"
                .to_owned()
        } else {
            format!(
                "the span of the panel “{}” is zero or too short to model",
                panel.name
            )
        });
    }
    acute(panel.sweep, || {
        if only {
            "the wing's sweep must be less than 90 degrees either way".to_owned()
        } else {
            format!(
                "the sweep of the panel “{}” must be less than 90 degrees either way",
                panel.name
            )
        }
    })?;
    acute(panel.dihedral, || {
        if only {
            "the wing's dihedral must be less than 90 degrees either way".to_owned()
        } else {
            format!(
                "the dihedral of the panel “{}” must be less than 90 degrees either way",
                panel.name
            )
        }
    })?;
    if !(0.0..=1.0).contains(&panel.sweep_reference_ratio) {
        return Err(
            "the point the sweep is measured at must lie on the chord, from 0 % at the leading \
             edge to 100 % at the trailing edge"
                .to_owned(),
        );
    }
    if let ChordLaw::Elliptical { arc: Some([a, b]) } = panel.chord_law
        && !((0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b) && a != b)
    {
        return Err(if only {
            "the elliptical chord distribution of the wing must start and end at two different \
             places of its arc, from 0 % at the wide end to 100 % at the narrow one"
                .to_owned()
        } else {
            format!(
                "the elliptical chord distribution of the panel “{}” must start and end at two \
                 different places of its arc, from 0 % at the wide end to 100 % at the narrow one",
                panel.name
            )
        });
    }
    Ok(())
}

impl Wing {
    /// The wing of a definition's values (millimeters, radians, fractions),
    /// refused in words where it makes no wing.
    pub fn new(spec: &WingSpec) -> Result<Self, String> {
        if spec.panels.is_empty() {
            return Err("a wing needs a panel".to_owned());
        }
        let only = spec.panels.len() == 1;
        check_station(&spec.root, Which::Root)?;
        for panel in &spec.panels {
            check_panel(panel, only)?;
            let which = if only { Which::OnlyTip } else { Which::Section };
            check_station(&panel.outer, which)?;
        }
        let joins = joins(spec)?;
        let stations = places(spec);
        let (sections, end_section) = fitted_sections(spec)?;
        let longest = stations.iter().map(|s| s.chord).fold(0.0, f64::max);
        let lengths: Vec<f64> = stations.windows(2).map(|w| w[1].z - w[0].z).collect();
        let values: Vec<PlaceSlope> = stations.iter().map(StationPlace::values).collect();
        let flows = flow::flows(&lengths, &joins, &values, &sections);
        let mut wing = Self {
            spec: spec.clone(),
            panels: spec
                .panels
                .iter()
                .zip(stations.windows(2))
                .zip(flows)
                .map(|((panel, ends), flow)| Panel {
                    number: panel.number,
                    name: panel.name.clone(),
                    start: ends[0].z,
                    end: ends[1].z,
                    sections: Vec::new(),
                    flow,
                    bend: match panel.chord_law {
                        ChordLaw::Linear | ChordLaw::Joined(_) => None,
                        ChordLaw::Elliptical { arc } => Some(Bend {
                            arc: ChordArc::new(arc, [ends[0].chord, ends[1].chord]),
                            behind: panel.sweep_reference_ratio - QUARTER,
                        }),
                    },
                })
                .collect(),
            stations,
            stations_u: sections[0].upper.distinct_knots().0,
            sections,
            end_section,
            tolerance: FIT_TOLERANCE * longest,
            least_edge: 0.0,
            tip: None,
        };
        wing.check_trailing_edge()?;
        for panel in 0..wing.panels.len() {
            wing.check_flow(panel)?;
            wing.check_blend(panel)?;
            wing.panels[panel].sections = wing.enough_sections(panel)?;
        }
        wing.tip = tips::build(&wing, &spec.tip)?;
        Ok(wing)
    }

    /// What the wing was made from.
    pub fn spec(&self) -> &WingSpec {
        &self.spec
    }

    /// From the root to the last station: the panels' spans together.
    pub fn half_span(&self) -> f64 {
        self.last_station().z
    }

    /// From the root to the wingtip's farthest point.
    pub fn overall_half_span(&self) -> f64 {
        self.half_span() + self.tip.as_ref().map_or(0.0, |tip| tip.extension)
    }

    /// From the root to the wingtip's end along the wing: the length of the
    /// quarter chord's line as seen from the front, a winglet's with it.
    /// Another wingtip counts as far as it reaches.
    pub fn developed_half_span(&self) -> f64 {
        /// Two Gauss points on so many parts of a panel that bends.
        const PARTS: usize = 64;
        let panels: f64 = self
            .stations
            .windows(2)
            .zip(&self.panels)
            .map(|(w, panel)| {
                let (length, rise) = (w[1].z - w[0].z, w[1].y - w[0].y);
                let Some(flow) = &panel.flow else {
                    return length.hypot(rise);
                };
                let off = 0.5 / 3.0f64.sqrt();
                (0..PARTS)
                    .flat_map(|i| [0.5 - off, 0.5 + off].map(|at| (i as f64 + at) / PARTS as f64))
                    .map(|share| {
                        let slope = Cubic::at(share, length)
                            .of([w[0].y, w[1].y], flow.places.map(|p| p.y))
                            .1;
                        0.5 * length / PARTS as f64 * slope.hypot(1.0)
                    })
                    .sum()
            })
            .sum();
        panels + self.tip.as_ref().map_or(0.0, Tip::developed)
    }

    /// From the root outwards.
    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }

    /// Every station, the root's first: the panel `i` is between `i` and
    /// `i + 1`.
    pub fn stations(&self) -> &[StationPlace] {
        &self.stations
    }

    /// The panel at `z`: the inner one at a station, the first or the last
    /// past the wing's ends.
    pub fn panel_at(&self, z: f64) -> usize {
        let last = self.panels.len() - 1;
        self.panels[..last]
            .iter()
            .position(|p| z <= p.end)
            .unwrap_or(last)
    }

    /// The panels' area seen from above without the incidence: each one's
    /// mean chord times its span. Of this half, without the wingtip.
    pub fn planform_area(&self) -> f64 {
        self.stations
            .windows(2)
            .zip(&self.panels)
            .map(|(w, panel)| {
                let length = w[1].z - w[0].z;
                let mut mean = match &panel.bend {
                    Some(bend) => bend.arc.mean(),
                    None => 0.5 * (w[0].chord + w[1].chord),
                };
                if let Some(flow) = &panel.flow {
                    mean += length * (flow.places[0].chord - flow.places[1].chord) / 12.0;
                }
                mean * length
            })
            .sum()
    }

    /// Where a section made of the curves on a chord of 1 lies, at `z`
    /// between the root and the last station (the nearer of them past it).
    pub fn placement(&self, z: f64) -> Placement<f64> {
        let (panel, share) = self.share_at(z);
        self.place(panel, share).placement()
    }

    /// The airfoil section at `z`, from the root to the last station.
    pub fn section(&self, z: f64) -> Result<AirfoilSection, String> {
        if !(z >= -SLACK && z <= self.half_span() + SLACK) {
            return Err(
                "there is no section there: the place is past the wing's panels".to_owned(),
            );
        }
        let (panel, share) = self.share_at(z);
        self.section_in(panel, share)
    }

    /// The greatest thickness of the section at `z` ([`greatest_thickness`]).
    pub fn thickness(&self, z: f64) -> Result<f64, String> {
        Ok(greatest_thickness(&self.section(z)?))
    }

    /// A point of the upper or the lower surface with its derivatives; `u`
    /// is the section curves' parameter (0 the leading, 1 the trailing edge).
    /// Past either end of the panel, an inner one's too, it is the panel's
    /// own surface gone on straight along its lines there.
    pub fn surface(&self, panel: usize, side: Side, u: f64, z: f64) -> SurfacePoint {
        let (motion, past) = self.motion_at(panel, z);
        let [a, b] = [panel, panel + 1].map(|i| unit_curve(&self.sections[i], side).eval(u));
        let [on, across] = self.curve_slopes(panel, side, u);
        let (at, dz) = motion.point(a[0], b[0], on);
        let (du, turn) = motion.vector(a[1], b[1], across);
        SurfacePoint {
            at: add_scaled(at, dz, past),
            du: add_scaled(du, turn, past),
            dz,
        }
    }

    /// The section's points at `chord_ratio` of the chord from the leading
    /// edge (0) to the trailing edge (1), at `z`. Past the root and the last
    /// station it goes on straight, as [`Wing::surface`].
    pub fn at(&self, z: f64, chord_ratio: f64) -> ChordPoint {
        let panel = self.panel_at(z);
        let (motion, _) = self.motion_at(panel, z);
        let ratio = chord_ratio.clamp(0.0, 1.0);
        let along = |side: Side, u: f64| {
            let [a, b] =
                [panel, panel + 1].map(|i| unit_curve(&self.sections[i], side).point(u)[0]);
            let [on, _] = self.curve_slopes(panel, side, u);
            motion.along(a, b, on.map(|slope| slope[0]))
        };
        let of = |side: Side, u: f64| self.surface(panel, side, u, z).at;
        let upper = parameter(ratio, &|u| along(Side::Upper, u));
        let lower = parameter(ratio, &|u| along(Side::Lower, u));
        let middle = parameter(ratio, &|u| {
            0.5 * (along(Side::Upper, u) + along(Side::Lower, u))
        });
        let (a, b) = (of(Side::Upper, middle), of(Side::Lower, middle));
        ChordPoint {
            upper: of(Side::Upper, upper),
            lower: of(Side::Lower, lower),
            camber: [0, 1, 2].map(|k| 0.5 * (a[k] + b[k])),
            chord_line: self.chord_point(z, chord_ratio),
        }
    }

    /// The chord's point at `chord_ratio` alone, at `z`: what
    /// [`Wing::at`] has as `chord_line`, without a search for the others.
    pub fn chord_point(&self, z: f64, chord_ratio: f64) -> Vec3 {
        let (motion, past) = self.motion_at(self.panel_at(z), z);
        let (at, slope) = motion.chord_point(chord_ratio.clamp(0.0, 1.0));
        add_scaled(at, slope, past)
    }

    /// Whether the panel bends into a neighbor without an edge between them:
    /// its values are cubics along the span.
    pub fn bends(&self, panel: usize) -> bool {
        self.panels[panel].flow.is_some()
    }

    /// The station that a panel split at `share` of its span gets there, so
    /// that its two parts are the panel.
    pub fn split_values(&self, panel: usize, share: f64) -> Result<SplitStation, String> {
        let Some(ends) = self.stations.get(panel..panel + 2) else {
            return Err("the wing has no such panel".to_owned());
        };
        if self.panels[panel].flow.is_some() {
            return Err(
                "a panel with a tangent or a smooth transition bends between its two stations, and \
                 split in two it would have another shape: set its transitions to a break, split \
                 it, then choose them again"
                    .to_owned(),
            );
        }
        let span = ends[1].z - ends[0].z;
        if !(share * span >= MIN_SPAN && (1.0 - share) * span >= MIN_SPAN) {
            return Err(
                "a panel is split somewhere between its two ends, far enough from both for a panel \
                 on either side"
                    .to_owned(),
            );
        }
        let place = self.place(panel, share);
        let [inner, outer] = [panel, panel + 1].map(|i| self.station_spec(i));
        let arc = self.panels[panel].bend.map(|bend| bend.arc);
        let same = inner.profile == outer.profile
            && inner.trailing_edge == outer.trailing_edge
            && (arc.is_none() || self.sections[panel] == self.sections[panel + 1]);
        let profile = if same {
            None
        } else {
            Some(FileSection::from_curves(
                blend_name(&inner.profile, &outer.profile),
                &self.unit_section(panel, share)?,
            )?)
        };
        Ok(SplitStation {
            chord: place.chord,
            incidence: place.incidence,
            pivot_ratio: place.pivot_ratio,
            profile,
            arcs: arc.map(|arc| arc.split(share)),
        })
    }

    // For the outer shape and the wingtips.

    /// How far a face may be from the wing, mm.
    pub(crate) fn tolerance(&self) -> f64 {
        self.tolerance
    }

    /// The shortest trailing edge with two corners at this wing's size, mm.
    pub(crate) fn least_edge(&self) -> f64 {
        self.least_edge
    }

    /// The knots of the section curves.
    pub(crate) fn knots(&self) -> &[f64] {
        &self.stations_u
    }

    pub(crate) fn tip(&self) -> Option<&Tip> {
        self.tip.as_ref()
    }

    pub(crate) fn last_station(&self) -> &StationPlace {
        &self.stations[self.stations.len() - 1]
    }

    /// The last station's section on a chord of 1.
    pub(crate) fn last_unit(&self) -> &UnitSection {
        &self.sections[self.sections.len() - 1]
    }

    /// The station's own section, the same to the last bit for the panels on
    /// both sides of it.
    pub(crate) fn station_section(&self, station: usize) -> Result<AirfoilSection, String> {
        self.sections[station].placed(&self.stations[station].placement())
    }

    /// The faces of a panel along the span; the parameter is z.
    pub(crate) fn skin(&self, panel: usize) -> Result<Skin, String> {
        self.skin_through(panel, &self.panels[panel].sections)
    }

    /// How the poles of the last section go on along z where the last
    /// panel's faces end: the faces' own derivative.
    pub(crate) fn outward(&self) -> Result<Row, String> {
        let last = self.panels.len() - 1;
        if self.panels[last].sections.len() > 2 {
            return Ok(self.lines(last, 1.0));
        }
        let ends = [self.station_row(last)?, self.station_row(last + 1)?];
        let length = self.stations[last + 1].z - self.stations[last].z;
        Ok(ends[0].with(&ends[1], |a, b| {
            [(b[0] - a[0]) / length, (b[1] - a[1]) / length, 1.0]
        }))
    }

    /// The chord's point at `ratio` at the last station, and how it goes on
    /// for each millimeter along z.
    pub(crate) fn outward_point(&self, ratio: f64) -> (Vec3, Vec3) {
        self.motion(self.panels.len() - 1, 1.0).chord_point(ratio)
    }

    /// How the values and the poles of the last section, at their own size in
    /// the chord's directions, go on along z.
    pub(crate) fn outward_slopes(&self) -> (PlaceSlope, UnitSection) {
        let last = self.panels.len() - 1;
        if let Some(flow) = &self.panels[last].flow {
            return (flow.places[1], flow.sections[1].clone());
        }
        let (a, b) = (&self.stations[last], &self.stations[last + 1]);
        let motion = self.motion(last, 1.0);
        let slope = |from: f64, to: f64| (to - from) / motion.length;
        let mut place = PlaceSlope {
            x: slope(a.x, b.x),
            y: slope(a.y, b.y),
            chord: slope(a.chord, b.chord),
            incidence: slope(a.incidence, b.incidence),
            pivot_ratio: slope(a.pivot_ratio, b.pivot_ratio),
        };
        if let (Some(bend), Some((_, bent))) = (&self.panels[last].bend, motion.own) {
            place.x += bend.behind * (place.chord - bent);
            place.chord = bent;
        }
        let mut section = self.sections[last + 1].clone();
        for (curve, side) in [
            (&mut section.upper, Side::Upper),
            (&mut section.lower, Side::Lower),
        ] {
            let inner = &unit_curve(&self.sections[last], side).control;
            for (pole, from) in curve.control.iter_mut().zip(inner) {
                *pole = motion.blend(*from, *pole, NO_SLOPES).1;
            }
        }
        (place, section)
    }

    /// The section at the end of a wingtip that has a section there, on a
    /// chord of 1.
    pub(crate) fn end_unit(&self) -> &UnitSection {
        self.end_section
            .as_ref()
            .unwrap_or_else(|| self.last_unit())
    }

    /// Places along the last panel, its two ends among them, that show the
    /// line of a point of its chord: only the ends where that is straight.
    pub(crate) fn line_places(&self) -> Vec<f64> {
        const SPANS: usize = 24;
        let last = self.panels.len() - 1;
        let [a, b] = [&self.stations[last], &self.stations[last + 1]];
        let turn = b.incidence - a.incidence;
        let straight = !self.bends(last) && turn == 0.0 && a.pivot_ratio == b.pivot_ratio;
        let shares = match &self.panels[last].bend {
            Some(bend) => Spread::new(&bend.arc, turn).places(SPANS),
            None if straight => vec![0.0, 1.0],
            None => (0..=SPANS).map(|i| i as f64 / SPANS as f64).collect(),
        };
        shares.iter().map(|s| a.z + s * (b.z - a.z)).collect()
    }

    /// Whether the panel's chord goes along an arc or a cubic: its surfaces
    /// then bend also where its quarter chord does not.
    pub(crate) fn is_bent(&self, panel: usize) -> bool {
        self.panels[panel].bend.is_some() || self.bends(panel)
    }

    /// The chord at the last station as a vector, and how it changes along z.
    pub(crate) fn outward_chord(&self) -> (Vec3, Vec3) {
        let motion = self.motion(self.panels.len() - 1, 1.0);
        motion.vector([1.0, 0.0], [1.0, 0.0], motion.on_chord(1.0))
    }

    pub(crate) fn station_row(&self, station: usize) -> Result<Row, String> {
        Ok(Row::of(
            &self.station_section(station)?,
            self.stations[station].z,
        ))
    }

    fn station_spec(&self, station: usize) -> &Station {
        match station.checked_sub(1) {
            None => &self.spec.root,
            Some(panel) => &self.spec.panels[panel].outer,
        }
    }

    /// The panel at `z` and the share of its span there, 0 to 1.
    fn share_at(&self, z: f64) -> (usize, f64) {
        let panel = self.panel_at(z);
        let Panel { start, end, .. } = self.panels[panel];
        (panel, ((z - start) / (end - start)).clamp(0.0, 1.0))
    }

    /// The place at a share of a panel's span.
    fn place(&self, panel: usize, share: f64) -> StationPlace {
        let mut place = self.stations[panel].towards(&self.stations[panel + 1], share);
        if let Some(bend) = &self.panels[panel].bend {
            let (chord, _) = bend.arc.at(share);
            // The line `behind` the quarter chord stays where it would be
            // with an even chord.
            place.x += bend.behind * (place.chord - chord);
            place.chord = chord;
        }
        if let Some(flow) = &self.panels[panel].flow {
            let ends = [&self.stations[panel], &self.stations[panel + 1]];
            let cubic = Cubic::at(share, ends[1].z - ends[0].z);
            let of = |values: [f64; 2], slopes: [f64; 2]| cubic.of(values, slopes).0;
            place.x = of(ends.map(|e| e.x), flow.places.map(|p| p.x));
            place.y = of(ends.map(|e| e.y), flow.places.map(|p| p.y));
            place.chord = of(ends.map(|e| e.chord), flow.places.map(|p| p.chord));
            place.incidence = of(ends.map(|e| e.incidence), flow.places.map(|p| p.incidence));
            place.pivot_ratio = of(
                ends.map(|e| e.pivot_ratio),
                flow.places.map(|p| p.pivot_ratio),
            );
        }
        place
    }

    /// How the point of a panel's section curves at `u` and their derivative
    /// there, at their own size, change along z at the panel's two ends.
    fn curve_slopes(&self, panel: usize, side: Side, u: f64) -> [Slopes; 2] {
        let Some(flow) = &self.panels[panel].flow else {
            return [NO_SLOPES; 2];
        };
        let [inner, outer] = [0, 1].map(|k: usize| unit_curve(&flow.sections[k], side).eval(u));
        [[inner[0], outer[0]], [inner[1], outer[1]]]
    }

    /// The section of a panel on a chord of 1.
    fn unit_section(&self, panel: usize, share: f64) -> Result<UnitSection, String> {
        let [a, b] = [&self.stations[panel], &self.stations[panel + 1]];
        if let Some(flow) = &self.panels[panel].flow {
            let cubic = Cubic::at(share, b.z - a.z);
            let chord = self.place(panel, share).chord;
            let mut made = self.sections[panel].clone();
            for (curve, side) in [
                (&mut made.upper, Side::Upper),
                (&mut made.lower, Side::Lower),
            ] {
                let outer = &unit_curve(&self.sections[panel + 1], side).control;
                let [from, to] =
                    [0, 1].map(|k: usize| &unit_curve(&flow.sections[k], side).control);
                for (i, pole) in curve.control.iter_mut().enumerate() {
                    *pole = [0, 1].map(|k| {
                        let ends = [a.chord * pole[k], b.chord * outer[i][k]];
                        cubic.of(ends, [from[i][k], to[i][k]]).0 / chord
                    });
                }
            }
            return Ok(made);
        }
        let part = if self.panels[panel].bend.is_some() {
            share
        } else {
            share * b.chord / a.towards(b, share).chord
        };
        self.sections[panel].between(&self.sections[panel + 1], part)
    }

    fn section_in(&self, panel: usize, share: f64) -> Result<AirfoilSection, String> {
        if share <= 0.0 {
            return self.station_section(panel);
        }
        if share >= 1.0 {
            return self.station_section(panel + 1);
        }
        self.unit_section(panel, share)?
            .placed(&self.place(panel, share).placement())
    }

    fn motion(&self, panel: usize, share: f64) -> Motion {
        let (a, b) = (&self.stations[panel], &self.stations[panel + 1]);
        let length = b.z - a.z;
        let place = self.place(panel, share);
        let slope = |from: f64, to: f64| (to - from) / length;
        let (mut quarter, mut chord) = (slope(a.x, b.x), slope(a.chord, b.chord));
        let mut own = None;
        if let Some(bend) = &self.panels[panel].bend {
            let bent = bend.arc.at(share).1 / length;
            quarter += bend.behind * (chord - bent);
            chord = bent;
            own = Some((place.chord, bent));
        }
        let mut pivot = slope(a.pivot_ratio, b.pivot_ratio);
        let (mut rise, mut turn) = (slope(a.y, b.y), slope(a.incidence, b.incidence));
        let mut cubic = None;
        if let Some(flow) = &self.panels[panel].flow {
            let at = Cubic::at(share, length);
            let of = |values: [f64; 2], slopes: [f64; 2]| at.of(values, slopes).1;
            quarter = of([a.x, b.x], flow.places.map(|p| p.x));
            rise = of([a.y, b.y], flow.places.map(|p| p.y));
            chord = of([a.chord, b.chord], flow.places.map(|p| p.chord));
            turn = of([a.incidence, b.incidence], flow.places.map(|p| p.incidence));
            pivot = of(
                [a.pivot_ratio, b.pivot_ratio],
                flow.places.map(|p| p.pivot_ratio),
            );
            cubic = Some(OnCubic {
                at,
                chord: place.chord,
                ends: flow.places.map(|p| p.chord),
            });
        }
        let (sin, cos) = place.incidence.sin_cos();
        // The pivot moves along the chord with its share and the chord.
        let ahead_slope = pivot * place.chord + place.pivot_ratio * chord;
        Motion {
            share,
            length,
            z: place.z,
            chords: [a.chord, b.chord],
            pivot: [
                place.x + (place.pivot_ratio - QUARTER) * place.chord,
                place.y,
            ],
            pivot_slope: [quarter + ahead_slope - QUARTER * chord, rise],
            ahead: place.pivot_ratio * place.chord,
            ahead_slope,
            sin,
            cos,
            turn,
            own,
            cubic,
        }
    }

    /// The panel's motion at `z`, or at its nearer end, and how far past
    /// that `z` is.
    fn motion_at(&self, panel: usize, z: f64) -> (Motion, f64) {
        let Panel { start, end, .. } = self.panels[panel];
        let inside = z.clamp(start, end);
        let motion = self.motion(panel, (inside - start) / (end - start));
        (motion, z - inside)
    }

    /// The derivatives of the poles along z.
    fn lines(&self, panel: usize, share: f64) -> Row {
        let motion = self.motion(panel, share);
        let side = |side: Side| {
            let [a, b] = [panel, panel + 1].map(|i| &unit_curve(&self.sections[i], side).control);
            let slopes = |i: usize| match &self.panels[panel].flow {
                Some(flow) => flow
                    .sections
                    .each_ref()
                    .map(|section| unit_curve(section, side).control[i]),
                None => NO_SLOPES,
            };
            a.iter()
                .zip(b)
                .enumerate()
                .map(|(i, (a, b))| motion.point(*a, *b, slopes(i)).1)
                .collect()
        };
        Row {
            upper: side(Side::Upper),
            lower: side(Side::Lower),
        }
    }

    fn skin_through(&self, panel: usize, at: &[f64]) -> Result<Skin, String> {
        let ends = [self.station_row(panel)?, self.station_row(panel + 1)?];
        let last = at.len() - 1;
        if last < 2 {
            return Ok(Skin::ruled(at[0], at[last], ends));
        }
        let [first, end] = ends;
        let mut rows = vec![first];
        for z in &at[1..last] {
            rows.push(self.row_in(panel, *z)?);
        }
        rows.push(end);
        Ok(Skin::through(
            at,
            &rows,
            &self.lines(panel, 0.0),
            &self.lines(panel, 1.0),
        ))
    }

    fn row_in(&self, panel: usize, z: f64) -> Result<Row, String> {
        let Panel { start, end, .. } = self.panels[panel];
        Ok(Row::of(
            &self.section_in(panel, (z - start) / (end - start))?,
            z,
        ))
    }

    /// The places of the sections that keep the panel's faces within the
    /// tolerance.
    fn enough_sections(&self, panel: usize) -> Result<Vec<f64>, String> {
        /// Places between two sections where the faces are compared.
        const SAMPLES: usize = 8;
        let Panel {
            start, end, bend, ..
        } = self.panels[panel];
        let turn = self.stations[panel + 1].incidence - self.stations[panel].incidence;
        let spread = bend.map(|bend| Spread::new(&bend.arc, turn));
        let limit = if bend.is_some() {
            MAX_BENT_SECTIONS
        } else {
            MAX_SECTIONS
        };
        let mut spans = 1;
        loop {
            let mut at: Vec<f64> = match &spread {
                Some(spread) => spread
                    .places(spans)
                    .iter()
                    .map(|share| start + (end - start) * share)
                    .collect(),
                None => (0..=spans)
                    .map(|i| start + (end - start) * i as f64 / spans as f64)
                    .collect(),
            };
            at[spans] = end;
            let skin = self.skin_through(panel, &at)?;
            let mut far = 0.0;
            for w in at.windows(2) {
                for i in 1..=SAMPLES {
                    let z = w[0] + (w[1] - w[0]) * i as f64 / (SAMPLES + 1) as f64;
                    far = larger(far, self.row_in(panel, z)?.far(&skin.at(z)));
                }
            }
            if far <= self.tolerance {
                return Ok(at);
            }
            if spans + 1 == limit {
                let only = self.panels.len() == 1;
                return Err(if bend.is_some() && only {
                    "the wing narrows too far for an elliptical chord distribution: use a longer \
                     chord at its narrow end or less twist"
                        .to_owned()
                } else if bend.is_some() {
                    format!(
                        "the panel “{}” narrows too far for an elliptical chord distribution: use \
                         a longer chord at its narrow end or less twist",
                        self.panels[panel].name
                    )
                } else if self.bends(panel) {
                    format!(
                        "the panel “{}” bends too sharply to go over into the next one without an \
                         edge: use less difference between its stations or a longer span, or set \
                         the transition to a break",
                        self.panels[panel].name
                    )
                } else if only {
                    "the wing's tip is twisted too far against its root for so short a panel: use \
                     less twist or a longer span"
                        .to_owned()
                } else {
                    format!(
                        "the panel “{}” is twisted too far for its span: use less twist or a \
                         longer span",
                        self.panels[panel].name
                    )
                });
            }
            // The distance falls with the fourth power of the spans.
            let more = (spans as f64 * (far / self.tolerance).sqrt().sqrt()).ceil();
            // Not a number and infinity try one more.
            let next = if spans > 1 && more.is_finite() {
                more.min(limit as f64) as usize
            } else {
                spans + 1
            };
            spans = next.clamp(spans + 1, limit - 1);
        }
    }

    /// A trailing edge whose two corners the kernel could take for one at
    /// the wing's size is refused, not widened or left out.
    fn check_trailing_edge(&mut self) -> Result<(), String> {
        let sections: Vec<AirfoilSection> = (0..self.stations.len())
            .map(|i| self.station_section(i))
            .collect::<Result<_, _>>()?;
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for section in &sections {
            for [x, y] in section.upper.control.iter().chain(&section.lower.control) {
                low = [low[0].min(*x), low[1].min(*y)];
                high = [high[0].max(*x), high[1].max(*y)];
            }
        }
        let size = norm([high[0] - low[0], high[1] - low[1], self.half_span()]);
        self.least_edge = 2.0 * CORNER.max(CORNER_SHARE * size);
        let thin = |section: &AirfoilSection| {
            section
                .trailing_edge
                .is_some_and(|[a, b]| dist(a, b) < self.least_edge)
        };
        if sections.iter().any(thin) {
            return Err(
                "the trailing edge is too thin to model on a wing of this size: use a thicker or \
                 a sharp trailing edge"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Values that go along cubics can leave the range the stations' are in:
    /// there is a section all along the panel.
    fn check_flow(&self, panel: usize) -> Result<(), String> {
        const PLACES: usize = 32;
        if !self.bends(panel) {
            return Ok(());
        }
        for i in 1..PLACES {
            let share = i as f64 / PLACES as f64;
            let place = self.place(panel, share);
            let whole =
                place.chord > 0.0 && place.incidence.abs() < std::f64::consts::FRAC_PI_2 && {
                    let unit = self.unit_section(panel, share)?;
                    let end = |curve: &Nurbs| curve.control[curve.control.len() - 1];
                    unit.is_sharp()
                        || place.chord * dist(end(&unit.upper), end(&unit.lower)) >= self.least_edge
                };
            if !whole {
                return Err(format!(
                    "without an edge to its neighbor the panel “{}” bends so far that its section \
                     is lost between its two stations: use less difference in chord and twist, a \
                     longer span, or set the transition to a break",
                    self.panels[panel].name
                ));
            }
        }
        Ok(())
    }

    /// Two different profiles blend into sections of their own: none of
    /// them crosses itself.
    fn check_blend(&self, panel: usize) -> Result<(), String> {
        const BETWEEN: usize = 16;
        if !self.bends(panel) && self.sections[panel] == self.sections[panel + 1] {
            return Ok(());
        }
        for i in 1..BETWEEN {
            self.unit_section(panel, i as f64 / BETWEEN as f64)?
                .check_crossing()
                .map_err(|_| {
                    if self.panels.len() == 1 {
                        "the root and the tip profile are too different: the wing's surfaces cross \
                         between them"
                            .to_owned()
                    } else {
                        format!(
                            "the profiles at the two ends of the panel “{}” are too different: \
                             its surfaces cross between them",
                            self.panels[panel].name
                        )
                    }
                })?;
        }
        Ok(())
    }
}

fn unit_curve(section: &UnitSection, side: Side) -> &Nurbs {
    match side {
        Side::Upper => &section.upper,
        Side::Lower => &section.lower,
    }
}

/// The parameter where a curve that starts at 0 is `ratio` along the chord,
/// the last one: near a cambered nose the upper surface first goes back a
/// little.
fn parameter(ratio: f64, along: &dyn Fn(f64) -> f64) -> f64 {
    if ratio <= 0.0 {
        return 0.0;
    }
    if along(1.0) <= ratio {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..52 {
        let middle = 0.5 * (low + high);
        if along(middle) <= ratio {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high)
}

/// What is between each two panels; None: an edge.
fn joins(spec: &WingSpec) -> Result<Vec<Option<Transition>>, String> {
    spec.panels
        .windows(2)
        .map(|pair| match (pair[0].chord_law, pair[1].chord_law) {
            (ChordLaw::Joined(_), ChordLaw::Elliptical { .. }) => Err(format!(
                "the panel “{}” has an elliptical chord distribution, which gives it a course of \
                 its own: make its chord linear or set the transition into it to a break",
                pair[1].name
            )),
            (ChordLaw::Joined(transition), _) => Ok(Some(transition)),
            _ => Ok(None),
        })
        .collect()
}

/// Where the stations are.
fn places(spec: &WingSpec) -> Vec<StationPlace> {
    let root = &spec.root;
    let mut stations = vec![StationPlace {
        z: 0.0,
        x: 0.0,
        y: 0.0,
        chord: root.chord,
        incidence: root.incidence,
        pivot_ratio: root.pivot_ratio,
    }];
    let mut before = stations[0];
    for panel in &spec.panels {
        let outer = &panel.outer;
        // The point the sweep is measured at goes along a straight line.
        let ahead = (panel.sweep_reference_ratio - QUARTER) * (outer.chord - before.chord);
        before = StationPlace {
            z: before.z + panel.span,
            x: before.x + panel.span * panel.sweep.tan() - ahead,
            y: before.y + panel.span * panel.dihedral.tan(),
            chord: outer.chord,
            incidence: outer.incidence,
            pivot_ratio: outer.pivot_ratio,
        };
        stations.push(before);
    }
    stations
}

/// The airfoil at the end of a wingtip that has a section there, and its
/// trailing edge on a chord of 1.
fn tip_section(
    spec: &WingSpec,
) -> Result<Option<(&AirfoilProfile<f64>, UnitTrailingEdge)>, String> {
    let (end, chord): (&Option<EndProfile>, f64) = match &spec.tip {
        TipSpec::Winglet(winglet) => {
            if !(winglet.chord.is_finite() && winglet.chord >= MIN_SPAN) {
                return Err(
                    "the chord at the winglet's tip is zero or too short to model".to_owned(),
                );
            }
            (&winglet.end, winglet.chord)
        }
        TipSpec::Guided(guided) => match guided.end_chord() {
            Some(chord) => (&guided.end, chord),
            None if guided.end.is_some() => {
                return Err(
                    "the wingtip's two guide curves meet in a point, so there is no place for an \
                     end profile: leave the profile out or end the curves apart"
                        .to_owned(),
                );
            }
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let last = spec.panels.last().map_or(&spec.root, |panel| &panel.outer);
    let (profile, edge) = match end {
        Some(end) => (&end.profile, &end.trailing_edge),
        None => (&last.profile, &last.trailing_edge),
    };
    profile
        .check()
        .map_err(|error| format!("profile of the wingtip: {error}"))?;
    Ok(Some((profile, edge.on_unit_chord(chord)?)))
}

/// The stations' sections on a chord of 1 and the one at the wingtip's end,
/// all on the same knots.
fn fitted_sections(spec: &WingSpec) -> Result<(Vec<UnitSection>, Option<UnitSection>), String> {
    let stations: Vec<&Station> = std::iter::once(&spec.root)
        .chain(spec.panels.iter().map(|p| &p.outer))
        .collect();
    let several = spec.panels.len() > 1;
    let linked = stations.iter().all(|s| s.profile == stations[0].profile);
    let named = |i: usize, error: String| {
        if linked {
            error
        } else if several {
            format!("profile of the section “{}”: {error}", stations[i].name)
        } else if i == 0 {
            format!("root profile: {error}")
        } else {
            format!("tip profile: {error}")
        }
    };
    // A section that several stations have is fitted once.
    let mut wanted: Vec<(&AirfoilProfile<f64>, UnitTrailingEdge)> = Vec::new();
    let mut which = Vec::with_capacity(stations.len());
    for (i, station) in stations.iter().enumerate() {
        station.profile.check().map_err(|e| named(i, e))?;
        let edge = station.trailing_edge.on_unit_chord(station.chord)?;
        let own = (&station.profile, edge);
        let at = wanted.iter().position(|w| *w == own).unwrap_or_else(|| {
            wanted.push(own);
            wanted.len() - 1
        });
        which.push(at);
    }
    let end = tip_section(spec)?.map(|own| {
        wanted.iter().position(|w| *w == own).unwrap_or_else(|| {
            wanted.push(own);
            wanted.len() - 1
        })
    });
    let fitted = UnitSection::matched(&wanted).map_err(|error| {
        // Whose fault it is, where one of them is not even a section alone.
        let own = which.iter().enumerate().find_map(|(i, at)| {
            let (profile, edge) = wanted[*at];
            UnitSection::new(profile, edge).err().map(|e| named(i, e))
        });
        let of_the_tip = || {
            let (profile, edge) = wanted[end?];
            let error = UnitSection::new(profile, edge).err()?;
            Some(format!("profile of the wingtip: {error}"))
        };
        own.or_else(of_the_tip).unwrap_or(error)
    })?;
    if end.is_some_and(|end| {
        fitted[end].is_sharp() != fitted[0].is_sharp()
            && which
                .iter()
                .all(|at| fitted[*at].is_sharp() == fitted[0].is_sharp())
    }) {
        return Err(
            "the wingtip's end and the wing do not fit together: one of them has a sharp trailing \
             edge and the other does not. Choose a sharp or a custom trailing edge for the wing, \
             or another profile for the wingtip"
                .to_owned(),
        );
    }
    if fitted.iter().any(|s| s.is_sharp() != fitted[0].is_sharp()) {
        return Err(if several {
            "some sections of the wing have a sharp trailing edge and others do not: choose a \
             sharp or a custom trailing edge for the whole wing"
                .to_owned()
        } else {
            "one end of the wing has a sharp trailing edge and the other does not: choose a sharp \
             or a custom trailing edge for the wing"
                .to_owned()
        });
    }
    Ok((
        which.iter().map(|at| fitted[*at].clone()).collect(),
        end.map(|at| fitted[at].clone()),
    ))
}

/// The name of the section between two profiles: both of theirs.
fn blend_name(inner: &AirfoilProfile<f64>, outer: &AirfoilProfile<f64>) -> Option<String> {
    let name = |profile: &AirfoilProfile<f64>| {
        profile
            .file()
            .and_then(FileSection::name)
            .map(str::to_owned)
            .or_else(|| profile.designation())
    };
    let (inner, outer) = (name(inner)?, name(outer)?);
    Some(if inner == outer {
        inner
    } else {
        format!("{inner} / {outer}")
    })
}
