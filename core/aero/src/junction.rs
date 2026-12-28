// SPDX-License-Identifier: MIT
//! Where surfaces stand on each other: a fin on a tailplane or a wing, fins
//! on a tailplane's tips.
//!
//! There the lift of the one goes on into the other, which is what makes a
//! fin on a tailplane steer by a half more than the same fin alone
//! (Katzoff and Mutterperl, NACA Technical Note 797). A lattice shows it
//! only when both have the edge of a strip at the junction and the edges
//! meet in one point: so each surface begins its strips anew there, an end
//! that stops just beside the other's line goes on to it, and the vortices
//! of the two keep their full velocity on each other.

use mitcad_vec3::Vec3;

use crate::surface::{Station, Strip, Surface};

/// An end this near another surface's line stands on it, by that surface's
/// chord there and by its own length.
const NEAR: f64 = 0.1;
/// A line that goes this little past another one, by its own length, ends
/// at it.
const PAST: f64 = 0.02;
/// The share of the shorter chord that must lie beside the other one.
const BESIDE: f64 = 0.5;
/// Lines closer in direction than this (its cosine, 20°) lie on each other
/// instead of meeting.
const ALONG: f64 = 0.94;

type Flat = [f64; 2];

/// A surface's quarter-chord line, or a half of it that stands apart, seen
/// along x.
struct Line {
    surface: usize,
    nodes: Vec<Node>,
}

#[derive(Clone, Copy)]
struct Node {
    /// The y and z of the quarter chord where the twist puts it.
    at: Flat,
    /// The same before the twist lowered it.
    flat: Flat,
    leading: f64,
    chord: f64,
    /// The station's index, and whether it is its mirror image.
    station: usize,
    mirrored: bool,
}

/// A place on a line: the share `t` of the way from its `k`th node to the
/// next.
#[derive(Clone, Copy)]
struct Spot {
    k: usize,
    t: f64,
}

/// What the junctions ask of the surfaces.
pub(crate) struct Junctions {
    /// The surfaces, the ends that stand on another one brought to its line.
    pub surfaces: Vec<Surface>,
    /// For each surface the places inside its span where its strips begin
    /// anew, as shares of the way from its first station to its last.
    pub places: Vec<Vec<f64>>,
    /// The pairs that meet, the lower number first.
    pairs: Vec<[usize; 2]>,
    points: Vec<(Flat, [usize; 2])>,
}

impl Junctions {
    pub fn of(surfaces: &[Surface]) -> Self {
        let mut found = Junctions {
            surfaces: surfaces.to_vec(),
            places: vec![Vec::new(); surfaces.len()],
            pairs: Vec::new(),
            points: Vec::new(),
        };
        let lines: Vec<Line> = surfaces
            .iter()
            .enumerate()
            .flat_map(|(i, s)| lines(i, s))
            .collect();
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                if a.surface != b.surface {
                    found.meet(surfaces, a, b);
                }
            }
        }
        for places in &mut found.places {
            places.sort_by(f64::total_cmp);
            places.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        }
        found
    }

    /// Whether two surfaces meet somewhere.
    pub fn joins(&self, a: usize, b: usize) -> bool {
        self.pairs.contains(&[a.min(b), a.max(b)])
    }

    /// Brings the strips' ends beside a junction to its one point: a twisted
    /// strip's line lies lower than the junction's by the twist's change
    /// along the strip.
    pub fn weld(&self, strips: &mut [Strip]) {
        for (point, pair) in &self.points {
            for strip in strips.iter_mut().filter(|s| pair.contains(&s.surface)) {
                for end in &mut strip.ends {
                    if apart([end[1], end[2]], *point) < 0.25 * strip.width {
                        *end = [end[0], point[0], point[1]];
                    }
                }
            }
        }
    }

    /// Finds where two lines meet.
    fn meet(&mut self, surfaces: &[Surface], a: &Line, b: &Line) {
        for i in 0..a.nodes.len().saturating_sub(1) {
            for j in 0..b.nodes.len().saturating_sub(1) {
                let (s, t, gap) = closest(
                    [a.nodes[i].at, a.nodes[i + 1].at],
                    [b.nodes[j].at, b.nodes[j + 1].at],
                );
                let spots = [a.snapped(Spot { k: i, t: s }), b.snapped(Spot { k: j, t })];
                self.add(surfaces, [a, b], spots, gap);
            }
        }
    }

    fn add(&mut self, surfaces: &[Surface], lines: [&Line; 2], spots: [Spot; 2], gap: f64) {
        let ends = [0, 1].map(|k| lines[k].is_end(spots[k]));
        let chords = [0, 1].map(|k| lines[k].chord(spots[k]));
        let allowed = [0, 1]
            .into_iter()
            .filter(|&k| ends[k])
            .map(|k| NEAR * chords[1 - k].1.min(lines[k].length()))
            .fold(1e-6 * chords[0].1.min(chords[1].1), f64::max);
        if gap > allowed {
            return;
        }
        let [(x0, c0), (x1, c1)] = chords;
        let beside = (x0 + c0).min(x1 + c1) - x0.max(x1);
        if beside < BESIDE * c0.min(c1) {
            return;
        }
        let ways = [0, 1].map(|k| lines[k].ways(spots[k]));
        let along = |p: &Flat| ways[1].iter().any(|q| p[0] * q[0] + p[1] * q[1] > ALONG);
        if ways[0].iter().any(along) {
            return;
        }
        // The line that goes on keeps its place.
        let at = [0, 1].map(|k| lines[k].at(spots[k]));
        let point = match ends {
            [true, false] => at[1],
            [false, true] => at[0],
            _ => [0.5 * (at[0][0] + at[1][0]), 0.5 * (at[0][1] + at[1][1])],
        };
        let pair = [lines[0].surface, lines[1].surface];
        // Two halves that begin at a junction find it both.
        if self
            .points
            .iter()
            .any(|(p, q)| *q == pair && apart(*p, point) < allowed)
        {
            return;
        }
        for k in 0..2 {
            if ends[k] {
                lines[k].bring(spots[k], point, &mut self.surfaces[pair[k]]);
            } else {
                self.places[pair[k]].push(lines[k].place(spots[k], &surfaces[pair[k]]));
            }
        }
        self.points.push((point, pair));
        if !self.joins(pair[0], pair[1]) {
            self.pairs
                .push([pair[0].min(pair[1]), pair[0].max(pair[1])]);
        }
    }
}

/// The unbroken lines of a surface, from the left to the right.
fn lines(index: usize, surface: &Surface) -> Vec<Line> {
    let stations = &surface.stations;
    if stations.len() < 2 {
        return Vec::new();
    }
    let flat = |s: &Station| [s.leading[1], s.leading[2]];
    let half: Vec<Node> = stations
        .iter()
        .enumerate()
        .map(|(i, s)| {
            // Out of the upper side, `x × span`, over both strips beside it.
            let (before, after) = (i.saturating_sub(1), (i + 1).min(stations.len() - 1));
            let span = toward(flat(&stations[before]), flat(&stations[after]));
            let drop = 0.25 * s.chord * s.twist.sin();
            let [y, z] = flat(s);
            Node {
                at: [y + drop * span[1], z - drop * span[0]],
                flat: [y, z],
                leading: s.leading[0],
                chord: s.chord,
                station: i,
                mirrored: false,
            }
        })
        .collect();
    if !surface.mirrored {
        return vec![Line {
            surface: index,
            nodes: half,
        }];
    }
    let mut left: Vec<Node> = half
        .iter()
        .rev()
        .map(|n| Node {
            at: [-n.at[0], n.at[1]],
            flat: [-n.flat[0], n.flat[1]],
            mirrored: true,
            ..*n
        })
        .collect();
    if surface.is_joined() {
        // One middle, on the plane between the halves.
        if let Some(middle) = left.last_mut() {
            middle.at[0] = 0.0;
        }
        left.extend(half.into_iter().skip(1));
        return vec![Line {
            surface: index,
            nodes: left,
        }];
    }
    [left, half]
        .into_iter()
        .map(|nodes| Line {
            surface: index,
            nodes,
        })
        .collect()
}

impl Line {
    fn length(&self) -> f64 {
        self.nodes.windows(2).map(|w| apart(w[0].at, w[1].at)).sum()
    }

    /// The length from the first node to a spot.
    fn way(&self, spot: Spot) -> f64 {
        let step = |k: usize| apart(self.nodes[k].at, self.nodes[k + 1].at);
        (0..spot.k).map(step).sum::<f64>() + spot.t * step(spot.k)
    }

    /// The spot, or the end or the station it nearly is.
    fn snapped(&self, spot: Spot) -> Spot {
        let (way, length) = (self.way(spot), self.length());
        if way < PAST * length {
            Spot { k: 0, t: 0.0 }
        } else if way > (1.0 - PAST) * length {
            Spot {
                k: self.nodes.len() - 2,
                t: 1.0,
            }
        } else if spot.t < 1e-3 {
            Spot { t: 0.0, ..spot }
        } else if spot.t > 1.0 - 1e-3 {
            Spot { t: 1.0, ..spot }
        } else {
            spot
        }
    }

    fn is_end(&self, spot: Spot) -> bool {
        (spot.k == 0 && spot.t == 0.0) || (spot.k + 2 == self.nodes.len() && spot.t == 1.0)
    }

    fn at(&self, spot: Spot) -> Flat {
        let (a, b) = (self.nodes[spot.k].at, self.nodes[spot.k + 1].at);
        [0, 1].map(|k| a[k] + spot.t * (b[k] - a[k]))
    }

    /// The x of the leading edge at a spot, and the chord.
    fn chord(&self, spot: Spot) -> (f64, f64) {
        let (a, b) = (&self.nodes[spot.k], &self.nodes[spot.k + 1]);
        let mix = |p: f64, q: f64| p + spot.t * (q - p);
        (mix(a.leading, b.leading), mix(a.chord, b.chord))
    }

    /// The directions the line goes in from a spot.
    fn ways(&self, spot: Spot) -> Vec<Flat> {
        let Spot { k, t } = spot;
        // The nodes before and after it.
        let before = if t > 0.0 { Some(k) } else { k.checked_sub(1) };
        let after = if t < 1.0 { k + 1 } else { k + 2 };
        let from = self.at(spot);
        [before, Some(after)]
            .into_iter()
            .flatten()
            .filter_map(|n| self.nodes.get(n))
            .map(|n| toward(from, n.at))
            .collect()
    }

    /// The share of the way from the surface's first station to its last.
    fn place(&self, spot: Spot, surface: &Surface) -> f64 {
        let stations = &surface.stations;
        let flat = |i: usize| [stations[i].leading[1], stations[i].leading[2]];
        let way = |i: usize| (0..i).map(|k| apart(flat(k), flat(k + 1))).sum::<f64>();
        let [a, b] = [spot.k, spot.k + 1].map(|n| way(self.nodes[n].station));
        (a + spot.t * (b - a)) / way(stations.len() - 1)
    }

    /// Moves the end at a spot so that its line, twisted as it is, ends at
    /// `point`.
    fn bring(&self, spot: Spot, point: Flat, surface: &mut Surface) {
        let node = &self.nodes[if spot.t > 0.0 { spot.k + 1 } else { spot.k }];
        let mut y = point[0] - node.at[0] + node.flat[0];
        let z = point[1] - node.at[1] + node.flat[1];
        if node.mirrored {
            y = -y;
        }
        let leading: &mut Vec3 = &mut surface.stations[node.station].leading;
        *leading = [leading[0], y, z];
    }
}

fn apart(a: Flat, b: Flat) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The unit direction from `a` to `b`; zero where they are the same.
fn toward(a: Flat, b: Flat) -> Flat {
    let length = apart(a, b);
    if length > 0.0 {
        [(b[0] - a[0]) / length, (b[1] - a[1]) / length]
    } else {
        [0.0; 2]
    }
}

/// The shares of the way along two pieces of line where they are closest,
/// and how far apart they are there.
fn closest(a: [Flat; 2], b: [Flat; 2]) -> (f64, f64, f64) {
    let d = |p: Flat, q: Flat| [q[0] - p[0], q[1] - p[1]];
    let turn = |p: Flat, q: Flat| p[0] * q[1] - p[1] * q[0];
    let (u, v, w) = (d(a[0], a[1]), d(b[0], b[1]), d(a[0], b[0]));
    let across = turn(u, v);
    if across.abs() > 1e-9 * apart(a[0], a[1]) * apart(b[0], b[1]) {
        let (s, t) = (turn(w, v) / across, turn(w, u) / across);
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            return (s, t, 0.0);
        }
    }
    // Else at an end of one of them.
    let onto = |p: Flat, line: [Flat; 2]| {
        let (along, to) = (d(line[0], line[1]), d(line[0], p));
        let square = along[0] * along[0] + along[1] * along[1];
        let t = if square > 0.0 {
            ((along[0] * to[0] + along[1] * to[1]) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let foot = [line[0][0] + t * along[0], line[0][1] + t * along[1]];
        (t, apart(p, foot))
    };
    let mut best = (0.0, 0.0, f64::INFINITY);
    for (end, share) in [(0, 0.0), (1, 1.0)] {
        let (t, gap) = onto(a[end], b);
        if gap < best.2 {
            best = (share, t, gap);
        }
        let (s, gap) = onto(b[end], a);
        if gap < best.2 {
            best = (s, share, gap);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::Role;

    fn surface(role: Role, ends: [Vec3; 2], chord: f64, twist: f64) -> Surface {
        Surface {
            name: "Surface".to_owned(),
            role,
            stations: ends
                .map(|leading| Station {
                    leading,
                    chord,
                    twist,
                    section: 0,
                })
                .to_vec(),
            mirrored: role != Role::Fin,
        }
    }

    fn tail(twist: f64) -> Surface {
        let ends = [[0.8, 0.0, 0.0], [0.8, 0.25, 0.0]];
        surface(Role::Tailplane, ends, 0.12, twist)
    }

    fn fin(from: f64, to: f64) -> Surface {
        surface(Role::Fin, [[0.8, 0.0, from], [0.84, 0.0, to]], 0.12, 0.0)
    }

    #[test]
    fn a_fin_just_over_a_twisted_tailplane_stands_on_it() {
        let twist = 0.05_f64;
        let found = Junctions::of(&[tail(twist), fin(0.008, 0.18)]);
        assert!(found.joins(0, 1) && found.joins(1, 0));
        assert_eq!(found.places, vec![vec![0.0], vec![]]);
        let root = found.surfaces[1].stations[0].leading;
        let line = -0.25 * 0.12 * twist.sin();
        assert!((root[2] - line).abs() < 1e-12 && root[1].abs() < 1e-12);
        // The strips' ends there are one point.
        let mut strips = Vec::new();
        for (i, surface) in found.surfaces.iter().enumerate() {
            let own = surface
                .strips_from(i, 12, &[], &found.places[i])
                .expect("strips");
            strips.extend(own);
        }
        found.weld(&mut strips);
        let there = |s: &Strip| {
            s.ends
                .iter()
                .filter(|e| e[1] == 0.0 && (e[2] - line).abs() < 1e-12)
                .count()
        };
        assert_eq!(strips.iter().map(there).sum::<usize>(), 3);
    }

    #[test]
    fn fins_on_the_tips_and_a_fin_through_the_tail_are_found() {
        let mut tips = fin(-0.05, 0.1);
        tips.mirrored = true;
        for station in &mut tips.stations {
            station.leading[1] = 0.25;
        }
        let found = Junctions::of(&[tail(0.0), tips]);
        assert!(found.joins(0, 1));
        assert_eq!(found.places[0], Vec::<f64>::new());
        assert_eq!(found.places[1].len(), 1);
        assert!((found.places[1][0] - 1.0 / 3.0).abs() < 1e-9);
        let found = Junctions::of(&[tail(0.0), fin(-0.05, 0.1)]);
        assert_eq!(found.places[0], vec![0.0]);
        assert!((found.places[1][0] - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn surfaces_apart_or_behind_each_other_do_not_meet() {
        // Far over the tailplane, before it, and one plane in another.
        let mut before = fin(0.0, 0.18);
        for station in &mut before.stations {
            station.leading[0] -= 0.1;
        }
        let mut wing = tail(0.0);
        wing.stations[1].leading[1] = 0.8;
        for other in [fin(0.03, 0.2), before, wing] {
            let found = Junctions::of(&[tail(0.0), other]);
            assert!(!found.joins(0, 1));
            assert!(found.places.iter().all(Vec::is_empty));
        }
    }
}
