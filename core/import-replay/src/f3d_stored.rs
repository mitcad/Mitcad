// SPDX-License-Identifier: MIT
//! The `.f3d` file's stored bodies as the bridges' timeline import reads
//! them (`core/ffi-imports/src/f3d_import.rs`, which builds them with OCCT): what
//! tells a blob's bodies apart, which operations are an item's, which
//! history states the replay asks for first and which of their bodies are
//! healed while the file is read, and the design's mesh bodies. Here,
//! below the bridges, where the tests run (mitcad#4444).

use std::collections::HashSet;

use mitcad_dump::Dump;
use mitcad_f3d_file::F3dFile;

use crate::{MeshData, StoredMesh};

/// Faces, edges, vertices, the rounded sum of the vertices of a body and
/// the sum of their squared coordinates ([`body_key`]).
pub type BodyKey = (usize, usize, usize, [i64; 3], [i64; 3]);

/// What tells a body of a blob from the others: its numbers of faces,
/// edges and vertices, the sum of its vertices and the sum of their
/// squared coordinates (each coordinate rounded to 0.1 µm first, summed
/// as integers, so the order of the vertices does not matter).
///
/// The sum alone does not tell apart two bodies of the same topology and
/// height that are both symmetric about their origin in the plane
/// (mitcad#2556: the electronics packages of a board, a 1.1 by 0.6 mm
/// capacitor and a 1.7 by 0.95 mm resistor, both 0.6 mm high, have the
/// same counts and the vertex sum (0, 0, 16.8) mm), so the history blob of
/// one was linked to the other's component and their bodies swapped. The
/// squares tell their extents apart (9.05 against 23.44 mm² in x).
pub fn body_key(body: &mitcad_asm::brep::Body) -> BodyKey {
    let mut sum = [0.0; 3];
    let mut squares = [0i64; 3];
    for vertex in &body.vertices {
        for ((s, q), p) in sum.iter_mut().zip(squares.iter_mut()).zip(vertex.point) {
            *s += p;
            let r = (p * 1e4).round() as i64;
            *q = q.wrapping_add(r.wrapping_mul(r));
        }
    }
    (
        body.faces.len(),
        body.edges.len(),
        body.vertices.len(),
        sum.map(|s| (s * 1e4).round() as i64),
        squares,
    )
}

/// Whether an item changed its blob's bodies: its operation `result` did
/// (it is among `changed`), or one of the operations no item names between
/// the last one an earlier item named in the blob (`after`) and its own,
/// which are its own (mitcad#719: a pattern of holes whose copies are
/// operations of their own before its last, which changes nothing). The
/// operations before the first named one are the blob's own start, not
/// the item's: an item that failed in the file there stays one.
pub fn item_changed(changed: &HashSet<i64>, after: Option<i64>, result: i64) -> bool {
    changed.contains(&result)
        || after.is_some_and(|after| changed.iter().any(|&op| after < op && op < result))
}

/// The smallest body (faces) whose build reuses healed faces
/// (`mitcad::brep::kMinReuseFaces`): smaller ones have no base.
pub const REUSE_MIN_FACES: usize = 256;

/// The bases and heirs of variants (the bridges' `StoredFile::bases`),
/// each base and heir whatever the heir's own size, given each variant's
/// record, whether a variant of a state the replay asks for is large, and
/// each history blob's states (their variants, oldest state first, each
/// with whether the replay asks for it: the base comes from the nearest
/// such state before).
pub fn bases_of(
    records: &[usize],
    large: impl Fn(usize) -> bool,
    histories: &[Vec<(&[usize], bool)>],
) -> (Vec<Option<usize>>, Vec<Vec<usize>>) {
    let mut bases = vec![None; records.len()];
    let mut heirs = vec![Vec::new(); records.len()];
    for states in histories {
        // The nearest state before that the replay asks for.
        let mut anchor: Option<&[usize]> = None;
        for (k, &(after, asked)) in states.iter().enumerate() {
            if k > 0 {
                let before = states[k - 1].0;
                for &v in after {
                    // (A variant is in consecutive states only: one in the
                    // state before is not new here, nor in any earlier.)
                    if before.contains(&v) {
                        continue;
                    }
                    if let Some(&b) = anchor
                        .into_iter()
                        .flatten()
                        .find(|&&b| records[b] == records[v])
                        .filter(|&&b| large(b))
                    {
                        bases[v] = Some(b);
                        heirs[b].push(v);
                    }
                }
            }
            if asked {
                anchor = Some(after);
            }
        }
    }
    (bases, heirs)
}

/// How many history states after the one the replay asks for have their
/// bodies built ahead (of those it asks for by the timeline, the bridges'
/// `StoredFile::anchors`, mitcad#103).
pub const STATES_AHEAD: usize = 4;

/// The first `count` states the replay asks for by the timeline
/// (`anchors`), oldest first: those whose bodies its first item builds
/// ahead ([`STATES_AHEAD`] after the one it asks for).
pub fn first_asked(anchors: &[bool], count: usize) -> Vec<usize> {
    (0..anchors.len())
        .filter(|&s| anchors[s])
        .take(count)
        .collect()
}

/// The smallest body (faces) healed while the file is read (mitcad#245):
/// smaller ones take the replay little time.
pub const EARLY_MIN_FACES: usize = 1000;

/// Which of `variants` (of the states the replay asks for first) are healed
/// while the file is read (the bridges' `StoredFile::heal_first_asked`):
/// those of [`EARLY_MIN_FACES`] faces or more (`faces`) without a base
/// (`bases`, by variant) that are not healing already (`healing`), largest
/// first.
pub fn heal_while_reading(
    variants: &[usize],
    faces: impl Fn(usize) -> usize,
    bases: &[Option<usize>],
    healing: &[usize],
) -> Vec<usize> {
    let mut chosen: Vec<(usize, usize)> = variants
        .iter()
        .copied()
        .filter(|&v| bases.get(v).copied().flatten().is_none() && !healing.contains(&v))
        .map(|v| (v, faces(v)))
        .filter(|&(_, f)| f >= EARLY_MIN_FACES)
        .collect();
    chosen.sort_by_key(|&(v, f)| (std::cmp::Reverse(f), v));
    chosen.into_iter().map(|(v, _)| v).collect()
}

/// The design's mesh bodies (mitcad#1366): each mesh body record of the
/// design (`_f3d.mesh_bodies`) with its container's triangles placed in
/// millimetres, or why they could not be read; a container no record names
/// is not placed, and comes in as such a reason. A mesh body's earlier
/// container (`versions`, mitcad#2899: its triangles before a step stored
/// them grouped into faces, in the container the record names now) is that
/// body before the step, not a body of its own: it neither comes in nor
/// counts as unplaced, and the step's own report line says what it did.
pub fn read_meshes(doc: &F3dFile, dump: Option<&Dump>) -> Vec<StoredMesh> {
    let records: &[mitcad_dump::MeshBody] = dump
        .and_then(|d| d.f3d.as_ref())
        .and_then(|f| f.mesh_bodies.as_deref())
        .unwrap_or(&[]);
    let entries = doc.mesh_entries();
    fn base(entry: &str) -> &str {
        entry.rsplit('/').next().unwrap_or(entry)
    }
    let mut named = HashSet::new();
    // The bodies' earlier containers (mitcad#2899).
    for file in records
        .iter()
        .flat_map(|r| r.versions.iter().flatten())
        .filter_map(|v| v.file.as_deref())
    {
        if let Some(entry) = entries.iter().find(|e| base(e) == file) {
            named.insert(entry.clone());
        }
    }
    let mut out: Vec<StoredMesh> = records
        .iter()
        .map(|record| {
            let entry = record
                .file
                .as_deref()
                .and_then(|file| entries.iter().find(|e| base(e) == file));
            if let Some(entry) = entry {
                named.insert(entry.clone());
            }
            StoredMesh {
                source: record.file.clone().unwrap_or_else(|| {
                    format!("the mesh body of object {}", record.id.unwrap_or_default())
                }),
                feature: record.feature,
                component: record.component,
                name: record.name.clone().filter(|n| !n.trim().is_empty()),
                mesh: read_mesh(doc, record, entry.map(String::as_str)),
                id: record.id,
            }
        })
        .collect();
    out.extend(
        entries
            .iter()
            .filter(|e| !named.contains(*e))
            .map(|e| StoredMesh {
                source: base(e).to_owned(),
                feature: None,
                component: None,
                name: None,
                mesh: Err("no mesh body of the design places it".to_owned()),
                id: None,
            }),
    );
    out
}

/// One mesh body record's triangles, placed in millimetres.
fn read_mesh(
    doc: &F3dFile,
    record: &mitcad_dump::MeshBody,
    entry: Option<&str>,
) -> Result<MeshData, String> {
    if let Some(e) = &record.error {
        return Err(e.clone());
    }
    let entry = entry.ok_or_else(|| match &record.file {
        Some(file) => format!("the file has no container {file}"),
        None => "the design names no container for it".to_owned(),
    })?;
    let data = doc.read_large(entry).map_err(|e| format!("{entry}: {e}"))?;
    let container = mitcad_f3d_file::paramesh::parse(&data)?;
    if let Some(key) = &record.key
        && !container.has_property_text(key)
    {
        return Err(format!(
            "its container does not repeat the design's key {key}"
        ));
    }
    let placed = container.placed(record.transform.as_ref());
    Ok(MeshData {
        points: placed.points,
        triangles: placed.triangles,
    })
}

#[cfg(test)]
mod tests {
    //! In the bridges' crate, where they were first, these tests never ran
    //! (mitcad#4444); the import of the mesh bodies with OCCT is the C++
    //! bridge test `core.f3d_mesh_bodies` (core/tests/test_f3d_mesh_bodies.cpp).
    use super::*;

    /// Two bodies of the same topology and height, both symmetric about
    /// their origin in the plane, have the same vertex sum; the key tells
    /// them apart by their squared coordinates (mitcad#2556: a capacitor's
    /// and a resistor's package bodies, whose history blobs were linked to
    /// each other's components), and is the same for one body whatever the
    /// order of its vertices.
    #[test]
    fn the_body_key_tells_symmetric_bodies_of_one_height_apart() {
        fn block(x: f64, y: f64, height: f64) -> mitcad_asm::brep::Body {
            let mut body = mitcad_asm::brep::Body::default();
            for z in [0.0, height] {
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    body.vertices.push(mitcad_asm::brep::Vertex {
                        point: [sx * x / 2.0, sy * y / 2.0, z],
                        tolerance: 1e-6,
                    });
                }
            }
            body
        }
        let capacitor = block(1.1, 0.6, 0.6);
        let resistor = block(1.7, 0.95, 0.6);
        let (c, r) = (body_key(&capacitor), body_key(&resistor));
        // The counts and the vertex sum alone are the same.
        assert_eq!((c.0, c.1, c.2, c.3), (r.0, r.1, r.2, r.3));
        assert_ne!(c, r);
        let mut reordered = capacitor.clone();
        reordered.vertices.reverse();
        assert_eq!(body_key(&reordered), c);
        // Moved, it is another body.
        let mut moved = capacitor.clone();
        for vertex in &mut moved.vertices {
            vertex.point[0] += 2.0;
        }
        assert_ne!(body_key(&moved), c);
    }

    /// An item changed its blob where its operation did, or where the
    /// operations no item names since the last named one did (a pattern
    /// whose copies come before its last operation, mitcad#719); the
    /// operations before the blob's first named one are not an item's.
    #[test]
    fn an_item_changed_its_blob_by_its_own_operations() {
        // Operations 2 (the blob's start), 10 (named), 12, 13 (no item
        // names them) changed the bodies; 11 and 14 did not.
        let changed: HashSet<i64> = [2, 10, 12, 13].into();
        assert!(item_changed(&changed, None, 10));
        // An item that failed in the file after the blob's start.
        assert!(!item_changed(&changed, None, 11));
        // A pattern whose copies are 12 and 13, its own last 14.
        assert!(item_changed(&changed, Some(10), 14));
        // An item that failed in the file right after a named one.
        assert!(!item_changed(&changed, Some(10), 11));
    }

    /// A history like a path pattern's (mitcad#676): three small states
    /// the replay asks for, the copies' states it skips, the pattern's own
    /// state with a large body whose state before has no large body (no
    /// base), the next states' bodies based on it, and a large new body in
    /// a later state.
    struct Pattern {
        states: Vec<Vec<usize>>,
        anchors: Vec<bool>,
        records: Vec<usize>,
        faces: Vec<usize>,
    }

    fn pattern() -> Pattern {
        Pattern {
            // Global states (one blob): their variants.
            states: vec![
                vec![0],
                vec![1],
                vec![2],
                vec![3],
                vec![4],
                vec![5],
                vec![6],
                vec![7],
                vec![8],
                vec![8, 9],
            ],
            anchors: vec![
                true, true, true, false, false, false, true, true, true, true,
            ],
            records: vec![1, 1, 1, 1, 1, 1, 1, 1, 1, 2],
            faces: vec![12, 29, 37, 2_000, 2_100, 2_200, 8_191, 6_721, 6_723, 5_000],
        }
    }

    fn bases(p: &Pattern, upto: usize) -> Vec<Option<usize>> {
        let history: Vec<(&[usize], bool)> = p
            .states
            .iter()
            .zip(&p.anchors)
            .take(upto + 1)
            .map(|(s, &a)| (&s[..], a))
            .collect();
        bases_of(&p.records, |v| p.faces[v] >= REUSE_MIN_FACES, &[history]).0
    }

    #[test]
    fn the_first_states_asked_for_skip_those_between() {
        let p = pattern();
        assert_eq!(
            first_asked(&p.anchors, STATES_AHEAD + 1),
            vec![0, 1, 2, 6, 7]
        );
        assert_eq!(first_asked(&p.anchors, 2), vec![0, 1]);
        assert_eq!(first_asked(&[false, false], 3), Vec::<usize>::new());
    }

    #[test]
    fn the_bases_of_the_first_states_come_from_those_states_alone() {
        // As the whole history gives them: a base is in an earlier state.
        let p = pattern();
        let first = first_asked(&p.anchors, STATES_AHEAD + 1);
        let last = *first.last().unwrap();
        let (some, all) = (bases(&p, last), bases(&p, p.states.len() - 1));
        for v in first.iter().flat_map(|&s| p.states[s].iter().copied()) {
            assert_eq!(some[v], all[v], "variant {v}");
        }
        // The pattern's state has no base (37 faces before it), the next
        // state's body has the pattern's as its base.
        assert_eq!(all[6], None);
        assert_eq!(all[7], Some(6));
    }

    #[test]
    fn a_pattern_s_large_state_is_healed_while_the_file_is_read() {
        let p = pattern();
        let first = first_asked(&p.anchors, STATES_AHEAD + 1);
        let variants: Vec<usize> = first
            .iter()
            .flat_map(|&s| p.states[s].iter().copied())
            .collect();
        let bases = bases(&p, *first.last().unwrap());
        let faces = |v: usize| p.faces[v];
        // Not the small bodies, not the one with a base, not the later
        // state's (not among the first asked for).
        assert_eq!(heal_while_reading(&variants, faces, &bases, &[]), vec![6]);
        // Not one healing already (a blob's oldest state's).
        assert!(heal_while_reading(&variants, faces, &bases, &[6]).is_empty());
        // Largest first.
        let no_bases = vec![None; p.faces.len()];
        assert_eq!(
            heal_while_reading(&[3, 4, 5, 6, 7], faces, &no_bases, &[]),
            vec![6, 7, 5, 4, 3]
        );
    }

    /// A mesh body's earlier container (mitcad#2899: its triangles before a
    /// step stored them grouped into faces) is that body before the step:
    /// it does not come in as a mesh of its own and is not reported as a
    /// container no record places.
    #[test]
    fn a_mesh_body_s_earlier_container_is_not_reported_unplaced() {
        use mitcad_f3d::testmeshes as t;
        let doc = F3dFile::from_bytes(t::mesh_file()).unwrap();
        let design = mitcad_f3d_design::decode_streams(&doc, "test").unwrap();
        let mut dump = design.dump.unwrap();
        let body = &mut dump
            .f3d
            .as_mut()
            .and_then(|f| f.mesh_bodies.as_mut())
            .unwrap()[0];
        body.steps = Some(vec![99]);
        body.versions = Some(vec![mitcad_dump::MeshVersion {
            item: Some(99),
            file: Some(t::STRAY_FILE.to_owned()),
            ..mitcad_dump::MeshVersion::default()
        }]);
        let meshes = read_meshes(&doc, Some(&dump));
        assert_eq!(meshes.len(), 1, "{meshes:?}");
        assert_eq!(meshes[0].source, t::MESH_FILE);
        assert!(meshes[0].mesh.is_ok());
    }

    /// A design's mesh body (mitcad#1366, `mitcad_f3d::testmeshes`): its
    /// container's triangles placed in millimetres, with its item, its
    /// component, its name and its record (which its physical material and
    /// appearance name it by, mitcad#1376); a container no record names is
    /// reported. (The reading half of the bridges' test of the import,
    /// which the C++ bridge test `core.f3d_mesh_bodies` does with OCCT.)
    #[test]
    fn a_mesh_body_s_container_is_read_with_its_placement() {
        use mitcad_f3d::testmeshes as t;
        let doc = F3dFile::from_bytes(t::mesh_file()).unwrap();
        let design = mitcad_f3d_design::decode_streams(&doc, "test").unwrap();
        let meshes = read_meshes(&doc, design.dump.as_ref());
        assert_eq!(meshes.len(), 2);
        let first = &meshes[0];
        assert_eq!(
            (first.feature, first.component),
            (Some(t::MESH_ITEM), Some(t::ROOT_COMPONENT))
        );
        assert_eq!(first.name.as_deref(), Some(t::MESH_NAME));
        assert_eq!(first.id, Some(t::MESH_BODY_RECORD));
        let mesh = first.mesh.as_ref().unwrap();
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
        assert!(near(mesh.points[0], [20.0, 0.0, 0.0]));
        assert!(near(mesh.points[1], [21.0, 0.0, 0.0]));
        assert_eq!(mesh.triangles.len(), 4);
        assert_eq!(meshes[1].source, t::STRAY_FILE);
        assert!(meshes[1].mesh.as_ref().unwrap_err().contains("places it"));
    }
}
