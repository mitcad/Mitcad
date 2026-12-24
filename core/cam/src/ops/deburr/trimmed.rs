// SPDX-License-Identifier: MIT
//! The part with its breaks made: its mesh with the wedge along every edge
//! to break taken off. A cone that comes down on it stops where the break
//! is as wide as asked, or higher on anything else of the part.

use super::edges::{Break, Chain, along, cross, dot, sub};
use crate::CamError;
use crate::collision::TriMesh;
use crate::ops::surface::Surface;
use crate::toolpath::P3;

/// How far outside a face its triangles may lie (mm): twice what the
/// bodies' meshes are from their faces.
const FACE: f64 = 0.01;

/// How far over a face beside its edge the wedge reaches, of its width: a
/// face that curves up from the edge has its break as well. A wall there
/// still stands in the tool's way, which is wider higher up.
const HOLLOW: f64 = 0.25;

/// The plane `normal . p <= offset`.
struct Below {
    normal: P3,
    offset: f64,
}

impl Below {
    fn over(&self, p: P3) -> f64 {
        dot(self.normal, p) - self.offset
    }
}

/// A convex polygon's part under and over a plane; none where it is less
/// than a line.
fn cut(polygon: &[P3], plane: &Below) -> (Option<Vec<P3>>, Option<Vec<P3>>) {
    const EPS: f64 = 1e-9;
    let (mut under, mut over) = (Vec::new(), Vec::new());
    for (i, &p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        let (hp, hq) = (plane.over(p), plane.over(q));
        if hp <= EPS {
            under.push(p);
        }
        if hp >= -EPS {
            over.push(p);
        }
        if (hp < -EPS && hq > EPS) || (hp > EPS && hq < -EPS) {
            let s = hp / (hp - hq);
            let x = along(p, sub(q, p), s);
            under.push(x);
            over.push(x);
        }
    }
    let real = |v: Vec<P3>| (v.len() > 2).then_some(v);
    let inside = polygon.iter().any(|&p| plane.over(p) < -EPS);
    let outside = polygon.iter().any(|&p| plane.over(p) > EPS);
    match (inside, outside) {
        (true, true) => (real(under), real(over)),
        (false, true) => (None, Some(polygon.to_vec())),
        // (One lying in the plane counts as under it.)
        _ => (Some(polygon.to_vec()), None),
    }
}

/// The longest a wedge runs on to meet the next one, of its width.
const MITRE: f64 = 4.0;

/// The planes of the wedge of `b` for a break of `width`, its ends left to
/// be put on.
fn sides(b: &Break, width: f64) -> Vec<Below> {
    std::iter::once(Below {
        normal: b.m.map(|v| -v),
        offset: -(dot(b.m, b.a) - b.under * width),
    })
    .chain(b.normals.iter().map(|&n| Below {
        normal: n,
        offset: dot(n, b.a) + FACE.max(HOLLOW * width),
    }))
    .collect()
}

/// The wedge of `b` run on at both ends to where those of the breaks before
/// and after it meet it: round an inside corner and through a valley the
/// wedges square to their edges leave a gap between them. None for a break
/// that joins no other.
fn mitred(
    b: &Break,
    before: Option<&Break>,
    after: Option<&Break>,
    width: f64,
) -> Option<Vec<Below>> {
    if before.is_none() && after.is_none() {
        return None;
    }
    let mut planes = sides(b, width);
    let back = b.t.map(|v| -v);
    for (end, out, next) in [
        (b.b, b.t, after.map(|n| n.t)),
        (b.a, back, before.map(|n| n.t.map(|v| -v))),
    ] {
        let halfway = next
            .map(|n| along(out, n, 1.0))
            .filter(|h| dot(*h, *h) > 0.05);
        let run_on = if halfway.is_some() {
            MITRE * width
        } else {
            1e-7
        };
        planes.push(Below {
            normal: out,
            offset: dot(out, end) + run_on,
        });
        if let Some(h) = halfway {
            planes.push(Below {
                normal: h,
                offset: dot(h, end) + 1e-7,
            });
        }
    }
    Some(planes)
}

/// The wedge of `b` for a break of `width`, for a face of `normal`: along
/// the edge and, on a face that ends the edge falling away from it, past
/// that end.
fn square(b: &Break, width: f64, normal: P3, corner: P3) -> Vec<Below> {
    let past = |end: P3, out: P3| {
        let ends_it = dot(normal, sub(end, corner)).abs() < 2.0 * FACE;
        if ends_it && dot(normal, out) > 0.05 {
            2.0 * width + b.under * width
        } else {
            1e-7
        }
    };
    let back = b.t.map(|v| -v);
    let mut planes = sides(b, width);
    planes.push(Below {
        normal: b.t,
        offset: dot(b.t, b.b) + past(b.b, b.t),
    });
    planes.push(Below {
        normal: back,
        offset: dot(back, b.a) + past(b.a, back),
    });
    planes
}

/// The convex polygons `now` without what lies under all the planes.
fn without(now: Vec<Vec<P3>>, planes: &[Below]) -> Vec<Vec<P3>> {
    let mut kept = Vec::new();
    for polygon in now {
        // Outside one of the planes: not cut.
        if planes
            .iter()
            .any(|w| polygon.iter().all(|&p| w.over(p) > -1e-9))
        {
            kept.push(polygon);
            continue;
        }
        let mut rest = Some(polygon);
        for w in planes {
            let Some(p) = rest.take() else { break };
            let (under, over) = cut(&p, w);
            kept.extend(over);
            rest = under;
        }
    }
    kept
}

/// The part's surface with the wedges of the chains' breaks off,
/// `width` wide.
pub(super) fn trimmed(part: &Surface, chains: &[Chain], width: f64) -> Result<Surface, CamError> {
    // The triangles as they are; those a wedge cuts, in pieces.
    let mut pieces: std::collections::HashMap<u32, Vec<Vec<P3>>> = std::collections::HashMap::new();
    let all = chains.iter().flat_map(|c| {
        let n = c.breaks.len();
        c.breaks.iter().enumerate().map(move |(i, b)| {
            let before = (i > 0 || c.closed).then(|| &c.breaks[(i + n - 1) % n]);
            let after = (i + 1 < n || c.closed).then(|| &c.breaks[(i + 1) % n]);
            (b, mitred(b, before, after, width))
        })
    });
    for (b, joined) in all {
        let pad = (MITRE + 1.0) * width;
        let lo = [b.a[0].min(b.b[0]) - pad, b.a[1].min(b.b[1]) - pad];
        let hi = [b.a[0].max(b.b[0]) + pad, b.a[1].max(b.b[1]) + pad];
        for index in part.touching(lo, hi) {
            let corners = part.facet(index);
            let c = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
            let size = dot(c, c).sqrt();
            if size < 1e-15 {
                continue;
            }
            let own = square(b, width, c.map(|v| v / size), corners[0]);
            let now = pieces
                .remove(&index)
                .unwrap_or_else(|| vec![corners.to_vec()]);
            let mut now = without(now, &own);
            if let Some(joined) = &joined {
                now = without(now, joined);
            }
            pieces.insert(index, now);
        }
    }
    let mut out = TriMesh::default();
    let mut push = |polygon: &[P3]| {
        let base = out.vertices.len() as u32;
        out.vertices.extend_from_slice(polygon);
        for k in 1..polygon.len() as u32 - 1 {
            out.triangles.push([base, base + k, base + k + 1]);
        }
    };
    for index in 0..part.facet_count() as u32 {
        match pieces.get(&index) {
            Some(list) => list.iter().for_each(|p| push(p)),
            None => push(part.facet(index)),
        }
    }
    Surface::new(&out)
}
