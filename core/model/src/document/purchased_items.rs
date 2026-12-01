// SPDX-License-Identifier: MIT
//! Purchased items of a design (mitcad#2913; `commands.md`, "Purchased
//! items of a design"): what is bought or cut beside the design's bodies
//! (magnets, pins cut from filament, screws), each a row with a
//! designation, a quantity and optionally a length, the quantity and the
//! length expressions of the design's parameters, and optionally a
//! supplier, a part number and a product page as library parts have them.
//!
//! - The design keeps them as written ([`DocState::purchased_items`], the
//!   file's `purchased_items`). They are evaluated when they are listed
//!   ([`Document::purchased_item_rows`]), so that they follow every change
//!   of a parameter, a configuration row or an inserted component's
//!   options without being kept again.
//! - The bill of materials lists them as purchased rows of the part they
//!   belong to: the design's own of the root, once; those of a design
//!   inserted with options (a library part or a linked design with
//!   options, a BUILD part) of its component, as its options give them, as
//!   many times as the component is placed. A row whose quantity is 0 is
//!   left out.
//! - The quantity is a count: a number without a unit, not below 0; a
//!   fraction is rounded up to whole items. The length is a length (a bare
//!   number is in the design's length unit), more than 0; it is evaluated
//!   only while the quantity is more than 0.
//! - Their expressions are kept as bindings' are (`bindings.rs`): renames
//!   of parameters and tables rewrite them, and a parameter they use cannot
//!   be deleted.
//! - The commands `add_purchased_item`, `edit_purchased_item` and
//!   `remove_purchased_item` are each one undo step that recomputes
//!   nothing; a designation names one item of the design.

use serde::{Deserialize, Serialize};

use super::{DocState, Document, ModelError, invalid};
use crate::expr::{Dims, Expr, Value, with_decimal_points};
use crate::features::FeatureDef;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::parameters::Parameters;

/// The largest quantity of an item: more is taken for a mistake.
pub const MAX_PURCHASED_QUANTITY: f64 = 1_000_000.0;

/// How far below a whole number a count may be and still be that number
/// (a quantity computed from lengths).
const COUNT_TOLERANCE: f64 = 1e-6;

/// A purchased item of a design as it keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurchasedItem {
    /// What the bill of materials calls it; one item of the design each.
    pub designation: String,
    /// How many, per placement of the design: an expression of its
    /// parameters that gives a count.
    pub quantity: String,
    /// How long each is, when it is cut to a length: an expression of its
    /// parameters that gives a length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<String>,
    /// Who sells it, the supplier's article number and its product page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part_number: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier_url: String,
}

/// A purchased item as its design's parameters give it.
#[derive(Debug, Clone, PartialEq)]
pub struct PurchasedRow {
    pub designation: String,
    /// Per placement of the design.
    pub quantity: usize,
    /// In millimetres.
    pub length: Option<f64>,
    pub supplier: String,
    pub part_number: String,
    pub supplier_url: String,
}

/// A change of a purchased item (`edit_purchased_item`): what is None
/// stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurchasedItemEdit {
    pub designation: Option<String>,
    pub quantity: Option<String>,
    /// The empty text removes the length.
    pub length: Option<String>,
    pub supplier: Option<String>,
    pub part_number: Option<String>,
    pub supplier_url: Option<String>,
}

/// The count a quantity's expression gives.
fn quantity_of(parameters: &Parameters, text: &str) -> Result<usize, String> {
    let value = parameters
        .table()
        .evaluate_value(text)
        .map_err(|e| format!("the quantity cannot be worked out: {e}"))?;
    match value {
        Value::Number(q) if q.dims == Dims::NONE => {
            if !q.value.is_finite() {
                Err("the quantity is not a number".to_owned())
            } else if q.value < -COUNT_TOLERANCE {
                Err("the quantity is less than 0".to_owned())
            } else if q.value > MAX_PURCHASED_QUANTITY {
                Err("the quantity is more than a million".to_owned())
            } else {
                // Whole items: a fraction is rounded up.
                Ok((q.value - COUNT_TOLERANCE).ceil().max(0.0) as usize)
            }
        }
        Value::Number(_) => {
            Err("the quantity has a unit; it must be a count, a number without a unit".to_owned())
        }
        Value::Text(_) => {
            Err("the quantity gives a text; it must be a count, a number without a unit".to_owned())
        }
    }
}

/// The length in millimetres a length's expression gives.
fn length_of(parameters: &Parameters, text: &str) -> Result<f64, String> {
    let value = parameters
        .table()
        .evaluate_value(text)
        .map_err(|e| format!("the length cannot be worked out: {e}"))?;
    let millimetres = match value {
        Value::Number(q) if q.dims == Dims::LENGTH => q.value,
        // A bare number is in the design's length unit.
        Value::Number(q) if q.dims == Dims::NONE => {
            q.value * parameters.context().default_length_unit.millimetres()
        }
        Value::Number(_) => return Err("the length must be a length".to_owned()),
        Value::Text(_) => return Err("the length gives a text; it must be a length".to_owned()),
    };
    if !(millimetres.is_finite() && millimetres > 0.0) {
        return Err("the length must be more than 0".to_owned());
    }
    Ok(millimetres)
}

impl PurchasedItem {
    /// The item's expressions.
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.quantity.as_str()).chain(self.length.as_deref())
    }

    /// Runs `edit` on each of the item's expressions.
    pub(crate) fn edit_texts<F: FnMut(&mut String)>(&mut self, edit: &mut F) {
        edit(&mut self.quantity);
        if let Some(length) = &mut self.length {
            edit(length);
        }
    }

    /// Whether an expression of the item refers to the parameter `name`.
    fn uses(&self, name: &str) -> bool {
        self.texts()
            .any(|text| Expr::parse(text).is_ok_and(|expr| expr.references().contains(&name)))
    }

    /// The item as `parameters` give it, or why they give nothing. The
    /// length is worked out only while the quantity is more than 0 (an
    /// item turned off may leave its length without a meaning).
    pub fn evaluate(&self, parameters: &Parameters) -> Result<PurchasedRow, String> {
        let quantity = quantity_of(parameters, &self.quantity)?;
        let length = match &self.length {
            Some(text) if quantity > 0 => Some(length_of(parameters, text)?),
            Some(text) => length_of(parameters, text).ok(),
            None => None,
        };
        Ok(PurchasedRow {
            designation: self.designation.clone(),
            quantity,
            length,
            supplier: self.supplier.clone(),
            part_number: self.part_number.clone(),
            supplier_url: self.supplier_url.clone(),
        })
    }
}

/// An expression as an item keeps it: trimmed, with decimal points.
fn kept_expression(text: &str) -> String {
    with_decimal_points(text.trim()).into_owned()
}

impl DocState {
    /// The purchased item a designation names, by its index.
    fn purchased_item_index(&self, designation: &str) -> Result<usize, ModelError> {
        let designation = designation.trim();
        self.purchased_items
            .iter()
            .position(|item| item.designation == designation)
            .ok_or_else(|| invalid(format!("the design has no purchased item {designation}")))
    }

    /// An item as the design keeps it (trimmed, decimal points), or why it
    /// cannot be kept: no designation, a designation another item of the
    /// design has (`other` than the item at `own`), no quantity, or a
    /// quantity or a length the design's parameters do not work out.
    fn checked_purchased_item(
        &self,
        mut item: PurchasedItem,
        own: Option<usize>,
    ) -> Result<PurchasedItem, ModelError> {
        item.designation = item.designation.trim().to_owned();
        item.quantity = kept_expression(&item.quantity);
        item.length = item
            .length
            .as_deref()
            .map(kept_expression)
            .filter(|text| !text.is_empty());
        item.supplier = item.supplier.trim().to_owned();
        item.part_number = item.part_number.trim().to_owned();
        item.supplier_url = item.supplier_url.trim().to_owned();
        if item.designation.is_empty() {
            return Err(invalid("a purchased item needs a designation"));
        }
        if item.quantity.is_empty() {
            return Err(invalid("a purchased item needs a quantity"));
        }
        let taken = self
            .purchased_items
            .iter()
            .enumerate()
            .any(|(i, other)| Some(i) != own && other.designation == item.designation);
        if taken {
            return Err(invalid(format!(
                "the design has a purchased item {} already",
                item.designation
            )));
        }
        item.evaluate(&self.parameters).map_err(invalid)?;
        Ok(item)
    }

    /// The purchased items that use a parameter, for refusing its delete:
    /// `the purchased item Magnet`.
    pub(crate) fn purchased_item_users(&self, name: &str) -> Vec<String> {
        self.purchased_items
            .iter()
            .filter(|item| item.uses(name))
            .map(|item| format!("the purchased item {}", item.designation))
            .collect()
    }

    /// The source design a component with options is made from: a derived
    /// part's (inserted with options, a BUILD part), or a design linked
    /// with its components and options (mitcad#2695). None for another
    /// component.
    fn options_source_of(&self, component: ComponentUid) -> Option<crate::build::SourceId> {
        if let Some(part) = self.options_part(component) {
            return match &self.entry(part)?.def {
                FeatureDef::DerivedPart(def) => Some(def.source),
                _ => None,
            };
        }
        let c = self.assembly.component(component)?;
        if c.library.is_some() {
            return None;
        }
        Some(c.link.as_ref()?.tree.as_ref()?.options.as_ref()?.source)
    }
}

/// An item with what its parameters give, or why they give nothing.
pub type EvaluatedItem = (PurchasedItem, Result<PurchasedRow, String>);

impl<K: Kernel> Document<K> {
    /// The design's own purchased items, as kept.
    pub fn purchased_items(&self) -> &[PurchasedItem] {
        &self.state.purchased_items
    }

    /// The purchased items of the root (the design's own, with its
    /// parameters) or of a component made from a source design with
    /// options (the source's, with the values the component's options give
    /// its parameters), each with what it gives. None for another
    /// component; a component whose options cannot be worked out gives its
    /// items with why.
    pub fn purchased_items_of(&self, component: ComponentUid) -> Option<Vec<EvaluatedItem>> {
        fn evaluated(items: &[PurchasedItem], parameters: &Parameters) -> Vec<EvaluatedItem> {
            items
                .iter()
                .map(|item| (item.clone(), item.evaluate(parameters)))
                .collect()
        }
        if component.is_root() {
            return Some(evaluated(
                &self.state.purchased_items,
                &self.state.parameters,
            ));
        }
        let source = self.state.options_source_of(component)?;
        let design = self
            .state
            .library_sources
            .get(source)
            .and_then(|s| s.design.state().ok());
        // A source without items needs no options worked out.
        if design
            .as_ref()
            .is_none_or(|design| design.purchased_items.is_empty())
        {
            return Some(Vec::new());
        }
        let options = self.component_options(component)?;
        Some(match &options.configured {
            Some(configured) => evaluated(
                &configured.state.purchased_items,
                &configured.state.parameters,
            ),
            None => {
                let why = options
                    .error
                    .clone()
                    .unwrap_or_else(|| "the component's options cannot be worked out".to_owned());
                design
                    .map(|design| {
                        design
                            .purchased_items
                            .iter()
                            .map(|item| (item.clone(), Err(why.clone())))
                            .collect()
                    })
                    .unwrap_or_default()
            }
        })
    }

    /// The purchased items the bill of materials lists, by the component
    /// they belong to, per placement of it: the root's own first, then
    /// those of each component made from a source design with options, in
    /// the components' order. Items whose quantity is 0, and those that
    /// cannot be worked out, are left out.
    pub fn purchased_item_rows(&self) -> Vec<(ComponentUid, PurchasedRow)> {
        let components = std::iter::once(ComponentUid::ROOT)
            .chain(self.state.assembly.components.iter().map(|c| c.uid));
        let mut rows = Vec::new();
        for component in components {
            for (_, row) in self.purchased_items_of(component).unwrap_or_default() {
                if let Ok(row) = row
                    && row.quantity > 0
                {
                    rows.push((component, row));
                }
            }
        }
        rows
    }

    /// Adds a purchased item to the design: one undo step that recomputes
    /// nothing. Refused without a designation or a quantity, with a
    /// designation another item has, and with a quantity or a length the
    /// design's parameters do not work out.
    pub fn add_purchased_item(&mut self, item: PurchasedItem) -> Result<PurchasedItem, ModelError> {
        self.state.editable(ComponentUid::ROOT)?;
        let item = self.state.checked_purchased_item(item, None)?;
        let label = format!("Add Purchased Item {}", item.designation);
        let kept = item.clone();
        self.apply_with(|state| {
            state.purchased_items.push(item);
            Ok((label, (), false))
        })?;
        Ok(kept)
    }

    /// Changes a purchased item of the design: one undo step that
    /// recomputes nothing, refused as [`Document::add_purchased_item`]
    /// refuses.
    pub fn edit_purchased_item(
        &mut self,
        designation: &str,
        edit: PurchasedItemEdit,
    ) -> Result<PurchasedItem, ModelError> {
        self.state.editable(ComponentUid::ROOT)?;
        let index = self.state.purchased_item_index(designation)?;
        let old = self.state.purchased_items[index].clone();
        let mut item = old.clone();
        if let Some(designation) = edit.designation {
            item.designation = designation;
        }
        if let Some(quantity) = edit.quantity {
            item.quantity = quantity;
        }
        if let Some(length) = edit.length {
            item.length = Some(length);
        }
        if let Some(supplier) = edit.supplier {
            item.supplier = supplier;
        }
        if let Some(part_number) = edit.part_number {
            item.part_number = part_number;
        }
        if let Some(url) = edit.supplier_url {
            item.supplier_url = url;
        }
        let item = self.state.checked_purchased_item(item, Some(index))?;
        if item == old {
            return Ok(item);
        }
        let label = format!("Edit Purchased Item {}", old.designation);
        let kept = item.clone();
        self.apply_with(|state| {
            state.purchased_items[index] = item;
            Ok((label, (), false))
        })?;
        Ok(kept)
    }

    /// Removes a purchased item of the design: one undo step that
    /// recomputes nothing.
    pub fn remove_purchased_item(&mut self, designation: &str) -> Result<(), ModelError> {
        self.state.editable(ComponentUid::ROOT)?;
        let index = self.state.purchased_item_index(designation)?;
        let label = format!(
            "Remove Purchased Item {}",
            self.state.purchased_items[index].designation
        );
        self.apply_with(|state| {
            state.purchased_items.remove(index);
            Ok((label, (), false))
        })
    }
}
