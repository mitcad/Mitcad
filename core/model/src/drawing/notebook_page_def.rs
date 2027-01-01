// SPDX-License-Identifier: MIT
//! A page of the Notebook, or one section of it, on a drawing's sheet
//! (mitcad#8137). It is a text note of its sheet
//! ([`super::annotate_def::SheetNote`] with a `notebook_page`), as a custom
//! table is one: it has the note's id, place (its frame's upper left corner,
//! mm on the sheet), text height, style and colors, and moves, copies and
//! deletes as a note does. It keeps no words of its own: what it shows is the
//! page as it is now. The drawing crate lays it out (`mitcad-model-drawing`,
//! its `notebook_page`).

use serde::{Deserialize, Serialize};

use super::P2;

/// A new frame's width and height, mm on the sheet.
pub const PAGE_FRAME: P2 = [90.0, 60.0];
/// The narrowest and lowest a frame gets, and the widest and highest, mm.
pub const PAGE_FRAME_LEAST: f64 = 10.0;
pub const PAGE_FRAME_MOST: f64 = 10_000.0;

/// Which page a note shows, and the frame it is written in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedPage {
    /// The number of the page's id `N<n>`. 0 in a drawing copied from another
    /// design, whose pages stayed there.
    pub page: u32,
    /// The heading whose section is shown, with the headings under it; the
    /// whole page when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// The frame's width and height, mm on the sheet, whatever the text's
    /// height.
    pub size: P2,
}

impl PlacedPage {
    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let fits = |v: &f64| v.is_finite() && (PAGE_FRAME_LEAST..=PAGE_FRAME_MOST).contains(v);
        if !self.size.iter().all(fits) {
            return Err(format!(
                "a page's frame is {PAGE_FRAME_LEAST} mm to {PAGE_FRAME_MOST} mm wide and high"
            ));
        }
        if self.section.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err("a page's section is named by its heading".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_has_a_size_that_can_be_drawn() {
        let mut placed = PlacedPage {
            page: 3,
            section: None,
            size: PAGE_FRAME,
        };
        placed.check().unwrap();
        for size in [[f64::NAN, 60.0], [90.0, 0.0], [90.0, 1e9]] {
            placed.size = size;
            assert!(placed.check().is_err(), "{size:?}");
        }
        placed.size = PAGE_FRAME;
        placed.section = Some(" ".to_owned());
        assert!(placed.check().is_err());
    }
}
