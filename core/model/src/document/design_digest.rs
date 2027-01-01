// SPDX-License-Identifier: MIT
//! Whether a linked design file changed.
//!
//! A link records a digest of the design it read. What is hidden or shown
//! is in the design's file (mitcad#7679), and a save stamps its statistics
//! and preview, none of which a link takes: the digest leaves them out, so
//! that a design saved with another display is no change to those that link
//! it. A link saved before that has the digest of the whole text, which
//! goes on being its file's while that stays as it is.

use mitcad_model_base::design_preview;

use super::components::digest;

/// The top-level fields of a design file that are no part of the design as
/// another one takes it.
const LEFT_OUT: [&str; 5] = [
    "display",
    "statistics",
    "written_by",
    design_preview::FIELD,
    crate::file::conversation::FIELD,
];

/// Those that a save may write anew with a change of the display alone: the
/// records an opening makes of linked designs too.
const RECORDS: [&str; 3] = [
    "linked_feature_names",
    "linked_library_parts",
    "linked_nested_files",
];

/// Whether two design files are the same design with, at most, something
/// else hidden or shown: what a sync asks before it asks the user. False
/// for text that is no design file.
pub fn same_but_display(a: &str, b: &str) -> bool {
    let left_out: Vec<&str> = LEFT_OUT.into_iter().chain(RECORDS).collect();
    match (definition(a, &left_out), definition(b, &left_out)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The digest a link takes of the design file `text`.
pub(super) fn design_digest(text: &str) -> String {
    match definition(text, &LEFT_OUT) {
        Some(definition) => digest(&definition),
        // No design file as MitCad writes one: every byte counts.
        None => digest(text),
    }
}

/// The digest a link that recorded `kept` has of its file's `text` now:
/// `kept` while the design is the one it read.
pub(super) fn digest_now(kept: &str, text: &str) -> String {
    let now = design_digest(text);
    if now != kept && digest(text) == kept {
        kept.to_owned()
    } else {
        now
    }
}

/// Whether the design file `text` is the design that a link which recorded
/// `digest` took.
pub fn is_link_digest_of(digest: &str, text: &str) -> bool {
    digest_now(digest, text) == digest
}

/// The top-level fields of the object `text` with their values as they are
/// written, but those left out; None when it is not one JSON object.
fn definition(text: &str, left_out: &[&str]) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bytes = text.as_bytes();
    let blank = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    };
    let mut out = String::with_capacity(text.len());
    let mut at = blank(0);
    if bytes.get(at) != Some(&b'{') {
        return None;
    }
    at = blank(at + 1);
    while bytes.get(at) != Some(&b'}') {
        let key = value_end(bytes, at).filter(|_| bytes[at] == b'"')?;
        let name = &text[at..key];
        at = blank(key);
        if bytes.get(at) != Some(&b':') {
            return None;
        }
        at = blank(at + 1);
        let end = value_end(bytes, at)?;
        if !left_out.contains(&name.trim_matches('"')) {
            for part in [name, ":", &text[at..end], ","] {
                out.push_str(part);
            }
        }
        at = blank(end);
        match bytes.get(at) {
            Some(b',') => at = blank(at + 1),
            Some(b'}') => {}
            _ => return None,
        }
    }
    (blank(at + 1) == bytes.len()).then_some(out)
}

/// Where the JSON value that starts at `at` ends; None when it does not.
fn value_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = at;
    loop {
        match bytes.get(i)? {
            b'"' => {
                i += 1;
                while bytes.get(i)? != &b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            _ if depth > 0 => {}
            // A number or a word.
            _ => {
                let more = bytes[i..]
                    .iter()
                    .position(|b| matches!(b, b',' | b'}' | b']') || b.is_ascii_whitespace())?;
                return (more > 0).then_some(i + more);
            }
        }
        i += 1;
        if depth == 0 {
            return Some(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{design_digest, digest, digest_now};

    /// The display, the statistics and the preview are no change of the
    /// design; anything else is, and a link of before keeps the digest of
    /// its unchanged file.
    #[test]
    fn a_design_saved_with_another_display_has_the_same_digest() {
        let text = |width: u32, rest: &str| {
            format!(
                "{{\n  \"format\": \"mitcad\",\n  \"features\": [{{\"name\": \"a \\\"b}}\", \
                 \"display\": {width}}}]{rest}\n}}\n"
            )
        };
        let plain = text(5, "");
        let hidden = text(
            5,
            ",\n  \"display\": {\"folders\": {\"C1\": {\"origins\": true}}},\n  \
             \"statistics\": {\"last_saved_by\": \"anna, }\"}",
        );
        assert_eq!(design_digest(&plain), design_digest(&hidden));
        assert_ne!(design_digest(&plain), design_digest(&text(6, "")));
        assert_ne!(
            design_digest(&plain),
            design_digest(&text(5, ",\n  \"marker\": 1"))
        );
        let before = digest(&hidden);
        assert_eq!(digest_now(&before, &hidden), before);
        assert_eq!(digest_now(&before, &plain), design_digest(&plain));
        // A board's text, or a damaged file: all of it.
        for other in ["(kicad_pcb (version 1))", "{\"a\": 1", "{\"a\": 1} x"] {
            assert_eq!(design_digest(other), digest(other), "{other}");
        }
    }
}
