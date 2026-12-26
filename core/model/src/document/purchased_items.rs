// SPDX-License-Identifier: MIT
//! Purchased items of a design (mitcad#2913; `reference/linked-designs.md`, "Purchased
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
//!   left out. A source taken whole by one derived part adds the items of
//!   the designs inside it (mitcad#2950).
//! - The quantity is a count: a number without a unit, not below 0; a
//!   fraction is rounded up to whole items. The length is a length (a bare
//!   number is in the design's length unit), more than 0; it is evaluated
//!   only while the quantity is more than 0.
//! - Their expressions are kept as bindings' are (`bindings.rs`): renames
//!   of parameters and tables rewrite them, and a parameter or a table they
//!   use cannot be deleted.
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

/// The purchased rows a component lists, for a link's component to take
/// (mitcad#2950).
pub(super) type StaleRows = (ComponentUid, Vec<PurchasedRow>);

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

/// A purchased item as its design's parameters give it. A component
/// inserted from a design without options keeps those of the design as
/// rows (mitcad#2941, [`crate::assembly::ComponentDef::purchased`]; the
/// file's `purchased` of a component).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurchasedRow {
    pub designation: String,
    /// Per placement of the design.
    pub quantity: usize,
    /// In millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part_number: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier_url: String,
}

impl PurchasedRow {
    /// Whether two rows are the same article: the designation, the length,
    /// the supplier, the part number and the product page.
    pub fn same_article(&self, other: &Self) -> bool {
        self.designation == other.designation
            && self.length.map(f64::to_bits) == other.length.map(f64::to_bits)
            && self.supplier == other.supplier
            && self.part_number == other.part_number
            && self.supplier_url == other.supplier_url
    }

    /// The row as an item written with its values (`3`, `98 mm`): what a
    /// component keeping rows lists in the `purchased_items` query.
    fn as_item(&self) -> PurchasedItem {
        PurchasedItem {
            designation: self.designation.clone(),
            quantity: self.quantity.to_string(),
            length: self
                .length
                .map(|mm| format!("{} mm", crate::expr::format_number_exact(mm))),
            supplier: self.supplier.clone(),
            part_number: self.part_number.clone(),
            supplier_url: self.supplier_url.clone(),
        }
    }
}

/// Rows merged into one per article, their quantities added.
fn merged(rows: impl IntoIterator<Item = PurchasedRow>) -> Vec<PurchasedRow> {
    let mut out: Vec<PurchasedRow> = Vec::new();
    for row in rows {
        match out.iter_mut().find(|r| r.same_article(&row)) {
            Some(r) => r.quantity = r.quantity.saturating_add(row.quantity),
            None => out.push(row),
        }
    }
    out
}

/// How many times a design places a component, through every occurrence
/// of the components it is in (the root once), as the parts list counts
/// them.
fn placements(
    assembly: &crate::assembly::Assembly,
    component: ComponentUid,
    memo: &mut std::collections::BTreeMap<ComponentUid, usize>,
    depth: usize,
) -> usize {
    if component.is_root() {
        return 1;
    }
    if let Some(n) = memo.get(&component) {
        return *n;
    }
    let parents: Vec<ComponentUid> = assembly
        .occurrences_of(component)
        .map(|o| o.parent)
        .collect();
    let n = if depth > 64 {
        0
    } else {
        parents
            .into_iter()
            .map(|p| placements(assembly, p, memo, depth + 1))
            .fold(0usize, usize::saturating_add)
    };
    memo.insert(component, n);
    n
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

    /// Whether `uses` holds for an expression of the item.
    fn any_expression(&self, uses: &dyn Fn(&Expr) -> bool) -> bool {
        self.texts()
            .any(|text| Expr::parse(text).is_ok_and(|expr| uses(&expr)))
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

    /// The purchased items with an expression for which `uses` holds (it
    /// names a parameter, or looks a value up in a table), for refusing the
    /// delete of what they use: `the purchased item Magnet`.
    pub(crate) fn purchased_item_users(&self, uses: &dyn Fn(&Expr) -> bool) -> Vec<String> {
        self.purchased_items
            .iter()
            .filter(|item| item.any_expression(uses))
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

    /// [`Document::purchased_items_of`] of a design's state: a design read
    /// to be linked or copied gives its components' items with it
    /// (mitcad#2941).
    pub(crate) fn purchased_items_of(&self, component: ComponentUid) -> Option<Vec<EvaluatedItem>> {
        fn evaluated(items: &[PurchasedItem], parameters: &Parameters) -> Vec<EvaluatedItem> {
            items
                .iter()
                .map(|item| (item.clone(), item.evaluate(parameters)))
                .collect()
        }
        if component.is_root() {
            return Some(evaluated(&self.purchased_items, &self.parameters));
        }
        let Some(source) = self.options_source_of(component) else {
            // A design inserted without options, or a component of one
            // (mitcad#2941): the rows its design gave it.
            let c = self.assembly.component(component)?;
            if c.purchased.is_empty() {
                return None;
            }
            return Some(
                c.purchased
                    .iter()
                    .map(|row| (row.as_item(), Ok(row.clone())))
                    .collect(),
            );
        };
        let design = self
            .library_sources
            .get(source)
            .and_then(|s| s.design.state().ok());
        // A source taken whole as one derived part holds the bodies of the
        // designs inside it too: their items come along (mitcad#2950). A
        // design linked with its components and options makes components
        // of its own for them, which list theirs.
        let whole = self.whole_derived_part(component);
        // A source without items needs no options worked out.
        if design.as_ref().is_none_or(|design| {
            design.purchased_items.is_empty() && !(whole && design.may_nest_purchased())
        }) {
            return Some(Vec::new());
        }
        let options = self.component_options(component)?;
        Some(match &options.configured {
            Some(configured) => {
                let mut items = evaluated(
                    &configured.state.purchased_items,
                    &configured.state.parameters,
                );
                if whole {
                    items.extend(
                        configured
                            .state
                            .nested_purchased_rows()
                            .into_iter()
                            .map(|row| (row.as_item(), Ok(row))),
                    );
                }
                items
            }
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

    /// The rows a component lists per placement of it: its items that
    /// are worked out, those whose quantity is 0 left out.
    pub(crate) fn purchased_rows_of(&self, component: ComponentUid) -> Vec<PurchasedRow> {
        self.purchased_items_of(component)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(_, row)| row.ok())
            .filter(|row| row.quantity > 0)
            .collect()
    }

    /// [`Document::purchased_item_rows`] of a design's state.
    pub(crate) fn purchased_item_rows(&self) -> Vec<(ComponentUid, PurchasedRow)> {
        std::iter::once(ComponentUid::ROOT)
            .chain(self.assembly.components.iter().map(|c| c.uid))
            .flat_map(|component| {
                self.purchased_rows_of(component)
                    .into_iter()
                    .map(move |row| (component, row))
            })
            .collect()
    }

    /// The rows an insert of this design without options gives the
    /// component standing for `from` (mitcad#2941): the root's own items
    /// with the design's parameters, and those of `from` when the insert
    /// stands for the design's one component (mitcad#2429).
    #[doc(hidden)]
    pub fn inserted_purchased_rows(&self, from: ComponentUid) -> Vec<PurchasedRow> {
        let mut rows = self.purchased_rows_of(ComponentUid::ROOT);
        if !from.is_root() {
            rows.extend(self.purchased_rows_of(from));
        }
        merged(rows)
    }

    /// Every row of this design, each times its component's placements in
    /// it, one per article (mitcad#2941): what a design linked as one base
    /// feature lists per placement of it, as it holds the bodies of all
    /// its components.
    pub(crate) fn all_purchased_rows(&self) -> Vec<PurchasedRow> {
        let mut rows = self.purchased_rows_of(ComponentUid::ROOT);
        rows.extend(self.nested_purchased_rows());
        merged(rows)
    }

    /// The rows of this design's components (not its root's), each times
    /// the component's placements in it, one per article (mitcad#2950):
    /// what the designs inside it add when it is taken whole, as one base
    /// feature or one derived part.
    pub(crate) fn nested_purchased_rows(&self) -> Vec<PurchasedRow> {
        let mut memo = std::collections::BTreeMap::new();
        let mut rows = Vec::new();
        for component in self.assembly.components.iter().map(|c| c.uid) {
            if component.is_root() {
                continue;
            }
            let own = self.purchased_rows_of(component);
            if own.is_empty() {
                continue;
            }
            let placed = placements(&self.assembly, component, &mut memo, 0);
            for mut row in own {
                row.quantity = row.quantity.saturating_mul(placed);
                if row.quantity > 0 {
                    rows.push(row);
                }
            }
        }
        merged(rows)
    }

    /// Whether a component of this design may list purchased items: one
    /// that keeps rows, or one made from a design with options
    /// (mitcad#2950). Tells cheaply that a source taken whole needs its
    /// options worked out for the designs inside it.
    fn may_nest_purchased(&self) -> bool {
        self.assembly
            .components
            .iter()
            .any(|c| !c.purchased.is_empty() || self.options_source_of(c.uid).is_some())
    }

    /// Whether a component is made by a derived part (inserted with
    /// options, a BUILD part) that takes every body of its source: the
    /// bodies of the designs inside the source with them (mitcad#2950).
    /// False for one part of a library design of several parts
    /// (mitcad#2909) and for a design linked with its components.
    fn whole_derived_part(&self, component: ComponentUid) -> bool {
        self.options_part(component)
            .and_then(|part| self.entry(part))
            .is_some_and(|e| matches!(&e.def, FeatureDef::DerivedPart(d) if d.bodies.is_empty()))
    }

    /// The rows the link of `component` gives its components as `source`
    /// (the linked design as read for it: its file's, in its row and
    /// options) lists them (mitcad#2950), as reading the link again gives
    /// them: linked as one base feature, every row of the design; linked
    /// with its components, the root's (with its one component's when it
    /// stands for that) of the linked component and each component's of
    /// the component made for it; chosen parts, the root none.
    pub(super) fn link_purchased_rows(
        component: ComponentUid,
        link: &crate::assembly::ExternalLink,
        source: &DocState,
    ) -> Vec<StaleRows> {
        let Some(tree) = &link.tree else {
            let rows = match link.parts {
                Some(_) => Vec::new(),
                None => source.all_purchased_rows(),
            };
            return vec![(component, rows)];
        };
        let root = match link.parts {
            Some(_) => Vec::new(),
            None => {
                source.inserted_purchased_rows(tree.top.map_or(ComponentUid::ROOT, |t| t.component))
            }
        };
        std::iter::once((component, root))
            .chain(
                tree.components
                    .iter()
                    .filter(|record| !record.gone)
                    .map(|record| (record.component, source.purchased_rows_of(record.source))),
            )
            .collect()
    }

    /// [`DocState::link_purchased_rows`] where they differ from the rows
    /// the components keep (mitcad#2950): a link saved before its
    /// components kept rows (mitcad#2941) takes them when its unchanged
    /// file is read on opening. Empty when every one keeps its rows.
    pub(super) fn stale_purchased_rows(
        &self,
        component: ComponentUid,
        link: &crate::assembly::ExternalLink,
        source: &DocState,
    ) -> Vec<StaleRows> {
        Self::link_purchased_rows(component, link, source)
            .into_iter()
            .filter(|(c, rows)| {
                self.assembly
                    .component(*c)
                    .is_some_and(|def| def.purchased != *rows)
            })
            .collect()
    }

    /// Whether a link's components keep any purchased rows now.
    pub(super) fn link_keeps_purchased(
        &self,
        component: ComponentUid,
        link: &crate::assembly::ExternalLink,
    ) -> bool {
        let tree = link
            .tree
            .iter()
            .flat_map(|t| t.components.iter().map(|r| r.component));
        std::iter::once(component).chain(tree).any(|c| {
            self.assembly
                .component(c)
                .is_some_and(|def| !def.purchased.is_empty())
        })
    }

    /// Gives components the rows [`DocState::stale_purchased_rows`] found.
    pub(super) fn take_purchased_rows(&mut self, rows: Vec<StaleRows>) {
        for (component, rows) in rows {
            if let Some(def) = self.assembly.component_mut(component) {
                def.purchased = rows;
            }
        }
    }
}

/// Rows as purchased items written with their values (`8`, `98 mm`), one
/// item per designation (mitcad#2950): what a component's rows become in a
/// design of their own (Save Component as Design). A designation that
/// comes twice (two lengths of one article) is told apart by a number
/// (`Hinge pin (2)`).
pub(crate) fn rows_as_items(rows: &[PurchasedRow]) -> Vec<PurchasedItem> {
    let mut items: Vec<PurchasedItem> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut item = row.as_item();
        let mut n = 2;
        while items.iter().any(|i| i.designation == item.designation) {
            item.designation = format!("{} ({n})", row.designation);
            n += 1;
        }
        items.push(item);
    }
    items
}

/// An item with what its parameters give, or why they give nothing.
pub type EvaluatedItem = (PurchasedItem, Result<PurchasedRow, String>);

impl<K: Kernel> Document<K> {
    /// The design's own purchased items, as kept.
    pub fn purchased_items(&self) -> &[PurchasedItem] {
        &self.state.purchased_items
    }

    /// The purchased items of the root (the design's own, with its
    /// parameters), of a component made from a source design with options
    /// (the source's, with the values the component's options give its
    /// parameters), or of a component inserted from a design without
    /// options or placed in one (mitcad#2941: the rows its design gave it,
    /// written with their values), each with what it gives. None for
    /// another component; a component whose options cannot be worked out
    /// gives its items with why.
    pub fn purchased_items_of(&self, component: ComponentUid) -> Option<Vec<EvaluatedItem>> {
        self.state.purchased_items_of(component)
    }

    /// The purchased items the bill of materials lists, by the component
    /// they belong to, per placement of it: the root's own first, then
    /// those of each component made from a source design with options or
    /// inserted from a design without them (mitcad#2941), in the
    /// components' order. Items whose quantity is 0, and those that cannot
    /// be worked out, are left out.
    pub fn purchased_item_rows(&self) -> Vec<(ComponentUid, PurchasedRow)> {
        self.state.purchased_item_rows()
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
