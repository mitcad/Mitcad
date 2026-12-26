// SPDX-License-Identifier: MIT
//! Extruded straight-sided profiles measured exactly (mitcad#6562,
//! `MockKernel::prism_profiles`): a mock shape is otherwise its bounds, and a
//! section open at a seam (a rolled tube's) is not its bounds.

use mitcad_model_base::datum::{CurveGeometry, SurfacePoint};
use mitcad_model_base::kernel::ExtrudeSpec;
use mitcad_model_base::profile::{SegmentGeometry, SketchFrame};
use mitcad_model_base::topo::{EdgeName, FaceName};
use mitcad_vec3::{add_scaled, dot, sub, unit};

type P2 = [f64; 2];
type V3 = [f64; 3];

/// One region of straight lines without holes, extruded.
#[derive(Debug, Clone, PartialEq)]
pub struct MockPrism {
    frame: SketchFrame,
    direction: V3,
    /// Along the direction from the sketch plane, the lesser first.
    from: f64,
    to: f64,
    /// Its sides with their two corners, counter-clockwise round the region.
    sides: Vec<(FaceName, P2, P2)>,
    /// The caps at `from` and `to`.
    caps: [FaceName; 2],
}

impl MockPrism {
    /// The prism an extrusion of one region makes; None for a region with
    /// holes or curved segments, or several regions.
    pub(crate) fn of(spec: &ExtrudeSpec<'_>) -> Option<Self> {
        let [region] = spec.regions else {
            return None;
        };
        let [outline] = region.loops.as_slice() else {
            return None;
        };
        let mut sides = Vec::with_capacity(outline.segments.len());
        for (segment, reversed) in outline.segments.iter().zip(outline.reversed()) {
            let SegmentGeometry::Line { start, end } = segment.geometry else {
                return None;
            };
            let (a, b) = if reversed { (end, start) } else { (start, end) };
            sides.push((FaceName::side(spec.feature, segment.key.clone()), a, b));
        }
        let area: f64 = sides
            .iter()
            .map(|(_, a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        if area < 0.0 {
            sides.reverse();
            for (_, a, b) in &mut sides {
                std::mem::swap(a, b);
            }
        }
        let start = FaceName::start(spec.feature, region.key.clone());
        let end = FaceName::end(spec.feature, region.key.clone());
        let caps = if spec.start <= spec.end {
            [start, end]
        } else {
            [end, start]
        };
        Some(Self {
            frame: spec.frame,
            direction: unit(spec.direction)?,
            from: spec.start.min(spec.end),
            to: spec.start.max(spec.end),
            sides,
            caps,
        })
    }

    fn local(&self, p: V3) -> (P2, f64) {
        let v = sub(p, self.frame.origin);
        (
            [dot(v, self.frame.x_axis), dot(v, self.frame.y_axis)],
            dot(v, self.direction),
        )
    }

    fn world(&self, p: P2, w: f64) -> V3 {
        add_scaled(self.frame.point(p), self.direction, w)
    }

    /// The outward normal of the side from `a` to `b`.
    fn outward(&self, a: P2, b: P2) -> V3 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx.hypot(dy);
        add_scaled(
            self.frame.x_axis.map(|c| c * dy / length),
            self.frame.y_axis,
            -dx / length,
        )
    }

    /// Whether the point of the profile's plane lies in the region.
    fn within(&self, p: P2) -> bool {
        self.sides.iter().fold(false, |inside, (_, a, b)| {
            let crosses = (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            inside != crosses
        })
    }

    pub(crate) fn inside(&self, p: V3) -> bool {
        let (p, w) = self.local(p);
        w > self.from && w < self.to && self.within(p)
    }

    /// As `Kernel::segment_crossings`.
    pub(crate) fn crossings(&self, from: V3, to: V3) -> Vec<(f64, bool)> {
        let ((p, w0), (q, w1)) = (self.local(from), self.local(to));
        let d = [q[0] - p[0], q[1] - p[1]];
        let mut out = Vec::new();
        for (_, a, b) in &self.sides {
            let e = [b[0] - a[0], b[1] - a[1]];
            let across = d[0] * e[1] - d[1] * e[0];
            if across.abs() < 1e-12 {
                continue;
            }
            let r = [a[0] - p[0], a[1] - p[1]];
            let t = (r[0] * e[1] - r[1] * e[0]) / across;
            let u = (r[0] * d[1] - r[1] * d[0]) / across;
            let w = w0 + t * (w1 - w0);
            if (0.0..=1.0).contains(&t)
                && (0.0..1.0).contains(&u)
                && (self.from..=self.to).contains(&w)
            {
                // Out along the outward normal (e turned clockwise).
                out.push((t, across < 0.0));
            }
        }
        if (w1 - w0).abs() > 1e-12 {
            for (w, out_way) in [(self.from, -1.0), (self.to, 1.0)] {
                let t = (w - w0) / (w1 - w0);
                if (0.0..=1.0).contains(&t) && self.within([p[0] + t * d[0], p[1] + t * d[1]]) {
                    out.push((t, (w1 - w0) * out_way < 0.0));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        out
    }

    /// The point of the side `face` nearest to `near`, with its outward
    /// normal; a cap's is taken on its plane. None for a face not of the
    /// prism.
    pub(crate) fn point_normal(&self, face: &FaceName, near: V3) -> Option<SurfacePoint> {
        let (p, w) = self.local(near);
        if let Some((_, a, b)) = self.sides.iter().find(|(name, ..)| name.matches(face)) {
            let e = [b[0] - a[0], b[1] - a[1]];
            let along = (p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1];
            let t = (along / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
            let on = [a[0] + t * e[0], a[1] + t * e[1]];
            return Some(SurfacePoint {
                point: self.world(on, w.clamp(self.from, self.to)),
                normal: self.outward(*a, *b),
            });
        }
        let cap = self.caps.iter().position(|name| name.matches(face))?;
        let (level, way) = if cap == 0 {
            (self.from, -1.0)
        } else {
            (self.to, 1.0)
        };
        Some(SurfacePoint {
            point: self.world(p, level),
            normal: self.direction.map(|c| c * way),
        })
    }

    /// The edge between two neighbouring sides, or a side and a cap.
    pub(crate) fn edge(&self, edge: &EdgeName) -> Option<CurveGeometry> {
        let side = |face: &FaceName| self.sides.iter().position(|(n, ..)| n.matches(face));
        let cap = |face: &FaceName| self.caps.iter().position(|n| n.matches(face));
        let level = |cap: usize| if cap == 0 { self.from } else { self.to };
        let [f, g] = edge.faces();
        let n = self.sides.len();
        match (side(f), side(g)) {
            (Some(i), Some(j)) => {
                let corner = if (i + 1) % n == j {
                    self.sides[i].2
                } else if (j + 1) % n == i {
                    self.sides[j].2
                } else {
                    return None;
                };
                Some(CurveGeometry::Line {
                    start: self.world(corner, self.from),
                    end: self.world(corner, self.to),
                })
            }
            (found, other) => {
                let (_, a, b) = &self.sides[found.or(other)?];
                let w = level(cap(f).or_else(|| cap(g))?);
                Some(CurveGeometry::Line {
                    start: self.world(*a, w),
                    end: self.world(*b, w),
                })
            }
        }
    }
}
