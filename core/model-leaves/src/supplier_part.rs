// SPDX-License-Identifier: MIT
//! What `library.rs` of the model and this crate both use.

use serde::{Deserialize, Serialize};

/// A supplier's article of a configuration row (mitcad#949, the manifest's
/// `supplier_parts`): the supplier's id in the library's `suppliers`, its
/// part number in the supplier's own form, the material and finish, and
/// the date it was checked (`2026-10-30`). No price and no address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplierPart {
    pub supplier: String,
    /// The supplier's name for people (`Würth`): from the library's
    /// `suppliers`, filled in where the part is read (not in a manifest).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier_name: String,
    #[serde(default)]
    pub part_number: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub finish: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub checked: String,
    /// The one region the article is sold under this part number in
    /// (mitcad#950: an ISO 3166-1 alpha-2 code, `FI`), only where the
    /// supplier's part numbers differ by country; empty: every region.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub region: String,
    /// A number of the user's own list (mitcad#6168,
    /// [`crate::part_numbers`]), put beside the library's when the articles
    /// are shown: never in a library or a design. With it, the pieces in a
    /// pack and the product's page (https) the list gives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub product_page: String,
}

impl SupplierPart {
    /// `Würth 0084 6 8 (8.8 zinc-plated)`: the supplier's name (else its
    /// id), the part number, the material and finish in brackets; a number
    /// of the user's own list says so: `Acme 12 34 (A2, my number)`.
    pub fn text(&self) -> String {
        let who = if self.supplier_name.trim().is_empty() {
            self.supplier.trim()
        } else {
            self.supplier_name.trim()
        };
        let mut text = format!("{who} {}", self.part_number.trim());
        let what: Vec<&str> = [self.material.trim(), self.finish.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        let mut notes = Vec::new();
        if !what.is_empty() {
            notes.push(what.join(" "));
        }
        if self.own {
            notes.push("my number".to_owned());
        }
        if !notes.is_empty() {
            text.push_str(&format!(" ({})", notes.join(", ")));
        }
        text.trim().to_owned()
    }
}
