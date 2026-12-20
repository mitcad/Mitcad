// SPDX-License-Identifier: MIT
//! Named views and viewport configurations written (mitcad#4877): the
//! views' drawing ([`crate::sample_views`]) read as DXF's groups, written
//! and read again gives the same `VIEW` and `VPORT` records in every
//! version written, and in every other version what that version stores
//! of them; views and viewports lacking groups come back with the
//! defaults of a new drawing for those.

use mitcad_dxf::Pair;

use super::*;
use crate::sample_views::{self, handles};
use crate::to_dxf::convert;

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

/// The views' and viewports' records by handle.
fn views(pairs: &[Pair]) -> BTreeMap<String, (&str, &[Pair])> {
    records(pairs)
        .into_iter()
        .filter(|(k, _)| matches!(*k, "VIEW" | "VPORT"))
        .filter_map(|(k, g)| Some((value(g, 5)?.to_string(), (k, g))))
        .collect()
}

/// Whether two groups' values are the same: texts equal, numbers equal
/// to a part in 10^9 (an angle goes through radians and back).
fn same_value(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => false,
    }
}

/// Each group of `b` is the same as the group of `a` of its code and
/// place among that code's groups; with `whole`, `a` has no others.
fn compare(a: &[Pair], b: &[Pair], whole: bool) -> Result<(), String> {
    for (k, y) in b.iter().enumerate() {
        let nth = b[..k].iter().filter(|p| p.code == y.code).count();
        let Some(x) = a.iter().filter(|p| p.code == y.code).nth(nth) else {
            return Err(format!("group {} {:?} is new", y.code, y.value));
        };
        if !same_value(&x.value, &y.value) {
            return Err(format!(
                "group {}: {:?} against {:?}",
                y.code, x.value, y.value
            ));
        }
    }
    if whole {
        let codes = |g: &[Pair]| g.iter().map(|p| p.code).collect::<Vec<_>>();
        if codes(a) != codes(b) {
            return Err(format!("{:?} against {:?}", codes(a), codes(b)));
        }
    }
    Ok(())
}

fn options(v: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(v),
        time: Some(1_800_000_000.0),
    }
}

/// Read in a version, written in it and read again: every view and
/// viewport record comes back the same, none is left out.
#[test]
fn views_and_viewports_come_back_in_every_version() {
    for v in VERSIONS {
        let first = convert(&sample_views::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let written = write(&first.pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        for kind in ["VIEW", "VPORT"] {
            assert!(
                !written.left_out.contains_key(kind),
                "{v}: {:?}",
                written.left_out
            );
        }
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let (a, b) = (views(&first.pairs), views(&again.pairs));
        assert_eq!(a.len(), 6, "{v}");
        assert_eq!(
            a.keys().collect::<Vec<_>>(),
            b.keys().collect::<Vec<_>>(),
            "{v}"
        );
        for (h, (kind, groups)) in &a {
            let (kind2, groups2) = b[h];
            assert_eq!(*kind, kind2, "{v}: {h}");
            compare(groups, groups2, true).unwrap_or_else(|e| panic!("{v}: {kind} {h}: {e}"));
        }
        // The line still in the model space.
        assert_eq!(again.entities.get("LINE"), Some(&1), "{v}");
    }
}

/// Read in R2018 and written in every version: each record comes back
/// with what its version stores (the lighting and the grid's flags from
/// R2007 on), the same as it was.
#[test]
fn views_and_viewports_go_into_every_version() {
    let first = convert(&sample_views::drawing(Version::R2018)).unwrap();
    let a = views(&first.pairs);
    for v in VERSIONS {
        let written = write(&first.pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let b = views(&again.pairs);
        assert_eq!(b.len(), 6, "{v}");
        for (h, (kind, groups)) in &a {
            let (_, groups2) = b
                .get(h)
                .copied()
                .unwrap_or_else(|| panic!("{v}: {kind} {h} lost"));
            compare(groups, groups2, v >= Version::R2007)
                .unwrap_or_else(|e| panic!("{v}: {kind} {h}: {e}"));
            let late = v >= Version::R2007;
            if *kind == "VPORT" {
                assert_eq!(value(groups2, 292).is_some(), late, "{v}");
                assert_eq!(value(groups2, 61).is_some(), late, "{v}");
            }
        }
        let front = format!("{:X}", handles::VIEW_FRONT);
        let (_, g) = b[&front];
        assert_eq!(value(g, 141).is_some(), v >= Version::R2007, "{v}");
    }
}

/// The views' drawing of R2000 as DXF's groups without some of the
/// groups a view or viewport may lack in a file another program wrote
/// (the render mode, the viewport's own coordinate system, its grid and
/// its isometric plane).
fn without_some_groups() -> Vec<Pair> {
    let first = convert(&sample_views::drawing(Version::R2000)).unwrap();
    let mut kind = String::new();
    let mut out = Vec::new();
    for p in &first.pairs {
        if p.code == 0 {
            kind.clone_from(&p.value);
        }
        if matches!(kind.as_str(), "VIEW" | "VPORT") && [281, 65, 76, 78].contains(&p.code) {
            continue;
        }
        out.push(Pair {
            code: p.code,
            value: p.value.clone(),
            line: p.line,
        });
    }
    out
}

/// Views and viewports with groups left out, written in every version:
/// each group they had comes back as it was, and the versions from R2007
/// on add the default lighting and grid of their own.
#[test]
fn views_and_viewports_with_groups_left_out_come_back_in_every_version() {
    let pairs = without_some_groups();
    let a = views(&pairs);
    assert_eq!(a.len(), 6);
    for v in VERSIONS {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        for kind in ["VIEW", "VPORT"] {
            assert!(!written.left_out.contains_key(kind), "{v}");
        }
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let b = views(&again.pairs);
        assert_eq!(b.len(), 6, "{v}");
        for (h, (kind, groups)) in &a {
            let (kind2, groups2) = b
                .get(h)
                .copied()
                .unwrap_or_else(|| panic!("{v}: {kind} {h} lost"));
            assert_eq!(*kind, kind2, "{v}");
            // Every group there comes back as it was.
            compare(groups2, groups, false).unwrap_or_else(|e| panic!("{v}: {kind} {h}: {e}"));
            // The groups not there, as a new drawing has them.
            assert_eq!(value(groups2, 281), Some("0"), "{v}");
            if *kind == "VPORT" {
                assert_eq!(value(groups2, 65), Some("1"), "{v}");
                assert_eq!(value(groups2, 76), Some("0"), "{v}");
                let late = v >= Version::R2007;
                assert_eq!(value(groups2, 292), late.then_some("1"), "{v}");
                assert_eq!(value(groups2, 61), late.then_some("5"), "{v}");
            }
        }
    }
}
