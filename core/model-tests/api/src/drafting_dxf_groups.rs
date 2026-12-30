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
