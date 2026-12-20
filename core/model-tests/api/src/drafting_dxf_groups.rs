// SPDX-License-Identifier: MIT
//! A DXF file from `code|value|…` groups, shared by the 2D drafting tests
//! (mitcad#5066). A line's groups go on over the next line, and an empty
//! value stays a group: `4|` at a line's end and `1||` in a line's middle
//! are each a group with no text, so the groups after them keep their
//! places. The drafting crate's own reader tests build their files the
//! same way (`core/drafting/src/dxf/tests.rs`).

/// A DXF file from `code|value|…` groups: each line trimmed, empty lines
/// left out, the lines joined by `|`, every value kept, the empty ones too.
pub(crate) fn dxf(groups: &str) -> String {
    let flat: String = groups
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    let parts: Vec<&str> = flat.split('|').collect();
    assert_eq!(parts.len() % 2, 0, "groups come in pairs: {parts:?}");
    parts
        .chunks(2)
        .map(|pair| format!("{}\n{}\n", pair[0], pair[1]))
        .collect()
}

#[test]
fn groups_go_on_over_lines_and_keep_their_empty_values() {
    let file = dxf("
        0|SECTION
        2|HEADER
        9|$PROJECTNAME|1|
        9|$HYPERLINKBASE|1||9|$INSUNITS|70|4

        0|ENDSEC|0|EOF
    ");
    assert_eq!(
        file,
        "0\nSECTION\n2\nHEADER\n\
         9\n$PROJECTNAME\n1\n\n\
         9\n$HYPERLINKBASE\n1\n\n9\n$INSUNITS\n70\n4\n\
         0\nENDSEC\n0\nEOF\n"
    );
}

#[test]
fn a_value_keeps_its_inner_spaces() {
    assert_eq!(dxf("0|LTYPE|3|Hidden (.5x)"), "0\nLTYPE\n3\nHidden (.5x)\n");
}

#[test]
#[should_panic(expected = "groups come in pairs")]
fn a_code_without_its_value_is_refused() {
    dxf("0|SECTION|2");
}
