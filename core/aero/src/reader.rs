// SPDX-License-Identifier: MIT
//! Wings, tails, fins and the fuselage read off the bodies' triangulations:
//! which way the aircraft flies, chord, twist, sweep, dihedral and section
//! along each span, the control surfaces modelled as bodies of their own,
//! and the fuselage's cuts.
//!
//! The bodies come in the design's millimeters and axes; everything else is
//! in the aircraft's ([`Frame`]): metres, x aft, y right, z up, the plane
//! of symmetry y = 0.
//!
//! A span is cut across at places closer toward the tip and beside breaks
//! of the planform. Only the outer outline of a cut counts, so ribs, spars
//! and hollow skins vanish; the outlines of a wing and its aileron in one
//! cut are joined, the gap between them is the hinge.

use std::f64::consts::PI;

use mitcad_airfoil::Outline;
use mitcad_airfoil::cut::{cut, weld};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use crate::control::Control;
use crate::error::AeroError;
use crate::fuselage::{BodyCut, Fuselage};
use crate::surface::{Role, Station, Surface};

/// The cuts of a span before breaks are looked for.
const CUTS: usize = 14;
/// Halvings of an interval that is not straight.
const HALVINGS: usize = 4;
/// No more halving above this many cuts.
const MOST_CUTS: usize = 80;
/// Stations closer than this share of the span are the two sides of a
/// break.
const CLOSE: f64 = 0.02;
/// The first and the outermost cut, as shares of the span: an end face
/// across a leaning span would cut into the section, and a rounded tip has
/// none.
const FIRST: f64 = 0.01;
const LAST: f64 = 0.99;
/// How far a station may lie off the straight line between its neighbors
/// and still be left out: chord and place by the chord, twist in radians.
const STRAIGHT: (f64, f64) = (0.002, 0.05 * PI / 180.0);
/// The cuts of a fuselage.
const BODY_CUTS: usize = 40;
/// Loops narrower than this share of the widest are specks.
const SPECK: f64 = 0.04;

/// A closed triangulation in the design's millimeters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// The aircraft's axes in the design.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// A point of the plane of symmetry (mm); the aircraft's origin.
    pub origin: Vec3,
    /// Unit vectors.
    pub aft: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

impl Frame {
    /// The axes for a direction of flight and one up; what of `up` is along
    /// `forward` is taken off.
    pub fn new(origin: Vec3, forward: Vec3, up: Vec3) -> Result<Self, AeroError> {
        let found = v3::unit(forward).and_then(|forward| {
            let up = v3::unit(up)?;
            let up = v3::unit_above(v3::add_scaled(up, forward, -v3::dot(up, forward)), 1e-3)?;
            Some((forward, up))
        });
        let Some((forward, up)) = found else {
            return Err(AeroError::Input(
                "the aircraft needs a direction forward and another direction up".to_owned(),
            ));
        };
        Ok(Self {
            origin,
            aft: v3::scale(forward, -1.0),
            right: v3::cross(forward, up),
            up,
        })
    }

    /// A direction of the design in the aircraft's axes.
    pub fn direction(&self, v: Vec3) -> Vec3 {
        [self.aft, self.right, self.up].map(|axis| v3::dot(axis, v))
    }

    /// A point of the design (mm) in the aircraft's axes (m).
    pub fn point(&self, p: Vec3) -> Vec3 {
        v3::scale(self.direction(v3::sub(p, self.origin)), 1e-3)
    }

    /// A direction of the aircraft in the design's axes.
    pub fn design_direction(&self, v: Vec3) -> Vec3 {
        v3::add(
            v3::scale(self.aft, v[0]),
            v3::add(v3::scale(self.right, v[1]), v3::scale(self.up, v[2])),
        )
    }

    /// A point of the aircraft (m) in the design (mm).
    pub fn design_point(&self, p: Vec3) -> Vec3 {
        v3::add(self.origin, self.design_direction(v3::scale(p, 1e3)))
    }

    /// The mirror image of a point of the design (mm) across the plane of
    /// symmetry.
    pub fn mirrored(&self, p: Vec3) -> Vec3 {
        let beside = v3::dot(self.right, v3::sub(p, self.origin));
        v3::add_scaled(p, self.right, -2.0 * beside)
    }

    /// An inertia about the center of gravity (kg·mm² along the design's
    /// axes) in the aircraft's axes (kg·m²).
    pub fn inertia(&self, inertia: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
        let axes = [self.aft, self.right, self.up];
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                1e-6 * v3::dot(axes[i], inertia.map(|row| v3::dot(row, axes[j])))
            })
        })
    }
}

/// A surface's bodies.
pub struct SurfaceInput<'a> {
    pub name: &'a str,
    pub role: Role,
    pub solids: Vec<&'a Solid>,
    /// Only one half is modelled; the other is its mirror image.
    pub half: bool,
    /// Its control surfaces modelled as bodies of their own.
    pub controls: Vec<&'a Solid>,
}

/// A surface as read.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadSurface {
    /// Its stations name [`ReadSurface::outlines`] by their index.
    pub surface: Surface,
    pub outlines: Vec<Outline>,
    /// For each of its control bodies: its ends as shares of the span from
    /// the first station to the last, and its hinge's place along the chord.
    pub controls: Vec<[f64; 3]>,
    /// What the user should check, in words.
    pub notes: Vec<String>,
}

fn refused<T>(why: impl Into<String>) -> Result<T, AeroError> {
    Err(AeroError::Input(why.into()))
}

/// The least and the most of a set of points along a direction.
fn extent<'a>(solids: impl IntoIterator<Item = &'a Solid>, along: Vec3) -> Option<(f64, f64)> {
    solids
        .into_iter()
        .flat_map(|s| &s.points)
        .map(|p| v3::dot(*p, along))
        .fold(None, |found: Option<(f64, f64)>, v| {
            Some(found.map_or((v, v), |(low, high)| (low.min(v), high.max(v))))
        })
}

const AXES: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The directions forward and up, one of the design's axes each, from the
/// picked bodies: the span is the wing's longest side; the tail lies behind
/// the wing, else the wing's sharp edge does; the fin stands up, else the
/// wing's bent side does. In words when they cannot be told.
pub fn find_directions(surfaces: &[SurfaceInput]) -> Result<(Vec3, Vec3), AeroError> {
    let bodies = |role: Role| -> Vec<&Solid> {
        surfaces
            .iter()
            .filter(|s| s.role == role)
            .flat_map(|s| s.solids.iter().copied())
            .collect()
    };
    let wing = bodies(Role::Wing);
    let sizes = AXES.map(|axis| extent(wing.iter().copied(), axis).map_or(0.0, |(l, h)| h - l));
    let span = (0..3)
        .max_by(|&a, &b| sizes[a].total_cmp(&sizes[b]))
        .unwrap_or(1);
    if sizes[span] <= 0.0 {
        return refused("the aircraft has no wing");
    }
    let others = [(span + 1) % 3, (span + 2) % 3];
    let middle = |solids: &[&Solid], k: usize| {
        extent(solids.iter().copied(), AXES[k]).map(|(low, high)| 0.5 * (low + high))
    };
    // The chord lies along the wing's longer other side.
    let along = if sizes[others[0]] >= sizes[others[1]] {
        others[0]
    } else {
        others[1]
    };
    let across = others[0] + others[1] - along;
    let mut behind: Vec<&Solid> = bodies(Role::Tailplane);
    behind.extend(bodies(Role::Fin));
    let mut forward = [0.0; 3];
    let offset = middle(&behind, along)
        .zip(middle(&wing, along))
        .map_or(0.0, |(tail, wing)| wing - tail);
    // The section halfway to a tip, seen along the span.
    let section = || {
        let (low, high) = extent(wing.iter().copied(), AXES[span])?;
        let place = low + 0.7 * (high - low);
        let loops = outer_loops(&wing, &|p| p[span] - place, &|p| [p[along], p[across]]).ok()?;
        let joined = joined(&loops)?;
        Outline::from_loop(&joined, false).ok()
    };
    if offset.abs() > 0.5 * sizes[along] {
        forward[along] = offset.signum();
    } else {
        match section() {
            Some((_, place)) if place.certain => {
                forward[along] = (place.leading[0] - place.trailing[0]).signum();
            }
            _ => {
                return refused(
                    "which way the aircraft flies cannot be told from its bodies; give the direction forward",
                );
            }
        }
    }
    let mut up = [0.0; 3];
    let fin = bodies(Role::Fin);
    let rise = middle(&fin, across)
        .zip(middle(&bodies(Role::Tailplane), across).or_else(|| middle(&wing, across)))
        .map_or(0.0, |(fin, other)| fin - other);
    let fin_height = extent(fin.iter().copied(), AXES[across]).map_or(0.0, |(l, h)| h - l);
    up[across] = if fin_height > 0.0 && rise.abs() > 0.15 * fin_height {
        rise.signum()
    } else {
        // The bent side: `from_loop` counts it from the chord's left hand.
        let bent = section().map_or(0.0, |(outline, place)| {
            let along = (place.trailing[0] - place.leading[0]).signum();
            outline.camber() * along
        });
        if bent.abs() > 0.005 {
            bent.signum()
        } else {
            1.0
        }
    };
    Ok((forward, up))
}

/// The plane of symmetry's place along `right` (mm): the middle of the
/// wing; for half a wing the middle of the tail or the fin beside its root,
/// else the root's end.
pub fn symmetry_plane(surfaces: &[SurfaceInput], right: Vec3) -> f64 {
    let wings = || surfaces.iter().filter(|s| s.role == Role::Wing);
    let whole = extent(wings().flat_map(|s| s.solids.iter().copied()), right).unwrap_or((0.0, 0.0));
    if wings().all(|s| !s.half) {
        return 0.5 * (whole.0 + whole.1);
    }
    // The middle of what is modelled whole.
    let near = extent(
        surfaces
            .iter()
            .filter(|s| !s.half)
            .flat_map(|s| s.solids.iter().copied()),
        right,
    )
    .map(|(low, high)| 0.5 * (low + high));
    let middle = near.unwrap_or(0.0);
    let end = if (whole.0 - middle).abs() <= (whole.1 - middle).abs() {
        whole.0
    } else {
        whole.1
    };
    // A root face that leans does not end in the middle plane.
    match near {
        Some(near) if (end - near).abs() < 0.02 * (whole.1 - whole.0) => near,
        _ => end,
    }
}

fn inside(points: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    let mut inside = false;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
            inside = !inside;
        }
    }
    inside
}

fn range(points: &[[f64; 2]], k: usize) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
            (low.min(p[k]), high.max(p[k]))
        })
}

/// The outer loops of a cut through solids, laid into the plane by `flat`.
/// An open cut is an error.
fn outer_loops(
    solids: &[&Solid],
    value: &dyn Fn(Vec3) -> f64,
    flat: &dyn Fn(Vec3) -> [f64; 2],
) -> Result<Vec<Vec<[f64; 2]>>, ()> {
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    for solid in solids {
        let found = cut(&solid.points, &solid.triangles, value);
        if !found.open.is_empty() {
            return Err(());
        }
        loops.extend(
            found
                .closed
                .iter()
                .map(|l| l.iter().map(|&p| flat(p)).collect()),
        );
    }
    let width = |l: &Vec<[f64; 2]>| {
        let ((a, b), (c, d)) = (range(l, 0), range(l, 1));
        (b - a).max(d - c)
    };
    let widest = loops.iter().map(width).fold(0.0, f64::max);
    loops.retain(|l| l.len() >= 3 && width(l) > SPECK * widest);
    let inner: Vec<bool> = (0..loops.len())
        .map(|i| {
            loops
                .iter()
                .enumerate()
                .any(|(j, other)| i != j && inside(other, loops[i][0]))
        })
        .collect();
    let mut keep = inner.into_iter().map(|inner| !inner);
    loops.retain(|_| keep.next().unwrap_or(true));
    loops.sort_by(|a, b| range(a, 0).0.total_cmp(&range(b, 0).0));
    Ok(loops)
}

/// The loops of one section as one: a single one as it is, several behind
/// each other joined over the gaps. None when they lie above each other.
fn joined(loops: &[Vec<[f64; 2]>]) -> Option<Vec<[f64; 2]>> {
    if loops.len() <= 1 {
        return loops.first().cloned();
    }
    for pair in loops.windows(2) {
        let ((_, end), (start, tail)) = (range(&pair[0], 0), range(&pair[1], 0));
        let shorter = (tail - start).min(end - range(&pair[0], 0).0);
        // A nose that reaches into a cove overlaps a little.
        if end - start > 0.6 * shorter {
            return None;
        }
    }
    // The height of the lowest and the highest side at places from the
    // first loop's nose to the last one's end; over a gap from edge to edge.
    let from = range(&loops[0], 0).0;
    let to = loops.iter().map(|l| range(l, 0).1).fold(from, f64::max);
    const PLACES: usize = 240;
    let sides = |x: f64| {
        let mut found: Option<(f64, f64)> = None;
        for points in loops {
            for (i, a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                if (a[0] - x) * (b[0] - x) > 0.0 || a[0] == b[0] {
                    continue;
                }
                let y = a[1] + (x - a[0]) / (b[0] - a[0]) * (b[1] - a[1]);
                found = Some(found.map_or((y, y), |(low, high)| (low.min(y), high.max(y))));
            }
        }
        found
    };
    let (mut above, mut below) = (Vec::new(), Vec::new());
    for i in 0..=PLACES {
        let share = 0.5 * (1.0 - (PI * i as f64 / PLACES as f64).cos());
        let x = from + (to - from) * share.clamp(1e-6, 1.0 - 1e-6);
        // A place in a gap is bridged by its neighbors.
        if let Some((low, high)) = sides(x) {
            above.push([x, high]);
            below.push([x, low]);
        }
    }
    above.reverse();
    below.remove(0);
    above.extend(below);
    (above.len() >= 8).then_some(above)
}

/// A cut of a span as read, in the aircraft's axes.
#[derive(Clone, Debug)]
struct Reading {
    /// Along the span (m).
    place: f64,
    leading: [f64; 2],
    chord: f64,
    twist: f64,
    outline: Outline,
    certain: bool,
    /// The middles of the gaps between its loops, by the chord.
    gaps: Vec<f64>,
}

/// One surface being read: its solids in the aircraft's axes, the axis its
/// span is along and the one across.
struct Span<'a> {
    name: &'a str,
    solids: Vec<Solid>,
    /// 1 for a wing, 2 for a fin.
    axis: usize,
}

impl Span<'_> {
    /// Lays a point into the section's plane: x and the way to the upper
    /// side, which for a fin is the left one.
    fn flat(&self, p: Vec3) -> [f64; 2] {
        if self.axis == 1 {
            [p[0], p[2]]
        } else {
            [p[0], -p[1]]
        }
    }

    /// The cut at a place; `lean` is the angle the span leans away from its
    /// axis there, by which the cut is stretched.
    fn read(&self, place: f64, lean: f64) -> Result<Reading, AeroError> {
        let at = || format!("{:.0} mm from the middle", 1000.0 * place.abs());
        let solids: Vec<&Solid> = self.solids.iter().collect();
        let Ok(loops) = outer_loops(&solids, &|p| p[self.axis] - place, &|p| self.flat(p)) else {
            return refused(format!("{}: its bodies are not closed {}", self.name, at()));
        };
        if loops.is_empty() {
            return refused(format!("{}: there is nothing {}", self.name, at()));
        }
        let Some(points) = joined(&loops) else {
            return refused(format!(
                "{}: it has pieces above each other {}",
                self.name,
                at()
            ));
        };
        let cos = lean.cos();
        let points: Vec<[f64; 2]> = points.iter().map(|p| [p[0], p[1] * cos]).collect();
        let read = |reversed| {
            Outline::from_loop(&points, reversed)
                .map_err(|why| AeroError::Input(format!("{}: {why} {}", self.name, at())))
        };
        let (mut outline, mut found) = read(false)?;
        if found.leading[0] > found.trailing[0] {
            if found.certain {
                return refused(format!(
                    "{}: its sharp edge points forward; check the direction the aircraft flies",
                    self.name
                ));
            }
            (outline, found) = read(true)?;
        }
        let thickness = outline.thickness();
        let near_end = outline.upper().iter().zip(outline.lower());
        let rear = near_end
            .rev()
            .nth(mitcad_airfoil::outline::PLACES / 7)
            .map_or(0.0, |(u, l)| u - l);
        if thickness > 0.06 && rear > 0.6 * thickness {
            return refused(format!("{}: it has no thin trailing edge", self.name));
        }
        let d = [0, 1].map(|k| found.trailing[k] - found.leading[k]);
        let gaps = loops
            .windows(2)
            .map(|w| {
                let middle = 0.5 * (range(&w[0], 0).1 + range(&w[1], 0).0);
                ((middle - found.leading[0]) / d[0]).clamp(0.0, 1.0)
            })
            .collect();
        Ok(Reading {
            place,
            leading: [found.leading[0], found.leading[1] / cos],
            chord: found.chord,
            twist: (-d[1]).atan2(d[0]),
            outline,
            certain: found.certain,
            gaps,
        })
    }
}

impl Reading {
    /// The reading at an end of the span nearby, along the line from
    /// `inner` through this one. A rounded tip's chord does not fall to
    /// nothing by it.
    fn carried(mut self, inner: &Reading, end: f64) -> Reading {
        let t = (end - self.place) / (self.place - inner.place);
        let change = self.chord - inner.chord;
        let chord = (self.chord + t * change).clamp(0.6 * self.chord, 1.1 * self.chord);
        // The edges go as far as the chord does.
        let t = if (self.chord + t * change - chord).abs() > 0.0 {
            (chord - self.chord) / change
        } else {
            t
        };
        self.leading = [0, 1].map(|k| self.leading[k] + t * (self.leading[k] - inner.leading[k]));
        self.chord = chord;
        self.place = end;
        self
    }
}

/// How far `b` lies off the straight line from `a` to `c`: by the chord,
/// and the twist.
fn off_line(a: &Reading, b: &Reading, c: &Reading) -> (f64, f64) {
    let t = (b.place - a.place) / (c.place - a.place);
    let mix = |p: f64, q: f64| p + t * (q - p);
    let place = (b.chord - mix(a.chord, c.chord))
        .abs()
        .max((b.leading[0] - mix(a.leading[0], c.leading[0])).abs())
        .max((b.leading[1] - mix(a.leading[1], c.leading[1])).abs());
    // Between two straight stations the section changes evenly too: held by
    // thickness and camber.
    let shape = (b.outline.thickness() - mix(a.outline.thickness(), c.outline.thickness()))
        .abs()
        .max((b.outline.camber() - mix(a.outline.camber(), c.outline.camber())).abs());
    // The twist of a straight loft follows the chord a little: its edges
    // are straight, not its angle.
    let edge = |r: &Reading| r.chord * r.twist.sin();
    let twist = (edge(b) - mix(edge(a), edge(c))).abs() / b.chord;
    (place / b.chord + 0.5 * shape, twist)
}

fn is_straight(off: (f64, f64), times: f64) -> bool {
    off.0 <= times * STRAIGHT.0 && off.1 <= times * STRAIGHT.1
}

/// Leaves out the readings on straight lines between those kept (Douglas
/// and Peucker).
fn thinned(readings: Vec<Reading>) -> Vec<Reading> {
    fn mark(list: &[Reading], from: usize, to: usize, keep: &mut [bool]) {
        let worst = (from + 1..to)
            .map(|i| (i, off_line(&list[from], &list[i], &list[to])))
            .max_by(|a, b| {
                let size = |o: (f64, f64)| (o.0 / STRAIGHT.0).max(o.1 / STRAIGHT.1);
                size(a.1).total_cmp(&size(b.1))
            });
        if let Some((i, off)) = worst
            && !is_straight(off, 1.0)
        {
            keep[i] = true;
            mark(list, from, i, keep);
            mark(list, i, to, keep);
        }
    }
    let mut keep = vec![false; readings.len()];
    let last = readings.len() - 1;
    (keep[0], keep[last]) = (true, true);
    mark(&readings, 0, last, &mut keep);
    let mut keep = keep.into_iter();
    readings
        .into_iter()
        .filter(|_| keep.next().unwrap_or(true))
        .collect()
}

/// Two readings closer than `near` on both sides of a break of the planform
/// made the break itself, where the lines from both sides meet: the strips
/// follow the stations, and a sliver of one between them would disturb its
/// neighbors. A step of the chord keeps both.
fn with_breaks_met(mut readings: Vec<Reading>, near: f64) -> Vec<Reading> {
    let mut i = 1;
    while i + 2 < readings.len() {
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| &readings[i - 1 + k]);
        if c.place - b.place >= near {
            i += 1;
            continue;
        }
        // The chord's or the leading edge's lines, by which turns more.
        let lines = [
            [a.chord, b.chord, c.chord, d.chord],
            [a, b, c, d].map(|r| r.leading[0]),
            [a, b, c, d].map(|r| r.leading[1]),
        ];
        let slopes = |v: &[f64; 4]| {
            (
                (v[1] - v[0]) / (b.place - a.place),
                (v[3] - v[2]) / (d.place - c.place),
            )
        };
        let turn = |v: &[f64; 4]| (slopes(v).0 - slopes(v).1).abs();
        let line = lines
            .iter()
            .max_by(|v, w| turn(v).total_cmp(&turn(w)))
            .unwrap_or(&lines[0]);
        let (left, right) = slopes(line);
        let meet = (line[2] - line[1] + left * b.place - right * c.place) / (left - right);
        let meet = if meet.is_finite() {
            meet.clamp(b.place, c.place)
        } else {
            0.5 * (b.place + c.place)
        };
        let (out, back) = (b.clone().carried(a, meet), c.clone().carried(d, meet));
        let apart = (out.chord - back.chord)
            .abs()
            .max((out.leading[0] - back.leading[0]).abs());
        if apart > 5.0 * STRAIGHT.0 * out.chord {
            i += 1;
            continue;
        }
        readings[i] = out;
        readings.remove(i + 1);
    }
    readings
}

/// A solid in the aircraft's axes, points along common edges made one.
fn in_frame(solid: &Solid, frame: &Frame, size: f64) -> Solid {
    let points: Vec<Vec3> = solid.points.iter().map(|&p| frame.point(p)).collect();
    let (points, triangles) = weld(&points, &solid.triangles, 1e-7 * size.max(1e-6));
    Solid { points, triangles }
}

/// Reads a surface along its span.
pub fn read_surface(
    input: &SurfaceInput,
    frame: &Frame,
    control: &Control,
) -> Result<ReadSurface, AeroError> {
    let name = input.name;
    let axis = if input.role == Role::Fin { 2 } else { 1 };
    let all: Vec<&Solid> = input
        .solids
        .iter()
        .chain(&input.controls)
        .copied()
        .collect();
    let whole = AXES
        .iter()
        .map(|&a| extent(all.iter().copied(), a).map_or(0.0, |(l, h)| h - l))
        .fold(0.0, f64::max)
        * 1e-3;
    if whole <= 0.0 {
        return refused(format!("{name}: it has no body"));
    }
    let mut solids: Vec<Solid> = all.iter().map(|s| in_frame(s, frame, whole)).collect();
    let mut notes = Vec::new();
    // Half a wing on the left is turned to the right.
    let unit = AXES[1];
    let (left, right) = extent(&solids, unit).unwrap_or((0.0, 0.0));
    if input.half && right.abs() < left.abs() {
        for solid in &mut solids {
            for p in &mut solid.points {
                p[1] = -p[1];
            }
            for t in &mut solid.triangles {
                t.swap(1, 2);
            }
        }
    }
    // Two fins, or a surface on both sides, are read on the right side.
    let beside = 0.02 * whole;
    let both = right > beside && left < -beside;
    let twin = axis == 2 && (both || input.half) && {
        let middles = solids
            .iter()
            .filter_map(|s| extent([s], unit))
            .map(|(l, h)| 0.5 * (l + h));
        middles.into_iter().all(|m| m.abs() > beside)
    };
    let mirrored = axis == 1 || twin;
    if mirrored {
        let on_the_right: Vec<Solid> = solids
            .iter()
            .filter(|s| extent([*s], unit).is_some_and(|(_, h)| h > 1e-3 * whole))
            .cloned()
            .collect();
        if on_the_right.is_empty() {
            return refused(format!("{name}: nothing of it lies right of the middle"));
        }
        if axis == 1 && !input.half {
            let (low, high) = (left.abs(), right.abs());
            if (low - high).abs() > 0.02 * high {
                notes.push(format!(
                    "{name}: its halves are not alike; the right one is taken for both."
                ));
            }
        }
        solids = on_the_right;
    }
    let (mut from, to) = extent(&solids, AXES[axis]).unwrap_or((0.0, 0.0));
    if axis == 1 {
        from = from.max(0.0);
    }
    let length = to - from;
    if length <= 0.05 * whole {
        return refused(format!("{name}: it has no span to the right of the middle"));
    }
    let span = Span { name, solids, axis };
    // Closer toward the tip.
    let mut readings: Vec<Reading> = Vec::with_capacity(2 * CUTS);
    for i in 0..=CUTS {
        control.check()?;
        let share = FIRST + (LAST - FIRST) * (0.5 * PI * i as f64 / CUTS as f64).sin();
        readings.push(span.read(from + length * share, 0.0)?);
    }
    // Where the middle of an interval is off its straight line it is
    // halved, so that the breaks of the planform are found.
    for _ in 0..HALVINGS {
        let mut next: Vec<Reading> = Vec::with_capacity(2 * readings.len());
        let mut added = false;
        for i in 0..readings.len() - 1 {
            control.check()?;
            let (a, b) = (&readings[i], &readings[i + 1]);
            next.push(a.clone());
            // An interval is looked into when a neighbor's line does not
            // go through it.
            let before = i > 0 && !is_straight(off_line(&readings[i - 1], a, b), 1.0);
            let after = readings
                .get(i + 2)
                .is_some_and(|c| !is_straight(off_line(a, b, c), 1.0));
            if (before || after) && b.place - a.place > 2e-3 * length {
                next.push(span.read(0.5 * (a.place + b.place), 0.0)?);
                added = true;
            }
        }
        next.extend(readings.last().cloned());
        readings = next;
        if !added || readings.len() > MOST_CUTS {
            break;
        }
    }
    if readings.iter().any(|r| !r.certain) {
        notes.push(format!(
            "{name}: both its edges are alike; the front one is taken by the direction of flight."
        ));
    }
    // The span's lean stretches the cuts: read again across it.
    let leans: Vec<f64> = (0..readings.len())
        .map(|i| {
            let (a, b) = (
                &readings[i.saturating_sub(1)],
                &readings[(i + 1).min(readings.len() - 1)],
            );
            let middle = |r: &Reading| r.leading[1] - 0.25 * r.chord * r.twist.sin();
            ((middle(b) - middle(a)) / (b.place - a.place)).atan()
        })
        .collect();
    for (reading, lean) in readings.iter_mut().zip(leans) {
        control.check()?;
        if lean.abs() > 0.002 {
            *reading = span.read(reading.place, lean)?;
        }
    }
    let gaps: Vec<(f64, Vec<f64>)> = readings.iter().map(|r| (r.place, r.gaps.clone())).collect();
    let mut readings = with_breaks_met(thinned(readings), CLOSE * length);
    // The end cuts go on to the ends along their own lines.
    let count = readings.len();
    let (first, second) = (readings[0].clone(), readings[1].clone());
    let (before, last) = (readings[count - 2].clone(), readings[count - 1].clone());
    readings[0] = first.carried(&second, from);
    readings[count - 1] = last.carried(&before, to);
    // A wing that begins beside the middle is carried to it as it is.
    if axis == 1 && from > 0.0 {
        let mut root = readings[0].clone();
        root.place = 0.0;
        if from > 0.005 * length {
            readings.insert(0, root);
        } else {
            readings[0] = root;
        }
    }
    let beside_of = |r: &Reading| {
        if axis == 1 {
            [r.leading[0], r.place, r.leading[1]]
        } else {
            [r.leading[0], -r.leading[1], r.place]
        }
    };
    let stations: Vec<Station> = readings
        .iter()
        .enumerate()
        .map(|(i, r)| Station {
            leading: beside_of(r),
            chord: r.chord,
            twist: r.twist,
            section: i,
        })
        .collect();
    let surface = Surface {
        name: name.to_owned(),
        role: input.role,
        stations,
        mirrored,
    };
    let covers = |own: &Solid, section: &Reading| {
        extent([own], AXES[0]).is_some_and(|(nose, tail)| {
            tail - nose > 0.8 * section.chord && nose < section.leading[0] + 0.2 * section.chord
        })
    };
    // The control bodies' ends along the span and their hinges.
    let start = readings[0].place;
    let reach = readings.last().map_or(0.0, |r| r.place) - start;
    let mut controls = Vec::with_capacity(input.controls.len());
    for solid in &input.controls {
        let own = in_frame(solid, frame, whole);
        let (low, high) = extent([&own], AXES[axis]).unwrap_or((0.0, 0.0));
        // One on the left is the right one's mirror image.
        let (low, high) = if axis == 1 && high.abs() < low.abs() {
            (-high, -low)
        } else {
            (low, high)
        };
        let (low, high) = (low.max(start), high);
        let middle = 0.5 * (low + high);
        let mut inside: Vec<f64> = gaps
            .iter()
            .filter(|(place, list)| *place > low && *place < high && !list.is_empty())
            .filter_map(|(_, list)| list.last().copied())
            .collect();
        inside.sort_by(f64::total_cmp);
        let hinge = match inside.get(inside.len() / 2) {
            Some(hinge) => *hinge,
            None => match span.read(middle, 0.0)?.gaps.last() {
                Some(hinge) => *hinge,
                // Nothing in front of it: the whole section turns, when
                // it is the whole section.
                None if covers(&own, &span.read(middle, 0.0)?) => 0.0,
                None => {
                    return refused(format!(
                        "{name}: a control surface on one side has none on the other, or does not meet the surface"
                    ));
                }
            },
        };
        controls.push([
            ((low - start) / reach).clamp(0.0, 1.0),
            ((high - start) / reach).clamp(0.0, 1.0),
            hinge,
        ]);
    }
    Ok(ReadSurface {
        surface,
        outlines: readings.into_iter().map(|r| r.outline).collect(),
        controls,
        notes,
    })
}

/// The area and the length of a closed loop.
fn measure(points: &[[f64; 2]]) -> (f64, f64) {
    let (mut area, mut length) = (0.0, 0.0);
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        area += 0.5 * (a[0] * b[1] - a[1] * b[0]);
        length += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    (area.abs(), length)
}

/// Reads the fuselage's cuts from nose to tail.
pub fn read_fuselage(
    solids: &[&Solid],
    frame: &Frame,
    rough: bool,
    control: &Control,
) -> Result<Fuselage, AeroError> {
    let size = AXES
        .iter()
        .map(|&a| extent(solids.iter().copied(), a).map_or(0.0, |(l, h)| h - l))
        .fold(0.0, f64::max)
        * 1e-3;
    let own: Vec<Solid> = solids.iter().map(|s| in_frame(s, frame, size)).collect();
    let Some((nose, tail)) = extent(&own, AXES[0]).filter(|(n, t)| t > n) else {
        return refused("the fuselage has no body");
    };
    let own: Vec<&Solid> = own.iter().collect();
    let mut cuts = Vec::with_capacity(BODY_CUTS + 1);
    for i in 0..=BODY_CUTS {
        control.check()?;
        let share = 0.5 * (1.0 - (PI * i as f64 / BODY_CUTS as f64).cos());
        let x = nose + (tail - nose) * share.clamp(1e-4, 1.0 - 1e-4);
        let Ok(loops) = outer_loops(&own, &|p| p[0] - x, &|p| [p[1], p[2]]) else {
            return refused(format!(
                "the fuselage is not closed {:.0} mm behind its nose",
                1000.0 * (x - nose)
            ));
        };
        let mut found = BodyCut {
            at: [x, 0.0, 0.0],
            area: 0.0,
            perimeter: 0.0,
            width: 0.0,
            height: 0.0,
        };
        let mut whole: Vec<[f64; 2]> = Vec::new();
        for points in &loops {
            let (area, length) = measure(points);
            found.area += area;
            found.perimeter += length;
            whole.extend(points);
        }
        if !whole.is_empty() {
            let ((l, r), (b, t)) = (range(&whole, 0), range(&whole, 1));
            found.at = [x, 0.5 * (l + r), 0.5 * (b + t)];
            (found.width, found.height) = (r - l, t - b);
        }
        cuts.push(found);
    }
    Ok(Fuselage { cuts, rough })
}
