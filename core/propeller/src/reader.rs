// SPDX-License-Identifier: MIT
//! The blades read off a modelled propeller's triangulation: cut with
//! cylinders about its axis, each cut unrolled into the plane, where the
//! blades' sections are closed outlines beside each other and the hub is a
//! line round the whole circle. Gives the blade count, the diameter, where
//! the blades begin, which way the propeller turns, and chord, twist and
//! section along the radius.
//!
//! The leading edge is on the side where a section is thickest, whichever
//! end is the thinner one, and goes first; the thrust
//! points to the side the blades' pitch screws to. Everything is in the
//! design's millimeters and coordinates.

use std::f64::consts::PI;

use mitcad_airfoil::cut::{cut, refine, weld};
use mitcad_airfoil::{Outline, Polar, SectionPlace, estimate};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use crate::control::{Control, PropellerError, refused};
use crate::rotor::{Rotor, Station};

/// The places a blade is read at.
const STATIONS: usize = 32;
/// The outermost place, by the radius: a rounded tip has no section.
const LAST: f64 = 0.99;
/// The cuts that look for where the blades begin.
const SCAN: usize = 50;
/// Up to this share of the radius a section that is no airfoil belongs to
/// the blade's root and is left out.
const ROOT: f64 = 0.4;
/// Where the blades' sections are asked which edge leads, by the radius: the
/// first one is the blades' own place, and all three have a vote.
const ASKED: [f64; 3] = [0.75, 0.6, 0.9];
/// The most the blades may differ: chord by its share, twist and spacing.
const ALIKE: (f64, f64, f64) = (0.03, PI / 180.0, 2.0 * PI / 180.0);

/// A line in the design.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    pub origin: Vec3,
    /// Any length but 0.
    pub direction: Vec3,
}

/// What the user set, and where an axis may be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadOptions {
    /// The axis picked.
    pub axis: Option<Axis>,
    /// Without one: the axes to try in turn (those of the bodies' bores).
    pub candidates: Vec<Axis>,
    /// The propeller turns the other way than its leading edges tell.
    pub reverse: bool,
    /// Where the blades begin, mm from the axis.
    pub blade_start: Option<f64>,
}

/// A blade at one radius.
#[derive(Clone, Debug, PartialEq)]
pub struct BladeStation {
    /// mm.
    pub radius: f64,
    /// Along the cylinder, mm.
    pub chord: f64,
    /// The chord's angle to the plane of rotation, rad.
    pub twist: f64,
    pub outline: Outline,
    /// The quarter chord's angle about the axis from the blade's own
    /// ([`BladeReading::azimuths`]), rad.
    pub sweep: f64,
    /// The quarter chord's place along the axis' direction, mm.
    pub height: f64,
}

/// A propeller as read.
#[derive(Clone, Debug, PartialEq)]
pub struct BladeReading {
    /// Its direction a unit vector.
    pub axis: Axis,
    /// The tip's distance from the axis, mm.
    pub radius: f64,
    /// Where the blades begin, mm.
    pub blade_start: f64,
    /// Each blade's angle about the axis at 75 % of the radius, rad.
    pub azimuths: Vec<f64>,
    /// By rising radius.
    pub stations: Vec<BladeStation>,
    /// Where the thrust points (unit).
    pub thrust_direction: Vec3,
    /// What the propeller turns about by the right-hand rule (unit).
    pub rotation_axis: Vec3,
    /// What the user should check, in words.
    pub notes: Vec<String>,
}

/// Two unit vectors across `axis`, right-handed with it.
fn across(axis: Vec3) -> (Vec3, Vec3) {
    let flat = [0, 1, 2]
        .into_iter()
        .min_by(|&a, &b| axis[a].abs().total_cmp(&axis[b].abs()))
        .unwrap_or(0);
    let mut other = [0.0; 3];
    other[flat] = 1.0;
    let first = v3::unit(v3::cross(other, axis)).unwrap_or([1.0, 0.0, 0.0]);
    (first, v3::cross(axis, first))
}

/// A loop of a cut unrolled: the way along the circle and along the axis.
struct Unrolled {
    points: Vec<[f64; 2]>,
    /// Round the whole circle: not a blade.
    whole: bool,
    /// The middle's angle.
    angle: f64,
}

impl Unrolled {
    fn width(&self) -> f64 {
        let (low, high) = self
            .points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
                (low.min(p[0]), high.max(p[0]))
            });
        high - low
    }

    /// Whether `other` lies inside this loop, `turn` the circle's length.
    fn holds(&self, other: &Unrolled, turn: f64) -> bool {
        let middle =
            |l: &Unrolled| l.points.iter().map(|p| p[0]).sum::<f64>() / l.points.len() as f64;
        let shift = ((middle(self) - middle(other)) / turn).round() * turn;
        let [x, y] = [other.points[0][0] + shift, other.points[0][1]];
        let mut inside = false;
        for (i, a) in self.points.iter().enumerate() {
            let b = self.points[(i + 1) % self.points.len()];
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                inside = !inside;
            }
        }
        inside
    }
}

/// The smallest turn from one angle to another.
fn turn_between(from: f64, to: f64) -> f64 {
    let d = to - from;
    d - 2.0 * PI * (d / (2.0 * PI)).round()
}

/// The bodies about one axis: their points as (across, across, along).
struct Turned {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    radius: f64,
}

/// One blade's section in a cut.
struct Read {
    outline: Outline,
    chord: f64,
    twist: f64,
    /// The quarter chord's angle and height.
    quarter: (f64, f64),
    /// Whether the rear edge leads.
    reversed: bool,
}

/// Which way the blades go: along the rising angle or against it, and the
/// thrust along the axis or against it.
#[derive(Clone, Copy)]
struct Sense {
    ahead: f64,
    thrust: f64,
}

impl Turned {
    /// The outer loops of the cut at a radius, by rising angle.
    fn loops(&self, radius: f64) -> Result<Vec<Unrolled>, PropellerError> {
        let found = cut(&self.points, &self.triangles, &|p| {
            p[0].hypot(p[1]) - radius
        });
        if !found.open.is_empty() {
            return refused(format!(
                "the bodies are not closed {radius:.1} mm from the axis"
            ));
        }
        let mut loops: Vec<Unrolled> = found
            .closed
            .iter()
            .map(|list| {
                let angle = |p: Vec3| p[1].atan2(p[0]);
                let mut at = angle(list[0]);
                let mut points = Vec::with_capacity(list.len());
                for p in list {
                    at += turn_between(at, angle(*p));
                    points.push([radius * at, p[2]]);
                }
                let closing = at + turn_between(at, angle(list[0]));
                let middle = points.iter().map(|p| p[0]).sum::<f64>() / points.len() as f64;
                Unrolled {
                    whole: (closing - angle(list[0])).abs() > PI,
                    angle: (middle / radius).rem_euclid(2.0 * PI),
                    points,
                }
            })
            .collect();
        // Specks beside the blades, and the inner loops of hollow blades.
        let widest = loops.iter().map(Unrolled::width).fold(0.0, f64::max);
        loops.retain(|l| l.whole || l.width() > 0.05 * widest);
        let turn = 2.0 * PI * radius;
        let inner: Vec<bool> = loops
            .iter()
            .enumerate()
            .map(|(i, l)| {
                !l.whole
                    && loops
                        .iter()
                        .enumerate()
                        .any(|(j, o)| i != j && !o.whole && o.holds(l, turn))
            })
            .collect();
        let mut keep = inner.iter().map(|inner| !inner);
        loops.retain(|_| keep.next().unwrap_or(true));
        loops.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        Ok(loops)
    }

    /// The number of blades at a radius; none where the hub is.
    fn blades(&self, radius: f64) -> Result<Option<usize>, PropellerError> {
        let loops = self.loops(radius)?;
        Ok((!loops.is_empty() && loops.iter().all(|l| !l.whole)).then_some(loops.len()))
    }

    /// The blade count and where the blades begin.
    fn begin(&self, control: &Control) -> Result<(usize, f64), PropellerError> {
        let place = |i: usize| self.radius * LAST * i as f64 / SCAN as f64;
        let mut counts = vec![None; SCAN + 1];
        for (i, count) in counts.iter_mut().enumerate().skip(1) {
            control.check()?;
            *count = self.blades(place(i))?;
        }
        let blades = match counts[3 * SCAN / 4] {
            Some(count) if count >= 2 => count,
            _ => {
                return refused(
                    "no separate blades were found around the axis: pick the axis the propeller turns about",
                );
            }
        };
        if counts[SCAN].is_none() {
            return refused("a ring closes the blades' tips: only open propellers are calculated");
        }
        let last_other = (1..=SCAN)
            .rev()
            .find(|&i| counts[i] != Some(blades))
            .unwrap_or(0);
        if last_other > SCAN / 2 {
            return refused(format!(
                "the blades are cut into other pieces {:.1} mm from the axis than at 75 % of the radius",
                place(last_other)
            ));
        }
        let (mut low, mut high) = (place(last_other), place(last_other + 1));
        for _ in 0..10 {
            let middle = 0.5 * (low + high);
            if middle > 0.0 && self.blades(middle)? == Some(blades) {
                high = middle;
            } else {
                low = middle;
            }
        }
        Ok((blades, high))
    }

    /// A blade's section with its leading edge ahead.
    fn section(&self, cut: &Unrolled, radius: f64, sense: Sense) -> Result<Read, String> {
        // The chord runs from the leading edge backward, the thrust up.
        let laid: Vec<[f64; 2]> = cut
            .points
            .iter()
            .map(|p| [-sense.ahead * p[0], sense.thrust * p[1]])
            .collect();
        let leads = |place: &SectionPlace| place.trailing[0] > place.leading[0];
        let mut found = Outline::from_loop(&laid, false)?;
        let reversed = !leads(&found.1);
        if reversed {
            found = Outline::from_loop(&laid, true)?;
        }
        let (outline, place) = found;
        let d = [0, 1].map(|k| place.trailing[k] - place.leading[k]);
        let quarter = [0, 1].map(|k| place.leading[k] + 0.25 * d[k]);
        Ok(Read {
            outline,
            chord: place.chord,
            twist: (-d[1]).atan2(d[0]),
            quarter: (
                -sense.ahead * quarter[0] / radius,
                sense.thrust * quarter[1],
            ),
            reversed,
        })
    }

    /// Which way the sections farther in and out lead along the rising angle:
    /// each one that is certain, 1 or −1, and whether one has a blunt edge.
    fn others_lead(&self) -> (Vec<f64>, bool) {
        let read: Vec<SectionPlace> = ASKED[1..]
            .iter()
            .filter_map(|share| {
                let loops = self.loops(share * self.radius).ok()?;
                let first = loops.first().filter(|l| !l.whole)?;
                Some(Outline::from_loop(&first.points, false).ok()?.1)
            })
            .collect();
        let leads = read
            .iter()
            .filter(|place| place.certain)
            .map(|place| (place.leading[0] - place.trailing[0]).signum())
            .collect();
        (leads, read.iter().any(|place| place.blunt))
    }

    /// Which way the propeller turns and pulls, from the blades at 75 % of
    /// the radius; the two sections beside it may outvote its leading edge.
    fn sense(&self, reverse: bool, notes: &mut Vec<String>) -> Result<Sense, PropellerError> {
        let loops = self.loops(ASKED[0] * self.radius)?;
        let Some(first) = loops.first() else {
            return refused("no blade was found at 75 % of the radius");
        };
        let read = |back: bool| {
            Outline::from_loop(&first.points, back)
                .map_err(|why| PropellerError::Refused(format!("a blade cannot be read: {why}")))
        };
        let (mut outline, mut place) = read(false)?;
        let (others, blunt) = self.others_lead();
        let own = (place.leading[0] - place.trailing[0]).signum();
        let against = others.iter().filter(|lead| **lead != own).count();
        if against > others.len() - against + usize::from(place.certain) {
            (outline, place) = read(true)?;
        }
        if !place.certain && others.is_empty() {
            notes.push(
                "Both edges of the blades are alike: check which way the propeller turns."
                    .to_owned(),
            );
        } else if against > 0 || !place.certain || place.blunt || blunt {
            notes.push(
                "The blades' rear edge is thick. The edge nearer the thickest part of the blades is taken as the front one: check which way the propeller turns."
                    .to_owned(),
            );
        }
        let mut lead = [0, 1].map(|k| place.leading[k] - place.trailing[k]);
        // The bent side, seen from the trailing edge toward the leading one.
        let bent = -outline.camber() * lead[0].signum();
        if reverse {
            lead = lead.map(|v| -v);
            // A thin edge ahead: NACA TN 3361 and SAND80-2114, table 2.
            notes.push(
                "As set, the blades turn with their rear edge ahead. Their real drag is higher than calculated, and the shaft power with it: by about 7 % on a propeller of 250 mm and by 14 to 33 % on one of 1 m."
                    .to_owned(),
            );
        }
        let flat = (lead[1] / lead[0].abs().max(f64::MIN_POSITIVE)).abs() < 0.005;
        let up = if flat { bent } else { lead[1] };
        Ok(Sense {
            ahead: if lead[0] >= 0.0 { 1.0 } else { -1.0 },
            thrust: if up >= 0.0 { 1.0 } else { -1.0 },
        })
    }
}

/// The blades of closed triangulated bodies.
pub fn read_blades(
    points: &[Vec3],
    triangles: &[[u32; 3]],
    options: &ReadOptions,
    control: &Control,
) -> Result<BladeReading, PropellerError> {
    if points.is_empty() || triangles.is_empty() {
        return refused("the propeller has no body");
    }
    if let Some(axis) = options.axis {
        return read_about(points, triangles, axis, options, control);
    }
    let mut first = None;
    for &axis in &options.candidates {
        match read_about(points, triangles, axis, options, control) {
            Err(PropellerError::Refused(why)) => {
                first.get_or_insert(why);
            }
            other => return other,
        }
    }
    refused(match first {
        Some(why) if options.candidates.len() == 1 => why,
        _ => "the axis was not found: pick the axis the propeller turns about".to_owned(),
    })
}

/// The blades about one axis.
fn read_about(
    points: &[Vec3],
    triangles: &[[u32; 3]],
    axis: Axis,
    options: &ReadOptions,
    control: &Control,
) -> Result<BladeReading, PropellerError> {
    let Some(direction) = v3::unit(axis.direction) else {
        return refused("the axis has no direction");
    };
    let (e1, e2) = across(direction);
    let turned: Vec<Vec3> = points
        .iter()
        .map(|&p| {
            let q = v3::sub(p, axis.origin);
            [v3::dot(q, e1), v3::dot(q, e2), v3::dot(q, direction)]
        })
        .collect();
    let radius = turned.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
    if !(radius > 0.0 && radius.is_finite()) {
        return refused("the propeller has no size");
    }
    let (mut points, triangles) = weld(&turned, triangles, 1e-7 * radius);
    let triangles = refine(&mut points, triangles, radius / 30.0);
    let body = Turned {
        points,
        triangles,
        radius,
    };
    let (blades, mut start) = body.begin(control)?;
    if let Some(given) = options.blade_start {
        if !(given.is_finite() && given < 0.7 * radius) {
            return refused("the blades must begin within 70 % of the radius");
        }
        if given < 0.98 * start {
            return refused(format!(
                "separate blades begin {start:.1} mm from the axis: the start given lies in the hub"
            ));
        }
        start = given.max(start);
    }
    let mut notes = Vec::new();
    let sense = body.sense(options.reverse, &mut notes)?;
    // Each blade's own angle.
    let outer = 0.75 * radius;
    let mut azimuths = Vec::with_capacity(blades);
    for section in body.loops(outer)? {
        let read = body
            .section(&section, outer, sense)
            .map_err(|why| PropellerError::Refused(format!("a blade cannot be read: {why}")))?;
        azimuths.push(read.quarter.0.rem_euclid(2.0 * PI));
    }
    azimuths.sort_by(f64::total_cmp);
    let apart = 2.0 * PI / blades as f64;
    let uneven = (0..blades).any(|i| {
        let next = azimuths[(i + 1) % blades];
        ((next - azimuths[i]).rem_euclid(2.0 * PI) - apart).abs() > ALIKE.2
    });
    if uneven {
        return refused("the blades are not evenly spaced around the axis");
    }
    let first_cut = start + 0.005 * (radius - start);
    let mut stations: Vec<BladeStation> = Vec::with_capacity(STATIONS);
    for i in 0..STATIONS {
        control.check()?;
        control.report(i as f64 / STATIONS as f64);
        let way = 0.5 * (1.0 - (PI * i as f64 / (STATIONS - 1) as f64).cos());
        let at = first_cut + (LAST * radius - first_cut) * way;
        match station_at(&body, at, sense, &azimuths) {
            Ok(station) => stations.push(station),
            // The root: a round shank, a fillet. The blade begins outside.
            Err(_) if at < ROOT * radius => stations.clear(),
            Err(why) => return refused(format!("{at:.1} mm from the axis {why}")),
        }
    }
    if let Some(first) = stations.first().filter(|s| s.radius > 1.02 * first_cut) {
        start = first.radius;
        notes.push(format!(
            "Within {start:.1} mm of the axis the blades have no airfoil section and are left out."
        ));
    }
    Ok(BladeReading {
        axis: Axis {
            origin: axis.origin,
            direction,
        },
        radius,
        blade_start: start,
        azimuths,
        stations,
        thrust_direction: v3::scale(direction, sense.thrust),
        rotation_axis: v3::scale(direction, sense.ahead),
        notes,
    })
}

/// The blades at one radius, alike within [`ALIKE`]: the first one's
/// section, the mean of their chords and twists.
fn station_at(
    body: &Turned,
    radius: f64,
    sense: Sense,
    azimuths: &[f64],
) -> Result<BladeStation, String> {
    let loops = body.loops(radius).map_err(|e| e.to_string())?;
    if loops.len() != azimuths.len() || loops.iter().any(|l| l.whole) {
        return Err("the blades are in other pieces".to_owned());
    }
    let mut reads = Vec::with_capacity(loops.len());
    for section in &loops {
        let read = body
            .section(section, radius, sense)
            .map_err(|why| format!("a blade cannot be read: {why}"))?;
        // Beside its own blade's angle.
        let sweep = azimuths
            .iter()
            .map(|&a| turn_between(a, read.quarter.0))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.0);
        reads.push((read, sweep));
    }
    let count = reads.len() as f64;
    let mean = |value: &dyn Fn(&(Read, f64)) -> f64| reads.iter().map(value).sum::<f64>() / count;
    let (chord, twist) = (mean(&|r| r.0.chord), mean(&|r| r.0.twist));
    let differ = reads.iter().any(|(read, _)| {
        (read.chord / chord - 1.0).abs() > ALIKE.0
            || (read.twist - twist).abs() > ALIKE.1
            // About an axis across it, one blade of a two-bladed propeller
            // would lead with its rear edge.
            || read.reversed != reads[0].0.reversed
    });
    if differ {
        return Err("the blades are not alike".to_owned());
    }
    let (sweep, height) = (mean(&|r| r.1), mean(&|r| r.0.quarter.1));
    let outline = reads.swap_remove(0).0.outline;
    // A shank thicker than an airfoil belongs to the root.
    if outline.thickness() > 0.6 {
        return Err("the blade is too thick for an airfoil".to_owned());
    }
    Ok(BladeStation {
        radius,
        chord,
        twist,
        outline,
        sweep,
        height,
    })
}

impl BladeReading {
    /// Whether the propeller turns clockwise seen from behind, looking the
    /// way it pulls.
    pub fn clockwise(&self) -> bool {
        v3::dot(self.thrust_direction, self.rotation_axis) > 0.0
    }

    /// From the axis along a blade at 75 % of the radius (unit).
    pub fn blade_direction(&self, blade: usize) -> Vec3 {
        self.outward(self.azimuths[blade])
    }

    fn outward(&self, angle: f64) -> Vec3 {
        let (e1, e2) = across(self.axis.direction);
        let (s, c) = angle.sin_cos();
        v3::combine(e1, c, e2, s)
    }

    /// A blade's quarter chord at a radius (mm) and the way outward there.
    pub fn quarter_chord(&self, blade: usize, radius: f64) -> (Vec3, Vec3) {
        let above = self
            .stations
            .partition_point(|s| s.radius < radius)
            .clamp(1, self.stations.len() - 1);
        let (a, b) = (&self.stations[above - 1], &self.stations[above]);
        let share = ((radius - a.radius) / (b.radius - a.radius)).clamp(0.0, 1.0);
        let mix = |x: f64, y: f64| x + share * (y - x);
        let outward = self.outward(self.azimuths[blade] + mix(a.sweep, b.sweep));
        let along = v3::add_scaled(
            self.axis.origin,
            self.axis.direction,
            mix(a.height, b.height),
        );
        (v3::add_scaled(along, outward, radius), outward)
    }

    /// A blade's section at a station where it lies on the blade: the
    /// outline's points on the cylinder of its radius, in their order.
    pub fn section_on_blade(&self, blade: usize, station: &BladeStation) -> Vec<Vec3> {
        let along = self.axis.direction;
        let ahead = v3::dot(self.rotation_axis, along).signum();
        let up = v3::dot(self.thrust_direction, along).signum();
        let (s, c) = station.twist.sin_cos();
        let quarter = self.azimuths[blade] + station.sweep;
        station
            .outline
            .points()
            .iter()
            .map(|p| {
                let (x, y) = (station.chord * (p[0] - 0.25), station.chord * p[1]);
                let angle = quarter - ahead * (x * c + y * s) / station.radius;
                let height = station.height + up * (y * c - x * s);
                let foot = v3::add_scaled(self.axis.origin, along, height);
                v3::add_scaled(foot, self.outward(angle), station.radius)
            })
            .collect()
    }

    /// The propeller to calculate, its sections' data estimated from their
    /// outlines.
    pub fn rotor(&self) -> Result<Rotor, PropellerError> {
        self.rotor_with(&estimate::estimate)
    }

    /// The propeller with section data from another source: `data` gives a
    /// section's for its outline and the blade's aspect ratio.
    pub fn rotor_with(
        &self,
        data: &dyn Fn(&Outline, f64) -> Result<Polar, String>,
    ) -> Result<Rotor, PropellerError> {
        const M: f64 = 0.001;
        let count = self.stations.len().max(1) as f64;
        let chord = self.stations.iter().map(|s| s.chord).sum::<f64>() / count;
        let aspect = (self.radius - self.blade_start) / chord.max(f64::MIN_POSITIVE);
        let mut stations = Vec::with_capacity(self.stations.len());
        let mut sections = Vec::with_capacity(self.stations.len());
        for station in &self.stations {
            let polar = data(&station.outline, aspect).map_err(|why| {
                PropellerError::Refused(format!("{:.1} mm from the axis {why}", station.radius))
            })?;
            stations.push(Station {
                radius: M * station.radius,
                chord: M * station.chord,
                twist: station.twist,
                section: sections.len(),
            });
            sections.push(polar);
        }
        Rotor::new(
            self.azimuths.len(),
            M * self.blade_start,
            M * self.radius,
            stations,
            sections,
        )
    }
}
