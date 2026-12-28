// SPDX-License-Identifier: MIT
//! What names a part on paper (mitcad#7224): a component's property with
//! the design's in its place where a title block takes it. A drawing's
//! title block and the CNC setup sheet both read it here, so that the same
//! part has the same number, description and author on each.

use super::Document;
use crate::drawing::DecimalSeparator;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;

/// The root's property set that holds the design's summary (mitcad#1088,
/// Design Properties…).
pub const SUMMARY_SET: &str = "Summary";

impl<K: Kernel> Document<K> {
    /// The text of a component's property `key` (`Key` or `Set/Key`:
    /// stored, from its library or linked design, or worked out), its
    /// numbers with `separator`; none when it is empty. Without one a
    /// `Description` is the summary's Comments, the component's and then
    /// the design's, and an `Author` the design's summary's: with no
    /// `component` that alone.
    pub fn title_text(
        &self,
        component: Option<ComponentUid>,
        key: &str,
        separator: DecimalSeparator,
    ) -> Option<String> {
        let filled = |v: &String| !v.trim().is_empty();
        let property = |key: &str| {
            component
                .and_then(|c| self.component_property_for_title(c, key, separator))
                .filter(filled)
        };
        // The design's summary: the root's set Summary.
        let summary = |key: &str| {
            self.component_stored_property(ComponentUid::ROOT, &format!("{SUMMARY_SET}/{key}"))
                .filter(filled)
        };
        let own = property(key);
        if key.eq_ignore_ascii_case("description") {
            own.or_else(|| property(&format!("{SUMMARY_SET}/Comments")))
                .or_else(|| summary("Comments"))
        } else if key.eq_ignore_ascii_case("author") {
            own.or_else(|| summary("Author"))
        } else {
            own
        }
    }
}
