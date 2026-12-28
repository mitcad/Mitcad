// SPDX-License-Identifier: MIT
//! What the reader takes from the corpus parts whose history did not give
//! their stored bodies (mitcad#7117): a pattern's copies left out, a text
//! with line breaks typed after it. The parts are under
//! `MITCAD_SLDPRT_CORPUS` (private, never committed), found by content id;
//! skipped without them. That they replay is checked by `sldprt.corpus.*`
//! (`tools/cli/sldprt-corpus-expected.txt`).

use crate::history_contours::corpus_item;

/// A machine table's row of 14 pockets leaves four copies out, and one of
/// its cuts is a text of ten characters whose string ends in two line
/// breaks: both were lost, so the replay cut 1 042 398 mm3 too much.
#[test]
fn a_table_s_pattern_leaves_copies_out_and_its_text_is_read() {
    let Some(pattern) = corpus_item("cba17ad9", 13_823_488, "LPattern2") else {
        return;
    };
    assert_eq!(
        pattern["detail"]["suppressedElementsIds"],
        serde_json::json!([2, 5, 8, 11]),
        "{}",
        pattern["detail"]
    );
    let Some(sketch) = corpus_item("cba17ad9", 13_823_488, "Sketch13") else {
        return;
    };
    let texts = sketch["detail"]["texts"].as_array();
    assert_eq!(texts.map(Vec::len), Some(1), "its text is read");
}
