// SPDX-License-Identifier: MIT
//! What `features/shaft_groove.rs` of the model and this crate both use.

/// A length for a message or a callout: at most four decimals.
pub fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
