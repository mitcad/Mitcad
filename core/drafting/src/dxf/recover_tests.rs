// SPDX-License-Identifier: MIT
//! Recover of a damaged DXF file (mitcad#5229): the line's synthetic
//! drawing ([`sample_drawing`]) damaged by the tests themselves (cut at a
//! chosen byte, a line's bytes changed, a section's, table's or block's
//! end removed, sections missing), read as far as it can be with the
//! repairs counted by kind; a file beyond recovery refused in words.

use super::recover::mend;
use super::{read, sample_drawing};
use crate::recover::{self, Repair};

/// Entities in the sample's model space.
const COUNT: usize = 80;

fn sample() -> String {
    sample_drawing(COUNT)
}

/// The byte offsets of the entities' `0` lines in the ENTITIES section,
/// the file walked group by group (a value can be `0` too).
fn entity_starts(text: &str) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        offsets.push((at, line.trim()));
        at += line.len();
    }
    let mut starts = Vec::new();
    let mut in_entities = false;
    for pair in offsets.chunks(2) {
        let [(at, code), (_, value)] = pair else {
            continue;
        };
        match (*code, *value) {
            ("2", "ENTITIES") => in_entities = true,
            ("0", "ENDSEC") => in_entities = false,
            ("0", _) if in_entities => starts.push(*at),
            _ => {}
        }
    }
    starts
}

/// The offset of the next code line `code` from the group at `start`.
fn next_code(text: &str, start: usize, code: &str) -> usize {
    let mut at = start;
    for (i, line) in text[start..].split_inclusive('\n').enumerate() {
        if i % 2 == 0 && line.trim() == code {
            return at;
        }
        at += line.len();
    }
    panic!("no group {code} after {start}");
}

#[test]
fn a_whole_file_is_recovered_as_it_is_read() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap();
    let (pairs, mended) = mend(text.as_bytes()).unwrap();
    assert_eq!(mended, Default::default(), "nothing mended");
    assert_eq!(
        pairs.len(),
        mitcad_dxf::tokenize(text.as_bytes()).unwrap().len()
    );
    let (got, recovery) = recover::dxf(text.as_bytes()).unwrap();
    assert!(recovery.repairs.is_empty(), "{:?}", recovery.repairs);
    assert_eq!(got.read_count(), whole.read_count());
    assert_eq!(recovery.entities, whole.read_count());
    assert!(
        recovery.summary().contains("nothing was found damaged"),
        "{}",
        recovery.summary()
    );
}

#[test]
fn a_file_cut_at_a_byte_is_read_up_to_its_cut() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap().read_count();
    // Cut inside the 40th entity, after a group code whose value is lost.
    let k = 40;
    let start = entity_starts(&text)[k];
    let code = next_code(&text, start, "10");
    // The file ends with the code's line "10", its line break and value
    // lost (with the break, the reader takes an empty value).
    let cut = &text.as_bytes()[..code + 2];
    let refused = read(cut).unwrap_err();
    assert!(refused.contains("without a value"), "{refused}");
    let (got, recovery) = recover::dxf(cut).unwrap();
    // The entities before the cut; the one it cuts is left out.
    assert_eq!(got.read_count(), whole - (COUNT - k));
    assert_eq!(recovery.count(Repair::LinesSkipped), 1);
    assert_eq!(recovery.count(Repair::EntriesCut), 1);
    assert_eq!(recovery.count(Repair::SectionsClosed), 1);
    assert_eq!(recovery.count(Repair::EndMade), 1);
    let summary = recovery.summary();
    assert!(
        summary.starts_with(&format!("Recovered {} entities:", whole - (COUNT - k))),
        "{summary}"
    );
    for words in [
        "1 section closed where it broke off",
        "1 entry cut short by the file's end left out",
        "the missing end of the file made",
    ] {
        assert!(summary.contains(words), "{words}: {summary}");
    }
    // Where each fault is goes to the details, not to the words.
    assert!(!recovery.details.is_empty());
    assert!(
        recovery
            .details
            .iter()
            .all(|d| !summary.contains(d.as_str()))
    );
}

#[test]
fn a_line_whose_bytes_changed_is_skipped_up_to_the_next_record() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap().read_count();
    // The 20th entity's first X coordinate's code made no number.
    let start = entity_starts(&text)[20];
    let code = next_code(&text, start, "10");
    let mut bytes = text.into_bytes();
    bytes[code..code + 2].copy_from_slice(b"#?");
    assert!(read(&bytes).is_err());
    let (got, recovery) = recover::dxf(&bytes).unwrap();
    assert!(
        recovery.count(Repair::LinesSkipped) >= 2,
        "{:?}",
        recovery.repairs
    );
    // The damaged entity keeps what came before the fault, or is a
    // defect; every other entity is read.
    let n = got.read_count() + got.defects.len();
    assert!(
        n >= whole - 1 && got.read_count() <= whole,
        "{n} of {whole}"
    );
    assert_eq!(recovery.count(Repair::SectionsClosed), 0);
}

#[test]
fn a_section_whose_end_was_removed_is_closed_where_the_next_starts() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap().read_count();
    // The tables' section's end removed: the blocks' section follows.
    let damaged = text.replacen("0\nENDTAB\n0\nENDSEC\n", "0\nENDTAB\n", 1);
    assert_ne!(damaged, text);
    let (got, recovery) = recover::dxf(damaged.as_bytes()).unwrap();
    assert_eq!(recovery.count(Repair::SectionsClosed), 1);
    assert_eq!(recovery.repairs.len(), 1, "{:?}", recovery.repairs);
    // The blocks' section is read: the door block and its references.
    assert_eq!(got.read_count(), whole);
    assert!(
        recovery
            .summary()
            .contains("1 section closed where it broke off")
    );
}

#[test]
fn a_table_and_a_block_whose_ends_were_removed_are_closed() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap().read_count();
    let damaged = text
        .replacen("0\nENDTAB\n", "", 1)
        .replacen("0\nENDBLK\n", "", 1);
    let (got, recovery) = recover::dxf(damaged.as_bytes()).unwrap();
    assert_eq!(recovery.count(Repair::TablesClosed), 1);
    assert_eq!(recovery.count(Repair::BlocksClosed), 1);
    assert_eq!(recovery.count(Repair::SectionsClosed), 0);
    assert_eq!(got.read_count(), whole);
    let summary = recovery.summary();
    assert!(
        summary.contains("1 table closed where it broke off"),
        "{summary}"
    );
    assert!(
        summary.contains("1 block definition closed where it broke off"),
        "{summary}"
    );
}

#[test]
fn missing_header_tables_and_end_are_made() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap();
    // Only the blocks and the entities are left, and no EOF.
    let from = text.find("0\nSECTION\n2\nBLOCKS\n").unwrap();
    let to = text.rfind("0\nEOF").unwrap();
    let damaged = &text[from..to];
    let (pairs, mended) = mend(damaged.as_bytes()).unwrap();
    assert_eq!(mended.sections_made, vec!["HEADER", "TABLES"]);
    assert!(mended.end_made);
    let names: Vec<&str> = pairs
        .windows(2)
        .filter(|w| w[0].is(0, "SECTION"))
        .map(|w| w[1].value.as_str())
        .collect();
    assert_eq!(names, ["HEADER", "TABLES", "BLOCKS", "ENTITIES"]);
    assert!(pairs.last().unwrap().is(0, "EOF"));
    let (got, recovery) = recover::dxf(damaged.as_bytes()).unwrap();
    assert_eq!(got.read_count(), whole.read_count());
    assert_eq!(recovery.count(Repair::SectionsMade), 2);
    assert_eq!(recovery.count(Repair::EndMade), 1);
    assert_eq!(recovery.count(Repair::EntriesCut), 0);
}

#[test]
fn groups_outside_any_section_are_left_out() {
    let text = sample();
    let whole = read(text.as_bytes()).unwrap().read_count();
    // A stray entity between two sections, and an ENDTAB with no table.
    let damaged = text
        .replacen(
            "0\nSECTION\n2\nENTITIES\n",
            "0\nLINE\n8\n0\n10\n0\n20\n0\n0\nSECTION\n2\nENTITIES\n",
            1,
        )
        .replacen("0\nENDTAB\n", "0\nENDTAB\n0\nENDTAB\n", 1);
    let (got, recovery) = recover::dxf(damaged.as_bytes()).unwrap();
    assert_eq!(recovery.count(Repair::GroupsLeftOut), 5);
    assert_eq!(got.read_count(), whole);
}

#[test]
fn a_file_beyond_recovery_is_refused_in_words() {
    let error = recover::dxf(b"hello\nnot a drawing\n").unwrap_err();
    assert_eq!(error, "none of its lines are DXF groups");
    let error = recover::dxf(b"0\nLINE\n8\n0\n10\n1\n20\n2\n").unwrap_err();
    assert_eq!(error, "no section of a DXF drawing could be found in it");
    // A binary DXF file's sentinel after its first seven bytes.
    let mut binary = b"xxxxxxx Binary DXF\r\n\x1a\x00".to_vec();
    binary.extend([0u8; 32]);
    let error = recover::dxf(&binary).unwrap_err();
    assert!(error.contains("binary DXF"), "{error}");
}
