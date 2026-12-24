// SPDX-License-Identifier: MIT
//! A closed edge that is no circle or ellipse found as a loop, wherever it
//! starts (mitcad#6120).
//!
//! The matcher ([`super::dressup_edge_match`]) knows such an edge by one
//! point only, the middle of its parameter range, which lies elsewhere on
//! the loop where the replay's edge starts at another vertex (the edge a
//! chamfer leaves round a cylindrical wall: the file's body starts it at one
//! side of the wall, the replay's a quarter turn on). The decoder gives
//! points all the way round the file's edge (`_f3d.loop_points`); the
//! replay's edge is the file's when it is closed, has its length and the two
//! lie within the import's geometric tolerance of each other all along: each
//! of the file's points from the replay's curve, and points all along the
//! replay's curve from the file's. Two edges that fit are ambiguous: none is
//! taken.

use mitcad_dump::Fingerprint;
use mitcad_f3d_design::smooth;
use mitcad_model::datum::PathParameter;
use mitcad_model::{BodyUid, Document, EdgeName, Kernel};
use mitcad_vec3::Vec3;

use super::{
    DressupEdgeFailure, EXACT, FoundEdge, ReplayEdges, dressup_edge_match, geometric_tolerance,
    note_deviation,
};
use crate::geom::{self, mm, mm3};

/// How many points of a replay edge, evenly along it, are measured from the
/// file's loop.
const REPLAY_POINTS: u32 = 128;

/// Fewest points round a loop the file's curve is told by.
const FEWEST: usize = 16;

/// The file's closed edge: the smooth curve through the points the decoder
/// gives (mm), the start again at its end, by the chord length along them.
struct FileLoop {
    params: Vec<f64>,
    points: Vec<Vec3>,
}

impl FileLoop {
    /// `None` where the fingerprint gives no loop.
    fn of(fp: &Fingerprint) -> Option<Self> {
        let given = fp.f3d.as_ref()?.loop_points.as_deref()?;
        let first = *given.first()?;
        let mut params: Vec<f64> = Vec::with_capacity(given.len() + 1);
        let mut points: Vec<Vec3> = Vec::with_capacity(given.len() + 1);
        for p in given.iter().copied().chain([first]).map(mm3) {
            let at = match (points.last(), params.last()) {
                (Some(&last), Some(&at)) => {
                    let step = geom::distance(last, p);
                    // (Two points in one place are one.)
                    if step <= 1e-9 {
                        continue;
                    }
                    at + step
                }
                _ => 0.0,
            };
            params.push(at);
            points.push(p);
        }
        (points.len() > FEWEST && points.iter().flatten().all(|x| x.is_finite()))
            .then_some(FileLoop { params, points })
    }

    /// How far (mm) a point lies from the loop, and the loop's unit
    /// direction at the place nearest to it.
    fn nearest(&self, p: Vec3) -> (f64, Option<Vec3>) {
        const CUTS: usize = 4;
        let off = |t: f64| geom::distance(smooth::point(&self.params, &self.points, t).0, p);
        let nodes: Vec<f64> = self.points.iter().map(|&q| geom::distance(q, p)).collect();
        let (mut best, mut place) = (f64::INFINITY, 0.0);
        for (&d, &t) in nodes.iter().zip(&self.params) {
            if d < best {
                (best, place) = (d, t);
            }
        }
        for (ends, range) in nodes.windows(2).zip(self.params.windows(2)) {
            let chord = range[1] - range[0];
            // (No point of the piece is farther from its nearer end.)
            if ends[0].min(ends[1]) - 1.5 * chord > best {
                continue;
            }
            let cut = |k: usize| range[0] + chord * k as f64 / CUTS as f64;
            let nearest = (0..=CUTS)
                .min_by(|&a, &b| off(cut(a)).total_cmp(&off(cut(b))))
                .unwrap_or(0);
            let (mut low, mut high) =
                (cut(nearest.saturating_sub(1)), cut((nearest + 1).min(CUTS)));
            for _ in 0..40 {
                let third = (high - low) / 3.0;
                if off(low + third) <= off(high - third) {
                    high -= third;
                } else {
                    low += third;
                }
            }
            let t = 0.5 * (low + high);
            let d = off(t);
            if d < best {
                (best, place) = (d, t);
            }
        }
        let along = smooth::point(&self.params, &self.points, place).1;
        (best, geom::unit(along))
    }

    /// Whether a replay edge, whose points `on` gives, runs along the whole
    /// loop within `tolerance`: the largest distance between the two, or the
    /// distance that was too far (infinite where the kernel gives no point).
    fn fits(&self, on: &dyn Fn(PathParameter) -> Option<Vec3>, tolerance: f64) -> Result<f64, f64> {
        let mut largest = 0.0_f64;
        let mut take = |d: f64| {
            largest = largest.max(d);
            // (Not a number is too far.)
            if d <= tolerance { Ok(()) } else { Err(d) }
        };
        // (The last point is the first again.)
        for &p in &self.points[..self.points.len() - 1] {
            let q = on(PathParameter::Near(p)).ok_or(f64::INFINITY)?;
            take(geom::distance(p, q))?;
        }
        for k in 0..REPLAY_POINTS {
            let at = (f64::from(k) + 0.5) / f64::from(REPLAY_POINTS);
            let q = on(PathParameter::Fraction(at)).ok_or(f64::INFINITY)?;
            take(self.nearest(q).0)?;
        }
        Ok(largest)
    }
}

/// The replay's edge that is the file's closed edge as a loop, among
/// `edges`; `on` gives a point of a replay edge. `None` where the
/// fingerprint gives no loop.
fn closed_edge(
    edges: &ReplayEdges,
    fp: &Fingerprint,
    on: &dyn Fn(BodyUid, &EdgeName, PathParameter) -> Option<Vec3>,
) -> Option<Result<FoundEdge, DressupEdgeFailure>> {
    let round = FileLoop::of(fp)?;
    let length = mm(fp.length?);
    let tolerance = geometric_tolerance().max(EXACT);
    let mut fitting: Vec<(usize, f64)> = Vec::new();
    for (k, (body, name, mid, _, len)) in edges.0.iter().enumerate() {
        let closed = edges
            .ends(k)
            .is_some_and(|[s, e]| geom::distance(s, e) <= 1e-6 * len.max(1.0));
        // (The length as the matcher takes it.)
        if !closed || (len - length).abs() > (1e-3 * len).max(tolerance) {
            continue;
        }
        // (Aliases of one name are one edge.)
        if fitting
            .iter()
            .any(|&(o, _)| edges.0[o].0 == *body && edges.0[o].1 == *name)
        {
            continue;
        }
        let middle = round.nearest(*mid).0;
        let fit = if middle <= tolerance {
            round.fits(&|at| on(*body, name, at), tolerance)
        } else {
            Err(middle)
        };
        if crate::tracing() {
            eprintln!(
                "import:   a closed edge as a loop: {body}/{name} length {len:.4} (the file's \
                 {length:.4}): {}",
                match fit {
                    Ok(d) => format!("the file's, {d:.2e} mm off at most"),
                    Err(d) => format!("not the file's, {d:.2e} mm off"),
                }
            );
        }
        if let Ok(off) = fit {
            fitting.push((k, off));
        }
    }
    Some(match fitting[..] {
        [] => Err(DressupEdgeFailure::MissingInReplay),
        [(k, off)] => {
            if off > EXACT {
                note_deviation(off);
            }
            let (body, name, mid, _, _) = &edges.0[k];
            Ok(FoundEdge {
                body: *body,
                name: name.clone(),
                mid: *mid,
                direction: fp
                    .f3d
                    .as_ref()
                    .and_then(|f| f.direction)
                    .and_then(|_| round.nearest(*mid).1),
                chosen_from_multiple: false,
                sliver_twin: false,
            })
        }
        _ => Err(DressupEdgeFailure::AmbiguousInReplay(
            fitting
                .iter()
                .map(|&(k, _)| (edges.0[k].0, edges.0[k].1.clone()))
                .collect(),
        )),
    })
}

/// [`dressup_edge_match`], and where it finds none, a closed edge as a loop
/// on the document's bodies.
pub(crate) fn dressup_edge_match_on<K: Kernel>(
    doc: &Document<K>,
    edges: &ReplayEdges,
    fp: &Fingerprint,
) -> Result<Vec<FoundEdge>, DressupEdgeFailure> {
    let found = dressup_edge_match(edges, fp);
    if !matches!(found, Err(DressupEdgeFailure::MissingInReplay)) {
        return found;
    }
    let on = |body: BodyUid, name: &EdgeName, at: PathParameter| {
        let shape = crate::body_scope::shape(doc, body)?;
        doc.kernel()
            .path_point(shape, std::slice::from_ref(name), at)
            .ok()
            .map(|p| p.point)
    };
    match closed_edge(edges, fp, &on) {
        Some(one) => one.map(|edge| vec![edge]),
        None => found,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_dump::FingerprintF3d;
    use std::f64::consts::{PI, TAU};

    /// The loop a cut leaves round a wall of radius 14.25: up and down once
    /// a turn, not in a plane; at `a` round the wall, `lift` higher and with
    /// a bump of `bump` near a = 2.
    #[derive(Clone, Copy)]
    struct Wall {
        lift: f64,
        bump: f64,
    }

    impl Wall {
        fn at(self, a: f64) -> Vec3 {
            let bump = self.bump * (-((a.rem_euclid(TAU) - 2.0) / 0.05).powi(2)).exp();
            [
                14.25 * a.cos(),
                14.25 * a.sin(),
                20.0 - 8.0 * a.sin() + 0.3 * (2.0 * a).cos() + self.lift + bump,
            ]
        }

        /// The length up to each of 4000 steps from `start` once round.
        fn lengths(self, start: f64) -> Vec<f64> {
            let mut sums = vec![0.0];
            for k in 0..4000 {
                let step = |k: i32| self.at(start + TAU * f64::from(k) / 4000.0);
                sums.push(sums[sums.len() - 1] + geom::distance(step(k), step(k + 1)));
            }
            sums
        }

        /// The point at `at` of the loop from `start` on, whose lengths
        /// are `sums`.
        fn point(self, start: f64, sums: &[f64], at: PathParameter) -> Option<Vec3> {
            match at {
                PathParameter::Fraction(f) => {
                    let k = sums.partition_point(|&s| s < f * sums[4000]);
                    Some(self.at(start + TAU * k as f64 / 4000.0))
                }
                PathParameter::Near(p) => {
                    let off = |a: f64| geom::distance(self.at(a), p);
                    let a = p[1].atan2(p[0]);
                    // (The nearest place is near the point's own angle.)
                    let (mut low, mut high) = (a - 0.05, a + 0.05);
                    for _ in 0..60 {
                        let third = (high - low) / 3.0;
                        if off(low + third) <= off(high - third) {
                            high -= third;
                        } else {
                            low += third;
                        }
                    }
                    Some(self.at(0.5 * (low + high)))
                }
                PathParameter::Length(_) => None,
            }
        }
    }

    fn edge(name: &str) -> EdgeName {
        name.parse().unwrap()
    }

    const FLAT: Wall = Wall {
        lift: 0.0,
        bump: 0.0,
    };

    /// The file's edge: the loop from `start` on, against the angle where
    /// `back`.
    fn file(start: f64, back: bool) -> Fingerprint {
        let sign = if back { -1.0 } else { 1.0 };
        let cm = |a: f64| FLAT.at(start + sign * a).map(|x| x / 10.0);
        let ahead = geom::sub(cm(PI + 1e-5), cm(PI - 1e-5));
        Fingerprint {
            mid_point: Some(cm(PI)),
            length: Some(FLAT.lengths(0.0)[4000] / 10.0),
            start_point: Some(Some(cm(0.0))),
            end_point: Some(Some(cm(TAU))),
            f3d: Some(FingerprintF3d {
                direction: geom::unit(ahead),
                loop_points: Some((0..128).map(|k| cm(TAU * f64::from(k) / 128.0)).collect()),
                ..FingerprintF3d::default()
            }),
            ..Fingerprint::default()
        }
    }

    /// The replay's loops, each starting a quarter turn on from the file's
    /// start at 3π/2, and what looking the file's edge up among them gives.
    fn look_up(
        loops: &[(&str, &str, Wall)],
        fp: &Fingerprint,
    ) -> Option<Result<FoundEdge, DressupEdgeFailure>> {
        let start = PI;
        let sums: Vec<Vec<f64>> = loops.iter().map(|l| l.2.lengths(start)).collect();
        let mut list = Vec::new();
        let mut ends = Vec::new();
        for ((body, name, wall), sums) in loops.iter().zip(&sums) {
            let middle = wall
                .point(start, sums, PathParameter::Fraction(0.5))
                .unwrap();
            list.push((
                body.parse().unwrap(),
                name.parse().unwrap(),
                middle,
                [0.0, 0.0, 1.0],
                sums[4000],
            ));
            ends.push(Some([wall.at(start), wall.at(start)]));
        }
        let edges = ReplayEdges(list, ends);
        // The file's middle does not tell the edge.
        assert_eq!(
            dressup_edge_match(&edges, fp).unwrap_err(),
            DressupEdgeFailure::MissingInReplay
        );
        closed_edge(&edges, fp, &|body, name, at| {
            let k = loops
                .iter()
                .position(|(b, n, _)| *b == body.to_string() && edge(n) == *name)?;
            loops[k].2.point(start, &sums[k], at)
        })
    }

    /// The reported edge: the same loop, started a quarter turn on, is the
    /// file's edge, read, with the file's direction where the replay's
    /// middle is, whichever way the file runs it.
    #[test]
    fn a_closed_edge_that_starts_elsewhere_on_its_loop_is_found() {
        let loops = [
            ("F2.b0", "E{F2:side(c1)|F19:chamfer}", FLAT),
            // The loop on the chamfer's other side, 2 mm down.
            (
                "F2.b0",
                "E{F19:chamfer|F18:side(c4)}",
                Wall {
                    lift: -2.0,
                    bump: 0.0,
                },
            ),
        ];
        for back in [false, true] {
            let found = look_up(&loops, &file(1.5 * PI, back)).unwrap().unwrap();
            assert_eq!(found.name, edge(loops[0].1));
            assert!(!found.chosen_from_multiple);
            // The replay's middle is where the angle is near 0: the file
            // runs there the way y grows, or against it.
            let d = found.direction.unwrap();
            assert!(if back { d[1] < -0.5 } else { d[1] > 0.5 }, "{d:?}");
        }
        // Without the points round it the edge is not known as a loop.
        let mut bare = file(1.5 * PI, false);
        bare.f3d.as_mut().unwrap().loop_points = None;
        assert!(look_up(&loops, &bare).is_none());
    }

    /// Two different closed edges that both fit within the tolerance are not
    /// guessed between, the nearer one neither; one of them alone, a few
    /// micrometres off, is found with its deviation.
    #[test]
    fn two_loops_that_both_fit_are_ambiguous() {
        let near = Wall {
            lift: 0.006,
            bump: 0.0,
        };
        let loops = [
            ("F2.b0", "E{F2:side(c1)|F19:chamfer}", FLAT),
            ("F2.b0", "E{F2:side(c2)|F19:chamfer}", near),
        ];
        let fp = file(1.5 * PI, false);
        let Some(Err(DressupEdgeFailure::AmbiguousInReplay(both))) = look_up(&loops, &fp) else {
            panic!("not ambiguous");
        };
        assert_eq!(both.len(), 2);
        let _ = crate::refs::take_deviation();
        let found = look_up(&loops[1..], &fp).unwrap().unwrap();
        assert_eq!(found.name, edge(loops[1].1));
        let off = crate::refs::take_deviation().unwrap();
        assert!((0.003..=0.0061).contains(&off), "{off}");
    }

    /// A loop that leaves the file's anywhere by more than the tolerance is
    /// another edge, though its length and its middle fit.
    #[test]
    fn a_loop_that_leaves_the_files_in_one_place_is_another_edge() {
        let fp = file(1.5 * PI, false);
        for wall in [
            Wall {
                lift: 0.0,
                bump: 0.05,
            },
            Wall {
                lift: 0.02,
                bump: 0.0,
            },
        ] {
            assert_eq!(
                look_up(&[("F2.b0", "E{F2:side(c1)|F19:chamfer}", wall)], &fp)
                    .unwrap()
                    .unwrap_err(),
                DressupEdgeFailure::MissingInReplay
            );
        }
    }
}
