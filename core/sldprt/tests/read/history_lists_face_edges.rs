// SPDX-License-Identifier: MIT
//! The region lists of corpus parts that were not read until mitcad#7130:
//! regions that an edge of the face under the sketch closes too, with and
//! without a point picked on the edge, and a sketch that holds a picture. (The
//! longest tail an edge ends with is in `contours`' tests: the one part that
//! has it, `9e96bf3b`, goes up to a face no stored body keeps, and its
//! extrusion is not translated.) The parts are under
//! `MITCAD_SLDPRT_CORPUS` (private, never committed), found by content id;
//! skipped without them. That they replay as before is checked by
//! `sldprt.corpus.*` (`tools/cli/sldprt-corpus-expected.txt`).

use crate::history_contours::corpus_item;

/// A part (content id and size), an extrusion of it and how many regions its
/// list names.
type Listed = (&'static str, u64, &'static str, usize);

/// One part for each form of the lists.
const LISTS: [Listed; 9] = [
    // An edge of the face between two curves of the sketch, in one region of
    // several.
    ("a6b5a94b", 306_688, "Cut-Extrude5", 4),
    ("53f8c8c8", 1_301_504, "Cut-Extrude2", 6),
    ("e4d1633f", 412_160, "Cut-Extrude3", 3),
    // As a region's last edge, right before its box.
    ("6fc85ebb", 760_832, "Cut-Extrude5", 13),
    ("db4d7215", 154_112, "Cut-Extrude1", 5),
    // Cut at a point picked on it.
    ("02ec4862", 249_856, "Cut-Extrude2", 3),
    ("331aa5c6", 7_830_528, "Cut-Extrude1", 2),
    ("4fd98900", 307_712, "Boss-Extrude1", 2),
    // Of a sketch that holds a picture.
    ("44c84ed1", 3_216_384, "Boss-Extrude1", 1),
];

#[test]
fn lists_with_edges_of_the_face_under_the_sketch_are_read() {
    let mut wrong = Vec::new();
    for (id, size, name, regions) in LISTS {
        let Some(item) = corpus_item(id, size, name) else {
            continue;
        };
        let check = &item["detail"]["_profile_listed_check"];
        let read = check["value"].as_array().map(Vec::len);
        if read != Some(regions) {
            wrong.push(format!("{id} {name}: {read:?} of {regions}, {check}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
