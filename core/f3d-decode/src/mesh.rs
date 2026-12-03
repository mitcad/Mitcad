// SPDX-License-Identifier: MIT
//! The design's mesh bodies (mitcad#1366): which container holds each one,
//! the timeline item and the component it belongs to, its placement and
//! its name. The containers themselves are `mitcad_f3d_file::paramesh`.
//!
//! Three records join a container to its body:
//!
//! - an entry-name record ([`MESH_ENTRY`]): a reference to the GUID record
//!   and the container's entry name, `ParaMeshGeometry.<uuid>.paramesh`
//!   (`str16`);
//! - a GUID record ([`MESH_GUID`]): the GUID (`u32 36` and ASCII) that the
//!   container's registry repeats, and a reference back to the entry-name
//!   record;
//! - the mesh body ([`MESH_BODY`], class version 7): after its prologue
//!   (22 bytes after the object header in the format description and the
//!   older files, offset 41 behind a 19-byte header; 26 bytes in newer
//!   files, mitcad#2899, the prologue ending in a reference either way),
//!   its two placements, each a flag byte, `1` for none (the
//!   container's coordinates are the design's centimetres), `0` followed
//!   by a row-major 4×4 `f64` matrix from the container's coordinates to
//!   centimetres; then two presentation envelopes (a GUID, the physical
//!   material library's GUID, an empty display name `u32 0` and a preset
//!   name, as the appearances' names: the physical material and the
//!   appearance it brings, read by `mitcad_f3d_design::appearance`,
//!   mitcad#1376) with the body's name between them where it has one;
//!   and references to its
//!   timeline item ([`MESH_FEATURE`]), its body holder ([`BLOB_HOLDER`],
//!   whose component is the body's, as for B-rep blobs) and its GUID
//!   record. A record without its placements stored is 256 bytes shorter
//!   than one with both, the flags `1 1` standing for the two matrices: the
//!   corpus's records are such, the format description's with matrices.
//!
//! Timeline steps after the one that made a mesh body can work on it
//! ([`mesh_steps`], mitcad#2899): a step names the body through a selection
//! record whose first reference is the body (or names the body or its GUID
//! record itself). A step that stores a new version of the body's
//! triangles (one that groups them into faces) gives the body a new
//! container, which the body's record names from then on, and names the
//! earlier container's GUID record beside the body's: that earlier
//! container (created before the body's record, the new one after the
//! step) is the body as it was before the step, placed as the body is; no
//! mesh body record names it.
//!
//! A step on one mesh body that refers to a move's transform object
//! ([`MOVE_DATA`]: after its root part and zeros `u32 5`, then a flag byte
//! and for `0` a row-major 4×4 matrix in centimetres, for `1` none, the
//! identity) moved the body by that rigid motion ([`MeshBodyEntry::moves`],
//! mitcad#2899): it stores no new container, and the body record's
//! placement is the body's after it (in the reported design, the placement
//! is the container's millimetres scaled to centimetres followed by the
//! step's matrix, within 1.5e-9: the scale is stored as a 32-bit 0.1).

use std::collections::{HashMap, HashSet};

use super::classes::{
    BLOB_HOLDER, COMPONENT, MESH_BODY, MESH_ENTRY, MESH_FEATURE, MESH_GUID, MESH_WRAPPER, MOVE_DATA,
};
use super::stream::{Segment, f64s_at, header_end, str16_at, text_at, u32_at};

/// The physical-material library the presentation envelopes name.
const MATERIAL_LIBRARY: &str = "C1EEA57C-3F56-45FC-B8CB-A9EC46A9994C";

/// How far after the object header a mesh body record's placements start
/// (mitcad#2899): 22 bytes in the format description and the older files,
/// 26 in newer ones, whose prologue has four bytes more before the
/// reference it ends with. Reading the newer records 22 bytes in read the
/// placements four bytes early, two different runs of bytes that were
/// then refused as two placements that differ.
const PROLOGUES: [usize; 2] = [22, 26];

/// How far after a selection record's header its first reference (the
/// entity it selects) is looked for.
const SELECTION_WINDOW: usize = 32;

/// A row-major 4×4 matrix.
pub type Matrix = [[f64; 4]; 4];

/// One mesh body of the design.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshBodyEntry {
    /// The mesh body record.
    pub id: u64,
    /// The container's entry name (`ParaMeshGeometry.<uuid>.paramesh`).
    pub file: Option<String>,
    /// The GUID the container repeats (lower case).
    pub key: Option<String>,
    /// The timeline item that made it (its object id).
    pub feature: Option<u64>,
    /// Its body holder (`CD57BC48`).
    pub holder: Option<u64>,
    /// The component that holds it (its object id).
    pub component: Option<u64>,
    /// Its name, where it has one.
    pub name: Option<String>,
    /// From the container's coordinates to the design's centimetres,
    /// row-major; `None` the identity.
    pub transform: Option<[[f64; 4]; 4]>,
    /// Why its placement is not read (it is then not to be placed).
    pub error: Option<String>,
    /// Its GUID record (the one that joins its container).
    pub guid_record: Option<u64>,
    /// The timeline items after [`Self::feature`] that take it as an
    /// input, in timeline order ([`mesh_steps`], mitcad#2899).
    pub steps: Vec<u64>,
    /// Its earlier containers, before steps that stored a new version of
    /// its triangles ([`mesh_steps`]).
    pub versions: Vec<MeshVersion>,
    /// The steps that moved it, in timeline order ([`mesh_steps`]): its
    /// [`Self::transform`] is where it stands after all of them.
    pub moves: Vec<MeshMove>,
}

/// A step that moved a mesh body (mitcad#2899): a step on that one body
/// whose transform object ([`MOVE_DATA`], a move's) stores a rigid motion.
/// The mesh body record's placement is the body's after the motion; the
/// motion is the same matrix as the rotation and offset the placement
/// gained.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshMove {
    /// The step (its object id).
    pub item: u64,
    /// The motion, row-major, the translation in centimetres.
    pub transform: Matrix,
}

/// An earlier container of a mesh body (mitcad#2899): the body's triangles
/// before a timeline step stored a new version of them (grouped into
/// faces), placed as the body is; the body's record names the newer
/// container, and no record names this one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshVersion {
    /// The step that stored the newer version (its object id).
    pub item: u64,
    /// The container's entry name (`ParaMeshGeometry.<uuid>.paramesh`).
    pub file: Option<String>,
    /// The GUID the container repeats (lower case).
    pub key: Option<String>,
}

/// Each mesh GUID record's container entry name and GUID.
fn guid_records(seg: &Segment) -> (HashMap<u64, String>, HashMap<u64, String>) {
    // Each GUID record's container entry name.
    let mut file_of: HashMap<u64, String> = HashMap::new();
    for o in seg.objects_of(MESH_ENTRY) {
        let d = seg.data(o);
        let start = header_end(d).unwrap_or(0);
        for (_, r) in seg.refs_in(d, start, seg.main_end(o)) {
            if seg.guid_of(r.id) == Some(MESH_GUID)
                && let Some((name, _)) = str16_at(d, r.end)
                && name.ends_with(".paramesh")
            {
                file_of.entry(r.id).or_insert(name);
                break;
            }
        }
    }
    // Each GUID record's GUID.
    let key_of: HashMap<u64, String> = seg
        .objects_of(MESH_GUID)
        .filter_map(|o| {
            let d = seg.data(o);
            let start = header_end(d).unwrap_or(0);
            let end = seg.main_end(o).min(d.len());
            (start..end.saturating_sub(40))
                .find(|&p| u32_at(d, p) == Some(36) && is_guid(&d[p + 4..p + 40]))
                .map(|p| {
                    (
                        o.id,
                        String::from_utf8_lossy(&d[p + 4..p + 40]).to_lowercase(),
                    )
                })
        })
        .collect();
    (file_of, key_of)
}

/// The mesh bodies of a design segment, in stream order.
pub fn mesh_bodies(seg: &Segment) -> Vec<MeshBodyEntry> {
    let (file_of, key_of) = guid_records(seg);
    seg.objects_of(MESH_BODY)
        .map(|o| {
            let d = seg.data(o);
            let end = seg.main_end(o).min(d.len());
            let start = header_end(d).unwrap_or(0);
            let mut body = MeshBodyEntry {
                id: o.id,
                ..MeshBodyEntry::default()
            };
            let mut guid = None;
            for (_, r) in seg.refs_in(d, start, end) {
                match seg.guid_of(r.id) {
                    Some(MESH_FEATURE) => {
                        body.feature.get_or_insert(r.id);
                    }
                    Some(BLOB_HOLDER) => {
                        body.holder.get_or_insert(r.id);
                    }
                    Some(MESH_GUID) => {
                        guid.get_or_insert(r.id);
                    }
                    _ => {}
                }
            }
            if let Some(g) = guid {
                body.file = file_of.get(&g).cloned();
                body.key = key_of.get(&g).cloned();
                body.guid_record = Some(g);
            }
            // The holder's component, as a B-rep blob's (`decode::decode`).
            body.component = body.holder.and_then(|h| {
                seg.ref_ids(seg.data_of(h))
                    .into_iter()
                    .rev()
                    .find(|&r| seg.guid_of(r) == Some(COMPONENT))
            });
            match placement(d, start, seg.version(o)) {
                Ok((transform, after)) => {
                    body.transform = transform;
                    body.name = name_between_envelopes(d, after, end);
                }
                Err(e) => body.error = Some(e),
            }
            body
        })
        .collect()
}

/// The steps on the mesh bodies (mitcad#2899): each timeline item of
/// `items` (object ids, in timeline order) other than a body's own
/// [`MeshBodyEntry::feature`] that names a body, its GUID record, or a
/// selection record whose first reference is the body, is one of the body's
/// [`MeshBodyEntry::steps`]; a GUID record such an item names that no body
/// names is the body's container before the item (a
/// [`MeshBodyEntry::versions`] entry), where the item works on that one
/// body alone; so is the motion of a move's transform object the item
/// refers to (a [`MeshBodyEntry::moves`] entry, [`move_transform`]).
pub fn mesh_steps(seg: &Segment, bodies: &mut [MeshBodyEntry], items: &[u64]) {
    if bodies.is_empty() {
        return;
    }
    let (file_of, key_of) = guid_records(seg);
    let body_at: HashMap<u64, usize> = bodies.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
    let guid_at: HashMap<u64, usize> = bodies
        .iter()
        .enumerate()
        .filter_map(|(i, b)| b.guid_record.map(|g| (g, i)))
        .collect();
    let item_set: HashSet<u64> = items.iter().copied().collect();
    // The body a selection record selects: its first reference.
    let selected = |id: u64| -> Option<usize> {
        let o = seg.object(id)?;
        let d = seg.data(o);
        let start = header_end(d).unwrap_or(0);
        let end = seg.main_end(o).min(start + SELECTION_WINDOW);
        let (_, first) = seg.refs_in(d, start, end).into_iter().next()?;
        body_at.get(&first.id).copied()
    };
    for &item in items {
        let Some(o) = seg.object(item) else {
            continue;
        };
        let d = seg.data(o);
        let start = header_end(d).unwrap_or(0);
        let mut on: Vec<usize> = Vec::new();
        let mut earlier: Vec<u64> = Vec::new();
        // The motion of a move's transform object it refers to.
        let mut motion: Option<Matrix> = None;
        for (_, r) in seg.refs_in(d, start, seg.main_end(o)) {
            let body = match seg.guid_of(r.id) {
                Some(MESH_GUID) => match guid_at.get(&r.id) {
                    Some(&b) => Some(b),
                    None => {
                        if !earlier.contains(&r.id) {
                            earlier.push(r.id);
                        }
                        None
                    }
                },
                Some(MESH_BODY) => body_at.get(&r.id).copied(),
                Some(MESH_ENTRY | MESH_WRAPPER) => None,
                Some(MOVE_DATA) => {
                    if motion.is_none() {
                        motion = move_transform(seg, r.id);
                    }
                    None
                }
                _ if r.id != item && !item_set.contains(&r.id) => selected(r.id),
                _ => None,
            };
            if let Some(b) = body
                && !on.contains(&b)
            {
                on.push(b);
            }
        }
        on.retain(|&b| bodies[b].feature != Some(item));
        for &b in &on {
            if !bodies[b].steps.contains(&item) {
                bodies[b].steps.push(item);
            }
        }
        if let [b] = on[..] {
            for g in earlier {
                bodies[b].versions.push(MeshVersion {
                    item,
                    file: file_of.get(&g).cloned(),
                    key: key_of.get(&g).cloned(),
                });
            }
            if let Some(transform) = motion {
                bodies[b].moves.push(MeshMove { item, transform });
            }
        }
    }
}

/// The identity matrix.
const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// The rigid motion a move's transform object ([`MOVE_DATA`]) stores
/// (mitcad#2899): after its root part and the zeros that follow it, `u32
/// 5`, a flag byte and, for `0`, the row-major 4×4 matrix (the translation
/// in centimetres); the flag `1` stores none, the identity. `None` for
/// another layout and for a matrix that is not a rotation and a
/// translation.
fn move_transform(seg: &Segment, id: u64) -> Option<Matrix> {
    let d = seg.data_of(id);
    let root = seg.root_part(d)?;
    let zeros = d.get(root.end..)?.iter().take_while(|&&b| b == 0).count();
    let p = root.end + zeros;
    if u32_at(d, p)? != 5 {
        return None;
    }
    match d.get(p + 4)? {
        1 => Some(IDENTITY),
        0 => {
            let v = f64s_at(d, p + 5, 16)?;
            let m: Matrix =
                [0, 1, 2, 3].map(|r| [v[4 * r], v[4 * r + 1], v[4 * r + 2], v[4 * r + 3]]);
            is_rigid(&m).then_some(m)
        }
        _ => None,
    }
}

/// Whether a row-major 4×4 matrix is a rotation and a translation: finite,
/// the last row `0 0 0 1`, the rotation's rows orthonormal and right-handed.
fn is_rigid(m: &Matrix) -> bool {
    let dot = |a: usize, b: usize| (0..3).map(|k| m[a][k] * m[b][k]).sum::<f64>();
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    m.iter().flatten().all(|v| v.is_finite())
        && m[3] == [0.0, 0.0, 0.0, 1.0]
        && (0..3).all(|i| (0..3).all(|j| (dot(i, j) - f64::from(u8::from(i == j))).abs() < 1e-9))
        && det > 0.0
}

/// The placement of a mesh body record whose object header ends at `start`
/// and the offset after the placements: read after each known prologue
/// ([`PROLOGUES`]), first where the prologue ends in a reference (a marker
/// byte `1`, the id and two zero bytes), and taken where both placements
/// read, agree and are affine; else why the first did not.
fn placement(
    d: &[u8],
    start: usize,
    version: Option<u32>,
) -> Result<(Option<Matrix>, usize), String> {
    if version != Some(7) {
        return Err(format!(
            "the placement of a mesh body of class version {} is not read",
            version.map_or("?".to_owned(), |v| v.to_string())
        ));
    }
    let mut at: Vec<usize> = PROLOGUES.iter().map(|n| start + n).collect();
    at.sort_by_key(|&p| !ends_with_reference(d, p));
    let mut first_error = None;
    for p in at {
        match placements_at(d, p) {
            Ok(found) => return Ok(found),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| "the mesh body ends before its placement".to_owned()))
}

/// Whether the 11 bytes before `p` have a reference's shape: the marker
/// `1`, an id and two zero bytes.
fn ends_with_reference(d: &[u8], p: usize) -> bool {
    p >= 11 && d.get(p - 11) == Some(&1) && d.get(p - 2..p) == Some(&[0u8, 0][..])
}

/// The two placements at `p` (flag byte and matrix each), when they read,
/// agree and are affine, and the offset after them.
fn placements_at(d: &[u8], at: usize) -> Result<(Option<Matrix>, usize), String> {
    let mut p = at;
    let mut found: Vec<Option<Matrix>> = Vec::new();
    for _ in 0..2 {
        match d.get(p) {
            Some(1) => {
                found.push(None);
                p += 1;
            }
            Some(0) => {
                let v = f64s_at(d, p + 1, 16).ok_or("the mesh body ends in its placement")?;
                found.push(Some(
                    [0, 1, 2, 3].map(|r| [v[4 * r], v[4 * r + 1], v[4 * r + 2], v[4 * r + 3]]),
                ));
                p += 1 + 128;
            }
            Some(b) => return Err(format!("the mesh body's placement flag {b} is not known")),
            None => return Err("the mesh body ends before its placement".to_owned()),
        }
    }
    if found[0] != found[1] {
        return Err("the mesh body's two placements differ".to_owned());
    }
    if let Some(m) = found[0] {
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        if m.iter().flatten().any(|v| !v.is_finite())
            || m[3] != [0.0, 0.0, 0.0, 1.0]
            || det.abs() < 1e-12
        {
            return Err("the mesh body's placement is not an affine transform".to_owned());
        }
    }
    Ok((found[0], p))
}

/// The body's name: the one text between the presentation envelopes' preset
/// name and the second envelope's GUID, where there is one.
fn name_between_envelopes(d: &[u8], start: usize, end: usize) -> Option<String> {
    let mut texts: Vec<String> = Vec::new();
    let mut p = start;
    while p + 4 < end {
        match text_at(d, p) {
            Some((s, e)) if e <= end => {
                texts.push(s);
                p = e;
            }
            _ => p += 1,
        }
    }
    let libraries: Vec<usize> = texts
        .iter()
        .enumerate()
        .filter(|(_, t)| t.eq_ignore_ascii_case(MATERIAL_LIBRARY))
        .map(|(i, _)| i)
        .collect();
    let [first, second, ..] = libraries[..] else {
        return None;
    };
    // Between the first preset name (after the first library) and the
    // second envelope's GUID (before the second library).
    match texts.get(first + 2..second.checked_sub(1)?)? {
        [name] => Some(name.clone()),
        _ => None,
    }
}

/// `8-4-4-4-12` hex digits.
fn is_guid(b: &[u8]) -> bool {
    b.len() == 36
        && b.iter().enumerate().all(|(i, &c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}
