// SPDX-License-Identifier: MIT
//! Damaged `.dwg` drawings (mitcad#939), made from the synthetic test
//! drawing of `testfile`: cut short or overwritten in places in each
//! container layout, with a version id that is no drawing's, or with a
//! section declaring more than the file holds. Each is read as far as it
//! goes or refused, never a panic. (Damaged pages of the R2007 layout are
//! tested in `r2007.rs`.)

use mitcad_dwg::scene::Scene;
use mitcad_dwg::{DwgError, Version, testfile};

/// A drawing of each container layout.
const LAYOUTS: [Version; 4] = [
    Version::R2000,
    Version::R2004,
    Version::R2007,
    Version::R2018,
];

/// Reads what the import worker reads before it builds any geometry:
/// whether the file's sections were read at all.
fn read_all(data: &[u8]) -> bool {
    let Ok(file) = mitcad_dwg::read(data) else {
        return false;
    };
    let _ = mitcad_dwg::flat::drawing(&file);
    let _ = Scene::of(&file).plan();
    true
}

/// The object map (R2000) and the page and section maps (R2004 on) are a
/// file's last bytes and the first ones the reader needs: a file cut short
/// is refused, never taken as a whole drawing.
#[test]
fn every_cut_of_a_drawing_is_refused() {
    let drawing = testfile::test_drawing();
    for version in LAYOUTS {
        let full = testfile::write(&drawing, version);
        assert!(read_all(&full), "{version}: the whole file");
        let len = full.len();
        let later = [len / 4, len / 2, 3 * (len / 4), len - 64];
        for cut in (0..0x500).chain(later) {
            assert!(
                mitcad_dwg::read(&full[..cut]).is_err(),
                "{version}: cut at {cut} of {len}"
            );
        }
    }
}

/// Eight bytes overwritten at a hundred places from the first section to
/// the maps, the file's length kept: the damage reaches the decompression,
/// the header variables, the classes, the objects and the scene (no
/// checksum is looked at), and each file is read as far as it goes or
/// refused, never a panic.
#[test]
fn a_drawing_damaged_anywhere_is_read_as_far_as_it_goes_or_refused() {
    let drawing = testfile::test_drawing();
    for version in LAYOUTS {
        let full = testfile::write(&drawing, version);
        let (first, places) = (0x100, 100);
        let mut read = 0;
        for k in 0..places {
            let at = first + k * (full.len() - first - 8) / places;
            let mut damaged = full.clone();
            damaged[at..at + 8].fill(0xff);
            read += usize::from(read_all(&damaged));
        }
        // Some of them get past the container, else nothing after it was
        // tried.
        assert!(read > 0, "{version}: every damaged file is refused");
    }
}

#[test]
fn version_ids_of_no_drawing_are_refused() {
    let mut data = testfile::write(&testfile::test_drawing(), Version::R2000);
    data[..6].copy_from_slice(b"PK\x03\x04\x14\0");
    assert!(matches!(mitcad_dwg::read(&data), Err(DwgError::NotDwg(_))));
    data[..6].copy_from_slice(b"AC1009");
    assert!(matches!(
        mitcad_dwg::read(&data),
        Err(DwgError::Unsupported(_))
    ));
    assert!(matches!(
        mitcad_dwg::read(b"AC10"),
        Err(DwgError::NotDwg(_))
    ));
}

#[test]
fn a_section_declaring_more_than_the_file_holds_is_corrupt() {
    let mut data = testfile::write(&testfile::test_drawing(), Version::R2000);
    // The first section locator's size (the R13 to R2000 file header: the
    // locator count at 0x15, then 9-byte locators from 0x19).
    data[0x19 + 5..0x19 + 9].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(mitcad_dwg::read(&data), Err(DwgError::Corrupt(_))));
    // More locators than the header has room for.
    let mut data = testfile::write(&testfile::test_drawing(), Version::R2000);
    data[0x15..0x19].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(mitcad_dwg::read(&data), Err(DwgError::Corrupt(_))));
}

/// The data storage of R2013 and later cut anywhere, its data segment's
/// declared end past the bytes left (mitcad#939: the `dwg_file` fuzz
/// target's finding, a record sliced past the section's end): an error,
/// never a panic.
#[test]
fn every_cut_of_a_data_storage_is_refused_or_read() {
    use mitcad_dwg::datastore::{brep_records, write};
    let asm = mitcad_asm::testdata::cube_blob();
    let records = vec![(0x2a, asm.clone()), (0x2b, b"not a body".to_vec())];
    let full = write(&records);
    for cut in 0..full.len() {
        if let Ok(read) = brep_records(&full[..cut]) {
            for bytes in read.values() {
                assert_eq!(bytes, &asm, "cut at {cut}");
            }
        }
    }
    assert_eq!(brep_records(&full).unwrap()[&0x2a], asm);
}
