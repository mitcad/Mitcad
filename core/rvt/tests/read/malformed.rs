// SPDX-License-Identifier: MIT
//! Damaged `.rvt`/`.rfa` files (mitcad#939), made from the small
//! synthetic files of `testfile` and cut short. Each is read as far
//! as it goes or refused, never a panic. (The schema's and the
//! records' own damage is tested beside their readers: `schema.rs`,
//! `walk.rs`, `gzip.rs`.)

use mitcad_rvt::elements::Model;
use mitcad_rvt::{RvtFile, testfile};

/// Reads what the import reads, as far as it goes.
fn read_all(data: Vec<u8>) {
    let Ok(file) = RvtFile::parse(data) else {
        return;
    };
    let _ = file.part_atom();
    let _ = file.external_files();
    let _ = file.preview();
    if let Ok(schema) = file.schema() {
        let _ = Model::read(&file, &schema);
    }
}

#[test]
fn every_cut_of_a_project_and_a_family_is_read_as_far_as_it_goes_or_refused() {
    for full in [testfile::project(), testfile::family()] {
        // A prime step reaches every part of the sectors.
        for cut in (0..full.len()).step_by(97) {
            read_all(full[..cut].to_vec());
        }
        // The last sector, byte by byte.
        for cut in full.len().saturating_sub(600)..full.len() {
            read_all(full[..cut].to_vec());
        }
        read_all(full);
    }
}
