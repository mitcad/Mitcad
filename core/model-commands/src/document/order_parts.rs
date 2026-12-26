// SPDX-License-Identifier: MIT
//! What an order list needs of a part a Bill of Materials' row stands for
//! (mitcad#6166, [`crate::order_list`]): its name and quantity, the
//! articles it names itself or its library gives it, and the articles
//! chosen for it, kept as its properties ([`ORDER_SET`]).

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::BTreeMap;

use super::{BomNeed, Document, PartsListRow};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::order_list::{NamedArticle, ORDER_SET, OrderPart};
use crate::properties::{PropertyOwner, PropertyValue, same_name};

const SUPPLIER_KEY: &str = "Supplier";

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait OrderPartsCommands<K: Kernel> {
    /// The part `need` counts. `row` is its component's parts list row
    /// ([`Document::parts_list`]; None for the root's bodies).
    fn order_part(&self, need: &BomNeed, row: Option<&PartsListRow>) -> OrderPart;
}

impl<K: Kernel> OrderPartsCommands<K> for Document<K> {
    fn order_part(&self, need: &BomNeed, row: Option<&PartsListRow>) -> OrderPart {
        let component = need.component;
        // A body listed on its own: its own Supplier (its component's
        // while it has none) and Part number, as its row shows them.
        if let Some(body) = need.body {
            let owner = PropertyOwner::Body(body);
            let name = self.body_name(body);
            let supplier = self
                .owner_stored_text(owner, SUPPLIER_KEY)
                .or_else(|| self.own_text(component, SUPPLIER_KEY));
            let number = self.owner_stored_text(owner, super::properties::PART_NUMBER_KEY);
            return OrderPart {
                designation: name.clone(),
                name,
                quantity: need.quantity,
                kind: self.body_kind(body).as_str().to_owned(),
                bom_structure: self.bom_structure(component, row).as_str().to_owned(),
                named: own_article(supplier, number),
                ..OrderPart::default()
            };
        }
        let mut part = OrderPart {
            quantity: need.quantity,
            owner: PropertyOwner::Component(component).to_string(),
            kind: self.component_kind(component, row).as_str().to_owned(),
            bom_structure: self.bom_structure(component, row).as_str().to_owned(),
            named: own_article(
                self.own_text(component, SUPPLIER_KEY),
                self.own_text(component, super::properties::PART_NUMBER_KEY),
            ),
            chosen: self.chosen_articles(component),
            ..OrderPart::default()
        };
        let Some(row) = row else {
            return part;
        };
        part.name = row.name.clone();
        part.designation = row.designation.clone();
        part.supplier_parts = row.supplier_parts.clone();
        part.material = self
            .component_property_text(component, row, "Material")
            .unwrap_or_default();
        // The one article its library names for the whole component, or
        // named before the part was converted to features.
        let library = match &row.library {
            Some(library) => (
                Some(library.supplier.trim().to_owned()),
                self.library_part_number(component),
                library.supplier_url.clone(),
            ),
            None => (
                self.component_property_text(component, row, "Library/Supplier"),
                self.component_property_text(component, row, "Library/Part number"),
                String::new(),
            ),
        };
        if let (Some(supplier), Some(part_number), url) = library
            && !supplier.trim().is_empty()
            && !part_number.trim().is_empty()
        {
            part.named.push(NamedArticle {
                supplier,
                part_number,
                url,
                own: false,
            });
        }
        part
    }
}

/// This crate's own part of the methods above.
pub(crate) trait OrderPartsOps<K: Kernel> {
    /// The articles chosen for a component among several of a supplier, by
    /// the supplier's id in lower case.
    fn chosen_articles(&self, component: ComponentUid) -> BTreeMap<String, String>;
}

impl<K: Kernel> OrderPartsOps<K> for Document<K> {
    fn chosen_articles(&self, component: ComponentUid) -> BTreeMap<String, String> {
        self.state
            .properties
            .sets(PropertyOwner::Component(component))
            .iter()
            .filter(|group| same_name(&group.name, ORDER_SET))
            .flat_map(|group| group.properties.iter())
            .filter_map(|property| match &property.value {
                PropertyValue::Text(number) if !number.trim().is_empty() => {
                    Some((property.key.trim().to_lowercase(), number.trim().to_owned()))
                }
                _ => None,
            })
            .collect()
    }
}

/// The article a part names itself: nothing without a supplier, as a part
/// number alone may be the project's own.
fn own_article(supplier: Option<String>, part_number: Option<String>) -> Vec<NamedArticle> {
    supplier
        .map(|supplier| NamedArticle {
            supplier,
            part_number: part_number.unwrap_or_default(),
            url: String::new(),
            own: true,
        })
        .into_iter()
        .collect()
}
