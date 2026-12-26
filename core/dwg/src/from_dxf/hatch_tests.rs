// SPDX-License-Identifier: MIT
//! A hatch's spline edges and the boundary objects of its paths
//! (mitcad#6536): the count of a spline's fit points and that of a path's
//! boundary objects are the same group (97), and only R2010 and later have
//! a place for the fit data. Written in every version and read back.

use mitcad_dxf::Pair;

use super::order_tests::{drawing, options};
use super::*;
use crate::to_dxf::convert;

/// A straight edge along the X axis.
const LINE: &str = "72|1|10|0|20|0|11|10|21|0|";
/// A spline edge back over it.
const SPLINE: &str = "72|4|94|3|73|0|74|0|95|8|96|4|\
40|0|40|0|40|0|40|0|40|1|40|1|40|1|40|1|\
10|10|20|0|10|7.5|20|5|10|2.5|20|5|10|0|20|0|";
/// Its fit data: three points and the tangents at its ends.
const FIT: &str = "97|3|11|10|21|0|11|5|21|3.75|11|0|21|0|12|-2.5|22|5|13|-2.5|23|-5|";
/// The count of a spline without fit points, as some files give it.
const NO_FIT: &str = "97|0|";
/// The boundary objects: the drawing's two lines, or the second.
const BOTH: &str = "97|2|330|30|330|31|";
const SECOND: &str = "97|1|330|31|";

/// The hatches, by handle, each with its paths' parts.
fn hatches() -> Vec<(&'static str, Vec<Vec<&'static str>>)> {
    vec![
        // A path that ends in a spline without fit data.
        ("60", vec![vec![LINE, SPLINE, SECOND]]),
        // A spline with fit data before another edge.
        ("61", vec![vec![SPLINE, FIT, LINE, BOTH]]),
        // Fit data after the last edge, a count of no fit points before
        // another edge and after the last one, and no boundary objects.
        (
            "62",
            vec![
                vec![LINE, SPLINE, FIT, BOTH],
                vec![SPLINE, NO_FIT, LINE, SECOND],
                vec![LINE, SPLINE, NO_FIT, BOTH],
                vec![LINE, SPLINE, "97|0|"],
            ],
        ),
    ]
}

/// The paths' groups with everything after them, each path's parts given.
fn paths(list: &[Vec<&str>]) -> String {
    let mut out = format!("91|{}|", list.len());
    for parts in list {
        out.push_str("92|1|93|2|");
        out.push_str(&parts.concat());
    }
    out.push_str("75|0|76|1|98|0|");
    out
}

fn tokens(text: &str) -> Vec<Pair> {
    mitcad_dxf::tokenize(text.replace('|', "\n").as_bytes()).unwrap()
}

/// The groups with a number in its shortest form (`5` for `5.0`).
fn plain<'a>(pairs: impl IntoIterator<Item = &'a Pair>) -> Vec<(i32, String)> {
    pairs
        .into_iter()
        .map(|p| {
            let value = p.value.trim();
            let number = value.parse::<f64>().map(|x| x.to_string());
            (p.code, number.unwrap_or_else(|_| value.to_string()))
        })
        .collect()
}

/// The groups of the hatch of a handle, from the count of its paths to its
/// seed points (a gradient's groups follow from R2004 on).
fn read_back(pairs: &[Pair], handle: &str) -> Vec<(i32, String)> {
    let all = records(pairs);
    let hatch = all
        .iter()
        .find(|r| {
            r.kind == "HATCH"
                && r.pairs
                    .iter()
                    .any(|p| p.code == 5 && p.value.trim() == handle)
        })
        .unwrap();
    plain(
        hatch
            .pairs
            .iter()
            .skip_while(|p| p.code != 91)
            .take_while(|p| p.code != 450),
    )
}

/// Every path keeps its edges and its boundary objects in every version,
/// a spline edge its fit data from R2010 on.
#[test]
fn spline_edges_and_boundary_objects_are_told_apart_in_every_version() {
    let mut text = String::new();
    for (handle, list) in hatches() {
        text.push_str(&format!(
            "0|HATCH|5|{handle}|330|18|100|AcDbEntity|8|0|100|AcDbHatch|\
10|0|20|0|30|0|210|0|220|0|230|1|2|SOLID|70|1|71|1|{}",
            paths(&list)
        ));
    }
    let mut pairs = drawing();
    // After the second line, the last of the entities.
    let line = pairs
        .iter()
        .position(|p| p.code == 5 && p.value == "31")
        .unwrap();
    let at = line + pairs[line..].iter().position(|p| p.code == 0).unwrap();
    pairs.splice(at..at, tokens(&text));
    for v in VERSIONS {
        let written = write(&pairs, &options(v, v)).unwrap();
        assert_eq!(written.left_out, BTreeMap::new(), "{v}");
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        for (handle, list) in hatches() {
            // The reader gives no count of no fit points.
            let want: Vec<Vec<&str>> = list
                .into_iter()
                .map(|parts| {
                    let last = parts.len() - 1;
                    let stays = |k: usize, part: &str| {
                        k == last || (part != NO_FIT && (part != FIT || v >= Version::R2010))
                    };
                    let parts = parts.into_iter().enumerate();
                    parts
                        .filter(|(k, part)| stays(*k, part))
                        .map(|(_, part)| part)
                        .collect()
                })
                .collect();
            assert_eq!(
                read_back(&again.pairs, handle),
                plain(&tokens(&paths(&want))),
                "{v}: the hatch {handle}"
            );
        }
    }
}
