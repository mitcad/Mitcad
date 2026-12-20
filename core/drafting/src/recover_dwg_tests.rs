// SPDX-License-Identifier: MIT
//! Recover of a damaged DWG drawing in the drafting crate (mitcad#5325):
//! an R2007 drawing cut short read as far as it goes, audited with its
//! defects fixed, and what was mended said in words.

use mitcad_dwg::{Version, sample2d};

use super::{Repair, dwg};

#[test]
fn an_r2007_drawing_cut_short_is_recovered_audited_and_said_in_words() {
    let bytes = sample2d::drawing(Version::R2007);
    // Cut in its last quarter: in the objects' pages or the section map
    // after them, which is lost.
    let cut = &bytes[..bytes.len() * 3 / 4];
    let (_, recovery) = dwg(cut).unwrap();
    assert_eq!(recovery.count(Repair::CutShort), 1, "{recovery:?}");
    assert_eq!(recovery.count(Repair::PagesScanned), 1, "{recovery:?}");
    assert!(recovery.audited.fixed, "{recovery:?}");
    let summary = recovery.summary();
    assert!(summary.starts_with("Recovered "), "{summary}");
    assert!(
        summary.contains("the file is cut short: read up to its end"),
        "{summary}"
    );
    assert!(summary.ends_with('.'), "{summary}");
    // No offset in the words; where each fault was is in the details.
    assert!(!summary.contains("0x"), "{summary}");
    assert!(!recovery.details.is_empty(), "{recovery:?}");
}
