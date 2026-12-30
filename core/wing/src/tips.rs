// SPDX-License-Identifier: MIT
//! The wingtips (`docs/wings.md`, "Wingtips"): what the wing ends in after
//! its last station. `S(u)` is that station's section, the upper curve `U`
//! and the lower one `L` with the same parameter, `D(u)` how the last
//! panel's faces go on there for each millimeter along z, and `e` the
//! extension.
//!
//! - **Rounded.** For every `u` the half ellipse from `U` to `L` round their
//!   middle `M`, half their distance `H` high and `r = e |H| / max |H|` deep:
//!   `M + cos φ H + r sin φ (½(1 + cos φ) D_U + ½(1 − cos φ) D_L)`, with φ from
//!   0 to π. It leaves both surfaces along their own lines. At the height it
//!   has reached, each of its points is between those of the panel gone on
//!   straight, so it does not cross itself where the panel would not.
//! - **Elliptical.** With `Q` the point of the chord across from the end
//!   point, `d` the way from it to there for each millimeter along z:
//!   `Q + cos t (S − Q) + e sin t ((1 − cos t) d + cos t D)`, with t from 0 to
//!   π/2. Every plane parallel to the root cuts it in the section of the
//!   panel gone on straight, shrunk by `cos t`.
//! - **Pointed.** Straight from `S` to the end point.
//! - **Beveled.** The panel gone on straight to a plane.
//! - **Raked** is in `rake.rs`, **guided** in `guided.rs`, a **winglet** in
//!   `winglet.rs`.
//!
//! **Alignment.** The end point, or that point of a raked tip's end, is put on
//! the line of a point of the chord, gone on past the last station as seen from
//! above; how high it is stays as it is without one.
//!
//! The kernel's patches are not rational, so the sines and cosines are cubic
//! splines with their exact values and derivatives at both ends, on as many
//! knots as keep every point of the face within [`FIT_TOLERANCE`] of the
//! station's chord from the shape above. The shapes are linear in the
//! section's curves and lines, so nothing else is fitted but the depth `r` of
//! the rounded tip and the end of the beveled one, on the section's own knots
//! or those halved.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_sketch::airfoil::{AirfoilSection, FIT_TOLERANCE, UnitSection};
use mitcad_sketch::geometry::{Nurbs, P2, dist};
use mitcad_vec3::{Vec3, add, add_scaled, combine, distance, dot, norm, scale, sub};

use crate::measure::area;
use crate::rake;
use crate::shell::{Cap, FaceEdge, Patch, Role, Shell, in_plane, midway, plane_face};
use crate::spec::{QUARTER, Side, TipSpec};
use crate::spline::{Curve, Jet, clamped, eval, fitted, flat, greatest, refined};
use crate::wing::{MIN_SPAN, Row, Skin, StationPlace, Wing};
use crate::winglet::Winglet;
use crate::{guided, winglet};

/// How far from its plane a face may be to be made a plane one, as a share
/// of the chord: far below what the kernel tells apart.
pub(crate) const PLANE: f64 = 1e-9;

pub(crate) const ROLES: [Role; 3] = [Role::TipUpper, Role::TipLower, Role::TipTrailingEdge];

/// Where an aligned wingtip's end is, in the wing's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct TipAlignment {
    /// The point of the chord, 0 the leading edge.
    pub ratio: f64,
    /// Its line from the last panel's inner end to the last station and on,
    /// straight, to as far as the tip reaches: its last point is that before
    /// the tip's own offset, height and sweep. The line goes on along its own
    /// direction, up or down too, but only seen from above does it lead to
    /// the end point.
    pub line: Vec<[f64; 3]>,
    /// The tip's end point, or that point of a raked tip's end.
    pub end_point: [f64; 3],
}

/// A wingtip's faces, open where it stands on the last station.
#[derive(Debug, Clone)]
pub(crate) struct Tip {
    /// How far it reaches along z.
    pub extension: f64,
    patches: Vec<Patch>,
    caps: Vec<Cap>,
    volume: f64,
    tolerance: f64,
    aligned: Option<TipAlignment>,
    /// A winglet's stations and lengths.
    pub(crate) winglet: Option<Winglet>,
}

impl Wing {
    /// The winglet's stations and lengths; None on a wing without one.
    pub fn winglet(&self) -> Option<&Winglet> {
        self.tip().and_then(|tip| tip.winglet.as_ref())
    }

    /// The line that the wingtip's end is aligned to; None without an
    /// alignment.
    pub fn tip_alignment(&self) -> Option<TipAlignment> {
        self.tip().and_then(|tip| tip.aligned.clone())
    }
}

impl Tip {
    /// How long it is along the wing.
    pub(crate) fn developed(&self) -> f64 {
        self.winglet
            .as_ref()
            .map_or(self.extension, |winglet| winglet.developed_length)
    }

    pub(crate) fn shell(&self) -> Shell {
        Shell {
            patches: self.patches.clone(),
            caps: self.caps.clone(),
            volume: self.volume,
            volume_tolerance: self.tolerance,
        }
    }

    /// The tip of its faces. A plane end comes with its section.
    pub(crate) fn new(
        end: &End<'_>,
        extension: f64,
        patches: Vec<Patch>,
        cap: Option<(Cap, &AirfoilSection)>,
    ) -> Self {
        // Seen from a point of the station's plane, which so adds nothing.
        let about = end.chord_point(QUARTER);
        let (mut volume, mut surface) = (0.0, 0.0);
        for patch in &patches {
            let (inside, size) = patch.sweep(about);
            volume += inside;
            surface += size;
        }
        let caps = cap.map(|(cap, section)| {
            volume += cap.sweep(about, area(section));
            cap
        });
        Self {
            extension,
            patches,
            caps: caps.into_iter().collect(),
            volume,
            tolerance: Shell::tolerance_of(volume, surface, end.tolerance),
            aligned: None,
            winglet: None,
        }
    }

    /// Puts a plane face in the place of the patch of its role, where there
    /// is one.
    pub(crate) fn with_plane(mut self, face: Option<Cap>) -> Self {
        if let Some(face) = face {
            self.patches.retain(|patch| patch.role != face.role);
            self.caps.push(face);
        }
        self
    }
}

/// The last station, where the tip starts.
pub(crate) struct End<'a> {
    pub wing: &'a Wing,
    pub place: &'a StationPlace,
    pub row: Row,
    /// How its poles go on along z.
    pub lines: Row,
    /// The full knot vector of the section's curves.
    pub knots: Vec<f64>,
    /// How far a face may be from its shape, mm.
    pub tolerance: f64,
}

impl<'a> End<'a> {
    fn new(wing: &'a Wing) -> Result<Self, String> {
        let place = wing.last_station();
        Ok(Self {
            wing,
            place,
            row: wing.station_row(wing.panels().len())?,
            lines: wing.outward()?,
            knots: flat(wing.knots(), &clamped(wing.knots().len(), 3)),
            tolerance: FIT_TOLERANCE * place.chord,
        })
    }

    /// The point of the chord at `ratio`.
    pub fn chord_point(&self, ratio: f64) -> Vec3 {
        let [x, y] = self.place.placement().point([ratio, 0.0]);
        [x, y, self.place.z]
    }

    fn curve(&self, side: Side, u: f64) -> Jet<3> {
        eval(self.row.side(side), &self.knots, u)
    }

    fn line(&self, side: Side, u: f64) -> Jet<3> {
        eval(self.lines.side(side), &self.knots, u)
    }

    /// The section's poles on `stations`: its own, or the same curves on
    /// more.
    fn row_on(&self, stations: &[f64]) -> Row {
        if stations.len() == self.wing.knots().len() {
            return self.row.clone();
        }
        let side = |side: Side| Curve::through(stations.to_vec(), &|u| self.curve(side, u)).poles;
        Row {
            upper: side(Side::Upper),
            lower: side(Side::Lower),
        }
    }

    /// The length of the longest of the lines.
    fn steepest(&self) -> f64 {
        [&self.lines.upper, &self.lines.lower]
            .into_iter()
            .flatten()
            .map(|d| norm(*d))
            .fold(0.0, f64::max)
    }

    /// The last panel gone on straight for `extension` is a section
    /// everywhere: its chord does not turn round and its surfaces do not
    /// cross.
    fn check_lines(&self, extension: f64) -> Result<(), String> {
        const PLACES: usize = 8;
        let refused = || {
            "the surfaces of the last panel, gone on through the wingtip, run into each other: use \
             a shorter extension, or less taper or twist in the last panel"
                .to_owned()
        };
        let (chord, slope) = self.wing.outward_chord();
        if dot(chord, add_scaled(chord, slope, extension)) <= 0.0 {
            return Err(refused());
        }
        for i in 1..=PLACES {
            let by = extension * i as f64 / PLACES as f64;
            let on = self.row.with(&self.lines, |p, d| add_scaled(p, d, by));
            let side = |poles: &[Vec3]| self.plane_curve(poles.iter().map(|p| [p[0], p[1]]));
            UnitSection {
                upper: side(&on.upper),
                lower: side(&on.lower),
                deviation: 0.0,
            }
            .check_crossing()
            .map_err(|_| refused())?;
        }
        Ok(())
    }

    fn plane_curve(&self, control: impl Iterator<Item = P2>) -> Nurbs {
        Nurbs {
            degree: 3,
            control: control.collect(),
            weights: Vec::new(),
            knots: self.knots.clone(),
        }
    }
}

/// A plane section of the tip from its two curves on `stations`, in the
/// plane's coordinates.
pub(crate) fn plane_section(stations: &[f64], upper: Vec<P2>, lower: Vec<P2>) -> AirfoilSection {
    let knots = flat(stations, &clamped(stations.len(), 3));
    let ends = [lower[lower.len() - 1], upper[upper.len() - 1]];
    let leading_edge = upper[0];
    let chord_end = [0, 1].map(|k| 0.5 * (ends[0][k] + ends[1][k]));
    let quarter = [0, 1].map(|k| leading_edge[k] + QUARTER * (chord_end[k] - leading_edge[k]));
    let curve = |control: Vec<P2>| Nurbs {
        degree: 3,
        control,
        weights: Vec::new(),
        knots: knots.clone(),
    };
    AirfoilSection {
        upper: curve(upper),
        lower: curve(lower),
        trailing_edge: (ends[0] != ends[1]).then_some(ends),
        leading_edge,
        chord_end,
        pivot: quarter,
        quarter_chord: quarter,
        deviation: 0.0,
    }
}

/// The wing's tip; None for a flat one, which is the last section.
pub(crate) fn build(wing: &Wing, spec: &TipSpec) -> Result<Option<Tip>, String> {
    let end = End::new(wing)?;
    // What an alignment is to, and the point that then lies there.
    let mut aligned = None;
    let mut tip = match spec {
        TipSpec::Flat => return Ok(None),
        TipSpec::Guided(guided) => return guided::guided(&end, guided).map(Some),
        TipSpec::Winglet(winglet) => return winglet::winglet(&end, winglet).map(Some),
        &TipSpec::Beveled {
            extension,
            rotation,
        } => beveled(&end, extension, rotation)?,
        &TipSpec::Rounded { extension } => rounded(&end, extension)?,
        &TipSpec::Elliptical {
            extension,
            termination_ratio,
            alignment,
            offset,
            height,
        } => {
            let to = apex(
                &end,
                extension,
                (termination_ratio, alignment),
                [offset, height],
            )?;
            aligned = alignment.map(|ratio| (ratio, add_scaled(to.0, to.1, extension)));
            elliptical(&end, extension, to)?
        }
        &TipSpec::Pointed {
            extension,
            termination_ratio,
            alignment,
            offset,
            height,
        } => {
            let (from, slope) = apex(
                &end,
                extension,
                (termination_ratio, alignment),
                [offset, height],
            )?;
            let point = add_scaled(from, slope, extension);
            aligned = alignment.map(|ratio| (ratio, point));
            let last = end.row.with(&end.row, |_, _| point);
            let skin = Skin::ruled(0.0, 1.0, [end.row.clone(), last]);
            Tip::new(&end, extension, skin.patches(wing.knots(), ROLES), None)
        }
        &TipSpec::Raked {
            extension,
            sweep,
            alignment,
            chord_ratio,
            height,
            rotation,
            leading_edge_radius,
            trailing_edge_radius,
        } => {
            let rake = rake::Rake {
                extension,
                sweep,
                alignment,
                chord_ratio,
                height,
                rotation,
                radii: [leading_edge_radius, trailing_edge_radius],
            };
            let tip = rake::raked(&end, &rake)?;
            if let Some(ratio) = alignment {
                aligned = Some((ratio, rake::end_point(&end, &rake, ratio)?));
            }
            tip
        }
    };
    tip.aligned = aligned.map(|(ratio, end_point)| {
        let mut places = wing.line_places();
        places.push(wing.half_span() + tip.extension);
        TipAlignment {
            ratio,
            line: places.iter().map(|z| wing.chord_point(*z, ratio)).collect(),
            end_point,
        }
    });
    Ok(Some(tip))
}

/// The point of the chord that a tip is aligned to is one.
pub(crate) fn check_alignment(ratio: f64) -> Result<(), String> {
    if (0.0..=1.0).contains(&ratio) {
        Ok(())
    } else {
        Err(
            "the point the wingtip is aligned to must lie on the chord, from 0 % at the leading \
             edge to 100 % at the trailing edge"
                .to_owned(),
        )
    }
}

pub(crate) fn check_extension(extension: f64) -> Result<(), String> {
    if extension.is_finite() && extension >= MIN_SPAN {
        Ok(())
    } else {
        Err("the wingtip's extension is zero or too short to model".to_owned())
    }
}

/// The end point as the point of the chord across from it and the way there
/// for each millimeter along z: at a share of the chord, or on the line of
/// the point the tip is aligned to.
fn apex(
    end: &End<'_>,
    extension: f64,
    (termination, alignment): (f64, Option<f64>),
    moved: P2,
) -> Result<(Vec3, Vec3), String> {
    check_extension(extension)?;
    let ratio = alignment.unwrap_or(termination);
    if alignment.is_some() {
        check_alignment(ratio)?;
    } else if !(0.0..=1.0).contains(&ratio) {
        return Err(
            "the wingtip's end point must lie on the chord, from 0 % at the leading edge to 100 % \
             at the trailing edge: use the offset for a point outside it"
                .to_owned(),
        );
    }
    if !moved.iter().all(|v| v.is_finite()) {
        return Err("the wingtip's offset and height must be finite numbers".to_owned());
    }
    let [mut aft, up] = moved.map(|v| v / extension);
    if alignment.is_some() {
        aft += end.wing.outward_point(ratio).1[0];
    }
    Ok((end.chord_point(ratio), [aft, up, 1.0]))
}

fn elliptical(end: &End<'_>, extension: f64, (from, way): (Vec3, Vec3)) -> Result<Tip, String> {
    end.check_lines(extension)?;
    let reach = [&end.row.upper, &end.row.lower]
        .into_iter()
        .flatten()
        .map(|p| distance(*p, from))
        .fold(0.0, f64::max);
    let (straight, steepest) = (norm(way), end.steepest());
    // cos t, sin t and their product.
    let mut arc = fitted(
        [0.0, FRAC_PI_2],
        end.tolerance,
        &|t| {
            let (sin, cos) = t.sin_cos();
            ([cos, sin, sin * cos], [-sin, cos, cos * cos - sin * sin])
        },
        &|[cos, sin, both]| {
            reach * cos.abs()
                + extension * (straight * (sin.abs() + both.abs()) + steepest * both.abs())
        },
    )?;
    // The end is one point, whatever pi's last bit is.
    let last = arc.poles.len() - 1;
    arc.poles[last] = [0.0, 1.0, 0.0];
    let rows = arc
        .poles
        .iter()
        .enumerate()
        .map(|(j, [cos, sin, both])| {
            if j == 0 {
                return end.row.clone();
            }
            let middle = add_scaled(from, way, extension * (sin - both));
            end.row.with(&end.lines, |p, d| {
                add_scaled(add_scaled(middle, sub(p, from), *cos), d, extension * both)
            })
        })
        .collect();
    let skin = Skin {
        degree: 3,
        mults: arc.mults(),
        knots: arc.stations,
        rows,
    };
    let patches = skin.patches(end.wing.knots(), ROLES);
    Ok(Tip::new(end, extension, patches, None))
}

/// Two vectors as one value, for curves on the same knots.
fn pair(a: Vec3, b: Vec3) -> [f64; 6] {
    [a[0], a[1], a[2], b[0], b[1], b[2]]
}

fn unpair(v: &[f64; 6]) -> (Vec3, Vec3) {
    ([v[0], v[1], v[2]], [v[3], v[4], v[5]])
}

/// The longer of the two vectors of a [`pair`].
fn longer(v: &[f64; 6]) -> f64 {
    let (a, b) = unpair(v);
    norm(a).max(norm(b))
}

fn rounded(end: &End<'_>, extension: Option<f64>) -> Result<Tip, String> {
    // Half the way from the lower surface to the upper one.
    let half = |u: f64| -> Jet<3> {
        let (a, da) = end.curve(Side::Upper, u);
        let (b, db) = end.curve(Side::Lower, u);
        (scale(sub(a, b), 0.5), scale(sub(da, db), 0.5))
    };
    let thickest = greatest(end.wing.knots(), &|u| norm(half(u).0));
    let extension = extension.unwrap_or(thickest);
    check_extension(extension)?;
    end.check_lines(extension)?;
    let share = extension / thickest;
    // The depth and its derivative; at an edge where the surfaces meet it
    // starts or ends evenly.
    let depth = |u: f64| {
        let (h, dh) = half(u);
        let length = norm(h);
        if length > PLANE * thickest {
            (share * length, share * dot(h, dh) / length)
        } else if u < 0.5 {
            (0.0, share * norm(dh))
        } else {
            (0.0, -share * norm(dh))
        }
    };
    let deep = |u: f64| -> Jet<6> {
        let (r, dr) = depth(u);
        let (a, da) = end.line(Side::Upper, u);
        let (b, db) = end.line(Side::Lower, u);
        (
            pair(scale(a, r), scale(b, r)),
            pair(combine(a, dr, da, r), combine(b, dr, db, r)),
        )
    };
    let lines = refined(
        end.wing.knots().to_vec(),
        0.5 * end.tolerance,
        &deep,
        &longer,
    )?;
    let row = end.row_on(&lines.stations);
    // cos φ, and sin φ shared between the two surfaces' lines.
    let farthest = extension * end.steepest();
    let arc = fitted(
        [0.0, PI],
        0.5 * end.tolerance,
        &|phi| {
            let (sin, cos) = phi.sin_cos();
            let twice = cos * cos - sin * sin;
            (
                [cos, 0.5 * sin * (1.0 + cos), 0.5 * sin * (1.0 - cos)],
                [-sin, 0.5 * (cos + twice), 0.5 * (cos - twice)],
            )
        },
        &|[cos, upper, lower]| thickest * cos.abs() + farthest * (upper.abs() + lower.abs()),
    )?;
    let last = arc.poles.len() - 1;
    let round = |i: usize, j: usize| -> Vec3 {
        let (a, b) = (row.upper[i], row.lower[i]);
        // The panel's own edges to the last bit.
        if j == 0 {
            return a;
        }
        if j == last {
            return b;
        }
        let [cos, upper, lower] = arc.poles[j];
        let (from_upper, from_lower) = unpair(&lines.poles[i]);
        // One point where the surfaces meet, whatever the cosine is.
        let across = add_scaled(midway(a, b), sub(a, b), 0.5 * cos);
        add(across, combine(from_upper, upper, from_lower, lower))
    };
    let count = row.upper.len();
    let rows: Vec<Vec<Vec3>> = (0..=last)
        .map(|j| (0..count).map(|i| round(i, j)).collect())
        .collect();
    let rows: Vec<&[Vec3]> = rows.iter().map(Vec::as_slice).collect();
    let outwards = || (3, arc.stations.clone(), arc.mults());
    let along = (3, lines.stations.clone(), clamped(lines.stations.len(), 3));
    let mut patches = vec![Patch::new(Role::TipSide, along, outwards(), &rows)];
    let mut face = None;
    if !row.is_sharp() {
        let [lower, upper] = row.trailing_edge();
        if share * 0.5 * distance(lower, upper) < end.wing.least_edge() {
            return Err(
                "the trailing edge is too thin for a rounded wingtip this short: use a longer \
                 extension, or a thicker or a sharp trailing edge"
                    .to_owned(),
            );
        }
        // Between the trailing edge and the last half ellipse.
        let across: Vec<[Vec3; 2]> = arc
            .poles
            .iter()
            .zip(&rows)
            .map(|([cos, ..], row)| {
                [
                    add_scaled(midway(upper, lower), sub(upper, lower), 0.5 * cos),
                    row[count - 1],
                ]
            })
            .collect();
        let columns: Vec<&[Vec3]> = across.iter().map(|ends| &ends[..]).collect();
        let straight = (1, vec![0.0, 1.0], clamped(2, 1));
        patches.push(Patch::new(
            Role::TipTrailingEdge,
            straight,
            outwards(),
            &columns,
        ));
        let (a, b) = (end.line(Side::Upper, 1.0).0, end.line(Side::Lower, 1.0).0);
        let edge = rows.iter().map(|row| row[count - 1]).collect();
        face = plane_face(
            Role::TipTrailingEdge,
            midway(lower, upper),
            (sub(upper, lower), midway(a, b)),
            vec![
                FaceEdge::Curved("side", edge, &arc.stations, &arc.mults()),
                FaceEdge::Straight("base", [lower, upper]),
            ],
            PLANE * end.place.chord,
        );
    }
    Ok(Tip::new(end, extension, patches, None).with_plane(face))
}

fn beveled(end: &End<'_>, extension: f64, rotation: f64) -> Result<Tip, String> {
    check_extension(extension)?;
    if !(rotation.is_finite() && rotation.abs() < FRAC_PI_2) {
        return Err(
            "the wingtip's beveled end must be turned less than 90 degrees either way".to_owned(),
        );
    }
    end.check_lines(extension)?;
    let slope = rotation.tan();
    let (sin, cos) = end.place.incidence.sin_cos();
    // Along the chord and square to it, in the section's plane.
    let (along, up) = ([cos, -sin, 0.0], [sin, cos, 0.0]);
    let middle = end.chord_point(QUARTER);
    // The plane is `rise` above the station at the quarter chord and climbs
    // by `slope` upwards: a line from `p` along `d` meets it after
    // `(rise + slope (p - middle) up) / (1 - slope d up)`.
    let rate = |side: Side, u: f64| 1.0 - slope * dot(end.line(side, u).0, up);
    let above = |side: Side, u: f64| slope * dot(sub(end.curve(side, u).0, middle), up);
    let most = |f: &dyn Fn(Side, f64) -> f64| {
        let side = |side: Side| greatest(end.wing.knots(), &|u| f(side, u));
        side(Side::Upper).max(side(Side::Lower))
    };
    if most(&|side, u| -rate(side, u)) >= 0.0 {
        return Err(
            "the wingtip's beveled end runs along the wing's surface and never meets it: use a \
             smaller angle"
                .to_owned(),
        );
    }
    let rise = -most(&|side, u| above(side, u) - extension * rate(side, u));
    let least = -most(&|side, u| -(rise + above(side, u)) / rate(side, u));
    if least < MIN_SPAN {
        return Err(
            "the wingtip's beveled end would cut into the last panel: use a longer extension or a \
             smaller angle"
                .to_owned(),
        );
    }
    let meet = |side: Side, u: f64| -> Jet<3> {
        let (p, dp) = end.curve(side, u);
        let (d, dd) = end.line(side, u);
        let rate = 1.0 - slope * dot(d, up);
        let by = (rise + slope * dot(sub(p, middle), up)) / rate;
        let change = slope * (dot(dp, up) + by * dot(dd, up)) / rate;
        (
            add_scaled(p, d, by),
            add_scaled(add_scaled(dp, dd, by), d, change),
        )
    };
    let edge = refined(
        end.wing.knots().to_vec(),
        end.tolerance,
        &|u| {
            let (a, da) = meet(Side::Upper, u);
            let (b, db) = meet(Side::Lower, u);
            (pair(a, b), pair(da, db))
        },
        &longer,
    )?;
    // The end's plane; the edge's poles are put on it.
    let origin = add_scaled(middle, [0.0, 0.0, 1.0], rise);
    let length = slope.hypot(1.0);
    let axes = [along, [up[0] / length, up[1] / length, slope / length]];
    let place = |p: Vec3| axes.map(|axis| dot(sub(p, origin), axis));
    let (upper, mut lower): (Vec<P2>, Vec<P2>) = edge
        .poles
        .iter()
        .map(|poles| {
            let (a, b) = unpair(poles);
            (place(a), place(b))
        })
        .unzip();
    let row = end.row_on(&edge.stations);
    let last = upper.len() - 1;
    lower[0] = upper[0];
    if row.is_sharp() {
        lower[last] = upper[last];
    }
    let section = plane_section(&edge.stations, upper, lower);
    check_end(end, &section)?;
    let lift = |curve: &Nurbs| -> Vec<Vec3> {
        curve
            .control
            .iter()
            .map(|p| in_plane(origin, axes, *p))
            .collect()
    };
    let far = Row {
        upper: lift(&section.upper),
        lower: lift(&section.lower),
    };
    let skin = Skin::ruled(0.0, 1.0, [row, far]);
    let patches = skin.patches(&edge.stations, ROLES);
    let cap = Cap::section(Role::Tip, origin, axes, &section);
    Ok(Tip::new(end, extension, patches, Some((cap, &section))))
}

/// The end's section is one: it does not cross itself, and its trailing edge
/// has two corners or none.
pub(crate) fn check_end(end: &End<'_>, section: &AirfoilSection) -> Result<(), String> {
    if section
        .trailing_edge
        .is_some_and(|[a, b]| dist(a, b) < end.wing.least_edge())
    {
        return Err(
            "the trailing edge is too thin at the wingtip's end: use a larger end, or a thicker or \
             a sharp trailing edge"
                .to_owned(),
        );
    }
    UnitSection {
        upper: section.upper.clone(),
        lower: section.lower.clone(),
        deviation: 0.0,
    }
    .check_crossing()
    .map_err(|_| "the wingtip's end crosses itself: use a smaller angle".to_owned())
}
