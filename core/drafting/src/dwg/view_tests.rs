// SPDX-License-Identifier: MIT
//! A drawing's named views and viewport configurations (mitcad#4877):
//! read from a `.dwg` of each version, kept as the file has them (the
//! drawing has no form of its own for them), written as `.dwg` in every
//! version written and as `.dxf`, and read back the same; a `.dxf`
//! drawing's the same through a `.dwg`. With `MITCAD_DXF_PROBE_DIR` set
//! the `.dwg` files written are kept under `4877/` as
//! `views-<version>.dwg` and `views-dxf-<version>.dwg`, each with the DXF
//! it was written from, for a strict reader's check.

use std::collections::BTreeMap;

use mitcad_dwg::from_dxf::VERSIONS;
use mitcad_dwg::{Version, sample_views};

use super::{read, write};
use crate::dxf::{DxfVersion, WriteOptions};
use crate::raw::RawGroup;
use crate::space::Drafting;

/// The views and viewports a drawing keeps, by handle: their type and
/// groups. A view that looks straight down is a named view of the
/// drawing's own (mitcad#5226), its groups as the writer writes them; the
/// others stay as the file has them.
fn kept(d: &Drafting) -> BTreeMap<u64, (String, Vec<RawGroup>)> {
    let mut out: BTreeMap<u64, (String, Vec<RawGroup>)> = d
        .objects
        .iter()
        .filter(|o| matches!(o.kind.as_str(), "VIEW" | "VPORT"))
        .map(|o| (o.handle.0, (o.kind.clone(), o.groups.clone())))
        .collect();
    for v in d.tables.views.iter() {
        out.insert(v.handle.0, ("VIEW".to_string(), v.dxf_groups(1.0)));
    }
    out
}

/// Whether two groups' values are the same: texts equal, numbers equal
/// to a part in 10^9.
fn same_value(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => false,
    }
}

/// The same views and viewports in `b` as in `a`, group by group; with
/// `whole` no group more or less, else each group of `a` in `b` (the
/// groups of `a`'s code at the same place among them).
fn same(v: Version, what: &str, a: &Drafting, b: &Drafting, whole: bool) {
    let (a, b) = (kept(a), kept(b));
    assert_eq!(
        a.keys().collect::<Vec<_>>(),
        b.keys().collect::<Vec<_>>(),
        "{v} {what}"
    );
    for (h, (kind, groups)) in &a {
        let (kind2, groups2) = &b[h];
        assert_eq!(kind, kind2, "{v} {what}: {h:X}");
        if whole {
            let codes = |g: &[RawGroup]| g.iter().map(|x| x.0).collect::<Vec<_>>();
            assert_eq!(
                codes(groups.as_slice()),
                codes(groups2.as_slice()),
                "{v} {what}: {kind} {h:X}"
            );
        }
        for (k, x) in groups.iter().enumerate() {
            let nth = groups[..k].iter().filter(|y| y.0 == x.0).count();
            let y = groups2
                .iter()
                .filter(|y| y.0 == x.0)
                .nth(nth)
                .unwrap_or_else(|| panic!("{v} {what}: {kind} {h:X} lost its {}", x.0));
            assert!(
                same_value(&x.1, &y.1),
                "{v} {what}: {kind} {h:X}'s {}: {:?} against {:?}",
                x.0,
                x.1,
                y.1
            );
        }
    }
}

/// With `MITCAD_DXF_PROBE_DIR` set, a file written and the DXF it was
/// written from are kept under `4877/`.
fn keep(name: &str, d: &Drafting, v: Version, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = std::path::PathBuf::from(dir).join("4877");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}-{}.dwg", v.name())), bytes).unwrap();
        let text = crate::dxf::write_bytes(d, &dxf_options(v));
        std::fs::write(dir.join(format!("{name}-{}.dxf", v.name())), text).unwrap();
    }
}

fn dxf_options(v: Version) -> WriteOptions {
    WriteOptions {
        version: DxfVersion::of_code(v.id()),
        ..WriteOptions::default()
    }
}

/// Written as `.dwg` in `v` and read back.
fn through_dwg(name: &str, d: &Drafting, v: Version) -> Drafting {
    let written =
        write(d, &WriteOptions::default(), Some(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
    for kind in ["VIEW", "VPORT"] {
        assert!(
            !written.left_out.contains_key(kind),
            "{v}: {:?}",
            written.left_out
        );
    }
    keep(name, d, v, &written.bytes);
    let back = read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
    assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
    assert!(back.dxf.defects.is_empty(), "{v}: {:?}", back.dxf.defects);
    back.dxf.drafting
}

/// The views' drawing of each version read, written as `.dwg` and as
/// `.dxf` in its version and read again: its three views and three
/// viewports (two tiles named `*Active` and a named configuration) come
/// back with the same groups.
#[test]
fn views_and_viewports_come_back_in_every_version() {
    for v in VERSIONS {
        let first = read(&sample_views::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let d = &first.dxf.drafting;
        let views = kept(d);
        let count = |kind: &str| views.values().filter(|(k, _)| k == kind).count();
        assert_eq!((count("VIEW"), count("VPORT")), (3, 3), "{v}");
        let names: Vec<&str> = views
            .values()
            .filter_map(|(_, g)| g.iter().find(|x| x.0 == 2).map(|x| x.1.as_str()))
            .collect();
        assert_eq!(
            names,
            ["Plan", "Title", "Front iso", "*Active", "*Active", "Single"],
            "{v}"
        );
        let back = through_dwg("views", d, v);
        same(v, "dwg", d, &back, true);
        let text = crate::dxf::write_bytes(d, &dxf_options(v));
        let dxf = crate::dxf::read(&text).unwrap_or_else(|e| panic!("{v}: {e}"));
        same(v, "dxf", d, &dxf.drafting, true);
    }
}

/// A `.dxf` drawing with a tiled active viewport, a named configuration
/// and a named view, as another program writes them.
const VIEWS_DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n9\n$HANDSEED\n5\n100\n0\nENDSEC\n\
0\nSECTION\n2\nTABLES\n\
0\nTABLE\n2\nVPORT\n5\n8\n330\n0\n100\nAcDbSymbolTable\n70\n3\n\
0\nVPORT\n5\n29\n330\n8\n100\nAcDbSymbolTableRecord\n100\nAcDbViewportTableRecord\n2\n*Active\n70\n0\n\
10\n0\n20\n0\n11\n0.5\n21\n1\n12\n30\n22\n20\n16\n0\n26\n0\n36\n1\n17\n0\n27\n0\n37\n0\n40\n40\n41\n1.5\n42\n50\n\
71\n0\n72\n1000\n73\n1\n74\n3\n75\n0\n76\n1\n77\n0\n78\n0\n\
0\nVPORT\n5\n2A\n330\n8\n100\nAcDbSymbolTableRecord\n100\nAcDbViewportTableRecord\n2\n*Active\n70\n0\n\
10\n0.5\n20\n0\n11\n1\n21\n1\n12\n80\n22\n40\n16\n1\n26\n1\n36\n1\n40\n100\n41\n0.75\n42\n35\n51\n12.5\n71\n1\n\
0\nVPORT\n5\n2B\n330\n8\n100\nAcDbSymbolTableRecord\n100\nAcDbViewportTableRecord\n2\nSingle\n70\n0\n\
10\n0\n20\n0\n11\n1\n21\n1\n12\n50\n22\n25\n40\n60\n41\n2\n\
0\nENDTAB\n\
0\nTABLE\n2\nLTYPE\n5\n5\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLTYPE\n5\n14\n330\n5\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nContinuous\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n\
0\nENDTAB\n\
0\nTABLE\n2\nLAYER\n5\n2\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLAYER\n5\n10\n330\n2\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n0\n70\n0\n62\n7\n6\nContinuous\n\
0\nENDTAB\n\
0\nTABLE\n2\nVIEW\n5\n6\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nVIEW\n5\n2C\n330\n6\n100\nAcDbSymbolTableRecord\n100\nAcDbViewTableRecord\n2\nTitle block\n70\n1\n\
40\n50\n10\n200\n20\n30\n41\n80\n11\n0\n21\n0\n31\n1\n12\n0\n22\n0\n32\n0\n42\n50\n43\n0\n44\n0\n50\n0\n71\n0\n\
0\nENDTAB\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n5\n30\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n\
0\nENDSEC\n0\nEOF\n";

/// A `.dxf` drawing's views and viewports written as `.dwg` in every
/// version written and read back: each group the file had comes back as
/// it was (the groups it lacked with the defaults).
#[test]
fn a_dxf_drawing_s_views_and_viewports_come_back_through_dwg() {
    let first = crate::dxf::read(VIEWS_DXF.as_bytes()).unwrap();
    let d = &first.drafting;
    assert_eq!(kept(d).len(), 4);
    for v in VERSIONS {
        let back = through_dwg("views-dxf", d, v);
        same(v, "dwg", d, &back, false);
    }
}
