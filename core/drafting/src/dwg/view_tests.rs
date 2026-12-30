// SPDX-License-Identifier: MIT
//! A drawing's named views and viewport configurations (mitcad#4877):
//! read from a `.dwg` of each version, kept as the file has them (the
//! drawing has no form of its own for them), written as `.dwg` in every
//! version written and as `.dxf`, and read back the same. With
//! `MITCAD_DXF_PROBE_DIR` set the `.dwg` files written are kept under
//! `4877/` as `views-<version>.dwg`, each with the DXF it was written
//! from, for a strict reader's check.

use std::collections::BTreeMap;

use mitcad_dwg::from_dxf::VERSIONS;
use mitcad_dwg::{Version, sample_views};

use super::probe_file_tests::keep;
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

/// The same views and viewports in `b` as in `a`, group by group, no
/// group more or less.
fn same(v: Version, what: &str, a: &Drafting, b: &Drafting) {
    let (a, b) = (kept(a), kept(b));
    assert_eq!(
        a.keys().collect::<Vec<_>>(),
        b.keys().collect::<Vec<_>>(),
        "{v} {what}"
    );
    for (h, (kind, groups)) in &a {
        let (kind2, groups2) = &b[h];
        assert_eq!(kind, kind2, "{v} {what}: {h:X}");
        let codes = |g: &[RawGroup]| g.iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(
            codes(groups.as_slice()),
            codes(groups2.as_slice()),
            "{v} {what}: {kind} {h:X}"
        );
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
        same(v, "dwg", d, &back);
        let text = crate::dxf::write_bytes(d, &dxf_options(v));
        let dxf = crate::dxf::read(&text).unwrap_or_else(|e| panic!("{v}: {e}"));
        same(v, "dxf", d, &dxf.drafting);
    }
}
