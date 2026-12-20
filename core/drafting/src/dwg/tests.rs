// SPDX-License-Identifier: MIT
//! The `.dwg` read (mitcad#4752): the 2D test drawing of `mitcad-dwg` in
//! every version, and the 2D DWG corpus.

use std::path::{Path, PathBuf};

use mitcad_dwg::sample2d;

use super::*;
use crate::entity::EntityKind;
use crate::kinds::MLeaderContent;

fn kinds(read: &DwgRead) -> Vec<&'static str> {
    read.dxf
        .drafting
        .model
        .iter()
        .map(|e| e.kind.dxf_type())
        .collect()
}

#[test]
fn the_2d_drawing_reads_in_every_version() {
    for v in Version::ALL {
        let read = read(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(read.version, v);
        assert_eq!(read.failed, 0, "{v}: {:?}", read.warnings);
        assert!(read.dxf.defects.is_empty(), "{v}: {:?}", read.dxf.defects);
        let kinds = kinds(&read);
        for kind in [
            "LINE",
            "CIRCLE",
            "ARC",
            "LWPOLYLINE",
            "TEXT",
            "MTEXT",
            "INSERT",
            "HATCH",
            "DIMENSION",
            "ELLIPSE",
            "SPLINE",
            "ARC_DIMENSION",
            "MULTILEADER",
            "ACAD_TABLE",
        ] {
            assert!(kinds.contains(&kind), "{v}: no {kind} in {kinds:?}");
        }
        assert!(!kinds.contains(&"3DSOLID"), "{v}");

        // The tables: the layer that is off and locked, the block.
        let tables = &read.dxf.drafting.tables;
        let walls = tables.layers.by_name("Walls").expect("the layer Walls");
        assert!(walls.off && walls.locked, "{v}");
        assert!(tables.blocks.by_name("Bolt").is_some(), "{v}");
        assert!(tables.linetypes.by_name("Dashed").is_some(), "{v}");

        // The reference keeps its attribute.
        let insert = read
            .dxf
            .drafting
            .model
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::Insert(i) => Some(i.clone()),
                _ => None,
            })
            .expect("the block reference");
        assert_eq!(insert.attributes.len(), 1, "{v}");
        assert_eq!(insert.attributes[0].tag, "SIZE", "{v}");
        assert_eq!(insert.attributes[0].text, "M8", "{v}");

        // The layout as a sheet: its name, paper and viewports.
        let layout = read
            .dxf
            .layouts
            .iter()
            .find(|l| l.name == "Layout1")
            .unwrap_or_else(|| panic!("{v}: no Layout1 in {:?}", read.dxf.layouts));
        let paper = layout.paper.expect("the layout's paper");
        assert!((paper.width - 297.0).abs() < 1e-9, "{v}");
        assert!((paper.height - 210.0).abs() < 1e-9, "{v}");
        let space = &read.dxf.drafting.papers[&layout.key];
        let viewports = space
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Viewport(_)))
            .count();
        assert_eq!(viewports, 2, "{v}");
        assert!(space.iter().any(|e| e.kind.dxf_type() == "LINE"), "{v}");

        // What the 2D read leaves or draws otherwise.
        assert_eq!(read.three_d.get("3DSOLID"), Some(&1), "{v}");
        assert_eq!(read.flattened, 1, "{v}");
        assert_eq!(read.proxies, 1, "{v}");
        assert_eq!(read.kept.get("MITCADDATA"), Some(&1), "{v}");
        // The proxy's graphics drawn: a line and a circle.
        let drawn: Vec<usize> = read
            .dxf
            .drafting
            .model
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Unknown(raw) => Some(crate::proxy::curves(raw).len()),
                _ => None,
            })
            .filter(|n| *n > 0)
            .collect();
        assert_eq!(drawn, vec![2], "{v}");
        assert!(read.not_drawn.is_empty(), "{v}: {:?}", read.not_drawn);
    }
}

/// The dimension style table: the style `ISO-25` by its name with its
/// sizes, decimals, text placement, zeros, separator and text style, in
/// every version.
#[test]
fn the_dimension_style_table_reads_in_every_version() {
    for v in Version::ALL {
        let read = read(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let tables = &read.dxf.drafting.tables;
        let iso = tables
            .dim_styles
            .by_name("ISO-25")
            .unwrap_or_else(|| panic!("{v}: no ISO-25"));
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(close(iso.scale, 1.0), "{v}: {}", iso.scale);
        assert!(close(iso.arrow_size, 2.5), "{v}: {}", iso.arrow_size);
        assert!(close(iso.extension_offset, 0.625), "{v}");
        assert!(close(iso.baseline_spacing, 3.75), "{v}");
        assert!(close(iso.extension_beyond, 1.25), "{v}");
        assert!(close(iso.text_height, 3.5), "{v}");
        assert!(close(iso.center_mark, 2.5), "{v}");
        assert!(close(iso.text_gap, 0.625), "{v}");
        assert_eq!(iso.decimals, 2, "{v}");
        assert_eq!(iso.text_above, 1, "{v}");
        assert_eq!(iso.zeros, 8, "{v}");
        // The decimal separator came with R2000.
        let separator = if v >= Version::R2000 { ',' } else { '.' };
        assert_eq!(iso.decimal_separator, separator, "{v}");
        let standard = tables.text_styles.by_name("Standard").expect("Standard");
        assert_eq!(iso.text_style, standard.handle, "{v}");
    }
}

/// The arc length dimension, the multileader and its style, the table and
/// its style as MitCad's own objects, in every version (a table's cells
/// as typed values in R2007 and in a table content from R2010, a table
/// style's cell styles from R2010).
#[test]
fn annotations_of_classes_read_in_every_version() {
    for v in Version::ALL {
        let read = read(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let model = &read.dxf.drafting.model;
        let tables = &read.dxf.drafting.tables;
        let arc = model
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::ArcDimension(a) => Some(a.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{v}: no arc length dimension"));
        assert!(!arc.partial, "{v}");
        assert!((arc.end_angle - std::f64::consts::PI).abs() < 1e-12, "{v}");

        let notes = tables
            .mleader_styles
            .by_name("Notes")
            .unwrap_or_else(|| panic!("{v}: no multileader style Notes"));
        assert!((notes.text_height - 3.5).abs() < 1e-12, "{v}");
        assert!((notes.dogleg_length - 8.0).abs() < 1e-12, "{v}");
        let ml = model
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::MLeader(m) => Some(m.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{v}: no multileader"));
        assert_eq!(ml.style, notes.handle, "{v}");
        assert_eq!(ml.leaders.len(), 1, "{v}");
        assert_eq!(
            ml.leaders[0].lines,
            vec![vec![[140.0, 0.0], [148.0, 10.0]]],
            "{v}"
        );
        match &ml.content {
            MLeaderContent::Text { text, .. } => assert_eq!(text, "Note", "{v}"),
            other => panic!("{v}: {other:?}"),
        }

        let parts = tables
            .table_styles
            .by_name("Parts list")
            .unwrap_or_else(|| panic!("{v}: no table style Parts list"));
        let heights: Vec<f64> = parts.cells.iter().map(|c| c.text_height).collect();
        assert_eq!(heights, vec![4.5, 6.0, 4.5], "{v}");
        assert!((parts.horizontal_margin - 1.5).abs() < 1e-12, "{v}");
        let standard = tables.text_styles.by_name("Standard").expect("Standard");
        assert!(
            parts.cells.iter().all(|c| c.text_style == standard.handle),
            "{v}"
        );
        let table = model
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::Table(t) => Some(t.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{v}: no table"));
        assert_eq!(table.row_heights, vec![8.0, 8.0], "{v}");
        assert_eq!(table.column_widths, vec![20.0, 30.0], "{v}");
        let texts: Vec<&str> = table.cells.iter().map(|c| c.text.as_str()).collect();
        // From R2007 the last cell is a field's, with its field's text.
        let last = if v >= Version::R2007 { "$378.00" } else { "B2" };
        assert_eq!(texts, vec!["A1", "B1", "A2", last], "{v}");
        assert!(table.block.is_some(), "{v}");
        assert_eq!(table.style, parts.handle, "{v}");
    }
}

#[test]
fn the_notes_say_what_is_drawn_otherwise() {
    let read = read(&sample2d::drawing(Version::R2018)).unwrap();
    assert_eq!(
        read.notes(),
        vec![
            "1 item is shown only by the drawing's stored graphics (read only)".to_string(),
            "1 item lifted off the drawing's plane drawn flat".to_string(),
            "1 3D item left to the 3D import".to_string(),
        ]
    );
}

#[test]
fn a_file_that_is_no_drawing_is_refused() {
    assert!(read(b"0\nSECTION\n").is_err());
    assert!(read_file("no such drawing.dwg").is_err());
}

/// The `.dwg` files under a folder, sorted, as paths relative to it with
/// `/` between folders.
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
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((relative, path));
            }
        }
    }
    out.sort();
    out
}

/// The 2D DWG corpus (`mitcad_testfiles/dwg-2d/` and the real drawings
/// of `mitcad_testfiles/dwg/samples/`, read where they are, mitcad#5130;
/// `MITCAD_DWG2D_CORPUS`, folders separated as in `PATH`): each file's
/// entities read, refused and left are reported; a file that does not
/// read, has objects that do not read or defective entities must be
/// listed in its folder's `known.txt` (`<file>: <its defect>`, the file's
/// path in the folder), and a listed file must still have one. Skipped
/// when the variable is unset.
#[test]
fn the_dwg_2d_corpus_reads() {
    let Some(roots) = std::env::var_os("MITCAD_DWG2D_CORPUS") else {
        eprintln!("MITCAD_DWG2D_CORPUS is not set: the 2D DWG corpus is skipped");
        return;
    };
    let mut failures = Vec::new();
    for root in std::env::split_paths(&roots) {
        let files = dwg_files(&root);
        assert!(!files.is_empty(), "no .dwg files under {}", root.display());
        corpus_folder(&root, &files, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// One folder of the 2D DWG corpus, its `known.txt` beside its files.
fn corpus_folder(root: &Path, files: &[(String, PathBuf)], failures: &mut Vec<String>) {
    // `known.txt`: `<file>: <the file's defect>` per line, `#` comments.
    let known: std::collections::BTreeMap<String, String> =
        std::fs::read_to_string(root.join("known.txt"))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once(": "))
            .map(|(file, why)| (file.trim().to_string(), why.trim().to_string()))
            .collect();
    for (name, path) in files {
        let listed = known.get(name);
        match read_file(path) {
            Ok(read) => {
                eprintln!(
                    "{name}: {} read {} ({}), refused {}, kept {:?}, not drawn {:?}, 3D {:?}, \
                     flat {}, proxies {}, layouts {}, objects not read {}",
                    read.version,
                    read.dxf.read_count(),
                    read.dxf
                        .read
                        .iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", "),
                    read.dxf.refused_count(),
                    read.kept,
                    read.not_drawn,
                    read.three_d,
                    read.flattened,
                    read.proxies,
                    read.dxf.layouts.len(),
                    read.failed,
                );
                for w in read.warnings.iter().take(5) {
                    eprintln!("  {w}");
                }
                for defect in read.dxf.defects.iter().take(5) {
                    eprintln!(
                        "  handle {:X}: {} {}",
                        defect.line, defect.kind, defect.reason
                    );
                }
                let clean = read.dxf.defects.is_empty() && read.failed == 0;
                match (clean, listed) {
                    (false, None) => failures.push(format!(
                        "{name}: {} defective entities, {} objects not read, not in known.txt",
                        read.dxf.defects.len(),
                        read.failed
                    )),
                    (true, Some(why)) => failures.push(format!(
                        "{name}: reads without defects now; take it out of known.txt ({why})"
                    )),
                    _ => {}
                }
            }
            Err(e) => {
                eprintln!("{name}: not read: {e}");
                if listed.is_none() {
                    failures.push(format!("{name}: not read ({e}), not in known.txt"));
                }
            }
        }
    }
}

/// A drawing's constraint group (mitcad#5117) comes as a proxy object of
/// its class: kept as stored, counted under its class, said in the
/// warnings, and written to DXF as that proxy object, never as an object
/// of its own type without its groups.
#[test]
fn a_constraint_group_is_kept_and_said() {
    use crate::dxf::constraints::FileConstraints;
    for v in [Version::R2000, Version::R2010, Version::R2018] {
        let read = read(&sample2d::drawing_with(v, "ACDBASSOC2DCONSTRAINTGROUP"))
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(read.kept.get("ACDBASSOC2DCONSTRAINTGROUP"), Some(&1), "{v}");
        let d = &read.dxf.drafting;
        assert_eq!(FileConstraints::of(d).groups, 1, "{v}");
        assert!(
            read.dxf
                .warnings
                .iter()
                .any(|w| w.starts_with("1 constraint group of the file")),
            "{v}: {:?}",
            read.dxf.warnings
        );
        let text = crate::dxf::write(d, &crate::dxf::WriteOptions::default());
        assert!(text.contains("  0\nACAD_PROXY_OBJECT\n"), "{v}");
        assert!(!text.contains("  0\nACDBASSOC2DCONSTRAINTGROUP\n"), "{v}");
    }
}

/// The tables of a drawing by handle, in every space and block.
fn tables_of(d: &crate::space::Drafting) -> Vec<(u64, crate::kinds::TableEntity)> {
    let spaces = std::iter::once(&d.model)
        .chain(d.papers.values())
        .chain(d.tables.blocks.iter().map(|b| &b.entities));
    let mut out = Vec::new();
    for store in spaces {
        for e in store.iter() {
            if let EntityKind::Table(t) = &e.kind {
                out.push((e.handle.0, (**t).clone()));
            }
        }
    }
    out
}

/// How many of the drawing's own objects are of a type.
fn objects_of(d: &crate::space::Drafting, kind: &str) -> usize {
    d.objects.iter().filter(|o| o.kind == kind).count()
}

/// The field cells of the sample drawings' tables (mitcad#5155;
/// `mitcad_testfiles/dwg/samples/a/blocks_and_tables_-_imperial.dwg` and
/// `-_metric.dwg`, R2007, in `MITCAD_DWG_SAMPLES`): each table's last
/// column's cells from its third row on hold a text field of an
/// expression, and show its stored text; the fields and the field list
/// are kept as the drawing's own objects, not as stored proxies; written
/// in each version that has tables and read again, they stay. Skipped
/// when the variable is unset.
#[test]
fn the_sample_drawings_field_cells_show_their_text() {
    let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
        eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
        return;
    };
    let root = PathBuf::from(root).join("a");
    let imperial: [(u64, &[&str]); 2] = [
        (
            0x25F1D,
            &[
                "$378.00", "$1323.00", "$310.00", "$329.00", "$189.00", "$476.00", "$3005.00",
            ],
        ),
        (
            0x27254,
            &[
                "$507.00", "$3180.00", "$1743.00", "$1113.00", "$218.00", "$229.00", "$378.00",
                "$7368.00",
            ],
        ),
    ];
    let metric: [(u64, &[&str]); 2] = [
        (
            0x2856E,
            &[
                "$378.00", "$1323.00", "$329.00", "$329.00", "$189.00", "$476.00", "$3024.00",
            ],
        ),
        (
            0x2A974,
            &[
                "$567.00", "$3780.00", "$1743.00", "$1113.00", "$218.00", "$229.00", "$378.00",
                "$8028.00",
            ],
        ),
    ];
    for (file, fields, tables) in [
        ("blocks_and_tables_-_imperial.dwg", 142, imperial),
        ("blocks_and_tables_-_metric.dwg", 162, metric),
    ] {
        let read = read_file(root.join(file)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.failed, 0, "{file}: {:?}", read.warnings);
        assert_eq!(read.kept.get("FIELD"), None, "{file}");
        assert_eq!(read.kept.get("FIELDLIST"), None, "{file}");
        let check = |d: &crate::space::Drafting, how: &str| {
            assert_eq!(objects_of(d, "FIELD"), fields, "{file} {how}");
            assert_eq!(objects_of(d, "FIELDLIST"), 1, "{file} {how}");
            let all = tables_of(d);
            for (handle, texts) in tables {
                let (_, t) = all
                    .iter()
                    .find(|(h, _)| *h == handle)
                    .unwrap_or_else(|| panic!("{file} {how}: no table {handle:X}"));
                let columns = t.column_widths.len();
                let shown: Vec<&str> = (2..2 + texts.len())
                    .map(|row| t.cells[row * columns + 8].text.as_str())
                    .collect();
                assert_eq!(shown, texts.to_vec(), "{file} {how}: table {handle:X}");
                assert!(
                    t.cells.iter().all(|c| !c.text.contains("%<")),
                    "{file} {how}: a field's code shown"
                );
            }
        };
        let d = &read.dxf.drafting;
        check(d, "read");
        for v in crate::dxf::DxfVersion::ALL {
            if v == crate::dxf::DxfVersion::R2000 {
                // No tables in R2000.
                continue;
            }
            let options = crate::dxf::WriteOptions {
                version: Some(v),
                ..crate::dxf::WriteOptions::default()
            };
            let bytes = crate::dxf::write_bytes(d, &options);
            let again = crate::dxf::read(&bytes).unwrap_or_else(|e| panic!("{file} {v:?}: {e}"));
            check(&again.drafting, &format!("written in {v:?}"));
        }
    }
}
