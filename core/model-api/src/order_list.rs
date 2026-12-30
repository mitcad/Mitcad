// SPDX-License-Identifier: MIT
//! The `order_list` query (mitcad#6166, `mitcad_model::order_list`; see
//! `reference/linked-designs.md`, "Order lists"): the Bill of Materials as
//! one supplier's order, and the `parts_list` query's `order_parts` it is
//! made of. The library command `order_list` (`mitcad-vcs`) makes the same
//! list from rows given to it: those the application's window shows, of
//! several designs too.

use std::collections::BTreeMap;

use mitcad_model_build::CutListOptions;
use mitcad_model_build::prelude::*;
use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::libraries::{RowExtras, filter_parts_list};
use super::prelude::*;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::order_list::{
    GivenPacks, NamedArticle, OrderCode, OrderPart, OrderRequest, order_list, parts_of_rows,
};
use mitcad_model::{BomNeed, BomView, Document, PartsListRow};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OrderListQuery {
    /// The supplier's id or name; left out: one of `shops`, else the one
    /// that sells the most of the parts.
    #[serde(default)]
    supplier: String,
    /// The region the articles are bought in: two letters (`FI`).
    #[serde(default)]
    region: String,
    /// The suppliers bought from, by their ids.
    #[serde(default)]
    shops: Vec<String>,
    /// Suppliers whose part numbers mean packs, besides those of MitCad's
    /// list that say so, and the packs to order (mitcad#6313).
    #[serde(default)]
    pack_suppliers: Vec<String>,
    #[serde(default)]
    packs: Vec<GivenPacks>,
    /// The Bill of Materials' filters and view, as `parts_list` takes them.
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    bom_structure: Vec<String>,
    #[serde(default)]
    view: Option<String>,
    /// An upload form of the supplier to write the list in, and its files'
    /// name.
    #[serde(default)]
    form: String,
    #[serde(default)]
    file_name: String,
}

/// The `parts_list` query's answer without its welds: the list or the view
/// asked for, its rows filtered, each with the `extras` asked for.
pub(crate) fn parts_list_answer<K: Kernel>(
    doc: &Document<K>,
    properties: &[String],
    group_identical: bool,
    kind: &[String],
    bom_structure: &[String],
    view: Option<&str>,
    extras: RowExtras,
) -> Result<Value, ApiError> {
    let list = match view.map(str::trim) {
        None | Some("") | Some("list") => doc.bom_list_with(properties, group_identical, extras),
        Some("structured") => {
            doc.bom_view_with(properties, BomView::Structured, group_identical, extras)
        }
        Some("parts") => doc.bom_view_with(properties, BomView::Parts, group_identical, extras),
        Some(other) => {
            return Err(ApiError(format!(
                "there is no view {other}; the views are list, structured and parts"
            )));
        }
    };
    filter_parts_list(list, kind, bom_structure)
}

/// The machining codes each profile cut to length is ordered with, one
/// piece's (mitcad#7472; the cut list's `codes`).
pub(crate) fn ordered_codes<K: Kernel>(
    doc: &Document<K>,
) -> BTreeMap<ComponentUid, Vec<OrderCode>> {
    let mut out = BTreeMap::new();
    for row in doc.build_cut_list(CutListOptions::default()).rows {
        let mut codes: Vec<OrderCode> = Vec::new();
        for end in row.codes.iter().flatten() {
            let Some(code) = &end.code else {
                continue;
            };
            match codes.iter_mut().find(|c| &c.code == code) {
                Some(known) => known.pieces += 1,
                None => codes.push(OrderCode {
                    code: code.clone(),
                    name: end.name.clone(),
                    pieces: 1,
                }),
            }
        }
        if !codes.is_empty() {
            out.extend(row.components.iter().map(|c| (*c, codes.clone())));
        }
    }
    out
}

/// A row's `order_parts`: the parts it stands for, those placed. `list` is
/// the design's parts list, `codes` its [`ordered_codes`].
pub(crate) fn order_parts<K: Kernel>(
    doc: &Document<K>,
    needs: &[BomNeed],
    list: &[PartsListRow],
    codes: &BTreeMap<ComponentUid, Vec<OrderCode>>,
) -> Value {
    let parts: Vec<OrderPart> = needs
        .iter()
        .filter(|need| need.quantity > 0)
        .map(|need| {
            let row = list.iter().find(|row| row.component == need.component);
            let mut part = doc.order_part(need, row);
            if need.body.is_none() {
                part.codes = codes.get(&need.component).cloned().unwrap_or_default();
            }
            part
        })
        .collect();
    json!(parts)
}

/// A purchased row (a purchased item, a printable bearing's hardware) with
/// its `order_parts`: itself, by the supplier and part number it names.
pub(crate) fn with_order_part(mut row: Value) -> Value {
    let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
    let named = NamedArticle {
        supplier: text("supplier"),
        part_number: text("part_number"),
        url: text("supplier_url"),
        own: true,
    };
    let part = OrderPart {
        name: text("name"),
        designation: text("designation"),
        quantity: row["quantity"].as_u64().unwrap_or(0) as usize,
        kind: text("kind"),
        bom_structure: text("bom_structure"),
        purchased: true,
        named: if named.supplier.is_empty() && named.part_number.is_empty() {
            Vec::new()
        } else {
            vec![named]
        },
        ..OrderPart::default()
    };
    row["order_parts"] = json!([part]);
    row
}

pub(crate) fn order_list_json<K: Kernel>(
    doc: &Document<K>,
    query: OrderListQuery,
) -> Result<Value, ApiError> {
    let answer = parts_list_answer(
        doc,
        &[],
        false,
        &query.kind,
        &query.bom_structure,
        query.view.as_deref(),
        RowExtras {
            order: true,
            ..RowExtras::default()
        },
    )?;
    let rows = answer["rows"].as_array().cloned().unwrap_or_default();
    let request = OrderRequest {
        supplier: query.supplier,
        region: query.region,
        shops: query.shops,
        pack_suppliers: query.pack_suppliers,
        packs: query.packs,
        form: query.form,
        file_name: query.file_name,
    };
    let list = order_list(&parts_of_rows(&rows), &request).map_err(ApiError)?;
    Ok(json!(list))
}
