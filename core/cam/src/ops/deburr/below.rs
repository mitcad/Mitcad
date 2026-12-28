// SPDX-License-Identifier: MIT
//! Deburr from below: an undercut tool, a lollipop or a dovetail (back
//! chamfer) cutter, breaks the edges of the part's underside.
//!
//! **Upside down.** Turned over, the upper half of a lollipop's ball is a
//! ball end mill's end and a dovetail's side a chamfer mill's cone. So the
//! edges, the breaks, how deep and where the part is in the way are what
//! [`super`] finds for that tool on the part turned over (`z` to `-z`, X and
//! Y as they are, so a climb cut stays one).
//!
//! **What is above the head** goes up through the part: the neck, the
//! shank and the holder each as wide as they are ([`Under::blocked`]), the
//! head against the fixtures and the machine under the part.
//!
//! **The way in.** Down at the feed where the head and all above it have
//! room from the top to under the edge: down the middle of a hole, or
//! beside the part. Then out to the edge, along it, back and up again the
//! same way. A round hole is cut with arcs. Nothing here says that the hole
//! is open: whoever asks for the path knows the stock as earlier operations
//! leave it and looks at each [`Way`].

use super::super::surface::{Surface, SurfaceCutter, plan_distance};
use super::edges::{Break, Chain, Flank};
use super::{
    Cuts, DeburrHolder, DeburrOp, DeburrPart, Deburred, Direction, Room, Run, Tally, Way, Why,
    chains_of, fits, flank, offset_of, runs_of, thinned, whole,
};
use crate::CamError;
use crate::collision::TriMesh;
use crate::ops::path::dist2;
use crate::tool::{Tool, ToolShape, Undercut};
use crate::toolpath::{P3, PathBuilder};

/// How far the head, the neck and the shank keep from the part where they
/// do not cut (mm).
const CLOSE: f64 = 0.2;

/// How much stock may be left under an edge (mm).
const STOCK: f64 = 0.1;

/// How far apart the ways to the edge are looked at (mm).
const LOOK: f64 = 0.2;

/// What the ways to the edge may touch the part with its breaks made by
/// (mm): the meshes' chords.
const TOUCHES: f64 = 0.012;

/// A round hole's edge runs over its start by this much (mm).
const OVERLAP: f64 = 1.0;

/// A hole is round when its rim's points are this near a circle (mm).
const ROUND: f64 = 0.015;

/// How deep the tool goes, and the chains it goes so deep for, each with the
/// diameter of the round hole it is the rim of.
type AsDeep = (f64, Vec<(Chain, Option<f64>)>);

fn over(p: P3) -> P3 {
    [p[0], p[1], -p[2]]
}

/// The mesh upside down, its triangles facing out again.
fn upside_down(mesh: &TriMesh) -> TriMesh {
    TriMesh {
        vertices: mesh.vertices.iter().map(|p| over(*p)).collect(),
        triangles: mesh.triangles.iter().map(|&[a, b, c]| [a, c, b]).collect(),
    }
}

/// The tool whose end is the head's upper side upside down, and how far
/// over the tool's own tip that end is.
fn turned(tool: &Tool, head: &Undercut) -> (Tool, f64) {
    let (shape, height) = match head.side {
        None => (ToolShape::BallEndMill, 2.0 * head.radius),
        Some(side) => {
            // Its narrow end, or the neck where that is wider.
            let end = (head.radius - head.neck_from / side.tan()).max(head.neck);
            let shape = ToolShape::VBit {
                angle: 180.0 - 2.0 * side.to_degrees(),
                tip_diameter: 2.0 * end,
            };
            (shape, (head.radius - end) * side.tan())
        }
    };
    let tool = Tool {
        shape,
        ..tool.clone()
    };
    (tool, height)
}

/// The lowest and the highest a triangle is within `r` of `q`, seen from
/// above; none when it is not there.
fn span(p: &[P3; 3], q: [f64; 2], r: f64) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut add = |z: f64| {
        lo = lo.min(z);
        hi = hi.max(z);
    };
    for k in 0..3 {
        let (a, b) = (p[k], p[(k + 1) % 3]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let f = [a[0] - q[0], a[1] - q[1]];
        let l = d[0] * d[0] + d[1] * d[1];
        let c = f[0] * f[0] + f[1] * f[1] - r * r;
        if l < 1e-18 {
            if c <= 0.0 {
                add(a[2]);
                add(b[2]);
            }
            continue;
        }
        let half = f[0] * d[0] + f[1] * d[1];
        let disc = half * half - l * c;
        if disc < 0.0 {
            continue;
        }
        let from = ((-half - disc.sqrt()) / l).max(0.0);
        let to = ((-half + disc.sqrt()) / l).min(1.0);
        if from <= to {
            add(a[2] + (b[2] - a[2]) * from);
            add(a[2] + (b[2] - a[2]) * to);
        }
    }
    // Inside the triangle the plane's own highest and lowest on the circle.
    let n = super::edges::cross(super::sub(p[1], p[0]), super::sub(p[2], p[0]));
    if n[2].abs() > 1e-12 {
        let up = [-n[0] / n[2], -n[1] / n[2]];
        let steep = up[0].hypot(up[1]);
        for by in [r, -r] {
            let x = if steep > 1e-12 {
                [q[0] + up[0] / steep * by, q[1] + up[1] / steep * by]
            } else {
                q
            };
            if plan_distance(p, x) <= 1e-12 {
                add(p[0][2] + up[0] * (x[0] - p[0][0]) + up[1] * (x[1] - p[0][1]));
            }
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// What an undercut tool must keep clear of besides the part the head cuts:
/// all as it stands, not upside down.
pub(super) struct Under<'a> {
    head: Undercut,
    /// How far over the tip the end of the tool upside down is.
    height: f64,
    part: Surface,
    fixtures: Option<Surface>,
    holder: Option<&'a DeburrHolder>,
    clearance: f64,
    bottom: Option<f64>,
}

impl Under<'_> {
    /// The tip's height with the end of the tool upside down at `z`.
    fn tip(&self, z: f64) -> f64 {
        -z - self.height
    }

    /// Why the tool cannot be at `q` with its upside down end at `z`: the
    /// part above the head, and the fixtures.
    pub fn blocked(&self, q: [f64; 2], z: f64) -> Option<Why> {
        let (tip, h, c) = (self.tip(z), &self.head, self.clearance);
        if self.bottom.is_some_and(|b| tip < b - 1e-6) {
            return Some(Why::Below);
        }
        let highest = |s: &Surface, r: f64| s.drop_cutter(&SurfaceCutter::flat(r), q).map(|c| c.z);
        let reaches =
            |s: &Surface, r: f64, from: f64| highest(s, r).filter(|z| *z > tip + from + 1e-6);
        if reaches(&self.part, h.neck + CLOSE, h.neck_from).is_some() {
            return Some(Why::Neck);
        }
        if let Some(z) = reaches(&self.part, h.shank + CLOSE, h.shank_from - CLOSE) {
            // (To the half millimetre up, so that one reason is one line.)
            let neck = z + CLOSE - tip - h.neck_from;
            return Some(Why::ShortNeck((neck * 2.0 - 1e-6).ceil() / 2.0));
        }
        if let Some(f) = &self.fixtures {
            let r = h.radius + c;
            let head = [tip - c, tip + h.neck_from + c];
            let near = f.touching([q[0] - r, q[1] - r], [q[0] + r, q[1] + r]);
            let touches = near.into_iter().any(|i| {
                span(f.facet(i), q, r).is_some_and(|(lo, hi)| lo < head[1] && hi > head[0])
            });
            if touches
                || reaches(f, h.neck + c, h.neck_from).is_some()
                || reaches(f, h.shank + c, h.shank_from - c).is_some()
            {
                return Some(Why::Fixture);
            }
        }
        for &[radius, from] in self.holder.iter().flat_map(|h| &h.cylinders) {
            let hits = |s: &Surface| reaches(s, radius + c, from - c).is_some();
            if hits(&self.part) || self.fixtures.as_ref().is_some_and(hits) {
                return Some(Why::Holder);
            }
        }
        None
    }

    /// Why the tool cannot come down at `q` from above everything until its
    /// upside down end is at `z`.
    fn shut(&self, q: [f64; 2], z: f64) -> Option<Why> {
        let widest = self.head.radius.max(self.head.shank).max(self.head.neck);
        let over = |s: &Surface, by: f64| {
            let cutter = SurfaceCutter::flat(widest + by);
            s.drop_cutter(&cutter, q)
                .is_some_and(|c| c.z > self.tip(z) - 1e-6)
        };
        if over(&self.part, CLOSE) {
            return Some(Why::Head);
        }
        if self
            .fixtures
            .as_ref()
            .is_some_and(|f| over(f, self.clearance))
        {
            return Some(Why::Fixture);
        }
        self.blocked(q, z)
    }
}

/// The places [`LOOK`] apart from `a` to `b`, both of them too.
fn between(a: [f64; 2], b: [f64; 2]) -> Vec<[f64; 2]> {
    let n = (dist2(a, b) / LOOK).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| {
            let s = k as f64 / n as f64;
            [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]
        })
        .collect()
}

/// A round hole's rim cut with arcs.
#[derive(Clone, Copy, Debug)]
struct Round {
    center: [f64; 2],
    /// How far from the center the axis runs, and the rim.
    radius: f64,
    rim: f64,
    ccw: bool,
}

impl Round {
    fn at(&self, radius: f64, angle: f64) -> [f64; 2] {
        let a = if self.ccw { angle } else { -angle };
        [
            self.center[0] + radius * a.cos(),
            self.center[1] + radius * a.sin(),
        ]
    }

    /// How far round it runs past its start (radians).
    fn past(&self) -> f64 {
        (OVERLAP / self.radius).min(0.5)
    }

    /// The places of the half circle out to the edge, and of the one back to
    /// the center, which runs on the other side of the hole's middle.
    fn out_and_back(&self) -> Vec<[f64; 2]> {
        let pi = std::f64::consts::PI;
        let half = self.radius / 2.0;
        let n = (half * pi / LOOK).ceil().max(8.0) as usize;
        let arc = |to: f64, from: f64| {
            let middle = self.at(half, to);
            (0..=n).map(move |k| {
                let a = from + pi * k as f64 / n as f64;
                let a = if self.ccw { a } else { -a };
                [middle[0] + half * a.cos(), middle[1] + half * a.sin()]
            })
        };
        let end = self.past();
        arc(0.0, pi).chain(arc(end, end)).collect()
    }

    /// Out from the center on a half circle, once round and a little more,
    /// and back on a half circle, all at `z`. The feed is the one at the
    /// rim, as Thread Milling's in a hole.
    fn cut(&self, b: &mut PathBuilder, z: f64, feed: f64) {
        let feed = feed * self.radius / self.rim;
        let pi = std::f64::consts::PI;
        let mut arc = |to: [f64; 2], center: [f64; 2]| {
            b.arc([to[0], to[1], z], center, self.ccw, feed);
        };
        let (half, end) = (self.radius / 2.0, self.past());
        arc(self.at(self.radius, 0.0), self.at(half, 0.0));
        arc(self.at(self.radius, pi), self.center);
        arc(self.at(self.radius, 0.0), self.center);
        arc(self.at(self.radius, end), self.center);
        arc(self.center, self.at(half, end));
    }
}

/// The middle of a chain's box, seen from above.
fn middle(chain: &Chain) -> [f64; 2] {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in chain.plan() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
}

/// The arcs of a whole cut round a hole's rim; none when the rim is not
/// level or not a circle.
fn round(chain: &Chain, run: &Run, climb: bool) -> Option<Round> {
    let center = middle(chain);
    let plan = chain.plan();
    let r = plan.iter().map(|p| dist2(*p, center)).sum::<f64>() / plan.len() as f64;
    let circle = plan.iter().all(|p| (dist2(*p, center) - r).abs() < ROUND);
    let (lo, hi) = heights(run);
    // (The corners of the mesh's rim are on the circle, its sides inside.)
    let away = run.points.iter().map(|p| dist2([p[0], p[1]], center));
    let radius = away.fold(0.0, f64::max);
    (run.closed && circle && hi - lo < ROUND && radius > 0.05).then_some(Round {
        center,
        radius,
        rim: r,
        ccw: climb,
    })
}

/// The lowest and the highest place of a cut.
fn heights(run: &Run) -> (f64, f64) {
    run.points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[2]), hi.max(p[2]))
        })
}

/// A cut with the places the tool comes down at and goes up at.
struct Reached {
    run: Run,
    round: Option<Round>,
    /// The upside down end's height where it comes down and goes up.
    z: [f64; 2],
    down: [f64; 2],
    up: [f64; 2],
}

/// The cuts along one chain, one after the other.
struct Job {
    cuts: Vec<Reached>,
    /// The hole it is the rim of (its diameter).
    hole: Option<f64>,
    length: f64,
    at: P3,
}

/// How long a cut is, seen from above (mm).
fn length(run: &Run) -> f64 {
    let xy = |p: P3| [p[0], p[1]];
    run.points
        .windows(2)
        .map(|w| dist2(xy(w[0]), xy(w[1])))
        .sum()
}

/// What the ways in are looked for with: the part with its breaks made,
/// upside down, and the room for the tool.
struct Look<'a> {
    room: &'a Room<'a>,
    under: &'a Under<'a>,
    rest: &'a Surface,
}

impl Look<'_> {
    /// Why the tool cannot go along `places` with its end at `z`.
    fn stopped(&self, places: &[[f64; 2]], z: f64) -> Option<Why> {
        places.iter().find_map(|&q| {
            let hits = self
                .rest
                .drop_cutter(&self.room.cutter, q)
                .is_some_and(|c| c.z > z + TOUCHES);
            if hits {
                Some(Why::Part)
            } else {
                self.under.blocked(q, z)
            }
        })
    }

    /// The nearest place beside `p` where the tool goes up and down with
    /// nothing in its way there: off the edge, else in any direction (an
    /// edge may end under a part of the body that hangs over).
    fn beside(&self, p: P3, off: [f64; 2]) -> Result<[f64; 2], Why> {
        let head = &self.under.head;
        let far = 2.0 * (head.radius.max(head.shank) + self.under.clearance) + 5.0;
        let turned = |k: usize| {
            let (sin, cos) = (k as f64 * std::f64::consts::FRAC_PI_8).sin_cos();
            [off[0] * cos - off[1] * sin, off[0] * sin + off[1] * cos]
        };
        // Which directions are still open, and why the others are not.
        let mut open = [true; 16];
        let mut why = None;
        let straight = self.towards(p, off, far);
        if let Ok(Some(q)) = straight {
            return Ok(q);
        }
        if let Err(w) = straight {
            why = Some(w);
        }
        open[0] = false;
        for k in 1..=(far / LOOK) as usize {
            let s = k as f64 * LOOK;
            for (d, open) in open.iter_mut().enumerate().filter(|(_, o)| **o) {
                let by = turned(d);
                let q = [p[0] + by[0] * s, p[1] + by[1] * s];
                if let Some(w) = self.stopped(&[q], p[2]) {
                    why.get_or_insert(w);
                    *open = false;
                } else if self.under.shut(q, p[2]).is_none() {
                    return Ok(q);
                }
            }
        }
        Err(why.unwrap_or(Why::NoRoom))
    }

    /// The nearest place from `p` along `by` where the tool goes up and
    /// down; none when there is none within `far`, or why it is stopped.
    fn towards(&self, p: P3, by: [f64; 2], far: f64) -> Result<Option<[f64; 2]>, Why> {
        for k in 0..=(far / LOOK) as usize {
            let s = k as f64 * LOOK;
            let q = [p[0] + by[0] * s, p[1] + by[1] * s];
            if let Some(w) = self.stopped(&[q], p[2]) {
                return Err(w);
            }
            match self.under.shut(q, p[2]) {
                None => return Ok(Some(q)),
                Some(Why::Head) | Some(Why::Fixture) => {}
                Some(w) => return Err(w),
            }
        }
        Ok(None)
    }

    /// The ways to a cut: a hole's from its middle, else from beside the
    /// edge. Why there is none.
    fn reach(&self, chain: &Chain, mut run: Run, climb: bool) -> Result<Reached, Why> {
        let inside = chain.tool_inside();
        let center = middle(chain);
        let (_, z) = heights(&run);
        if inside && let Some(round) = round(chain, &run, climb) {
            // (The highest place upside down: nowhere deeper than asked.)
            if let Some(why) = self
                .under
                .shut(center, z)
                .or_else(|| self.stopped(&round.out_and_back(), z))
            {
                return Err(why);
            }
            return Ok(Reached {
                run,
                round: Some(round),
                z: [z; 2],
                down: center,
                up: center,
            });
        }
        let xy = |p: P3| [p[0], p[1]];
        if !run.closed {
            if !climb {
                run.points.reverse();
                run.off.reverse();
            }
            let (first, last) = (run.points[0], run.points[run.points.len() - 1]);
            let (down, up) = (
                self.beside(first, run.off[0])?,
                self.beside(last, run.off[1])?,
            );
            return Ok(Reached {
                run,
                round: None,
                z: [first[2], last[2]],
                down,
                up,
            });
        }
        // A closed one from its middle, else from beside any of its places.
        let n = run.points.len();
        let mut why = Why::NoRoom;
        let mut found = None;
        if inside {
            let k = (0..n)
                .min_by(|&i, &j| {
                    let far = |k: usize| dist2(xy(run.points[k]), center);
                    far(i).total_cmp(&far(j))
                })
                .unwrap_or(0);
            let p = run.points[k];
            match self
                .under
                .shut(center, p[2])
                .or_else(|| self.stopped(&between(center, xy(p)), p[2]))
            {
                None => found = Some((k, center)),
                Some(w) => why = w,
            }
        }
        for step in 0..16 {
            // (Canceled: whoever asked is refused right after.)
            if found.is_some() || crate::stop::asked() {
                break;
            }
            let k = step * n / 16;
            let (a, b) = (run.points[(k + n - 1) % n], run.points[(k + 1) % n]);
            let off = super::off_edge(&[b, b, a]);
            match self.beside(run.points[k], off) {
                Ok(q) => found = Some((k, q)),
                Err(w) => why = w,
            }
        }
        let (k, q) = found.ok_or(why)?;
        run.points.rotate_left(k);
        if !climb {
            run.points[1..].reverse();
        }
        let first = run.points[0];
        run.points.push(first);
        Ok(Reached {
            run,
            round: None,
            z: [first[2]; 2],
            down: q,
            up: q,
        })
    }
}

/// Whether there is stock under the edge where the head would run, `offset`
/// beside it. `stock` is upside down.
fn buried(stock: &Surface, room: &Room, chain: &Chain, offset: f64, width: f64) -> bool {
    let flat = SurfaceCutter::flat(room.cutter.radius);
    chain.breaks.iter().any(|b| {
        let edge = [0, 1, 2].map(|k| (b.a[k] + b.b[k]) / 2.0);
        let q = [edge[0] + b.out[0] * offset, edge[1] + b.out[1] * offset];
        let level = stock
            .drop_cutter(&flat, q)
            .is_some_and(|c| c.z > edge[2] + STOCK);
        // (Lower down near the edge, but out of the head's way: a finished
        // part's own shape.)
        let law = b.tip_at(q, width, room.flank) + b.deep(width, room.flank);
        level
            && stock
                .drop_cutter(&room.cutter, q)
                .is_some_and(|c| c.z > law + STOCK)
    })
}

/// Whether the neck covers the ball where it lies on the break.
fn neck_covers(head: &Undercut, b: &Break, width: f64) -> bool {
    head.side.is_none() && {
        let from_axis = b.m[2].clamp(-1.0, 1.0).acos();
        let half = (b.across * width / 2.0 / head.radius)
            .clamp(-1.0, 1.0)
            .asin();
        head.radius * (from_axis - half).max(0.0).sin() < head.neck
    }
}

/// The lowest tip along a chain, upside down (the highest end).
fn deepest(chain: &Chain, offset: f64, width: f64, flank: Flank) -> f64 {
    let at = |b: &Break| {
        let q = [b.a[0] + b.out[0] * offset, b.a[1] + b.out[1] * offset];
        b.tip_at(q, width, flank)
    };
    chain
        .breaks
        .iter()
        .map(at)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// The part upside down without what lies wholly over `z`: it is under the
/// tool as it stands.
fn without_under(mesh: &TriMesh, z: f64) -> TriMesh {
    let near = |t: &[u32; 3]| {
        t.iter()
            .any(|&i| mesh.vertices.get(i as usize).is_some_and(|p| p[2] < z))
    };
    TriMesh {
        vertices: mesh.vertices.clone(),
        triangles: mesh.triangles.iter().copied().filter(near).collect(),
    }
}

/// [`super::deburr`] with an undercut tool.
pub(super) fn deburr_below(
    op: &DeburrOp,
    tool: &Tool,
    head: &Undercut,
    on: DeburrPart,
) -> Result<Deburred, CamError> {
    // (Its other bodies are in the way, their edges left.)
    let standing = whole(on);
    let bodies = upside_down(&standing);
    let (end, height) = turned(tool, head);
    let flank = flank(&end)?;
    let radius = head.radius;
    let part = Surface::new(&standing)?;
    op.heights.validate(part.bounds().1[2])?;
    let lines = |l: &Vec<Vec<P3>>| -> Vec<Vec<P3>> {
        l.iter()
            .map(|l| l.iter().map(|p| over(*p)).collect())
            .collect()
    };
    let asked = DeburrOp {
        picked: op.picked.as_ref().map(lines),
        left_out: lines(&op.left_out),
        ..op.clone()
    };
    let mut tally = Tally::default();
    let found = chains_of(&asked, flank, &upside_down(on.bodies), &mut tally);
    let all: Vec<Chain> = found.iter().map(|(c, _)| c.clone()).collect();
    fits(op, flank, radius, &all)?;
    let under = Under {
        head: *head,
        height,
        part,
        fixtures: on.fixtures.map(Surface::new).transpose()?,
        holder: op.holder.as_ref(),
        clearance: op.clearance,
        bottom: op.bottom,
    };
    let stock = on
        .stock
        .map(|s| Surface::new(&upside_down(s)))
        .transpose()?;
    let climb = op.direction == Direction::Climb;
    let cutter = SurfaceCutter::of_tool_or_v_bit(&end)?;
    // The chains the tool goes as deep for together: what of the part is
    // under the tool then is not in its way.
    let offset = |c: &Chain| offset_of(op, flank, radius, c, op.width).0;
    let mut levels: Vec<AsDeep> = Vec::new();
    for (chain, hole) in found {
        let z = deepest(&chain, offset(&chain), op.width, flank);
        match levels.iter_mut().find(|l| (l.0 - z).abs() < 0.01) {
            Some(l) => l.1.push((chain, hole)),
            None => levels.push((z, vec![(chain, hole)])),
        }
    }
    let mut waiting: Vec<Job> = Vec::new();
    for (z, chains) in levels {
        // (Each height means a surface of the whole part of its own.)
        crate::stop::check()?;
        let near = Surface::new(&without_under(&bodies, z + height + CLOSE))?;
        let room = Room {
            cutter,
            flank,
            under: Some(&under),
            part: &near,
            fixtures: None,
            holder: None,
            shank: None,
            clearance: op.clearance,
            bottom: None,
        };
        let mut open = Vec::new();
        let mut holes = Vec::new();
        for (chain, hole) in chains {
            let at = chain.breaks[chain.breaks.len() / 2].a;
            let buried = |s| buried(s, &room, &chain, offset(&chain), op.width);
            if chain.breaks.iter().any(|b| neck_covers(head, b, op.width)) {
                tally.add(Why::Neck, chain.length(), at);
            } else if stock.as_ref().is_some_and(buried) {
                tally.add(Why::Stock, chain.length(), at);
            } else {
                open.push(chain);
                holes.push(hole);
            }
        }
        let Cuts { jobs, rest, .. } =
            runs_of(op, (flank, radius), &near, (&open, &all), &room, &mut tally)?;
        let look = Look {
            room: &room,
            under: &under,
            rest: &rest,
        };
        for ((chain, hole), runs) in open.iter().zip(holes).zip(jobs) {
            if runs.is_empty() {
                continue;
            }
            let at = chain.breaks[chain.breaks.len() / 2].a;
            let mut cuts = Vec::new();
            let mut broken = 0.0;
            for run in runs {
                crate::stop::check()?;
                // (A hole's axis runs along a smaller loop than its edge.)
                let whole = if run.closed {
                    chain.length()
                } else {
                    length(&run)
                };
                let long = whole / f64::from(op.passes);
                match look.reach(chain, run, climb) {
                    Ok(r) => {
                        broken += long;
                        cuts.push(r);
                    }
                    Err(why) => tally.add(why, long, at),
                }
            }
            crate::stop::check()?;
            if !cuts.is_empty() {
                waiting.push(Job {
                    cuts,
                    hole,
                    length: broken,
                    at,
                });
            }
        }
    }
    // The nearest next, each down, along its cuts and up again.
    let mut b = PathBuilder::new();
    let mut ways = Vec::new();
    let (plunge, feed) = (op.cutting.plunge_feed, op.cutting.feed);
    while !waiting.is_empty() {
        let here = b.at().map_or([0.0, 0.0], |p| [p[0], p[1]]);
        let far = |j: &Job| dist2(j.cuts[0].down, here);
        let next = (0..waiting.len())
            .min_by(|&i, &j| far(&waiting[i]).total_cmp(&far(&waiting[j])))
            .unwrap_or(0);
        let job = waiting.remove(next);
        let first = b.len();
        b.retract_to(job.cuts[0].down, op.heights.clearance);
        let mut is_down = false;
        for cut in &job.cuts {
            let [z0, z1] = cut.z.map(|z| under.tip(z));
            let xyz = |q: [f64; 2], z: f64| [q[0], q[1], z];
            let same = b.at().is_some_and(|p| dist2([p[0], p[1]], cut.down) < 1e-6);
            if !(is_down && same) {
                if is_down {
                    up(&mut b, op);
                    b.retract_to(cut.down, op.heights.clearance);
                }
                b.rapid(xyz(cut.down, op.heights.approach()));
            }
            b.line(xyz(cut.down, z0), plunge);
            is_down = true;
            if let Some(round) = &cut.round {
                round.cut(&mut b, z0, feed);
                continue;
            }
            for p in thinned(&cut.run.points) {
                b.line([p[0], p[1], under.tip(p[2])], feed);
            }
            b.line(xyz(cut.up, z1), feed);
        }
        up(&mut b, op);
        ways.push(Way {
            first,
            end: b.len(),
            min: [0.0; 2],
            max: [0.0; 2],
            lowest: 0.0,
            hole: job.hole,
            length: job.length,
            at: over(job.at),
        });
    }
    let path = b.finish();
    for way in &mut ways {
        let one = crate::toolpath::Toolpath {
            moves: path.moves[way.first..way.end].to_vec(),
            ..Default::default()
        };
        if let Some((lo, hi)) = one.bounds() {
            (way.min, way.max, way.lowest) = ([lo[0], lo[1]], [hi[0], hi[1]], lo[2]);
        }
    }
    let mut left = tally.0;
    for l in &mut left {
        l.at = over(l.at);
    }
    Ok(Deburred {
        path,
        length: ways.iter().map(|w| w.length).sum(),
        chains: ways.len(),
        left,
        ways,
    })
}

/// Up where the tool is: at the feed out of the hole, then a rapid.
fn up(b: &mut PathBuilder, op: &DeburrOp) {
    if let Some(p) = b.at() {
        b.line([p[0], p[1], op.heights.approach()], op.cutting.feed);
        b.rapid([p[0], p[1], op.heights.clearance]);
    }
}
