// SPDX-License-Identifier: MIT
//! Conversion of ASM bodies to the neutral B-rep model (millimetres).

use crate::ids::{IdMap, View};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crate::asm::file::AsmFile;
use crate::asm::geom::{
    self, AsmCurve, AsmSurface, BlendSide, Bs2Curve, Bs3Curve, Bs3Surface, Chart, Cursor,
    GeomError, HelixCircle, HelixLine, IntGeom, RollingBall, SplineGeom,
};
use crate::brep::{
    self, BSplineCurve, BSplineCurve2d, BSplineSurface, BlendSupport, Body, CheckReport, Coedge,
    Curve, Edge, Face, Helix, Lump, P3, Shell, Surface, Transform, Vertex,
};

/// A converted body with what could not be converted.
#[derive(Clone, Debug)]
pub struct ConvertedBody {
    /// Record index of the `body` in the ASM file.
    pub record: usize,
    /// The body is a top-level entity of the file (otherwise it owns a
    /// top-level face or edge).
    pub top_level: bool,
    pub body: Body,
    /// Unsupported or undecodable geometry and topology, one line each.
    pub issues: Vec<String>,
    /// Faces whose surface could not be converted: kept in the body on a
    /// [`Surface::Unknown`] (mitcad_private#198), which the builder leaves
    /// out; and faces none of whose loops could be read, left out.
    pub skipped_faces: usize,
    /// Edges whose curve could not be converted: kept in their loops on a
    /// [`Curve::Unknown`] (mitcad_private#198), which the builder leaves
    /// out.
    pub unknown_edges: usize,
    /// Edges without a curve (at cone apexes and sphere poles), left out of
    /// their loops.
    pub degenerate_edges: usize,
    /// Loops made fit for the builder ([`tidy_loop`]).
    pub tidied: LoopTidy,
    pub check: CheckReport,
    /// Faces on rolling-ball blends whose stored approximation is farther
    /// off than the import's tolerance (mitcad#622).
    pub stored_blends: Vec<StoredBlend>,
    /// The offsets made from their definition and what checking them took
    /// (mitcad#5341; boxed, as [`BodyPrefix`] holds a converted body).
    pub offsets: Box<OffsetStats>,
}

/// The offsets stored with an approximation farther off than the import's
/// tolerance that a conversion checked against their definition
/// (mitcad#5236, mitcad#5259), and what that took (mitcad#5341): the
/// import's reports give a part's conversion time with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OffsetStats {
    /// Surfaces made as the offset of their support (a face's surface, or
    /// a blend's support).
    pub surfaces: usize,
    /// Curves made along such an offset (an edge's curve on it).
    pub curves: usize,
    /// Different offsets checked against their definition (each once:
    /// the face's surface and the curves of its edges share the check).
    pub checked: usize,
    /// Checks answered by the earlier check of the same offset.
    pub reused: usize,
    /// Seconds the checks took.
    pub seconds: f64,
}

impl OffsetStats {
    /// The stats of both conversions added.
    pub fn add(&mut self, other: &OffsetStats) {
        self.surfaces += other.surfaces;
        self.curves += other.curves;
        self.checked += other.checked;
        self.reused += other.reused;
        self.seconds += other.seconds;
    }
}

/// A face on a rolling-ball blend whose stored approximation is farther
/// off the blend than the import's tolerance (`Options::max_fit`). The
/// blend is made from its definition; where that cannot be done, the
/// approximation is the surface, as before mitcad#622, and the import's
/// report says so.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredBlend {
    /// The `face` record in the ASM file.
    pub face_record: usize,
    /// The face and its surface in the neutral body.
    pub face: usize,
    pub surface: usize,
    /// The approximation's fit tolerance (mm).
    pub fit_mm: f64,
    /// Why the converter took the approximation (a blend it does not make
    /// from its definition, e.g. of a varying radius); `None` when the
    /// builder walks the blend, which takes the approximation where OCCT's
    /// walk fails (the builder's report message starting
    /// [`STORED_APPROXIMATION`] then says why).
    pub why: Option<String>,
}

/// The start of the builder's report message saying that a surface is a
/// blend's stored approximation because OCCT could not walk the blend,
/// followed by the neutral surface's index, `": "` and why
/// (`geometry/src/brep_import.cpp`).
pub const STORED_APPROXIMATION: &str = "stored approximation of surface ";

impl StoredBlend {
    /// Why the face's surface is the stored approximation, from this and
    /// the builder's report messages; `None` when it is not (the blend was
    /// made from its definition).
    pub fn reason(&self, messages: &[impl AsRef<str>]) -> Option<String> {
        if let Some(why) = &self.why {
            return Some(why.clone());
        }
        let start = format!("{STORED_APPROXIMATION}{}: ", self.surface);
        messages.iter().find_map(|m| {
            m.as_ref()
                .strip_prefix(&start)
                .map(|why| format!("walk failed: {why}"))
        })
    }

    /// The report's line for the face, given why its surface is the
    /// stored approximation.
    pub fn note(&self, why: &str) -> String {
        format!(
            "face {}: its rolling-ball blend is the stored approximation, which may be {:.3} mm off it (its fit tolerance): {why}",
            self.face_record, self.fit_mm
        )
    }
}

/// Options for [`convert_file`].
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Millimetres per model unit. .f3d files store centimetres (10).
    pub scale: f64,
    /// How far (mm) a stored approximation of a rolling-ball blend or of
    /// its contact curve may be from the exact geometry (its fit
    /// tolerance): one farther off is replaced by the blend made from its
    /// definition and the contact curves by the blend along their
    /// parameter curves (mitcad#622: approximations a tenth of a
    /// millimetre off left a blend face's boundary open). The import's
    /// geometric tolerance.
    pub max_fit: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            scale: 10.0,
            max_fit: 0.01,
        }
    }
}

/// An ASM edge in the neutral model.
#[derive(Clone, Copy, Debug)]
enum EdgeRef {
    /// Neutral edge, and whether it runs along the ASM edge.
    Edge(usize, bool),
    /// Edge without a curve (a cone apex, a sphere pole) at this neutral
    /// vertex.
    Degenerate(usize),
}

/// Converts the bodies of the file (see [`body_records`]).
pub fn convert_file(file: &AsmFile, options: &Options) -> Vec<ConvertedBody> {
    body_records(file)
        .into_iter()
        .map(|(i, top)| {
            let mut b = convert_body(file, i, options);
            b.top_level = top;
            b
        })
        .collect()
}

/// The body records of a file with `true` for top-level bodies: first the
/// top-level entities that are bodies or belong to one (`.smb` files also
/// save faces and edges the design refers to, and assembly files only
/// those), each body once, in save order.
pub fn body_records(file: &AsmFile) -> Vec<(usize, bool)> {
    let mut out: Vec<(usize, bool)> = Vec::new();
    for i in file.top_level() {
        let top = file.records[i].type_name == "body";
        if let Some(b) = owner_body(file, i) {
            match out.iter_mut().find(|(r, _)| *r == b) {
                Some(entry) => entry.1 |= top,
                None => out.push((b, top)),
            }
        }
    }
    out
}

/// The body a topological entity belongs to, following owner pointers.
pub fn owner_body(file: &AsmFile, record: usize) -> Option<usize> {
    let mut r = record;
    for _ in 0..8 {
        let mut c = entity_cursor(file, r);
        let next = match file.records[r].base_type() {
            "body" => return Some(r),
            // next, shell, body
            "lump" => {
                c.ptr().ok()?;
                c.ptr().ok()?;
                c.ptr().ok()?
            }
            // next, subshell, face, wire, lump
            "shell" => {
                for _ in 0..4 {
                    c.ptr().ok()?;
                }
                c.ptr().ok()?
            }
            // next, loop, shell
            "face" => {
                c.ptr().ok()?;
                c.ptr().ok()?;
                c.ptr().ok()?
            }
            // next, coedge, face
            "loop" => {
                c.ptr().ok()?;
                c.ptr().ok()?;
                c.ptr().ok()?
            }
            // next, previous, partner, edge, sense, loop
            "coedge" => {
                for _ in 0..4 {
                    c.ptr().ok()?;
                }
                c.boolean().ok()?;
                c.ptr().ok()?
            }
            // start, start param, end, end param, coedge
            "edge" => {
                c.ptr().ok()?;
                c.double().ok()?;
                c.ptr().ok()?;
                c.double().ok()?;
                c.ptr().ok()?
            }
            // edge
            "vertex" => c.ptr().ok()?,
            _ => return None,
        };
        r = ptr_index(file, next)?;
    }
    None
}

/// The curve parameter nearest to `p`, and the curve's period (0 when not
/// closed).
pub fn project_on_curve(curve: &Curve, p: P3) -> (f64, f64) {
    use std::f64::consts::TAU;
    match curve {
        Curve::Line { origin, dir } => {
            let n = brep::dot(*dir, *dir);
            let t = if n > 0.0 {
                brep::dot(brep::sub(p, *origin), *dir) / n
            } else {
                0.0
            };
            (t, 0.0)
        }
        Curve::Ellipse {
            center,
            normal,
            major_dir,
            major,
            minor,
        } => {
            let d = brep::sub(p, *center);
            let y = brep::cross(*normal, *major_dir);
            let x = brep::dot(d, *major_dir) / major.max(f64::MIN_POSITIVE);
            let yv = brep::dot(d, y) / minor.max(f64::MIN_POSITIVE);
            (yv.atan2(x).rem_euclid(TAU), TAU)
        }
        _ => {
            let Some((a, b)) = curve.range() else {
                return (0.0, 0.0);
            };
            let closed =
                brep::dist(curve.eval(a), curve.eval(b)) < 1e-9 * (1.0 + brep::norm(curve.eval(a)));
            let period = if closed || matches!(curve, Curve::BSpline(s) if s.periodic) {
                b - a
            } else {
                0.0
            };
            // Samples, then a narrowing search around the nearest.
            let n = 256;
            let at = |i: usize| a + (b - a) * i as f64 / n as f64;
            let d2 = |t: f64| {
                let q = brep::sub(curve.eval(t), p);
                brep::dot(q, q)
            };
            let best = (0..=n)
                .min_by(|&i, &j| d2(at(i)).total_cmp(&d2(at(j))))
                .unwrap_or(0);
            let around = |best: usize| {
                let (mut lo, mut hi) = (at(best.saturating_sub(1)), at((best + 1).min(n)));
                for _ in 0..80 {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    if d2(m1) < d2(m2) {
                        hi = m2;
                    } else {
                        lo = m1;
                    }
                }
                (lo + hi) / 2.0
            };
            let t = around(best);
            // A closed curve's first and last samples are one point: a point
            // just behind its start lies nearest its end (mitcad#2929: an
            // edge round a closed curve but for a slit 0.1 mm wide, its end
            // found at the curve's start, came out a point). Only where it
            // is nearer by more than a rounding: a point at the start stays
            // at the start (at the end, an edge's range ran past its curve).
            let t = if period > 0.0 && (best == 0 || best == n) {
                let other = around(if best == 0 { n } else { 0 });
                let rounding = 1e-9 * (1.0 + brep::norm(p));
                if d2(other).sqrt() < d2(t).sqrt() - rounding {
                    other
                } else {
                    t
                }
            } else {
                t
            };
            (t, period)
        }
    }
}

/// The curve parameters of an edge from `a` to `b` along a curve, the edge
/// running with the curve (increasing parameter) or against it: the
/// second is past the first along the edge, a closed edge goes once
/// around.
fn parameters_at(curve: &Curve, a: P3, b: P3, against: bool) -> (f64, f64) {
    let (ta, period) = project_on_curve(curve, a);
    let (mut tb, _) = project_on_curve(curve, b);
    if period > 0.0 {
        let closed = brep::dist(a, b) <= 1e-9 * (1.0 + brep::norm(a));
        let tol = 1e-12 * period;
        if against {
            // ta > tb
            while ta <= tb + tol {
                tb -= period;
            }
            if closed && (ta - tb) < tol {
                tb -= period;
            }
        } else {
            while tb <= ta + tol {
                tb += period;
            }
        }
        if closed {
            tb = if against { ta - period } else { ta + period };
        }
    }
    (ta, tb)
}

/// What [`tidy_loop`] changed in a body's loops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoopTidy {
    /// Edges that ran out and back in one loop (a slit), left out.
    pub spurs: usize,
    /// Loops that passed a vertex twice, split there into loops of their
    /// own.
    pub pinches: usize,
}

/// The start vertex of a coedge.
fn coedge_start(edges: &[Edge], c: Coedge) -> usize {
    let v = edges[c.edge].vertices;
    if c.forward { v[0] } else { v[1] }
}

/// A loop made fit for the builder:
/// - An edge whose two coedges follow one another in the loop, out and
///   back, is a slit ending inside the face (a cylinder touching a plane
///   along a line keeps its line of contact so): it bounds nothing and is
///   left out.
/// - A loop of a planar face that passes a vertex twice (a hole touching
///   the boundary at a point is one loop with it) is split there into
///   simple loops sharing the vertex. On a periodic surface a closed edge
///   across the period passes its vertex twice in a simple loop.
///
/// Returns the loops, the slits left out and the splits made.
pub fn tidy_loop(
    mut coedges: Vec<Coedge>,
    edges: &[Edge],
    planar: bool,
) -> (Vec<Vec<Coedge>>, usize, usize) {
    let mut spurs = 0;
    loop {
        let n = coedges.len();
        let found = (0..n).find(|&i| {
            let (a, b) = (coedges[i], coedges[(i + 1) % n]);
            n >= 2 && a.edge == b.edge && a.forward != b.forward
        });
        let Some(i) = found else { break };
        let j = (i + 1) % n;
        let (lo, hi) = (i.min(j), i.max(j));
        coedges.remove(hi);
        coedges.remove(lo);
        spurs += 1;
    }
    if coedges.is_empty() {
        return (Vec::new(), spurs, 0);
    }
    if !planar {
        return (vec![coedges], spurs, 0);
    }
    // Split at the first vertex passed twice, until none is.
    let mut out = Vec::new();
    let mut pinches = 0;
    let mut work = vec![coedges];
    while let Some(lp) = work.pop() {
        let starts: Vec<usize> = lp.iter().map(|&c| coedge_start(edges, c)).collect();
        // Two parts that share an edge (the seam of a periodic face
        // between its boundary loops) stay one loop.
        let apart = |a: usize, b: usize| {
            let inner: std::collections::HashSet<usize> = lp[a..b].iter().map(|c| c.edge).collect();
            lp[..a]
                .iter()
                .chain(&lp[b..])
                .all(|c| !inner.contains(&c.edge))
        };
        let mut seen: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut split = None;
        'find: for (k, &v) in starts.iter().enumerate() {
            let before = seen.entry(v).or_default();
            for &first in before.iter() {
                if apart(first, k) {
                    split = Some((first, k));
                    break 'find;
                }
            }
            before.push(k);
        }
        match split {
            Some((a, b)) if b - a < lp.len() => {
                pinches += 1;
                let inner: Vec<Coedge> = lp[a..b].to_vec();
                let mut outer: Vec<Coedge> = lp[..a].to_vec();
                outer.extend_from_slice(&lp[b..]);
                // The part with the loop's first coedge first.
                let (first, second) = if a == 0 {
                    (inner, outer)
                } else {
                    (outer, inner)
                };
                if !second.is_empty() {
                    work.push(second);
                }
                work.push(first);
            }
            _ => out.push(lp),
        }
    }
    (out, spurs, pinches)
}

struct Ctx<'a> {
    file: &'a AsmFile,
    /// Entity -> record holding its data at an earlier history state
    /// (`None`: the entity did not exist then); see [`crate::asm::history`].
    view: Option<&'a View>,
    opt: Options,
    body: Body,
    issues: Vec<String>,
    vertex_map: IdMap<usize>,
    edge_map: IdMap<EdgeRef>,
    /// Edges without a curve (left out of their loops).
    degenerate_edges: usize,
    /// Loops made fit for the builder ([`tidy_loop`]).
    tidied: LoopTidy,
    /// ASM surface record -> (neutral surface, normal flipped); a
    /// [`Surface::Unknown`] where it does not decode.
    surface_map: IdMap<(usize, bool)>,
    /// Neutral surface -> the fit tolerance (mm) of a rolling-ball blend's
    /// stored approximation farther off than the import's tolerance, and
    /// why the approximation is the surface all the same (`None`: the
    /// builder makes the blend from its definition; mitcad#622).
    coarse_blends: HashMap<usize, (f64, Option<String>)>,
    /// The faces on such blends.
    stored_blends: Vec<StoredBlend>,
    /// Double-sided faces with material on both sides (ASM's containment
    /// "in"): faces embedded in a solid, which bound no volume
    /// ([`Body::drop_embedded_faces`], mitcad#2848).
    embedded_faces: Vec<usize>,
    /// Entities whose data lie elsewhere than `view` says: one more history
    /// state rolled back ([`convert_body_prefix`]); checked first.
    overlay: Option<&'a View>,
    /// The conversion stops before the face or edge past this many
    /// ([`convert_body_prefix`]).
    limit: Limit,
    /// It stopped there, before the next face or edge.
    stopped: Option<Stop>,
    /// The offsets checked against their definition, kept for the curves
    /// on them, and the stats (mitcad#5341).
    offsets: Offsets,
}

/// An offset stored with its approximation, as checked against its
/// definition, and what the check gave (mitcad#5341). The key is the
/// whole definition: the support, the distance, the approximation and its
/// fit tolerance (and the support's chart where the check depends on it).
struct OffsetEntry<T> {
    distance: u64,
    fit: u64,
    support: AsmSurface,
    support_chart: Option<Chart>,
    approx: Bs3Surface,
    value: T,
}

impl<T> OffsetEntry<T> {
    fn is(
        &self,
        support: &AsmSurface,
        support_chart: Option<&Chart>,
        distance: f64,
        approx: &Bs3Surface,
        fit: f64,
    ) -> bool {
        self.distance == distance.to_bits()
            && self.fit == fit.to_bits()
            && self.approx.ctrl.len() == approx.ctrl.len()
            && self.support_chart.as_ref() == support_chart
            && self.support == *support
            && self.approx == *approx
    }
}

/// An offset checked by [`Ctx::offset_from_definition`]: the offset made,
/// with whether its normal runs against the approximation's.
type FromDefinition = OffsetEntry<Option<(Surface, bool)>>;

/// An offset checked by [`Ctx::offset_on_definition`]: the offset made,
/// with the map of the file's parameters onto its.
type OnDefinition = OffsetEntry<Option<(Surface, ParamMap)>>;

/// The offsets a conversion checked against their definition
/// ([`Ctx::offset_from_definition`], [`Ctx::offset_on_definition`]),
/// each once (mitcad#5341): a face's offset is checked for its surface
/// and again for each curve of its edges on it (an intcurve carries its
/// own copy of the surface), and each check evaluates the approximation,
/// the support and their normals at nine points (an extrusion support at
/// 512 samples along its profile for each).
#[derive(Default)]
struct Offsets {
    stats: Cell<OffsetStats>,
    from_definition: RefCell<Vec<FromDefinition>>,
    on_definition: RefCell<Vec<OnDefinition>>,
    /// Checks running (one inside another is timed with it).
    depth: Cell<usize>,
}

impl Offsets {
    fn count(&self, f: impl FnOnce(&mut OffsetStats)) {
        let mut stats = self.stats.get();
        f(&mut stats);
        self.stats.set(stats);
    }

    /// `check`, its time added to the stats' unless it runs inside another
    /// check.
    fn timed<T>(&self, check: impl FnOnce() -> T) -> T {
        let outer = self.depth.get() == 0;
        self.depth.set(self.depth.get() + 1);
        let started = std::time::Instant::now();
        let value = check();
        self.depth.set(self.depth.get().saturating_sub(1));
        if outer {
            let seconds = started.elapsed().as_secs_f64();
            self.count(|s| s.seconds += seconds);
        }
        value
    }
}

fn unit(v: P3) -> P3 {
    brep::normalize(v)
}

/// Header fields common to entity records: attribute, history id, and one
/// more pointer. Returns a cursor after them.
fn entity_cursor(file: &AsmFile, record: usize) -> Cursor<'_> {
    Cursor::new(&file.tokens, file.records[record].fields.start + 3)
}

fn ptr_index(file: &AsmFile, p: i64) -> Option<usize> {
    file.record_of(p)
}

/// Upper bound for linked lists (faces of a shell, coedges of a loop).
const MAX_LIST: usize = 1_000_000;

/// The most entries a linked list of `file` can have (lumps of a body,
/// shells of a lump, faces of a shell, loops of a face, coedges of a
/// loop): each entry is a record of its own, so a list longer than the
/// file has records runs in a cycle (mitcad#1081: a shell list that
/// pointed back into itself grew a lump's shells without end).
fn list_bound(file: &AsmFile) -> usize {
    file.records.len().min(MAX_LIST)
}

/// Angles (rad) within this of each other are the same: the geometry
/// kernel's angular precision.
const ANGULAR: f64 = 1e-12;

/// A cone's half angle from its sine and cosine; zero within [`ANGULAR`]
/// (a cylinder, which the cone parametrizes the same way): a file may keep
/// a thread's cylinder as a cone of 1e-13 rad, its apex 1e14 mm away, on
/// which the geometry kernel's intersections lose their curves
/// (mitcad#389).
fn cone_half_angle(sin: f64, cos: f64) -> f64 {
    match (sin / cos).atan() {
        a if a.abs() <= ANGULAR => 0.0,
        a => a,
    }
}

/// How far (mm) a point may be from where an analytic surface found for a
/// procedural one ([`as_cylinder`], [`Ctx::analytic_blend`]) puts it: the
/// import's baseline geometric tolerance of tests.
const ANALYTIC_FIT: f64 = 1e-6;

/// A circle (mm): its centre, the unit normal it runs counter-clockwise
/// about, its radius and the unit direction to its point at the start of
/// its parameter range.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Circle {
    center: P3,
    normal: P3,
    radius: f64,
    start: P3,
}

/// The circle a curve is (an arc of): a circular ellipse, or a B-spline
/// whose points (16 in each knot span) lie on the circle through three of
/// them within a billionth of its radius (a rational quadratic circle, as
/// files store the slices of round blends and the profiles of round
/// extrusions), those three points spanning at least a thousandth of the
/// radius. `None` for other curves.
fn circle_of(curve: &Curve) -> Option<Circle> {
    match curve {
        Curve::Ellipse {
            center,
            normal,
            major_dir,
            major,
            minor,
        } if (major - minor).abs() <= 1e-12 * major.abs() && *major > 0.0 => Some(Circle {
            center: *center,
            normal: unit(*normal),
            radius: *major,
            start: unit(*major_dir),
        }),
        Curve::BSpline(b) => {
            let (a, z) = b.range();
            let p = |s: f64| b.eval(a + (z - a) * s);
            let (p0, p1, p2) = (p(0.0), p(1.0 / 3.0), p(2.0 / 3.0));
            let (u, v) = (brep::sub(p0, p2), brep::sub(p1, p2));
            let w = brep::cross(u, v);
            let w2 = brep::dot(w, w);
            if w2 <= 0.0 || !w2.is_finite() {
                return None;
            }
            // The circumcentre of the three points.
            let center = brep::add(
                p2,
                brep::scale(
                    brep::cross(
                        brep::sub(
                            brep::scale(v, brep::dot(u, u)),
                            brep::scale(u, brep::dot(v, v)),
                        ),
                        w,
                    ),
                    0.5 / w2,
                ),
            );
            let radius = brep::dist(p0, center);
            // Three points (nearly) on a line give a circle of a huge
            // radius, and a tolerance in billionths of it would take any
            // curve near that line for an arc of it: a profile of a line
            // and an arc was taken for a circle 3e16 mm wide, its faces'
            // vertices then mm off their cylinder (mitcad_private#198). An
            // arc whose points span less than a thousandth of its radius
            // (under a milliradian) is no circle here.
            let span = brep::dist(p0, p1)
                .max(brep::dist(p1, p2))
                .max(brep::dist(p0, p2));
            if radius.is_nan() || radius > 1e3 * span {
                return None;
            }
            let normal = unit(brep::cross(brep::sub(p1, p0), brep::sub(p2, p0)));
            let tol = 1e-9 * radius.max(1.0);
            let n = 16 * b.knots.len().max(2);
            let on = (0..=n).all(|i| {
                let q = p(i as f64 / n as f64);
                (brep::dist(q, center) - radius).abs() <= tol
                    && brep::dot(brep::sub(q, center), normal).abs() <= tol
            });
            (on && radius > 0.0).then(|| Circle {
                center,
                normal,
                radius,
                start: unit(brep::sub(p0, center)),
            })
        }
        _ => None,
    }
}

/// Unit vectors `a` and `b` are parallel (or opposite) within the angular
/// precision.
fn parallel(a: P3, b: P3) -> bool {
    brep::norm(brep::cross(unit(a), unit(b))) <= 1e-9
}

/// The cylinder a surface swept from `curve` along `dir` is, where the
/// curve is a circle (an arc of one) about `dir` (mitcad_private#198: a
/// round extrusion is a cylinder, which OCCT's fillets, offsets and the
/// import's face matching take better than a swept B-spline), and with
/// `true` where the cylinder's natural normal (outwards) runs against the
/// extrusion's (`dcurve/du x dir`, outwards for a circle running
/// counter-clockwise about `dir`).
fn as_cylinder(curve: &Curve, dir: P3) -> Option<(Surface, bool)> {
    let circle = circle_of(curve)?;
    if !parallel(circle.normal, dir) {
        return None;
    }
    Some((
        Surface::Cone {
            origin: circle.center,
            axis: unit(dir),
            ref_dir: circle.start,
            radius: circle.radius,
            half_angle: 0.0,
        },
        brep::dot(circle.normal, dir) < 0.0,
    ))
}

/// The point of a surface the builder makes of which `p` is an offset, and
/// the surface's natural unit normal there (mitcad#5236): of a B-spline at
/// the parameters `(u, v)` (an offset keeps its support's parameters); of
/// a cone or a cylinder (OCCT's, its natural normal outwards) and of a
/// linear extrusion of an ellipse or a B-spline (natural normal `dcurve/du
/// x dir`) the point nearest `p`: on an extrusion its profile's point
/// nearest `p` seen along the direction, among 512 samples and refined by
/// golden sections. `None` for other surfaces, and for parameters off the
/// B-spline.
fn offset_foot(basis: &Surface, p: P3, u: f64, v: f64) -> Option<(P3, P3)> {
    match basis {
        Surface::BSpline(b) => {
            let (u0, u1) = b.u_range();
            let (v0, v1) = b.v_range();
            if u < u0 || u > u1 || v < v0 || v > v1 {
                return None;
            }
            Some((b.eval(u, v), b.normal(u, v)))
        }
        Surface::Cone {
            origin,
            axis,
            radius,
            half_angle,
            ..
        } => {
            // In the half plane through the axis and `p`: `p` at the
            // radius `rho` and height `h`, the generator `(radius + w sin,
            // w cos)` and its normal `(cos, -sin)`.
            let z = unit(*axis);
            let q = brep::sub(p, *origin);
            let h = brep::dot(q, z);
            let radial = brep::sub(q, brep::scale(z, h));
            let rho = brep::norm(radial);
            if rho == 0.0 {
                return None;
            }
            let (sin, cos) = half_angle.sin_cos();
            let normal = brep::sub(brep::scale(radial, cos / rho), brep::scale(z, sin));
            let off = (rho - radius) * cos - h * sin;
            Some((brep::sub(p, brep::scale(normal, off)), normal))
        }
        Surface::Extrusion { curve, dir } => {
            let dir = unit(*dir);
            // An ellipse is searched over a turn, and on past its ends (a
            // periodic B-spline too).
            let (a, b, periodic) = match curve {
                Curve::Ellipse { .. } => (0.0, std::f64::consts::TAU, true),
                Curve::BSpline(c) => {
                    let (a, b) = c.range();
                    (a, b, c.periodic)
                }
                _ => return None,
            };
            let within = |t: f64| if periodic { t } else { t.clamp(a, b) };
            // `p` less the profile's point at `t`, square to the direction.
            let across = |t: f64| {
                let q = brep::sub(p, curve.eval(t));
                brep::sub(q, brep::scale(dir, brep::dot(q, dir)))
            };
            let gap = |t: f64| brep::norm(across(t));
            const SAMPLES: usize = 512;
            let at = |i: usize| a + (b - a) * i as f64 / SAMPLES as f64;
            // Each sample's gap once (mitcad#5341), the first nearest.
            let gaps: Vec<f64> = (0..=SAMPLES).map(|i| gap(at(i))).collect();
            let nearest = (0..=SAMPLES).min_by(|&i, &j| gaps[i].total_cmp(&gaps[j]))?;
            let step = (b - a) / SAMPLES as f64;
            let mut lo = within(at(nearest) - step);
            let mut hi = within(at(nearest) + step);
            for _ in 0..100 {
                let m1 = lo + (hi - lo) / 3.0;
                let m2 = hi - (hi - lo) / 3.0;
                if gap(m1) < gap(m2) {
                    hi = m2;
                } else {
                    lo = m1;
                }
            }
            let t = 0.5 * (lo + hi);
            let h = (b - a) * 1e-7;
            let tangent = brep::sub(curve.eval(within(t + h)), curve.eval(within(t - h)));
            let normal = brep::normalize(brep::cross(tangent, dir));
            Some((brep::sub(p, across(t)), normal))
        }
        _ => None,
    }
}

/// An affine map of surface parameters, from the file's `(u, v)` onto the
/// parameters of the surface the builder makes: `(u[0] u + u[1] v + u[2],
/// v[0] u + v[1] v + v[2])` (mitcad#5259). Exact on parameter curves: a
/// B-spline's poles mapped so are the mapped curve, rational ones too.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ParamMap {
    u: [f64; 3],
    v: [f64; 3],
}

impl ParamMap {
    /// The same parameters.
    const IDENTITY: ParamMap = ParamMap {
        u: [1.0, 0.0, 0.0],
        v: [0.0, 1.0, 0.0],
    };

    /// `v` times `k`, `u` as it is (a rolling ball's: its spine's).
    fn scaled_v(k: f64) -> ParamMap {
        ParamMap {
            u: [1.0, 0.0, 0.0],
            v: [0.0, k, 0.0],
        }
    }

    fn apply(&self, u: f64, v: f64) -> [f64; 2] {
        [
            self.u[0] * u + self.u[1] * v + self.u[2],
            self.v[0] * u + self.v[1] * v + self.v[2],
        ]
    }
}

/// The point at the parameters `(u, v)` of an offset surface the builder
/// makes of a B-spline or a linear extrusion (OCCT's offset surface: the
/// basis's point moved by the distance along its natural normal; of an
/// extrusion `dcurve/du x dir`, the profile's tangent taken by central
/// differences), `None` for other surfaces and degenerate normals
/// (mitcad#5259).
fn made_offset_point(surface: &Surface, u: f64, v: f64) -> Option<P3> {
    let Surface::Offset { basis, distance } = surface else {
        return None;
    };
    let (p, normal) = match &**basis {
        Surface::BSpline(b) => (b.eval(u, v), b.normal(u, v)),
        Surface::Extrusion { curve, dir } => {
            let dir = unit(*dir);
            // Within a bounded profile's range (a periodic one wraps).
            let periodic = matches!(curve, Curve::BSpline(b) if b.periodic);
            let (lo, hi, h) = match curve.range() {
                Some((a, b)) if !periodic => (a, b, (b - a).abs().max(1.0) * 1e-7),
                Some((a, b)) => (
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    (b - a).abs().max(1.0) * 1e-7,
                ),
                None => (f64::NEG_INFINITY, f64::INFINITY, 1e-7),
            };
            let tangent = brep::sub(curve.eval((u + h).min(hi)), curve.eval((u - h).max(lo)));
            let normal = brep::cross(tangent, dir);
            if brep::norm(normal) == 0.0 {
                return None;
            }
            (
                brep::add(curve.eval(u), brep::scale(dir, v)),
                brep::normalize(normal),
            )
        }
        _ => return None,
    };
    let q = brep::add(p, brep::scale(normal, *distance));
    q.iter().all(|x| x.is_finite()).then_some(q)
}

/// The curve moved by `by`.
fn translated(c: &Curve, by: P3) -> Result<Curve, GeomError> {
    let mut out = c.clone();
    match &mut out {
        Curve::Line { origin, .. } => *origin = brep::add(*origin, by),
        Curve::Ellipse { center, .. } => *center = brep::add(*center, by),
        Curve::BSpline(b) => b.poles.iter_mut().for_each(|p| *p = brep::add(*p, by)),
        Curve::Interpolated { points, .. } => {
            points.iter_mut().for_each(|p| *p = brep::add(*p, by))
        }
        Curve::Helix(h) => h.center = brep::add(h.center, by),
        Curve::OnSurface { .. } => {
            return Err(GeomError(
                "a curve on a surface the builder makes, moved".into(),
            ));
        }
        Curve::Unknown(why) => return Err(GeomError(why.clone())),
    }
    Ok(out)
}

/// An ASM B-spline curve (end knots of multiplicity `degree`) as a neutral
/// one, its poles scaled by `s`.
fn bspline_curve_scaled(b: &Bs3Curve, s: f64) -> Result<BSplineCurve, GeomError> {
    let mut mults = b.mults.clone();
    let n = mults.len();
    if n == 0 {
        return Err(GeomError("invalid B-spline curve".into()));
    }
    mults[0] += 1;
    mults[n - 1] += 1;
    let poles = b
        .ctrl
        .iter()
        .map(|c| [c[0] * s, c[1] * s, c[2] * s])
        .collect();
    let weights = b.rational.then(|| b.ctrl.iter().map(|c| c[3]).collect());
    let out = BSplineCurve {
        degree: b.degree,
        knots: b.knots.clone(),
        mults,
        poles,
        weights,
        periodic: b.closure == 2,
    };
    if !out.is_valid() {
        return Err(GeomError("invalid B-spline curve".into()));
    }
    Ok(out)
}

impl<'a> Ctx<'a> {
    fn issue(&mut self, msg: String) {
        if self.issues.len() < 200 {
            self.issues.push(msg);
        }
    }

    /// The record holding an entity's data at the converted history state:
    /// the entity's own record unless rolling back.
    fn data(&self, entity: usize) -> Result<usize, GeomError> {
        let at = self
            .overlay
            .and_then(|o| o.get(&entity))
            .or_else(|| self.view.and_then(|v| v.get(&entity)));
        match at {
            None => Ok(entity),
            Some(Some(r)) => Ok(*r),
            Some(None) => Err(GeomError(format!(
                "entity {entity} does not exist at this history state"
            ))),
        }
    }

    /// A cursor after the entity header of the entity's data record.
    fn cursor(&self, entity: usize) -> Result<Cursor<'a>, GeomError> {
        Ok(entity_cursor(self.file, self.data(entity)?))
    }

    fn type_name(&self, entity: usize) -> Result<&'a str, GeomError> {
        Ok(&self.file.records[self.data(entity)?].type_name)
    }

    fn expect_type(&self, record: usize, base: &str) -> Result<(), GeomError> {
        let r = &self.file.records[self.data(record)?];
        if r.base_type() == base || r.type_name.ends_with(&format!("-{base}")) {
            Ok(())
        } else {
            Err(GeomError(format!(
                "record {record} is {} instead of {base}",
                r.type_name
            )))
        }
    }

    fn vertex(&mut self, record: usize) -> Result<usize, GeomError> {
        if let Some(&v) = self.vertex_map.get(&record) {
            return Ok(v);
        }
        self.expect_type(record, "vertex")?;
        let mut c = self.cursor(record)?;
        c.ptr()?; // edge
        // Which end of the edge; files of ASM 208 and before have none.
        if !matches!(c.peek(), Some(crate::asm::Token::Ptr(_))) {
            c.int()?;
        }
        let point_rec = ptr_index(self.file, c.ptr()?)
            .ok_or_else(|| GeomError("vertex without point".into()))?;
        let mut tolerance = 0.0;
        if self.type_name(record)? == "tvertex-vertex" {
            // int, then two tolerances (the larger one is used).
            let _ = c.int();
            if let (Ok(a), Ok(b)) = (c.double(), c.double()) {
                tolerance = a.max(b) * self.opt.scale;
            }
        }
        self.expect_type(point_rec, "point")?;
        let mut pc = self.cursor(point_rec)?;
        let p = brep::scale(pc.point()?, self.opt.scale);
        self.body.vertices.push(Vertex {
            point: p,
            tolerance,
        });
        let v = self.body.vertices.len() - 1;
        self.vertex_map.insert(record, v);
        Ok(v)
    }

    fn bspline_curve(&self, b: &Bs3Curve) -> Result<BSplineCurve, GeomError> {
        bspline_curve_scaled(b, self.opt.scale)
    }

    fn bspline_surface(&self, b: &Bs3Surface) -> Result<BSplineSurface, GeomError> {
        let s = self.opt.scale;
        let mut um = b.u_mults.clone();
        let mut vm = b.v_mults.clone();
        let (nu_k, nv_k) = (um.len(), vm.len());
        um[0] += 1;
        um[nu_k - 1] += 1;
        vm[0] += 1;
        vm[nv_k - 1] += 1;
        // Stored with u varying fastest; the neutral model is u-major.
        let mut poles = Vec::with_capacity(b.nu * b.nv);
        let mut weights = Vec::with_capacity(b.nu * b.nv);
        for iu in 0..b.nu {
            for iv in 0..b.nv {
                let c = b.ctrl[iv * b.nu + iu];
                poles.push([c[0] * s, c[1] * s, c[2] * s]);
                weights.push(c[3]);
            }
        }
        let out = BSplineSurface {
            u_degree: b.u_degree,
            v_degree: b.v_degree,
            u_knots: b.u_knots.clone(),
            u_mults: um,
            v_knots: b.v_knots.clone(),
            v_mults: vm,
            nu: b.nu,
            nv: b.nv,
            poles,
            weights: b.rational.then_some(weights),
            u_periodic: b.u_closure == 2,
            v_periodic: b.v_closure == 2,
            u_closed: b.u_closure == 1,
            v_closed: b.v_closure == 1,
        };
        if !out.is_valid() {
            return Err(GeomError("invalid B-spline surface".into()));
        }
        Ok(out)
    }

    /// Neutral curve and the factor `k` so that neutral parameter = `k * t`
    /// for ASM curve parameter `t`.
    fn curve(&self, c: &AsmCurve) -> Result<(Curve, f64), GeomError> {
        let s = self.opt.scale;
        match c {
            AsmCurve::Straight { root, dir } => {
                let len = brep::norm(*dir);
                if len == 0.0 {
                    return Err(GeomError("straight curve without direction".into()));
                }
                Ok((
                    Curve::Line {
                        origin: brep::scale(*root, s),
                        dir: unit(*dir),
                    },
                    len * s,
                ))
            }
            AsmCurve::Ellipse {
                center,
                normal,
                major,
                ratio,
            } => {
                let r = brep::norm(*major);
                if r == 0.0 || *ratio <= 0.0 {
                    return Err(GeomError("degenerate ellipse".into()));
                }
                if *ratio > 1.0 + 1e-12 {
                    return Err(GeomError("ellipse with ratio > 1".into()));
                }
                let normal = unit(*normal);
                let major_dir = unit(*major);
                let minor = if (*ratio - 1.0).abs() <= 1e-12 {
                    r * s
                } else {
                    r * ratio * s
                };
                Ok((
                    Curve::Ellipse {
                        center: brep::scale(*center, s),
                        normal,
                        major_dir,
                        major: r * s,
                        minor,
                    },
                    1.0,
                ))
            }
            AsmCurve::Int {
                reversed,
                subtype,
                geom,
            } => {
                let k = if *reversed { -1.0 } else { 1.0 };
                match geom {
                    IntGeom::BSpline(b) => Ok((Curve::BSpline(self.bspline_curve(b)?), k)),
                    IntGeom::Helix {
                        range,
                        center,
                        major,
                        minor,
                        pitch,
                        taper,
                    } => {
                        // Exactly (mitcad_private#198: before, interpolated
                        // through 48 samples a turn).
                        let (lo, hi) = (range[0].min(range[1]), range[0].max(range[1]));
                        if hi <= lo {
                            return Err(GeomError(format!("{subtype}: an empty helix")));
                        }
                        let turns = (hi - lo) / std::f64::consts::TAU;
                        let spans = brep::helix_spans(turns, MAX_HELIX_CURVE_SPANS)
                            .unwrap_or(MAX_HELIX_CURVE_SPANS);
                        Ok((
                            Curve::Helix(Helix {
                                center: brep::scale(*center, s),
                                major: brep::scale(*major, s),
                                minor: brep::scale(*minor, s),
                                pitch: brep::scale(*pitch, s),
                                scale: 1.0,
                                growth: *taper,
                                range: [lo, hi],
                                spans,
                            }),
                            k,
                        ))
                    }
                    IntGeom::OnSurface {
                        chart,
                        pcurve,
                        params,
                    } => Ok((self.curve_on_surface(chart, pcurve, params)?, k)),
                    // A blend's contact curve: the blend along its
                    // parameter curve where the stored approximation is
                    // farther off than the import's tolerance (mitcad#622),
                    // as the blend is made.
                    // A shell's inner face's iso-parameter line the same,
                    // where the face is the offset made from its
                    // definition (mitcad#5236).
                    IntGeom::Approximated { approx, fit, exact } => {
                        if fit * self.opt.scale > self.opt.max_fit
                            && let IntGeom::OnSurface {
                                chart,
                                pcurve,
                                params,
                            } = &**exact
                            && self.on_definition(chart)
                            && let Ok(c) = self.curve_on_surface(chart, pcurve, params)
                        {
                            return Ok((c, k));
                        }
                        Ok((Curve::BSpline(self.bspline_curve(approx)?), k))
                    }
                    IntGeom::Unsupported(why) => Err(GeomError(format!("{subtype}: {why}"))),
                }
            }
        }
    }

    /// A surface curve stored without its approximation: its support
    /// surface along its parameter curve, at the parameter curve's
    /// parameter. On a plane the B-spline of the parameter curve's poles
    /// carried onto the plane (exact); on other surfaces the curve through
    /// its points at the approximation's knots (else the parameter curve's)
    /// and 16 more in each span, as the approximation was made
    /// (mitcad#589).
    fn curve_on_surface(
        &self,
        chart: &Chart,
        pcurve: &Bs2Curve,
        params: &[f64],
    ) -> Result<Curve, GeomError> {
        let s = self.opt.scale;
        if let Chart::Procedural(surface) = chart {
            // A surface the builder makes: passed on with the parameter
            // curve, its v carried as the surface's (a rolling ball's v is
            // its spine's, `k` times the file's).
            // The surface is made over the v the curve spans.
            // A blend stored with an approximation close enough: the curve
            // on it, as on other B-spline surfaces.
            if let AsmSurface::Spline {
                geom: SplineGeom::RollingBall(rb),
                ..
            } = &**surface
                && let Some(approx) = self.stored_blend(rb)
            {
                return self.curve_on_surface(
                    &Chart::Spline(Box::new(approx.clone())),
                    pcurve,
                    params,
                );
            }
            // An offset stored with its approximation: the offset made from
            // its definition along the parameter curve carried onto its
            // parameters (mitcad#5236, of an extrusion mitcad#5259); where
            // the approximation is its surface, or the parameters are not
            // carried, the curve on that, as before.
            let made = match &**surface {
                AsmSurface::Spline {
                    geom:
                        SplineGeom::Offset {
                            support,
                            distance,
                            approx: Some(approx),
                            fit,
                            support_chart,
                            ..
                        },
                    ..
                } => match self.offset_on_definition(
                    support,
                    support_chart.as_deref(),
                    *distance,
                    approx,
                    *fit,
                ) {
                    Some(made) => {
                        self.offsets.count(|s| s.curves += 1);
                        Some(made)
                    }
                    None => {
                        return self.curve_on_surface(
                            &Chart::Spline(approx.clone()),
                            pcurve,
                            params,
                        );
                    }
                },
                _ => None,
            };
            let (surface, map) = match (made, &**surface) {
                (Some(made), _) => made,
                (
                    None,
                    AsmSurface::Spline {
                        geom: SplineGeom::RollingBall(rb),
                        ..
                    },
                ) => {
                    let vs = pcurve.ctrl.iter().map(|p| p[1]);
                    let lo = vs.clone().fold(f64::INFINITY, f64::min);
                    let hi = vs.fold(f64::NEG_INFINITY, f64::max);
                    let (surface, k) = self.rolling_ball(rb, Some([lo, hi]))?;
                    (surface, ParamMap::scaled_v(k))
                }
                (None, surface) => (self.surface_geom(surface)?.0, ParamMap::IDENTITY),
            };
            let mut mults = pcurve.mults.clone();
            let n = mults.len();
            mults[0] += 1;
            mults[n - 1] += 1;
            let pcurve = BSplineCurve2d {
                degree: pcurve.degree,
                knots: pcurve.knots.clone(),
                mults,
                poles: pcurve.ctrl.iter().map(|p| map.apply(p[0], p[1])).collect(),
                weights: pcurve
                    .rational
                    .then(|| pcurve.ctrl.iter().map(|p| p[2]).collect()),
            };
            if !pcurve.is_valid() {
                return Err(GeomError("invalid parameter curve".into()));
            }
            return Ok(Curve::OnSurface {
                surface: Box::new(surface),
                pcurve,
            });
        }
        let as_3d = |f: &dyn Fn(f64, f64) -> P3| Bs3Curve {
            degree: pcurve.degree,
            rational: pcurve.rational,
            closure: pcurve.closure,
            knots: pcurve.knots.clone(),
            mults: pcurve.mults.clone(),
            ctrl: pcurve
                .ctrl
                .iter()
                .map(|p| {
                    let q = f(p[0], p[1]);
                    [q[0], q[1], q[2], p[2]]
                })
                .collect(),
        };
        if let Chart::Plane { .. } = chart {
            let on_plane = as_3d(&|u, v| chart.eval(u, v).unwrap_or([0.0; 3]));
            return Ok(Curve::BSpline(self.bspline_curve(&on_plane)?));
        }
        // The parameter curve itself, unscaled.
        let mut uv = bspline_curve_scaled(&as_3d(&|u, v| [u, v, 0.0]), 1.0)?;
        uv.periodic = false;
        let surface = match chart {
            Chart::Spline(b) => Some(self.bspline_surface(b)?),
            _ => None,
        };
        let (a, b) = uv.range();
        let mut knots: Vec<f64> = params
            .iter()
            .copied()
            .filter(|t| *t >= a && *t <= b)
            .collect();
        if knots.len() < 2 {
            knots = pcurve
                .knots
                .iter()
                .copied()
                .filter(|t| *t >= a && *t <= b)
                .collect();
        }
        knots.sort_by(f64::total_cmp);
        knots.dedup();
        if knots.first() != Some(&a) {
            knots.insert(0, a);
        }
        if knots.last() != Some(&b) {
            knots.push(b);
        }
        let per_span = (16usize).min(20_000 / knots.len().max(1)).max(2);
        let mut ts = Vec::with_capacity(knots.len() * per_span + 1);
        for w in knots.windows(2) {
            for i in 0..per_span {
                ts.push(w[0] + (w[1] - w[0]) * i as f64 / per_span as f64);
            }
        }
        ts.push(b);
        let mut points = Vec::with_capacity(ts.len());
        for &t in &ts {
            let p = uv.eval(t);
            let q = match &surface {
                Some(bs) => bs.eval(p[0], p[1]),
                None => brep::scale(
                    chart
                        .eval(p[0], p[1])
                        .ok_or_else(|| GeomError("a surface curve's support".into()))?,
                    s,
                ),
            };
            points.push(q);
        }
        Ok(Curve::Interpolated { params: ts, points })
    }

    fn edge(&mut self, record: usize) -> Result<EdgeRef, GeomError> {
        if let Some(e) = self.edge_map.get(&record) {
            return Ok(*e);
        }
        self.expect_type(record, "edge")?;
        let mut c = self.cursor(record)?;
        let v0 = ptr_index(self.file, c.ptr()?)
            .ok_or_else(|| GeomError("edge without start vertex".into()))?;
        let p0 = c.double()?;
        let v1 = ptr_index(self.file, c.ptr()?)
            .ok_or_else(|| GeomError("edge without end vertex".into()))?;
        let p1 = c.double()?;
        c.ptr()?; // coedge
        let curve_rec = ptr_index(self.file, c.ptr()?);
        let sense_reversed = c.boolean()?;
        let _convexity = c.string().ok();
        let mut tolerance = 0.0;
        if self.type_name(record)? == "tedge-edge"
            && let Ok(t) = c.double()
        {
            tolerance = t * self.opt.scale;
        }
        let va = self.vertex(v0)?;
        let vb = self.vertex(v1)?;
        let Some(curve_rec) = curve_rec else {
            // Degenerate edge (no curve), e.g. at a cone apex: the face
            // gets a point loop (when the loop has no other edges), or
            // OCCT's healing adds its own degenerated edge.
            self.degenerate_edges += 1;
            let e = EdgeRef::Degenerate(va);
            self.edge_map.insert(record, e);
            return Ok(e);
        };
        // A curve that does not decode: the edge is kept on an unknown
        // curve, so that its loops stay closed (mitcad_private#198; before,
        // it left them). The builder leaves it out.
        let decoded = self
            .data(curve_rec)
            .and_then(|r| geom::curve_record(self.file, r))
            .and_then(|c| self.curve(&c));
        let (curve, k) = match decoded {
            Ok(decoded) => decoded,
            Err(e) => {
                let name = self.file.records[record].type_name.clone();
                self.issue(format!("edge {record} ({name}): {e}"));
                (Curve::Unknown(e.0), 1.0)
            }
        };
        // Edge parameters are along the edge; a reversed edge runs against
        // its curve, whose parameter is then the negated edge parameter.
        let sigma = if sense_reversed { -1.0 } else { 1.0 };
        let unknown = matches!(curve, Curve::Unknown(_));
        let (g0, g1) = if unknown && (p0.is_nan() || p1.is_nan()) {
            (0.0, 1.0)
        } else if p0.is_nan() || p1.is_nan() {
            // Older text files store no edge parameters: where the
            // vertices lie on the curve (along the edge's direction).
            let a = self.body.vertices[va].point;
            let b = self.body.vertices[vb].point;
            parameters_at(&curve, a, b, sense_reversed)
        } else {
            (k * sigma * p0, k * sigma * p1)
        };
        let (mut t, vertices, along) = if g0 <= g1 {
            ([g0, g1], [va, vb], true)
        } else {
            ([g1, g0], [vb, va], false)
        };
        // Approximations end where the definition's parameter range ends;
        // edge parameters may overshoot by rounding.
        // On periodic curves an edge may cross the seam instead.
        let periodic = matches!(&curve, Curve::BSpline(b) if b.periodic);
        if let Some((a, b)) = curve.range() {
            if periodic {
                if t[1] - t[0] > (b - a) * (1.0 + 1e-9) {
                    self.issue(format!("edge {record}: longer than its periodic curve"));
                }
            } else {
                let excess = (a - t[0]).max(t[1] - b);
                if excess > 1e-3 * (b - a) {
                    self.issue(format!(
                        "edge {record}: parameters [{}, {}] exceed the curve range [{a}, {b}]",
                        t[0], t[1]
                    ));
                }
                t = [t[0].clamp(a, b), t[1].clamp(a, b)];
            }
        }
        if self.body.edges.len() >= self.limit.edges {
            self.stopped = Some(Stop::Edge);
            return Err(GeomError("stopped before this edge".into()));
        }
        self.body.curves.push(curve);
        let ci = self.body.curves.len() - 1;
        self.body.edges.push(Edge {
            curve: ci,
            t,
            vertices,
            tolerance,
        });
        let e = EdgeRef::Edge(self.body.edges.len() - 1, along);
        self.edge_map.insert(record, e);
        Ok(e)
    }

    /// Neutral surface for an ASM surface; `flip` when the neutral natural
    /// normal is opposite to the ASM surface normal.
    fn surface_geom(&self, s: &AsmSurface) -> Result<(Surface, bool), GeomError> {
        let k = self.opt.scale;
        match s {
            AsmSurface::Plane {
                root,
                normal,
                u_dir,
            } => Ok((
                Surface::Plane {
                    origin: brep::scale(*root, k),
                    normal: unit(*normal),
                    u_dir: unit(*u_dir),
                },
                false,
            )),
            AsmSurface::Cone {
                center,
                normal,
                major,
                ratio,
                sin,
                cos,
            } => {
                if cos.abs() < 1e-12 {
                    return Err(GeomError("planar cone (cos = 0)".into()));
                }
                if (*ratio - 1.0).abs() > 1e-9 {
                    if *sin != 0.0 {
                        return Err(GeomError(format!("elliptic cone (ratio {ratio})")));
                    }
                    // Elliptic cylinder: the base ellipse swept along the
                    // axis; for a counter-clockwise ellipse the extrusion
                    // normal points away from the axis, as for cones.
                    let (curve, _) = self.curve(&AsmCurve::Ellipse {
                        center: *center,
                        normal: *normal,
                        major: *major,
                        ratio: *ratio,
                    })?;
                    return Ok((
                        Surface::Extrusion {
                            curve,
                            dir: unit(*normal),
                        },
                        *cos < 0.0,
                    ));
                }
                let half_angle = cone_half_angle(*sin, *cos);
                Ok((
                    Surface::Cone {
                        origin: brep::scale(*center, k),
                        axis: unit(*normal),
                        ref_dir: unit(*major),
                        radius: brep::norm(*major) * k,
                        half_angle,
                    },
                    *cos < 0.0,
                ))
            }
            AsmSurface::Sphere {
                center,
                radius,
                u_dir,
                pole,
            } => Ok((
                Surface::Sphere {
                    center: brep::scale(*center, k),
                    axis: unit(*pole),
                    ref_dir: unit(*u_dir),
                    radius: radius.abs() * k,
                },
                *radius < 0.0,
            )),
            AsmSurface::Torus {
                center,
                normal,
                major,
                minor,
                u_dir,
            } => {
                if *major < 0.0 {
                    // Lemon torus: the same parametric form with a negative
                    // major radius, as a surface of revolution of the
                    // meridian circle centred at `major` along `u_dir`.
                    let z = unit(*normal);
                    let x = unit(*u_dir);
                    let circle = Curve::Ellipse {
                        center: brep::scale(brep::add(*center, brep::scale(x, *major)), k),
                        normal: brep::cross(x, z),
                        major_dir: x,
                        major: minor.abs() * k,
                        minor: minor.abs() * k,
                    };
                    return Ok((
                        Surface::Revolution {
                            curve: circle,
                            origin: brep::scale(*center, k),
                            axis: z,
                        },
                        *minor < 0.0,
                    ));
                }
                Ok((
                    Surface::Torus {
                        center: brep::scale(*center, k),
                        axis: unit(*normal),
                        ref_dir: unit(*u_dir),
                        major: major * k,
                        minor: minor.abs() * k,
                    },
                    *minor < 0.0,
                ))
            }
            AsmSurface::Spline {
                reversed,
                subtype,
                geom,
                ranges,
            } => match geom {
                SplineGeom::BSpline { surface, .. } => {
                    Ok((Surface::BSpline(self.bspline_surface(surface)?), *reversed))
                }
                SplineGeom::Extrusion { curve, dir } => {
                    let (c, kc) = self.curve(curve)?;
                    // S(u, v) = C(u) + v dir; a reversed profile flips du.
                    // A circle's: a cylinder (mitcad_private#198).
                    if let Some((cylinder, flip)) = as_cylinder(&c, *dir) {
                        return Ok((cylinder, (*reversed != (kc < 0.0)) != flip));
                    }
                    Ok((
                        Surface::Extrusion {
                            curve: c,
                            dir: unit(*dir),
                        },
                        *reversed != (kc < 0.0),
                    ))
                }
                SplineGeom::Revolution {
                    approx: Some(a), ..
                } => Ok((Surface::BSpline(self.bspline_surface(a)?), *reversed)),
                SplineGeom::Revolution {
                    curve, root, axis, ..
                } => {
                    // Without its approximation: the exact surface of
                    // revolution of its profile (u the profile's
                    // parameter, v the angle about the axis), whose
                    // neutral natural normal, d(angle) x d(profile), runs
                    // against the file's du x dv for a profile of the same
                    // direction.
                    let (c, kc) = self.curve(curve)?;
                    Ok((
                        Surface::Revolution {
                            curve: c,
                            origin: brep::scale(*root, k),
                            axis: unit(*axis),
                        },
                        *reversed != (kc > 0.0),
                    ))
                }
                SplineGeom::HelixLine(h) => {
                    Ok((helix_line_surface(h, ranges, &self.opt)?, *reversed))
                }
                SplineGeom::HelixCircle(h) => {
                    Ok((helix_circle_surface(h, ranges, &self.opt)?, *reversed))
                }
                SplineGeom::RollingBall(rb) => {
                    // A cylinder or a torus where the ball rolls so
                    // (mitcad_private#198), before any approximation.
                    if let Some((surface, flip)) = self.analytic_blend(rb) {
                        return Ok((surface, *reversed != flip));
                    }
                    // Stored with an approximation close enough: that.
                    if let Some(approx) = self.stored_blend(rb) {
                        return Ok((Surface::BSpline(self.bspline_surface(approx)?), *reversed));
                    }
                    // Made over the face's v range where the record gives
                    // it. A spine running against its definition runs v
                    // backwards, and du x dv with it.
                    let needed = match ranges[1] {
                        [Some(a), Some(b)] => Some([a, b]),
                        _ => None,
                    };
                    match (self.rolling_ball(rb, needed), rb.approx.as_deref()) {
                        (Ok((surface, k)), _) => Ok((surface, *reversed != (k < 0.0))),
                        // A blend the builder does not make from its
                        // definition: the file's approximation (as before
                        // mitcad#622).
                        (Err(_), Some(approx)) => {
                            Ok((Surface::BSpline(self.bspline_surface(approx)?), *reversed))
                        }
                        (Err(e), None) => Err(e),
                    }
                }
                SplineGeom::Sum { curves, origin } => {
                    let (surface, flip) = self.sum_surface(curves, *origin)?;
                    // A circle swept along a line about it: a cylinder
                    // (mitcad_private#198).
                    if let Surface::Extrusion { curve, dir } = &surface
                        && let Some((cylinder, more)) = as_cylinder(curve, *dir)
                    {
                        return Ok((cylinder, (*reversed != flip) != more));
                    }
                    Ok((surface, *reversed != flip))
                }
                // Stored with its approximation (mitcad#5236): the offset
                // made from its definition where the approximation is
                // farther off than the import's tolerance and shows the
                // offset, else the approximation.
                SplineGeom::Offset {
                    support,
                    distance,
                    approx: Some(approx),
                    fit,
                    ..
                } => match self.offset_from_definition(support, *distance, approx, *fit) {
                    Some((surface, against)) => {
                        self.offsets.count(|s| s.surfaces += 1);
                        Ok((surface, *reversed != against))
                    }
                    None => Ok((Surface::BSpline(self.bspline_surface(approx)?), *reversed)),
                },
                SplineGeom::Offset {
                    support,
                    distance,
                    against,
                    approx: None,
                    ..
                } => {
                    let (basis, _) = self.surface_geom(support)?;
                    // Along the basis's natural normal; the file's du x dv
                    // is the support's (in its parameters).
                    let distance = k * (if *against { -distance } else { *distance });
                    let flip = *reversed != *against;
                    Ok(match basis {
                        // A plane's offset is a plane.
                        Surface::Plane {
                            origin,
                            normal,
                            u_dir,
                        } => (
                            Surface::Plane {
                                origin: brep::add(origin, brep::scale(normal, distance)),
                                normal,
                                u_dir,
                            },
                            flip,
                        ),
                        basis @ Surface::BSpline(_) => (
                            Surface::Offset {
                                basis: Box::new(basis),
                                distance,
                            },
                            flip,
                        ),
                        other => {
                            return Err(GeomError(format!(
                                "{subtype} of a {}: not made",
                                other.kind()
                            )));
                        }
                    })
                }
                // Made by the builder from the face's edges (mitcad#3992);
                // its normal is turned there to the faces beside it.
                SplineGeom::VertexBlend => Ok((Surface::VertexBlend, false)),
                SplineGeom::Unsupported(why) => Err(GeomError(format!("{subtype}: {why}"))),
            },
        }
    }

    /// A sum surface stored without its approximation, `S(u, v) = a(u) +
    /// b(v) - origin` (mitcad#621), exactly: the other curve's line swept
    /// along a curve (an extrusion), or of two B-splines the B-spline whose
    /// poles are the sums of theirs (weights multiplied). With `true` its
    /// natural normal runs against the file's `du x dv`.
    fn sum_surface(
        &self,
        curves: &[AsmCurve; 2],
        origin: P3,
    ) -> Result<(Surface, bool), GeomError> {
        let (a, ka) = self.curve(&curves[0])?;
        let (b, kb) = self.curve(&curves[1])?;
        let origin = brep::scale(origin, self.opt.scale);
        match (&a, &b) {
            // a(u) + b(v) - origin with b a line: a moved by b's root less
            // the origin, swept along b (u along a, v along the line: the
            // natural normal a' x b' as du x dv when a runs as stored).
            (_, Curve::Line { origin: root, dir }) => Ok((
                Surface::Extrusion {
                    curve: translated(&a, brep::sub(*root, origin))?,
                    dir: *dir,
                },
                ka < 0.0,
            )),
            // The same with a the line: b' x a' = -(du x dv).
            (Curve::Line { origin: root, dir }, _) => Ok((
                Surface::Extrusion {
                    curve: translated(&b, brep::sub(*root, origin))?,
                    dir: *dir,
                },
                kb > 0.0,
            )),
            (Curve::BSpline(a), Curve::BSpline(b)) => {
                // Each curve is bounded by the file's bytes, their product
                // is not (mitcad#1837).
                let n = brep::product_poles(a.poles.len(), b.poles.len()).ok_or_else(|| {
                    GeomError("a sum surface with more control points than MitCad builds".into())
                })?;
                let mut poles = Vec::with_capacity(n);
                let mut weights = Vec::with_capacity(n);
                for (i, pa) in a.poles.iter().enumerate() {
                    for (j, pb) in b.poles.iter().enumerate() {
                        poles.push(brep::sub(brep::add(*pa, *pb), origin));
                        let wa = a.weights.as_ref().map_or(1.0, |w| w[i]);
                        let wb = b.weights.as_ref().map_or(1.0, |w| w[j]);
                        weights.push(wa * wb);
                    }
                }
                let surface = BSplineSurface {
                    u_degree: a.degree,
                    v_degree: b.degree,
                    u_knots: a.knots.clone(),
                    u_mults: a.mults.clone(),
                    v_knots: b.knots.clone(),
                    v_mults: b.mults.clone(),
                    nu: a.poles.len(),
                    nv: b.poles.len(),
                    poles,
                    weights: (a.weights.is_some() || b.weights.is_some()).then_some(weights),
                    u_periodic: a.periodic,
                    v_periodic: b.periodic,
                    u_closed: false,
                    v_closed: false,
                };
                if !surface.is_valid() {
                    return Err(GeomError("sum_spl_sur: invalid B-spline".into()));
                }
                Ok((Surface::BSpline(surface), (ka < 0.0) != (kb < 0.0)))
            }
            _ => Err(GeomError(format!(
                "sum_spl_sur of a {} and a {}",
                a.kind(),
                b.kind()
            ))),
        }
    }

    /// An offset surface stored with its approximation `approx` (fit
    /// tolerance `fit`, model units) where that is farther off than the
    /// import's tolerance (mitcad#5236): the support as the builder makes
    /// it, offset by `|distance|` on the side the approximation lies, with
    /// whether the offset's natural normal runs against the
    /// approximation's `du x dv` (the file's normal before the face's
    /// sense). The approximation shows the offset: at nine points across
    /// it, each lies at the distance from the support along the support's
    /// natural normal, within twice its fit tolerance and the import's
    /// tolerance, all on one side. Supports: B-splines (an approximated
    /// sweep or loft; the approximation is in their parameters) and linear
    /// extrusions of an ellipse or a B-spline (a `cyl_spl_sur`, an elliptic
    /// cylinder), whose point under the approximation's is found by
    /// projection. `None`: the approximation is the surface (close enough,
    /// another support, or one that does not show the offset).
    ///
    /// Each offset is checked once (mitcad#5341): the face's surface and
    /// the curves of its edges on it take the first check's answer.
    fn offset_from_definition(
        &self,
        support: &AsmSurface,
        distance: f64,
        approx: &Bs3Surface,
        fit: f64,
    ) -> Option<(Surface, bool)> {
        if fit * self.opt.scale <= self.opt.max_fit {
            return None;
        }
        let known = self
            .offsets
            .from_definition
            .borrow()
            .iter()
            .find(|e| e.is(support, None, distance, approx, fit))
            .map(|e| e.value.clone());
        if let Some(value) = known {
            self.offsets.count(|s| s.reused += 1);
            return value;
        }
        let value = self
            .offsets
            .timed(|| self.offset_checked(support, distance, approx, fit));
        self.offsets.count(|s| s.checked += 1);
        self.offsets.from_definition.borrow_mut().push(OffsetEntry {
            distance: distance.to_bits(),
            fit: fit.to_bits(),
            support: support.clone(),
            support_chart: None,
            approx: approx.clone(),
            value: value.clone(),
        });
        value
    }

    /// [`Ctx::offset_from_definition`]'s check itself.
    fn offset_checked(
        &self,
        support: &AsmSurface,
        distance: f64,
        approx: &Bs3Surface,
        fit: f64,
    ) -> Option<(Surface, bool)> {
        let s = self.opt.scale;
        let delta = (distance * s).abs();
        if !delta.is_finite() || delta == 0.0 {
            return None;
        }
        let approx = self.bspline_surface(approx).ok()?;
        let (basis, _) = self.surface_geom(support).ok()?;
        let tolerance = 2.0 * fit * s + self.opt.max_fit;
        let (u0, u1) = approx.u_range();
        let (v0, v1) = approx.v_range();
        let mut side = None;
        let mut against = None;
        for fu in [0.2, 0.5, 0.8] {
            for fv in [0.2, 0.5, 0.8] {
                let (u, v) = (u0 + fu * (u1 - u0), v0 + fv * (v1 - v0));
                let p = approx.eval(u, v);
                let (foot, normal) = offset_foot(&basis, p, u, v)?;
                let d = brep::sub(p, foot);
                let below = brep::dot(d, normal) < 0.0;
                let signed = if below { -delta } else { delta };
                let off = brep::norm(brep::sub(d, brep::scale(normal, signed)));
                if off.is_nan() || off > tolerance || *side.get_or_insert(below) != below {
                    return None;
                }
                let a = brep::dot(approx.normal(u, v), normal) < 0.0;
                if *against.get_or_insert(a) != a {
                    return None;
                }
            }
        }
        Some((
            Surface::Offset {
                basis: Box::new(basis),
                distance: if side? { -delta } else { delta },
            },
            against?,
        ))
    }

    /// Whether curves on `chart` are made on the surface the builder makes
    /// from its definition: not on an offset whose stored approximation is
    /// its surface (mitcad#5236; [`Ctx::offset_from_definition`]), nor on
    /// one whose parameters are not carried onto the offset made
    /// (mitcad#5259; [`Ctx::offset_on_definition`]).
    fn on_definition(&self, chart: &Chart) -> bool {
        match chart {
            Chart::Procedural(surface) => match &**surface {
                AsmSurface::Spline {
                    geom:
                        SplineGeom::Offset {
                            support,
                            distance,
                            approx: Some(approx),
                            fit,
                            support_chart,
                            ..
                        },
                    ..
                } => self
                    .offset_on_definition(
                        support,
                        support_chart.as_deref(),
                        *distance,
                        approx,
                        *fit,
                    )
                    .is_some(),
                _ => true,
            },
            _ => true,
        }
    }

    /// An offset stored with its approximation, made from its definition
    /// ([`Ctx::offset_from_definition`]), with the map of the file's
    /// parameters onto the offset's (mitcad#5259): curves on it are the
    /// offset along their parameter curve carried so. `None` where the
    /// approximation is the surface or the parameters are not carried
    /// ([`Ctx::offset_parameters`]). Each offset once, as
    /// [`Ctx::offset_from_definition`] (mitcad#5341).
    fn offset_on_definition(
        &self,
        support: &AsmSurface,
        support_chart: Option<&Chart>,
        distance: f64,
        approx: &Bs3Surface,
        fit: f64,
    ) -> Option<(Surface, ParamMap)> {
        if fit * self.opt.scale <= self.opt.max_fit {
            return None;
        }
        let known = self
            .offsets
            .on_definition
            .borrow()
            .iter()
            .find(|e| e.is(support, support_chart, distance, approx, fit))
            .map(|e| e.value.clone());
        if let Some(value) = known {
            self.offsets.count(|s| s.reused += 1);
            return value;
        }
        let value = self.offsets.timed(|| {
            let (surface, _) = self.offset_from_definition(support, distance, approx, fit)?;
            let map = self.offset_parameters(support, support_chart, &surface, approx, fit)?;
            Some((surface, map))
        });
        self.offsets.on_definition.borrow_mut().push(OffsetEntry {
            distance: distance.to_bits(),
            fit: fit.to_bits(),
            support: support.clone(),
            support_chart: support_chart.cloned(),
            approx: approx.clone(),
            value: value.clone(),
        });
        value
    }

    /// The map of an offset's parameters in the file onto those of the
    /// offset `made` of its support (mitcad#5259). An offset keeps its
    /// support's parameters: a B-spline's are the builder's; a
    /// `cyl_spl_sur`'s, `C(u) + v dir`, are the extrusion's profile
    /// parameter (`k u`, `k` the profile's parameter scale as made) and the
    /// distance along the unit direction (`|dir| v`, in model units); an
    /// elliptic cylinder's, a cone's chart (`u` along the generator scaled
    /// by its `|cos| u_scale`, negated when its u sense is reversed, `v`
    /// the angle from the major axis), are the extrusion's angle on its
    /// ellipse (`v`) and the distance along its axis. The map holds where
    /// the approximation shows it: at nine points across it, the offset
    /// made at the mapped parameters lies within twice the approximation's
    /// fit tolerance and the import's tolerance of the approximation at
    /// the file's, as [`Ctx::offset_from_definition`] checks the offset's
    /// distance. `None` for other supports (a cylinder, which the builder
    /// makes in its own angle) and where the approximation does not show
    /// the map.
    fn offset_parameters(
        &self,
        support: &AsmSurface,
        support_chart: Option<&Chart>,
        made: &Surface,
        approx: &Bs3Surface,
        fit: f64,
    ) -> Option<ParamMap> {
        let s = self.opt.scale;
        let Surface::Offset { basis, .. } = made else {
            return None;
        };
        let map = match (support, &**basis) {
            (
                AsmSurface::Spline {
                    geom: SplineGeom::BSpline { .. },
                    ..
                },
                Surface::BSpline(_),
            ) => ParamMap::IDENTITY,
            (
                AsmSurface::Spline {
                    geom: SplineGeom::Extrusion { curve, dir },
                    ..
                },
                Surface::Extrusion { .. },
            ) => {
                let (_, k) = self.curve(curve).ok()?;
                ParamMap {
                    u: [k, 0.0, 0.0],
                    v: [0.0, brep::norm(*dir) * s, 0.0],
                }
            }
            (
                AsmSurface::Cone { .. },
                Surface::Extrusion {
                    curve: Curve::Ellipse { .. },
                    ..
                },
            ) => {
                let Some(Chart::Cone {
                    cos,
                    u_scale,
                    u_reversed,
                    ..
                }) = support_chart
                else {
                    return None;
                };
                let sense = if *u_reversed { -1.0 } else { 1.0 };
                ParamMap {
                    u: [0.0, 1.0, 0.0],
                    v: [cos.abs() * u_scale * sense * s, 0.0, 0.0],
                }
            }
            _ => return None,
        };
        let approx = self.bspline_surface(approx).ok()?;
        let tolerance = 2.0 * fit * s + self.opt.max_fit;
        let (u0, u1) = approx.u_range();
        let (v0, v1) = approx.v_range();
        for fu in [0.2, 0.5, 0.8] {
            for fv in [0.2, 0.5, 0.8] {
                let (u, v) = (u0 + fu * (u1 - u0), v0 + fv * (v1 - v0));
                let [mu, mv] = map.apply(u, v);
                let q = made_offset_point(made, mu, mv)?;
                let off = brep::norm(brep::sub(approx.eval(u, v), q));
                if off.is_nan() || off > tolerance {
                    return None;
                }
            }
        }
        Some(map)
    }

    /// The stored approximation of a rolling-ball blend where it is close
    /// enough to the blend (its fit tolerance within the import's): then
    /// the surface (mitcad#622).
    fn stored_blend<'r>(&self, rb: &'r RollingBall) -> Option<&'r Bs3Surface> {
        rb.approx
            .as_deref()
            .filter(|_| rb.fit * self.opt.scale <= self.opt.max_fit)
    }

    /// A rolling-ball blend stored without its approximation, or with one
    /// too far off (mitcad#622), for the builder to make from its
    /// definition (mitcad#621), and the factor `k` of its spine: the
    /// surface's v is `k` times the file's. `needed` is the v range (the
    /// file's) a face or a curve on it spans, else the whole surface's:
    /// the builder walks the ball over it and a little more where the
    /// surface goes on (the whole surface's range may reach where the ball
    /// no longer touches both supports).
    fn rolling_ball(
        &self,
        rb: &RollingBall,
        needed: Option<[f64; 2]>,
    ) -> Result<(Surface, f64), GeomError> {
        let [a, b] = rb.offsets.map(f64::abs);
        if a == 0.0 || (a - b).abs() > 1e-9 * a.max(b) {
            return Err(GeomError(format!(
                "rb_blend_spl_sur of offsets {} and {}: not a constant radius",
                rb.offsets[0], rb.offsets[1]
            )));
        }
        let support = |side: &BlendSide| -> Result<BlendSupport, GeomError> {
            Ok(match &side.support {
                geom::BlendSupport::Surface(s) => BlendSupport::Surface(self.surface_geom(s)?.0),
                geom::BlendSupport::Curve(c) => BlendSupport::Curve(self.curve(c)?.0),
            })
        };
        let supports = Box::new([support(&rb.sides[0])?, support(&rb.sides[1])?]);
        let (spine, k) = self.curve(&rb.spine)?;
        let whole = [
            rb.v_range[0].min(rb.v_range[1]),
            rb.v_range[0].max(rb.v_range[1]),
        ];
        // On a closed spine the surface goes on round it: a face may span
        // its parameter's seam (beyond the stored interval's end).
        let periodic = match &spine {
            Curve::BSpline(b) => b.periodic,
            Curve::Ellipse { .. } => true,
            _ => false,
        };
        let within = |t: f64| {
            if periodic {
                t
            } else {
                t.clamp(whole[0], whole[1])
            }
        };
        let needed = match needed {
            Some([a, b]) if a.max(b) > a.min(b) => [within(a.min(b)), within(a.max(b))],
            _ => whole,
        };
        // Round a whole closed spine exactly: the builder then closes the
        // surface, whose seam a face crosses (mitcad#622).
        let period = match &spine {
            Curve::BSpline(b) if b.periodic => b.knots[b.knots.len() - 1] - b.knots[0],
            Curve::Ellipse { .. } => std::f64::consts::TAU,
            _ => f64::INFINITY,
        };
        let margin = if needed[1] - needed[0] >= period * (1.0 - 1e-9) {
            0.0
        } else {
            0.02 * (needed[1] - needed[0])
        };
        let range = [within(needed[0] - margin), within(needed[1] + margin)];
        let scaled = |[a, b]: [f64; 2]| [(k * a).min(k * b), (k * a).max(k * b)];
        // The file's approximation where it has one in the same
        // parameters (a spine running as defined).
        let stored = match rb.approx.as_deref() {
            Some(s) if k > 0.0 => Some(Box::new(Surface::BSpline(self.bspline_surface(s)?))),
            _ => None,
        };
        Ok((
            Surface::RollingBall {
                supports,
                spine,
                range: scaled(range),
                needed: scaled(needed),
                radius: a * self.opt.scale,
                stored,
            },
            k,
        ))
    }

    /// A rolling-ball blend of constant radius that is an analytic surface
    /// (mitcad_private#198; the published format notes' conditions), with
    /// `true` where its natural normal runs against the file's `du x dv`
    /// (before the record's own sense):
    /// - between two planes not parallel, its spine a line (or a B-spline
    ///   whose poles lie on one) along their intersection at the radius
    ///   from both: the cylinder of the radius about the spine;
    /// - between a plane and a cylinder whose axis is the plane's normal,
    ///   its spine a circle (an arc of one) about that axis at the radius
    ///   from the plane and from the cylinder: the torus of the spine's
    ///   radius and the ball's.
    ///
    /// The file's `u` runs across the section from the first support's
    /// contact to the second's along the shorter arc, its `v` along the
    /// spine (`k` times the neutral spine's parameter): its `du x dv` points
    /// out of the ball, as the analytic surface's natural normal does,
    /// where the arc turns about the spine's direction and `k` is positive.
    fn analytic_blend(&self, rb: &RollingBall) -> Option<(Surface, bool)> {
        let [a, b] = rb.offsets.map(f64::abs);
        if a == 0.0 || (a - b).abs() > 1e-9 * a.max(b) {
            return None;
        }
        let r = a * self.opt.scale;
        let support = |side: &BlendSide| match &side.support {
            geom::BlendSupport::Surface(s) => self.surface_geom(s).ok().map(|(s, _)| s),
            geom::BlendSupport::Curve(_) => None,
        };
        let supports = [support(&rb.sides[0])?, support(&rb.sides[1])?];
        let (spine, k) = self.curve(&rb.spine).ok()?;
        let near = |x: f64, y: f64| (x - y).abs() <= ANALYTIC_FIT;
        // The foot of `p` on a plane, and its distance from it.
        let on_plane = |p: P3, origin: P3, normal: P3| {
            let h = brep::dot(brep::sub(p, origin), normal);
            (brep::sub(p, brep::scale(normal, h)), h.abs())
        };
        // The surface, a centre of the ball, the spine's direction there
        // and the two contacts.
        let (surface, centre, ahead, contacts) = match &supports {
            [
                Surface::Plane {
                    origin: o0,
                    normal: n0,
                    ..
                },
                Surface::Plane {
                    origin: o1,
                    normal: n1,
                    ..
                },
            ] => {
                let along = brep::cross(*n0, *n1);
                if brep::norm(along) <= 1e-9 {
                    return None;
                }
                let (start, points) = match &spine {
                    Curve::Line { origin, dir } => {
                        (*origin, vec![*origin, brep::add(*origin, *dir)])
                    }
                    Curve::BSpline(s) => (s.poles[0], s.poles.clone()),
                    _ => return None,
                };
                let ahead = match &spine {
                    Curve::Line { dir, .. } => *dir,
                    _ => {
                        let (t0, t1) = spine.range()?;
                        brep::sub(spine.eval(t1), spine.eval(t0))
                    }
                };
                let dir = unit(ahead);
                if !parallel(dir, along) {
                    return None;
                }
                // Every pole on the line, at the radius from both planes.
                let on_line = points.iter().all(|&p| {
                    let d = brep::sub(p, start);
                    brep::norm(brep::sub(d, brep::scale(dir, brep::dot(d, dir)))) <= ANALYTIC_FIT
                        && near(on_plane(p, *o0, *n0).1, r)
                        && near(on_plane(p, *o1, *n1).1, r)
                });
                if !on_line {
                    return None;
                }
                let c0 = on_plane(start, *o0, *n0).0;
                let c1 = on_plane(start, *o1, *n1).0;
                (
                    Surface::Cone {
                        origin: start,
                        axis: dir,
                        ref_dir: unit(brep::sub(c0, start)),
                        radius: r,
                        half_angle: 0.0,
                    },
                    start,
                    dir,
                    [c0, c1],
                )
            }
            [
                Surface::Plane { origin, normal, .. },
                cylinder @ Surface::Cone { .. },
            ]
            | [
                cylinder @ Surface::Cone { .. },
                Surface::Plane { origin, normal, .. },
            ] => {
                let Surface::Cone {
                    origin: a0,
                    axis,
                    radius: rc,
                    half_angle,
                    ..
                } = cylinder
                else {
                    return None;
                };
                let circle = circle_of(&spine)?;
                let axis = unit(*axis);
                let c = circle.center;
                let off_axis = {
                    let d = brep::sub(c, *a0);
                    brep::norm(brep::sub(d, brep::scale(axis, brep::dot(d, axis))))
                };
                let fits = *half_angle == 0.0
                    && parallel(*normal, axis)
                    && parallel(circle.normal, axis)
                    && off_axis <= ANALYTIC_FIT
                    && near(on_plane(c, *origin, *normal).1, r)
                    && near((circle.radius - rc).abs(), r)
                    && circle.radius > r + ANALYTIC_FIT;
                if !fits {
                    return None;
                }
                // At the spine's start: the contacts on the plane and on the
                // cylinder.
                let s = brep::add(c, brep::scale(circle.start, circle.radius));
                let on_cylinder = {
                    let q = brep::sub(s, *a0);
                    let h = brep::dot(q, axis);
                    let radial = unit(brep::sub(q, brep::scale(axis, h)));
                    brep::add(
                        brep::add(*a0, brep::scale(axis, h)),
                        brep::scale(radial, *rc),
                    )
                };
                let on_the_plane = on_plane(s, *origin, *normal).0;
                let contacts = if matches!(supports[0], Surface::Plane { .. }) {
                    [on_the_plane, on_cylinder]
                } else {
                    [on_cylinder, on_the_plane]
                };
                (
                    Surface::Torus {
                        center: c,
                        axis: circle.normal,
                        ref_dir: circle.start,
                        major: circle.radius,
                        minor: r,
                    },
                    s,
                    brep::cross(circle.normal, circle.start),
                    contacts,
                )
            }
            _ => return None,
        };
        let turn = brep::dot(
            brep::cross(
                brep::sub(contacts[0], centre),
                brep::sub(contacts[1], centre),
            ),
            unit(ahead),
        );
        if turn.abs() <= 1e-9 * r * r {
            return None;
        }
        Some((surface, (k < 0.0) != (turn < 0.0)))
    }

    /// The neutral surface of a surface record and whether its natural
    /// normal runs against the file's; a [`Surface::Unknown`] (not flipped)
    /// where the record does not decode, said in the issues.
    fn surface(&mut self, record: usize) -> (usize, bool) {
        if let Some(s) = self.surface_map.get(&record) {
            return *s;
        }
        let asm = self
            .data(record)
            .and_then(|r| geom::surface_record(self.file, r));
        let result = asm
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|s| self.surface_geom(s));
        let out = match result {
            Ok((s, flip)) => {
                // A blend whose stored approximation is too far off: kept
                // for the report (mitcad#622); not one made an analytic
                // surface (mitcad_private#198).
                if let Ok(AsmSurface::Spline {
                    geom: SplineGeom::RollingBall(rb),
                    ..
                }) = &asm
                    && rb.approx.is_some()
                    && self.stored_blend(rb).is_none()
                    && matches!(s, Surface::RollingBall { .. } | Surface::BSpline(_))
                {
                    let why = match &s {
                        Surface::RollingBall { .. } => None,
                        _ => Some(match self.rolling_ball(rb, None) {
                            Err(e) => format!("not made from its definition: {e}"),
                            Ok(_) => "not made from its definition".to_owned(),
                        }),
                    };
                    self.coarse_blends
                        .insert(self.body.surfaces.len(), (rb.fit * self.opt.scale, why));
                }
                self.body.surfaces.push(s);
                (self.body.surfaces.len() - 1, flip)
            }
            Err(e) => {
                let name = self.file.records[record].type_name.clone();
                self.issue(format!("surface {record} ({name}): {e}"));
                self.body.surfaces.push(Surface::Unknown(e.0));
                (self.body.surfaces.len() - 1, false)
            }
        };
        self.surface_map.insert(record, out);
        out
    }

    /// Converts a face; `None` when none of its loops could be read. A face
    /// whose surface does not decode is kept on a [`Surface::Unknown`] with
    /// its loops (mitcad_private#198: before, it was left out, and the
    /// shell open at its edges).
    fn face(&mut self, record: usize) -> Result<Option<usize>, GeomError> {
        self.expect_type(record, "face")?;
        let mut c = self.cursor(record)?;
        c.ptr()?; // next
        let first_loop = c.ptr()?;
        c.ptr()?; // shell
        c.ptr()?; // subshell
        let surface_rec = ptr_index(self.file, c.ptr()?)
            .ok_or_else(|| GeomError("face without surface".into()))?;
        let sense_reversed = c.boolean()?;
        let double_sided = c.boolean()?;
        // A double-sided face stores its containment next: material on
        // both sides ("in", an embedded face) or on neither ("out", a
        // sheet). Unread, the face counts as a sheet's, as before.
        let embedded = double_sided && c.boolean().unwrap_or(false);
        let (surface, flip) = self.surface(surface_rec);
        let mut loops = Vec::new();
        let mut point_loops = Vec::new();
        // Loops that were slits only, and those of them left empty for
        // another reason (an edge not read).
        let mut slit_loops = 0;
        let mut lost_loops = 0;
        let mut lp = ptr_index(self.file, first_loop);
        let mut guard = 0;
        while let Some(l) = lp {
            guard += 1;
            if guard > list_bound(self.file) {
                return Err(GeomError("loop list does not end".into()));
            }
            self.expect_type(l, "loop")?;
            let mut lc = self.cursor(l)?;
            let next = lc.ptr()?;
            let first = ptr_index(self.file, lc.ptr()?);
            let mut coedges = Vec::new();
            let mut point = None;
            let mut ce = first;
            let mut n = 0;
            while let Some(cr) = ce {
                n += 1;
                if n > list_bound(self.file) {
                    return Err(GeomError("coedge list does not end".into()));
                }
                self.expect_type(cr, "coedge")?;
                let mut cc = self.cursor(cr)?;
                let next_ce = cc.ptr()?;
                cc.ptr()?; // previous
                cc.ptr()?; // partner
                let edge_rec = ptr_index(self.file, cc.ptr()?)
                    .ok_or_else(|| GeomError("coedge without edge".into()))?;
                let coedge_reversed = cc.boolean()?;
                match self.edge(edge_rec) {
                    Ok(EdgeRef::Edge(e, along)) => coedges.push(Coedge {
                        edge: e,
                        forward: along != coedge_reversed,
                    }),
                    Ok(EdgeRef::Degenerate(v)) => point = Some(v),
                    Err(err) if self.stopped.is_some() => return Err(err),
                    Err(err) => {
                        let name = self.file.records[edge_rec].type_name.clone();
                        self.issue(format!("edge {edge_rec} ({name}): {err}"));
                    }
                }
                ce = ptr_index(self.file, next_ce);
                if ce == first {
                    break;
                }
            }
            match point {
                Some(v) if coedges.is_empty() => point_loops.push(v),
                _ => {
                    let stored = coedges.len();
                    let (tidy, spurs, pinches) = tidy_loop(
                        coedges,
                        &self.body.edges,
                        matches!(self.body.surfaces[surface], Surface::Plane { .. }),
                    );
                    self.tidied.spurs += spurs;
                    self.tidied.pinches += pinches;
                    if tidy.is_empty() {
                        if stored == n && stored > 0 {
                            slit_loops += 1;
                        } else {
                            lost_loops += 1;
                        }
                    }
                    loops.extend(tidy);
                }
            }
            lp = ptr_index(self.file, next);
        }
        // A face whose loops were all lost (none of their edges could be
        // read) would be its whole surface, unbounded on a plane or a
        // cylinder (mitcad#589: a body of such faces came in as a solid of
        // infinite planes). A face the file stores without loops is its
        // whole (closed) surface, as before, and so is a face of a sphere
        // or a torus whose loops are slits only (mitcad#6209: a ball that
        // touches the groove it runs in along an arc on either side keeps
        // each arc as a loop out and back, which bounds nothing; the balls
        // of a bearing were left out).
        let whole = slit_loops > 0
            && lost_loops == 0
            && matches!(
                self.body.surfaces[surface],
                Surface::Sphere { .. } | Surface::Torus { .. }
            );
        if ptr_index(self.file, first_loop).is_some()
            && loops.is_empty()
            && point_loops.is_empty()
            && !whole
        {
            self.issue(format!("face {record}: none of its loops could be read"));
            return Ok(None);
        }
        if self.body.faces.len() >= self.limit.faces {
            self.stopped = Some(Stop::Face);
            return Err(GeomError("stopped before this face".into()));
        }
        self.body.faces.push(Face {
            surface,
            reversed: sense_reversed != flip,
            double_sided,
            loops,
            point_loops,
        });
        let face = self.body.faces.len() - 1;
        if embedded {
            self.embedded_faces.push(face);
        }
        if let Some((fit_mm, why)) = self.coarse_blends.get(&surface) {
            self.stored_blends.push(StoredBlend {
                face_record: record,
                face,
                surface,
                fit_mm: *fit_mm,
                why: why.clone(),
            });
        }
        Ok(Some(face))
    }

    fn shell(&mut self, record: usize) -> Result<(Shell, usize), GeomError> {
        self.expect_type(record, "shell")?;
        let mut c = self.cursor(record)?;
        c.ptr()?; // next
        let subshell = c.ptr()?;
        let first_face = c.ptr()?;
        let mut shell = Shell::default();
        let mut seen = std::collections::HashSet::new();
        let mut skipped = self.faces_into(&mut shell, &mut seen, first_face)?;
        // The faces of its subshells belong to it as well
        // (mitcad_private#198: before, they were not read).
        match self.subshells_into(&mut shell, &mut seen, subshell) {
            Ok(n) => skipped += n,
            Err(e) if self.stopped.is_some() => return Err(e),
            Err(e) => self.issue(format!("shell {record}: its subshells: {e}")),
        }
        Ok((shell, skipped))
    }

    /// Converts the faces of the list starting at `first` into `shell`,
    /// each face record once (`seen`); returns how many have no geometry
    /// the builder makes (on an unknown surface, or none of their loops
    /// read).
    fn faces_into(
        &mut self,
        shell: &mut Shell,
        seen: &mut std::collections::HashSet<usize>,
        first: i64,
    ) -> Result<usize, GeomError> {
        let mut skipped = 0;
        let mut f = ptr_index(self.file, first);
        let mut guard = 0;
        while let Some(fr) = f {
            guard += 1;
            if guard > list_bound(self.file) {
                return Err(GeomError("face list does not end".into()));
            }
            mitcad_reading::step();
            if !seen.insert(fr) {
                let mut fc = self.cursor(fr)?;
                f = ptr_index(self.file, fc.ptr()?);
                continue;
            }
            match self.face(fr)? {
                Some(fi) => {
                    if matches!(
                        self.body.surfaces[self.body.faces[fi].surface],
                        Surface::Unknown(_)
                    ) {
                        skipped += 1;
                    }
                    shell.faces.push(fi);
                }
                None => skipped += 1,
            }
            let mut fc = self.cursor(fr)?;
            f = ptr_index(self.file, fc.ptr()?);
        }
        Ok(skipped)
    }

    /// Converts the faces of the subshells starting at `first` (with their
    /// siblings and their own subshells) into `shell`, as
    /// [`Ctx::faces_into`]. A subshell record holds its parent, its next
    /// sibling, its first child subshell, its first face and its wire.
    fn subshells_into(
        &mut self,
        shell: &mut Shell,
        seen: &mut std::collections::HashSet<usize>,
        first: i64,
    ) -> Result<usize, GeomError> {
        let mut skipped = 0;
        let mut pending = vec![first];
        let mut subshells = std::collections::HashSet::new();
        while let Some(p) = pending.pop() {
            let Some(s) = ptr_index(self.file, p) else {
                continue;
            };
            if !subshells.insert(s) {
                continue;
            }
            self.expect_type(s, "subshell")?;
            let mut c = self.cursor(s)?;
            c.ptr()?; // parent
            let next = c.ptr()?;
            let child = c.ptr()?;
            let first_face = c.ptr()?;
            skipped += self.faces_into(shell, seen, first_face)?;
            pending.push(next);
            pending.push(child);
        }
        Ok(skipped)
    }

    fn transform(&self, record: usize) -> Result<Transform, GeomError> {
        let data = self.data(record)?;
        let mut c = Cursor::new(&self.file.tokens, self.file.records[data].fields.start);
        c.ptr()?;
        c.int()?;
        let (a, b, d, t, scale) = match c.peek() {
            // Some writers store the values as one text literal: the three
            // rows, the translation and the scale, then the flags
            // (`no_rotate no_reflect no_shear`).
            Some(crate::asm::Token::Literal(text)) => {
                let numbers: Vec<f64> = text
                    .split_whitespace()
                    .map_while(|w| w.parse().ok())
                    .collect();
                if numbers.len() < 13 {
                    return Err(GeomError(format!(
                        "transform {record}: a literal of {} numbers",
                        numbers.len()
                    )));
                }
                let p = |i: usize| [numbers[i], numbers[i + 1], numbers[i + 2]];
                (p(0), p(3), p(6), p(9), numbers[12])
            }
            _ => (c.point()?, c.point()?, c.point()?, c.point()?, c.double()?),
        };
        // Rows are the images of the x, y and z axes (row-vector form).
        let m = [
            [a[0] * scale, b[0] * scale, d[0] * scale],
            [a[1] * scale, b[1] * scale, d[1] * scale],
            [a[2] * scale, b[2] * scale, d[2] * scale],
        ];
        Ok(Transform {
            m,
            t: brep::scale(t, self.opt.scale),
        })
    }
}

/// A line swept along a helix (`helix_spl_line`, see [`HelixLine`]) as the
/// ruled surface between the helices of the line's two ends, exactly
/// (mitcad_private#198: before, sampled at the same parameters): the
/// surface is linear in u, and the two helices' B-splines share their
/// knots. `ranges` are the face's u and v ranges; the definition's are
/// used where they are unbounded. Both are widened a little, so that the
/// face's edges lie well inside the surface.
pub fn helix_line_surface(
    h: &HelixLine,
    ranges: &[[Option<f64>; 2]; 2],
    options: &Options,
) -> Result<Surface, GeomError> {
    // A tangential component turns the helix of each point of the line
    // (mitcad#3358: the flanks of a screw's modelled thread); on a tapered
    // helix where it grows along is not known.
    let tangential = h.line[1].abs() > 1e-12;
    if tangential && h.taper.abs() > 1e-12 {
        return Err(GeomError(
            "a helical sweep of a line that turns along a tapered helix".into(),
        ));
    }
    let bounded = |r: [Option<f64>; 2]| match r {
        [Some(a), Some(b)] if b > a => Some((a, b)),
        _ => None,
    };
    let (u0, u1) = bounded(ranges[0])
        .or_else(|| bounded(h.ranges[0]))
        .ok_or_else(|| GeomError("helix_spl_line without a line range".into()))?;
    let (v0, v1) = bounded(ranges[1])
        .or_else(|| bounded(h.ranges[1]))
        .ok_or_else(|| GeomError("helix_spl_line without a helix range".into()))?;
    let du = 0.02 * (u1 - u0);
    let dv = (0.02 * (v1 - v0)).max(0.02);
    let (u0, u1, v0, v1) = (u0 - du, u1 + du, v0 - dv, v1 + dv);
    let axis = unit(h.axis);
    let turns = (v1 - v0) / std::f64::consts::TAU;
    // Longer than the surfaces of threads take: as many as edges take.
    let spans = brep::helix_spans(turns, MAX_HELIX_SURFACE_SPANS)
        .or_else(|| brep::helix_spans(turns, MAX_HELIX_CURVE_SPANS))
        .unwrap_or(MAX_HELIX_CURVE_SPANS);
    // At u along the line: the helix scaled by 1 + line[0] u, moved by
    // line[2] u along the axis. A tangential component adds line[1] u
    // r'(v), with r'(v) = -major sin v + minor cos v the helix's direction
    // of turning: (1 + line[0] u) r(v) + line[1] u r'(v) is the helix of
    // the major axis (1 + line[0] u) major + line[1] u minor and the minor
    // axis (1 + line[0] u) minor - line[1] u major, still linear in u.
    let at = |u: f64| {
        let (major, minor, scale) = if tangential {
            let (s, k) = (1.0 + h.line[0] * u, h.line[1] * u);
            (
                brep::add(brep::scale(h.major, s), brep::scale(h.minor, k)),
                brep::sub(brep::scale(h.minor, s), brep::scale(h.major, k)),
                1.0,
            )
        } else {
            (h.major, h.minor, 1.0 + h.line[0] * u)
        };
        Curve::Helix(Helix {
            center: brep::scale(
                brep::add(h.center, brep::scale(axis, h.line[2] * u)),
                options.scale,
            ),
            major: brep::scale(major, options.scale),
            minor: brep::scale(minor, options.scale),
            pitch: brep::scale(h.pitch, options.scale),
            scale,
            growth: h.taper,
            range: [v0, v1],
            spans,
        })
    };
    Ok(Surface::Ruled {
        from: at(u0),
        to: at(u1),
    })
}

/// The most knot spans of the B-spline of a helix that a thread's surfaces
/// (arc sweeps and ruled flanks) are built from (180 turns at twelve a
/// turn, 270 at eight). OCCT's projections and booleans make a search grid
/// of a few points per knot span of a spline face for each query point:
/// the many spans of long sampled helices (48 a turn before
/// mitcad_private#198) made the replay of parts with threads of 55 and 81
/// turns take tens of gigabytes (one of 40 turns takes under one).
const MAX_HELIX_SURFACE_SPANS: usize = 2160;

/// The most knot spans of the B-spline of a helical edge (1666 turns at
/// twelve a turn).
const MAX_HELIX_CURVE_SPANS: usize = 20_000;

/// A circular arc swept along a helix (`helix_spl_circ`, see
/// [`HelixCircle`]) as arcs through the helices of the arcs' control
/// points, exactly (mitcad_private#198: before, sampled at the same
/// parameters): for each v the rational quadratic arc of those control
/// points, whose helices' B-splines share their knots. `ranges` are the
/// face's u and v ranges, the definition's where they are unbounded; the
/// helix's range is widened a little, and the arc's too where it stays
/// below a full turn.
pub fn helix_circle_surface(
    h: &HelixCircle,
    ranges: &[[Option<f64>; 2]; 2],
    options: &Options,
) -> Result<Surface, GeomError> {
    let bounded = |r: [Option<f64>; 2]| match r {
        [Some(a), Some(b)] if b > a => Some((a, b)),
        _ => None,
    };
    let tau = std::f64::consts::TAU;
    let (u0, u1) = bounded(ranges[0])
        .or_else(|| bounded(h.ranges[0]))
        .unwrap_or((0.0, tau));
    let (v0, v1) = bounded(ranges[1])
        .or_else(|| bounded(h.ranges[1]))
        .ok_or_else(|| GeomError("helix_spl_circ without a helix range".into()))?;
    let radius = brep::norm(h.major);
    if h.radius.is_nan() || h.radius <= 0.0 || radius.is_nan() || radius <= 0.0 {
        return Err(GeomError("helix_spl_circ without a radius".into()));
    }
    // The arc turns once at most in a real file (twice is allowed for the
    // rounding of periodic ranges); its arcs, one a quarter turn, would
    // otherwise be counted from the file's numbers without bound
    // (mitcad#1837).
    let sweep = u1 - u0;
    if !sweep.is_finite() || sweep > 2.0 * tau {
        return Err(GeomError("a helical sweep whose arc is not valid".into()));
    }
    let du = (0.02 * (u1 - u0)).min(0.5 * (tau - (u1 - u0)).max(0.0));
    let dv = (0.02 * (v1 - v0)).max(0.02);
    let (u0, u1, v0, v1) = (u0 - du, u1 + du, v0 - dv, v1 + dv);
    // One arc per quarter turn at most: control points at the arcs' ends
    // and, at the distance radius / cos(half the arc) on its bisector, at
    // their middles.
    let arcs = ((u1 - u0) / (0.5 * std::f64::consts::PI)).ceil().max(1.0) as usize;
    let half = 0.5 * (u1 - u0) / arcs as f64;
    let mut offsets = Vec::with_capacity(2 * arcs + 1);
    let mut weights = Vec::with_capacity(2 * arcs + 1);
    for k in 0..=2 * arcs {
        let angle = u0 + half * k as f64 + h.phase;
        let (distance, weight) = if k % 2 == 0 {
            (h.radius, 1.0)
        } else {
            (h.radius / half.cos(), half.cos())
        };
        offsets.push((distance * angle.cos(), distance * angle.sin()));
        weights.push(weight);
    }
    let axis = unit(h.axis);
    let turns = (v1 - v0) / tau;
    let spans = brep::helix_spans(turns, MAX_HELIX_SURFACE_SPANS).ok_or_else(|| {
        GeomError(format!(
            "helix_spl_circ of {turns:.0} turns: too long for its B-spline"
        ))
    })?;
    // The helix `inward` towards the axis (scaled by 1 - inward / radius)
    // and moved `along` it.
    let sections = offsets
        .iter()
        .map(|&(inward, along)| {
            Curve::Helix(Helix {
                center: brep::scale(brep::add(h.center, brep::scale(axis, along)), options.scale),
                major: brep::scale(h.major, options.scale),
                minor: brep::scale(h.minor, options.scale),
                pitch: brep::scale(h.pitch, options.scale),
                scale: 1.0 - inward / radius,
                growth: h.taper,
                range: [v0, v1],
                spans,
            })
        })
        .collect();
    Ok(Surface::ArcSweep { sections, weights })
}

fn is_identity(t: &Transform) -> bool {
    let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    (0..3).all(|i| (0..3).all(|j| (t.m[i][j] - id[i][j]).abs() < 1e-12))
        && t.t.iter().all(|v| v.abs() < 1e-12)
}

/// The curve of one edge of a body and its parameter range in the neutral
/// model, at a history state (`view`, as for [`convert_body_at`]), with the
/// body's transform. Fails for edges without a curve.
pub fn edge_curve(
    file: &AsmFile,
    body: usize,
    edge: usize,
    options: &Options,
    view: Option<&View>,
) -> Result<(Curve, [f64; 2], Option<Transform>), GeomError> {
    edge_curve_along(file, body, edge, options, view).map(|(c, t, tr, _)| (c, t, tr))
}

/// As [`edge_curve`], and whether the curve's increasing parameter runs
/// along the edge's own direction (from its start vertex to its end
/// vertex in the file, the direction its forward coedges run).
pub fn edge_curve_along(
    file: &AsmFile,
    body: usize,
    edge: usize,
    options: &Options,
    view: Option<&View>,
) -> Result<(Curve, [f64; 2], Option<Transform>, bool), GeomError> {
    let mut ctx = Ctx {
        file,
        view,
        opt: *options,
        body: Body::default(),
        issues: Vec::new(),
        vertex_map: IdMap::default(),
        edge_map: IdMap::default(),
        degenerate_edges: 0,
        tidied: LoopTidy::default(),
        surface_map: IdMap::default(),
        coarse_blends: HashMap::new(),
        stored_blends: Vec::new(),
        embedded_faces: Vec::new(),
        overlay: None,
        limit: Limit::NONE,
        stopped: None,
        offsets: Offsets::default(),
    };
    let mut c = ctx.cursor(body)?;
    c.ptr()?; // lump
    c.ptr()?; // wire
    let transform = match ptr_index(file, c.ptr()?) {
        Some(t) => Some(ctx.transform(t)?).filter(|t| !is_identity(t)),
        None => None,
    };
    match ctx.edge(edge)? {
        EdgeRef::Edge(e, along) => {
            let e = &ctx.body.edges[e];
            match &ctx.body.curves[e.curve] {
                Curve::Unknown(why) => Err(GeomError(why.clone())),
                curve => Ok((curve.clone(), e.t, transform, along)),
            }
        }
        EdgeRef::Degenerate(_) => Err(GeomError("the edge has no curve".into())),
    }
}

/// The position of a vertex of a body at a history state (`view`, as for
/// [`convert_body_at`]), in millimetres in the body's component's
/// coordinates (the body's transform applied).
pub fn vertex_position(
    file: &AsmFile,
    body: usize,
    vertex: usize,
    options: &Options,
    view: Option<&View>,
) -> Result<P3, GeomError> {
    let mut ctx = Ctx {
        file,
        view,
        opt: *options,
        body: Body::default(),
        issues: Vec::new(),
        vertex_map: IdMap::default(),
        edge_map: IdMap::default(),
        degenerate_edges: 0,
        tidied: LoopTidy::default(),
        surface_map: IdMap::default(),
        coarse_blends: HashMap::new(),
        stored_blends: Vec::new(),
        embedded_faces: Vec::new(),
        overlay: None,
        limit: Limit::NONE,
        stopped: None,
        offsets: Offsets::default(),
    };
    let mut c = ctx.cursor(body)?;
    c.ptr()?; // lump
    c.ptr()?; // wire
    let transform = match ptr_index(file, c.ptr()?) {
        Some(t) => Some(ctx.transform(t)?).filter(|t| !is_identity(t)),
        None => None,
    };
    let v = ctx.vertex(vertex)?;
    let p = ctx.body.vertices[v].point;
    Ok(match transform {
        Some(tr) => brep::add(
            [
                brep::dot(tr.m[0], p),
                brep::dot(tr.m[1], p),
                brep::dot(tr.m[2], p),
            ],
            tr.t,
        ),
        None => p,
    })
}

/// One face of a body in the neutral model, as [`face_surface`] gives it.
#[derive(Clone, Debug)]
pub struct FaceSurface {
    pub surface: Surface,
    /// The face's normal runs against the surface's natural normal (for a
    /// cone or cylinder: towards the axis).
    pub reversed: bool,
    /// Points along the face's edges, `samples` per edge.
    pub boundary: Vec<P3>,
    /// The body's transform (not applied to the above).
    pub transform: Option<Transform>,
}

/// The surface of one face of a body at a history state (`view`, as for
/// [`convert_body_at`]), with points along its edges. Fails for faces whose
/// surface is not supported.
pub fn face_surface(
    file: &AsmFile,
    body: usize,
    face: usize,
    options: &Options,
    view: Option<&View>,
    samples: usize,
) -> Result<FaceSurface, GeomError> {
    let mut ctx = Ctx {
        file,
        view,
        opt: *options,
        body: Body::default(),
        issues: Vec::new(),
        vertex_map: IdMap::default(),
        edge_map: IdMap::default(),
        degenerate_edges: 0,
        tidied: LoopTidy::default(),
        surface_map: IdMap::default(),
        coarse_blends: HashMap::new(),
        stored_blends: Vec::new(),
        embedded_faces: Vec::new(),
        overlay: None,
        limit: Limit::NONE,
        stopped: None,
        offsets: Offsets::default(),
    };
    let mut c = ctx.cursor(body)?;
    c.ptr()?; // lump
    c.ptr()?; // wire
    let transform = match ptr_index(file, c.ptr()?) {
        Some(t) => Some(ctx.transform(t)?).filter(|t| !is_identity(t)),
        None => None,
    };
    let f = ctx
        .face(face)?
        .ok_or_else(|| GeomError("none of the face's loops could be read".into()))?;
    let f = &ctx.body.faces[f];
    if let Surface::Unknown(why) = &ctx.body.surfaces[f.surface] {
        return Err(GeomError(format!(
            "the face's surface is not supported: {why}"
        )));
    }
    // (Made by the builder from the body's faces, mitcad#3992.)
    if matches!(ctx.body.surfaces[f.surface], Surface::VertexBlend) {
        return Err(GeomError(
            "the face's surface is not supported: a vertex blend stored without its surface".into(),
        ));
    }
    let n = samples.max(2);
    let boundary = f
        .loops
        .iter()
        .flatten()
        // (Edges of unknown curves have no points.)
        .filter(|ce| {
            !matches!(
                ctx.body.curves[ctx.body.edges[ce.edge].curve],
                Curve::Unknown(_)
            )
        })
        .flat_map(|ce| {
            let e = &ctx.body.edges[ce.edge];
            let curve = &ctx.body.curves[e.curve];
            (0..n).map(move |i| curve.eval(e.t[0] + (e.t[1] - e.t[0]) * i as f64 / (n - 1) as f64))
        })
        .collect();
    Ok(FaceSurface {
        surface: ctx.body.surfaces[f.surface].clone(),
        reversed: f.reversed,
        boundary,
        transform,
    })
}

/// Converts one `body` record.
pub fn convert_body(file: &AsmFile, record: usize, options: &Options) -> ConvertedBody {
    convert_body_at(file, record, options, None)
}

/// Converts one `body` record at an earlier history state: `view` maps
/// entities to the records of their data then (see
/// [`crate::asm::history::History::view`]).
pub fn convert_body_at(
    file: &AsmFile,
    record: usize,
    options: &Options,
    view: Option<&View>,
) -> ConvertedBody {
    match convert_body_prefix(file, record, options, view, None, Limit::NONE) {
        BodyPrefix::Whole(body) => body,
        // (Not stopped without a limit.)
        BodyPrefix::Part(body, _) => ConvertedBody {
            record,
            top_level: false,
            body,
            issues: Vec::new(),
            skipped_faces: 0,
            unknown_edges: 0,
            degenerate_edges: 0,
            tidied: LoopTidy::default(),
            check: CheckReport::default(),
            stored_blends: Vec::new(),
            offsets: Box::default(),
        },
    }
}

/// How many faces and edges a conversion makes at most
/// ([`convert_body_prefix`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub faces: usize,
    pub edges: usize,
}

impl Limit {
    /// No limit: the whole body.
    pub const NONE: Limit = Limit {
        faces: usize::MAX,
        edges: usize::MAX,
    };
}

/// What a conversion stopped before ([`BodyPrefix::Part`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// A face past its limit: the body has more faces than converted.
    Face,
    /// An edge past its limit: the body has more edges than converted.
    Edge,
}

/// A body converted up to some number of faces and edges
/// ([`convert_body_prefix`]).
#[derive(Clone, Debug)]
pub enum BodyPrefix {
    /// It has no more faces and edges than the limit: the whole body, as
    /// [`convert_body_at`] gives it.
    Whole(ConvertedBody),
    /// It has more: the neutral body as far as the conversion went, before
    /// the next face or edge. The conversion only appends to the body's
    /// lists, so each list is the start of the whole body's (its lumps
    /// aside, which are added whole).
    Part(Body, Stop),
}

/// Converts one `body` record at a history state, as [`convert_body_at`],
/// stopping before a face or edge past `limit` (mitcad#675: two states'
/// bodies that differ mostly differ in their first faces, which tells them
/// apart without converting them whole). `overlay`, when given, is looked
/// up before `view` (one more history state rolled back).
pub fn convert_body_prefix(
    file: &AsmFile,
    record: usize,
    options: &Options,
    view: Option<&View>,
    overlay: Option<&View>,
    limit: Limit,
) -> BodyPrefix {
    let mut ctx = Ctx {
        file,
        view,
        opt: *options,
        body: Body::default(),
        issues: Vec::new(),
        vertex_map: IdMap::default(),
        edge_map: IdMap::default(),
        degenerate_edges: 0,
        tidied: LoopTidy::default(),
        surface_map: IdMap::default(),
        coarse_blends: HashMap::new(),
        stored_blends: Vec::new(),
        embedded_faces: Vec::new(),
        overlay,
        limit,
        stopped: None,
        offsets: Offsets::default(),
    };
    let mut skipped_faces = 0;
    let result: Result<(), GeomError> = (|| {
        let mut c = ctx.cursor(record)?;
        let first_lump = c.ptr()?;
        let wire = c.ptr()?;
        let transform = c.ptr()?;
        if wire >= 0 {
            ctx.issue("body has wires; they are not read".into());
        }
        if let Some(t) = ptr_index(file, transform) {
            let t = ctx.transform(t)?;
            if !is_identity(&t) {
                ctx.body.transform = Some(t);
            }
        }
        let mut lp = ptr_index(file, first_lump);
        let mut guard = 0;
        while let Some(l) = lp {
            guard += 1;
            if guard > list_bound(file) {
                return Err(GeomError("lump list does not end".into()));
            }
            ctx.expect_type(l, "lump")?;
            let mut lc = ctx.cursor(l)?;
            let next = lc.ptr()?;
            let first_shell = lc.ptr()?;
            let mut lump = Lump::default();
            let mut sh = ptr_index(file, first_shell);
            let mut shells = 0;
            while let Some(s) = sh {
                shells += 1;
                if shells > list_bound(file) {
                    return Err(GeomError("shell list does not end".into()));
                }
                let (shell, skipped) = ctx.shell(s)?;
                skipped_faces += skipped;
                lump.shells.push(shell);
                let mut sc = ctx.cursor(s)?;
                sh = ptr_index(file, sc.ptr()?);
            }
            ctx.body.lumps.push(lump);
            lp = ptr_index(file, next);
        }
        Ok(())
    })();
    if let Some(stop) = ctx.stopped {
        return BodyPrefix::Part(ctx.body, stop);
    }
    if let Err(e) = result {
        ctx.issue(format!("body {record}: {e}"));
    }
    ctx.body.drop_embedded_faces(&ctx.embedded_faces);
    ctx.body.split_disconnected_shells();
    let check = ctx.body.check(1e-3);
    let unknown_edges = ctx
        .body
        .edges
        .iter()
        .filter(|e| matches!(ctx.body.curves[e.curve], Curve::Unknown(_)))
        .count();
    BodyPrefix::Whole(ConvertedBody {
        record,
        top_level: file.records[record].type_name == "body" && file.top_level().contains(&record),
        body: ctx.body,
        issues: ctx.issues,
        skipped_faces,
        unknown_edges,
        degenerate_edges: ctx.degenerate_edges,
        tidied: ctx.tidied,
        check,
        stored_blends: ctx.stored_blends,
        offsets: Box::new(ctx.offsets.stats.get()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(v0: usize, v1: usize) -> Edge {
        Edge {
            curve: 0,
            t: [0.0, 1.0],
            vertices: [v0, v1],
            tolerance: 1e-6,
        }
    }

    fn forward(edge: usize) -> Coedge {
        Coedge {
            edge,
            forward: true,
        }
    }

    #[test]
    fn a_point_just_behind_a_closed_curves_start_projects_near_its_end() {
        // A circle of 10 mm through 65 points over [0, 1], its last point
        // its first; a point on it 0.1 mm before its start.
        let n = 64;
        let at = |a: f64| [10.0 * a.cos(), 10.0 * a.sin(), 0.0];
        let params: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
        let points: Vec<P3> = params
            .iter()
            .map(|t| at(std::f64::consts::TAU * t))
            .collect();
        let curve = Curve::Interpolated { params, points };
        let p = at(-0.01);
        let (t, period) = project_on_curve(&curve, p);
        assert!((period - 1.0).abs() < 1e-12, "{period}");
        assert!(t > 0.99, "{t}");
        assert!(brep::dist(curve.eval(t), p) < 1e-3, "{t}");
        // Just past its start: near the start.
        let (t, _) = project_on_curve(&curve, at(0.01));
        assert!(t < 0.01, "{t}");
    }

    #[test]
    fn slits_are_left_out_of_loops() {
        // A circle (edge 0, closed at vertex 0) with a slit out to vertex 1
        // and back (edge 1, both ways).
        let edges = [edge(0, 0), edge(0, 1)];
        let back = Coedge {
            edge: 1,
            forward: false,
        };
        let (loops, spurs, pinches) = tidy_loop(vec![back, forward(1), forward(0)], &edges, false);
        assert_eq!((loops, spurs, pinches), (vec![vec![forward(0)]], 1, 0));
        // Across the loop's end too.
        let (loops, spurs, _) = tidy_loop(vec![forward(1), forward(0), back], &edges, false);
        assert_eq!((loops, spurs), (vec![vec![forward(0)]], 1));
        // A loop across a periodic face with its seam edges is kept: the
        // seam's coedges do not follow one another.
        let edges = [edge(0, 0), edge(0, 1), edge(1, 1)];
        let seam = vec![forward(0), forward(1), forward(2), back];
        let (loops, spurs, pinches) = tidy_loop(seam.clone(), &edges, false);
        assert_eq!((loops, spurs, pinches), (vec![seam], 0, 0));
    }

    #[test]
    fn closed_bspline_surfaces_wrap_like_periodic_ones() {
        // mitcad#499: a surface the file keeps closed in u (closure 1),
        // whose faces' parameter curves run past its seam, is built with
        // its parameter wrapping, as a periodic one (closure 2) is.
        let mut w = crate::asm::writer::Writer::new(1, 2);
        w.record("asmheader")
            .ptr(-1)
            .int(-1)
            .str("231.6.3.65535")
            .end();
        let file = AsmFile::parse(&w.finish()).unwrap();
        let ctx = Ctx {
            file: &file,
            view: None,
            opt: Options::default(),
            body: Body::default(),
            issues: Vec::new(),
            vertex_map: IdMap::default(),
            edge_map: IdMap::default(),
            degenerate_edges: 0,
            tidied: LoopTidy::default(),
            surface_map: IdMap::default(),
            coarse_blends: HashMap::new(),
            stored_blends: Vec::new(),
            embedded_faces: Vec::new(),
            overlay: None,
            limit: Limit::NONE,
            stopped: None,
            offsets: Offsets::default(),
        };
        // Degree 1 both ways, three poles round in u (the last on the
        // first), two in v; the file's end multiplicities are the degree.
        let surface = |u_closure| Bs3Surface {
            u_degree: 1,
            v_degree: 1,
            rational: false,
            u_closure,
            v_closure: 0,
            u_knots: vec![0.0, 0.5, 1.0],
            u_mults: vec![1, 1, 1],
            v_knots: vec![0.0, 1.0],
            v_mults: vec![1, 1],
            nu: 3,
            nv: 2,
            ctrl: vec![
                [1.0, 0.0, 0.0, 1.0],
                [-1.0, 0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0, 1.0],
                [-1.0, 0.0, 1.0, 1.0],
                [1.0, 0.0, 1.0, 1.0],
            ],
        };
        let wraps = |s: &BSplineSurface| {
            let body = Body {
                surfaces: vec![Surface::BSpline(s.clone())],
                ..Body::default()
            };
            let flat = crate::flat::FlatBody::from_body(&body);
            let at = flat.surfaces[0].int_offset as usize;
            (flat.ints[at + 7], flat.ints[at + 8])
        };
        let open = ctx.bspline_surface(&surface(0)).unwrap();
        assert!(!open.u_periodic && !open.u_closed);
        assert_eq!(wraps(&open), (0, 0));
        let closed = ctx.bspline_surface(&surface(1)).unwrap();
        assert!(!closed.u_periodic && closed.u_closed && !closed.v_closed);
        assert_eq!(wraps(&closed), (1, 0));
        let periodic = ctx.bspline_surface(&surface(2)).unwrap();
        assert!(periodic.u_periodic && !periodic.u_closed);
        assert_eq!(wraps(&periodic), (1, 0));
    }

    #[test]
    fn pinched_loops_are_split() {
        // A triangle 0-1-2 with a circle (edge 3) at vertex 0 between its
        // last and first edges, and one in the middle at vertex 1.
        let edges = [edge(0, 1), edge(1, 2), edge(2, 0), edge(0, 0), edge(1, 1)];
        let (loops, _, pinches) = tidy_loop(
            vec![forward(0), forward(1), forward(2), forward(3)],
            &edges,
            true,
        );
        assert_eq!(pinches, 1);
        assert_eq!(
            loops,
            vec![vec![forward(0), forward(1), forward(2)], vec![forward(3)]]
        );
        let (loops, _, pinches) = tidy_loop(
            vec![forward(0), forward(4), forward(1), forward(2)],
            &edges,
            true,
        );
        assert_eq!(pinches, 1);
        assert_eq!(
            loops,
            vec![vec![forward(0), forward(1), forward(2)], vec![forward(4)]]
        );
    }

    #[test]
    fn revolutions_without_approximation_are_exact() {
        // A rot_spl_sur stored without its approximation (a public sample
        // drawing: 27 faces lost): its profile revolved. A line at x = 1
        // along z about the z axis: a cylinder whose file normal (du x dv,
        // u along the line, v round the axis) points inwards, against the
        // neutral natural normal (d(angle) x d(profile), outwards).
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = Ctx {
            file: &file,
            view: None,
            opt: Options {
                scale: 10.0,
                ..Options::default()
            },
            body: Body::default(),
            issues: Vec::new(),
            vertex_map: IdMap::default(),
            edge_map: IdMap::default(),
            degenerate_edges: 0,
            tidied: LoopTidy::default(),
            surface_map: IdMap::default(),
            coarse_blends: HashMap::new(),
            stored_blends: Vec::new(),
            embedded_faces: Vec::new(),
            overlay: None,
            limit: Limit::NONE,
            stopped: None,
            offsets: Offsets::default(),
        };
        let revolution = |reversed| AsmSurface::Spline {
            reversed,
            subtype: "rot_spl_sur".into(),
            geom: SplineGeom::Revolution {
                curve: Box::new(AsmCurve::Straight {
                    root: [1.0, 0.0, 0.0],
                    dir: [0.0, 0.0, 1.0],
                }),
                root: [0.0; 3],
                axis: [0.0, 0.0, 2.0],
                approx: None,
            },
            ranges: [[None; 2]; 2],
        };
        let (surface, flip) = ctx.surface_geom(&revolution(false)).unwrap();
        assert_eq!(
            surface,
            Surface::Revolution {
                curve: Curve::Line {
                    origin: [10.0, 0.0, 0.0],
                    dir: [0.0, 0.0, 1.0],
                },
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
            }
        );
        assert!(flip);
        assert!(!ctx.surface_geom(&revolution(true)).unwrap().1);
    }

    /// A context on an empty file (scale 10: model units are centimetres).
    fn empty_ctx(file: &AsmFile) -> Ctx<'_> {
        Ctx {
            file,
            view: None,
            opt: Options {
                scale: 10.0,
                ..Options::default()
            },
            body: Body::default(),
            issues: Vec::new(),
            vertex_map: IdMap::default(),
            edge_map: IdMap::default(),
            degenerate_edges: 0,
            tidied: LoopTidy::default(),
            surface_map: IdMap::default(),
            coarse_blends: HashMap::new(),
            stored_blends: Vec::new(),
            embedded_faces: Vec::new(),
            overlay: None,
            limit: Limit::NONE,
            stopped: None,
            offsets: Offsets::default(),
        }
    }

    /// A rolling ball between the floor z = 0 and the wall x = 0, its
    /// centre from x = z = 2 along y (reversed: against the curve), bent up
    /// a little on the way (so that it is no cylinder, mitcad_private#198),
    /// radius 2, over the spine's [0, 10] (mitcad#621).
    fn rolling_ball(spine_reversed: bool) -> RollingBall {
        let plane = |normal: P3, u_dir: P3| geom::BlendSide {
            support: geom::BlendSupport::Surface(AsmSurface::Plane {
                root: [0.0; 3],
                normal,
                u_dir,
            }),
            contact: None,
        };
        RollingBall {
            sides: [
                plane([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
                plane([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ],
            spine: AsmCurve::Int {
                reversed: spine_reversed,
                subtype: "off_int_cur".into(),
                geom: IntGeom::BSpline(Bs3Curve {
                    degree: 2,
                    rational: false,
                    closure: 0,
                    knots: vec![0.0, 10.0],
                    mults: vec![2, 2],
                    ctrl: vec![
                        [2.0, 0.0, 2.0, 1.0],
                        [2.0, 5.0, 2.5, 1.0],
                        [2.0, 10.0, 2.0, 1.0],
                    ],
                }),
            },
            offsets: [-2.0, -2.0],
            v_range: [0.0, 10.0],
            approx: None,
            fit: 0.0,
        }
    }

    #[test]
    fn rolling_balls_without_approximation_go_to_the_builder() {
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let blend = |rb: RollingBall, face: [[Option<f64>; 2]; 2]| AsmSurface::Spline {
            reversed: false,
            subtype: "rb_blend_spl_sur".into(),
            geom: SplineGeom::RollingBall(Box::new(rb)),
            ranges: face,
        };
        // Over the face's v range and 2 % of it more each side, in mm.
        let (surface, flip) = ctx
            .surface_geom(&blend(
                rolling_ball(false),
                [[Some(0.0), Some(1.0)], [Some(2.0), Some(7.0)]],
            ))
            .unwrap();
        assert!(!flip);
        let Surface::RollingBall {
            supports,
            spine,
            range,
            needed,
            radius,
            stored,
        } = &surface
        else {
            panic!("{surface:?}")
        };
        assert!(stored.is_none());
        assert_eq!(*radius, 20.0);
        assert_eq!(*needed, [2.0, 7.0]);
        assert!((range[0] - 1.9).abs() < 1e-12 && (range[1] - 7.1).abs() < 1e-12);
        assert!(
            matches!(&supports[0], BlendSupport::Surface(Surface::Plane { normal, .. }) if *normal == [0.0, 0.0, 1.0])
        );
        assert!(matches!(spine, Curve::BSpline(b) if b.poles[0] == [20.0, 0.0, 20.0]));
        // Without the face's range: the whole surface. A spine running
        // against its definition runs v backwards: the parameters negated,
        // the normal flipped.
        let (surface, flip) = ctx
            .surface_geom(&blend(rolling_ball(true), [[None; 2]; 2]))
            .unwrap();
        assert!(flip);
        assert!(
            matches!(surface, Surface::RollingBall { range, needed, .. } if range == [-10.0, -0.0] && needed == range)
        );
        // Offsets of different size are a varying radius: not this.
        let mut uneven = rolling_ball(false);
        uneven.offsets = [-2.0, -3.0];
        assert!(ctx.surface_geom(&blend(uneven, [[None; 2]; 2])).is_err());

        // A contact track on it (u = 1 over v in [3, 6]): the surface
        // along it, made over the v the curve spans.
        let track = AsmCurve::Int {
            reversed: false,
            subtype: "blend_int_cur".into(),
            geom: IntGeom::OnSurface {
                chart: Chart::Procedural(Box::new(blend(rolling_ball(true), [[None; 2]; 2]))),
                pcurve: Bs2Curve {
                    degree: 1,
                    rational: false,
                    closure: 0,
                    knots: vec![3.0, 6.0],
                    mults: vec![1, 1],
                    ctrl: vec![[1.0, 3.0, 1.0], [1.0, 6.0, 1.0]],
                },
                params: Vec::new(),
            },
        };
        let (curve, k) = ctx.curve(&track).unwrap();
        assert_eq!(k, 1.0);
        let Curve::OnSurface { surface, pcurve } = &curve else {
            panic!("{curve:?}")
        };
        // The reversed spine: v negated in the parameter curve too.
        assert_eq!(pcurve.poles, vec![[1.0, -3.0], [1.0, -6.0]]);
        assert_eq!(pcurve.mults, vec![2, 2]);
        assert!(
            matches!(&**surface, Surface::RollingBall { needed, .. } if *needed == [-6.0, -3.0])
        );
        assert_eq!(curve.range(), Some((3.0, 6.0)));
        assert!(curve.eval(4.0)[0].is_nan());
    }

    #[test]
    fn rolling_balls_with_approximations_too_far_off_go_to_the_builder() {
        // mitcad#622: a blend stored with an approximation (in cm, as .f3d
        // files store them) is that where its fit tolerance is within the
        // import's tolerance (0.01 mm), and made from its definition (with
        // the approximation for when OCCT cannot walk it) where farther off.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let approx = Bs3Surface {
            u_degree: 1,
            v_degree: 1,
            rational: false,
            u_closure: 0,
            v_closure: 0,
            u_knots: vec![0.0, 1.0],
            u_mults: vec![1, 1],
            v_knots: vec![0.0, 10.0],
            v_mults: vec![1, 1],
            nu: 2,
            nv: 2,
            ctrl: vec![
                [0.0, 0.0, 2.0, 1.0],
                [2.0, 0.0, 0.0, 1.0],
                [0.0, 10.0, 2.0, 1.0],
                [2.0, 10.0, 0.0, 1.0],
            ],
        };
        let blend = |fit: f64, spine_reversed: bool| AsmSurface::Spline {
            reversed: false,
            subtype: "rb_blend_spl_sur".into(),
            geom: SplineGeom::RollingBall(Box::new(RollingBall {
                approx: Some(Box::new(approx.clone())),
                fit,
                ..rolling_ball(spine_reversed)
            })),
            ranges: [[None; 2]; 2],
        };
        let (surface, flip) = ctx.surface_geom(&blend(1e-4, false)).unwrap();
        assert!(!flip);
        assert!(matches!(&surface, Surface::BSpline(b) if b.poles[1] == [0.0, 100.0, 20.0]));
        let (surface, flip) = ctx.surface_geom(&blend(0.0043, false)).unwrap();
        assert!(!flip);
        let Surface::RollingBall { needed, stored, .. } = &surface else {
            panic!("{surface:?}")
        };
        assert_eq!(*needed, [0.0, 10.0]);
        assert!(matches!(stored.as_deref(), Some(Surface::BSpline(_))));
        // The approximation runs v as the file does: not kept for a spine
        // running against its definition (the surface's v negated).
        let (surface, _) = ctx.surface_geom(&blend(0.0043, true)).unwrap();
        assert!(matches!(
            &surface,
            Surface::RollingBall { stored: None, .. }
        ));
        // Of a blend the builder does not make (a varying radius): the
        // approximation.
        let mut uneven = rolling_ball(false);
        uneven.offsets = [-2.0, -3.0];
        uneven.approx = Some(Box::new(approx.clone()));
        uneven.fit = 0.0043;
        let uneven = AsmSurface::Spline {
            reversed: false,
            subtype: "rb_blend_spl_sur".into(),
            geom: SplineGeom::RollingBall(Box::new(uneven)),
            ranges: [[None; 2]; 2],
        };
        assert!(matches!(
            ctx.surface_geom(&uneven).unwrap().0,
            Surface::BSpline(_)
        ));

        // A contact curve stored with its approximation: that where close
        // enough, else the blend along its parameter curve (u = 1).
        let contact = |fit: f64, blend_fit: f64| AsmCurve::Int {
            reversed: false,
            subtype: "blend_int_cur".into(),
            geom: IntGeom::Approximated {
                approx: Bs3Curve {
                    degree: 1,
                    rational: false,
                    closure: 0,
                    knots: vec![2.0, 7.0],
                    mults: vec![1, 1],
                    ctrl: vec![[2.0, 2.0, 0.0, 1.0], [2.0, 7.0, 0.0, 1.0]],
                },
                fit,
                exact: Box::new(IntGeom::OnSurface {
                    chart: Chart::Procedural(Box::new(blend(blend_fit, false))),
                    pcurve: Bs2Curve {
                        degree: 1,
                        rational: false,
                        closure: 0,
                        knots: vec![2.0, 7.0],
                        mults: vec![1, 1],
                        ctrl: vec![[1.0, 2.0, 1.0], [1.0, 7.0, 1.0]],
                    },
                    params: Vec::new(),
                }),
            },
        };
        let (curve, _) = ctx.curve(&contact(1e-4, 0.0043)).unwrap();
        assert!(matches!(curve, Curve::BSpline(_)), "{curve:?}");
        let (curve, k) = ctx.curve(&contact(0.0043, 0.0043)).unwrap();
        assert_eq!(k, 1.0);
        let Curve::OnSurface { surface, pcurve } = &curve else {
            panic!("{curve:?}")
        };
        assert_eq!(pcurve.poles, vec![[1.0, 2.0], [1.0, 7.0]]);
        assert!(matches!(&**surface, Surface::RollingBall { needed, .. } if *needed == [2.0, 7.0]));
        // On a blend whose approximation is close enough: the curve on
        // that approximation (through its points).
        let (curve, _) = ctx.curve(&contact(0.0043, 1e-4)).unwrap();
        let Curve::Interpolated { points, .. } = &curve else {
            panic!("{curve:?}")
        };
        assert_eq!(points[0], [20.0, 20.0, 0.0]);
    }

    #[test]
    fn faces_on_blends_kept_as_their_coarse_approximation_are_reported() {
        // mitcad#622: a face on a blend whose stored approximation is too
        // far off (0.043 mm). Of a varying radius the converter keeps the
        // approximation and says why.
        let file = crate::asm::geom::tests::coarse_blend_face_file([-2.0, -3.0]);
        let mut ctx = empty_ctx(&file);
        let face = ctx.face(2).unwrap().unwrap();
        assert!(matches!(ctx.body.surfaces[0], Surface::BSpline(_)));
        let [blend] = &ctx.stored_blends[..] else {
            panic!("{:?}", ctx.stored_blends)
        };
        assert_eq!((blend.face_record, blend.face, blend.surface), (2, face, 0));
        assert!((blend.fit_mm - 0.043).abs() < 1e-12);
        let none: [&str; 0] = [];
        let why = blend.reason(&none).expect("a reason");
        assert!(why.contains("not a constant radius"), "{why}");
        let note = blend.note(&why);
        assert!(
            note.starts_with("face 2: ") && note.contains("0.043 mm"),
            "{note}"
        );

        // Between the floor and the wall along their corner: the cylinder
        // (mitcad_private#198), exact, so nothing to report.
        let file = crate::asm::geom::tests::coarse_blend_face_file([-2.0, -2.0]);
        let mut ctx = empty_ctx(&file);
        ctx.face(2).unwrap().unwrap();
        assert!(
            matches!(&ctx.body.surfaces[0], Surface::Cone { radius, half_angle, .. } if *radius == 20.0 && *half_angle == 0.0),
            "{:?}",
            ctx.body.surfaces[0]
        );
        assert!(ctx.stored_blends.is_empty());

        // Of a constant radius the builder walks it: said only where the
        // builder took the approximation, with its reason (the floor tilted:
        // no cylinder).
        let file = crate::asm::geom::tests::coarse_blend_face_file_with(
            [-2.0, -2.0],
            crate::asm::geom::tests::tilted_floor_side,
        );
        let mut ctx = empty_ctx(&file);
        ctx.face(2).unwrap().unwrap();
        assert!(matches!(
            &ctx.body.surfaces[0],
            Surface::RollingBall {
                stored: Some(_),
                ..
            }
        ));
        let [blend] = &ctx.stored_blends[..] else {
            panic!("{:?}", ctx.stored_blends)
        };
        assert_eq!(blend.why, None);
        assert_eq!(blend.reason(&["surface 3: other"]), None);
        assert_eq!(
            blend
                .reason(&[
                    "surface 3: other",
                    "stored approximation of surface 0: rolling-ball blend: OCCT's walking along the spine failed"
                ])
                .as_deref(),
            Some("walk failed: rolling-ball blend: OCCT's walking along the spine failed")
        );
        assert_eq!(
            blend.reason(&["stored approximation of surface 1: no"]),
            None
        );
    }

    #[test]
    fn rolling_balls_round_a_whole_closed_spine_are_closed() {
        // mitcad#622: over a whole period of a closed spine the surface is
        // made over exactly that period (no margin), so the builder closes
        // it; over less, 2 % more each side.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let mut rb = rolling_ball(false);
        rb.spine = AsmCurve::Ellipse {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            major: [5.0, 0.0, 0.0],
            ratio: 1.0,
        };
        rb.v_range = [0.0, std::f64::consts::TAU];
        let (surface, _) = ctx.rolling_ball(&rb, None).unwrap();
        assert!(
            matches!(surface, Surface::RollingBall { range, needed, .. } if range == needed && range == [0.0, std::f64::consts::TAU])
        );
        let (surface, _) = ctx.rolling_ball(&rb, Some([1.0, 2.0])).unwrap();
        assert!(
            matches!(surface, Surface::RollingBall { range, .. } if (range[0] - 0.98).abs() < 1e-12 && (range[1] - 2.02).abs() < 1e-12)
        );
    }

    #[test]
    fn sum_surfaces_without_approximation_are_exact() {
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let parabola = |reversed| AsmCurve::Int {
            reversed,
            subtype: "exact_int_cur".into(),
            geom: IntGeom::BSpline(Bs3Curve {
                degree: 2,
                rational: false,
                closure: 0,
                knots: vec![0.0, 1.0],
                mults: vec![2, 2],
                ctrl: vec![
                    [0.0, 0.0, 0.0, 1.0],
                    [1.0, 1.0, 0.0, 1.0],
                    [2.0, 0.0, 0.0, 1.0],
                ],
            }),
        };
        let line = AsmCurve::Straight {
            root: [0.0, 0.0, 5.0],
            dir: [0.0, 0.0, 2.0],
        };
        let sum = |curves: [AsmCurve; 2]| AsmSurface::Spline {
            reversed: false,
            subtype: "sum_spl_sur".into(),
            geom: SplineGeom::Sum {
                curves: Box::new(curves),
                origin: [0.0, 0.0, 5.0],
            },
            ranges: [[None; 2]; 2],
        };
        // A curve and a line: the curve moved by the line's root less the
        // origin (here none), swept along the line.
        let (surface, flip) = ctx
            .surface_geom(&sum([parabola(false), line.clone()]))
            .unwrap();
        assert!(!flip);
        let Surface::Extrusion { curve, dir } = &surface else {
            panic!("{surface:?}")
        };
        assert_eq!(*dir, [0.0, 0.0, 1.0]);
        assert!(matches!(curve, Curve::BSpline(b) if b.poles[1] == [10.0, 10.0, 0.0]));
        // Reversed profile, or the line first: du x dv against the
        // extrusion's natural normal.
        assert!(
            ctx.surface_geom(&sum([parabola(true), line.clone()]))
                .unwrap()
                .1
        );
        assert!(ctx.surface_geom(&sum([line, parabola(false)])).unwrap().1);
        // Two B-splines: poles summed less the origin.
        let (surface, flip) = ctx
            .surface_geom(&sum([parabola(false), parabola(false)]))
            .unwrap();
        assert!(!flip);
        let Surface::BSpline(b) = &surface else {
            panic!("{surface:?}")
        };
        assert_eq!((b.nu, b.nv), (3, 3));
        let p = b.eval(0.5, 0.25);
        let a = |t: f64| [20.0 * t, 20.0 * t * (1.0 - t), 0.0];
        let want = brep::sub(brep::add(a(0.5), a(0.25)), [0.0, 0.0, 50.0]);
        for (got, want) in p.iter().zip(want) {
            assert!((got - want).abs() < 1e-9, "{p:?}");
        }
    }

    /// mitcad#1837: two curves of 1100 poles each, a few kilobytes of a
    /// file, would make a sum surface of 1.21 million poles; it is
    /// refused in words before anything is allocated for it.
    #[test]
    fn oversized_sum_surfaces_are_refused() {
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let n = 1100;
        assert!(n * n > brep::MAX_SURFACE_POLES);
        let long = || AsmCurve::Int {
            reversed: false,
            subtype: "exact_int_cur".into(),
            geom: IntGeom::BSpline(Bs3Curve {
                degree: 1,
                rational: false,
                closure: 0,
                knots: (0..n).map(|i| i as f64).collect(),
                mults: vec![1; n],
                ctrl: (0..n).map(|i| [i as f64, 0.0, 0.0, 1.0]).collect(),
            }),
        };
        let sum = AsmSurface::Spline {
            reversed: false,
            subtype: "sum_spl_sur".into(),
            geom: SplineGeom::Sum {
                curves: Box::new([long(), long()]),
                origin: [0.0; 3],
            },
            ranges: [[None; 2]; 2],
        };
        let e = ctx.surface_geom(&sum).expect_err("refused");
        assert_eq!(
            e.0,
            "a sum surface with more control points than MitCad builds"
        );
    }

    #[test]
    fn offset_surfaces_without_approximation_are_exact() {
        // mitcad_private#198: an offset of a plane is the plane moved; of a
        // B-spline, OCCT's offset surface of it, along its du x dv.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let offset = |support: AsmSurface, against: bool| AsmSurface::Spline {
            reversed: false,
            subtype: "off_spl_sur".into(),
            geom: SplineGeom::Offset {
                support: Box::new(support),
                distance: 0.5,
                against,
                approx: None,
                fit: 0.0,
                support_chart: None,
            },
            ranges: [[None; 2]; 2],
        };
        let floor = AsmSurface::Plane {
            root: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            u_dir: [1.0, 0.0, 0.0],
        };
        let (surface, flip) = ctx.surface_geom(&offset(floor.clone(), false)).unwrap();
        assert!(matches!(surface, Surface::Plane { origin, .. } if origin == [0.0, 0.0, 5.0]));
        assert!(!flip);
        // The support's du x dv against its normal: the other way, and the
        // file's normal against the plane's.
        let (surface, flip) = ctx.surface_geom(&offset(floor, true)).unwrap();
        assert!(matches!(surface, Surface::Plane { origin, .. } if origin == [0.0, 0.0, -5.0]));
        assert!(flip);
        let patch = AsmSurface::Spline {
            reversed: false,
            subtype: "exact_spl_sur".into(),
            geom: SplineGeom::BSpline {
                surface: Box::new(Bs3Surface {
                    u_degree: 1,
                    v_degree: 1,
                    rational: false,
                    u_closure: 0,
                    v_closure: 0,
                    u_knots: vec![0.0, 1.0],
                    u_mults: vec![1, 1],
                    v_knots: vec![0.0, 1.0],
                    v_mults: vec![1, 1],
                    nu: 2,
                    nv: 2,
                    ctrl: vec![
                        [0.0, 0.0, 0.0, 1.0],
                        [1.0, 0.0, 0.0, 1.0],
                        [0.0, 1.0, 0.0, 1.0],
                        [1.0, 1.0, 1.0, 1.0],
                    ],
                }),
                exact: true,
            },
            ranges: [[None; 2]; 2],
        };
        let (surface, flip) = ctx.surface_geom(&offset(patch, false)).unwrap();
        assert!(!flip);
        assert!(
            matches!(&surface, Surface::Offset { basis, distance } if matches!(**basis, Surface::BSpline(_)) && *distance == 5.0),
            "{surface:?}"
        );
    }

    /// A bilinear B-spline through four corners (model units): `u` from
    /// `p00` to `p10`, `v` from `p00` to `p01`, both over [0, 1].
    fn bilinear(p00: P3, p10: P3, p01: P3, p11: P3) -> Bs3Surface {
        let w = |p: P3| [p[0], p[1], p[2], 1.0];
        Bs3Surface {
            u_degree: 1,
            v_degree: 1,
            rational: false,
            u_closure: 0,
            v_closure: 0,
            u_knots: vec![0.0, 1.0],
            u_mults: vec![1, 1],
            v_knots: vec![0.0, 1.0],
            v_mults: vec![1, 1],
            nu: 2,
            nv: 2,
            // Stored with u varying fastest.
            ctrl: vec![w(p00), w(p10), w(p01), w(p11)],
        }
    }

    /// An `off_spl_sur` of `support` by `distance` stored with its
    /// approximation `approx` of fit tolerance `fit` (model units).
    fn stored_offset(
        support: AsmSurface,
        distance: f64,
        approx: Bs3Surface,
        fit: f64,
        reversed: bool,
    ) -> AsmSurface {
        AsmSurface::Spline {
            reversed,
            subtype: "off_spl_sur".into(),
            geom: SplineGeom::Offset {
                support: Box::new(support),
                distance,
                against: false,
                approx: Some(Box::new(approx)),
                fit,
                support_chart: None,
            },
            ranges: [[None; 2]; 2],
        }
    }

    /// mitcad#5341: a conversion checks each offset against its definition
    /// once. The same offset again (an intcurve's own copy of its face's
    /// surface) takes the first check's answer, the same surface, and the
    /// stats count it; another offset is checked on its own, one whose
    /// approximation is close enough not at all, and one that does not show
    /// the offset keeps its answer too.
    #[test]
    fn offsets_are_checked_once_in_a_conversion() {
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let patch = |z: f64| bilinear([0.0, 0.0, z], [1.0, 0.0, z], [0.0, 1.0, z], [1.0, 1.0, z]);
        let support = || AsmSurface::Spline {
            reversed: false,
            subtype: "sweep_sur".into(),
            geom: SplineGeom::BSpline {
                surface: Box::new(patch(0.0)),
                exact: false,
            },
            ranges: [[None; 2]; 2],
        };
        let above = || stored_offset(support(), -0.2, patch(0.2), 0.005, false);
        let first = ctx.surface_geom(&above()).unwrap();
        let again = ctx.surface_geom(&above()).unwrap();
        assert!(matches!(first.0, Surface::Offset { .. }), "{first:?}");
        assert_eq!(first, again);
        let stats = ctx.offsets.stats.get();
        assert_eq!((stats.surfaces, stats.checked, stats.reused), (2, 1, 1));
        assert!(stats.seconds >= 0.0);
        // Another approximation (below): checked on its own, made.
        let (below, _) = ctx
            .surface_geom(&stored_offset(support(), 0.2, patch(-0.2), 0.005, false))
            .unwrap();
        assert!(
            matches!(below, Surface::Offset { distance, .. } if distance == -2.0),
            "{below:?}"
        );
        // Close enough: the approximation, not checked.
        ctx.surface_geom(&stored_offset(support(), -0.2, patch(0.2), 0.0005, false))
            .unwrap();
        let stats = ctx.offsets.stats.get();
        assert_eq!((stats.surfaces, stats.checked, stats.reused), (3, 2, 1));
        // Not at the offset's distance: checked once, not made, twice.
        for _ in 0..2 {
            let (surface, _) = ctx
                .surface_geom(&stored_offset(support(), -0.2, patch(0.25), 0.005, false))
                .unwrap();
            assert!(matches!(surface, Surface::BSpline(_)), "{surface:?}");
        }
        let stats = ctx.offsets.stats.get();
        assert_eq!((stats.surfaces, stats.checked, stats.reused), (3, 3, 2));
        // Curves on the first offset: its check is taken, the parameters'
        // check is made once.
        let chart = Chart::Procedural(Box::new(above()));
        assert!(ctx.on_definition(&chart));
        assert!(ctx.on_definition(&chart));
        let stats = ctx.offsets.stats.get();
        assert_eq!((stats.checked, stats.reused), (3, 4));
    }

    #[test]
    fn offsets_stored_with_an_approximation_too_far_off_are_made_from_their_definition() {
        // mitcad#5236: a shell's inner faces stored as offsets with their
        // approximation up to 0.07 mm off: where the fit tolerance is
        // larger than the import's, the support offset on the side the
        // approximation lies; else, or where the approximation does not
        // lie at the offset's distance, the approximation.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let patch = |z: f64| bilinear([0.0, 0.0, z], [1.0, 0.0, z], [0.0, 1.0, z], [1.0, 1.0, z]);
        let support = || AsmSurface::Spline {
            reversed: false,
            subtype: "sweep_sur".into(),
            geom: SplineGeom::BSpline {
                surface: Box::new(patch(0.0)),
                exact: false,
            },
            ranges: [[None; 2]; 2],
        };
        let offset_of = |surface: &Surface| match surface {
            Surface::Offset { basis, distance } if matches!(**basis, Surface::BSpline(_)) => {
                Some(*distance)
            }
            _ => None,
        };
        // 2 mm above, its approximation 0.05 mm off: the offset, along the
        // support's du x dv (+z), as the approximation's.
        let (surface, flip) = ctx
            .surface_geom(&stored_offset(support(), -0.2, patch(0.2), 0.005, false))
            .unwrap();
        assert_eq!(offset_of(&surface), Some(2.0), "{surface:?}");
        assert!(!flip);
        // Below: the other side, whatever the stored distance's sign.
        let (surface, _) = ctx
            .surface_geom(&stored_offset(support(), 0.2, patch(-0.2), 0.005, false))
            .unwrap();
        assert_eq!(offset_of(&surface), Some(-2.0), "{surface:?}");
        // The support's and the approximation's u the other way (an offset
        // keeps its support's parameters): the support's du x dv down, the
        // offset above it at -2 mm; the face's sense as stored.
        let turned = |z: f64| bilinear([1.0, 0.0, z], [0.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]);
        let turned_support = AsmSurface::Spline {
            reversed: false,
            subtype: "sweep_sur".into(),
            geom: SplineGeom::BSpline {
                surface: Box::new(turned(0.0)),
                exact: false,
            },
            ranges: [[None; 2]; 2],
        };
        let (surface, flip) = ctx
            .surface_geom(&stored_offset(
                turned_support.clone(),
                -0.2,
                turned(0.2),
                0.005,
                true,
            ))
            .unwrap();
        assert_eq!(offset_of(&surface), Some(-2.0), "{surface:?}");
        assert!(flip);
        // Parameters other than the support's: not the offset's.
        let (surface, _) = ctx
            .surface_geom(&stored_offset(
                turned_support,
                -0.2,
                patch(0.2),
                0.005,
                false,
            ))
            .unwrap();
        assert!(matches!(surface, Surface::BSpline(_)), "{surface:?}");
        // Close enough (0.005 mm): the approximation.
        let (surface, flip) = ctx
            .surface_geom(&stored_offset(support(), -0.2, patch(0.2), 0.0005, false))
            .unwrap();
        assert!(matches!(surface, Surface::BSpline(_)), "{surface:?}");
        assert!(!flip);
        // An approximation 0.5 mm from the distance: not the offset's.
        let (surface, _) = ctx
            .surface_geom(&stored_offset(support(), -0.2, patch(0.25), 0.005, false))
            .unwrap();
        assert!(matches!(surface, Surface::BSpline(_)), "{surface:?}");

        // An elliptic cylinder (20 by 10 mm about z): a linear extrusion
        // of its ellipse, natural normal outwards. Its offset 2 mm out
        // near the major axis's end, approximated by a small plane patch
        // (0.001 mm off the offset there).
        let elliptic = || AsmSurface::Cone {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            major: [2.0, 0.0, 0.0],
            ratio: 0.5,
            sin: 0.0,
            cos: 1.0,
        };
        let out = |t: f64, by: f64, z: f64| {
            let n = brep::normalize([t.cos(), 2.0 * t.sin(), 0.0]);
            [2.0 * t.cos() + by * n[0], t.sin() + by * n[1], z]
        };
        let strip = |by: f64| {
            bilinear(
                out(-0.01, by, 0.0),
                out(0.01, by, 0.0),
                out(-0.01, by, 1.0),
                out(0.01, by, 1.0),
            )
        };
        let (surface, flip) = ctx
            .surface_geom(&stored_offset(elliptic(), -0.2, strip(0.2), 0.005, false))
            .unwrap();
        assert!(
            matches!(&surface, Surface::Offset { basis, distance } if matches!(**basis, Surface::Extrusion { .. }) && (*distance - 2.0).abs() < 1e-12),
            "{surface:?}"
        );
        assert!(!flip);
        // Stored with its u the other way round: its du x dv inwards,
        // against the extrusion's natural normal.
        let turned = bilinear(
            out(0.01, 0.2, 0.0),
            out(-0.01, 0.2, 0.0),
            out(0.01, 0.2, 1.0),
            out(-0.01, 0.2, 1.0),
        );
        let (surface, flip) = ctx
            .surface_geom(&stored_offset(elliptic(), -0.2, turned, 0.005, false))
            .unwrap();
        assert!(
            matches!(&surface, Surface::Offset { distance, .. } if (*distance - 2.0).abs() < 1e-12),
            "{surface:?}"
        );
        assert!(flip);
        let (surface, _) = ctx
            .surface_geom(&stored_offset(elliptic(), -0.2, strip(-0.2), 0.005, false))
            .unwrap();
        assert!(
            matches!(&surface, Surface::Offset { distance, .. } if (*distance + 2.0).abs() < 1e-12),
            "{surface:?}"
        );
        // 1 mm out is not the offset's 2 mm.
        let (surface, _) = ctx
            .surface_geom(&stored_offset(elliptic(), -0.2, strip(0.1), 0.005, false))
            .unwrap();
        assert!(matches!(surface, Surface::BSpline(_)), "{surface:?}");

        // A cylinder of 20 mm about z, its offset 2 mm in.
        let cylinder = || AsmSurface::Cone {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            major: [2.0, 0.0, 0.0],
            ratio: 1.0,
            sin: 0.0,
            cos: 1.0,
        };
        let inside = |t: f64, z: f64| [1.8 * t.cos(), 1.8 * t.sin(), z];
        let approx = bilinear(
            inside(-0.001, 0.0),
            inside(0.001, 0.0),
            inside(-0.001, 1.0),
            inside(0.001, 1.0),
        );
        let (surface, _) = ctx
            .surface_geom(&stored_offset(cylinder(), 0.2, approx, 0.005, false))
            .unwrap();
        assert!(
            matches!(&surface, Surface::Offset { basis, distance } if matches!(**basis, Surface::Cone { .. }) && (*distance + 2.0).abs() < 1e-9),
            "{surface:?}"
        );
    }

    #[test]
    fn iso_lines_of_offsets_made_from_their_definition_are_on_them() {
        // mitcad#5236: a par_int_cur along a shell's inner face, stored
        // with an approximation of the face's fit tolerance: on the offset
        // where that is made from its definition, else its approximation.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let patch = |z: f64| bilinear([0.0, 0.0, z], [1.0, 0.0, z], [0.0, 1.0, z], [1.0, 1.0, z]);
        let support = AsmSurface::Spline {
            reversed: false,
            subtype: "sweep_sur".into(),
            geom: SplineGeom::BSpline {
                surface: Box::new(patch(0.0)),
                exact: false,
            },
            ranges: [[None; 2]; 2],
        };
        let line = |surface_fit: f64| AsmCurve::Int {
            reversed: false,
            subtype: "par_int_cur".into(),
            geom: IntGeom::Approximated {
                approx: Bs3Curve {
                    degree: 1,
                    rational: false,
                    closure: 0,
                    knots: vec![0.0, 1.0],
                    mults: vec![1, 1],
                    ctrl: vec![[0.2, 0.5, 0.2, 1.0], [0.8, 0.5, 0.2, 1.0]],
                },
                fit: 0.005,
                exact: Box::new(IntGeom::OnSurface {
                    chart: Chart::Procedural(Box::new(stored_offset(
                        support.clone(),
                        -0.2,
                        patch(0.2),
                        surface_fit,
                        false,
                    ))),
                    pcurve: Bs2Curve {
                        degree: 1,
                        rational: false,
                        closure: 0,
                        knots: vec![0.0, 1.0],
                        mults: vec![1, 1],
                        ctrl: vec![[0.2, 0.5, 1.0], [0.8, 0.5, 1.0]],
                    },
                    params: Vec::new(),
                }),
            },
        };
        let (curve, _) = ctx.curve(&line(0.005)).unwrap();
        assert!(
            matches!(&curve, Curve::OnSurface { surface, .. } if matches!(**surface, Surface::Offset { .. })),
            "{curve:?}"
        );
        // The face's approximation close enough: the curve's own.
        let (curve, _) = ctx.curve(&line(0.0005)).unwrap();
        assert!(matches!(curve, Curve::BSpline(_)), "{curve:?}");
    }

    #[test]
    fn iso_lines_of_offsets_of_extrusions_are_on_them() {
        // mitcad#5259: a par_int_cur along a shell's inner face that is an
        // offset of an extruded ellipse (a cyl_spl_sur, an elliptic
        // cylinder) made from its definition: the offset along its
        // parameter curve, the file's parameters carried onto the
        // extrusion's, on the exact offset within 0.000 001 mm. Where the
        // parameters are not carried, the curve's approximation.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        // 2 mm out from the ellipse of 20 by 10 mm about z (cm) at its
        // angle t, at the height z.
        let out = |t: f64, z: f64| -> P3 {
            let n = brep::normalize([t.cos(), 2.0 * t.sin(), 0.0]);
            [2.0 * t.cos() + 0.2 * n[0], t.sin() + 0.2 * n[1], z]
        };
        // An approximation over u x v through the offset's points `at` its
        // corners (bilinear: within 0.006 mm of the offset).
        let approx_of = |u: [f64; 2], v: [f64; 2], at: &dyn Fn(f64, f64) -> P3| {
            let mut b = bilinear(
                at(u[0], v[0]),
                at(u[1], v[0]),
                at(u[0], v[1]),
                at(u[1], v[1]),
            );
            b.u_knots = u.to_vec();
            b.v_knots = v.to_vec();
            b
        };
        // An iso-parameter line on `surface` from `from` to `to` (the
        // file's parameters), its approximation through its ends.
        let iso =
            |surface: &AsmSurface, from: [f64; 2], to: [f64; 2], at: &dyn Fn(f64, f64) -> P3| {
                let (a, b) = (at(from[0], from[1]), at(to[0], to[1]));
                AsmCurve::Int {
                    reversed: false,
                    subtype: "par_int_cur".into(),
                    geom: IntGeom::Approximated {
                        approx: Bs3Curve {
                            degree: 1,
                            rational: false,
                            closure: 0,
                            knots: vec![0.0, 1.0],
                            mults: vec![1, 1],
                            ctrl: vec![[a[0], a[1], a[2], 1.0], [b[0], b[1], b[2], 1.0]],
                        },
                        fit: 0.005,
                        exact: Box::new(IntGeom::OnSurface {
                            chart: Chart::Procedural(Box::new(surface.clone())),
                            pcurve: Bs2Curve {
                                degree: 1,
                                rational: false,
                                closure: 0,
                                knots: vec![0.0, 1.0],
                                mults: vec![1, 1],
                                ctrl: vec![[from[0], from[1], 1.0], [to[0], to[1], 1.0]],
                            },
                            params: Vec::new(),
                        }),
                    },
                }
            };
        // The made curve on the offset 2 mm out from the extrusion, and
        // the largest distance (mm) of its points from the exact offset at
        // the file's parameters, at 11 points along it.
        let off_the_offset = |curve: &Curve,
                              from: [f64; 2],
                              to: [f64; 2],
                              at: &dyn Fn(f64, f64) -> P3|
         -> f64 {
            let Curve::OnSurface { surface, pcurve } = curve else {
                panic!("{curve:?}")
            };
            assert!(
                matches!(&**surface, Surface::Offset { basis, distance } if matches!(**basis, Surface::Extrusion { .. }) && (*distance - 2.0).abs() < 1e-12),
                "{surface:?}"
            );
            let (a, b) = (pcurve.poles[0], pcurve.poles[1]);
            (0..=10)
                .map(|i| {
                    let s = i as f64 / 10.0;
                    let lerp = |p: [f64; 2], q: [f64; 2]| {
                        [p[0] + s * (q[0] - p[0]), p[1] + s * (q[1] - p[1])]
                    };
                    let [u, v] = lerp(from, to);
                    let [mu, mv] = lerp(a, b);
                    let made = made_offset_point(surface, mu, mv).unwrap();
                    brep::norm(brep::sub(made, brep::scale(at(u, v), 10.0)))
                })
                .fold(0.0, f64::max)
        };

        // A cyl_spl_sur of the ellipse along z, 5 mm a unit of v: at (u,
        // v) the offset's point out(u, 0.5 v).
        let extruded = AsmSurface::Spline {
            reversed: false,
            subtype: "cyl_spl_sur".into(),
            geom: SplineGeom::Extrusion {
                curve: Box::new(AsmCurve::Ellipse {
                    center: [0.0; 3],
                    normal: [0.0, 0.0, 1.0],
                    major: [2.0, 0.0, 0.0],
                    ratio: 0.5,
                }),
                dir: [0.0, 0.0, 0.5],
            },
            ranges: [[None; 2]; 2],
        };
        let on_extruded = |u: f64, v: f64| out(u, 0.5 * v);
        let face = stored_offset(
            extruded.clone(),
            -0.2,
            approx_of([-0.02, 0.02], [0.0, 1.0], &on_extruded),
            0.005,
            false,
        );
        for (from, to) in [([0.005, 0.2], [0.005, 0.8]), ([-0.015, 0.5], [0.015, 0.5])] {
            let (curve, _) = ctx.curve(&iso(&face, from, to, &on_extruded)).unwrap();
            let off = off_the_offset(&curve, from, to, &on_extruded);
            assert!(off < 1e-6, "{from:?} to {to:?}: {off} mm");
        }
        // An approximation in other parameters (the angle a tenth of u):
        // the face is the offset, its curves keep their approximation.
        let slow = |u: f64, v: f64| out(0.1 * u, 0.5 * v);
        let face = stored_offset(
            extruded,
            -0.2,
            approx_of([-0.2, 0.2], [0.0, 1.0], &slow),
            0.005,
            false,
        );
        let (surface, _) = ctx.surface_geom(&face).unwrap();
        assert!(matches!(surface, Surface::Offset { .. }), "{surface:?}");
        let (curve, _) = ctx
            .curve(&iso(&face, [0.05, 0.2], [0.05, 0.8], &slow))
            .unwrap();
        assert!(matches!(curve, Curve::BSpline(_)), "{curve:?}");

        // An elliptic cylinder: in the cone's chart, u along the axis (by
        // |cos| u_scale, 2.5 mm a unit, against it when the cone's u sense
        // is reversed), v the angle.
        let cone = AsmSurface::Cone {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            major: [2.0, 0.0, 0.0],
            ratio: 0.5,
            sin: 0.0,
            cos: -1.0,
        };
        for u_reversed in [false, true] {
            let sense = if u_reversed { -1.0 } else { 1.0 };
            let on_cone = move |u: f64, v: f64| out(v, sense * 0.25 * u);
            let mut face = stored_offset(
                cone.clone(),
                -0.2,
                approx_of([0.0, 1.0], [-0.02, 0.02], &on_cone),
                0.005,
                false,
            );
            // Without the cone's chart its parameters are not known.
            let (curve, _) = ctx
                .curve(&iso(&face, [0.2, 0.005], [0.8, 0.005], &on_cone))
                .unwrap();
            assert!(matches!(curve, Curve::BSpline(_)), "{curve:?}");
            if let AsmSurface::Spline {
                geom: SplineGeom::Offset { support_chart, .. },
                ..
            } = &mut face
            {
                *support_chart = Some(Box::new(Chart::Cone {
                    center: [0.0; 3],
                    axis: [0.0, 0.0, 1.0],
                    major: [2.0, 0.0, 0.0],
                    minor: [0.0, 1.0, 0.0],
                    sin: 0.0,
                    cos: -1.0,
                    u_scale: 0.25,
                    u_reversed,
                }));
            }
            for (from, to) in [([0.2, 0.005], [0.8, 0.005]), ([0.5, -0.015], [0.5, 0.015])] {
                let (curve, _) = ctx.curve(&iso(&face, from, to, &on_cone)).unwrap();
                let off = off_the_offset(&curve, from, to, &on_cone);
                assert!(off < 1e-6, "{u_reversed} {from:?} to {to:?}: {off} mm");
            }
        }
    }

    #[test]
    #[allow(clippy::excessive_precision)] // a profile's points as stored in a file
    fn round_extrusions_are_cylinders() {
        // mitcad_private#198: a circle swept along its normal is a
        // cylinder, its natural normal outwards: as the extrusion's where
        // the circle runs counter-clockwise about the direction.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let extrusion = |curve: AsmCurve, dir: P3| AsmSurface::Spline {
            reversed: false,
            subtype: "cyl_spl_sur".into(),
            geom: SplineGeom::Extrusion {
                curve: Box::new(curve),
                dir,
            },
            ranges: [[None; 2]; 2],
        };
        let circle = AsmCurve::Ellipse {
            center: [1.0, 2.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            major: [3.0, 0.0, 0.0],
            ratio: 1.0,
        };
        let (surface, flip) = ctx
            .surface_geom(&extrusion(circle.clone(), [0.0, 0.0, 5.0]))
            .unwrap();
        assert_eq!(
            surface,
            Surface::Cone {
                origin: [10.0, 20.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                radius: 30.0,
                half_angle: 0.0,
            }
        );
        assert!(!flip);
        let (_, flip) = ctx
            .surface_geom(&extrusion(circle, [0.0, 0.0, -5.0]))
            .unwrap();
        assert!(flip);
        // A rational quadratic circle of four quarters (radius 1 cm about
        // z, the file's end multiplicities the degree): the same, and
        // reversed the other way round.
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let ring = |reversed| AsmCurve::Int {
            reversed,
            subtype: "exact_int_cur".into(),
            geom: IntGeom::BSpline(Bs3Curve {
                degree: 2,
                rational: true,
                closure: 1,
                knots: vec![0.0, 0.25, 0.5, 0.75, 1.0],
                mults: vec![2, 2, 2, 2, 2],
                ctrl: [
                    [1.0, 0.0],
                    [1.0, 1.0],
                    [0.0, 1.0],
                    [-1.0, 1.0],
                    [-1.0, 0.0],
                    [-1.0, -1.0],
                    [0.0, -1.0],
                    [1.0, -1.0],
                    [1.0, 0.0],
                ]
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let wi = if i % 2 == 1 { w } else { 1.0 };
                    [p[0], p[1], 0.0, wi]
                })
                .collect(),
            }),
        };
        let (surface, flip) = ctx
            .surface_geom(&extrusion(ring(false), [0.0, 0.0, 2.0]))
            .unwrap();
        let Surface::Cone {
            origin,
            radius,
            half_angle,
            ..
        } = surface
        else {
            panic!("{surface:?}")
        };
        assert!(brep::norm(origin) < 1e-9 && (radius - 10.0).abs() < 1e-9 && half_angle == 0.0);
        assert!(!flip);
        assert!(
            ctx.surface_geom(&extrusion(ring(true), [0.0, 0.0, 2.0]))
                .unwrap()
                .1
        );
        // Swept obliquely, or a curve that is no circle: an extrusion.
        let tilted = AsmCurve::Ellipse {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            major: [3.0, 0.0, 0.0],
            ratio: 1.0,
        };
        assert!(matches!(
            ctx.surface_geom(&extrusion(tilted, [0.0, 1.0, 5.0]))
                .unwrap()
                .0,
            Surface::Extrusion { .. }
        ));
        let oval = AsmCurve::Ellipse {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            major: [3.0, 0.0, 0.0],
            ratio: 0.5,
        };
        assert!(matches!(
            ctx.surface_geom(&extrusion(oval, [0.0, 0.0, 5.0]))
                .unwrap()
                .0,
            Surface::Extrusion { .. }
        ));
        // A profile of a long line and then a short bend (degree 2, the
        // line's span first, as a file stored it): its first three points
        // at a third and two thirds of its range lie on the line, and the
        // circle through them, 1e16 mm wide, is not taken for it
        // (mitcad_private#198: the faces' vertices were mm off it).
        let bent = |ctrl: &[[f64; 3]], knots: Vec<f64>| AsmCurve::Int {
            reversed: false,
            subtype: "exact_int_cur".into(),
            geom: IntGeom::BSpline(Bs3Curve {
                degree: 2,
                rational: false,
                closure: 0,
                mults: vec![2; knots.len()],
                knots,
                ctrl: ctrl.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect(),
            }),
        };
        let line_and_bend = bent(
            &[
                [-2.5803664572168227, 1.746, 0.7679655154297169],
                [-0.886937719591222, 1.746, 1.6415195382965358],
                [0.8064910180343794, 1.746, 2.515073561163357],
                [0.8945234984912187, 1.746, 2.560485054270447],
                [0.9453212102898616, 1.746, 2.644722421367375],
            ],
            vec![-19.2364082988182, 0.0, 1.0],
        );
        assert!(matches!(
            ctx.surface_geom(&extrusion(line_and_bend, [0.0, -1.0, 0.0]))
                .unwrap()
                .0,
            Surface::Extrusion { .. }
        ));
        // A straight B-spline: no circle either.
        let straight = bent(
            &[[0.0, 0.0, 0.0], [1.0, 0.5, 0.0], [2.0, 1.0, 0.0]],
            vec![0.0, 1.0],
        );
        assert!(matches!(
            ctx.surface_geom(&extrusion(straight, [0.0, 0.0, 1.0]))
                .unwrap()
                .0,
            Surface::Extrusion { .. }
        ));
    }

    #[test]
    fn rolling_balls_of_planes_and_cylinders_are_cylinders_and_tori() {
        // mitcad_private#198: the ball of radius 2 cm between the floor and
        // the wall along their corner line x = z = 2 is the cylinder about
        // that line; its natural normal (out of the ball) is the file's
        // du x dv, the arc from the floor's contact to the wall's turning
        // about the spine's direction.
        let file = AsmFile::parse(&crate::asm::writer::Writer::new(1, 2).finish()).unwrap();
        let ctx = empty_ctx(&file);
        let blend = |rb: RollingBall| AsmSurface::Spline {
            reversed: false,
            subtype: "rb_blend_spl_sur".into(),
            geom: SplineGeom::RollingBall(Box::new(rb)),
            ranges: [[None; 2]; 2],
        };
        let corner = |reversed: bool| RollingBall {
            spine: AsmCurve::Int {
                reversed,
                subtype: "off_int_cur".into(),
                geom: IntGeom::BSpline(Bs3Curve {
                    degree: 1,
                    rational: false,
                    closure: 0,
                    knots: vec![0.0, 10.0],
                    mults: vec![1, 1],
                    ctrl: vec![[2.0, 0.0, 2.0, 1.0], [2.0, 10.0, 2.0, 1.0]],
                }),
            },
            ..rolling_ball(false)
        };
        let (surface, flip) = ctx.surface_geom(&blend(corner(false))).unwrap();
        let Surface::Cone {
            origin,
            axis,
            ref_dir,
            radius,
            half_angle,
        } = surface
        else {
            panic!("{surface:?}")
        };
        assert_eq!((origin, radius, half_angle), ([20.0, 0.0, 20.0], 20.0, 0.0));
        assert!(brep::dist(axis, [0.0, 1.0, 0.0]) < 1e-12);
        assert!(brep::dist(ref_dir, [0.0, 0.0, -1.0]) < 1e-12);
        assert!(!flip);
        // The spine against its definition: v backwards, the normal
        // against the file's.
        assert!(ctx.surface_geom(&blend(corner(true))).unwrap().1);
        // Supports swapped: the arc turns the other way.
        let mut swapped = corner(false);
        swapped.sides.swap(0, 1);
        assert!(ctx.surface_geom(&blend(swapped)).unwrap().1);
        // An approximation is stored: the cylinder all the same.
        let mut stored = corner(false);
        stored.approx = Some(Box::new(Bs3Surface {
            u_degree: 1,
            v_degree: 1,
            rational: false,
            u_closure: 0,
            v_closure: 0,
            u_knots: vec![0.0, 1.0],
            u_mults: vec![1, 1],
            v_knots: vec![0.0, 10.0],
            v_mults: vec![1, 1],
            nu: 2,
            nv: 2,
            ctrl: vec![
                [2.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 2.0, 1.0],
                [2.0, 10.0, 0.0, 1.0],
                [0.0, 10.0, 2.0, 1.0],
            ],
        }));
        stored.fit = 1e-5;
        assert!(matches!(
            ctx.surface_geom(&blend(stored)).unwrap().0,
            Surface::Cone { .. }
        ));
        // Not at the radius from the wall: the ball rolling.
        let mut off = corner(false);
        off.offsets = [-1.5, -1.5];
        assert!(matches!(
            ctx.surface_geom(&blend(off)).unwrap().0,
            Surface::RollingBall { .. }
        ));

        // The ball between the floor and a boss of radius 5 cm about z,
        // its centre on the circle of radius 7 cm at height 2: the torus of
        // radii 70 and 20 mm.
        let cylinder = geom::BlendSide {
            support: geom::BlendSupport::Surface(AsmSurface::Cone {
                center: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                major: [5.0, 0.0, 0.0],
                ratio: 1.0,
                sin: 0.0,
                cos: 1.0,
            }),
            contact: None,
        };
        let floor = rolling_ball(false).sides[0].clone();
        let foot = |sides: [geom::BlendSide; 2], radius: f64| RollingBall {
            sides,
            spine: AsmCurve::Ellipse {
                center: [0.0, 0.0, 2.0],
                normal: [0.0, 0.0, 1.0],
                major: [radius, 0.0, 0.0],
                ratio: 1.0,
            },
            v_range: [0.0, std::f64::consts::TAU],
            ..rolling_ball(false)
        };
        let (surface, flip) = ctx
            .surface_geom(&blend(foot([floor.clone(), cylinder.clone()], 7.0)))
            .unwrap();
        assert_eq!(
            surface,
            Surface::Torus {
                center: [0.0, 0.0, 20.0],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                major: 70.0,
                minor: 20.0,
            }
        );
        // At (70, 0, 20): the floor's contact below, the boss's inwards;
        // the arc between them turns about +y, the spine's direction.
        assert!(!flip);
        assert!(
            ctx.surface_geom(&blend(foot([cylinder.clone(), floor.clone()], 7.0)))
                .unwrap()
                .1
        );
        // A spine circle off the boss by more than the radius: no torus.
        assert!(matches!(
            ctx.surface_geom(&blend(foot([floor, cylinder], 8.0)))
                .unwrap()
                .0,
            Surface::RollingBall { .. }
        ));
    }

    #[test]
    fn transforms_stored_as_one_literal_are_read() {
        // Some writers store a transform's values as one text literal; a
        // body placed so came in nowhere (a public sample drawing).
        let mut w = crate::asm::writer::Writer::new(1, 2);
        w.record("asmheader")
            .ptr(-1)
            .int(-1)
            .str("231.6.3.65535")
            .end();
        w.record("transform")
            .ptr(-1)
            .int(-1)
            .literal("0 1 0 -1 0 0 0 0 1 -3335.5 80.25 0 2 rotate no_reflect no_shear ")
            .end();
        w.record("transform")
            .ptr(-1)
            .int(-1)
            .literal("1 0 0 0 1")
            .end();
        let file = AsmFile::parse(&w.finish()).unwrap();
        let ctx = Ctx {
            file: &file,
            view: None,
            opt: Options {
                scale: 10.0,
                ..Options::default()
            },
            body: Body::default(),
            issues: Vec::new(),
            vertex_map: IdMap::default(),
            edge_map: IdMap::default(),
            degenerate_edges: 0,
            tidied: LoopTidy::default(),
            surface_map: IdMap::default(),
            coarse_blends: HashMap::new(),
            stored_blends: Vec::new(),
            embedded_faces: Vec::new(),
            overlay: None,
            limit: Limit::NONE,
            stopped: None,
            offsets: Offsets::default(),
        };
        let t = ctx.transform(1).unwrap();
        // x goes to y, y to -x, scaled by 2; the translation in mm.
        assert_eq!(t.m, [[0.0, -2.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 2.0]]);
        assert_eq!(t.t, [-33355.0, 802.5, 0.0]);
        assert!(ctx.transform(2).is_err());
    }

    #[test]
    fn surface_curves_without_approximation_follow_their_parameter_curve() {
        // mitcad#589: a surface curve stored in the summary form is its
        // support along its parameter curve.
        let mut w = crate::asm::writer::Writer::new(1, 2);
        w.record("asmheader")
            .ptr(-1)
            .int(-1)
            .str("231.6.3.65535")
            .end();
        let file = AsmFile::parse(&w.finish()).unwrap();
        let ctx = Ctx {
            file: &file,
            view: None,
            opt: Options {
                scale: 10.0,
                ..Options::default()
            },
            body: Body::default(),
            issues: Vec::new(),
            vertex_map: IdMap::default(),
            edge_map: IdMap::default(),
            degenerate_edges: 0,
            tidied: LoopTidy::default(),
            surface_map: IdMap::default(),
            coarse_blends: HashMap::new(),
            stored_blends: Vec::new(),
            embedded_faces: Vec::new(),
            overlay: None,
            limit: Limit::NONE,
            stopped: None,
            offsets: Offsets::default(),
        };
        // From (1, 2) to (3, 2), degree 1.
        let pcurve = Bs2Curve {
            degree: 1,
            rational: false,
            closure: 0,
            knots: vec![0.0, 1.0],
            mults: vec![1, 1],
            ctrl: vec![[1.0, 2.0, 1.0], [3.0, 2.0, 1.0]],
        };
        let on = |chart| AsmCurve::Int {
            reversed: false,
            subtype: "par_int_cur".into(),
            geom: IntGeom::OnSurface {
                chart,
                pcurve: pcurve.clone(),
                params: vec![0.0, 0.5, 1.0],
            },
        };
        // On a plane: the parameter curve's poles on the plane, exactly.
        let plane = Chart::Plane {
            root: [10.0, 0.0, 0.0],
            u_dir: [1.0, 0.0, 0.0],
            v_dir: [0.0, -1.0, 0.0],
        };
        let (curve, k) = ctx.curve(&on(plane)).unwrap();
        assert_eq!(k, 1.0);
        let Curve::BSpline(b) = &curve else {
            panic!("{curve:?}")
        };
        assert_eq!(b.poles, vec![[110.0, -20.0, 0.0], [130.0, -20.0, 0.0]]);
        // On a spline (z = u v): its points, 16 in each span between the
        // approximation's knots.
        let bilinear = Bs3Surface {
            u_degree: 1,
            v_degree: 1,
            rational: false,
            u_closure: 0,
            v_closure: 0,
            u_knots: vec![0.0, 4.0],
            u_mults: vec![1, 1],
            v_knots: vec![0.0, 4.0],
            v_mults: vec![1, 1],
            nu: 2,
            nv: 2,
            ctrl: vec![
                [0.0, 0.0, 0.0, 1.0],
                [4.0, 0.0, 0.0, 1.0],
                [0.0, 4.0, 0.0, 1.0],
                [4.0, 4.0, 16.0, 1.0],
            ],
        };
        let (curve, _) = ctx.curve(&on(Chart::Spline(Box::new(bilinear)))).unwrap();
        let Curve::Interpolated { params, points } = &curve else {
            panic!("{curve:?}")
        };
        assert_eq!(params.len(), 33);
        for (t, p) in params.iter().zip(points) {
            let (u, v) = (1.0 + 2.0 * t, 2.0);
            let want = [u * 10.0, v * 10.0, u * v * 10.0];
            for (got, want) in p.iter().zip(want) {
                assert!((got - want).abs() < 1e-9, "{t}: {p:?}");
            }
        }
    }

    #[test]
    fn cones_of_a_tiny_half_angle_are_cylinders() {
        assert_eq!(cone_half_angle(-1e-13, 1.0), 0.0);
        assert_eq!(cone_half_angle(1e-12, 1.0), 0.0);
        let draft = cone_half_angle(1e-6, 1.0);
        assert!((draft - 1e-6).abs() < 1e-18);
        assert!((cone_half_angle(0.5, 0.75f64.sqrt()) - std::f64::consts::FRAC_PI_6).abs() < 1e-12);
    }

    #[test]
    fn builds_thread_flanks_as_ruled_surfaces() {
        // A 60 degree flank: the line rises 0.5 along -axis per unit of
        // length and moves 0.866 outwards, from radius 1 cm; pitch 0.5 cm.
        let (c, s) = (30f64.to_radians().cos(), 0.5);
        let h = HelixLine {
            ranges: [
                [Some(0.0), Some(0.2)],
                [Some(0.0), Some(20.0)],
                [Some(0.0), Some(20.0)],
            ],
            center: [0.0; 3],
            major: [1.0, 0.0, 0.0],
            minor: [0.0, 1.0, 0.0],
            pitch: [0.0, 0.0, 0.5],
            taper: 0.0,
            axis: [0.0, 0.0, 1.0],
            line: [c, 0.0, -s],
        };
        let face = [[Some(0.0), Some(0.2)], [Some(1.0), Some(7.0)]];
        let Surface::Ruled {
            from: Curve::Helix(from),
            to: Curve::Helix(to),
        } = helix_line_surface(&h, &face, &Options::default()).unwrap()
        else {
            panic!("expected a ruled surface of helices")
        };
        // The face's range, widened by 2 %; both helices over it, with the
        // same spans (so their B-splines share their knots).
        let [v0, v1] = from.range;
        assert!((v0 - 0.88).abs() < 1e-12 && (v1 - 7.12).abs() < 1e-12);
        assert_eq!((to.range, to.spans), (from.range, from.spans));
        assert_eq!(
            from.spans,
            ((v1 - v0) / std::f64::consts::TAU * 12.0).ceil() as usize
        );
        let (u0, u1) = (-0.004, 0.204);
        for k in 0..=100 {
            let v = v0 + (v1 - v0) * f64::from(k) / 100.0;
            for (helix, u) in [(&from, u0), (&to, u1)] {
                let p = helix.eval(v);
                // Millimetres: radius 10 (1 + c u), height 5 v / 2 pi - 10 s u.
                let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
                assert!((r - 10.0 * (1.0 + c * u)).abs() < 1e-9);
                assert!((p[2] - (5.0 * v / std::f64::consts::TAU - 10.0 * s * u)).abs() < 1e-9);
                assert!((p[0] / r - v.cos()).abs() < 1e-9 && (p[1] / r - v.sin()).abs() < 1e-9);
                // The B-spline the builder gets is on it.
                assert!(brep::dist(helix.bspline(helix.spans).eval(v), p) < 1e-7);
            }
        }
        // The rulings are the flank: 0.208 cm long.
        let v = 0.5 * (v0 + v1);
        assert!((brep::dist(from.eval(v), to.eval(v)) - 2.08).abs() < 1e-9);
    }

    /// A flank whose line has a tangential component (mitcad#3358: the
    /// flanks of a screw's modelled thread, two faces of which were not
    /// read, so the stored screw came in as an open sheet): each helix of
    /// the ruled surface is the point `center + (1 + line[0] u) r(v) +
    /// line[1] u r'(v) + pitch v / 2 pi + line[2] u axis`, with `r'(v) =
    /// -major sin v + minor cos v`. On a tapered helix it is not read.
    #[test]
    fn builds_thread_flanks_with_a_tangential_line_component() {
        let (l0, l1, l2) = (0.6, 0.48, -0.64);
        let mut h = HelixLine {
            ranges: [
                [Some(0.0), Some(0.2)],
                [Some(0.0), Some(20.0)],
                [Some(0.0), Some(20.0)],
            ],
            center: [0.1, -0.2, 0.3],
            major: [0.0, 0.0, 1.0],
            minor: [0.0, 1.0, 0.0],
            pitch: [-0.5, 0.0, 0.0],
            taper: 0.0,
            axis: [-1.0, 0.0, 0.0],
            line: [l0, l1, l2],
        };
        let face = [[Some(0.0), Some(0.2)], [Some(1.0), Some(7.0)]];
        let Surface::Ruled {
            from: Curve::Helix(from),
            to: Curve::Helix(to),
        } = helix_line_surface(&h, &face, &Options::default()).unwrap()
        else {
            panic!("expected a ruled surface of helices")
        };
        assert_eq!((to.range, to.spans), (from.range, from.spans));
        let [v0, v1] = from.range;
        let tau = std::f64::consts::TAU;
        let (u0, u1) = (-0.004, 0.204);
        for k in 0..=100 {
            let v = v0 + (v1 - v0) * f64::from(k) / 100.0;
            let (s, c) = v.sin_cos();
            let r = brep::add(brep::scale(h.major, c), brep::scale(h.minor, s));
            let dr = brep::add(brep::scale(h.major, -s), brep::scale(h.minor, c));
            for (helix, u) in [(&from, u0), (&to, u1)] {
                // Centimetres in the file, millimetres out.
                let want = brep::scale(
                    brep::add(
                        brep::add(
                            brep::add(h.center, brep::scale(r, 1.0 + l0 * u)),
                            brep::scale(dr, l1 * u),
                        ),
                        brep::add(brep::scale(h.pitch, v / tau), brep::scale(h.axis, l2 * u)),
                    ),
                    10.0,
                );
                assert!(brep::dist(helix.eval(v), want) < 1e-9, "{v} {u}");
                assert!(brep::dist(helix.bspline(helix.spans).eval(v), want) < 1e-7);
            }
        }
        // The rulings are the line: (l0, l1, l2) has unit length here, so
        // 0.208 cm long.
        let v = 0.5 * (v0 + v1);
        assert!((brep::dist(from.eval(v), to.eval(v)) - 2.08).abs() < 1e-9);
        // Tapered: where the tangential part grows along is not known.
        h.taper = 0.1;
        let e = helix_line_surface(&h, &face, &Options::default()).unwrap_err();
        assert!(e.0.contains("tapered"), "{e:?}");
    }

    #[test]
    fn builds_thread_roots_as_arc_sweeps() {
        // A root of radius 0.0875 mm on a helix of radius 1.7 mm about y
        // (the layout of a thread root seen in a part file): its arc from
        // 120 to 180 degrees with the phase 180 degrees runs from 0.5 r
        // inwards and 0.866 r down the axis to r inwards.
        let h = HelixCircle {
            ranges: [[Some(0.0), Some(1.0)], [Some(0.0), Some(50.0)]],
            phase: std::f64::consts::PI,
            center: [0.0, 0.04, 0.0],
            major: [0.0, 0.0, -0.17],
            minor: [-0.17, 0.0, 0.0],
            pitch: [0.0, 0.07, 0.0],
            taper: 0.0,
            axis: [0.0, 1.0, 0.0],
            radius: 0.00875,
        };
        let (a0, a1) = (2.0 * std::f64::consts::FRAC_PI_3, std::f64::consts::PI);
        let face = [[Some(a0), Some(a1)], [Some(3.0), Some(40.0)]];
        let Surface::ArcSweep { sections, weights } =
            helix_circle_surface(&h, &face, &Options::default()).unwrap()
        else {
            panic!("expected an arc sweep")
        };
        // One arc (a sixth of a turn, widened by 2 %): three sections.
        let half = 0.5 * 1.04 * (a1 - a0);
        assert_eq!(weights, vec![1.0, half.cos(), 1.0]);
        let helix = |c: &Curve| match c {
            Curve::Helix(h) => h.clone(),
            _ => panic!("expected helical sections"),
        };
        let (first, middle, last) = (
            helix(&sections[0]),
            helix(&sections[1]),
            helix(&sections[2]),
        );
        assert_eq!(
            (middle.range, middle.spans, last.range, last.spans),
            (first.range, first.spans, first.range, first.spans)
        );
        let [v0, v1] = first.range;
        assert!((v0 - 2.26).abs() < 1e-12 && (v1 - 40.74).abs() < 1e-12);
        let tau = std::f64::consts::TAU;
        for k in 0..=200 {
            let v = v0 + (v1 - v0) * f64::from(k) / 200.0;
            // The helix point (mm) and the radial unit at v.
            let x = [-v.sin(), 0.0, -v.cos()];
            let c = [1.7 * x[0], 0.4 + 0.7 * v / tau, 1.7 * x[2]];
            for (p, angle) in [
                (first.eval(v), a0 - 0.02 * (a1 - a0)),
                (last.eval(v), a1 + 0.02 * (a1 - a0)),
            ] {
                let w = angle + h.phase;
                let expected = brep::add(
                    c,
                    brep::add(
                        brep::scale(x, -0.0875 * w.cos()),
                        [0.0, 0.0875 * w.sin(), 0.0],
                    ),
                );
                assert!(brep::dist(p, expected) < 1e-9, "{p:?} {expected:?}");
            }
            // The middle control point on the bisector.
            assert!((brep::dist(middle.eval(v), c) - 0.0875 / half.cos()).abs() < 1e-9);
        }
    }

    #[test]
    fn samples_long_thread_roots_less_densely() {
        let tau = std::f64::consts::TAU;
        let h = HelixCircle {
            ranges: [[Some(0.0), Some(1.0)], [Some(0.0), Some(1000.0 * tau)]],
            phase: 0.0,
            center: [0.0; 3],
            major: [0.0, 0.0, -0.17],
            minor: [-0.17, 0.0, 0.0],
            pitch: [0.0, 0.07, 0.0],
            taper: 0.0,
            axis: [0.0, 1.0, 0.0],
            radius: 0.00875,
        };
        let samples = |turns: f64| {
            let face = [[Some(0.0), Some(1.0)], [Some(0.0), Some(turns * tau)]];
            match helix_circle_surface(&h, &face, &Options::default()) {
                Ok(Surface::ArcSweep { sections, .. }) => match &sections[0] {
                    Curve::Helix(h) => Ok(h.spans),
                    _ => panic!("expected helical sections"),
                },
                Ok(_) => panic!("expected an arc sweep"),
                Err(e) => Err(e),
            }
        };
        // 40 turns (widened by 2 % at each end) at twelve spans a turn; 200
        // at fewer, within the most spans; 300 turns would need fewer than
        // the fewest a turn.
        assert_eq!(
            samples(40.0).unwrap(),
            (40.0 * 1.04 * 12.0_f64).ceil() as usize
        );
        assert_eq!(samples(200.0).unwrap(), MAX_HELIX_SURFACE_SPANS);
        assert!(samples(300.0).is_err());
    }

    /// mitcad#1837: a helical sweep's arc is made of one arc a quarter
    /// turn, counted from the face's range: a range of a billion radians
    /// or without end is refused instead of asking for that many.
    #[test]
    fn helical_sweeps_of_endless_arcs_are_refused() {
        let tau = std::f64::consts::TAU;
        let h = HelixCircle {
            ranges: [[Some(0.0), Some(1.0)], [Some(0.0), Some(tau)]],
            phase: 0.0,
            center: [0.0; 3],
            major: [0.0, 0.0, -0.17],
            minor: [-0.17, 0.0, 0.0],
            pitch: [0.0, 0.07, 0.0],
            taper: 0.0,
            axis: [0.0, 1.0, 0.0],
            radius: 0.00875,
        };
        for u1 in [1e9, f64::INFINITY] {
            let face = [[Some(0.0), Some(u1)], [Some(0.0), Some(tau)]];
            let e = helix_circle_surface(&h, &face, &Options::default()).expect_err("refused");
            assert_eq!(e.0, "a helical sweep whose arc is not valid");
        }
        // A full turn is built.
        let face = [[Some(0.0), Some(tau)], [Some(0.0), Some(tau)]];
        assert!(helix_circle_surface(&h, &face, &Options::default()).is_ok());
    }

    #[test]
    fn cyclic_shell_lists_are_refused() {
        // mitcad#1081: a shell whose next pointer leads back to itself made
        // the conversion add the same shell to its lump without end (a
        // fuzzer's input ran out of time and memory). A list longer than
        // the file has records is refused.
        let mut w = crate::asm::writer::Writer::new(2, 2);
        w.record("asmheader")
            .ptr(-1)
            .int(-1)
            .str("231.6.3.65535")
            .end();
        // 1 body, 2 lump, 3 shell (next: itself; no faces).
        w.record("body")
            .ptr(-1)
            .int(-1)
            .ptr(-1)
            .ptr(2)
            .ptr(-1)
            .ptr(-1)
            .end();
        w.record("lump").head().ptr(-1).ptr(3).ptr(1).end();
        w.record("shell")
            .head()
            .ptr(3)
            .ptr(-1)
            .ptr(-1)
            .ptr(-1)
            .ptr(2)
            .end();
        let file = AsmFile::parse(&w.finish()).unwrap();
        let bodies = convert_file(&file, &Options::default());
        assert_eq!(bodies.len(), 1);
        let body = &bodies[0];
        assert!(
            body.issues
                .iter()
                .any(|i| i.contains("shell list does not end")),
            "{:?}",
            body.issues
        );
        let shells: usize = body.body.lumps.iter().map(|l| l.shells.len()).sum();
        assert!(shells <= file.records.len(), "{shells} shells");
    }

    /// A body of one face on `surface` whose only loop runs along an arc
    /// of the unit circle and straight back (a ball touching a groove
    /// along the arc keeps it so).
    fn face_with_a_slit(surface: impl Fn(&mut crate::asm::writer::Writer)) -> ConvertedBody {
        // 0 asmheader, 1 body, 2 lump, 3 shell, 4 face, 5 loop, coedges 6
        // and 7, 8 edge, vertices 9 and 10, points 11 and 12, 13 circle,
        // 14 surface.
        let mut w = crate::asm::writer::Writer::new(2, 2);
        w.record("asmheader")
            .ptr(-1)
            .int(-1)
            .str("231.6.3.65535")
            .end();
        w.record("body").head().ptr(2).ptr(-1).ptr(-1).end();
        w.record("lump").head().ptr(-1).ptr(3).ptr(1).end();
        w.record("shell")
            .head()
            .ptr(-1)
            .ptr(-1)
            .ptr(4)
            .ptr(-1)
            .ptr(2)
            .end();
        w.record("face")
            .head()
            .ptr(-1)
            .ptr(5)
            .ptr(3)
            .ptr(-1)
            .ptr(14)
            .bool(false)
            .bool(false)
            .end();
        w.record("loop").head().ptr(-1).ptr(6).ptr(4).end();
        for (other, reversed) in [(7, false), (6, true)] {
            w.record("coedge")
                .head()
                .ptr(other)
                .ptr(other)
                .ptr(other)
                .ptr(8)
                .bool(reversed)
                .ptr(5)
                .int(0)
                .ptr(-1)
                .end();
        }
        w.record("edge")
            .head()
            .ptr(9)
            .dbl(0.0)
            .ptr(10)
            .dbl(1.0)
            .ptr(6)
            .ptr(13)
            .bool(false)
            .str("tangent")
            .end();
        w.record("vertex").head().ptr(8).int(0).ptr(11).end();
        w.record("vertex").head().ptr(8).int(1).ptr(12).end();
        w.record("point").head().pos([1.0, 0.0, 0.0]).end();
        w.record("point")
            .head()
            .pos([1f64.cos(), 1f64.sin(), 0.0])
            .end();
        w.record("ellipse-curve")
            .head()
            .pos([0.0; 3])
            .vec([0.0, 0.0, 1.0])
            .vec([1.0, 0.0, 0.0])
            .dbl(1.0);
        w.bool(false).bool(false).end();
        surface(&mut w);
        let file = AsmFile::parse(&w.finish()).unwrap();
        convert_file(&file, &Options::default()).remove(0)
    }

    /// mitcad#6209: the balls of a bearing, each touching its grooves along
    /// arcs, were left out as faces whose loops could not be read.
    #[test]
    fn a_ball_with_a_slit_as_its_only_loop_is_whole() {
        let b = face_with_a_slit(|w| {
            w.record("sphere-surface")
                .head()
                .pos([0.0; 3])
                .dbl(1.0)
                .vec([1.0, 0.0, 0.0])
                .vec([0.0, 0.0, 1.0]);
            w.bool(false)
                .bool(false)
                .bool(false)
                .bool(false)
                .bool(false)
                .end();
        });
        assert!(b.issues.is_empty(), "{:?}", b.issues);
        assert_eq!((b.tidied.spurs, b.skipped_faces), (1, 0));
        assert_eq!(b.body.faces.len(), 1);
        let face = &b.body.faces[0];
        assert!(face.loops.is_empty() && face.point_loops.is_empty());
        assert_eq!(b.body.surfaces[face.surface].kind(), "sphere");
        // On a cylinder the same loop bounds nothing either, but the whole
        // surface has no end: the face stays out, said in the report.
        let b = face_with_a_slit(|w| {
            w.record("cone-surface")
                .head()
                .pos([0.0; 3])
                .vec([0.0, 0.0, 1.0])
                .vec([1.0, 0.0, 0.0])
                .dbl(1.0);
            w.bool(false).bool(false).dbl(0.0).dbl(1.0).dbl(1.0);
            w.bool(false)
                .bool(false)
                .bool(false)
                .bool(false)
                .bool(false)
                .end();
        });
        assert!(b.body.faces.is_empty());
        assert_eq!(b.skipped_faces, 1);
        assert_eq!(b.issues.len(), 1, "{:?}", b.issues);
    }
}
