// SPDX-License-Identifier: MIT
//! Mirrors of features (`moMirrorPattern_c`, mitcad#2930): which features
//! a mirror copies and the plane it mirrors them about.
//!
//! - **The copied features** are a list of object references after the
//!   mirror's own data: a class tag, a u16 count, that many u16 object
//!   indices, then the same class tag with a count of 0 (the next, empty
//!   list) *(seen on the 38 mirrors of the private corpus and NIST's: one
//!   to three features each)*. An object index counts the classes and
//!   objects of the stream in the order they were first written; the
//!   reader does not count them (objects have no length), so it ties an
//!   index to a tree node in two ways:
//!   - an extrusion, a revolution (and the like) keeps its own index twice
//!     in its data, `v`, `01 00 01 00 00 00`, `v` (on a copied feature the
//!     sketch after it comes first) *(every extrusion and revolution of
//!     NIST's models and the corpus parts with mirrors; the index grows
//!     with the stream position on every one)*;
//!   - a fillet or a chamfer: its face records give it beside the node's
//!     feature id (a class tag, the index, a class tag, a u16, the u32
//!     feature id) *(every fillet and chamfer of NIST's models, in the
//!     stream's order with the extrusions' indices)*;
//!   - any other feature (a hole, a draft) by the order: indices
//!     grow along the stream, so the indices between two known ones belong
//!     to the features between those two, in order, when there are as
//!     many of them as indices.
//! - **The plane**: the first geometry block after the list, after
//!   `c7 cf ff ff c7 cf ff ff`: a u32 0, a u32 version, then (after zero
//!   to 12 bytes more) the plane's extent as four doubles (largest and smallest u, then v),
//!   its origin and its unit normal, metres *(the default planes on every
//!   mirror seen, the plane's id in the reference before it agreeing)*.

use super::archive::{f64_at, u16_at};

/// The u16 count and object indices of a mirror's list of copied features
/// in `stream[from..to]`, and where the list ends.
pub(crate) fn copied(stream: &[u8], from: usize, to: usize) -> Option<(Vec<u32>, usize)> {
    let to = to.min(stream.len());
    (from..to.saturating_sub(6)).find_map(|q| {
        let tag = u16_at(stream, q)?;
        let count = usize::from(u16_at(stream, q + 2)?);
        if tag & 0x8000 == 0 || !(1..=64).contains(&count) {
            return None;
        }
        // Not a later list of a run whose first one is empty.
        if q >= 4 && u16_at(stream, q - 4) == Some(tag) && u16_at(stream, q - 2) == Some(0) {
            return None;
        }
        let refs: Vec<u32> = (0..count)
            .map(|k| u16_at(stream, q + 4 + 2 * k).map(u32::from))
            .collect::<Option<_>>()?;
        let after = q + 4 + 2 * count;
        let next = (u16_at(stream, after)? == tag && u16_at(stream, after + 2)? == 0)
            && refs.iter().all(|&r| r > 0 && r < 0x7fff);
        next.then_some((refs, after + 4))
    })
}

/// The plane after a mirror's list: origin and unit normal (metres).
pub(crate) fn plane(stream: &[u8], from: usize, to: usize) -> Option<([f64; 3], [f64; 3])> {
    const MARK: [u8; 8] = [0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff];
    let to = to.min(stream.len());
    let at = super::archive::find(stream.get(..to)?, &MARK, from)?;
    (at + 16..at + 48).find_map(|q| {
        let d = |k: usize| f64_at(stream, q + 8 * k);
        let e = [d(0)?, d(1)?, d(2)?, d(3)?];
        let extent = e.iter().all(|v| v.is_finite() && v.abs() < 1e3) && e[0] > e[1] && e[2] > e[3];
        if !extent {
            return None;
        }
        let origin = [d(4)?, d(5)?, d(6)?];
        let n = [d(7)?, d(8)?, d(9)?];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        ((len - 1.0).abs() < 1e-6 && origin.iter().all(|v| v.is_finite()))
            .then(|| (origin, n.map(|v| v / len)))
    })
}

/// A node's own object index where its data shows it: `v`, `01 00 01 00
/// 00 00`, `v` in `stream[from..to]` (the first such `v` above 0).
pub(crate) fn own_index(stream: &[u8], from: usize, to: usize) -> Option<u32> {
    const MID: [u8; 6] = [1, 0, 1, 0, 0, 0];
    let to = to.min(stream.len());
    (from..to.saturating_sub(10)).find_map(|q| {
        let v = u16_at(stream, q)?;
        (v > 0
            && v < 0x7fff
            && stream.get(q + 2..q + 8) == Some(&MID[..])
            && u16_at(stream, q + 8) == Some(v))
        .then_some(u32::from(v))
    })
}

/// A fillet's or chamfer's own object index: its face records name it
/// beside its feature id, as a class tag, the index, a class tag, a u16
/// and the u32 feature id (the node's, after its name) in
/// `stream[from..to]`; the index most of them give.
pub(crate) fn owner_index(stream: &[u8], from: usize, to: usize, feature: u32) -> Option<u32> {
    let to = to.min(stream.len());
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for q in from..to.saturating_sub(12) {
        let tagged = |at: usize| stream.get(at).is_some_and(|b| b & 0x80 != 0);
        if !(tagged(q + 1) && tagged(q + 5))
            || super::archive::u32_at(stream, q + 8) != Some(feature)
        {
            continue;
        }
        let Some(x) = u16_at(stream, q + 2).filter(|x| (1..0x7fff).contains(x)) else {
            continue;
        };
        match counts.iter_mut().find(|(v, _)| *v == x) {
            Some((_, n)) => *n += 1,
            None => counts.push((x, 1)),
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(_, n)| n)
        .map(|(x, _)| u32::from(x))
}

/// The plane of a face a mirror of bodies may have mirrored about
/// (metres): its origin and unit normal, a point in it (the imported
/// bodies' middle moved into it), and the share of the stored bodies'
/// vertices off it whose images about it are stored vertices too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorFace {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub point: [f64; 3],
    pub share: f64,
}

/// How far apart (mm) a mirrored point and a stored body's vertex may lie
/// and be one.
const MIRROR_TOL: f64 = 1e-3;

/// The least share of the stored bodies' vertices whose images about a
/// plane must be stored vertices too for it to be a mirror's: features
/// after the mirror may have changed one side.
const MIRROR_SHARE: f64 = 0.9;

/// The most share of the imported bodies' vertices whose images about the
/// plane lie on the imported bodies themselves: about a plane they are
/// symmetric about already, a mirror would add nothing.
const SELF_SHARE: f64 = 0.5;

/// The planes a mirror of bodies joined with its image may have been
/// about, best first: a mirror whose plane is a face of the body keeps no
/// plane in its own data (`plane` finds none), and the face itself is gone
/// from the stored bodies (the body and its image join across it). The
/// stored bodies are then symmetric about that plane, which lies half way
/// between their two ends along its normal. Each direction of a stored
/// planar face's normal gives such a plane; it is a mirror's when at least
/// [`MIRROR_SHARE`] of the stored vertices off it, reflected about it,
/// meet a stored vertex (within [`MIRROR_TOL`]), and of the imported
/// bodies' vertices at most [`SELF_SHARE`] meet an imported one (they are
/// not symmetric about it already) *(the private corpus: six double-ended
/// parts, an imported bar lengthened by extrusions, then mirrored about a
/// face half way along)*. The image mostly overlaps the body, so its own
/// vertices are mostly inside the joined body, not on it. Bodies in mm.
pub fn mirror_faces(
    imported: &[&mitcad_asm::brep::Body],
    stored: &[&mitcad_asm::brep::Body],
) -> Vec<MirrorFace> {
    use mitcad_asm::brep::Surface;
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let vertices = |bodies: &[&mitcad_asm::brep::Body]| {
        let mut v: Vec<[f64; 3]> = bodies
            .iter()
            .flat_map(|b| b.vertices.iter().map(|v| v.point))
            .collect();
        // By x, for the lookups.
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
        v
    };
    let (points, targets) = (vertices(imported), vertices(stored));
    if points.is_empty() || targets.is_empty() {
        return Vec::new();
    }
    let on = |set: &[[f64; 3]], p: [f64; 3]| {
        let from = set.partition_point(|q| q[0] < p[0] - MIRROR_TOL);
        set[from..]
            .iter()
            .take_while(|q| q[0] <= p[0] + MIRROR_TOL)
            .any(|q| {
                let d = sub(*q, p);
                dot(d, d).sqrt() <= MIRROR_TOL
            })
    };
    // The model's axes and the directions of the stored planar faces'
    // normals, each once: the face mirrored about may be gone, and with it
    // the only face of its direction (a bar rounded at both ends).
    let mut normals: Vec<[f64; 3]> = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for body in stored {
        for face in &body.faces {
            let Some(Surface::Plane { normal, .. }) = body.surfaces.get(face.surface) else {
                continue;
            };
            let len = dot(*normal, *normal).sqrt();
            if len < 1e-12 {
                continue;
            }
            let n = normal.map(|v| v / len);
            if !normals.iter().any(|m| dot(*m, n).abs() > 1.0 - 1e-9) {
                normals.push(n);
            }
        }
    }
    let k = points.len() as f64;
    let middle = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).sum::<f64>() / k);
    let mut out: Vec<MirrorFace> = Vec::new();
    for n in normals {
        // Half way between the stored bodies' ends along the normal.
        let along: Vec<f64> = targets.iter().map(|p| dot(*p, n)).collect();
        let lo = along.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let d = (lo + hi) / 2.0;
        let image = |p: &[f64; 3]| {
            let s = dot(*p, n) - d;
            (s, [0, 1, 2].map(|i| p[i] - 2.0 * s * n[i]))
        };
        let images = |set: &[[f64; 3]]| -> Vec<[f64; 3]> {
            set.iter()
                .map(image)
                .filter(|(s, _)| s.abs() > MIRROR_TOL)
                .map(|(_, q)| q)
                .collect()
        };
        let (stored_off, imported_off) = (images(&targets), images(&points));
        if stored_off.is_empty() || imported_off.is_empty() {
            continue;
        }
        let met = |set: &[[f64; 3]], of: &[[f64; 3]]| {
            of.iter().filter(|q| on(set, **q)).count() as f64 / of.len() as f64
        };
        let share = met(&targets, &stored_off);
        let own = met(&points, &imported_off);
        if share < MIRROR_SHARE || own > SELF_SHARE {
            continue;
        }
        let origin = n.map(|v| v * d);
        let s = dot(middle, n) - d;
        let point = [0, 1, 2].map(|i| middle[i] - s * n[i]);
        let m = |p: [f64; 3]| p.map(|v| v / 1000.0);
        out.push(MirrorFace {
            origin: m(origin),
            normal: n,
            point: m(point),
            share,
        });
    }
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}

/// The feature ids of the faces a mirror (`mirror`, its feature id) copied,
/// by the names of the stored faces it made (`ids`: per face, each name):
/// a copy's name is the mirror's header (`kind, id, stamp, 0`), its place,
/// then the original face's header with that face's feature id *(the
/// private corpus: motor mounts whose mirror's copied indices fall among
/// three features of unknown index; their copies' names give the copied
/// cut's id)*. A header is told by its stamp (a large number) and the 0
/// after it.
pub(crate) fn copied_by_names(ids: &[Vec<Vec<i64>>], mirror: u32) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for name in ids.iter().flatten() {
        if name.get(1) != Some(&i64::from(mirror)) {
            continue;
        }
        let headers: Vec<usize> = (0..name.len().saturating_sub(3))
            .filter(|&i| name[i + 2] > 1_000_000 && name[i + 3] == 0)
            .collect();
        // The copied face's own header only (later ones are its history).
        if let Some(&i) = headers.get(1)
            && let Ok(id) = u32::try_from(name[i + 1])
            && id != mirror
            && !out.contains(&id)
        {
            out.push(id);
        }
    }
    out
}

/// A feature before the mirror the copied indices may name: its place in
/// the stream's order, its own index where known, and what it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Candidate<T> {
    pub order: usize,
    pub index: Option<u32>,
    pub item: T,
}

/// The features the copied indices name, in the list's order: by their own
/// index, else by the order between known ones (see the module docs).
/// `known` are the own indices of nodes anywhere in the stream (their
/// order, index) that bound the others; `candidates` are the features
/// before the mirror. An error says what could not be told.
pub(crate) fn features<T: Copy>(
    seeds: &[u32],
    known: &[(usize, u32)],
    candidates: &[Candidate<T>],
) -> Result<Vec<T>, String> {
    let mut out: Vec<Option<T>> = vec![None; seeds.len()];
    let mut open: Vec<usize> = Vec::new();
    for (k, &s) in seeds.iter().enumerate() {
        match candidates.iter().find(|c| c.index == Some(s)) {
            Some(c) => out[k] = Some(c.item),
            None => open.push(k),
        }
    }
    // The open indices by the interval of known indices they fall in.
    let bounds = |s: u32| {
        let lo = known.iter().filter(|(_, i)| *i < s).map(|(o, _)| *o).max();
        let hi = known.iter().filter(|(_, i)| *i > s).map(|(o, _)| *o).min();
        (lo, hi)
    };
    // (the known places below and above, the open seeds between them)
    type Group = ((Option<usize>, Option<usize>), Vec<usize>);
    let mut groups: Vec<Group> = Vec::new();
    for k in open {
        let b = bounds(seeds[k]);
        match groups.iter_mut().find(|(g, _)| *g == b) {
            Some((_, ks)) => ks.push(k),
            None => groups.push((b, vec![k])),
        }
    }
    for ((lo, hi), mut ks) in groups {
        let between: Vec<&Candidate<T>> = candidates
            .iter()
            .filter(|c| {
                c.index.is_none()
                    && lo.is_none_or(|l| c.order > l)
                    && hi.is_none_or(|h| c.order < h)
            })
            .collect();
        if between.len() != ks.len() {
            return Err(format!(
                "{} of the features it copies could not be told among {} features",
                ks.len(),
                between.len()
            ));
        }
        ks.sort_by_key(|&k| seeds[k]);
        for (k, c) in ks.into_iter().zip(between) {
            out[k] = Some(c.item);
        }
    }
    out.into_iter()
        .map(|o| o.ok_or_else(|| "a feature it copies was not found".to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_asm::brep::{Body, Coedge, Curve, Edge, Face, Surface, Vertex};

    /// A box x from `x0` to `x1`, y 0 to 2, z 0 to 1 (mm): its eight
    /// corners and six planar faces; the face x = `x1` with its four
    /// corners as one loop (the others with none).
    fn bar(x0: f64, x1: f64) -> Body {
        let plane = |origin: [f64; 3], normal: [f64; 3]| Surface::Plane {
            origin,
            normal,
            u_dir: [0.0, 1.0, 0.0],
        };
        let face = |surface: usize, edges: Vec<usize>| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .into_iter()
                    .map(|edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let mut vertices = Vec::new();
        for x in [x0, x1] {
            for y in [0.0, 2.0] {
                for z in [0.0, 1.0] {
                    vertices.push(Vertex {
                        point: [x, y, z],
                        tolerance: 1e-6,
                    });
                }
            }
        }
        // The x1 end's corners: 4 (y 0, z 0), 5, 7, 6.
        let edge = |a: usize, b: usize| Edge {
            curve: 0,
            t: [0.0, 1.0],
            vertices: [a, b],
            tolerance: 1e-6,
        };
        Body {
            surfaces: vec![
                plane([x1, 0.0, 0.0], [1.0, 0.0, 0.0]),
                plane([x0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
                plane([0.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
                plane([0.0, 2.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                plane([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]),
            ],
            faces: vec![
                face(0, vec![0, 1, 2, 3]),
                face(1, Vec::new()),
                face(2, Vec::new()),
                face(3, Vec::new()),
                face(4, Vec::new()),
                face(5, Vec::new()),
            ],
            edges: vec![edge(4, 5), edge(5, 7), edge(7, 6), edge(6, 4)],
            curves: vec![Curve::Line {
                origin: [x1, 0.0, 0.0],
                dir: [0.0, 0.0, 1.0],
            }],
            vertices,
            ..Body::default()
        }
    }

    /// A bar x -10 to 0 mm imported, the stored bar x -10 to 10: mirrored
    /// about the plane x = 0 half way along the stored bar (about y = 1
    /// and z = 0.5 the imported bar is symmetric already); the point in it
    /// is the imported bar's middle moved into it (metres). The imported
    /// bar stored as it is: no mirror.
    #[test]
    fn a_mirror_s_face_by_its_image_on_the_stored_bodies() {
        let (half, whole) = (bar(-10.0, 0.0), bar(-10.0, 10.0));
        let faces = mirror_faces(&[&half], &[&whole]);
        assert_eq!(faces.len(), 1, "{faces:?}");
        let f = faces[0];
        assert_eq!(f.normal, [1.0, 0.0, 0.0]);
        assert!(f.origin[0].abs() < 1e-12);
        assert!((f.point[1] - 0.001).abs() < 1e-12 && (f.point[2] - 0.0005).abs() < 1e-12);
        assert!((f.share - 1.0).abs() < 1e-12);
        // Not mirrored: no face.
        assert!(mirror_faces(&[&half], &[&half]).is_empty());
    }

    /// A mirror (id 188) whose copies keep the copied faces' names: a cut's
    /// (184) and a hole's (170) after the mirror's header and place; a
    /// copy of a face the cut made from the base extrusion's (40) keeps
    /// that history after, which names no copied feature; other features'
    /// faces and the mirror's own new faces (no second header) name none.
    #[test]
    fn the_features_a_mirror_copied_by_its_faces_names() {
        let ids = vec![
            vec![vec![
                52,
                188,
                1_719_922_702,
                0,
                1,
                83,
                184,
                1_719_922_668,
                0,
                1,
                -1,
                0,
            ]],
            vec![vec![
                52,
                188,
                1_719_922_702,
                0,
                2,
                83,
                170,
                1_719_922_600,
                0,
                3,
            ]],
            vec![vec![
                52,
                188,
                1_719_922_702,
                0,
                3,
                83,
                184,
                1_719_922_668,
                0,
                2,
                52,
                40,
                1_719_920_000,
                0,
                5,
            ]],
            vec![vec![52, 184, 1_719_922_668, 0, 1]],
            vec![vec![52, 188, 1_719_922_702, 0, 4]],
        ];
        assert_eq!(copied_by_names(&ids, 188), [184, 170]);
        assert!(copied_by_names(&ids, 99).is_empty());
    }

    #[test]
    fn the_copied_list_and_the_plane() {
        let mut s = vec![0u8; 8];
        // Two features, then the empty list of the same class.
        s.extend([0x76, 0x80, 2, 0, 0xe2, 0x0f, 0x9b, 0x0f, 0x76, 0x80, 0, 0]);
        s.extend([1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0x76, 0x80, 0, 0]);
        s.extend([0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
        s.extend([0, 0, 0, 0, 0x88, 0x13, 0, 0]);
        s.extend([0u8; 8]);
        for v in [0.2, -0.2, 0.3, -0.3, 0.0, 0.0, 0.01, 0.0, 0.0, 1.0] {
            s.extend(f64::to_le_bytes(v));
        }
        let (list, end) = copied(&s, 0, s.len()).expect("the list");
        assert_eq!(list, [4066, 3995]);
        assert_eq!(end, 8 + 12);
        let (origin, normal) = plane(&s, end, s.len()).expect("the plane");
        assert_eq!(origin, [0.0, 0.0, 0.01]);
        assert_eq!(normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn own_index_and_features_by_order() {
        let mut s = vec![0u8; 4];
        s.extend([0x9b, 0x0f, 1, 0, 1, 0, 0, 0, 0x9b, 0x0f, 1, 0]);
        assert_eq!(own_index(&s, 0, s.len()), Some(3995));
        // A fillet's face records: class tag, its index, class tag, u16,
        // its feature id 603, then a stamp and a number.
        let mut f = vec![0u8; 3];
        for n in 0..3u8 {
            f.extend([0xe2, 0x80, 0x0f, 0x3d, 0x9d, 0x80, 0xa0, 0x00]);
            f.extend(603u32.to_le_bytes());
            f.extend([0xf4, 0x6c, 0x4a, 0x51, n, 0, 0, 0]);
        }
        // A record of another feature's face.
        f.extend([
            0xa4, 0x80, 0x00, 0x00, 0x9d, 0x80, 0xa0, 0x00, 0x37, 0, 0, 0, 0, 0, 0, 0,
        ]);
        assert_eq!(owner_index(&f, 0, f.len(), 603), Some(15631));
        assert_eq!(owner_index(&f, 0, f.len(), 604), None);
        // An extrusion of known index 100, a hole and a draft after it,
        // then the mirror (order 3) and an extrusion of index 300.
        let c = |order: usize, index: Option<u32>, item: char| Candidate { order, index, item };
        let candidates = [c(0, Some(100), 'e'), c(1, None, 'h'), c(2, None, 'd')];
        let known = [(0, 100), (4, 300)];
        assert_eq!(features(&[100], &known, &candidates), Ok(vec!['e']));
        assert_eq!(
            features(&[150, 120, 100], &known, &candidates),
            Ok(vec!['d', 'h', 'e'])
        );
        // One index between two unknown features: not told.
        assert!(features(&[120], &known, &candidates).is_err());
    }
}
