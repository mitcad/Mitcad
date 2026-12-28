// SPDX-License-Identifier: MIT
//! Face references of the feature tree and the stored faces they name
//! (mitcad#2930).
//!
//! A feature that works on faces (a shell's removed faces, a draft's
//! faces) keeps a record per face. The record ends with a 16-byte marker
//! (`7d c3 94 25 ad 49 b2 54`, twice) and two zero bytes, then its entries:
//! the face itself first, then its neighbours. An entry is a class tag
//! (`0x80..`), `00 00`, a second class tag (the same in every entry of a
//! record), a u16, the u32 id of the feature that made the face, the u32
//! stamp of that feature, and the face's place among the faces the feature
//! made: one u32 or more (an end face of an extrusion is `k, 0`), up to the
//! next entry. A part of 2006, whose tree is in its model stream, keeps two
//! zero words between the stamp and the place (mitcad#5923).
//!
//! The stored bodies' faces carry the same names: each face's id attribute
//! is `kind, feature id, stamp, 0`, then the place *(the private corpus: a
//! draft's four faces, a shell's removed face and a hole wizard part's
//! faces; NIST's CTC 2: a draft's eight faces and its shell's removed face,
//! each matched by exactly one stored face)*. A face a later feature made
//! from another (a shell's inner wall from the outer one) keeps the other's
//! name after its own `kind, feature id, stamp, 0`; a face a later feature
//! only trimmed keeps its name. A face can carry several id attributes: a
//! later feature's name for it beside the earlier ones *(NIST's CTC 2: the
//! shell's removed face keeps its extrusion's name after a later cut's)*.
//!
//! A record names a face made from another the same way: the entry's place
//! starts with a second entry header (a class tag, `00 00`, the record's
//! second tag and a u16), then the other face's feature id, stamp and
//! place, matching the stored `kind, id, stamp, 0, kind, id, stamp, 0,
//! place` *(NIST's CTC 2 and FTC 7: drafts of faces a cut through all and
//! a mirror made from earlier faces)*.
//!
//! Lengths are in metres.

use mitcad_asm::brep::{Body, Surface};

use super::archive;

pub type V = [f64; 3];

/// A stored face (metres).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredFace {
    /// Its id attributes (none when the file keeps none).
    pub ids: Vec<Vec<i64>>,
    /// Its plane: a point and the outward normal, when it is planar.
    pub plane: Option<(V, V)>,
    /// Its cone or cylinder, when it lies on one.
    pub cone: Option<Cone>,
    /// Its loops as points along their edges, in order.
    pub loops: Vec<Vec<V>>,
}

/// A stored face's cone (metres): the radius at `origin`, growing along
/// `axis` when `half_angle` is positive (a cylinder at 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cone {
    pub origin: V,
    pub axis: V,
    pub radius: f64,
    pub half_angle: f64,
    /// Whether the material lies towards the axis (a boss; a hole's lies
    /// away from it).
    pub material_inside: bool,
}

impl Cone {
    /// Its radius at the plane through `point` square to its axis.
    pub fn radius_at(&self, point: V) -> f64 {
        let h = dot(sub(point, self.origin), self.axis);
        self.radius + h * self.half_angle.tan()
    }

    /// The outward normal of its face at a point on it: away from the
    /// material (mitcad#6547). None on the axis.
    pub fn outward(&self, point: V) -> Option<V> {
        let d = sub(point, self.origin);
        let h = dot(d, self.axis);
        let radial = unit(sub(d, self.axis.map(|x| x * h)))?;
        let (s, c) = self.half_angle.sin_cos();
        let sign = if self.material_inside { 1.0 } else { -1.0 };
        Some(std::array::from_fn(|i| {
            sign * (radial[i] * c - self.axis[i] * s)
        }))
    }
}

/// A face as a record of the tree names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceKey {
    pub feature: u32,
    pub stamp: u32,
    /// The faces it was made from, each made from the next: their features'
    /// ids and stamps (empty for a face named by its own feature only).
    pub from: Vec<(u32, u32)>,
    /// The face's place among the feature's faces: the u32 values up to the
    /// next entry, or (`delimited` false) the values that follow when the
    /// entry is the record's last.
    pub tail: Vec<i64>,
    pub delimited: bool,
}

impl FaceKey {
    /// Whether a stored face's id names this face.
    pub fn names(&self, id: &[i64]) -> bool {
        let levels = std::iter::once((self.feature, self.stamp)).chain(self.from.iter().copied());
        let mut at = 0;
        for (feature, stamp) in levels {
            if id.len() < at + 5
                || id[at + 1] != i64::from(feature)
                || id[at + 2] != i64::from(stamp)
                || id[at + 3] != 0
            {
                return false;
            }
            at += 4;
        }
        let tail = &id[at..];
        if self.delimited {
            tail == self.tail.as_slice()
        } else {
            tail.len() <= self.tail.len() && tail == &self.tail[..tail.len()]
        }
    }
}

/// The record marker.
pub(crate) const MARKER: [u8; 16] = [
    0x7d, 0xc3, 0x94, 0x25, 0xad, 0x49, 0xb2, 0x54, 0x7d, 0xc3, 0x94, 0x25, 0xad, 0x49, 0xb2, 0x54,
];

/// Whether an entry starts at `at` (with the record's second tag `id_tag`
/// when it is known).
fn entry_at(d: &[u8], at: usize, id_tag: Option<[u8; 2]>) -> bool {
    let Some(h) = d.get(at..at + 6) else {
        return false;
    };
    h[1] & 0x80 != 0
        && h[2] == 0
        && h[3] == 0
        && h[5] & 0x80 != 0
        && id_tag.is_none_or(|t| h[4..6] == t)
}

/// The most values an entry's place is read with (nested names included).
const MAX_TAIL: usize = 24;

/// Whether two place values are a nested entry header: a class tag and
/// `00 00`, then the record's second tag and a u16.
fn nested_header(a: i64, b: i64, id_tag: [u8; 2]) -> bool {
    let (Ok(a), Ok(b)) = (u32::try_from(a), u32::try_from(b)) else {
        return false;
    };
    a & 0xffff_0000 == 0 && a & 0x8000 != 0 && b & 0xffff == u32::from(u16::from_le_bytes(id_tag))
}

/// A class declaration's start (`ff ff 01 00`, then a u16 length and
/// the name).
const DECLARE: [u8; 4] = [0xff, 0xff, 0x01, 0x00];

/// The first entry of a record that declares its classes rather than
/// naming them by tags (the file's first face record): the entry class
/// declared, `00 00`, the second class declared and its object written in
/// full (its configuration's name among its bytes), then the face's
/// feature id, stamp and place, up to the record's next entry, which has
/// the tags' form. The first entry's stamp is a later entry's *(the
/// owner's assemblies of 7.12.2026: an imported part's Move Face, the
/// part's only face record)*. The key and where the next entry starts;
/// None where the record is not so.
fn declared_first(d: &[u8], q: usize) -> Option<(FaceKey, usize)> {
    let after_class = |at: usize| -> Option<usize> {
        if d.get(at..at + 4)? != DECLARE {
            return None;
        }
        let len = usize::from(u16::from_le_bytes([*d.get(at + 4)?, *d.get(at + 5)?]));
        Some(at + 6 + len)
    };
    let a = after_class(q)?;
    if d.get(a..a + 2)? != [0, 0] {
        return None;
    }
    let b = after_class(a + 2)?;
    let e = (b..(b + 256).min(d.len()))
        .find(|&e| entry_at(d, e, None) && archive::u32_at(d, e + 12).is_some())?;
    let stamp = archive::u32_at(d, e + 12)?;
    for k in 1..=8 {
        let p = e.checked_sub(8 + 4 * k)?;
        if p < b {
            break;
        }
        if archive::u32_at(d, p + 4) == Some(stamp) {
            let feature = archive::u32_at(d, p)?;
            let tail = (0..k)
                .map(|i| archive::i32_at(d, p + 8 + 4 * i).map(i64::from))
                .collect::<Option<Vec<_>>>()?;
            let key = FaceKey {
                feature,
                stamp,
                from: Vec::new(),
                tail,
                delimited: true,
            };
            return Some((key, e));
        }
    }
    None
}

/// Where an entry's place starts in a tree kept in a model stream
/// ([`archive::model_stream`]), `q` right after the entry's stamp: a part of
/// 2006 keeps two zero words there before the place, which the stored
/// faces' ids do not keep *(the reporter's parts of GitHub #1840, mitcad#5923:
/// a side face of the block's extrusion `0, 0, 1` in the records and `…, 0,
/// 1` in its id, its start face `0, 0, 0, 0` and `…, 0, 0, 0`; a cut's wall
/// `0, 0, 5, -1, 0` and `…, 0, 5, -1, 0`, in every record of their fillets,
/// chamfer and shell)*. Skipped where they are there and more follows
/// before the next entry; else (a layout without them: an end face's `0,
/// 0` then the next entry) the place starts at `q`.
fn older_place(d: &[u8], q: usize, id_tag: Option<[u8; 2]>) -> usize {
    let zeros = archive::u32_at(d, q) == Some(0) && archive::u32_at(d, q + 4) == Some(0);
    if zeros && archive::u32_at(d, q + 8).is_some() && !entry_at(d, q + 8, id_tag) {
        q + 8
    } else {
        q
    }
}

/// The entries of the record whose marker is at `at`.
fn record(d: &[u8], at: usize) -> Vec<FaceKey> {
    let mut q = at + MARKER.len() + 2;
    let mut out = Vec::new();
    if d.get(q..q + 4) == Some(&DECLARE[..]) {
        let Some((first, next)) = declared_first(d, q) else {
            return out;
        };
        out.push(first);
        q = next;
    }
    let mut id_tag = None;
    // A key whose nested name has no place yet (the next entry has it).
    let mut pending: Option<FaceKey> = None;
    // A tree kept in a model stream (a part of 2006, [`older_place`]).
    let older = archive::model_stream(d);
    while entry_at(d, q, id_tag) {
        id_tag = Some([d[q + 4], d[q + 5]]);
        let (Some(feature), Some(stamp)) = (archive::u32_at(d, q + 8), archive::u32_at(d, q + 12))
        else {
            break;
        };
        q += 16;
        if older {
            q = older_place(d, q, id_tag);
        }
        let mut tail = Vec::new();
        let mut delimited = false;
        while tail.len() < MAX_TAIL {
            if !tail.is_empty() && entry_at(d, q, id_tag) {
                delimited = true;
                break;
            }
            let Some(v) = archive::i32_at(d, q) else {
                break;
            };
            tail.push(i64::from(v));
            q += 4;
        }
        if tail.is_empty() {
            break;
        }
        // The faces it was made from, nested in its place.
        let mut from = Vec::new();
        if let Some(t) = id_tag {
            while tail.len() >= 4 && nested_header(tail[0], tail[1], t) {
                let (Ok(f), Ok(s)) = (u32::try_from(tail[2]), u32::try_from(tail[3])) else {
                    break;
                };
                from.push((f, s));
                tail.drain(..4);
            }
        }
        let last = !delimited;
        let key = match pending.take() {
            // The entry goes on with a name nested without a place: this
            // entry is that face's (*NIST's FTC 7: three levels*).
            Some(mut open) => {
                open.from.push((feature, stamp));
                open.from.extend(from);
                open.tail = tail;
                open.delimited = delimited;
                open
            }
            None => FaceKey {
                feature,
                stamp,
                from,
                tail,
                delimited,
            },
        };
        if key.tail.is_empty() && !last {
            pending = Some(key);
            continue;
        }
        out.push(key);
        if last {
            break;
        }
    }
    out
}

/// The edges a fillet's or chamfer's records in `from..to` name, each by
/// the two faces it lies between, each once, in their order (mitcad#2929):
/// a record names its edges in fours, the two faces, then the faces at
/// the edge's ends; a record whose first entry the blend's own feature
/// (`own`) names is of the faces it makes, not of its edges *(the private
/// corpus: a fillet of two edges between three side faces of an
/// extrusion, each between two of them from the start face to the end
/// face; a fillet that failed in the file names its edges so too)*. Empty
/// where a record of its edges is not in fours.
pub fn edge_face_pairs(d: &[u8], from: usize, to: usize, own: u32) -> Vec<(FaceKey, FaceKey)> {
    let to = to.min(d.len());
    let mut out: Vec<(FaceKey, FaceKey)> = Vec::new();
    let mut from = from;
    while let Some(at) = archive::find(&d[..to], &MARKER, from) {
        from = at + 1;
        let entries = record(d, at);
        if entries.is_empty() || entries[0].feature == own {
            continue;
        }
        if !entries.len().is_multiple_of(4) {
            return Vec::new();
        }
        for four in entries.chunks(4) {
            let (a, b) = (four[0].clone(), four[1].clone());
            let same = |p: &(FaceKey, FaceKey)| (p.0 == a && p.1 == b) || (p.0 == b && p.1 == a);
            if !out.iter().any(same) {
                out.push((a, b));
            }
        }
    }
    out
}

/// The face each record in `from..to` names (its first entry), in their
/// order, a face named twice twice (mitcad#6526).
pub(crate) fn faces_of_records(d: &[u8], from: usize, to: usize) -> Vec<FaceKey> {
    let to = to.min(d.len());
    let mut out = Vec::new();
    let mut from = from;
    while let Some(at) = archive::find(&d[..to], &MARKER, from) {
        from = at + 1;
        out.extend(record(d, at).into_iter().next());
    }
    out
}

/// The faces the records in `from..to` name (each record's first entry),
/// each once, in their order.
pub fn faces_named(d: &[u8], from: usize, to: usize) -> Vec<FaceKey> {
    let to = to.min(d.len());
    let mut out: Vec<FaceKey> = Vec::new();
    let mut from = from;
    while let Some(at) = archive::find(&d[..to], &MARKER, from) {
        from = at + 1;
        if let Some(first) = record(d, at).into_iter().next()
            && !out.contains(&first)
        {
            out.push(first);
        }
    }
    out
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn unit(a: V) -> Option<V> {
    let n = dot(a, a).sqrt();
    (n > 1e-12).then(|| a.map(|x| x / n))
}

/// The points an edge is drawn with along a loop: a line's start, a
/// curve's start and seven more along it.
const CURVE_SAMPLES: usize = 8;

/// A stored body's faces with their ids (`ids` per face, as the XT reader
/// gives them), metres.
pub fn stored_faces(body: &Body, ids: &[Vec<Vec<i64>>]) -> Vec<StoredFace> {
    let m = |p: [f64; 3]| p.map(|v| v / 1000.0);
    body.faces
        .iter()
        .enumerate()
        .map(|(f, face)| {
            let plane = match body.surfaces.get(face.surface) {
                Some(Surface::Plane { origin, normal, .. }) => unit(*normal).map(|n| {
                    let n = if face.reversed { n.map(|x| -x) } else { n };
                    (m(*origin), n)
                }),
                _ => None,
            };
            let cone = match body.surfaces.get(face.surface) {
                Some(Surface::Cone {
                    origin,
                    axis,
                    radius,
                    half_angle,
                    ..
                }) => unit(*axis).map(|axis| Cone {
                    origin: m(*origin),
                    axis,
                    radius: radius / 1000.0,
                    half_angle: *half_angle,
                    material_inside: !face.reversed,
                }),
                _ => None,
            };
            let loops = face
                .loops
                .iter()
                .map(|l| {
                    let mut points = Vec::new();
                    for c in l {
                        let Some(e) = body.edges.get(c.edge) else {
                            continue;
                        };
                        let Some(curve) = body.curves.get(e.curve) else {
                            continue;
                        };
                        let n = if matches!(curve, mitcad_asm::brep::Curve::Line { .. }) {
                            1
                        } else {
                            CURVE_SAMPLES
                        };
                        for k in 0..n {
                            let s = k as f64 / n as f64;
                            let t = if c.forward {
                                e.t[0] + s * (e.t[1] - e.t[0])
                            } else {
                                e.t[1] - s * (e.t[1] - e.t[0])
                            };
                            points.push(m(curve.eval(t)));
                        }
                    }
                    points
                })
                .collect();
            StoredFace {
                ids: ids.get(f).cloned().unwrap_or_default(),
                plane,
                cone,
                loops,
            }
        })
        .collect()
}

/// The point where the faces the first face record in `d[from..to]` names
/// meet (a vertex reference's: the faces around it, `moVertexRef_c` and
/// `moEndPointRef_w`, mitcad#2930): the one point of the stored faces'
/// loops (each edge's start is one) that a face of every entry the stored
/// bodies keep holds, within a tenth of a micrometre, where at least two
/// entries name stored faces *(the private corpus: a tube's extrusion up
/// to the corner of three faces of an earlier one; a part's extrusion up
/// to a corner of four faces of its imported body)*. Metres.
pub fn vertex_named(d: &[u8], from: usize, to: usize, faces: &[StoredFace]) -> Option<V> {
    let to = to.min(d.len());
    let at = archive::find(&d[..to], &MARKER, from)?;
    let keys = record(d, at);
    let sets: Vec<Vec<&StoredFace>> = keys
        .iter()
        .map(|k| named(k, faces))
        .filter(|f| !f.is_empty())
        .collect();
    if sets.len() < 2 {
        return None;
    }
    let near = |a: V, b: V| (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-7);
    let on = |set: &[&StoredFace], p: V| {
        set.iter()
            .any(|f| f.loops.iter().flatten().any(|&q| near(p, q)))
    };
    let mut found: Vec<V> = Vec::new();
    for f in &sets[0] {
        for &p in f.loops.iter().flatten() {
            if sets[1..].iter().all(|s| on(s, p)) && !found.iter().any(|&q| near(p, q)) {
                found.push(p);
            }
        }
    }
    (found.len() == 1).then(|| found[0])
}

/// The point a vertex reference keeps after its face record (where it
/// keeps one), from `from` to `to`: `58 1b 00 00`, then x, y and z
/// (doubles, metres) and 1.0 *(the private corpus: a part's extrusion up
/// to a corner of its imported body, whose faces the stored bodies name
/// otherwise; the point is that corner)*. Metres.
pub fn vertex_kept(d: &[u8], from: usize, to: usize) -> Option<V> {
    let to = to.min(d.len());
    let at = archive::find(&d[..to], &MARKER, from)?;
    (at..to.saturating_sub(36)).find_map(|q| {
        if d.get(q..q + 4)? != [0x58, 0x1b, 0x00, 0x00] {
            return None;
        }
        let v = |k: usize| archive::f64_at(d, q + 4 + 8 * k);
        (v(3)? == 1.0)
            .then(|| [v(0), v(1), v(2)])
            .and_then(|[x, y, z]| Some([x?, y?, z?]))
            .filter(|p| p.iter().all(|c| c.is_finite() && c.abs() < 100.0))
    })
}

/// The stored faces a key names.
pub fn named<'a>(key: &FaceKey, faces: &'a [StoredFace]) -> Vec<&'a StoredFace> {
    faces
        .iter()
        .filter(|f| f.ids.iter().any(|id| key.names(id)))
        .collect()
}

/// A point well inside a planar face (on its plane): of the face's
/// points' centre, the centres of each three neighbouring boundary points
/// and points stepped in from each boundary edge's middle, the one inside
/// the face farthest from its boundary.
pub fn inner_point(face: &StoredFace) -> Option<V> {
    let (origin, normal) = face.plane?;
    let u = unit(if normal[0].abs() < 0.9 {
        cross(normal, [1.0, 0.0, 0.0])
    } else {
        cross(normal, [0.0, 1.0, 0.0])
    })?;
    let v = cross(normal, u);
    let flat = |p: V| {
        let w = sub(p, origin);
        (dot(w, u), dot(w, v))
    };
    let polygons: Vec<Vec<(f64, f64)>> = face
        .loops
        .iter()
        .filter(|l| l.len() >= 3)
        .map(|l| l.iter().map(|p| flat(*p)).collect())
        .collect();
    if polygons.is_empty() {
        return None;
    }
    let inside = |p: (f64, f64)| {
        let mut odd = false;
        for poly in &polygons {
            for k in 0..poly.len() {
                let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                if (a.1 > p.1) != (b.1 > p.1) {
                    let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
                    if x > p.0 {
                        odd = !odd;
                    }
                }
            }
        }
        odd
    };
    let clearance = |p: (f64, f64)| {
        let mut best = f64::INFINITY;
        for poly in &polygons {
            for k in 0..poly.len() {
                let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 {
                    (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (x, y) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
                best = best.min((x * x + y * y).sqrt());
            }
        }
        best
    };
    let all: Vec<(f64, f64)> = polygons.iter().flatten().copied().collect();
    let n = all.len() as f64;
    let mut candidates = vec![(
        all.iter().map(|p| p.0).sum::<f64>() / n,
        all.iter().map(|p| p.1).sum::<f64>() / n,
    )];
    for poly in &polygons {
        for k in 0..poly.len() {
            let (a, b, c) = (
                poly[k],
                poly[(k + 1) % poly.len()],
                poly[(k + 2) % poly.len()],
            );
            candidates.push(((a.0 + b.0 + c.0) / 3.0, (a.1 + b.1 + c.1) / 3.0));
            // Points stepped in from the edge's middle, for narrow faces
            // (a shell's rim).
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            for step in [0.25, 0.1, 0.03, 0.01] {
                for side in [1.0, -1.0] {
                    candidates.push((m.0 - side * step * dy, m.1 + side * step * dx));
                }
            }
        }
    }
    let best = candidates
        .into_iter()
        .filter(|p| inside(*p))
        .map(|p| (clearance(p), p))
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    let (x, y) = best.1;
    Some([0, 1, 2].map(|i| origin[i] + x * u[i] + y * v[i]))
}

/// How far [`wall_points`] steps off a cut's wall into the space it emptied
/// (metres): past a sketch region's sampled boundary, short of a narrow
/// slot's other wall.
const WALL_STEP: f64 = 1e-4;

/// Whether every cylindrical face of the stored bodies that feature
/// `feature` names runs along `along`: [`wall_points`] leaves none of them
/// out (mitcad#2929: a hole's or a pattern of holes' walls, which tell
/// where it emptied material only where they are all there).
pub fn cylinders_along(faces: &[StoredFace], feature: u32, along: V) -> bool {
    let Some(along) = unit(along) else {
        return false;
    };
    faces
        .iter()
        .filter(|f| {
            f.ids
                .iter()
                .any(|n| n.get(1).is_some_and(|&id| id == i64::from(feature)))
        })
        .filter_map(|f| f.cone.filter(|c| c.half_angle == 0.0))
        .all(|c| unit(c.axis).is_some_and(|a| dot(a, along).abs() >= 1.0 - 1e-9))
}

/// Points in the space a cut emptied, one beside each of its walls on the
/// stored bodies (metres): the faces named by the cut's own feature id
/// (`feature`, the second number of a name) that run along its direction
/// (`along`, a unit vector): a plane parallel to it (a point inside the
/// face, stepped out along its outward normal) or a cylinder about an axis
/// along it (its loops' middle turned onto the cylinder, stepped off it on
/// the side away from the material). Seen along the cut, each lies inside
/// one of the sketch's regions the cut took (mitcad#2930: a notch whose
/// sketch region a later cut empties too, which the stored bodies' material
/// alone does not tell from the cut's).
pub fn wall_points(faces: &[StoredFace], feature: u32, along: V) -> Vec<V> {
    let Some(along) = unit(along) else {
        return Vec::new();
    };
    // Its own name (not one a face a later feature made from its face
    // keeps after that feature's: a mirror's copies keep it so).
    let own = |f: &StoredFace| {
        f.ids
            .iter()
            .any(|n| n.get(1).is_some_and(|&id| id == i64::from(feature)))
    };
    let mut out = Vec::new();
    for face in faces.iter().filter(|f| own(f)) {
        if let Some((_, normal)) = face.plane {
            if dot(normal, along).abs() > 1e-6 {
                continue;
            }
            if let Some(p) = inner_point(face) {
                out.push([0, 1, 2].map(|i| p[i] + WALL_STEP * normal[i]));
            }
            continue;
        }
        let Some(cone) = face.cone else {
            continue;
        };
        let Some(axis) = unit(cone.axis) else {
            continue;
        };
        if cone.half_angle != 0.0 || dot(axis, along).abs() < 1.0 - 1e-9 {
            continue;
        }
        let points: Vec<V> = face.loops.iter().flatten().copied().collect();
        if points.is_empty() {
            continue;
        }
        let n = points.len() as f64;
        let mean: V = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
        let radial = |p: V| {
            let w = sub(p, cone.origin);
            let h = dot(w, axis);
            let r: V = std::array::from_fn(|i| w[i] - h * axis[i]);
            (h, unit(r))
        };
        // Its middle's direction from the axis, the arc's middle; a whole
        // turn's middle lies on the axis: a point of its loops.
        let (h, dir) = match radial(mean) {
            (h, Some(d)) if dot(sub(mean, cone.origin), d) > 0.01 * cone.radius => (h, d),
            _ => match radial(points[0]) {
                (h, Some(d)) => (h, d),
                _ => continue,
            },
        };
        let r = cone.radius
            + if cone.material_inside {
                WALL_STEP
            } else {
                -WALL_STEP
            };
        out.push(std::array::from_fn(|i| {
            cone.origin[i] + h * axis[i] + r * dir[i]
        }));
    }
    out
}

/// Points in the material just inside the walls feature `feature` left on
/// the stored bodies (metres): beside each cylinder it names, and each plane
/// only it names (a plane it shares with another feature's face may hold a
/// point of the other's). A revolution's lie, turned about its axis, inside
/// the sketch regions it turned (mitcad#7117: two tubes on one axis, whose
/// later joining extrusion hides which regions the stored material tells).
pub fn inner_wall_points(faces: &[StoredFace], feature: u32) -> Vec<V> {
    let names = |n: &Vec<i64>| n.get(1).is_some_and(|&id| id == i64::from(feature));
    let mut out = Vec::new();
    for face in faces.iter().filter(|f| f.ids.iter().any(names)) {
        if let Some((_, normal)) = face.plane {
            if face.ids.iter().all(names)
                && let Some(p) = inner_point(face)
            {
                out.push([0, 1, 2].map(|i| p[i] - WALL_STEP * normal[i]));
            }
            continue;
        }
        // (A point of its boundary moved to the middle of its height, so
        // that it lies between its ends.)
        let Some(cone) = face.cone.filter(|c| c.half_angle == 0.0) else {
            continue;
        };
        let points: Vec<V> = face.loops.iter().flatten().copied().collect();
        let (Some(&first), Some(axis)) = (points.first(), unit(cone.axis)) else {
            continue;
        };
        let height = |p: V| dot(sub(p, cone.origin), axis);
        let (lo, hi) = points
            .iter()
            .map(|&p| height(p))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| {
                (lo.min(h), hi.max(h))
            });
        let h = height(first);
        let Some(radial) = unit(sub(sub(first, cone.origin), axis.map(|x| x * h))) else {
            continue;
        };
        let r = cone.radius
            + if cone.material_inside {
                -WALL_STEP
            } else {
                WALL_STEP
            };
        out.push(std::array::from_fn(|i| {
            cone.origin[i] + 0.5 * (lo + hi) * axis[i] + r * radial[i]
        }));
    }
    out
}

/// Each face of a body as [`stored_faces`] lists them: its surface's kind
/// (`plane`, `cylinder`, `cone`, `sphere`, `torus`, …: `Surface::kind`)
/// and a point inside it on a plane, cone, sphere or torus
/// ([`inside_point`], metres) (mitcad#2930: an extrusion up to a face
/// that is not planar). A B-spline face's point is left to
/// [`spline_point`] (costly: only for the face asked for).
pub fn surface_points(body: &Body) -> Vec<(&'static str, Option<V>)> {
    body.faces
        .iter()
        .map(|face| {
            let surface = body.surfaces.get(face.surface);
            let kind = surface.map_or("", Surface::kind);
            let point = match surface {
                Some(Surface::BSpline(_)) => None,
                _ => inside_point(body, face).map(|p| p.map(|v| v / 1000.0)),
            };
            (kind, point)
        })
        .collect()
}

/// A point inside face `face` of a body on a B-spline surface ([`inside_point`],
/// metres).
pub fn spline_point(body: &Body, face: usize) -> Option<V> {
    let f = body.faces.get(face)?;
    matches!(body.surfaces.get(f.surface), Some(Surface::BSpline(_))).then_some(())?;
    inside_point(body, f).map(|p| p.map(|v| v / 1000.0))
}

/// A face of a body on a B-spline surface: a point inside it (metres,
/// [`inside_point`]) and its outward normals there and at the middle of each
/// of its edges, for a feature that turned it by one angle all along
/// (mitcad#6526).
#[derive(Debug, Clone, PartialEq)]
pub struct FreeForm {
    pub inside: V,
    pub normal: V,
    pub others: Vec<V>,
}

/// Face `face` of a body as a [`FreeForm`]; None on another surface.
pub fn free_form(body: &Body, face: usize) -> Option<FreeForm> {
    let f = body.faces.get(face)?;
    let surface = body
        .surfaces
        .get(f.surface)
        .filter(|s| matches!(s, Surface::BSpline(_)))?;
    let outward = |p: V| {
        let n = surface_normal(surface, p)?;
        Some(if f.reversed { n.map(|x| -x) } else { n })
    };
    let inside = inside_point(body, f)?;
    let others = f
        .loops
        .iter()
        .flatten()
        .filter_map(|c| {
            let edge = body.edges.get(c.edge)?;
            let curve = body.curves.get(edge.curve)?;
            outward(curve.eval(0.5 * (edge.t[0] + edge.t[1])))
        })
        .collect();
    Some(FreeForm {
        inside: inside.map(|v| v / 1000.0),
        normal: outward(inside)?,
        others,
    })
}

/// How far [`inside_point`] moves into a face (millimetres, the body's
/// units).
const INSIDE_STEP: f64 = 0.05;

/// A point inside a face on a plane, cone, sphere, torus or B-spline (millimetres,
/// the body's units): the middle of its first loop's first edge, moved
/// [`INSIDE_STEP`] into the face — to the left of the edge as its loop
/// runs, seen from outside (the face's outward normal up) — and back onto
/// the surface (mitcad#2930: a face an extrusion goes up to that is not
/// planar; an imported body's B-spline face). None on other surfaces.
pub fn inside_point(body: &Body, face: &mitcad_asm::brep::Face) -> Option<V> {
    let surface = body.surfaces.get(face.surface)?;
    let coedge = face.loops.first()?.first()?;
    let edge = body.edges.get(coedge.edge)?;
    let curve = body.curves.get(edge.curve)?;
    let t = 0.5 * (edge.t[0] + edge.t[1]);
    let h = 1e-4 * (edge.t[1] - edge.t[0]).abs().max(1e-9);
    let p = curve.eval(t);
    let mut tangent = sub(curve.eval(t + h), curve.eval(t - h));
    if !coedge.forward {
        tangent = tangent.map(|x| -x);
    }
    let normal = surface_normal(surface, p)?;
    let normal = if face.reversed {
        normal.map(|x| -x)
    } else {
        normal
    };
    let left = unit(cross(normal, tangent))?;
    project_on(surface, [0, 1, 2].map(|i| p[i] + INSIDE_STEP * left[i]))
}

/// The surface's own normal at a point on it (a plane's normal; away from
/// a cone's axis, a sphere's centre, a torus's ring).
pub(super) fn surface_normal(surface: &Surface, p: V) -> Option<V> {
    match surface {
        Surface::Plane { normal, .. } => unit(*normal),
        Surface::Cone {
            origin,
            axis,
            half_angle,
            ..
        } => {
            let axis = unit(*axis)?;
            let d = sub(p, *origin);
            let h = dot(d, axis);
            let radial = unit(sub(d, axis.map(|x| x * h)))?;
            let (s, c) = half_angle.sin_cos();
            unit([0, 1, 2].map(|i| radial[i] * c - axis[i] * s))
        }
        Surface::Sphere { center, .. } => unit(sub(p, *center)),
        Surface::Torus {
            center,
            axis,
            major,
            ..
        } => {
            let axis = unit(*axis)?;
            let d = sub(p, *center);
            let h = dot(d, axis);
            let radial = unit(sub(d, axis.map(|x| x * h)))?;
            let ring = [0, 1, 2].map(|i| center[i] + radial[i] * major);
            unit(sub(p, ring))
        }
        Surface::BSpline(b) => {
            let (u, v) = nearest_uv(b, p)?;
            unit(b.normal(u, v))
        }
        _ => None,
    }
}

/// The outward normal of face `face` of a body at `point` on it (metres):
/// away from the material (mitcad#6547).
pub(crate) fn outward_normal(body: &Body, face: usize, point: V) -> Option<V> {
    let f = body.faces.get(face)?;
    let normal = surface_normal(body.surfaces.get(f.surface)?, point.map(|v| v * 1000.0))?;
    Some(if f.reversed {
        normal.map(|x| -x)
    } else {
        normal
    })
}

/// The point of a plane, cone, sphere, torus or B-spline nearest to `q`.
pub(super) fn project_on(surface: &Surface, q: V) -> Option<V> {
    match surface {
        Surface::Plane { origin, normal, .. } => {
            let n = unit(*normal)?;
            let d = dot(sub(q, *origin), n);
            Some([0, 1, 2].map(|i| q[i] - d * n[i]))
        }
        Surface::Cone {
            origin,
            axis,
            radius,
            half_angle,
            ..
        } => {
            let axis = unit(*axis)?;
            let d = sub(q, *origin);
            let h = dot(d, axis);
            let off = sub(d, axis.map(|x| x * h));
            let rho = dot(off, off).sqrt();
            let radial = unit(off)?;
            // In the meridian half-plane, the line r = radius + h tan(a)
            // through (0, radius) along (cos a, sin a).
            let (s, c) = half_angle.sin_cos();
            let along = h * c + (rho - radius) * s;
            let (hh, rr) = (along * c, radius + along * s);
            Some([0, 1, 2].map(|i| origin[i] + axis[i] * hh + radial[i] * rr))
        }
        Surface::Sphere { center, radius, .. } => {
            let r = unit(sub(q, *center))?;
            Some([0, 1, 2].map(|i| center[i] + r[i] * radius))
        }
        Surface::Torus {
            center,
            axis,
            major,
            minor,
            ..
        } => {
            let axis = unit(*axis)?;
            let d = sub(q, *center);
            let h = dot(d, axis);
            let radial = unit(sub(d, axis.map(|x| x * h)))?;
            let ring = [0, 1, 2].map(|i| center[i] + radial[i] * major);
            let r = unit(sub(q, ring))?;
            Some([0, 1, 2].map(|i| ring[i] + r[i] * minor))
        }
        Surface::BSpline(b) => {
            let (u, v) = nearest_uv(b, q)?;
            Some(b.eval(u, v))
        }
        _ => None,
    }
}

/// The parameters of a B-spline surface's point nearest to `q`: a grid
/// over its parameter ranges, refined round the best point (mitcad#2930:
/// an imported body's B-spline face an extrusion goes up to).
pub(super) fn nearest_uv(b: &mitcad_asm::brep::BSplineSurface, q: V) -> Option<(f64, f64)> {
    if !b.is_valid() {
        return None;
    }
    let (u0, u1) = b.u_range();
    let (v0, v1) = b.v_range();
    let far = |u: f64, v: f64| {
        let d = sub(b.eval(u, v), q);
        dot(d, d)
    };
    let n = 24;
    let (mut lo_u, mut hi_u, mut lo_v, mut hi_v) = (u0, u1, v0, v1);
    let mut best = (u0, v0, f64::INFINITY);
    for _ in 0..8 {
        for i in 0..=n {
            for j in 0..=n {
                let u = lo_u + (hi_u - lo_u) * f64::from(i) / f64::from(n);
                let v = lo_v + (hi_v - lo_v) * f64::from(j) / f64::from(n);
                let d = far(u, v);
                if d < best.2 {
                    best = (u, v, d);
                }
            }
        }
        let (su, sv) = (
            2.0 * (hi_u - lo_u) / f64::from(n),
            2.0 * (hi_v - lo_v) / f64::from(n),
        );
        lo_u = (best.0 - su).max(u0);
        hi_u = (best.0 + su).min(u1);
        lo_v = (best.1 - sv).max(v0);
        hi_v = (best.1 + sv).min(v1);
    }
    best.2.is_finite().then_some((best.0, best.1))
}

#[cfg(test)]
mod wall_tests {
    use super::{Cone, StoredFace, inner_wall_points, wall_points};

    /// A face named by feature `id` (metres).
    fn named(id: i64) -> StoredFace {
        StoredFace {
            ids: vec![vec![52, id, 1, 0, 1]],
            ..StoredFace::default()
        }
    }

    /// A tube turned about y (id 7), 3 to 7 mm in radius and 10 mm long: a
    /// point 0.1 mm into its material beside its bore and its outside, half
    /// its length up, and one under its top; none at its foot, which another
    /// feature's face lies in too (mitcad#7117).
    #[test]
    fn points_inside_a_revolution_s_own_walls() {
        let ring = |r: f64, y: f64| -> Vec<[f64; 3]> {
            (0..8)
                .map(|k| {
                    let a = std::f64::consts::FRAC_PI_4 * f64::from(k);
                    [r * a.cos(), y, r * a.sin()]
                })
                .collect()
        };
        let wall = |r: f64, material_inside: bool| {
            let mut f = named(7);
            f.cone = Some(Cone {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, -1.0, 0.0],
                radius: r,
                half_angle: 0.0,
                material_inside,
            });
            f.loops = vec![ring(r, 0.0), ring(r, 0.01)];
            f
        };
        let end = |y: f64, up: f64| {
            let mut f = named(7);
            f.plane = Some(([0.0, y, 0.0], [0.0, up, 0.0]));
            f.loops = vec![ring(0.007, y), ring(0.003, y)];
            f
        };
        let mut foot = end(0.0, -1.0);
        foot.ids.push(vec![83, 8, 1, 0, 1]);
        let points = inner_wall_points(
            &[wall(0.003, false), wall(0.007, true), end(0.01, 1.0), foot],
            7,
        );
        assert_eq!(points.len(), 3, "{points:?}");
        for (p, (radius, y)) in points.iter().zip([(0.0031, 0.005), (0.0069, 0.005)]) {
            assert!((p[0].hypot(p[2]) - radius).abs() < 1e-9, "{p:?}");
            assert!((p[1] - y).abs() < 1e-9, "{p:?}");
        }
        let top = points[2];
        assert!((top[1] - 0.0099).abs() < 1e-9, "{top:?}");
        assert!((0.003..0.007).contains(&top[0].hypot(top[2])), "{top:?}");
        assert!(inner_wall_points(&[wall(0.003, false)], 8).is_empty());
    }

    /// A cut (id 7) along z: its planar wall x = 0 facing -x (the emptied
    /// space at x < 0), its hole's half-round wall of radius 5 mm about
    /// (20, 0) on the +y side, its floor (square to z, no wall) and
    /// another feature's wall. One point beside each wall, 0.1 mm into the
    /// emptied space.
    #[test]
    fn points_beside_a_cut_s_own_walls() {
        let mut wall = named(7);
        wall.plane = Some(([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]));
        wall.loops = vec![vec![
            [0.0, 0.0, 0.0],
            [0.0, 0.01, 0.0],
            [0.0, 0.01, -0.005],
            [0.0, 0.0, -0.005],
        ]];
        let mut hole = named(7);
        hole.cone = Some(Cone {
            origin: [0.02, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 0.005,
            half_angle: 0.0,
            material_inside: false,
        });
        hole.loops = vec![
            (0..=8)
                .map(|k| {
                    let a = std::f64::consts::PI * k as f64 / 8.0;
                    [0.02 + 0.005 * a.cos(), 0.005 * a.sin(), 0.0]
                })
                .collect(),
        ];
        let mut floor = named(7);
        floor.plane = Some(([0.0, 0.0, -0.005], [0.0, 0.0, 1.0]));
        floor.loops = wall.loops.clone();
        let mut other = wall.clone();
        other.ids = vec![vec![52, 8, 1, 0, 1]];
        let points = wall_points(&[wall, hole, floor, other], 7, [0.0, 0.0, -1.0]);
        assert_eq!(points.len(), 2, "{points:?}");
        let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9);
        assert!((points[0][0] + 1e-4).abs() < 1e-12, "{:?}", points[0]);
        assert!(points[0][1] > 0.0 && points[0][1] < 0.01);
        assert!(
            near(points[1], [0.02, 0.0049, points[1][2]]),
            "{:?}",
            points[1]
        );
    }
}

#[cfg(test)]
mod vertex_tests {
    use super::{MARKER, StoredFace, vertex_named};

    /// A record naming three faces of feature 22 (places 397, 301, 300)
    /// as the file lays them out, and three stored faces of a corner at
    /// the origin carrying those names: the corner is where they meet.
    #[test]
    fn a_vertex_where_the_named_faces_meet() {
        let mut d: Vec<u8> = vec![0; 8];
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        for place in [397u32, 301, 300] {
            d.extend_from_slice(&[0x82, 0x80, 0x00, 0x00, 0x84, 0x80, 0x6c, 0x0b]);
            d.extend_from_slice(&22u32.to_le_bytes());
            d.extend_from_slice(&0x668c_e529u32.to_le_bytes());
            d.extend_from_slice(&place.to_le_bytes());
        }
        d.extend_from_slice(&[0; 32]);
        let face = |place: i64, loop_: Vec<[f64; 3]>| StoredFace {
            ids: vec![vec![52, 22, 0x668c_e529, 0, place]],
            loops: vec![loop_],
            ..StoredFace::default()
        };
        let s = 0.01;
        let faces = vec![
            face(
                397,
                vec![[0.0, 0.0, 0.0], [s, 0.0, 0.0], [s, s, 0.0], [0.0, s, 0.0]],
            ),
            face(
                301,
                vec![[0.0, 0.0, 0.0], [0.0, 0.0, s], [s, 0.0, s], [s, 0.0, 0.0]],
            ),
            face(
                300,
                vec![[0.0, 0.0, 0.0], [0.0, s, 0.0], [0.0, s, s], [0.0, 0.0, s]],
            ),
        ];
        assert_eq!(vertex_named(&d, 0, d.len(), &faces), Some([0.0, 0.0, 0.0]));
        // Two faces only share an edge's two ends: no one vertex.
        assert_eq!(vertex_named(&d, 0, d.len(), &faces[..2]), None);
        // The point it keeps after the record: none here; then one.
        assert_eq!(super::vertex_kept(&d, 0, d.len()), None);
        d.extend_from_slice(&[0x58, 0x1b, 0x00, 0x00]);
        for v in [-0.023, 0.0175, -0.0092, 1.0f64] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[0; 16]);
        assert_eq!(
            super::vertex_kept(&d, 0, d.len()),
            Some([-0.023, 0.0175, -0.0092])
        );
    }
}

#[cfg(test)]
mod declared_record_tests {
    use super::{MARKER, faces_named};

    fn declare(d: &mut Vec<u8>, name: &str) {
        d.extend_from_slice(&[0xff, 0xff, 0x01, 0x00]);
        d.extend_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
        d.extend_from_slice(name.as_bytes());
    }

    /// A file's first face record declares its two classes and writes the
    /// second's object in full before the first face's feature id, stamp
    /// and place; the next entry has the tags' form. The first face is
    /// read, as the face of a record in the tags' form.
    #[test]
    fn the_first_entry_of_a_record_that_declares_its_classes() {
        let stamp = 0x5207_2f4du32;
        let mut d: Vec<u8> = vec![0; 8];
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        declare(&mut d, "moSimpleSurfIdRep_c");
        d.extend_from_slice(&[0, 0]);
        declare(&mut d, "moFR_c");
        // The object: a few words and its configuration's name.
        d.extend_from_slice(&[0xb4, 0x81, 0xb7, 0x01, 0xb8, 0x01, 0x02, 0x00, 0x00]);
        d.extend_from_slice(&[0xff, 0xfe, 0xff, 0x01, b'D', 0, 0, 0x30, 0x3b, 0x2e, 0x5a]);
        for v in [0x4d8, stamp, 0x4b] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        // A neighbour in the tags' form.
        d.extend_from_slice(&[0x5f, 0x82, 0, 0, 0x61, 0x82, 0x63, 0x02]);
        for v in [0x4d8, stamp, 0x62] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[0; 24]);
        let keys = faces_named(&d, 0, d.len());
        assert_eq!(keys.len(), 1);
        assert_eq!((keys[0].feature, keys[0].stamp), (0x4d8, stamp));
        assert_eq!(keys[0].tail, vec![0x4b]);
        assert!(keys[0].names(&[52, 0x4d8, i64::from(stamp), 0, 0x4b]));
    }
}

#[cfg(test)]
mod edge_pair_tests {
    use super::{MARKER, edge_face_pairs};

    /// A record of entries of feature `feature` at the places given (each
    /// a list of values), as the file lays them out.
    fn record(d: &mut Vec<u8>, feature: u32, places: &[&[u32]]) {
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        for place in places {
            d.extend_from_slice(&[0x82, 0x80, 0x00, 0x00, 0x84, 0x80, 0x6c, 0x0b]);
            d.extend_from_slice(&feature.to_le_bytes());
            d.extend_from_slice(&0x668c_e529u32.to_le_bytes());
            for v in *place {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        d.extend_from_slice(&[0; 32]);
    }

    /// A fillet (feature 9) of two edges between three side faces of an
    /// extrusion (feature 22, places 36, 37, 38), each from its start
    /// face to its end face: a record of both edges, one naming one of
    /// them again the other way round, and one of the fillet's own faces.
    /// Two edges, each once; a record not in fours gives none.
    #[test]
    fn a_blend_s_edges_by_the_faces_they_lie_between() {
        let mut d: Vec<u8> = vec![0; 8];
        let (start, end): (&[u32], &[u32]) = (&[1, 100_000], &[0, 100_000]);
        let both: [&[u32]; 8] = [&[38], &[36], start, end, &[36], &[37], start, end];
        record(&mut d, 22, &both);
        record(&mut d, 22, &[&[37], &[36], start, end]);
        record(&mut d, 9, &[&[2], start, &[37], end]);
        let pairs = edge_face_pairs(&d, 0, d.len(), 9);
        let places: Vec<(Vec<i64>, Vec<i64>)> = pairs
            .iter()
            .map(|(a, b)| (a.tail.clone(), b.tail.clone()))
            .collect();
        assert_eq!(places, vec![(vec![38], vec![36]), (vec![36], vec![37])]);
        assert!(
            pairs
                .iter()
                .all(|(a, b)| a.feature == 22 && b.feature == 22)
        );
        assert!(pairs[0].0.names(&[52, 22, 0x668c_e529, 0, 38]));
        record(&mut d, 22, &[&[36], &[37], start]);
        assert!(edge_face_pairs(&d, 0, d.len(), 9).is_empty());
    }
}
