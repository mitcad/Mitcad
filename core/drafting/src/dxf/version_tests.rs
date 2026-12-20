// SPDX-License-Identifier: MIT
//! The version written chosen (mitcad#5131): a drawing read as R2018
//! written in each version from R2000 to R2018 and read back, with that
//! version's `$ACADVER`, its entities and its tables; what the version has
//! no form for left out or written in one it has, and counted; the
//! drawing's own version unchanged. Its text in the version's encoding, a
//! block alone and a drawing with constraints in each version, and the 2D
//! corpora (`MITCAD_DXF2D_CORPUS`, `MITCAD_DWG2D_CORPUS`) written in each.
//! With `MITCAD_DXF_PROBE_DIR` set, each file written is kept there
//! (`5131/<version>/`) for a strict reader's probe.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::annotation_tests::FILE as ANNOTATION_FILE;
use super::constraint_tests::{constrained, constraints_of};
use super::fidelity_tests::KEPT;
use super::tests::{dxf, dxf_files};
use super::write_tests::{hatch, text};
use super::{
    DxfVersion, LeftOut, WriteOptions, in_version, nearest_index, read, version, write_block_in,
    write_bytes,
};
use crate::entity::{Color, Entity, EntityKind, Gradient, HatchEdge, Line, Transparency};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

const LEADER: Handle = Handle(0xA1);
const MLEADER: Handle = Handle(0xA2);
const TABLE: Handle = Handle(0xA3);

/// Options writing in a version.
fn options(v: DxfVersion) -> WriteOptions {
    WriteOptions {
        version: Some(v),
        ..WriteOptions::default()
    }
}

/// Keeps a file written for a strict reader's probe, when asked.
fn probe(bytes: &[u8], name: &str, v: DxfVersion) {
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = PathBuf::from(dir).join("5131").join(v.name());
        std::fs::create_dir_all(&dir).unwrap();
        let name = name.replace(['/', '\\'], "_");
        std::fs::write(dir.join(format!("{name}.dxf")), bytes).unwrap();
    }
}

/// A drawing read from an R2018 file with a leader, a multileader and a
/// table, then given a line in a true color, half transparent, a
/// gradient fill and the layer `0` in a true color, transparent: (the
/// drawing, the line, the fill).
fn drawing() -> (Drafting, Handle, Handle) {
    let file = format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1032|9|$INSUNITS|70|4|0|ENDSEC\n{ANNOTATION_FILE}"
    );
    let mut d = read(&dxf(&file)).unwrap().drafting;
    let mut common = d.new_common();
    common.color = Color::Rgb([10, 200, 30]);
    common.transparency = Transparency::Alpha(128);
    let line = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [40.0, 0.0],
            }),
        )
        .unwrap();
    let corners = [[0.0, 20.0], [10.0, 20.0], [10.0, 30.0], [0.0, 30.0]];
    let edges = (0..4)
        .map(|i| HatchEdge::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    let mut fill = hatch(edges);
    if let EntityKind::Hatch(h) = &mut fill {
        h.gradient = Some(Gradient {
            name: "LINEAR".to_string(),
            angle: 0.0,
            shift: 0.0,
            one_color: false,
            tint: 0.0,
            colors: vec![Color::Rgb([255, 0, 0]), Color::Index(5)],
        });
    }
    let common = d.new_common();
    let fill = d.add(&SpaceId::Model, common, fill).unwrap();
    let layer0 = d.tables.layers.by_name("0").unwrap().handle;
    let layer = d.tables_mut().layers.get_mut(layer0).unwrap();
    layer.color = Color::Rgb([200, 100, 0]);
    layer.alpha = Some(100);
    (d, line, fill)
}

/// An entity of the model space.
fn entity(d: &Drafting, h: Handle) -> Option<Entity> {
    d.model.get(h).map(|e| (**e).clone())
}

/// A layer as it is compared: its name, color, transparency and flags (a
/// layer written gets the default plot style).
fn layers(d: &Drafting) -> Vec<(String, Color, Option<u8>, bool, bool, bool)> {
    d.tables
        .layers
        .iter()
        .map(|l| (l.name.clone(), l.color, l.alpha, l.off, l.frozen, l.locked))
        .collect()
}

#[test]
fn versions_are_named_as_the_sketch_export_names_them() {
    let names: Vec<&str> = DxfVersion::ALL.iter().map(|v| v.name()).collect();
    assert_eq!(
        names,
        ["r2000", "r2004", "r2007", "r2010", "r2013", "r2018"]
    );
    let codes: Vec<&str> = DxfVersion::ALL.iter().map(|v| v.code()).collect();
    assert_eq!(
        codes,
        ["AC1015", "AC1018", "AC1021", "AC1024", "AC1027", "AC1032"]
    );
    for v in DxfVersion::ALL {
        assert_eq!(DxfVersion::named(v.name()), Some(v));
        assert_eq!(DxfVersion::named(&v.name().to_uppercase()), Some(v));
        assert_eq!(DxfVersion::named(v.code()), Some(v));
        assert_eq!(DxfVersion::of_code(v.code()), Some(v));
    }
    for other in ["r12", "r14", "AC1009", "2018", ""] {
        assert_eq!(DxfVersion::named(other), None, "{other}");
    }
}

/// A drawing read as R2018 written in each version and read back: the
/// version's `$ACADVER`, the entities each version has as they were (a
/// multileader from R2007, a table from R2004), the tables; true colors
/// and gradients from R2004, transparency from R2010; the drawing itself
/// unchanged.
#[test]
fn a_drawing_read_as_r2018_is_written_in_every_version() {
    let (d, line, fill) = drawing();
    assert_eq!(version(&d), "AC1032");
    let before = d.clone();
    for v in DxfVersion::ALL {
        let bytes = write_bytes(&d, &options(v));
        probe(&bytes, "annotations", v);
        let back = read(&bytes)
            .unwrap_or_else(|e| panic!("{v:?}: {e}\n{}", String::from_utf8_lossy(&bytes)));
        let b = &back.drafting;
        assert_eq!(version(b), v.code(), "{v:?}");
        assert!(back.defects.is_empty(), "{v:?}: {:?}", back.defects);
        // The entities: the leader in every version, the multileader and
        // the table where the version has them.
        assert_eq!(entity(b, LEADER), entity(&d, LEADER), "{v:?}");
        assert_eq!(
            entity(b, MLEADER).is_some(),
            v >= DxfVersion::R2007,
            "{v:?}"
        );
        assert_eq!(entity(b, TABLE).is_some(), v >= DxfVersion::R2004, "{v:?}");
        if v >= DxfVersion::R2007 {
            assert_eq!(entity(b, MLEADER), entity(&d, MLEADER), "{v:?}");
        }
        let written = entity(b, line).expect("the line");
        assert_eq!(written.kind, entity(&d, line).unwrap().kind, "{v:?}");
        let color = if v >= DxfVersion::R2004 {
            Color::Rgb([10, 200, 30])
        } else {
            Color::Index(nearest_index([10, 200, 30]))
        };
        assert_eq!(written.common.color, color, "{v:?}");
        let alpha = if v >= DxfVersion::R2010 {
            Transparency::Alpha(128)
        } else {
            Transparency::ByLayer
        };
        assert_eq!(written.common.transparency, alpha, "{v:?}");
        let filled = entity(b, fill).expect("the fill");
        let EntityKind::Hatch(h) = &filled.kind else {
            panic!("{v:?}: {:?}", filled.kind);
        };
        if v >= DxfVersion::R2004 {
            assert_eq!(
                h.gradient.as_ref().map(|g| g.colors.len()),
                Some(2),
                "{v:?}"
            );
            // The gradient's groups in the order a strict reader takes
            // them ("expected group code 460").
            let text = String::from_utf8_lossy(&bytes);
            let codes: Vec<&str> = text.lines().step_by(2).map(str::trim).collect();
            let at = |code: &str| codes.iter().position(|c| *c == code);
            let order = [
                "450", "451", "460", "461", "452", "462", "453", "463", "470",
            ]
            .map(at);
            assert!(order.iter().all(Option::is_some), "{v:?}: {order:?}");
            assert!(order.is_sorted(), "{v:?}: {order:?}");
        } else {
            assert!(h.gradient.is_none() && h.solid, "{v:?}");
            assert_eq!(h.pattern, "SOLID");
            assert_eq!(filled.common.color, Color::Index(1), "{v:?}");
        }
        // The tables: the layers as the version has them, the styles as
        // they were.
        let (formed, _) = in_version(&d, v.code());
        assert_eq!(layers(b), layers(&formed), "{v:?}");
        let names = |d: &Drafting| -> (Vec<String>, Vec<String>) {
            (
                d.tables
                    .text_styles
                    .iter()
                    .map(|s| s.name.clone())
                    .collect(),
                d.tables.dim_styles.iter().map(|s| s.name.clone()).collect(),
            )
        };
        assert_eq!(names(b), names(&d), "{v:?}");
    }
    // Written in every version, the drawing is as it was: its own version
    // and everything in it.
    assert_eq!(d, before);
    assert_eq!(version(&d), "AC1032");
}

/// A true color written as the nearest index color, the lowest of equally
/// near ones.
#[test]
fn a_true_color_is_written_as_the_nearest_index_color() {
    assert_eq!(nearest_index([255, 0, 0]), 1);
    assert_eq!(nearest_index([250, 5, 0]), 1);
    assert_eq!(nearest_index([0, 0, 255]), 5);
    assert_eq!(nearest_index([255, 255, 255]), 7);
    assert_eq!(nearest_index([128, 128, 128]), 8);
}

/// What a version has no form for is counted, and the notes say it in
/// words: everything in R2000, the multileader (written as leaders) and
/// the transparency in R2004, the transparency in R2007, nothing from
/// R2010.
#[test]
fn what_a_version_lacks_is_counted_in_notes() {
    let (d, _, _) = drawing();
    let (formed, left) = in_version(&d, "AC1015");
    assert_eq!(
        left.entities,
        BTreeMap::from([("ACAD_TABLE".to_string(), 1)])
    );
    assert_eq!(left.entities_left_out(), 1);
    assert_eq!(left.multileaders_as_leaders, 1);
    assert_eq!(left.entity_transparencies, 1);
    assert_eq!(left.layer_transparencies, 1);
    // The line's, the fill's first and the layer's.
    assert_eq!(left.true_colors, 3);
    assert_eq!(left.gradients, 1);
    assert_eq!(
        left.notes("AC1015"),
        [
            "1 table left out: a DXF file of R2000 has none",
            "1 multileader written as leaders: a DXF file of R2000 has none",
            "the transparency of 1 entity left out: a DXF file of R2000 has none",
            "the transparency of 1 layer left out: a DXF file of R2000 has none",
            "3 true colors written as the nearest index color: a DXF file of R2000 has none",
            "1 gradient fill written as a solid fill: a DXF file of R2000 has none",
        ]
    );
    assert!(formed.model.get(MLEADER).is_none());
    assert!(formed.model.get(TABLE).is_none());
    // R2007: the transparency alone.
    let (_, left) = in_version(&d, "AC1021");
    assert_eq!(
        left.notes("AC1021"),
        [
            "the transparency of 1 entity left out: a DXF file of R2007 has none",
            "the transparency of 1 layer left out: a DXF file of R2007 has none",
        ]
    );
    // R2004: the multileader too, written as leaders.
    let (_, left) = in_version(&d, "AC1018");
    assert!(left.entities.is_empty(), "{:?}", left.entities);
    assert_eq!(left.multileaders_as_leaders, 1);
    // R2010 on: nothing, the drawing itself.
    for code in ["AC1024", "AC1027", "AC1032"] {
        let (formed, left) = in_version(&d, code);
        assert_eq!(left, LeftOut::default(), "{code}");
        assert!(left.is_empty() && left.notes(code).is_empty(), "{code}");
        assert!(matches!(formed, std::borrow::Cow::Borrowed(_)), "{code}");
    }
}

/// A drawing written without a version is written in its own, nothing
/// left out, as before (mitcad#4748).
#[test]
fn without_a_version_a_drawing_is_written_in_its_own() {
    let (d, line, _) = drawing();
    let back = read(&write_bytes(&d, &WriteOptions::default())).unwrap();
    assert_eq!(version(&back.drafting), "AC1032");
    assert!(back.drafting.model.get(MLEADER).is_some());
    assert_eq!(entity(&back.drafting, line), entity(&d, line));
}

/// A written file's groups: (code, value).
fn groups(bytes: &[u8]) -> Vec<(i32, String)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let (pairs, _) = lines.as_chunks::<2>();
    pairs
        .iter()
        .map(|[code, value]| {
            (
                code.trim().parse().expect("a group code"),
                value.trim().to_string(),
            )
        })
        .collect()
}

/// Text in the version's encoding: Windows-1252 before R2007, UTF-8 from
/// it; the classes' instance counts from R2004.
#[test]
fn text_and_classes_take_the_version_s_layout() {
    let (mut d, _, _) = drawing();
    let common = d.new_common();
    d.add(&SpaceId::Model, common, text([0.0, 50.0], "Ø 20"))
        .unwrap();
    for v in DxfVersion::ALL {
        let bytes = write_bytes(&d, &options(v));
        let utf8 = bytes.windows(2).any(|w| w == [0xC3, 0x98]);
        let cp1252 = bytes.contains(&0xD8);
        assert_eq!(utf8, v >= DxfVersion::R2007, "{v:?}");
        assert_eq!(cp1252, v < DxfVersion::R2007, "{v:?}");
        let groups = groups(&bytes);
        let at = groups
            .iter()
            .position(|g| g.0 == 9 && g.1 == "$ACADVER")
            .expect("$ACADVER");
        assert_eq!(groups[at + 1], (1, v.code().to_string()), "{v:?}");
        // The CLASSES section's groups.
        let start = groups
            .iter()
            .position(|g| g.0 == 2 && g.1 == "CLASSES")
            .expect("the classes");
        let end = start
            + groups[start..]
                .iter()
                .position(|g| g.0 == 0 && g.1 == "ENDSEC")
                .expect("their end");
        let classes = &groups[start..end];
        assert!(classes.iter().any(|g| g.0 == 0 && g.1 == "CLASS"), "{v:?}");
        assert_eq!(
            classes.iter().any(|g| g.0 == 91),
            v >= DxfVersion::R2004,
            "{v:?}"
        );
        // No true color, gradient or transparency where the version has
        // none.
        let has = |code: i32| groups.iter().any(|g| g.0 == code);
        assert_eq!(has(420), v >= DxfVersion::R2004, "{v:?}");
        assert_eq!(has(450), v >= DxfVersion::R2004, "{v:?}");
        assert_eq!(has(440), v >= DxfVersion::R2010, "{v:?}");
    }
}

/// A block written alone in a version.
#[test]
fn a_block_is_written_alone_in_a_version() {
    let first = read(&dxf(KEPT)).unwrap();
    let mark = first.drafting.tables.blocks.by_name("Mark").unwrap().handle;
    for v in DxfVersion::ALL {
        let (bytes, left) = write_block_in(&first.drafting, mark, Some(v)).unwrap();
        assert!(left.is_empty(), "{v:?}");
        let back = read(&bytes).unwrap();
        assert_eq!(version(&back.drafting), v.code(), "{v:?}");
        let kinds: Vec<&str> = back
            .drafting
            .model
            .iter()
            .map(|e| e.kind.dxf_type())
            .collect();
        assert_eq!(kinds, ["CIRCLE"], "{v:?}");
    }
    // Without a version, the drawing's own.
    let (bytes, _) = write_block_in(&first.drafting, mark, None).unwrap();
    assert_eq!(
        version(&read(&bytes).unwrap().drafting),
        version(&first.drafting)
    );
}

/// A drawing with MitCad's constraints (mitcad#5117), read as R2018,
/// written in each version: its constraints read back as they were.
#[test]
fn a_drawing_with_constraints_is_written_in_every_version() {
    let d = constrained("AC1032");
    for v in DxfVersion::ALL {
        let bytes = write_bytes(&d, &options(v));
        probe(&bytes, "constraints", v);
        let back = read(&bytes).unwrap();
        assert_eq!(version(&back.drafting), v.code(), "{v:?}");
        assert_eq!(constraints_of(&back.drafting), constraints_of(&d), "{v:?}");
    }
}

/// An entity count per space and block, by DXF type.
fn counts(d: &Drafting) -> BTreeMap<String, usize> {
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    let mut add = |space: &str, e: &Entity| {
        *out.entry(format!("{space} {}", e.kind.dxf_name()))
            .or_default() += 1;
    };
    for e in d.model.iter() {
        add("model", e);
    }
    for (key, store) in &d.papers {
        for e in store.iter() {
            add(key, e);
        }
    }
    for b in d.tables.blocks.iter() {
        for e in b.entities.iter() {
            add(&b.name, e);
        }
    }
    out
}

/// The `.dwg` files under a folder, as paths relative to it.
fn dwg_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dwg"))
            {
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((relative, path));
            }
        }
    }
    out.sort();
    out
}

/// The 2D corpora's drawings (`MITCAD_DXF2D_CORPUS`, `MITCAD_DWG2D_CORPUS`)
/// written in each version and read back: the version's `$ACADVER` and
/// the entities of the drawing in its form, in each space and block. A
/// file that does not read is the reader's corpus tests' to list. Skipped
/// when neither variable is set.
#[test]
fn the_2d_corpora_are_written_in_every_version() {
    let mut files: Vec<(String, PathBuf, bool)> = Vec::new();
    if let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") {
        let root = PathBuf::from(root);
        files.extend(dxf_files(&root).into_iter().map(|(n, p)| (n, p, false)));
    }
    // Several folders, separated as in `PATH` (mitcad#5130).
    if let Some(roots) = std::env::var_os("MITCAD_DWG2D_CORPUS") {
        for root in std::env::split_paths(&roots) {
            files.extend(dwg_files(&root).into_iter().map(|(n, p)| (n, p, true)));
        }
    }
    if files.is_empty() {
        eprintln!("MITCAD_DXF2D_CORPUS and MITCAD_DWG2D_CORPUS are not set: skipped");
        return;
    }
    let mut failures = Vec::new();
    for (name, path, dwg) in &files {
        let first = if *dwg {
            crate::dwg::read_file(path).map(|r| r.dxf.drafting)
        } else {
            super::read_file(path).map(|r| r.drafting)
        };
        let Ok(d) = first else {
            continue;
        };
        for v in DxfVersion::ALL {
            let (formed, left) = in_version(&d, v.code());
            let bytes = write_bytes(&d, &options(v));
            probe(&bytes, name, v);
            match read(&bytes) {
                Ok(back) => {
                    if version(&back.drafting) != v.code() {
                        failures.push(format!("{name} {v:?}: {}", version(&back.drafting)));
                    }
                    let (a, b) = (counts(&formed), counts(&back.drafting));
                    if a != b {
                        failures.push(format!("{name} {v:?}: written {a:?}, read back {b:?}"));
                    }
                    if !left.is_empty() {
                        eprintln!("{name} {v:?}: {}", left.notes(v.code()).join("; "));
                    }
                }
                Err(e) => failures.push(format!("{name} {v:?}: not read back: {e}")),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
