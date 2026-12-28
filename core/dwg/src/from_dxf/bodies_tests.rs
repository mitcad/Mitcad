// SPDX-License-Identifier: MIT
//! The 3D entities of a mixed drawing back in its own file (mitcad#6601):
//! unchanged byte for byte, in every version, a body in the data storage
//! too, at their places in their blocks; and what cannot go back so left
//! out, counted and said.

use mitcad_dxf::Pair;

use super::belongings_tests::{missing, objects_of};
use super::tests::object;
use super::*;
use crate::bodies::{Body, MESH};
use crate::sample2d::{self, handles};
use crate::to_dxf::convert_with_bodies;
use crate::to_dxf::frame::entity_common;

fn options(v: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(v),
        time: Some(1_800_000_000.0),
    }
}

/// The mixed test drawing's groups and 3D entities.
fn mixed(v: Version) -> (Vec<Pair>, Bodies) {
    let (first, bodies) = convert_with_bodies(&sample2d::drawing_with_bodies(v, false)).unwrap();
    assert_eq!(first.failed, 0, "{v}: {:?}", first.warnings);
    (first.pairs, bodies)
}

/// An entity's own data: its bits after the common data (with how many
/// they are) and its handles with their codes.
#[derive(Debug, PartialEq)]
struct OwnData {
    bits: (Vec<u8>, usize),
    handles: Vec<(u8, u64)>,
}

fn own_data(file: &[u8], handle: u64) -> OwnData {
    object(file, handle, |o| {
        entity_common(o).unwrap();
        // Before R2004 its links may be others, which are its frame's.
        OwnData {
            bits: o.rest_bits(),
            handles: o.rest_handles(),
        }
    })
}

/// The 3D entities' handles in the mixed drawing: the bare solid, the
/// solid, the face, the mesh and its parts.
fn all_handles() -> Vec<u64> {
    let mut out = vec![
        handles::BARE_SOLID,
        handles::SOLID,
        handles::FACE,
        handles::MESH,
    ];
    out.extend(handles::MESH_PARTS);
    out
}

/// What the file names and does not have. In R2000 the mesh's end keeps the
/// bit its bytes had, that the next handle is the entity after it: there is
/// none after an end.
fn dangling(bytes: &[u8]) -> Vec<String> {
    let end = format!("SEQEND {:X}: next ", handles::MESH_PARTS[2]);
    let mut out = missing(bytes);
    out.retain(|m| !m.starts_with(&end));
    out
}

/// Each 3D entity goes back into a file of its version as it was stored:
/// from R2004 on byte for byte, in R2000 with its own data the same and
/// the links of its place; the solid's body from R2013 on in the data
/// storage; at their places among the 2D entities; with the solid's
/// extension dictionary. Nothing names an object the file does not have.
#[test]
fn the_3d_entities_go_back_unchanged_in_every_version() {
    for v in VERSIONS {
        let file = sample2d::drawing_with_bodies(v, false);
        let (first, bodies) = convert_with_bodies(&file).unwrap();
        let there: Vec<u64> = bodies.entities.keys().copied().collect();
        assert_eq!(there, all_handles(), "{v}");
        assert!(bodies.unreadable.is_empty(), "{v}");
        let solid = &bodies.entities[&handles::SOLID];
        let stored = (v >= Version::R2013).then(sample2d::solid_body);
        assert_eq!(solid.storage, stored, "{v}");
        assert!(solid.needs.contains(&handles::LAYER_WALLS), "{v}");

        let written = write_with_bodies(&first.pairs, &options(v), &bodies).unwrap();
        let none: BTreeMap<String, usize> = BTreeMap::new();
        assert_eq!(written.bodies_left_out, none, "{v}: {:?}", written.warnings);
        // The 2D content is what it is without them.
        let mut plain = write(&convert_2d(&file), &options(v)).unwrap();
        // There the solid's extension dictionary belongs to nothing.
        assert_eq!(plain.left_out.remove("DICTIONARY"), Some(1), "{v}");
        assert_eq!(written.left_out, plain.left_out, "{v}");
        assert_eq!(dangling(&written.bytes), [""; 0], "{v}");

        let (again, back) = convert_with_bodies(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        assert_eq!(again.three_d, first.three_d, "{v}");
        if v >= Version::R2004 {
            assert_eq!(back.entities.len(), bodies.entities.len(), "{v}");
            for (h, body) in &bodies.entities {
                assert!(back.entities[h] == *body, "{v}: {h:X} is not as it was");
            }
        }
        for h in all_handles() {
            assert_eq!(
                own_data(&written.bytes, h),
                own_data(&file, h),
                "{v}: {h:X}"
            );
        }
        assert_eq!(back.entities[&handles::SOLID].storage, stored, "{v}");
        let xdic = objects_of(&written.bytes).contains(&handles::SOLID_XDIC);
        assert!(xdic, "{v}: its extension dictionary");
        // Written again from what was read: the same file.
        let twice = write_with_bodies(&again.pairs, &options(v), &back).unwrap();
        let (_, twice) = convert_with_bodies(&twice.bytes).unwrap();
        assert!(twice == back, "{v}: not the same again");
    }
}

/// The groups of a file without its 3D entities.
fn convert_2d(file: &[u8]) -> Vec<Pair> {
    let pairs = crate::to_dxf::convert(file).unwrap().pairs;
    assert!(!pairs.iter().any(|p| p.code == 0 && p.value == RECORD));
    pairs
}

/// The 3D entities stand in the block's list where they were: the mesh
/// first, the solid after the line, the face at the end of its block.
#[test]
fn the_3d_entities_keep_their_places() {
    for v in VERSIONS.into_iter().filter(|v| *v >= Version::R2004) {
        let (pairs, bodies) = mixed(v);
        let written = write_with_bodies(&pairs, &options(v), &bodies).unwrap();
        let owned = |record: u64| -> Vec<u64> {
            object(&written.bytes, record, |o| {
                crate::to_dxf::frame::object_common(o).unwrap();
                // After the reference's block and its `BLOCK`.
                o.rest_handles().into_iter().skip(2).map(|x| x.1).collect()
            })
        };
        let model = owned(handles::MODEL);
        let first = [
            handles::MESH,
            handles::LINE,
            handles::SOLID,
            handles::CIRCLE,
        ];
        assert_eq!(model[..4], first, "{v}");
        assert_eq!(
            owned(handles::BOLT)[..3],
            [0x21, 0x22, handles::FACE],
            "{v}"
        );
    }
}

/// Without their bytes, or in a file of another version, the 3D entities
/// are left out, each counted by its kind (a mesh once, with its parts) and
/// said, with what the solid owned; the file reads and names none of them.
#[test]
fn they_go_into_no_other_version() {
    let kinds = |solids: usize| -> BTreeMap<String, usize> {
        [("3DFACE", 1), ("3DSOLID", solids), (MESH, 1)]
            .into_iter()
            .map(|(kind, n)| (kind.to_string(), n))
            .collect()
    };
    let (pairs, bodies) = mixed(Version::R2010);
    for v in [Version::R2007, Version::R2013] {
        let to = Options {
            kept_version: Some(Version::R2010),
            ..options(v)
        };
        let written = write_with_bodies(&pairs, &to, &bodies).unwrap();
        assert_eq!(written.bodies_left_out, kinds(2), "{v}");
        // The solid's extension dictionary is no loss of its own.
        assert!(!written.left_out.contains_key("DICTIONARY"), "{v}");
        let said = |w: &String| w.starts_with("3DSOLID left out: ");
        assert!(written.warnings.iter().any(said), "{v}");
        assert_eq!(dangling(&written.bytes), [""; 0], "{v}");
        let has = objects_of(&written.bytes);
        assert!(!has.contains(&handles::SOLID_XDIC), "{v}");
        assert!(all_handles().iter().all(|h| !has.contains(h)), "{v}");
    }
    // The records alone: the parts of a mesh are records too.
    let written = write(&pairs, &options(Version::R2010)).unwrap();
    let n: usize = written.bodies_left_out.values().sum();
    assert_eq!(n, all_handles().len());
}

/// An entity that cannot go back unchanged is left out, counted and said;
/// the others go back: a solid whose body is not in the data storage, one
/// whose layer the drawing has no longer, one whose block is gone, a mesh
/// of which a vertex does not read, and what could not be read at all. What
/// the solid owns is not counted beside it.
#[test]
fn what_cannot_go_back_unchanged_is_left_out() {
    let left = |v: Version, pairs: &[Pair], bodies: &Bodies| {
        let written = write_with_bodies(pairs, &options(v), bodies).unwrap();
        assert_eq!(dangling(&written.bytes), [""; 0], "{v}");
        let own = written.left_out.contains_key("DICTIONARY");
        assert!(!own, "{v}: {:?}", written.left_out);
        let has = objects_of(&written.bytes);
        let gone: Vec<u64> = all_handles()
            .into_iter()
            .filter(|h| !has.contains(h))
            .collect();
        (written.bodies_left_out, gone)
    };
    let one = |kind: &str| BTreeMap::from([(kind.to_string(), 1)]);
    for v in [Version::R2013, Version::R2018] {
        let (first, bodies) = convert_with_bodies(&sample2d::drawing_with_bodies(v, true)).unwrap();
        let got = left(v, &first.pairs, &bodies);
        assert_eq!(got, (one("3DSOLID"), vec![handles::SOLID]), "{v}");
    }
    for v in VERSIONS {
        let (pairs, bodies) = mixed(v);
        // Its layer `Walls`.
        let layer = format!("{:X}", handles::LAYER_WALLS);
        let no_layer = without_record(&pairs, "LAYER", &layer);
        let got = left(v, &no_layer, &bodies);
        assert_eq!(got, (one("3DSOLID"), vec![handles::SOLID]), "{v}");
        // The face's block.
        let mut elsewhere: Vec<Pair> = pairs.iter().map(copy).collect();
        let face = format!("{:X}", handles::FACE);
        let at = elsewhere
            .iter()
            .position(|p| p.code == 5 && p.value == face)
            .unwrap();
        let owner = elsewhere[at..].iter_mut().find(|p| p.code == 330).unwrap();
        owner.value = "7F1".to_string();
        let got = left(v, &elsewhere, &bodies);
        assert_eq!(got, (one("3DFACE"), vec![handles::FACE]), "{v}");
        // A vertex of the mesh.
        let mut torn = bodies.clone();
        let vertex: &mut Body = torn.entities.get_mut(&handles::MESH_PARTS[0]).unwrap();
        vertex.bytes.truncate(3);
        let mut mesh = vec![handles::MESH];
        mesh.extend(handles::MESH_PARTS);
        assert_eq!(left(v, &pairs, &torn), (one(MESH), mesh), "{v}");
        // What did not read.
        let mut unread = bodies.clone();
        unread.unreadable.insert("BODY".to_string(), 1);
        assert_eq!(left(v, &pairs, &unread), (one("BODY"), Vec::new()), "{v}");
    }
}

fn copy(p: &Pair) -> Pair {
    Pair {
        code: p.code,
        value: p.value.clone(),
        line: p.line,
    }
}

/// The groups without the record of a kind and handle.
fn without_record(pairs: &[Pair], kind: &str, handle: &str) -> Vec<Pair> {
    let mut out = Vec::new();
    let mut gone = 0;
    let mut k = 0;
    while k < pairs.len() {
        let end = pairs[k + 1..]
            .iter()
            .position(|p| p.code == 0)
            .map_or(pairs.len(), |p| k + 1 + p);
        let its = pairs[k..end].iter().find(|p| p.code == 5);
        if pairs[k].value == kind && its.is_some_and(|p| p.value == handle) {
            gone += 1;
        } else {
            out.extend(pairs[k..end].iter().map(copy));
        }
        k = end;
    }
    assert_eq!(gone, 1, "{kind} {handle}");
    out
}

/// The format's own drawings with 3D content (the smallest of each version
/// in `MITCAD_DWG_SAMPLES`; skipped when it is unset): read and written
/// back, every 3D entity is byte for byte as it was. Kept for a strict
/// reader as `4877/sample-bodies-<version>`.
#[test]
fn the_samples_3d_entities_go_back_unchanged() {
    let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
        eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
        return;
    };
    let mut files: Vec<(u64, std::path::PathBuf)> = Vec::new();
    for folder in ["a", "g"] {
        let folder = std::path::Path::new(&root).join(folder);
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "dwg") {
                files.push((entry.metadata().map_or(0, |m| m.len()), path));
            }
        }
    }
    files.sort();
    let mut done: Vec<Version> = Vec::new();
    for (_, path) in files {
        let file = std::fs::read(&path).unwrap();
        let v = file.get(..6).and_then(|b| std::str::from_utf8(b).ok());
        let Some(v) = v.and_then(Version::from_id) else {
            continue;
        };
        if v < Version::R2004 || done.contains(&v) {
            continue;
        }
        let (first, bodies) = convert_with_bodies(&file).unwrap();
        if bodies.entities.is_empty() {
            continue;
        }
        done.push(v);
        let written = write_with_bodies(&first.pairs, &options(v), &bodies).unwrap();
        super::probe_file_tests::keep("sample-bodies", v, &written.bytes);
        let left = &written.bodies_left_out;
        assert!(left.is_empty(), "{v}: {left:?}: {:?}", written.warnings);
        let (again, back) = convert_with_bodies(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        assert_eq!(again.three_d, first.three_d, "{v}");
        for (h, body) in &bodies.entities {
            let got = &back.entities[h];
            assert!(got.storage == body.storage, "{v}: {h:X}'s body");
            // Its frame may have lost a reactor that is gone.
            let same =
                got.bytes == body.bytes || own_data(&written.bytes, *h) == own_data(&file, *h);
            assert!(same, "{v}: {h:X} ({}) is not as it was", body.kind);
        }
    }
    assert!(!done.is_empty(), "no sample drawing has 3D content");
}
