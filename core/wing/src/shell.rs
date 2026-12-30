// SPDX-License-Identifier: MIT
//! The outer shape of a wing as faces that close (`docs/wings.md`): the
//! panels' surfaces, the wingtip's and the plane ends.
//!
//! Neighbors share the poles of the curve they meet in: both panels at a
//! station have its section to the last bit, and the upper, the lower and
//! the trailing edge face of a panel the same edges. Only a wingtip that
//! needs more knots than the section has starts with the same curve on more
//! poles.

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::segments::NamedSegment;
use mitcad_sketch::airfoil::AirfoilSection;
use mitcad_vec3::{Vec3, add_scaled, cross, dot, norm, scale, sub, unit};

use crate::measure::{area, length_round};
use crate::spec::{Side, TipSpec};
use crate::spline::{Basis, clamped, flat};
use crate::wing::{Row, Skin, Wing};

/// What a face of the shape is; a number is its panel's
/// ([`crate::PanelSpec`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Upper(u32),
    Lower(u32),
    TrailingEdge(u32),
    /// The plane end at the root of the first panel.
    Root,
    /// The outermost plane end: a flat wing's, or the wingtip's own.
    Tip,
    /// The plane inner end of a panel that is a body of its own.
    Start(u32),
    /// The plane outer end of a panel that something else goes on from.
    End(u32),
    TipUpper,
    TipLower,
    TipTrailingEdge,
    /// A rounded wingtip's one surface.
    TipSide,
    /// The plane inner end of a wingtip that is a body of its own.
    TipBase,
}

/// A surface patch: non-rational B-spline, poles and knots as in
/// `mitcad_model_base::kernel::SurfacePatch`. Its first parameter runs along
/// the section (from the leading to the trailing edge, or across the
/// trailing edge from the lower to the upper surface), the second outwards;
/// on the upper surfaces and a rounded wingtip the normal of the two points
/// inwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    pub role: Role,
    pub u_degree: u32,
    pub v_degree: u32,
    pub nu: usize,
    pub nv: usize,
    /// The pole (i, j), i along u, at `i * nv + j`.
    pub poles: Vec<[f64; 3]>,
    pub u_knots: Vec<f64>,
    pub u_mults: Vec<u32>,
    pub v_knots: Vec<f64>,
    pub v_mults: Vec<u32>,
}

/// A plane face in the coordinates of its own plane: the point `(a, b)` of
/// the outline is `origin + a x_axis + b y_axis`. The outline is closed and
/// runs counter-clockwise.
#[derive(Debug, Clone, PartialEq)]
pub struct Cap {
    pub role: Role,
    pub origin: [f64; 3],
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
    pub outline: Vec<NamedSegment>,
}

/// Faces that close into a solid.
#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    pub patches: Vec<Patch>,
    pub caps: Vec<Cap>,
    /// mm³.
    pub volume: f64,
    /// How far a solid made of these faces may be from `volume`.
    pub volume_tolerance: f64,
}

/// Which part of the wing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// The panels and the wingtip in one, without faces inside.
    Whole,
    /// The panels in one, with a flat end: [`Role::Tip`] on a wing with a
    /// flat tip, else the last panel's [`Role::End`].
    Panels,
    /// One panel, by its number. Its ends are [`Role::Root`] and
    /// [`Role::Tip`] where the wing's are, else [`Role::Start`] and
    /// [`Role::End`].
    Panel(u32),
    /// The wingtip alone; a flat one has none.
    Tip,
}

/// The five Gauss points from -1 to 1 and their weights: exact for
/// polynomials up to the ninth degree.
pub(crate) const GAUSS: [(f64, f64); 5] = [
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.0, 0.568_888_888_888_888_9),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// The share of a volume that the kernel's integration may be off by.
const VOLUME_SHARE: f64 = 1e-4;

impl Wing {
    /// The faces of a part of the wing.
    pub fn shell(&self, piece: Piece) -> Result<Shell, String> {
        let count = self.panels().len();
        match piece {
            Piece::Whole => {
                let mut shell = self.panels_shell(0, count, Role::Root)?;
                if let Some(tip) = self.tip() {
                    shell.join(tip.shell());
                } else {
                    shell.caps.push(self.flat_end(count, Role::Tip)?);
                }
                Ok(shell)
            }
            Piece::Panels => {
                let mut shell = self.panels_shell(0, count, Role::Root)?;
                shell.caps.push(self.flat_end(count, self.end_role(count))?);
                Ok(shell)
            }
            Piece::Panel(number) => {
                let Some(panel) = self.panels().iter().position(|p| p.number == number) else {
                    return Err("the wing has no such panel".to_owned());
                };
                let start = if panel == 0 {
                    Role::Root
                } else {
                    Role::Start(number)
                };
                let mut shell = self.panels_shell(panel, panel + 1, start)?;
                let end = self.end_role(panel + 1);
                shell.caps.push(self.flat_end(panel + 1, end)?);
                Ok(shell)
            }
            Piece::Tip => {
                let Some(tip) = self.tip() else {
                    return Err(
                        "a flat wingtip is the end of the last panel and no body of its \
                                own"
                        .to_owned(),
                    );
                };
                let mut shell = tip.shell();
                shell.caps.push(self.flat_end(count, Role::TipBase)?);
                Ok(shell)
            }
        }
    }

    /// The flat end at a station whose outer side is empty.
    fn end_role(&self, station: usize) -> Role {
        if station == self.panels().len() && self.spec().tip == TipSpec::Flat {
            Role::Tip
        } else {
            Role::End(self.panels()[station - 1].number)
        }
    }

    /// The panels `from..to` in one, open at the outer end.
    fn panels_shell(&self, from: usize, to: usize, start: Role) -> Result<Shell, String> {
        let mut shell = Shell {
            patches: Vec::new(),
            caps: vec![self.flat_end(from, start)?],
            volume: 0.0,
            volume_tolerance: 0.0,
        };
        for index in from..to {
            let panel = &self.panels()[index];
            let roles = [Role::Upper, Role::Lower, Role::TrailingEdge].map(|r| r(panel.number));
            shell
                .patches
                .extend(self.skin(index)?.patches(self.knots(), roles));
            // A section's area does not depend on its incidence, and a
            // blend's is a quadratic of the place, which Simpson's rule
            // integrates exactly.
            let middle = 0.5 * (panel.start + panel.end);
            let sections = [panel.start, middle, panel.end].map(|z| self.section(z));
            let mut areas = [0.0; 3];
            let mut longest = 0.0f64;
            for (value, section) in areas.iter_mut().zip(sections) {
                let section = section?;
                *value = area(&section);
                longest = longest.max(length_round(&section));
            }
            let span = panel.end - panel.start;
            let volume = if self.bends(index) {
                // The section's points are cubics of the place, its area a
                // polynomial of the sixth degree.
                let mut sum = 0.0;
                for (place, weight) in GAUSS {
                    let section = self.section(middle + 0.5 * place * span)?;
                    sum += 0.5 * weight * area(&section);
                    longest = longest.max(length_round(&section));
                }
                span * sum
            } else if self.is_bent(index) {
                // Times a chord whose square is one too: a quartic, for the
                // three Gauss points.
                let off = 0.5 * span * 0.6f64.sqrt();
                let [a, b] = [middle - off, middle + off].map(|z| self.section(z));
                span * (5.0 * area(&a?) + 8.0 * areas[1] + 5.0 * area(&b?)) / 18.0
            } else {
                span * (areas[0] + 4.0 * areas[1] + areas[2]) / 6.0
            };
            shell.volume += volume;
            shell.volume_tolerance +=
                2.0 * self.tolerance() * longest * span + VOLUME_SHARE * volume;
        }
        Ok(shell)
    }

    /// The section of a station as a plane face.
    fn flat_end(&self, station: usize, role: Role) -> Result<Cap, String> {
        Ok(Cap::section(
            role,
            [0.0, 0.0, self.stations()[station].z],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            &self.station_section(station)?,
        ))
    }
}

impl Shell {
    fn join(&mut self, other: Self) {
        self.patches.extend(other.patches);
        self.caps.extend(other.caps);
        self.volume += other.volume;
        self.volume_tolerance += other.volume_tolerance;
    }

    /// How far the volume of faces of the area `area`, each within
    /// `tolerance` of what it is meant to be, may be from `volume`.
    pub(crate) fn tolerance_of(volume: f64, area: f64, tolerance: f64) -> f64 {
        2.0 * tolerance * area + VOLUME_SHARE * volume.abs()
    }
}

impl Skin {
    /// The faces between the rows: the upper, the lower and, unless the
    /// trailing edge is sharp, the one between them, straight across.
    pub(crate) fn patches(&self, stations: &[f64], roles: [Role; 3]) -> Vec<Patch> {
        let [upper, lower, edge] = roles;
        let mut patches: Vec<Patch> = [(upper, Side::Upper), (lower, Side::Lower)]
            .into_iter()
            .map(|(role, side)| {
                let columns: Vec<&[Vec3]> = self.rows.iter().map(|row| row.side(side)).collect();
                self.patch(role, (3, stations), &columns)
            })
            .collect();
        if !self.rows[0].is_sharp() {
            let across: Vec<[Vec3; 2]> = self.rows.iter().map(Row::trailing_edge).collect();
            let columns: Vec<&[Vec3]> = across.iter().map(|ends| &ends[..]).collect();
            patches.push(self.patch(edge, (1, &[0.0, 1.0]), &columns));
        }
        patches
    }

    fn patch(&self, role: Role, (degree, knots): (u32, &[f64]), rows: &[&[Vec3]]) -> Patch {
        Patch::new(
            role,
            (degree, knots.to_vec(), clamped(knots.len(), degree)),
            (self.degree, self.knots.clone(), self.mults.clone()),
            rows,
        )
    }
}

impl Patch {
    /// `rows` are the poles along u, one row for each pole along v; a
    /// direction is its degree, its distinct knots and their multiplicities.
    pub(crate) fn new(
        role: Role,
        (u_degree, u_knots, u_mults): (u32, Vec<f64>, Vec<u32>),
        (v_degree, v_knots, v_mults): (u32, Vec<f64>, Vec<u32>),
        rows: &[&[Vec3]],
    ) -> Self {
        let (nu, nv) = (rows[0].len(), rows.len());
        let poles = (0..nu)
            .flat_map(|i| rows.iter().map(move |row| row[i]))
            .collect();
        Self {
            role,
            u_degree,
            v_degree,
            nu,
            nv,
            poles,
            u_knots,
            u_mults,
            v_knots,
            v_mults,
        }
    }

    /// The point at `(u, v)` and its two derivatives.
    pub fn eval(&self, u: f64, v: f64) -> [Vec3; 3] {
        self.eval_on(
            &flat(&self.u_knots, &self.u_mults),
            &flat(&self.v_knots, &self.v_mults),
            u,
            v,
        )
    }

    fn eval_on(&self, u_knots: &[f64], v_knots: &[f64], u: f64, v: f64) -> [Vec3; 3] {
        let (p, q) = (self.u_degree as usize, self.v_degree as usize);
        let along = Basis::at(p, u_knots, self.nu, u);
        let out = Basis::at(q, v_knots, self.nv, v);
        let mut sums = [[0.0; 3]; 3];
        for i in 0..=p {
            let row = (along.first + i) * self.nv + out.first;
            for (j, pole) in self.poles[row..=row + q].iter().enumerate() {
                let weights = [
                    along.values[i] * out.values[j],
                    along.slopes[i] * out.values[j],
                    along.values[i] * out.slopes[j],
                ];
                for (sum, weight) in sums.iter_mut().zip(weights) {
                    *sum = add_scaled(*sum, *pole, weight);
                }
            }
        }
        sums
    }

    /// The volume between the patch and the point `about`, positive where
    /// the patch looks away from it, and the patch's area. The first is a
    /// polynomial on each piece, which the five Gauss points integrate
    /// exactly.
    pub(crate) fn sweep(&self, about: Vec3) -> (f64, f64) {
        let places = |knots: &[f64]| -> Vec<(f64, f64)> {
            knots
                .windows(2)
                .flat_map(|w| {
                    let (middle, half) = (0.5 * (w[0] + w[1]), 0.5 * (w[1] - w[0]));
                    GAUSS.map(|(x, weight)| (middle + half * x, weight * half))
                })
                .collect()
        };
        let u_knots = flat(&self.u_knots, &self.u_mults);
        let v_knots = flat(&self.v_knots, &self.v_mults);
        let (across, outwards) = (places(&self.u_knots), places(&self.v_knots));
        let (mut volume, mut area) = (0.0, 0.0);
        for (u, a) in &across {
            for (v, b) in &outwards {
                let [at, du, dv] = self.eval_on(&u_knots, &v_knots, *u, *v);
                let normal = cross(du, dv);
                volume += a * b * dot(sub(at, about), normal) / 3.0;
                area += a * b * norm(normal);
            }
        }
        let sign = match self.role {
            Role::Upper(_) | Role::TipUpper | Role::TipSide => -1.0,
            _ => 1.0,
        };
        (sign * volume, area)
    }
}

impl Cap {
    /// The volume between a face of the area `area` and the point `about`.
    pub(crate) fn sweep(&self, about: Vec3, area: f64) -> f64 {
        let normal = cross(self.x_axis, self.y_axis);
        dot(sub(self.origin, about), normal) * area / 3.0
    }

    /// The face of a section placed on the plane of `x_axis` and `y_axis`.
    pub(crate) fn section(
        role: Role,
        origin: Vec3,
        [x_axis, y_axis]: [Vec3; 2],
        section: &AirfoilSection,
    ) -> Self {
        Self {
            role,
            origin,
            x_axis,
            y_axis,
            outline: section.segments(),
        }
    }
}

/// An edge of a plane face, in space.
pub(crate) enum FaceEdge<'a> {
    Straight(&'a str, [Vec3; 2]),
    /// A cubic curve: its poles, distinct knots and multiplicities.
    Curved(&'a str, Vec<Vec3>, &'a [f64], &'a [u32]),
}

impl Row {
    /// The trailing edge from the lower to the upper surface.
    pub(crate) fn trailing_edge(&self) -> [Vec3; 2] {
        [
            self.lower[self.lower.len() - 1],
            self.upper[self.upper.len() - 1],
        ]
    }
}

/// The face inside `edges`, which go round it counter-clockwise with `right`
/// to the right and `up` upwards; None where they do not lie in one plane
/// through `origin` to within `slack`.
pub(crate) fn plane_face(
    role: Role,
    origin: Vec3,
    (right, up): (Vec3, Vec3),
    edges: Vec<FaceEdge<'_>>,
    slack: f64,
) -> Option<Cap> {
    let x_axis = unit(right)?;
    let normal = unit(cross(x_axis, up))?;
    let y_axis = cross(normal, x_axis);
    let place = |p: Vec3| {
        let d = sub(p, origin);
        (dot(d, normal).abs() <= slack).then(|| [dot(d, x_axis), dot(d, y_axis)])
    };
    let outline = edges
        .into_iter()
        .map(|edge| {
            let (name, geometry) = match edge {
                FaceEdge::Straight(name, [start, end]) => (
                    name,
                    SegmentGeometry::Line {
                        start: place(start)?,
                        end: place(end)?,
                    },
                ),
                FaceEdge::Curved(name, poles, knots, mults) => (
                    name,
                    SegmentGeometry::BSpline {
                        degree: 3,
                        poles: poles.into_iter().map(place).collect::<Option<_>>()?,
                        weights: Vec::new(),
                        knots: knots.to_vec(),
                        multiplicities: mults.to_vec(),
                        periodic: false,
                    },
                ),
            };
            Some(NamedSegment {
                name: name.to_owned(),
                geometry,
            })
        })
        .collect::<Option<_>>()?;
    Some(Cap {
        role,
        origin,
        x_axis,
        y_axis,
        outline,
    })
}

/// `origin + p[0] x + p[1] y`.
pub(crate) fn in_plane(origin: Vec3, [x, y]: [Vec3; 2], p: [f64; 2]) -> Vec3 {
    add_scaled(add_scaled(origin, x, p[0]), y, p[1])
}

/// The point halfway between two.
pub(crate) fn midway(a: Vec3, b: Vec3) -> Vec3 {
    add_scaled(scale(a, 0.5), b, 0.5)
}
