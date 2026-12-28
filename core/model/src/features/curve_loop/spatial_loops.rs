// SPDX-License-Identifier: MIT
//! The closed flat profiles that a 3D sketch's curves bound out of its
//! sketch plane (mitcad#7383): what the application offers a click inside
//! as a profile of curves ([`ProfileCurves`], mitcad#4223), beside the
//! regions in the sketch plane, which stay the sketch's own.
//!
//! The curves that take part are the sketch's own: construction curves and
//! reference curves bound nothing, so an outline made of them, or one that
//! needs one of them to close, is no profile. Curves join where their ends
//! meet or where an end lies on another curve, in space: two curves that
//! only cross on the screen do not meet.
//!
//! - Each plane that two joined straight curves span, or that a bent curve
//!   lies in, is looked at once, with all the curves that lie in it whole.
//! - The areas those curves bound there are found as a planar sketch's
//!   regions are ([`crate::sketch::regions`]): a loop inside another is its
//!   hole, two loops that share a curve are two areas.
//! - Each area is then read as the features read it
//!   ([`super::profile_regions`]) from the curves that bound it, with the
//!   portion to keep of a curve that another one ends on. Only an area that
//!   comes out the same, alone, is a profile: what is offered is what the
//!   feature takes, in the same frame and with the same names.
//! - Curves that cross between their ends are not cut there. Where a loop
//!   crosses another one, each is a profile by itself, with the holes that
//!   lie in it whole.

use std::collections::BTreeSet;

use mitcad_vec3::{cross, distance, dot, norm, sub, unit};

use super::{
    CurvePortion, Nodes, Piece, ProfileCurves, cut_at_joins, frame_in_plane, interior_parameter,
    link_pieces, nodes, path, plane_regions, plane_tolerance, tolerance_of,
};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::Curve3;
use crate::profile::{ProfileRegion, SegmentGeometry, SketchFrame};
use crate::sketch::project::{Projected, project};
use crate::sketch::regions::{RegionCurve, regions};
use crate::sketch::spatial::SpatialSketchOutput;
use crate::sweeps::PathCurve;
use crate::topo::{CurveId, RegionKey};

/// A closed flat profile of a 3D sketch out of its sketch plane.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialLoop {
    /// Its name among the sketch's profiles, made of its outer loop's
    /// curves as a region's in the sketch plane is.
    pub key: RegionKey,
    /// The profile of curves a feature takes it by.
    pub curves: ProfileCurves,
    /// The plane it lies in, in the sketch's component's coordinates, as
    /// the feature finds it: its normal is the way an extrusion goes.
    pub frame: SketchFrame,
    /// Its area in `frame` as the feature reads it: the outer loop, then
    /// its holes. (Its key does not tell two areas of the same curves
    /// apart, such as the two sides of a chord across a circle.)
    pub region: ProfileRegion,
}

/// The profiles of the evaluated 3D sketch `sketch` out of its sketch
/// plane, in the order of their curves' ids; none when it did not solve.
/// `in_plane` are its curves in the sketch plane, whose areas are the
/// sketch's own regions.
pub fn spatial_loops(
    sketch: FeatureUid,
    output: &SpatialSketchOutput,
    in_plane: &BTreeSet<EntityUid>,
) -> Vec<SpatialLoop> {
    match reader(sketch, output) {
        Some(reader) => reader.loops(in_plane),
        None => Vec::new(),
    }
}

/// Those of `loops` (the sketch's, [`spatial_loops`]) that the profile of
/// curves `entries` takes now, for a panel that shows an edited feature's
/// profile; none when it takes anything else: curves of several sketches,
/// chained ones, an area in the sketch plane, or curves that make no
/// profile.
pub fn loops_taken(
    output: &SpatialSketchOutput,
    loops: &[SpatialLoop],
    entries: &[ProfileCurves],
) -> Vec<SpatialLoop> {
    let [entry] = entries else {
        return Vec::new();
    };
    if entry.chain {
        return Vec::new();
    }
    let Some((_, areas)) = reader(entry.sketch, output).and_then(|r| r.read(entry)) else {
        return Vec::new();
    };
    areas
        .iter()
        .map(|area| {
            loops
                .iter()
                .find(|l| l.region.key == area.key && same_area(&l.region, area))
                .cloned()
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// Whether two areas in one frame are the same, by their size and middle.
fn same_area(a: &ProfileRegion, b: &ProfileRegion) -> bool {
    let ((size_a, at_a), (size_b, at_b)) = (a.area_and_centre(), b.area_and_centre());
    let size = size_a.abs().max(size_b.abs());
    (size_a - size_b).abs() <= 1e-6 * size
        && (at_a[0] - at_b[0]).hypot(at_a[1] - at_b[1]) <= 1e-5 * size.sqrt() + 1e-9
}

/// The [`Reader`] of a solved 3D sketch's own curves; None for one that did
/// not solve.
fn reader(sketch: FeatureUid, output: &SpatialSketchOutput) -> Option<Reader> {
    let frame = output.frame.filter(|_| output.is_solved())?;
    let curves = output
        .curves
        .values()
        .filter(|c| !c.construction && !c.is_reference())
        .filter_map(|c| Some((c.id, output.curve(c.id)?)));
    Some(Reader::new(sketch, frame, curves))
}

/// What a curve says of the planes it can lie in.
enum Bent {
    /// Straight, along this way (not a unit vector: as long as the curve).
    Straight([f64; 3]),
    /// Bent, in the plane square to the normal through the point if it
    /// lies in one.
    Flat([f64; 3], [f64; 3]),
}

/// A plane that curves say: its unit normal, a point of it, and those
/// curves.
type Said = ([f64; 3], [f64; 3], Vec<usize>);

/// A plane looked at: its unit normal, a point of it, and the curves that
/// lie in it.
struct Plane {
    normal: [f64; 3],
    point: [f64; 3],
    members: Vec<usize>,
}

/// A 3D sketch's own curves, where they join, and what is read of them.
struct Reader {
    sketch: FeatureUid,
    frame: SketchFrame,
    ids: Vec<EntityUid>,
    pieces: Vec<Piece>,
    /// Each curve's sampled points.
    samples: Vec<Vec<[f64; 3]>>,
    /// The curves that join, each pair once, the lower index first.
    touches: BTreeSet<(usize, usize)>,
    /// The curves another one ends on, between their ends.
    cut: BTreeSet<usize>,
    /// The curves that can be part of a loop: closed, or joined to others
    /// at two places.
    alive: Vec<bool>,
    /// How far a curve may lie off a plane, as the features allow.
    tolerance: f64,
}

impl Reader {
    fn new(
        sketch: FeatureUid,
        frame: SketchFrame,
        curves: impl Iterator<Item = (EntityUid, Curve3)>,
    ) -> Self {
        let mut ids = Vec::new();
        let mut pieces = Vec::new();
        for (id, curve) in curves {
            // Neither bounds a profile.
            if matches!(curve, Curve3::Point(_) | Curve3::Helix { .. }) {
                continue;
            }
            ids.push(id);
            pieces.push(Piece {
                entry: 0,
                curve: PathCurve {
                    name: id.curve_name(),
                    curve,
                },
            });
        }
        let samples: Vec<Vec<[f64; 3]>> = pieces
            .iter()
            .map(|p| path::samples(&p.curve.curve))
            .collect();
        let tolerance = plane_tolerance(&samples);
        let mut reader = Self {
            sketch,
            frame,
            ids,
            alive: vec![true; pieces.len()],
            pieces,
            samples,
            touches: BTreeSet::new(),
            cut: BTreeSet::new(),
            tolerance,
        };
        reader.join();
        reader
    }

    /// Finds where the curves join and which of them can be part of a loop.
    fn join(&mut self) {
        let near = tolerance_of(&self.pieces);
        let Nodes { links, points, .. } = nodes(&self.pieces, &self.alive, near);
        let mut at: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
        for (i, link) in links.iter().enumerate() {
            if let Some((a, b)) = link {
                at[*a].push(i);
                if a != b {
                    at[*b].push(i);
                }
            }
        }
        // Each curve's joins: where, and with which other curve.
        let mut joins: Vec<Vec<([f64; 3], usize)>> = vec![Vec::new(); self.pieces.len()];
        let mut touches = BTreeSet::new();
        let mut join = |i: usize, j: usize, p: [f64; 3]| {
            joins[i].push((p, j));
            joins[j].push((p, i));
            touches.insert((i.min(j), i.max(j)));
        };
        for (point, meeting) in points.iter().zip(&at) {
            for (k, i) in meeting.iter().enumerate() {
                for j in &meeting[k + 1..] {
                    join(*i, *j, *point);
                }
            }
            // A free end that lies on another curve.
            if let [owner] = meeting.as_slice() {
                for (j, piece) in self.pieces.iter().enumerate() {
                    if j != *owner
                        && in_box(&self.samples[j], *point, near)
                        && interior_parameter(&piece.curve.curve, *point, near).is_some()
                    {
                        join(*owner, j, *point);
                        self.cut.insert(j);
                    }
                }
            }
        }
        self.touches = touches;
        // An open curve joined at fewer than two places leads nowhere, nor
        // does then what is joined to it alone.
        loop {
            let mut changed = false;
            for (i, link) in links.iter().enumerate() {
                if !self.alive[i] || link.is_none() {
                    continue;
                }
                let mut places: Vec<[f64; 3]> = Vec::new();
                for (p, j) in &joins[i] {
                    if self.alive[*j] && places.iter().all(|q| distance(*q, *p) > near) {
                        places.push(*p);
                    }
                }
                if places.len() < 2 {
                    self.alive[i] = false;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// What curve `i` says of the planes it can lie in.
    fn bent(&self, i: usize) -> Option<Bent> {
        let poles = match &self.pieces[i].curve.curve {
            Curve3::Line { start, end } => return Some(Bent::Straight(sub(*end, *start))),
            Curve3::Conic { center, normal, .. } => return Some(Bent::Flat(*normal, *center)),
            Curve3::BSpline { poles, .. } => poles,
            Curve3::Point(_) | Curve3::Helix { .. } => return None,
        };
        let first = *poles.first()?;
        let farthest = |of: &dyn Fn([f64; 3]) -> f64| {
            poles
                .iter()
                .copied()
                .max_by(|a, b| of(*a).total_cmp(&of(*b)))
        };
        let along = sub(farthest(&|p| distance(p, first))?, first);
        let way = unit(along)?;
        let aside = farthest(&|p| norm(cross(way, sub(p, first))))?;
        let normal = cross(way, sub(aside, first));
        Some(if norm(normal) <= self.tolerance {
            Bent::Straight(along)
        } else {
            Bent::Flat(normal, first)
        })
    }

    /// The planes to look at, each once.
    fn planes(&self) -> Vec<Plane> {
        let bent: Vec<Option<Bent>> = (0..self.pieces.len())
            .map(|i| self.alive[i].then(|| self.bent(i)).flatten())
            .collect();
        // The plane of a bent curve, then those of two straight ones, the
        // widest first, whose normal is the surest.
        let mut said: Vec<Said> = Vec::new();
        for (i, of) in bent.iter().enumerate() {
            if let Some(Bent::Flat(normal, point)) = of
                && let Some(normal) = unit(*normal)
            {
                said.push((normal, *point, vec![i]));
            }
        }
        let mut spanned: Vec<(f64, Said)> = Vec::new();
        for (i, j) in &self.touches {
            if let (Some(Bent::Straight(a)), Some(Bent::Straight(b))) = (&bent[*i], &bent[*j]) {
                let square = cross(*a, *b);
                let width = norm(square);
                if width > 1e-6 * norm(*a) * norm(*b)
                    && let Some(normal) = unit(square)
                {
                    spanned.push((width, (normal, self.samples[*i][0], vec![*i, *j])));
                }
            }
        }
        spanned.sort_by(|a, b| b.0.total_cmp(&a.0));
        said.extend(spanned.into_iter().map(|(_, plane)| plane));
        let mut planes: Vec<Plane> = Vec::new();
        for (normal, point, by) in said {
            let known = |plane: &Plane| by.iter().all(|i| plane.members.contains(i));
            if planes.iter().any(known) {
                continue;
            }
            let members: Vec<usize> = (0..self.pieces.len())
                .filter(|i| {
                    self.alive[*i]
                        && self.samples[*i]
                            .iter()
                            .all(|p| dot(sub(*p, point), normal).abs() <= self.tolerance)
                })
                .collect();
            let plane = Plane {
                normal,
                point,
                members,
            };
            // (A spline that lies in no plane is not in its own.)
            if known(&plane) {
                planes.push(plane);
            }
        }
        planes
    }

    /// The profiles, in the order of their curves' ids.
    fn loops(&self, in_plane: &BTreeSet<EntityUid>) -> Vec<SpatialLoop> {
        let own = |i: usize| in_plane.contains(&self.ids[i]);
        let mut found: Vec<SpatialLoop> = Vec::new();
        for plane in self.planes() {
            // The sketch plane's areas are the sketch's regions.
            if plane.members.iter().all(|i| own(*i)) {
                continue;
            }
            let Some(frame) = frame_in_plane(&self.frame, plane.normal, plane.point) else {
                continue;
            };
            let (whole, all) = self.areas(&frame, &plane.members);
            found.extend(whole);
            if all {
                continue;
            }
            // Loops that cross: each group of joined curves with those that
            // do not cross it.
            let groups = self.groups(&plane.members);
            let outlines: Vec<Vec<Vec<[f64; 2]>>> = groups
                .iter()
                .map(|group| group.iter().map(|i| self.outline(&frame, *i)).collect())
                .collect();
            for (k, group) in groups.iter().enumerate() {
                let mut with = group.clone();
                for (m, other) in groups.iter().enumerate() {
                    if m != k && !cross_anywhere(&outlines[k], &outlines[m]) {
                        with.extend(other);
                    }
                }
                let (alone, _) = self.areas(&frame, &with);
                for area in alone {
                    let bounded = area.region.loops.first().is_some_and(|outer| {
                        outer.segments.iter().all(|s| {
                            matches!(&s.key.curve, CurveId::Curve(id)
                                     if group.iter().any(|i| self.ids[*i] == *id))
                        })
                    });
                    if bounded && found.iter().all(|l| l.key != area.key) {
                        found.push(area);
                    }
                }
            }
        }
        found.retain(|l| !l.curves.curves.iter().all(|id| in_plane.contains(id)));
        found.sort_by(|a, b| a.curves.curves.cmp(&b.curves.curves));
        found
    }

    /// The profiles among the areas the curves `members` bound in `frame`,
    /// and whether every area is one.
    fn areas(&self, frame: &SketchFrame, members: &[usize]) -> (Vec<SpatialLoop>, bool) {
        let flat: Vec<RegionCurve> = members
            .iter()
            .filter_map(|i| {
                let curve = &self.pieces[*i].curve.curve;
                match project(std::slice::from_ref(curve), frame).pop() {
                    Some(Projected::Curve(c)) => Some(RegionCurve::new(self.ids[*i], c)),
                    _ => None,
                }
            })
            .collect();
        let areas = regions(&flat);
        let count = areas.len();
        let found: Vec<SpatialLoop> = areas
            .iter()
            .filter_map(|area| self.profile(frame, &area.profile))
            .collect();
        let all = found.len() == count;
        (found, all)
    }

    /// The area `area` of `frame` as the profile of curves the features
    /// read the same from; None when they read something else.
    fn profile(&self, frame: &SketchFrame, area: &ProfileRegion) -> Option<SpatialLoop> {
        let mut curves: Vec<EntityUid> = Vec::new();
        let mut portions: Vec<CurvePortion> = Vec::new();
        for segment in area.loops.iter().flat_map(|l| &l.segments) {
            let CurveId::Curve(id) = segment.key.curve else {
                return None;
            };
            if curves.contains(&id) {
                continue;
            }
            curves.push(id);
            if self.index(id).is_some_and(|i| self.cut.contains(&i)) {
                portions.push(CurvePortion {
                    curve: id,
                    at: frame.point(middle(&segment.geometry)),
                });
            }
        }
        // The curves whole when that gives the area, else the portions that
        // bound it.
        let whole = ProfileCurves {
            sketch: self.sketch,
            curves,
            chain: false,
            portions: Vec::new(),
        };
        let kept = ProfileCurves {
            portions,
            ..whole.clone()
        };
        let size = area.area_and_centre().0.abs();
        [whole, kept].into_iter().find_map(|entry| {
            let (frame, areas) = self.read(&entry)?;
            let [region] = <[ProfileRegion; 1]>::try_from(areas).ok()?;
            let same = (region.area_and_centre().0.abs() - size).abs() <= 1e-6 * size;
            same.then(|| SpatialLoop {
                key: area.key.clone(),
                curves: entry,
                frame,
                region,
            })
        })
    }

    /// What the features read from a profile of this sketch's curves; None
    /// when they refuse it.
    fn read(&self, entry: &ProfileCurves) -> Option<(SketchFrame, Vec<ProfileRegion>)> {
        let mut pieces = entry
            .curves
            .iter()
            .map(|id| self.index(*id).map(|i| self.pieces[i].clone()))
            .collect::<Option<Vec<_>>>()?;
        let names = [String::new()];
        let portions = std::slice::from_ref(&entry.portions);
        if let Some(cut) = cut_at_joins(pieces.clone(), portions, &names).ok()? {
            pieces = cut;
        }
        let (loops, open) = link_pieces(&pieces).ok()?;
        if loops.is_empty() || !open.is_empty() {
            return None;
        }
        let ids = pieces
            .iter()
            .map(|p| EntityUid::parse_curve(&p.curve.name).ok())
            .map(|id| id.map(CurveId::Curve))
            .collect::<Option<Vec<_>>>()?;
        plane_regions(&self.frame, true, &pieces, &names, &ids, &loops).ok()
    }

    fn index(&self, id: EntityUid) -> Option<usize> {
        self.ids.iter().position(|own| *own == id)
    }

    /// The curves `members` in groups of joined ones.
    fn groups(&self, members: &[usize]) -> Vec<Vec<usize>> {
        let mut left: Vec<usize> = members.to_vec();
        let mut groups = Vec::new();
        while let Some(first) = left.pop() {
            let mut group = vec![first];
            let mut next = 0;
            while next < group.len() {
                let i = group[next];
                next += 1;
                let (joined, others): (Vec<usize>, Vec<usize>) = left
                    .iter()
                    .copied()
                    .partition(|j| self.touches.contains(&(i.min(*j), i.max(*j))));
                group.extend(joined);
                left = others;
            }
            groups.push(group);
        }
        groups
    }

    /// Curve `i`'s sampled points in `frame`.
    fn outline(&self, frame: &SketchFrame, i: usize) -> Vec<[f64; 2]> {
        self.samples[i]
            .iter()
            .map(|p| {
                let d = sub(*p, frame.origin);
                [dot(d, frame.x_axis), dot(d, frame.y_axis)]
            })
            .collect()
    }
}

/// Whether `p` may lie on the curve sampled at `samples`: inside their box,
/// widened by what a bent curve bulges out between the samples.
fn in_box(samples: &[[f64; 3]], p: [f64; 3], near: f64) -> bool {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for q in samples {
        low = std::array::from_fn(|k| low[k].min(q[k]));
        high = std::array::from_fn(|k| high[k].max(q[k]));
    }
    let room = near + 0.05 * distance(low, high);
    (0..3).all(|k| p[k] >= low[k] - room && p[k] <= high[k] + room)
}

/// The point halfway along a segment.
fn middle(geometry: &SegmentGeometry) -> [f64; 2] {
    let points = geometry.sample();
    match points.as_slice() {
        [a, b] => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        points => points.get(points.len() / 2).copied().unwrap_or_default(),
    }
}

/// Whether a curve of one group crosses one of the other, by their sampled
/// points.
fn cross_anywhere(a: &[Vec<[f64; 2]>], b: &[Vec<[f64; 2]>]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let cross = |p: &[[f64; 2]], q: &[[f64; 2]]| {
        side(p[0], p[1], q[0]) * side(p[0], p[1], q[1]) < 0.0
            && side(q[0], q[1], p[0]) * side(q[0], q[1], p[1]) < 0.0
    };
    a.iter().any(|one| {
        b.iter().any(|other| {
            one.windows(2)
                .any(|p| other.windows(2).any(|q| cross(p, q)))
        })
    })
}

#[cfg(test)]
#[path = "spatial_loops_tests.rs"]
mod tests;
