// SPDX-License-Identifier: MIT
//! A drawing's default sheet names (`Sheet1`, `Sheet2`, …): numbered again
//! in the sheets' order after they were moved (mitcad#3650), and the next
//! free one for a sheet added or duplicated.
//!
//! A name is a default one when it is `Sheet` followed by digits only
//! (`Sheet3`, `Sheet12`); every other name is the user's own and is kept.

use super::def::Drawing;

/// Whether a sheet's name is a default one: `Sheet` and digits.
pub fn is_default_sheet_name(name: &str) -> bool {
    name.strip_prefix("Sheet")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

impl Drawing {
    /// Renames each sheet with a default name to `Sheet` and its place in
    /// the drawing, from 1 (mitcad#3650): a custom-named sheet keeps its
    /// name and its place counts, so the default names after it number on
    /// from it. How many names changed; none when each already matches.
    pub fn renumber_sheets(&mut self) -> usize {
        let mut renamed = 0;
        for (i, sheet) in self.sheets.iter_mut().enumerate() {
            if !is_default_sheet_name(&sheet.name) {
                continue;
            }
            let numbered = format!("Sheet{}", i + 1);
            if sheet.name != numbered {
                sheet.name = numbered;
                renamed += 1;
            }
        }
        renamed
    }

    /// The first `Sheet<n>` no sheet of the drawing has.
    pub fn free_sheet_name(&self) -> String {
        (1..)
            .map(|n| format!("Sheet{n}"))
            .find(|n| !self.sheets.iter().any(|s| s.name == *n))
            .expect("a free name")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::def::{DrawingSheet, DrawingUid};
    use crate::ids::ComponentUid;

    fn drawing(names: &[&str]) -> Drawing {
        Drawing {
            uid: DrawingUid(1),
            name: "Drawing1".to_owned(),
            component: ComponentUid::ROOT,
            sheets: names.iter().map(|n| DrawingSheet::new(*n).into()).collect(),
            revisions: Vec::new(),
            exported: 0,
            defaults: Default::default(),
            cut_sheet: None,
            instructions: None,
            drafting: Default::default(),
        }
    }

    fn names(d: &Drawing) -> Vec<&str> {
        d.sheets.iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn default_names_are_sheet_and_digits() {
        assert!(is_default_sheet_name("Sheet1"));
        assert!(is_default_sheet_name("Sheet12"));
        assert!(is_default_sheet_name("Sheet03"));
        assert!(!is_default_sheet_name("Sheet"));
        assert!(!is_default_sheet_name("Sheet 1"));
        assert!(!is_default_sheet_name("sheet1"));
        assert!(!is_default_sheet_name("Sheet1a"));
        assert!(!is_default_sheet_name("Assembly"));
    }

    #[test]
    fn default_names_follow_the_order_and_custom_names_stay() {
        // The third sheet dragged to the front: each of the three moves.
        let mut d = drawing(&["Sheet3", "Sheet1", "Sheet2"]);
        assert_eq!(d.renumber_sheets(), 3);
        assert_eq!(names(&d), ["Sheet1", "Sheet2", "Sheet3"]);
        let mut d = drawing(&["Sheet4", "Assembly", "Sheet1", "Parts"]);
        assert_eq!(d.renumber_sheets(), 2);
        assert_eq!(names(&d), ["Sheet1", "Assembly", "Sheet3", "Parts"]);
        // Already numbered: nothing changes.
        assert_eq!(d.renumber_sheets(), 0);
        assert_eq!(names(&d), ["Sheet1", "Assembly", "Sheet3", "Parts"]);
    }

    #[test]
    fn the_free_name_is_the_first_one_not_taken() {
        assert_eq!(drawing(&["Sheet1", "Sheet3"]).free_sheet_name(), "Sheet2");
        assert_eq!(drawing(&["Assembly"]).free_sheet_name(), "Sheet1");
    }
}
