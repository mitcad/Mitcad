// SPDX-License-Identifier: MIT
//! Damaged DXF files (mitcad#939): cut short anywhere or not DXF text at
//! all. Each is read as far as it goes or refused, never a panic. (Counts
//! declared far beyond what a file holds: `limits/limits.rs`.)

use mitcad_dxf::read;

/// DXF text of group pairs.
fn dxf(pairs: &[(i32, &str)]) -> String {
    pairs
        .iter()
        .map(|(code, value)| format!("{code}\n{value}\n"))
        .collect()
}

/// A file with a header, a block and entities of most kinds.
fn file() -> String {
    dxf(&[
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$INSUNITS"),
        (70, "4"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "BLOCKS"),
        (0, "BLOCK"),
        (8, "0"),
        (2, "BOLT"),
        (10, "0"),
        (20, "0"),
        (0, "CIRCLE"),
        (8, "Holes"),
        (10, "0"),
        (20, "0"),
        (40, "2"),
        (0, "ENDBLK"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ENTITIES"),
        (0, "LINE"),
        (8, "0"),
        (10, "0"),
        (20, "0"),
        (11, "10"),
        (21, "5"),
        (0, "LWPOLYLINE"),
        (8, "0"),
        (90, "3"),
        (70, "1"),
        (10, "0"),
        (20, "0"),
        (42, "0.5"),
        (10, "10"),
        (20, "0"),
        (10, "10"),
        (20, "10"),
        (0, "SPLINE"),
        (8, "0"),
        (70, "8"),
        (71, "3"),
        (72, "0"),
        (73, "0"),
        (74, "4"),
        (11, "0"),
        (21, "0"),
        (11, "1"),
        (21, "2"),
        (11, "3"),
        (21, "1"),
        (11, "4"),
        (21, "3"),
        (0, "INSERT"),
        (8, "0"),
        (2, "BOLT"),
        (10, "20"),
        (20, "20"),
        (70, "3"),
        (71, "2"),
        (44, "10"),
        (45, "10"),
        (0, "ENDSEC"),
        (0, "EOF"),
    ])
}

#[test]
fn every_cut_of_a_file_is_read_as_far_as_it_goes_or_refused() {
    let full = file();
    let whole = read(full.as_bytes()).unwrap();
    for cut in 0..full.len() {
        if let Ok(drawing) = read(&full.as_bytes()[..cut]) {
            assert!(
                drawing.entities.len() <= whole.entities.len(),
                "cut at {cut}: {} entities of {}",
                drawing.entities.len(),
                whole.entities.len()
            );
        }
    }
    // Cut where a record starts, everything before it is there: the line,
    // the closed polyline's three sides, the spline, the six cells of the
    // array (the file has no end of its section and none of its own then).
    for (cut, entities) in [
        (full.find("0\nLWPOLYLINE\n"), 1),
        (full.find("0\nSPLINE\n"), 4),
        (full.find("0\nINSERT\n"), 5),
        (full.rfind("0\nENDSEC\n"), 11),
    ] {
        let cut = cut.unwrap();
        let drawing = read(&full.as_bytes()[..cut]).unwrap();
        assert_eq!(drawing.entities, whole.entities[..entities], "cut at {cut}");
    }
}

#[test]
fn other_files_are_not_dxf() {
    // A PNG image, a zip archive and a compound file start as no DXF
    // group code does.
    assert!(read(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").is_err());
    assert!(read(b"PK\x03\x04\x14\0\0\0\x08\0").is_err());
    assert!(read(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0").is_err());
}
