// SPDX-License-Identifier: MIT
//! Wings, tails and fins as stations along their span, and the strips they
//! are divided into.
//!
//! **Axes.** x aft, y to the right, z up; metres and radians. The chords
//! lie along x: a station's twist turns only the flow at its strips, as is
//! usual for a flat lattice, so the vortices never leave their surface.
//!
//! **Spacing.** Along each unbroken part of a surface the strips' edges lie
//! at `(1 − cos θ)/2` of its length with θ in equal steps, and each strip's
//! control point at its middle θ, not in its middle. With this pair the
//! drag of an elliptic wing comes out exactly; with control points in the
//! middle it is 3 to 12 % too low. Where the planform or a control surface
//! breaks, the steps of θ change so that an edge falls on the break. Where
//! another surface stands on it, a new part begins ([`crate::junction`]).

use std::f64::consts::PI;

use mitcad_vec3::{Vec3, add_scaled, combine, cross, distance, norm, scale, sub};
use serde::{Deserialize, Serialize};

use crate::error::AeroError;

/// What a surface is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Wing,
    Tailplane,
    Fin,
}

/// A place along a surface's span.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// The leading edge.
    pub leading: Vec3,
    pub chord: f64,
    /// Nose up positive (on a fin: nose to its first side, `x × span`).
    pub twist: f64,
    /// The index of its section.
    pub section: usize,
}

impl Station {
    /// The station a share `t` of the way to `other` on a surface whose
    /// edges run straight between them: the trailing edge's drop below the
    /// leading one, `chord · sin(twist)`, changes evenly, and the twist by it
    /// (on a tapered wing it is not halfway in the middle). The section is
    /// this one's.
    pub fn toward(&self, other: &Station, t: f64) -> Station {
        let mix = |a: f64, b: f64| a + t * (b - a);
        let chord = mix(self.chord, other.chord);
        let drop = mix(
            self.chord * self.twist.sin(),
            other.chord * other.twist.sin(),
        );
        Station {
            leading: combine(self.leading, 1.0 - t, other.leading, t),
            chord,
            twist: (drop / chord).clamp(-1.0, 1.0).asin(),
            section: self.section,
        }
    }
}

/// A wing, tailplane or fin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub name: String,
    pub role: Role,
    /// From the root to the tip, or from the left tip to the right one.
    pub stations: Vec<Station>,
    /// Whether the other half is the mirror image over y = 0: then the
    /// stations are the right half's. Halves that begin on y = 0 are one
    /// wing, others (two fins) stand apart.
    pub mirrored: bool,
}

/// What a control surface does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlKind {
    Elevator,
    /// Turned opposite ways on the two halves.
    Aileron,
    Rudder,
    /// Turned the same way on both halves; neither the balance nor a
    /// pilot's stick moves it.
    Flap,
}

/// A part of a surface that turns about a hinge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlSurface {
    pub name: String,
    pub kind: ControlKind,
    /// The index of its surface.
    pub surface: usize,
    /// Its ends, as shares of the way from the first station to the last.
    pub from: f64,
    pub to: f64,
    /// The hinge's place along the chord (0 at the leading edge); 0 when
    /// the whole section turns.
    pub hinge: f64,
}

/// A strip of a surface, across its span.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    pub surface: usize,
    /// The ends of its quarter-chord line; a positive circulation runs from
    /// the first to the second and lifts along `up`.
    pub ends: [Vec3; 2],
    /// The chords at the ends.
    pub end_chords: [f64; 2],
    /// Where along the strip its control points lie (0 to 1).
    pub control_place: f64,
    /// The chord at the control points.
    pub chord: f64,
    /// Its length along the span, seen along x.
    pub width: f64,
    /// Out of its upper side, across x and the span.
    pub up: Vec3,
    pub twist: f64,
    /// The angle its quarter-chord line is swept by.
    pub sweep: f64,
    /// The sections beside it, and the share of the second.
    pub sections: [usize; 2],
    pub blend: f64,
    /// The share of the way from the surface's first station to its last.
    pub place: f64,
    /// Whether it belongs to the mirror image.
    pub mirrored: bool,
    /// The control surface that takes it, and 1 or −1: the way its trailing
    /// edge goes (down for 1) when the control is turned positive.
    pub control: Option<(usize, f64)>,
}

impl Strip {
    /// The middle of its quarter-chord line.
    pub fn middle(&self) -> Vec3 {
        combine(self.ends[0], 0.5, self.ends[1], 0.5)
    }

    /// The `k`th end of its quarter-chord line before its twist lowered it:
    /// there it meets the strip beside it, whatever the twist of each.
    pub fn untwisted_end(&self, k: usize) -> Vec3 {
        let drop = 0.25 * self.end_chords[k] * self.twist.sin();
        add_scaled(self.ends[k], self.up, drop)
    }

    /// The unit vector along the span, from the first end to the second,
    /// seen along x.
    pub fn along(&self) -> Vec3 {
        // up × x turns back to the span.
        cross(self.up, [1.0, 0.0, 0.0])
    }
}

/// How finely a surface is divided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Division {
    /// Strips along the whole span (both halves of a mirrored surface).
    pub strips: usize,
    /// Panels along the chord.
    pub panels: usize,
}

impl Division {
    /// The usual one for a surface's role.
    pub fn of(role: Role) -> Self {
        match role {
            Role::Wing => Division {
                strips: 40,
                panels: 8,
            },
            Role::Tailplane => Division {
                strips: 16,
                panels: 6,
            },
            Role::Fin => Division {
                strips: 10,
                panels: 6,
            },
        }
    }
}

/// A node of an unbroken part: a station with its length along the span.
#[derive(Clone, Copy)]
struct Node {
    station: Station,
    /// The share of the way from the surface's first station to its last.
    place: f64,
    mirrored: bool,
    /// The length from the part's start.
    way: f64,
}

/// The most a section is stretched for its sweep: 45°. Farther swept, as the
/// last stations of a rounded tip are, no section across the line stands for
/// the flow.
const MOST_STRETCHED: f64 = std::f64::consts::SQRT_2;

/// The length between two stations, seen along x.
fn spanwise(a: Vec3, b: Vec3) -> f64 {
    (b[1] - a[1]).hypot(b[2] - a[2])
}

fn mirror(p: Vec3) -> Vec3 {
    [p[0], -p[1], p[2]]
}

impl Surface {
    /// The length along the stations, seen along x.
    pub fn length(&self) -> f64 {
        self.stations
            .windows(2)
            .map(|w| spanwise(w[0].leading, w[1].leading))
            .sum()
    }

    /// By how much the section cut along the flight is thicker and more bent,
    /// by its chord, for the air across the swept quarter-chord line, at each
    /// station: that air meets a chord shorter by the cosine of the sweep
    /// and the same heights. Where the sweep changes, the mean of both sides.
    pub fn stretches(&self) -> Vec<f64> {
        let quarter = |s: &Station| s.leading[0] + 0.25 * s.chord;
        let parts: Vec<f64> = self
            .stations
            .windows(2)
            .map(|w| {
                let way = spanwise(w[0].leading, w[1].leading);
                let aft = quarter(&w[1]) - quarter(&w[0]);
                if way > 0.0 {
                    (aft / way).hypot(1.0).min(MOST_STRETCHED)
                } else {
                    1.0
                }
            })
            .collect();
        if parts.is_empty() {
            return vec![1.0; self.stations.len()];
        }
        (0..self.stations.len())
            .map(|i| {
                let beside = &parts[i.saturating_sub(1)..(i + 1).min(parts.len())];
                beside.iter().sum::<f64>() / beside.len() as f64
            })
            .collect()
    }

    /// How far the quarter-chord line goes aft or forward along a half, by
    /// the half's length: the tangent of the sweep of the whole.
    pub fn swept(&self) -> f64 {
        let (low, high) = self
            .stations
            .iter()
            .map(|s| s.leading[0] + 0.25 * s.chord)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                (low.min(x), high.max(x))
            });
        let half = if self.mirrored { 1.0 } else { 0.5 } * self.length();
        if half > 0.0 {
            (high - low).max(0.0) / half
        } else {
            0.0
        }
    }

    /// Whether both halves meet in the middle.
    pub(crate) fn is_joined(&self) -> bool {
        self.mirrored
            && self
                .stations
                .first()
                .is_some_and(|s| s.leading[1].abs() < 1e-6 * self.length().max(1e-9))
    }

    /// The span across y (for a fin across z).
    pub fn span(&self) -> f64 {
        let axis = if self.role == Role::Fin { 2 } else { 1 };
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for station in &self.stations {
            let v = station.leading[axis];
            low = low.min(v);
            high = high.max(v);
            if self.mirrored && axis == 1 {
                low = low.min(-v);
                high = high.max(-v);
            }
        }
        (high - low).max(0.0)
    }

    /// The area of the whole surface along its span.
    pub fn area(&self) -> f64 {
        let half: f64 = self
            .stations
            .windows(2)
            .map(|w| spanwise(w[0].leading, w[1].leading) * 0.5 * (w[0].chord + w[1].chord))
            .sum();
        if self.mirrored { 2.0 * half } else { half }
    }

    /// The mean aerodynamic chord: `∫ c² dy / ∫ c dy`.
    pub fn mean_chord(&self) -> f64 {
        let (mut top, mut bottom) = (0.0, 0.0);
        for w in self.stations.windows(2) {
            let (a, b) = (w[0].chord, w[1].chord);
            let width = spanwise(w[0].leading, w[1].leading);
            top += width * (a * a + a * b + b * b) / 3.0;
            bottom += width * 0.5 * (a + b);
        }
        if bottom > 0.0 { top / bottom } else { 0.0 }
    }

    /// The x of the leading edge of the mean aerodynamic chord.
    pub fn mean_chord_leading(&self) -> f64 {
        let (mut top, mut bottom) = (0.0, 0.0);
        for w in self.stations.windows(2) {
            let (a, b) = (w[0].chord, w[1].chord);
            let (xa, xb) = (w[0].leading[0], w[1].leading[0]);
            let width = spanwise(w[0].leading, w[1].leading);
            top += width * (2.0 * a * xa + a * xb + b * xa + 2.0 * b * xb) / 6.0;
            bottom += width * 0.5 * (a + b);
        }
        if bottom > 0.0 { top / bottom } else { 0.0 }
    }

    fn check(&self) -> Result<(), AeroError> {
        let refuse = |why: &str| Err(AeroError::Input(format!("{}: {why}", self.name)));
        if self.stations.len() < 2 {
            return refuse("it needs a section at each end");
        }
        for station in &self.stations {
            let finite = station.leading.iter().all(|v| v.is_finite())
                && station.chord.is_finite()
                && station.twist.is_finite();
            if !finite || station.chord <= 0.0 {
                return refuse("a section has no place or no chord");
            }
            if station.twist.abs() > 0.8 {
                return refuse("it is twisted by more than 45°");
            }
        }
        let shortest = self
            .stations
            .windows(2)
            .map(|w| spanwise(w[0].leading, w[1].leading))
            .fold(f64::INFINITY, f64::min);
        if shortest <= 1e-6 * self.length() || !shortest.is_finite() {
            return refuse("two sections lie at the same place along the span");
        }
        Ok(())
    }

    /// The unbroken parts the surface is made of.
    fn parts(&self, breaks: &[f64]) -> Vec<Vec<Node>> {
        let length = self.length();
        let mut half = Vec::with_capacity(self.stations.len() + breaks.len());
        let mut way = 0.0;
        for (i, station) in self.stations.iter().enumerate() {
            if i > 0 {
                let before = self.stations[i - 1];
                let step = spanwise(before.leading, station.leading);
                let mut inside: Vec<f64> = breaks
                    .iter()
                    .map(|b| (b * length - way) / step)
                    .filter(|t| *t > 1e-3 && *t < 1.0 - 1e-3)
                    .collect();
                inside.sort_by(f64::total_cmp);
                inside.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
                for t in inside {
                    half.push(Node {
                        // Which sections lie beside is found from the place.
                        station: before.toward(station, t),
                        place: (way + t * step) / length,
                        mirrored: false,
                        way: way + t * step,
                    });
                }
                way += step;
            }
            half.push(Node {
                station: *station,
                place: way / length,
                mirrored: false,
                way,
            });
        }
        if !self.mirrored {
            return vec![half];
        }
        // The mirror image from its tip to the root, so that the strips run
        // from left to right through both halves.
        let left: Vec<Node> = half
            .iter()
            .rev()
            .map(|n| Node {
                station: Station {
                    leading: mirror(n.station.leading),
                    ..n.station
                },
                mirrored: true,
                way: length - n.way,
                ..*n
            })
            .collect();
        if self.is_joined() {
            let mut whole = left;
            whole.extend(half.into_iter().skip(1).map(|n| Node {
                way: n.way + length,
                ..n
            }));
            vec![whole]
        } else {
            vec![left, half]
        }
    }

    /// The sections beside a place, and the share of the second.
    fn sections_at(&self, place: f64) -> ([usize; 2], f64) {
        let at = place * self.length();
        let mut way = 0.0;
        for w in self.stations.windows(2) {
            let step = spanwise(w[0].leading, w[1].leading);
            if at <= way + step {
                let share = ((at - way) / step).clamp(0.0, 1.0);
                return ([w[0].section, w[1].section], share);
            }
            way += step;
        }
        let last = self.stations.last().map_or(0, |s| s.section);
        ([last, last], 0.0)
    }

    /// The strips of the surface, `index` its number.
    pub fn strips(
        &self,
        index: usize,
        strips: usize,
        controls: &[ControlSurface],
    ) -> Result<Vec<Strip>, AeroError> {
        self.strips_from(index, strips, controls, &[])
    }

    /// The strips, beginning anew at each of `places` (shares of the way
    /// from the first station to the last, on both halves).
    pub(crate) fn strips_from(
        &self,
        index: usize,
        strips: usize,
        controls: &[ControlSurface],
        places: &[f64],
    ) -> Result<Vec<Strip>, AeroError> {
        self.check()?;
        let own: Vec<(usize, &ControlSurface)> = controls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.surface == index)
            .collect();
        for (_, control) in &own {
            let ordered = control.from >= 0.0 && control.to <= 1.0 && control.from < control.to;
            let hinged = control.hinge == 0.0 || (0.3..=0.98).contains(&control.hinge);
            if !ordered || !hinged {
                return Err(AeroError::Input(format!(
                    "{}: its ends must lie on {} and its hinge between 30 and 98 % of the chord",
                    control.name, self.name
                )));
            }
        }
        let breaks: Vec<f64> = own
            .iter()
            .flat_map(|(_, c)| [c.from, c.to])
            .chain(places.iter().copied())
            .collect();
        let whole = self.parts(&breaks);
        let parts: Vec<Vec<Node>> = whole.iter().flat_map(|p| split(p, places)).collect();
        // A part has its strips by its length.
        let least = if parts.len() > whole.len() { 4 } else { 2 };
        let length = |nodes: &[Node]| nodes.last().map_or(0.0, |n| n.way);
        let total: f64 = parts.iter().map(|p| length(p)).sum();
        let mut list = Vec::with_capacity(strips);
        for nodes in &parts {
            let first = list.len();
            let share = (strips as f64 * length(nodes) / total + 1e-9).floor() as usize;
            self.divide(index, nodes, share.max(least), &mut list);
            for strip in &mut list[first..] {
                strip.control = own
                    .iter()
                    .find(|(_, c)| strip.place > c.from && strip.place < c.to)
                    .map(|(k, c)| {
                        let sign = match c.kind {
                            // Positive ailerons roll to the right: the left
                            // one goes down.
                            ControlKind::Aileron if !strip.mirrored => -1.0,
                            _ => 1.0,
                        };
                        (*k, sign)
                    });
            }
        }
        Ok(list)
    }

    fn divide(&self, index: usize, nodes: &[Node], strips: usize, list: &mut Vec<Strip>) {
        let whole = nodes.last().map_or(0.0, |n| n.way);
        let angle = |way: f64| (1.0 - 2.0 * (way / whole).clamp(0.0, 1.0)).acos();
        let way = |angle: f64| 0.5 * whole * (1.0 - angle.cos());
        for w in nodes.windows(2) {
            let (from, to) = (angle(w[0].way), angle(w[1].way));
            let count = ((to - from) / PI * strips as f64).round().max(1.0) as usize;
            let step = (to - from) / count as f64;
            let at = |theta: f64| {
                let t = ((way(theta) - w[0].way) / (w[1].way - w[0].way)).clamp(0.0, 1.0);
                let (a, b) = (&w[0].station, &w[1].station);
                let Station {
                    leading,
                    chord,
                    twist,
                    ..
                } = a.toward(b, t);
                // The chord turns about the leading edge; the flat lattice
                // lies at the height of the turned quarter chord.
                let quarter = [leading[0] + 0.25 * chord, leading[1], leading[2]];
                let place = w[0].place + t * (w[1].place - w[0].place);
                (quarter, chord, twist, place)
            };
            for k in 0..count {
                let (t0, t1) = (from + step * k as f64, from + step * (k + 1) as f64);
                let middle = 0.5 * (t0 + t1);
                let (a, chord_a, ..) = at(t0);
                let (b, chord_b, ..) = at(t1);
                let (control, chord, twist, place) = at(middle);
                let width = spanwise(a, b);
                let along = scale([0.0, b[1] - a[1], b[2] - a[2]], 1.0 / width);
                let up = cross([1.0, 0.0, 0.0], along);
                // A turned chord drops its quarter point.
                let drop = |p: Vec3, c: f64| add_scaled(p, up, -0.25 * c * twist.sin());
                let (sections, blend) = self.sections_at(place);
                list.push(Strip {
                    surface: index,
                    ends: [drop(a, chord_a), drop(b, chord_b)],
                    end_chords: [chord_a, chord_b],
                    control_place: spanwise(a, control) / width,
                    chord,
                    width,
                    up,
                    twist,
                    sweep: ((b[0] - a[0]) / width).atan(),
                    sections,
                    blend,
                    place,
                    mirrored: w[1].mirrored,
                    control: None,
                });
            }
        }
    }
}

/// A part in the pieces between `places`, each counting its way from its
/// own start.
fn split(part: &[Node], places: &[f64]) -> Vec<Vec<Node>> {
    let last = part.len() - 1;
    let mut cuts: Vec<usize> = Vec::new();
    for place in places {
        for mirrored in [true, false] {
            // The middle of two joined halves belongs to both.
            let beside = (0..part.len())
                .filter(|&i| part[i].mirrored == mirrored || part[i].place == 0.0)
                .min_by(|&i, &j| {
                    let off = |k: usize| (part[k].place - place).abs();
                    off(i).total_cmp(&off(j))
                });
            cuts.extend(beside.filter(|&i| i > 0 && i < last));
        }
    }
    cuts.extend([0, last]);
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| {
            let start = part[w[0]].way;
            part[w[0]..=w[1]]
                .iter()
                .map(|n| Node {
                    way: n.way - start,
                    ..*n
                })
                .collect()
        })
        .collect()
}

/// A line's length and direction are finite and not zero.
pub(crate) fn is_line(a: Vec3, b: Vec3) -> bool {
    let d = sub(b, a);
    d.iter().all(|v| v.is_finite()) && norm(d) > 0.0 && distance(a, b).is_finite()
}
