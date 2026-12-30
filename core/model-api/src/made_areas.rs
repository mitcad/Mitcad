// SPDX-License-Identifier: MIT
//! `areas` in the answers of `add_feature`, `edit_feature` and `preview`
//! (mitcad#7513): what New Bodies and New Components make of each selected
//! area, so that a caller knows which body and which component came from
//! which profile without comparing geometry.

use serde_json::{Value, json};

use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, MadeArea};

/// Adds `areas` to `reply`: for each of `areas` its number, the profiles, or
/// the curves or edges, it is of, its bodies and, where there is one, its
/// component and that one's occurrence. Nothing when there are none.
pub(crate) fn add_to<K: Kernel>(reply: &mut Value, doc: &Document<K>, areas: &[MadeArea]) {
    if areas.is_empty() {
        return;
    }
    let rows: Vec<Value> = areas
        .iter()
        .map(|made| {
            let mut row = json!({"area": made.area, "bodies": made.bodies});
            if !made.profiles.is_empty() {
                row["profiles"] = made
                    .profiles
                    .iter()
                    .map(|p| json!({"sketch": p.sketch, "region": p.region}))
                    .collect();
            }
            if !made.curves.is_empty() {
                row["curves"] = made
                    .curves
                    .iter()
                    .map(|(sketch, curve)| json!({"sketch": sketch, "curve": curve.curve_name()}))
                    .collect();
            }
            if !made.edges.is_empty() {
                row["edges"] = made
                    .edges
                    .iter()
                    .map(|(body, edge)| json!({"body": body, "edge": edge.to_string()}))
                    .collect();
            }
            if let Some(component) = made.component {
                row["component"] = json!(component);
                // (A previewed one is not in the design yet.)
                if let Some(o) = doc.assembly().occurrences_of(component).next() {
                    row["occurrence"] = json!(o.uid);
                }
            }
            row
        })
        .collect();
    reply["areas"] = json!(rows);
}
