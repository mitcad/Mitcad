// SPDX-License-Identifier: MIT
//! Walls on the body's exact faces (mitcad#8036). The mesh's rays find where
//! the walls are, and on planes and mesh bodies they are exact. On other
//! surfaces they are off by the mesh's roughness ([`Hit::slack`] bounds by how
//! much), so there the kernel measures the walls that decide something: those
//! within that roughness of a limit, and those that may be the thinnest (for
//! a map the thickest too). The others keep the mesh's value.

use std::borrow::Cow;
use std::collections::BTreeMap;

use mitcad_model_base::exchange::FacedTriangleMesh;
use mitcad_vec3::Vec3;

use super::{Cell, Hit, MAP_SPREAD, MAP_SPREAD_SHARE, ThicknessMap, WallPiece, WallRay};
use crate::kernel::{ExactWall, Kernel, KernelError, WallFace, WallFound, WallMeasure, WallProbe};
use crate::measure_axes::inverse_orthogonal;
use crate::monitor::Cancelled;
use crate::transform::Transform;

/// The most rays the kernel is asked for between two looks at the cancel
/// request, and the fewest while looking for the thinnest wall.
const MOST_AT_ONCE: usize = 4096;
const FEWEST_AT_ONCE: usize = 64;

/// Why walls were not measured.
#[derive(Debug, Clone, PartialEq)]
pub enum WallError {
    Cancelled,
    /// The kernel could not measure them, in words.
    Unmeasured(String),
}

impl From<Cancelled> for WallError {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

impl From<KernelError> for WallError {
    fn from(error: KernelError) -> Self {
        Self::Unmeasured(error.to_string())
    }
}

/// A piece of a triangle with the ray of its centroid, none where that
/// measured no wall.
pub(super) type Sample = (Cell, Option<Hit>);
/// A triangle's.
pub(super) type Samples = Vec<Sample>;

/// The exact faces behind a body's mesh.
pub struct ExactFaces<'a> {
    /// Each triangle's face.
    faces: &'a [u32],
    kinds: Vec<WallFace>,
    /// The mesh's, mm.
    pub(super) deviation: f64,
    /// Where the mesh analysed has the body, and back.
    placement: Transform,
    back: Transform,
    measure: Box<dyn WallMeasure>,
}

/// The thinnest and the thickest wall known so far.
pub(super) struct Span {
    pub least: f64,
    pub most: f64,
}

impl Span {
    pub fn new() -> Self {
        Self {
            least: f64::INFINITY,
            most: f64::NEG_INFINITY,
        }
    }

    fn add(&mut self, wall: f64) {
        self.least = self.least.min(wall);
        self.most = self.most.max(wall);
    }
}

/// Which walls are to be exact, besides the thinnest.
pub(super) struct Wanted {
    /// Those this near a limit that the mesh cannot tell the side.
    pub limit: f64,
    /// Every one under the limit.
    pub every_thin: bool,
    /// The thickest.
    pub thickest: bool,
}

/// How far walls that belong together may differ, mm.
fn spread(wall: f64) -> f64 {
    MAP_SPREAD.max(MAP_SPREAD_SHARE * wall)
}

impl<'a> ExactFaces<'a> {
    /// The exact faces of `shape`, whose mesh within `deviation` (mm) is
    /// `faced`, for the walls of that mesh placed by `placement`; with
    /// `outside` for the slots round it.
    pub fn of<K: Kernel>(
        kernel: &K,
        shape: &K::Shape,
        faced: &'a FacedTriangleMesh,
        deviation: f64,
        placement: &Transform,
        outside: bool,
    ) -> Result<Self, KernelError> {
        let measure = kernel.wall_measure(shape, outside)?;
        let kinds = measure.faces();
        let known = |face: &u32| (*face as usize) < kinds.len();
        if faced.faces.len() != faced.mesh.triangles.len() || !faced.faces.iter().all(known) {
            return Err(KernelError::failed("a mesh of other faces than the body's"));
        }
        Ok(Self {
            faces: &faced.faces,
            kinds,
            deviation,
            placement: *placement,
            back: inverse_orthogonal(placement),
            measure,
        })
    }

    pub(super) fn kind(&self, triangle: usize) -> WallFace {
        self.kinds[self.faces[triangle] as usize]
    }

    fn probe(&self, start: usize, from: Vec3, exit: usize, to: Vec3, within: f64) -> WallProbe {
        WallProbe {
            from: self.back.apply_point(from),
            face: self.faces[start] as usize,
            to: self.back.apply_point(to),
            exit: self.faces[exit] as usize,
            within,
        }
    }

    /// Where the design has a wall measured in the body's own coordinates.
    fn placed(&self, wall: &ExactWall) -> ExactWall {
        ExactWall {
            distance: wall.distance,
            from: self.placement.apply_point(wall.from),
            to: self.placement.apply_point(wall.to),
        }
    }

    /// The walls at `probes`, none where there is none.
    fn walls(&self, probes: &[WallProbe]) -> Result<Vec<Option<ExactWall>>, WallError> {
        let found = self.measure.walls(probes)?;
        let missed = found.iter().filter(|w| **w == WallFound::Missed).count();
        if missed > 0 || found.len() != probes.len() {
            return Err(WallError::Unmeasured(
                "the wall thickness could not be measured on the body's faces everywhere"
                    .to_owned(),
            ));
        }
        Ok(found
            .iter()
            .map(|wall| match wall {
                WallFound::Wall(wall) => Some(self.placed(wall)),
                WallFound::NoWall | WallFound::Missed => None,
            })
            .collect())
    }

    /// Measures the samples `at` (triangle and number).
    fn measure(
        &self,
        samples: &mut [Samples],
        at: &[(usize, usize)],
        span: &mut Span,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), WallError> {
        for part in at.chunks(MOST_AT_ONCE) {
            if cancelled() {
                return Err(WallError::Cancelled);
            }
            let (places, probes): (Vec<(usize, usize)>, Vec<WallProbe>) = part
                .iter()
                .filter_map(|&(t, i)| {
                    let hit = samples[t][i].1?;
                    let probe = self.probe(t, hit.from, hit.triangle, hit.to, hit.slack);
                    Some(((t, i), probe))
                })
                .unzip();
            for ((t, i), wall) in places.into_iter().zip(self.walls(&probes)?) {
                let sample = &mut samples[t][i].1;
                *sample = sample.zip(wall).map(|(hit, wall)| {
                    span.add(wall.distance);
                    hit.measured(&wall)
                });
            }
        }
        Ok(())
    }

    /// Makes exact what is wanted of the samples: afterwards the thinnest of
    /// them all is, and the thickest with [`Wanted::thickest`].
    pub(super) fn settle(
        &self,
        samples: &mut [Samples],
        wanted: &Wanted,
        span: &mut Span,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), WallError> {
        let mut decided_here = Vec::new();
        let mut rest = Vec::new();
        for (t, of) in samples.iter().enumerate() {
            for (i, (_, hit)) in of.iter().enumerate() {
                let Some(hit) = hit else { continue };
                if hit.slack == 0.0 {
                    span.add(hit.distance);
                } else if (hit.distance - wanted.limit).abs() <= hit.slack
                    || (wanted.every_thin && hit.distance <= wanted.limit)
                {
                    decided_here.push((t, i));
                } else {
                    rest.push((t, i));
                }
            }
        }
        self.measure(samples, &decided_here, span, cancelled)?;
        // A little past the thinnest: a wall is thinnest between samples.
        let rest = self.settle_end(
            samples,
            rest,
            |hit| hit.distance - hit.slack,
            |span| span.least + spread(span.least),
            span,
            cancelled,
        )?;
        if wanted.thickest {
            self.settle_end(
                samples,
                rest,
                |hit| -hit.distance - hit.slack,
                |span| -span.most,
                span,
                cancelled,
            )?;
        }
        Ok(())
    }

    /// Measures the samples `at` from the end on where `least` (the least a
    /// sample may turn out to be) is smallest, until no other can come before
    /// what is `known`; the samples not measured.
    fn settle_end(
        &self,
        samples: &mut [Samples],
        at: Vec<(usize, usize)>,
        least: fn(&Hit) -> f64,
        known: fn(&Span) -> f64,
        span: &mut Span,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<(usize, usize)>, WallError> {
        let mut order: Vec<(f64, (usize, usize))> = at
            .into_iter()
            .filter_map(|(t, i)| Some((least(&samples[t][i].1?), (t, i))))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut done = 0;
        let mut at_once = FEWEST_AT_ONCE;
        loop {
            let limit = known(span);
            let part: Vec<(usize, usize)> = order[done..]
                .iter()
                .take(at_once)
                .take_while(|(least, _)| *least < limit)
                .map(|(_, at)| *at)
                .collect();
            if part.is_empty() {
                return Ok(order[done..].iter().map(|(_, at)| *at).collect());
            }
            self.measure(samples, &part, span, cancelled)?;
            done += part.len();
            at_once = (2 * at_once).min(MOST_AT_ONCE);
        }
    }

    /// Between samples an uneven wall may be thinner than at each: the
    /// thinnest measured sample of every two faces goes to the least distance
    /// between them within `reach` of it (of a triangle and its number of
    /// samples, mm). Only for samples that may lead to the thinnest wall, or
    /// with [`Wanted::every_thin`] to one under the limit.
    pub(super) fn narrow(
        &self,
        samples: &mut [Samples],
        wanted: &Wanted,
        reach: &dyn Fn(usize, usize) -> f64,
        span: &mut Span,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), WallError> {
        let mut within = span.least + spread(span.least);
        if wanted.every_thin {
            within = within.max(wanted.limit + spread(wanted.limit));
        }
        let mut thinnest: BTreeMap<(u32, u32), (f64, usize, usize)> = BTreeMap::new();
        for (t, of) in samples.iter().enumerate() {
            for (i, (_, hit)) in of.iter().enumerate() {
                let Some(hit) = hit else { continue };
                if hit.slack > 0.0
                    || hit.distance > within
                    || (self.kind(t) != WallFace::Curved
                        && self.kind(hit.triangle) != WallFace::Curved)
                {
                    continue;
                }
                let pair = (self.faces[t], self.faces[hit.triangle]);
                let best = thinnest.entry(pair).or_insert((hit.distance, t, i));
                if hit.distance < best.0 {
                    *best = (hit.distance, t, i);
                }
            }
        }
        let places: Vec<(usize, usize)> = thinnest.values().map(|&(_, t, i)| (t, i)).collect();
        for part in places.chunks(MOST_AT_ONCE) {
            if cancelled() {
                return Err(WallError::Cancelled);
            }
            let (places, probes): (Vec<(usize, usize)>, Vec<WallProbe>) = part
                .iter()
                .filter_map(|&(t, i)| {
                    let hit = samples[t][i].1?;
                    let reach = reach(t, samples[t].len());
                    Some(((t, i), self.probe(t, hit.from, hit.triangle, hit.to, reach)))
                })
                .unzip();
            for ((t, i), wall) in places.into_iter().zip(self.measure.narrowest(&probes)?) {
                if let (Some(hit), Some(wall)) = (&mut samples[t][i].1, wall)
                    && wall.distance < hit.distance
                {
                    *hit = hit.measured(&self.placed(&wall));
                    span.add(hit.distance);
                }
            }
        }
        Ok(())
    }
}

/// The map with the walls exact that the mesh cannot tell from `maximum`
/// (mm), so that a wall as thick as the maximum is not over it.
pub fn settled_at_maximum<'m>(
    map: &'m ThicknessMap,
    maximum: f64,
    exact: &ExactFaces<'_>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Cow<'m, ThicknessMap>, WallError> {
    let near = |piece: &WallPiece| {
        piece
            .ray
            .is_some_and(|ray| ray.slack > 0.0 && (ray.distance - maximum).abs() <= ray.slack)
    };
    let places: Vec<usize> = (0..map.pieces.len())
        .filter(|&i| near(&map.pieces[i]))
        .collect();
    if places.is_empty() {
        return Ok(Cow::Borrowed(map));
    }
    let mut settled = map.clone();
    for part in places.chunks(MOST_AT_ONCE) {
        if cancelled() {
            return Err(WallError::Cancelled);
        }
        let probes: Vec<WallProbe> = part
            .iter()
            .filter_map(|&i| {
                let piece = &map.pieces[i];
                let ray = piece.ray?;
                Some(exact.probe(piece.triangle, ray.from, ray.exit, ray.to, ray.slack))
            })
            .collect();
        for (&i, wall) in part.iter().zip(exact.walls(&probes)?) {
            let ray = &mut settled.pieces[i].ray;
            *ray = ray.zip(wall).map(|(ray, wall)| WallRay {
                distance: wall.distance,
                from: wall.from,
                to: wall.to,
                exit: ray.exit,
                slack: 0.0,
            });
        }
    }
    Ok(Cow::Owned(settled))
}
