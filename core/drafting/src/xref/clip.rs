// SPDX-License-Identifier: MIT
//! Clipping of block references and external references (mitcad#5215):
//! a reference's own clip boundary ([`XClip`]), kept with the reference
//! ([`crate::entity::Common::xclip`]) in its block's coordinates, so that
//! it moves, turns and scales with the reference and goes with its
//! copies. A boundary is a rectangle (two corners) or a polygon; inverted
//! it keeps what lies outside. Off shows the reference whole, the boundary
//! kept.
//!
//! What a clipped reference shows ([`Region`]): the renderer draws its
//! block as any reference's, then cuts what it drew at the boundary placed
//! in the space (curves and fills cut, dots kept or left out, texts in a
//! font painted with the boundary as their clip); a nested clipped
//! reference is cut by its own boundary first. The snaps keep the points of
//! a block's entities the boundary shows. A click, a window and a crossing
//! find a clipped reference by what it shows of its block's box, and its
//! extent (the spatial index, Zoom Extents) is that part's (mitcad#5314,
//! [`ClipArea`]). A clip costs per reference drawn, per tile and per
//! pick: nothing walks every entity.
//!
//! The drawing's clip frame (`$XCLIPFRAME`, [`ClipFrame`]): not shown,
//! shown and plotted, or shown and not plotted (a new drawing's); the
//! frame is drawn on the reference's layer in its pen.
//!
//! Files (DXF, and DWG through its DXF form): the reference's extension
//! dictionary with its filter dictionary (`ACAD_FILTER`) and the spatial
//! filter object (`SPATIAL`, [`crate::dxf`]'s reader and writer); the
//! inverted flag is the spatial filter's own extension dictionary's
//! round-trip record ([`INVERTED_RECORD`]).

use mitcad_geom2d::geometry::P2;
use serde::{Deserialize, Serialize};

use crate::entity::{Entity, EntityKind, Insert, Polyline, Vertex, is_default, is_true, yes};
use crate::handle::Handle;
use crate::header::{Header, HeaderVar};
use crate::raw::RawGroup;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::transform::Placement;

/// The name of the extension dictionary entry of a reference's filters.
pub const FILTER_DICTIONARY: &str = "ACAD_FILTER";
/// The name of the filter dictionary's spatial filter.
pub const SPATIAL: &str = "SPATIAL";
/// The name of the record in a spatial filter's extension dictionary that
/// marks an inverted clip.
pub const INVERTED_RECORD: &str = "ACAD_INVERTEDCLIP_ROUNDTRIP";

/// A reference's clip boundary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct XClip {
    /// In the block's coordinates: two corners of a rectangle, or a
    /// polygon's points (three or more, closed by the first).
    pub boundary: Vec<P2>,
    /// Keeps what lies outside the boundary.
    #[serde(default, skip_serializing_if = "is_default")]
    pub inverted: bool,
    /// Clipping on (DXF 71 of the spatial filter); off shows the reference
    /// whole.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub on: bool,
    /// The front clip plane's distance a file gave (DXF 72 and 40): kept,
    /// not applied (3D).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<f64>,
    /// The back clip plane's distance (DXF 73 and 41): kept, not applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<f64>,
}

impl XClip {
    /// A boundary in the block's coordinates, on.
    pub fn new(boundary: Vec<P2>, inverted: bool) -> XClip {
        XClip {
            boundary,
            inverted,
            on: true,
            front: None,
            back: None,
        }
    }

    /// Whether the boundary is a rectangle's two corners.
    pub fn is_rectangle(&self) -> bool {
        self.boundary.len() == 2
    }

    /// The boundary as a polygon in the block's coordinates: a rectangle's
    /// four corners.
    pub fn polygon(&self) -> Vec<P2> {
        match self.boundary.as_slice() {
            [a, b] => {
                let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
                let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
                vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
            }
            points => points.to_vec(),
        }
    }

    /// Whether it cuts what the reference shows: on, with a boundary.
    pub fn cuts(&self) -> bool {
        self.on && self.polygon().len() >= 3
    }

    /// The rectangle round the boundary, in the block's coordinates.
    pub fn bounds(&self) -> Option<Rect> {
        Rect::of_points(self.boundary.iter().copied()).filter(Rect::is_finite)
    }
}

// --- Geometry -------------------------------------------------------------------

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Twice a ring's signed area: positive counter-clockwise.
fn signed_area2(ring: &[P2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| cross(ring[i], ring[(i + 1) % n]))
        .sum::<f64>()
}

/// Whether a point is inside a ring (even-odd).
pub(crate) fn inside(ring: &[P2], p: P2) -> bool {
    let n = ring.len();
    let mut odd = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                odd = !odd;
            }
        }
        j = i;
    }
    odd
}

/// Where segment `a`–`b` crosses segment `c`–`d`: its parameter along
/// `a`–`b`, strictly inside both (parallel ones never).
fn crossing(a: P2, b: P2, c: P2, d: P2) -> Option<f64> {
    let r = sub(b, a);
    let s = sub(d, c);
    let den = cross(r, s);
    if den.abs() <= f64::EPSILON * (r[0].abs() + r[1].abs()) * (s[0].abs() + s[1].abs()) {
        return None;
    }
    let q = sub(c, a);
    let t = cross(q, s) / den;
    let u = cross(q, r) / den;
    (t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u)).then_some(t)
}

/// Whether a ring is convex (its turns all one way).
fn convex(ring: &[P2]) -> bool {
    let n = ring.len();
    let mut sign = 0.0_f64;
    for i in 0..n {
        let turn = cross(
            sub(ring[(i + 1) % n], ring[i]),
            sub(ring[(i + 2) % n], ring[(i + 1) % n]),
        );
        if turn.abs() <= 1e-300 {
            continue;
        }
        if sign == 0.0 {
            sign = turn.signum();
        } else if turn.signum() != sign {
            return false;
        }
    }
    true
}

/// Whether a closed polygon's sides cross each other (sides next to each
/// other meet at their shared point only).
pub fn crosses_itself(ring: &[P2]) -> bool {
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let (c, d) = (ring[j], ring[(j + 1) % n]);
            if crossing(a, b, c, d).is_some() || crossing(c, d, a, b).is_some() {
                return true;
            }
        }
    }
    false
}

/// A counter-clockwise simple ring cut into convex pieces (triangles by
/// ear clipping; the ring itself when it is convex).
fn convex_pieces(ring: &[P2]) -> Vec<Vec<P2>> {
    if convex(ring) {
        return vec![ring.to_vec()];
    }
    let mut idx: Vec<usize> = (0..ring.len()).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 10_000 {
        guard += 1;
        let n = idx.len();
        let mut cut = None;
        for k in 0..n {
            let (ia, ib, ic) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, c) = (ring[ia], ring[ib], ring[ic]);
            if cross(sub(b, a), sub(c, b)) <= 0.0 {
                continue;
            }
            let tri = [a, b, c];
            let blocked = idx
                .iter()
                .filter(|i| ![ia, ib, ic].contains(*i))
                .any(|i| inside(&tri, ring[*i]));
            if !blocked {
                cut = Some(k);
                break;
            }
        }
        let Some(k) = cut else {
            // Not simple after all: the rest as it is.
            break;
        };
        let n = idx.len();
        out.push(vec![
            ring[idx[(k + n - 1) % n]],
            ring[idx[k]],
            ring[idx[(k + 1) % n]],
        ]);
        idx.remove(k);
    }
    out.push(idx.iter().map(|i| ring[*i]).collect());
    out
}

/// A ring cut to a convex counter-clockwise piece (Sutherland and
/// Hodgman).
fn cut_to_convex(subject: &[P2], piece: &[P2]) -> Vec<P2> {
    let mut out: Vec<P2> = subject.to_vec();
    let n = piece.len();
    for i in 0..n {
        if out.is_empty() {
            break;
        }
        let (a, b) = (piece[i], piece[(i + 1) % n]);
        let keep = |p: P2| cross(sub(b, a), sub(p, a)) >= 0.0;
        let input = std::mem::take(&mut out);
        let m = input.len();
        for k in 0..m {
            let (p, q) = (input[k], input[(k + 1) % m]);
            let (kp, kq) = (keep(p), keep(q));
            if kp {
                out.push(p);
            }
            if kp != kq {
                let r = sub(q, p);
                let den = cross(sub(b, a), r);
                if den.abs() > 1e-300 {
                    // cross(b - a, p + t r - a) = 0.
                    let t = cross(sub(b, a), sub(a, p)) / den;
                    out.push(lerp(p, q, t));
                }
            }
        }
    }
    out
}

/// A clip boundary placed in a space: what a clipped reference shows of
/// what its block draws there.
#[derive(Clone, Debug)]
pub(crate) struct Region {
    /// The boundary, counter-clockwise.
    pub ring: Vec<P2>,
    pub inverted: bool,
    pieces: Vec<Vec<P2>>,
    bounds: Rect,
}

impl Region {
    /// A reference's clip placed by `map` (the block's coordinates to the
    /// space's); None when it cuts nothing.
    pub(crate) fn of(clip: &XClip, map: impl Fn(P2) -> P2) -> Option<Region> {
        if !clip.cuts() {
            return None;
        }
        let mut ring: Vec<P2> = clip.polygon().into_iter().map(map).collect();
        if !ring.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
            return None;
        }
        let area = signed_area2(&ring);
        if area.abs() <= 1e-300 {
            return None;
        }
        if area < 0.0 {
            ring.reverse();
        }
        let bounds = Rect::of_points(ring.iter().copied())?;
        let pieces = convex_pieces(&ring);
        Some(Region {
            ring,
            inverted: clip.inverted,
            pieces,
            bounds,
        })
    }

    /// Whether a point of the space shows.
    pub(crate) fn shows(&self, p: P2) -> bool {
        let within = self.bounds.contains(p) && inside(&self.ring, p);
        within != self.inverted
    }

    /// The pieces of a polyline that show.
    pub(crate) fn cut_polyline(&self, points: &[P2]) -> Vec<Vec<P2>> {
        if points.len() < 2 {
            return if points.first().is_some_and(|p| self.shows(*p)) {
                vec![points.to_vec()]
            } else {
                Vec::new()
            };
        }
        match Rect::of_points(points.iter().copied()) {
            Some(r) if !r.intersects(&self.bounds) => {
                return if self.inverted {
                    vec![points.to_vec()]
                } else {
                    Vec::new()
                };
            }
            None => return Vec::new(),
            _ => {}
        }
        let n = self.ring.len();
        let mut out: Vec<Vec<P2>> = Vec::new();
        let mut run: Vec<P2> = Vec::new();
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let mut ts: Vec<f64> = vec![0.0, 1.0];
            let seg = Rect::new(a, b);
            if seg.intersects(&self.bounds) {
                for i in 0..n {
                    if let Some(t) = crossing(a, b, self.ring[i], self.ring[(i + 1) % n]) {
                        ts.push(t);
                    }
                }
            }
            ts.sort_by(f64::total_cmp);
            ts.dedup();
            for k in 0..ts.len() - 1 {
                let (p, q) = (lerp(a, b, ts[k]), lerp(a, b, ts[k + 1]));
                if self.shows(lerp(p, q, 0.5)) {
                    if run.is_empty() {
                        run.push(p);
                    }
                    run.push(q);
                } else if !run.is_empty() {
                    if run.len() >= 2 {
                        out.push(std::mem::take(&mut run));
                    }
                    run.clear();
                }
            }
        }
        if run.len() >= 2 {
            out.push(run);
        }
        out
    }

    /// The rings of an even-odd area cut to what shows, as rings of an
    /// even-odd area.
    pub(crate) fn cut_rings(&self, rings: &[Vec<P2>]) -> Vec<Vec<P2>> {
        let all = Rect::of_points(rings.iter().flatten().copied());
        if all.is_none_or(|r| !r.intersects(&self.bounds)) {
            return if self.inverted {
                rings.to_vec()
            } else {
                Vec::new()
            };
        }
        let mut inner: Vec<Vec<P2>> = Vec::new();
        for piece in &self.pieces {
            for ring in rings {
                let cut = cut_to_convex(ring, piece);
                if cut.len() >= 3 && signed_area2(&cut).abs() > 1e-300 {
                    inner.push(cut);
                }
            }
        }
        if self.inverted {
            // What is outside: the area and its part inside, even-odd.
            let mut out = rings.to_vec();
            out.extend(inner);
            out
        } else {
            inner
        }
    }

    /// How a box (four corners) stands to the boundary: shown whole
    /// (`Some(true)`), not at all (`Some(false)`), or cut (None).
    pub(crate) fn covers_box(&self, corners: &[P2; 4]) -> Option<bool> {
        let n = self.ring.len();
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            for k in 0..n {
                let (c, d) = (self.ring[k], self.ring[(k + 1) % n]);
                if crossing(a, b, c, d).is_some() || crossing(c, d, a, b).is_some() {
                    return None;
                }
            }
        }
        if self.ring.iter().any(|p| inside(corners, *p)) {
            return None;
        }
        Some(self.shows(corners[0]))
    }

    /// The boundary's points flat (`x0, y0, …`), closed.
    pub(crate) fn flat_ring(&self) -> Vec<f64> {
        let mut out: Vec<f64> = self.ring.iter().flat_map(|p| [p[0], p[1]]).collect();
        if let Some(first) = self.ring.first() {
            out.extend([first[0], first[1]]);
        }
        out
    }
}

// --- The drawing's clip frame ----------------------------------------------------

/// The drawing's clip frame setting (`$XCLIPFRAME`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipFrame {
    /// 0: not shown, not plotted.
    Hidden,
    /// 1: shown and plotted.
    Plotted,
    /// 2: shown, not plotted (a new drawing's).
    #[default]
    Shown,
}

impl ClipFrame {
    /// The header variable's value.
    pub fn code(self) -> i64 {
        match self {
            ClipFrame::Hidden => 0,
            ClipFrame::Plotted => 1,
            ClipFrame::Shown => 2,
        }
    }

    pub fn from_code(code: i64) -> Option<ClipFrame> {
        Some(match code {
            0 => ClipFrame::Hidden,
            1 => ClipFrame::Plotted,
            2 => ClipFrame::Shown,
            _ => return None,
        })
    }

    /// Whether a frame is drawn: on the screen, or in a plot.
    pub fn drawn(self, plot: bool) -> bool {
        match self {
            ClipFrame::Hidden => false,
            ClipFrame::Plotted => true,
            ClipFrame::Shown => !plot,
        }
    }
}

/// The header variable of the clip frame.
pub const CLIP_FRAME_VAR: &str = "$XCLIPFRAME";

/// The drawing's clip frame: the header's `$XCLIPFRAME` (a file's own
/// value), else a new drawing's, shown and not plotted.
pub fn clip_frame(header: &Header) -> ClipFrame {
    header
        .other(CLIP_FRAME_VAR)
        .and_then(|v| {
            v.groups
                .iter()
                .find(|g| g.0 == 280 || g.0 == 290 || g.0 == 70)
        })
        .and_then(|g| g.1.trim().parse::<i64>().ok())
        .and_then(ClipFrame::from_code)
        .unwrap_or_default()
}

/// Sets the drawing's clip frame: its `$XCLIPFRAME` changed where the
/// header keeps one (in its group code), else added.
pub fn set_clip_frame(header: &mut Header, frame: ClipFrame) {
    let value = frame.code().to_string();
    match header
        .others
        .iter_mut()
        .find(|v| v.name.eq_ignore_ascii_case(CLIP_FRAME_VAR))
    {
        Some(var) => match var.groups.first_mut() {
            Some(g) => g.1 = value,
            None => var.groups.push(RawGroup::new(280, value)),
        },
        None => header.others.push(HeaderVar {
            name: CLIP_FRAME_VAR.to_string(),
            groups: vec![RawGroup::new(280, value)],
        }),
    }
}

// --- Clips set -------------------------------------------------------------------

/// A new clip boundary as given in the space's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Boundary {
    /// Two corners of a rectangle.
    Rectangle(P2, P2),
    /// A polygon's points (closed by the first).
    Polygon(Vec<P2>),
}

impl Boundary {
    /// The boundary checked: a rectangle of some size, a polygon of three
    /// points or more whose sides do not cross; refused in words.
    pub fn checked(&self) -> Result<Vec<P2>, String> {
        let ring = match self {
            Boundary::Rectangle(a, b) => {
                vec![*a, [b[0], a[1]], *b, [a[0], b[1]]]
            }
            Boundary::Polygon(points) => {
                let mut ring: Vec<P2> = Vec::with_capacity(points.len());
                for p in points {
                    if ring.last() != Some(p) {
                        ring.push(*p);
                    }
                }
                if ring.len() > 1 && ring.first() == ring.last() {
                    ring.pop();
                }
                ring
            }
        };
        if !ring.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
            return Err("The clip boundary's points are not numbers.".to_string());
        }
        if ring.len() < 3 {
            return Err("A clip boundary needs three points at least.".to_string());
        }
        let size = Rect::of_points(ring.iter().copied()).map_or(0.0, |r| r.size());
        if size <= 0.0 {
            return Err("The clip boundary encloses nothing.".to_string());
        }
        // Before the area: a bow whose halves cancel out encloses
        // something, its sides cross.
        if crosses_itself(&ring) {
            return Err("The clip boundary's sides cross each other.".to_string());
        }
        if signed_area2(&ring).abs() <= 1e-12 * size * size {
            return Err("The clip boundary encloses nothing.".to_string());
        }
        Ok(ring)
    }
}

/// The map of a reference's block coordinates into its space (its first
/// copy's).
fn placement(d: &Drafting, insert: &Insert) -> Result<Placement, String> {
    let def = d
        .tables
        .blocks
        .get(insert.block)
        .ok_or_else(|| "The reference names a block the drawing does not have.".to_string())?;
    Ok(Placement::of_insert(insert, def.base, 0, 0))
}

/// A block reference of a space, refused in words for anything else.
fn reference<'a>(d: &'a Drafting, space: &SpaceId, handle: Handle) -> Result<&'a Entity, String> {
    let e: &Entity = d
        .space(space)
        .and_then(|s| s.get(handle))
        .map(|e| &**e)
        .ok_or_else(|| "The reference is not in this space.".to_string())?;
    if !matches!(e.kind, EntityKind::Insert(_)) {
        return Err("Select a block reference or an external reference.".to_string());
    }
    Ok(e)
}

/// The clip boundary of a reference placed in its space, as a polygon;
/// None without one.
pub fn space_boundary(d: &Drafting, e: &Entity) -> Option<Vec<P2>> {
    let (EntityKind::Insert(insert), Some(clip)) = (&e.kind, e.common.xclip.as_deref()) else {
        return None;
    };
    let m = placement(d, insert).ok()?;
    Some(clip.polygon().into_iter().map(|p| m.apply(p)).collect())
}

/// Puts a changed reference back with its extent worked out again.
fn put(d: &mut Drafting, space: &SpaceId, mut e: Entity) -> Result<(), String> {
    d.place(&mut e);
    let store = d
        .space_mut(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    store.replace(e);
    Ok(())
}

/// Clips a reference by a new boundary given in the space's coordinates
/// (`inverted`: keeping what is outside); an old boundary is replaced.
pub fn set_clip(
    d: &mut Drafting,
    space: &SpaceId,
    handle: Handle,
    boundary: &Boundary,
    inverted: bool,
) -> Result<(), String> {
    let ring = boundary.checked()?;
    let mut e = reference(d, space, handle)?.clone();
    let EntityKind::Insert(insert) = &e.kind else {
        return Err("Select a block reference or an external reference.".to_string());
    };
    let back = placement(d, insert)?
        .inverse()
        .ok_or_else(|| "A reference scaled to nothing cannot be clipped.".to_string())?;
    let local: Vec<P2> = ring.iter().map(|p| back.apply(*p)).collect();
    // A rectangle that stays one in the block's coordinates is kept as its
    // two corners.
    let points = match boundary {
        Boundary::Rectangle(..) => rectangle_corners(&local).unwrap_or(local),
        Boundary::Polygon(_) => local,
    };
    e.common.xclip = Some(Box::new(XClip::new(points, inverted)));
    put(d, space, e)
}

/// A four-point ring's two corners when its sides run along the axes.
fn rectangle_corners(ring: &[P2]) -> Option<Vec<P2>> {
    let r = Rect::of_points(ring.iter().copied())?;
    let tol = 1e-9 * r.size().max(1.0);
    let on_corner = |p: &P2| {
        ((p[0] - r.min[0]).abs() <= tol || (p[0] - r.max[0]).abs() <= tol)
            && ((p[1] - r.min[1]).abs() <= tol || (p[1] - r.max[1]).abs() <= tol)
    };
    (ring.len() == 4 && ring.iter().all(on_corner)).then(|| vec![r.min, r.max])
}

/// Turns a reference's clipping on or off, its boundary kept; refused in
/// words when it has none.
pub fn set_clip_on(
    d: &mut Drafting,
    space: &SpaceId,
    handle: Handle,
    on: bool,
) -> Result<(), String> {
    let mut e = reference(d, space, handle)?.clone();
    let Some(clip) = e.common.xclip.as_deref_mut() else {
        return Err("The reference has no clip boundary.".to_string());
    };
    clip.on = on;
    put(d, space, e)
}

/// Inverts a reference's clip (keeping what lies outside its boundary) or
/// not, its boundary kept; refused in words when it has none.
pub fn set_clip_inverted(
    d: &mut Drafting,
    space: &SpaceId,
    handle: Handle,
    inverted: bool,
) -> Result<(), String> {
    let mut e = reference(d, space, handle)?.clone();
    let Some(clip) = e.common.xclip.as_deref_mut() else {
        return Err("The reference has no clip boundary.".to_string());
    };
    clip.inverted = inverted;
    put(d, space, e)
}

/// Takes a reference's clip boundary out; whether it had one.
pub fn delete_clip(d: &mut Drafting, space: &SpaceId, handle: Handle) -> Result<bool, String> {
    let mut e = reference(d, space, handle)?.clone();
    if e.common.xclip.take().is_none() {
        return Ok(false);
    }
    put(d, space, e)?;
    Ok(true)
}

/// Generate Polyline: a closed polyline along a reference's clip boundary,
/// on the current layer of the space; refused in words when it has none.
pub fn boundary_polyline(
    d: &mut Drafting,
    space: &SpaceId,
    handle: Handle,
) -> Result<Handle, String> {
    let e = reference(d, space, handle)?.clone();
    let ring =
        space_boundary(d, &e).ok_or_else(|| "The reference has no clip boundary.".to_string())?;
    let kind = EntityKind::Polyline(Polyline {
        vertices: ring.into_iter().map(Vertex::at).collect(),
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    });
    let common = d.new_common();
    d.add(space, common, kind)
        .ok_or_else(|| "The drawing has no such space.".to_string())
}

/// The points of a closed polyline as a clip boundary (Select Polyline):
/// its arcs as short lines; refused in words for an open one or another
/// entity.
pub fn polyline_boundary(e: &Entity) -> Result<Vec<P2>, String> {
    let EntityKind::Polyline(p) = &e.kind else {
        return Err("Select a closed polyline.".to_string());
    };
    if !p.closed || p.vertices.len() < 3 {
        return Err("Select a closed polyline.".to_string());
    }
    let n = p.vertices.len();
    let mut out = Vec::new();
    for i in 0..n {
        let v = &p.vertices[i];
        let next = p.vertices[(i + 1) % n].at;
        out.push(v.at);
        if v.bulge.abs() > 1e-12 && v.bulge.is_finite() {
            out.extend(arc_points(v.at, next, v.bulge));
        }
    }
    Ok(out)
}

/// The points between the ends of a polyline's arc segment of `bulge`.
fn arc_points(a: P2, b: P2, bulge: f64) -> Vec<P2> {
    let chord = sub(b, a);
    let m = lerp(a, b, 0.5);
    let k = (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = [m[0] - chord[1] * k, m[1] + chord[0] * k];
    let sweep = 4.0 * bulge.atan();
    let start = (a[1] - center[1]).atan2(a[0] - center[0]);
    let radius = (a[0] - center[0]).hypot(a[1] - center[1]);
    let steps = ((sweep.abs() / (std::f64::consts::PI / 16.0)).ceil() as usize).clamp(2, 64);
    (1..steps)
        .map(|i| {
            let angle = start + sweep * i as f64 / steps as f64;
            [
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]
        })
        .collect()
}

pub(crate) mod dxf;

// What a clipped reference shows, for picks and selection (mitcad#5314).
mod area;
pub use area::ClipArea;

#[cfg(test)]
mod tests;
