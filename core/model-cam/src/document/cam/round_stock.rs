// SPDX-License-Identifier: MIT
//! A mill's round bar stock (GitHub #2061, docs/cam.md "Round bar stock"):
//! where the bar stands about the bodies, and whether they fit in it. The
//! rest of CAM takes the box round the bar as the stock's box and, where the
//! round shape counts (the simulation, collisions, room for a hop or a
//! tool from below), [`SetupFrame::round_bar`].
//!
//! The bodies themselves must fit, not their box: a round part as wide as
//! the bar does. Their box in the bar says so at once; else the bodies'
//! meshes are looked at, whose farthest place across the bar is at a corner
//! (a mesh lies within twice [`DEVIATION`] of its body, so what sticks out by
//! less than that, 0.01 mm, may go unseen).

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Document, SetupFrame};
use crate::cam::BarAxis;
use crate::cam::engine::stock::bar::Bar;
use crate::cam::outline::WorkFrame;
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// How closely the bodies are meshed to see whether they fit (mm).
const DEVIATION: f64 = 0.005;

/// What may stick out and still fits (mm).
const FITS: f64 = 1e-6;

/// The outlines kept at most; one more starts afresh.
const MOST_KEPT: usize = 64;

const NOT_MEASURED: &str = "A body of the setup cannot be measured against the round bar.";

type Box3 = ([f64; 3], [f64; 3]);

/// A round bar's sizes as they come to now (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RoundSizes {
    pub diameter: f64,
    pub length: f64,
    pub axis: BarAxis,
    pub top: f64,
}

/// The bodies seen along a bar's axis: the corners of the outline round
/// them, by the fingerprint of what they were found from. A setup's frame is
/// asked for with every query.
#[derive(Default)]
struct Outlines(std::sync::Mutex<Kept>);

type Kept = BTreeMap<u128, Arc<Vec<[f64; 2]>>>;

impl Outlines {
    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        match self.0.lock() {
            Ok(kept) => kept,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

impl SetupFrame {
    /// The stock when it is a round bar (work coordinates).
    pub(crate) fn round_bar(&self) -> Option<Bar> {
        self.bar.map(|axis| Bar {
            axis: axis.index(),
            min: self.stock_min,
            max: self.stock_max,
        })
    }

    /// A frame that only tells the axes.
    pub(crate) fn of_axes(axes: &WorkFrame) -> SetupFrame {
        SetupFrame {
            frame: *axes,
            stock_min: [0.0; 3],
            stock_max: [0.0; 3],
            bar: None,
            bodies_top: 0.0,
            model_box: None,
            safe_z: 0.0,
            clamp_z: None,
            nest: None,
        }
    }
}

/// The two work axes across a bar's own.
fn across(axis: BarAxis) -> [usize; 2] {
    match axis {
        BarAxis::X => [1, 2],
        BarAxis::Y => [0, 2],
        BarAxis::Z => [0, 1],
    }
}

/// A size that is needed, up to the thousandth.
fn at_least(v: f64) -> f64 {
    ((v - FITS) * 1000.0).ceil() / 1000.0 + 0.0
}

/// The corners of the convex outline round `points`.
fn outline(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let half = |points: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut out: Vec<[f64; 2]> = Vec::new();
        for p in points {
            while out.len() > 1 && turn(out[out.len() - 2], out[out.len() - 1], p) <= 0.0 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut points.iter().copied());
    out.extend(half(&mut points.iter().rev().copied()));
    out
}

/// What is wrong with a lying bar's diameter or Top Offset.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lying {
    Fits,
    /// No Top Offset is right: the least diameter that has one.
    Diameter(f64),
    TopAtLeast(f64),
    TopAtMost(f64),
}

/// Whether `points` (each how far it is from the bar's axis sideways, and
/// how deep under the bodies' top) are in a lying bar of radius `r` whose
/// top is `top` over the bodies'.
fn lying(points: &[[f64; 2]], r: f64, top: f64) -> Lying {
    if points.iter().all(|[u, d]| u.hypot(d + top - r) <= r + FITS) {
        return Lying::Fits;
    }
    // The Top Offsets at which each point is in the bar, and so all.
    let (mut least, mut most) = (0.0_f64, f64::INFINITY);
    for [u, d] in points {
        let half = if u.abs() > r + FITS {
            f64::NAN
        } else {
            (r * r - u * u).max(0.0).sqrt()
        };
        if half.is_nan() {
            (least, most) = (f64::INFINITY, f64::NEG_INFINITY);
            break;
        }
        least = least.max(r - half - d);
        most = most.min(r + half - d);
    }
    // (To a hundredth of a micrometre: a round body as wide as the bar has
    // one Top Offset.)
    if least <= most + 1e-5 {
        let most = most.max(least);
        // To the thousandth when one of those is right.
        return if top < least {
            let v = at_least(least);
            Lying::TopAtLeast(if v <= most + FITS {
                v
            } else {
                f64::midpoint(least, most)
            })
        } else {
            let v = ((most + FITS) * 1000.0).floor() / 1000.0 + 0.0;
            Lying::TopAtMost(if v >= least - FITS {
                v
            } else {
                f64::midpoint(least, most)
            })
        };
    }
    // The least circle round the points with its middle over the bar's
    // axis: the farthest point's distance is convex in the middle's height.
    let farthest = |c: f64| {
        points
            .iter()
            .map(|[u, d]| u.hypot(d - c))
            .fold(0.0, f64::max)
    };
    let depths = || points.iter().map(|p| p[1]);
    let mut lo = depths().fold(f64::INFINITY, f64::min);
    let mut hi = depths().fold(f64::NEG_INFINITY, f64::max);
    for _ in 0..200 {
        let third = (hi - lo) / 3.0;
        if farthest(lo + third) <= farthest(hi - third) {
            hi -= third;
        } else {
            lo += third;
        }
    }
    Lying::Diameter(2.0 * farthest(f64::midpoint(lo, hi)))
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamRoundStockOps<K: Kernel> {
    /// The box round the bar in `axes`, about what stands for the bodies
    /// (`stands`, their box there): centred on it across and along the bar,
    /// its top `top` over it. Refused in words when `bodies` (none: nothing
    /// to fit) are not in the bar.
    fn cam_round_box(
        &self,
        sizes: &RoundSizes,
        stands: Box3,
        bodies: &[(BodyUid, Transform)],
        axes: &WorkFrame,
    ) -> Result<Box3, String>;

    /// The corners of the outline round the bodies seen along the work axis
    /// `axis`, in the two axes across it.
    fn cam_outline_along(
        &self,
        bodies: &[(BodyUid, Transform)],
        axis: BarAxis,
        axes: &WorkFrame,
    ) -> Result<Arc<Vec<[f64; 2]>>, String>;
}

impl<K: Kernel> CamRoundStockOps<K> for Document<K> {
    fn cam_round_box(
        &self,
        sizes: &RoundSizes,
        stands: Box3,
        bodies: &[(BodyUid, Transform)],
        axes: &WorkFrame,
    ) -> Result<Box3, String> {
        let RoundSizes {
            diameter,
            length,
            axis,
            top,
        } = *sizes;
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(diameter) || !positive(length) || !top.is_finite() {
            return Err("The round bar's Diameter and Length must be more than zero.".to_owned());
        }
        if top < -1e-9 {
            return Err(super::TOP_OFFSET_BELOW.to_owned());
        }
        let (lo, hi) = stands;
        let r = diameter / 2.0;
        let along = axis.index();
        let upright = axis == BarAxis::Z;
        let size: [f64; 3] = std::array::from_fn(|k| if k == along { length } else { diameter });
        let mid: [f64; 3] = std::array::from_fn(|k| f64::midpoint(lo[k], hi[k]));
        let stock_top = hi[2] + top;
        let found = (
            [
                mid[0] - size[0] / 2.0,
                mid[1] - size[1] / 2.0,
                stock_top - size[2],
            ],
            [mid[0] + size[0] / 2.0, mid[1] + size[1] / 2.0, stock_top],
        );
        if bodies.is_empty() {
            return Ok(found);
        }
        let long = hi[along] - lo[along] + if upright { top } else { 0.0 };
        let longer = (length + FITS < long).then(|| at_least(long));
        // Across the bar, from its axis: the box's corners, or the bodies'
        // own when the box sticks out.
        let [a, b] = across(axis);
        let from_axis = |p: &[f64; 2]| {
            if upright {
                [p[0] - mid[a], p[1] - mid[b]]
            } else {
                [p[0] - mid[a], hi[2] - p[1]]
            }
        };
        let fits = |points: &[[f64; 2]]| -> Lying {
            let points: Vec<[f64; 2]> = points.iter().map(from_axis).collect();
            if !upright {
                return lying(&points, r, top);
            }
            let wide = points.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
            if wide <= r + FITS {
                Lying::Fits
            } else {
                Lying::Diameter(2.0 * wide)
            }
        };
        let corners = [
            [lo[a], lo[b]],
            [hi[a], lo[b]],
            [hi[a], hi[b]],
            [lo[a], hi[b]],
        ];
        let across = match fits(&corners) {
            Lying::Fits => Lying::Fits,
            _ => fits(&self.cam_outline_along(bodies, axis, axes)?),
        };
        match (across, longer) {
            (Lying::Fits, None) => Ok(found),
            (Lying::Diameter(wide), Some(long)) => Err(format!(
                "The bodies do not fit in the round bar: it needs a Diameter of at least {} mm and a Length of at least {long} mm.",
                at_least(wide)
            )),
            (Lying::Diameter(wide), None) => Err(format!(
                "The bodies do not fit in the round bar: it needs a Diameter of at least {} mm.",
                at_least(wide)
            )),
            (_, Some(long)) => Err(format!(
                "The bodies do not fit in the round bar: it needs a Length of at least {long} mm."
            )),
            (Lying::TopAtLeast(v), None) => Err(format!(
                "The bodies stick out of the round bar: it needs a Top Offset of at least {v} mm."
            )),
            (Lying::TopAtMost(v), None) => Err(format!(
                "The bodies stick out of the round bar: it needs a Top Offset of at most {v} mm."
            )),
        }
    }

    fn cam_outline_along(
        &self,
        bodies: &[(BodyUid, Transform)],
        axis: BarAxis,
        axes: &WorkFrame,
    ) -> Result<Arc<Vec<[f64; 2]>>, String> {
        let mut print = Fingerprint::new("mitcad-cam-round-bar");
        print.u128(axis.index() as u128);
        for c in [axes.x, axes.y, axes.z].iter().flatten() {
            print.f64(*c);
        }
        for (body, placement) in bodies {
            print.option(self.body_version(*body), |f, v| {
                f.u128(v);
            });
            for c in placement
                .linear
                .iter()
                .flatten()
                .chain(&placement.translation)
            {
                print.f64(*c);
            }
        }
        let print = print.finish();
        let kept = self.side_cache::<Outlines>();
        if let Some(found) = kept.lock().get(&print) {
            return Ok(found.clone());
        }
        let mesh = self
            .cam_part_mesh(bodies, &SetupFrame::of_axes(axes), DEVIATION)
            .map_err(|_| NOT_MEASURED.to_owned())?;
        let [a, b] = across(axis);
        let found = Arc::new(outline(
            mesh.vertices.iter().map(|p| [p[a], p[b]]).collect(),
        ));
        if found.is_empty() {
            return Err(NOT_MEASURED.to_owned());
        }
        let mut kept = kept.lock();
        if kept.len() >= MOST_KEPT {
            kept.clear();
        }
        kept.insert(print, found.clone());
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lying_bar_says_which_size_or_top_offset_the_bodies_need() {
        // A block 30 wide and 40 high: the least bar is 50 across, its top
        // 5 over the block's.
        let block = [[-15.0, 0.0], [15.0, 0.0], [15.0, 40.0], [-15.0, 40.0]];
        assert_eq!(lying(&block, 25.0, 5.0), Lying::Fits);
        assert_eq!(lying(&block, 25.0, 0.0), Lying::TopAtLeast(5.0));
        assert_eq!(lying(&block, 25.0, 6.0), Lying::TopAtMost(5.0));
        let Lying::Diameter(least) = lying(&block, 24.0, 5.0) else {
            panic!("48 across holds no 30 x 40");
        };
        assert!((least - 50.0).abs() < 1e-6, "{least}");
        // A larger bar holds it at a range of Top Offsets.
        assert_eq!(lying(&block, 39.0, 3.0), Lying::Fits);
        assert_eq!(lying(&block, 39.0, 2.0), Lying::TopAtLeast(3.0));
        assert_eq!(lying(&block, 39.0, 36.0), Lying::TopAtMost(35.0));
        // A round body as wide as the bar fits flush, and only so.
        let round: Vec<[f64; 2]> = (0..360)
            .map(|k| f64::from(k).to_radians().sin_cos())
            .map(|(sin, cos)| [25.0 * sin, 25.0 - 25.0 * cos])
            .collect();
        assert_eq!(lying(&round, 25.0, 0.0), Lying::Fits);
        let Lying::TopAtMost(most) = lying(&round, 25.0, 1.0) else {
            panic!("a flush part does not go 1 deep");
        };
        assert!(most.abs() < 1e-3, "{most}");
    }
}
