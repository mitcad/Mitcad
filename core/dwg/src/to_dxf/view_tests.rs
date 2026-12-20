// SPDX-License-Identifier: MIT
//! The named views and the viewport configuration of
//! [`crate::sample_views`] as the groups of DXF's `VIEW` and `VPORT`
//! records (mitcad#4877), in every version from R2000 on.

use mitcad_dxf::Pair;

use super::*;
use crate::sample_views::{self, handles};

const VERSIONS: [Version; 6] = [
    Version::R2000,
    Version::R2004,
    Version::R2007,
    Version::R2010,
    Version::R2013,
    Version::R2018,
];

/// The records of the groups: each `0` group with the groups up to the
/// next one.
fn records(pairs: &[Pair]) -> Vec<(&str, &[Pair])> {
    let mut out = Vec::new();
    let mut start = 0;
    for k in 1..=pairs.len() {
        if k == pairs.len() || pairs[k].code == 0 {
            out.push((pairs[start].value.as_str(), &pairs[start + 1..k]));
            start = k;
        }
    }
    out
}

fn value(groups: &[Pair], code: i32) -> Option<&str> {
    groups
        .iter()
        .find(|p| p.code == code)
        .map(|p| p.value.as_str())
}

/// A number's group, which must be there.
fn number(groups: &[Pair], code: i32) -> f64 {
    value(groups, code)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or_else(|| panic!("no group {code}"))
}

/// Numbers' groups, each to a part in 10^9.
fn numbers(v: Version, what: &str, groups: &[Pair], expected: &[(i32, f64)]) {
    for (code, x) in expected {
        let got = number(groups, *code);
        assert!(
            (got - x).abs() <= 1e-9 * x.abs().max(1.0),
            "{v}: {what}'s {code} is {got}, not {x}"
        );
    }
}

fn hex(h: u64) -> String {
    format!("{h:X}")
}

/// The record of the handle (group 5).
fn by_handle<'a>(recs: &[(&'a str, &'a [Pair])], h: u64) -> (&'a str, &'a [Pair]) {
    let hex = hex(h);
    *recs
        .iter()
        .find(|(_, g)| value(g, 5) == Some(hex.as_str()))
        .unwrap_or_else(|| panic!("no record of the handle {hex}"))
}

/// The records of a table, between its `TABLE` and `ENDTAB`.
fn table<'a>(recs: &[(&'a str, &'a [Pair])], name: &str) -> Vec<(&'a str, &'a [Pair])> {
    let start = recs
        .iter()
        .position(|(k, g)| *k == "TABLE" && value(g, 2) == Some(name))
        .unwrap_or_else(|| panic!("no table {name}"));
    recs[start + 1..]
        .iter()
        .take_while(|(k, _)| *k != "ENDTAB")
        .copied()
        .collect()
}

/// The views and the viewports come as their tables' records, the
/// viewport table first and the view table after the text styles, as a
/// DXF file has them, each with its owner, name, flags, view, mode, the
/// UCS saved with it and (R2007 on) its lighting.
#[test]
fn views_and_viewports_read_in_every_version() {
    for v in VERSIONS {
        let c = convert(&sample_views::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(c.failed, 0, "{v}: {:?}", c.warnings);
        assert!(
            !c.warnings.iter().any(|w| w.contains("table entry")),
            "{v}: {:?}",
            c.warnings
        );
        let recs = records(&c.pairs);
        let order: Vec<&str> = recs
            .iter()
            .filter(|(k, _)| *k == "TABLE")
            .filter_map(|(_, g)| value(g, 2))
            .collect();
        let at = |name: &str| order.iter().position(|t| *t == name).unwrap();
        assert_eq!(at("VPORT"), 0, "{v}: {order:?}");
        assert!(at("STYLE") < at("VIEW") && at("VIEW") < at("UCS"), "{v}");
        for (name, control, n) in [
            ("VPORT", handles::VPORT_CONTROL, 3),
            ("VIEW", handles::VIEW_CONTROL, 3),
        ] {
            let (_, head) = recs
                .iter()
                .find(|(k, g)| *k == "TABLE" && value(g, 2) == Some(name))
                .unwrap();
            assert_eq!(value(head, 5), Some(hex(control).as_str()), "{v}");
            assert_eq!(value(head, 70), Some(n.to_string().as_str()), "{v}");
            let entries = table(&recs, name);
            assert_eq!(entries.len(), n, "{v}: {name}");
            for (kind, g) in entries {
                assert_eq!(kind, name, "{v}");
                assert_eq!(value(g, 330), Some(hex(control).as_str()), "{v}");
            }
        }
        let late = v >= Version::R2007;

        // The model space's view from above.
        let (kind, g) = by_handle(&recs, handles::VIEW_PLAN);
        assert_eq!(kind, "VIEW");
        assert_eq!(value(g, 100), Some("AcDbSymbolTableRecord"), "{v}");
        assert_eq!(value(g, 2), Some("Plan"), "{v}");
        assert_eq!(value(g, 70), Some("0"), "{v}");
        assert_eq!(value(g, 71), Some("0"), "{v}");
        assert_eq!(value(g, 72), Some("0"), "{v}");
        numbers(
            v,
            "Plan",
            g,
            &[
                (40, 40.0),
                (41, 60.0),
                (10, 30.0),
                (20, 20.0),
                (11, 0.0),
                (21, 0.0),
                (31, 1.0),
                (42, 50.0),
                (281, 0.0),
            ],
        );
        assert_eq!(value(g, 73).is_some(), late, "{v}");
        // The default lighting has no groups; no coordinate system.
        assert_eq!(value(g, 292), None, "{v}");
        assert_eq!(value(g, 110), None, "{v}");
        assert_eq!(value(g, 345), None, "{v}");

        // The paper space's view, clipped.
        let (_, g) = by_handle(&recs, handles::VIEW_TITLE);
        assert_eq!(value(g, 2), Some("Title"), "{v}");
        assert_eq!(value(g, 70), Some("1"), "{v}");
        assert_eq!(value(g, 71), Some("22"), "{v}");
        numbers(v, "Title", g, &[(43, 5.0), (44, -5.0), (10, 200.0)]);

        // The view with its coordinate system.
        let (_, g) = by_handle(&recs, handles::VIEW_FRONT);
        assert_eq!(value(g, 2), Some("Front iso"), "{v}");
        assert_eq!(value(g, 72), Some("1"), "{v}");
        assert_eq!(value(g, 345), Some(hex(handles::UCS_FRONT).as_str()), "{v}");
        assert_eq!(value(g, 346), None, "{v}");
        assert_eq!(value(g, 79), Some("5"), "{v}");
        numbers(
            v,
            "Front iso",
            g,
            &[
                (11, 1.0),
                (21, -1.0),
                (31, 1.0),
                (12, 10.0),
                (50, 30.0),
                (110, 10.0),
                (112, 0.0),
                (122, 0.0),
                (132, 1.0),
                (146, 2.5),
            ],
        );
        if late {
            assert_eq!(value(g, 73), Some("1"), "{v}");
            assert_eq!(value(g, 292), Some("0"), "{v}");
            assert_eq!(value(g, 282), Some("0"), "{v}");
            assert_eq!(value(g, 63), Some("3"), "{v}");
            numbers(v, "Front iso", g, &[(141, 10.0), (142, 20.0)]);
        } else {
            assert_eq!(value(g, 292), None, "{v}");
        }

        // The tiled configuration's left viewport.
        let (kind, g) = by_handle(&recs, handles::VPORT_LEFT);
        assert_eq!(kind, "VPORT");
        assert_eq!(value(g, 2), Some("*Active"), "{v}");
        for (code, expected) in [
            (70, "0"),
            (71, "0"),
            (72, "1000"),
            (73, "1"),
            (74, "1"),
            (75, "1"),
            (76, "1"),
            (77, "0"),
            (78, "0"),
            (65, "1"),
            (79, "0"),
        ] {
            assert_eq!(value(g, code), Some(expected), "{v}: {code}");
        }
        numbers(
            v,
            "the left viewport",
            g,
            &[
                (10, 0.0),
                (20, 0.0),
                (11, 0.5),
                (21, 1.0),
                (12, 30.0),
                (22, 20.0),
                (13, 1.0),
                (23, 2.0),
                (14, 5.0),
                (24, 5.0),
                (15, 10.0),
                (25, 10.0),
                (36, 1.0),
                (40, 40.0),
                (41, 1.5),
                (42, 50.0),
                (50, 15.0),
                (281, 0.0),
                (111, 1.0),
                (122, 1.0),
            ],
        );
        assert_eq!(value(g, 345), None, "{v}");
        if late {
            for (code, expected) in [(60, "7"), (61, "5"), (292, "1"), (282, "1"), (63, "250")] {
                assert_eq!(value(g, code), Some(expected), "{v}: {code}");
            }
        } else {
            assert_eq!(value(g, 60), None, "{v}");
            assert_eq!(value(g, 292), None, "{v}");
        }

        // The right one, in perspective in its coordinate system.
        let (_, g) = by_handle(&recs, handles::VPORT_RIGHT);
        assert_eq!(value(g, 2), Some("*Active"), "{v}");
        assert_eq!(value(g, 71), Some("1"), "{v}");
        assert_eq!(value(g, 345), Some(hex(handles::UCS_FRONT).as_str()), "{v}");
        numbers(
            v,
            "the right viewport",
            g,
            &[
                (10, 0.5),
                (11, 1.0),
                (16, 1.0),
                (26, 1.0),
                (36, 1.0),
                (17, 5.0),
                (27, 5.0),
                (40, 100.0),
                (41, 0.75),
                (42, 35.0),
                (51, 0.2f64.to_degrees()),
            ],
        );

        // The named configuration.
        let (_, g) = by_handle(&recs, handles::VPORT_SINGLE);
        assert_eq!(value(g, 2), Some("Single"), "{v}");
        numbers(v, "Single", g, &[(40, 60.0), (41, 2.0), (12, 50.0)]);
    }
}

/// A drawing without views or viewports has neither table (the drafting
/// crate's writer then makes the active viewport).
#[test]
fn a_drawing_without_views_has_no_view_tables() {
    let c = convert(&crate::sample2d::drawing(Version::R2000)).unwrap();
    let recs = records(&c.pairs);
    for name in ["VPORT", "VIEW"] {
        assert!(
            !recs
                .iter()
                .any(|(k, g)| *k == "TABLE" && value(g, 2) == Some(name)),
            "{name}"
        );
    }
}
