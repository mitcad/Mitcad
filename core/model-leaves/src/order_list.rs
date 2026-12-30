// SPDX-License-Identifier: MIT
//! An order list for one supplier from a Bill of Materials' rows
//! (mitcad#6166; `reference/linked-designs.md`, "Order lists"): one line
//! per article with the pieces of the whole design summed, the parts with
//! several articles of the supplier that wait for a choice, and the parts
//! to buy that the supplier does not sell.
//!
//! The rows are the `parts_list` query's asked with `order`: each has its
//! `order_parts` ([`OrderPart`], made by `Document::order_part`), one per
//! part it stands for, so that rows combined by Group identical parts and
//! the rows of several designs (the Project scope) are counted by their own
//! articles. The list is worked out from them alone, so that the window,
//! the query and the library command give the same one.
//!
//! - **Which article.** The part's own Supplier and Part number when they
//!   name the supplier; else the library row's articles of the supplier in
//!   the region; else the one article its library names for the whole
//!   component. Several articles are never chosen between here: the part is
//!   unresolved until one is chosen, which the component keeps as a
//!   property ([`ORDER_SET`], the supplier's id as the key).
//! - **Which parts.** Everything with an article, and what is bought
//!   without one: a Purchased component, a purchased item, a part that
//!   names a supplier. A Reference or a Phantom is no part to buy. A
//!   profile is cut to length, so its pieces are no count of articles: it
//!   is left out with that reason and the supplier's codes for the
//!   machining it is ordered with (`codes`, mitcad#7472).
//! - **Packs.** The quantity is the pieces, but for a supplier whose part
//!   number means a pack (`Supplier::numbers_are_packs`, mitcad#6313).
//!   The packs given with the request ([`GivenPacks`]) come first. Without
//!   them they are the pieces divided by the pieces in a pack of the user's
//!   own list ([`crate::part_numbers`], mitcad#6391), rounded up; the
//!   libraries record no pack sizes. A line with neither is unresolved and
//!   is never written with its pieces as the quantity.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::library::SupplierPart;
use crate::supplier_shops::{
    QuantityUnit, SUPPLIERS, UploadColumn, UploadForm, product_link, supplier, valid_region,
};

/// The property set a component keeps its chosen articles in: a text per
/// supplier, the supplier's id (`wurth`) as its key and the article's part
/// number as its value.
pub const ORDER_SET: &str = "Order Articles";

/// An article a part names by a supplier and a part number, not by its
/// library row's articles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedArticle {
    /// The supplier as written: a name (`Würth`) or an id.
    pub supplier: String,
    /// Empty when the part names the supplier only.
    pub part_number: String,
    /// Its product page, when one is given.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// The part's own (its Property Sets, a purchased item's fields), which
    /// comes before its library's articles; else its library's.
    pub own: bool,
}

/// One part a Bill of Materials' row stands for, with what an order list
/// needs of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderPart {
    pub name: String,
    pub designation: String,
    /// How many the whole design needs.
    pub quantity: usize,
    /// Whose property keeps a chosen article (`C3`); empty when it cannot
    /// have one (a purchased item).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub owner: String,
    pub kind: String,
    pub bom_structure: String,
    /// A purchased item, or the hardware to buy for a printable bearing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub purchased: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub material: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<NamedArticle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supplier_parts: Vec<SupplierPart>,
    /// The machining a profile cut to length is ordered with
    /// (mitcad#7472): its supplier's codes and how many of each one piece
    /// has.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<OrderCode>,
    /// The articles chosen, by the supplier's id in lower case.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub chosen: BTreeMap<String, String>,
    /// The part's design in a list of several (the Project scope): its
    /// name and its path.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design_path: String,
}

/// A supplier's code for machining a profile's end, or for a connector it
/// mounts there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderCode {
    pub code: String,
    /// What it means, for people.
    pub name: String,
    pub pieces: usize,
}

/// The packs to order of an article whose part number means a pack.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GivenPacks {
    /// The article's, as the library or as the shop writes it.
    pub part_number: String,
    /// How many packs; 0: none yet, so the line waits for them also when
    /// the user's own list has the pieces in a pack (a field cleared in the
    /// window).
    pub packs: usize,
    /// The pieces the packs were given for: they are not used once the
    /// line counts another number of pieces. None: for any number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<usize>,
}

/// What a list is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderRequest {
    /// The supplier's id or name; empty: one of `shops`, else the one that
    /// sells the most of the parts.
    pub supplier: String,
    /// The region the articles are bought in (`FI`); empty: none, so no
    /// links.
    pub region: String,
    /// The suppliers the user buys from (Preferences › Suppliers), ids.
    pub shops: Vec<String>,
    /// Suppliers, by id or name, whose part numbers mean packs besides
    /// those of MitCad's list that say so: for one the list does not have.
    pub pack_suppliers: Vec<String>,
    /// The packs to order, for a supplier whose part numbers mean packs;
    /// not used for any other, nor for an article without a line.
    pub packs: Vec<GivenPacks>,
    /// An upload form of the supplier to write the list in, by its id;
    /// empty: none.
    pub form: String,
    /// The upload files' name without a type (`order` when empty).
    pub file_name: String,
}

/// A supplier the list can be made for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderSupplier {
    pub id: String,
    pub name: String,
    /// How many of the parts it sells.
    pub parts: usize,
    /// Whether its part numbers mean packs: the quantity of its lines is
    /// then `packs`, not `pieces`.
    pub numbers_are_packs: bool,
}

/// A part a line counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinePart {
    pub name: String,
    pub pieces: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design: String,
}

/// An article to choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderArticle {
    /// As the library writes it (`0084 6 20`).
    pub part_number: String,
    /// In the shop's own form (`00846  20`).
    pub shop_part_number: String,
    pub material: String,
}

/// A part with several articles of the supplier: the articles, and the
/// property that keeps the one chosen (`set_property`; `remove_property`
/// to choose again).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderChoice {
    pub name: String,
    pub owner: String,
    pub set: String,
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design_path: String,
    pub articles: Vec<OrderArticle>,
}

/// A line of the list: an article.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderLine {
    pub part_number: String,
    pub shop_part_number: String,
    pub designation: String,
    /// The article's material and finish (`8.8 zinc-plated`).
    pub material: String,
    pub pieces: usize,
    /// The pieces in a pack, by the user's own part numbers; None when they
    /// do not say.
    pub pack: Option<u32>,
    /// The packs to order, for a supplier whose part numbers mean packs:
    /// those given, else as many of `pack` as the pieces need; None without
    /// either, and for every other supplier.
    pub packs: Option<usize>,
    /// Whether the line waits for its packs: it is not ordered, and its
    /// pieces are not its quantity.
    pub unresolved: bool,
    pub product_url: Option<String>,
    pub shop: Option<String>,
    pub parts: Vec<LinePart>,
    /// The parts whose article was chosen among several.
    pub choices: Vec<OrderChoice>,
}

/// A part that waits for its article to be chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnresolvedPart {
    pub designation: String,
    pub name: String,
    pub pieces: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design: String,
    pub choice: OrderChoice,
}

/// Why a part to buy is not in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOutReason {
    /// The supplier has no article of it.
    NotSold,
    /// It names the supplier without a part number.
    NoPartNumber,
    /// It is cut to length: its pieces are no count of articles.
    CutToLength,
}

/// A part to buy that the list leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOutPart {
    pub designation: String,
    pub pieces: usize,
    /// Who sells it, as far as the part says, and by which number.
    pub supplier: String,
    pub part_number: String,
    pub reason: LeftOutReason,
    pub parts: Vec<LinePart>,
    /// The machining codes a profile cut to length is ordered with, each
    /// with how many of all its pieces.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<OrderCode>,
}

/// An upload form offered for the supplier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OfferedForm {
    pub id: String,
    pub name: String,
    pub extension: String,
}

/// A file of an upload form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadFile {
    pub name: String,
    pub text: String,
}

/// The counts of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct OrderTotals {
    /// The lines ready to order, and their pieces.
    pub lines: usize,
    pub pieces: usize,
    /// The parts that wait for an article and the lines that wait for
    /// their packs.
    pub unresolved: usize,
    pub left_out: usize,
}

/// An order list for one supplier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderList {
    /// None when no supplier sells any of the parts.
    pub supplier: Option<OrderSupplier>,
    pub region: String,
    /// The suppliers to choose from: those that sell some of the parts,
    /// the most first, and those the user buys from.
    pub suppliers: Vec<OrderSupplier>,
    pub lines: Vec<OrderLine>,
    pub unresolved: Vec<UnresolvedPart>,
    pub left_out: Vec<LeftOutPart>,
    pub totals: OrderTotals,
    pub forms: Vec<OfferedForm>,
    /// With a form asked for: its files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<UploadFile>>,
}

/// The parts of a Bill of Materials' rows (`parts_list` asked with
/// `order`): each row's `order_parts`, with the row's `design` and
/// `design_path` where it has them.
pub fn parts_of_rows(rows: &[Value]) -> Vec<OrderPart> {
    let mut parts = Vec::new();
    for row in rows {
        let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
        for value in row["order_parts"].as_array().into_iter().flatten() {
            let Ok(mut part) = serde_json::from_value::<OrderPart>(value.clone()) else {
                continue;
            };
            part.design = text("design");
            part.design_path = text("design_path");
            parts.push(part);
        }
    }
    parts
}

/// Compared without case and the spaces at the ends (`WÜRTH`, `Würth`).
fn same_text(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The suppliers the parts can be bought from, MitCad's own first: each
/// its id and its name, found by either.
struct Suppliers(Vec<(String, String)>);

impl Suppliers {
    fn of(parts: &[&OrderPart]) -> Self {
        let mut all = Self(
            SUPPLIERS
                .iter()
                .map(|s| (s.id.to_owned(), s.name.to_owned()))
                .collect(),
        );
        for article in parts.iter().flat_map(|p| &p.supplier_parts) {
            all.add(&article.supplier, &article.supplier_name);
        }
        for named in parts.iter().flat_map(|p| &p.named) {
            all.add(&named.supplier, &named.supplier);
        }
        all
    }

    fn add(&mut self, id: &str, name: &str) {
        let id = id.trim();
        if id.is_empty() || self.find(id).is_some() {
            return;
        }
        let name = if name.trim().is_empty() { id } else { name };
        self.0.push((id.to_owned(), name.trim().to_owned()));
    }

    fn find(&self, text: &str) -> Option<usize> {
        if text.trim().is_empty() {
            return None;
        }
        self.0
            .iter()
            .position(|(id, name)| same_text(id, text) || same_text(name, text))
    }

    fn name_of(&self, text: &str) -> String {
        match self.find(text) {
            Some(at) => self.0[at].1.clone(),
            None => text.trim().to_owned(),
        }
    }
}

/// An article of the supplier for a part.
#[derive(Debug, Clone)]
struct Article {
    part_number: String,
    shop_form: String,
    material: String,
    /// A product page given with the part, for a supplier without a shop.
    url: String,
    /// The pieces in a pack, for a number of the user's own list.
    pack: Option<u32>,
}

/// What the supplier sells of a part.
enum Offer {
    /// Nothing; whether the part names the supplier all the same.
    None {
        named: bool,
    },
    One(Article),
    /// Several articles, and the one chosen.
    Several(Vec<Article>, Option<usize>),
}

/// A part number in the supplier's shop form; as written for a supplier
/// MitCad does not list.
fn shop_form(supplier_id: &str, part_number: &str) -> String {
    match supplier(supplier_id) {
        Some(s) => s.part_number.shop_form(part_number),
        None => part_number.trim().to_owned(),
    }
}

/// `8.8 zinc-plated`: an article's material and finish.
fn material_text(article: &SupplierPart) -> String {
    [article.material.trim(), article.finish.trim()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the supplier `at` of `suppliers` sells of a part in `region`.
fn offer(part: &OrderPart, suppliers: &Suppliers, at: usize, region: &str) -> Offer {
    let id = &suppliers.0[at].0;
    // The library row's articles, each part number once.
    let mut articles: Vec<Article> = Vec::new();
    for article in &part.supplier_parts {
        let elsewhere = !region.is_empty()
            && !article.region.trim().is_empty()
            && !article.region.trim().eq_ignore_ascii_case(region);
        if elsewhere
            || article.part_number.trim().is_empty()
            || suppliers.find(&article.supplier) != Some(at)
        {
            continue;
        }
        let form = shop_form(id, &article.part_number);
        let pack = article.pack.filter(|pack| article.own && *pack > 0);
        if let Some(known) = articles.iter_mut().find(|a| a.shop_form == form) {
            known.pack = known.pack.or(pack);
            continue;
        }
        articles.push(Article {
            part_number: article.part_number.trim().to_owned(),
            shop_form: form,
            material: material_text(article),
            url: String::new(),
            pack,
        });
    }
    let named = |own: bool| {
        part.named
            .iter()
            .filter(move |n| n.own == own && suppliers.find(&n.supplier) == Some(at))
    };
    let article_of = |n: &NamedArticle| {
        let form = shop_form(id, &n.part_number);
        // The same article in the library or in the user's own list: with
        // its material and its pack.
        let known = articles.iter().find(|a| a.shop_form == form);
        Article {
            part_number: n.part_number.trim().to_owned(),
            material: known.map_or_else(|| part.material.clone(), |a| a.material.clone()),
            url: n.url.trim().to_owned(),
            pack: known.and_then(|a| a.pack),
            shop_form: form,
        }
    };
    let numbered = |own: bool| named(own).find(|n| !n.part_number.trim().is_empty());
    if let Some(own) = numbered(true) {
        return Offer::One(article_of(own));
    }
    if articles.len() > 1 {
        let chosen = part.chosen.get(&id.to_lowercase()).and_then(|number| {
            let form = shop_form(id, number);
            articles.iter().position(|a| a.shop_form == form)
        });
        return Offer::Several(articles, chosen);
    }
    if let Some(article) = articles.first() {
        return Offer::One(article.clone());
    }
    if let Some(library) = numbered(false) {
        return Offer::One(article_of(library));
    }
    Offer::None {
        named: named(true).chain(named(false)).next().is_some(),
    }
}

/// Whether a part is cut to length: a build profile.
fn cut_to_length(part: &OrderPart) -> bool {
    part.kind.eq_ignore_ascii_case("Build profile")
}

/// Whether a part is bought: it is Purchased, a purchased item, or says
/// who sells it.
fn to_buy(part: &OrderPart) -> bool {
    part.purchased
        || part.bom_structure.eq_ignore_ascii_case("Purchased")
        || !part.supplier_parts.is_empty()
        || part.named.iter().any(|n| !n.supplier.trim().is_empty())
}

/// The order list of `parts` for one supplier; refused, in words, for a
/// supplier that is none of theirs, a region that is no code, and an
/// upload form the supplier does not have or that cannot be written.
pub fn order_list(parts: &[OrderPart], request: &OrderRequest) -> Result<OrderList, String> {
    let region = request.region.trim().to_uppercase();
    if !region.is_empty() && !valid_region(&region) {
        return Err(format!(
            "region {} is no region code (two letters A-Z: FI)",
            request.region.trim()
        ));
    }
    // What is to buy: placed, and neither shown for information only nor a
    // grouping.
    let parts: Vec<&OrderPart> = parts
        .iter()
        .filter(|p| {
            p.quantity > 0
                && !p.bom_structure.eq_ignore_ascii_case("Reference")
                && !p.bom_structure.eq_ignore_ascii_case("Phantom")
                && to_buy(p)
        })
        .collect();
    let suppliers = Suppliers::of(&parts);
    let sold: Vec<usize> = (0..suppliers.0.len())
        .map(|at| {
            parts
                .iter()
                .filter(|p| {
                    !cut_to_length(p)
                        && !matches!(offer(p, &suppliers, at, &region), Offer::None { .. })
                })
                .count()
        })
        .collect();
    let shops: Vec<usize> = request
        .shops
        .iter()
        .filter_map(|shop| suppliers.find(shop))
        .collect();
    // The most parts; the first of those that sell as many.
    let most = |among: &mut dyn Iterator<Item = usize>| {
        among.fold(None, |best: Option<usize>, at| match best {
            Some(best) if sold[best] >= sold[at] => Some(best),
            _ => Some(at),
        })
    };
    let chosen = if request.supplier.trim().is_empty() {
        most(&mut shops.iter().copied())
            .or_else(|| most(&mut (0..sold.len()).filter(|at| sold[*at] > 0)))
    } else {
        Some(suppliers.find(&request.supplier).ok_or_else(|| {
            let names: Vec<&str> = suppliers.0.iter().map(|(_, name)| name.as_str()).collect();
            format!(
                "{} sells none of the parts; the suppliers are {}",
                request.supplier.trim(),
                names.join(", ")
            )
        })?)
    };
    let numbers_are_packs = |at: usize| {
        supplier(&suppliers.0[at].0).is_some_and(|s| s.numbers_are_packs)
            || request
                .pack_suppliers
                .iter()
                .any(|text| suppliers.find(text) == Some(at))
    };
    let entry = |at: usize| OrderSupplier {
        id: suppliers.0[at].0.clone(),
        name: suppliers.0[at].1.clone(),
        parts: sold[at],
        numbers_are_packs: numbers_are_packs(at),
    };
    let mut offered: Vec<usize> = (0..sold.len())
        .filter(|at| sold[*at] > 0 || shops.contains(at) || chosen == Some(*at))
        .collect();
    offered.sort_by_key(|at| std::cmp::Reverse(sold[*at]));

    let mut list = OrderList {
        supplier: chosen.map(entry),
        region: region.clone(),
        suppliers: offered.into_iter().map(entry).collect(),
        lines: Vec::new(),
        unresolved: Vec::new(),
        left_out: Vec::new(),
        totals: OrderTotals::default(),
        forms: Vec::new(),
        files: None,
    };
    let id = chosen.map_or("", |at| suppliers.0[at].0.as_str());
    let by_pack = chosen.is_some_and(numbers_are_packs);
    for part in &parts {
        let sells = match chosen {
            Some(at) if !cut_to_length(part) => offer(part, &suppliers, at, &region),
            _ => Offer::None { named: false },
        };
        match sells {
            Offer::One(article) => add_line(&mut list, part, article, None),
            Offer::Several(articles, picked) => {
                let choice = OrderChoice {
                    name: part.name.clone(),
                    owner: part.owner.clone(),
                    set: ORDER_SET.to_owned(),
                    key: id.to_owned(),
                    design_path: part.design_path.clone(),
                    articles: articles
                        .iter()
                        .map(|a| OrderArticle {
                            part_number: a.part_number.clone(),
                            shop_part_number: a.shop_form.clone(),
                            material: a.material.clone(),
                        })
                        .collect(),
                };
                match picked {
                    Some(at) => add_line(&mut list, part, articles[at].clone(), Some(choice)),
                    None => list.unresolved.push(UnresolvedPart {
                        designation: part.designation.clone(),
                        name: part.name.clone(),
                        pieces: part.quantity,
                        design: part.design.clone(),
                        choice,
                    }),
                }
            }
            Offer::None { named } => {
                let reason = if cut_to_length(part) {
                    LeftOutReason::CutToLength
                } else if named {
                    LeftOutReason::NoPartNumber
                } else {
                    LeftOutReason::NotSold
                };
                leave_out(&mut list, part, &suppliers, reason);
            }
        }
    }
    for line in &mut list.lines {
        if by_pack {
            line.packs = match given_packs(&request.packs, id, line) {
                Some(packs) => Some(packs).filter(|packs| *packs > 0),
                None => packs_for(line),
            };
            line.unresolved = line.packs.is_none();
        }
        if let Some(link) = product_link(id, &line.part_number, &region) {
            line.product_url = Some(link.url);
            line.shop = Some(link.shop);
        }
    }
    let ready = || list.lines.iter().filter(|line| !line.unresolved);
    list.totals = OrderTotals {
        lines: ready().count(),
        pieces: ready().map(|line| line.pieces).sum(),
        unresolved: list.unresolved.len() + list.lines.len() - ready().count(),
        left_out: list.left_out.len(),
    };
    let forms: Vec<&UploadForm> = supplier(id)
        .into_iter()
        .flat_map(|s| s.upload_forms)
        // A file that counts pieces is none for numbers that mean packs.
        .filter(|form| form.offered() && (!by_pack || form.quantity == QuantityUnit::Packs))
        .collect();
    let wanted = request.form.trim();
    if !wanted.is_empty() {
        let form = forms.iter().find(|form| form.id == wanted).ok_or_else(|| {
            format!("the supplier has no upload form {wanted} that MitCad can write")
        })?;
        list.files = Some(upload_files(form, &list.lines, &request.file_name)?);
    }
    list.forms = forms
        .into_iter()
        .map(|form| OfferedForm {
            id: form.id.to_owned(),
            name: form.name.to_owned(),
            extension: form.extension.to_owned(),
        })
        .collect();
    Ok(list)
}

/// A part as a line counts it.
fn line_part(part: &OrderPart) -> LinePart {
    LinePart {
        name: part.name.clone(),
        pieces: part.quantity,
        design: part.design.clone(),
    }
}

/// The packs of the user's own list that hold a line's pieces: 25 pieces
/// are 3 packs of 10.
fn packs_for(line: &OrderLine) -> Option<usize> {
    let pack = usize::try_from(line.pack?).ok()?;
    Some(line.pieces.div_ceil(pack))
}

/// The packs given for a line of the supplier `id`: for its article and,
/// when they name the pieces they are for, for as many pieces. 0: the line
/// is to wait for them.
fn given_packs(given: &[GivenPacks], id: &str, line: &OrderLine) -> Option<usize> {
    given
        .iter()
        .find(|g| {
            g.pieces.is_none_or(|pieces| pieces == line.pieces)
                && shop_form(id, &g.part_number) == line.shop_part_number
        })
        .map(|g| g.packs)
}

/// Counts a part in its article's line, a new one when it has none yet.
fn add_line(list: &mut OrderList, part: &OrderPart, article: Article, choice: Option<OrderChoice>) {
    let known = list
        .lines
        .iter()
        .position(|line| line.shop_part_number == article.shop_form);
    let at = known.unwrap_or_else(|| {
        list.lines.push(OrderLine {
            part_number: article.part_number.clone(),
            shop_part_number: article.shop_form.clone(),
            designation: part.designation.clone(),
            material: article.material.clone(),
            pieces: 0,
            pack: None,
            packs: None,
            unresolved: false,
            product_url: None,
            shop: None,
            parts: Vec::new(),
            choices: Vec::new(),
        });
        list.lines.len() - 1
    });
    let line = &mut list.lines[at];
    line.pieces = line.pieces.saturating_add(part.quantity);
    line.parts.push(line_part(part));
    line.choices.extend(choice);
    line.pack = line.pack.or(article.pack);
    if line.material.is_empty() {
        line.material = article.material;
    }
    if line.product_url.is_none() && !article.url.is_empty() {
        line.product_url = Some(article.url);
    }
}

/// Puts a part to buy among those left out, the same part and reason once.
fn leave_out(list: &mut OrderList, part: &OrderPart, suppliers: &Suppliers, reason: LeftOutReason) {
    // Who sells it: whom the part names, else its library's suppliers.
    let named = part.named.iter().find(|n| !n.supplier.trim().is_empty());
    let (seller, number) = match named {
        Some(n) => (
            suppliers.name_of(&n.supplier),
            n.part_number.trim().to_owned(),
        ),
        None => {
            let mut names: Vec<String> = Vec::new();
            for article in &part.supplier_parts {
                let name = suppliers.name_of(&article.supplier);
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
            let number = part
                .named
                .iter()
                .map(|n| n.part_number.trim())
                .find(|n| !n.is_empty())
                .unwrap_or_default();
            (names.join(", "), number.to_owned())
        }
    };
    let same = list.left_out.iter().position(|other| {
        other.designation == part.designation
            && other.supplier == seller
            && other.part_number == number
            && other.reason == reason
    });
    let at = match same {
        Some(at) => {
            let other = &mut list.left_out[at];
            other.pieces = other.pieces.saturating_add(part.quantity);
            other.parts.push(line_part(part));
            at
        }
        None => {
            list.left_out.push(LeftOutPart {
                designation: part.designation.clone(),
                pieces: part.quantity,
                supplier: seller,
                part_number: number,
                reason,
                parts: vec![line_part(part)],
                codes: Vec::new(),
            });
            list.left_out.len() - 1
        }
    };
    let left = &mut list.left_out[at];
    for code in &part.codes {
        let pieces = code.pieces.saturating_mul(part.quantity);
        match left.codes.iter_mut().find(|c| c.code == code.code) {
            Some(known) => known.pieces = known.pieces.saturating_add(pieces),
            None => left.codes.push(OrderCode {
                pieces,
                ..code.clone()
            }),
        }
    }
}

/// A cell of an upload file: quoted only where the separator, a quote or a
/// line's end in it needs it, its spaces kept.
fn upload_cell(text: &str, separator: &str) -> String {
    if text.contains(separator) || text.contains(['"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// The lines in an upload form, one file, or several with a number after
/// the name (`order_1.csv`, `order_2.csv`) when there are more lines than
/// the form takes. Refused for a form whose quantity's unit is not known,
/// and while the packs of a line that needs them are not given. Every line
/// ends in CR LF.
pub fn upload_files(
    form: &UploadForm,
    lines: &[OrderLine],
    name: &str,
) -> Result<Vec<UploadFile>, String> {
    if !form.offered() {
        return Err(format!(
            "the upload form {} is not used: it does not say whether its quantity is pieces or \
             packs",
            form.name
        ));
    }
    let by_pack = form.quantity == QuantityUnit::Packs;
    if lines
        .iter()
        .any(|line| line.unresolved || (by_pack && line.packs.is_none()))
    {
        return Err(format!(
            "the upload form {} is not written: the packs to order are not given for every article",
            form.name
        ));
    }
    let mut base: String = name.trim().to_owned();
    if form.plain_file_name {
        base = base
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
    }
    if base.is_empty() {
        base = "order".to_owned();
    }
    let cell = |line: &OrderLine, column: &UploadColumn| match column {
        UploadColumn::PartNumber => upload_cell(&line.shop_part_number, form.separator),
        UploadColumn::Quantity => match form.quantity {
            QuantityUnit::Packs => line.packs.unwrap_or_default().to_string(),
            _ => line.pieces.to_string(),
        },
        UploadColumn::Designation => upload_cell(&line.designation, form.separator),
    };
    let limit = form.line_limit.unwrap_or(usize::MAX).max(1);
    let pages: Vec<&[OrderLine]> = lines.chunks(limit).collect();
    let several = pages.len() > 1;
    Ok(pages
        .into_iter()
        .enumerate()
        .map(|(i, page)| {
            let mut text = String::new();
            if !form.heading.is_empty() {
                text.push_str(&form.heading.join(form.separator));
                text.push_str("\r\n");
            }
            for line in page {
                let cells: Vec<String> = form.columns.iter().map(|c| cell(line, c)).collect();
                text.push_str(&cells.join(form.separator));
                text.push_str("\r\n");
            }
            let number = if several {
                format!("_{}", i + 1)
            } else {
                String::new()
            };
            UploadFile {
                name: format!("{base}{number}.{}", form.extension),
                text,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article(number: &str, material: &str) -> SupplierPart {
        SupplierPart {
            supplier: "wurth".to_owned(),
            supplier_name: "Würth".to_owned(),
            part_number: number.to_owned(),
            material: material.to_owned(),
            ..SupplierPart::default()
        }
    }

    fn part(name: &str, quantity: usize, supplier_parts: Vec<SupplierPart>) -> OrderPart {
        OrderPart {
            name: name.to_owned(),
            designation: name.to_owned(),
            quantity,
            owner: "C1".to_owned(),
            kind: "Library part".to_owned(),
            bom_structure: "Purchased".to_owned(),
            supplier_parts,
            ..OrderPart::default()
        }
    }

    fn named(supplier: &str, number: &str, own: bool) -> NamedArticle {
        NamedArticle {
            supplier: supplier.to_owned(),
            part_number: number.to_owned(),
            url: String::new(),
            own,
        }
    }

    fn wurth_in_finland() -> OrderRequest {
        OrderRequest {
            supplier: "wurth".to_owned(),
            region: "FI".to_owned(),
            ..OrderRequest::default()
        }
    }

    #[test]
    fn one_line_per_article_with_its_pieces_summed() {
        let parts = [
            part("M6x20", 4, vec![article("0084 6 20", "8.8")]),
            part("M6x20", 2, vec![article("0096 6 20", "A2")]),
            part("M6 nut", 6, vec![article("0317 6", "8")]),
            // The same article in another component.
            part("Cover screw", 3, vec![article("0084 6 20", "8.8")]),
            part("Bushing", 1, Vec::new()),
            // Made, not bought; for information; not placed.
            OrderPart {
                bom_structure: "Normal".to_owned(),
                ..part("Plate", 1, Vec::new())
            },
            OrderPart {
                bom_structure: "Reference".to_owned(),
                ..part("M6x20", 9, vec![article("0084 6 20", "8.8")])
            },
            part("M6x20", 0, vec![article("0084 6 20", "8.8")]),
        ];
        let list = order_list(&parts, &wurth_in_finland()).unwrap();
        let lines: Vec<(&str, &str, usize)> = list
            .lines
            .iter()
            .map(|l| (l.shop_part_number.as_str(), l.material.as_str(), l.pieces))
            .collect();
        assert_eq!(
            lines,
            [
                ("00846  20", "8.8", 7),
                ("00966  20", "A2", 2),
                ("03176", "8", 6)
            ]
        );
        assert_eq!(list.lines[0].parts.len(), 2);
        assert_eq!(
            list.lines[0].product_url.as_deref(),
            Some("https://eshop.wurth.fi/product/00846%20%2020.sku/fi/FI/EUR/")
        );
        assert_eq!(list.left_out.len(), 1);
        assert_eq!(list.left_out[0].designation, "Bushing");
        assert_eq!(list.left_out[0].reason, LeftOutReason::NotSold);
        assert_eq!(
            list.totals,
            OrderTotals {
                lines: 3,
                pieces: 15,
                unresolved: 0,
                left_out: 1
            }
        );
        // Sold by the piece, and the one form known is not offered.
        assert!(!list.supplier.as_ref().unwrap().numbers_are_packs);
        assert_eq!(
            (list.lines[0].packs, list.lines[0].unresolved),
            (None, false)
        );
        assert!(list.forms.is_empty());
    }

    #[test]
    fn a_parts_own_article_comes_before_its_librarys() {
        let mut own = part("M6x20", 2, vec![article("0084 6 20", "8.8")]);
        own.named = vec![named("WÜRTH", "00966  20", true)];
        // Another supplier's own article: the library's stands.
        let mut other = part("M6x25", 3, vec![article("0084 6 25", "8.8")]);
        other.named = vec![named("Bolt Co", "B-625", true)];
        // The library's one article of the component, without rows.
        let mut library = part("Clip", 5, Vec::new());
        library.named = vec![named("Würth", "0500 1", false)];
        // The supplier named without a number.
        let mut bare = part("Sealant", 1, Vec::new());
        bare.named = vec![named("Würth", "", true)];
        // A purchased item of the supplier.
        let grease = OrderPart {
            owner: String::new(),
            purchased: true,
            named: vec![named("Würth", "0893 1", true)],
            ..part("Grease", 1, Vec::new())
        };
        let parts = [own, other, library, bare, grease];
        let list = order_list(&parts, &wurth_in_finland()).unwrap();
        let numbers: Vec<&str> = list
            .lines
            .iter()
            .map(|l| l.shop_part_number.as_str())
            .collect();
        assert_eq!(numbers, ["00966  20", "00846  25", "05001", "08931"]);
        assert_eq!(list.left_out.len(), 1);
        assert_eq!(list.left_out[0].reason, LeftOutReason::NoPartNumber);
        // The other supplier's list: its one article, the rest left out.
        let bolts = OrderRequest {
            supplier: "bolt co".to_owned(),
            ..OrderRequest::default()
        };
        let list = order_list(&parts, &bolts).unwrap();
        assert_eq!(list.lines.len(), 1);
        assert_eq!(list.lines[0].shop_part_number, "B-625");
        assert_eq!(list.totals.left_out, 4);
    }

    #[test]
    fn several_articles_wait_for_a_choice() {
        let screw = part(
            "M6x20",
            4,
            vec![article("0084 6 20", "8.8"), article("0096 6 20", "A2")],
        );
        let list = order_list(std::slice::from_ref(&screw), &wurth_in_finland()).unwrap();
        assert!(list.lines.is_empty());
        assert_eq!(list.totals.unresolved, 1);
        let choice = &list.unresolved[0].choice;
        assert_eq!(
            (choice.set.as_str(), choice.key.as_str()),
            (ORDER_SET, "wurth")
        );
        assert_eq!(choice.articles.len(), 2);
        assert_eq!(choice.articles[1].material, "A2");
        // Chosen, and counted with a part whose only article it is.
        let mut chosen = screw.clone();
        chosen
            .chosen
            .insert("wurth".to_owned(), "0096 6 20".to_owned());
        let parts = [chosen, part("Other", 2, vec![article("0096 6 20", "A2")])];
        let list = order_list(&parts, &wurth_in_finland()).unwrap();
        assert_eq!(list.lines.len(), 1);
        assert_eq!(list.lines[0].pieces, 6);
        assert_eq!(list.lines[0].choices.len(), 1);
        assert_eq!(list.totals.unresolved, 0);
        // An article chosen that the library no longer has: to choose again.
        let mut gone = screw;
        gone.chosen
            .insert("wurth".to_owned(), "0999 6 20".to_owned());
        let list = order_list(&[gone], &wurth_in_finland()).unwrap();
        assert_eq!(list.totals.unresolved, 1);
    }

    #[test]
    fn the_supplier_starts_as_the_shop_else_the_one_that_sells_the_most() {
        let etra = SupplierPart {
            supplier: "etra".to_owned(),
            ..article("701200206020", "8.8")
        };
        let parts = [
            part("M6x20", 1, vec![article("0084 6 20", "8.8"), etra.clone()]),
            part("M6x25", 1, vec![etra]),
        ];
        let ask = |shops: &[&str], supplier: &str| {
            order_list(
                &parts,
                &OrderRequest {
                    supplier: supplier.to_owned(),
                    shops: shops.iter().map(|s| (*s).to_owned()).collect(),
                    ..OrderRequest::default()
                },
            )
        };
        let list = ask(&[], "").unwrap();
        assert_eq!(list.supplier.as_ref().unwrap().id, "etra");
        let offered: Vec<(&str, usize)> = list
            .suppliers
            .iter()
            .map(|s| (s.id.as_str(), s.parts))
            .collect();
        assert_eq!(offered, [("etra", 2), ("wurth", 1)]);
        let list = ask(&["wurth"], "").unwrap();
        assert_eq!(list.supplier.unwrap().id, "wurth");
        assert_eq!(
            ask(&["wurth"], "Etra").unwrap().supplier.unwrap().id,
            "etra"
        );
        // Every supplier of MitCad's list is named, however many it has
        // (mitcad#6345).
        let known: Vec<&str> = SUPPLIERS.iter().map(|s| s.name).collect();
        let refused = ask(&[], "Acme").unwrap_err();
        assert_eq!(
            refused,
            format!(
                "Acme sells none of the parts; the suppliers are {}",
                known.join(", ")
            )
        );
        // Nothing to buy: no supplier and an empty list.
        let none = order_list(&[], &OrderRequest::default()).unwrap();
        assert_eq!(none.supplier, None);
        assert_eq!(none.totals, OrderTotals::default());
        // A region that is no code.
        let wrong = OrderRequest {
            region: "Finland".to_owned(),
            ..OrderRequest::default()
        };
        assert!(order_list(&parts, &wrong).is_err());
    }

    #[test]
    fn an_article_of_another_region_and_a_cut_profile_are_left_out() {
        let mut elsewhere = article("0084 6 20", "8.8");
        elsewhere.region = "SE".to_owned();
        let profile = OrderPart {
            kind: "Build profile".to_owned(),
            bom_structure: "Normal".to_owned(),
            ..part("Profile 20x20", 4, vec![article("0700 20", "")])
        };
        let list = order_list(
            &[part("M6x20", 1, vec![elsewhere]), profile],
            &wurth_in_finland(),
        )
        .unwrap();
        assert!(list.lines.is_empty());
        let reasons: Vec<LeftOutReason> = list.left_out.iter().map(|p| p.reason).collect();
        assert_eq!(
            reasons,
            [LeftOutReason::NotSold, LeftOutReason::CutToLength]
        );
    }

    /// Two parts of one article, 25 pieces in all, and 4 of another, of a
    /// supplier made for the test.
    fn acme_parts() -> [OrderPart; 3] {
        let of = |name: &str, quantity: usize, number: &str| OrderPart {
            named: vec![named("Acme", number, true)],
            ..part(name, quantity, Vec::new())
        };
        [
            of("M6x20", 20, "A-620"),
            of("Cover screw", 5, "A-620"),
            of("M6 nut", 4, "A-6"),
        ]
    }

    /// The order from Acme, whose part numbers mean packs, with the packs
    /// given.
    fn acme_by_pack(packs: &[(&str, usize, Option<usize>)]) -> OrderRequest {
        OrderRequest {
            supplier: "Acme".to_owned(),
            pack_suppliers: vec!["acme".to_owned()],
            packs: packs
                .iter()
                .map(|(number, packs, pieces)| GivenPacks {
                    part_number: (*number).to_owned(),
                    packs: *packs,
                    pieces: *pieces,
                })
                .collect(),
            ..OrderRequest::default()
        }
    }

    #[test]
    fn numbers_that_are_packs_wait_for_their_packs() {
        let parts = acme_parts();
        let list = order_list(&parts, &acme_by_pack(&[])).unwrap();
        assert!(list.supplier.as_ref().unwrap().numbers_are_packs);
        assert_eq!(list.lines[0].pieces, 25);
        assert!(list.lines.iter().all(|l| l.unresolved && l.packs.is_none()));
        assert_eq!(
            list.totals,
            OrderTotals {
                lines: 0,
                pieces: 0,
                unresolved: 2,
                left_out: 0
            }
        );
        // No packs, or those of another number of pieces: still waiting.
        for given in [("A-620", 0, None), ("A-620", 2, Some(20))] {
            let list = order_list(&parts, &acme_by_pack(&[given])).unwrap();
            assert_eq!(list.lines[0].packs, None, "{given:?}");
            assert_eq!(list.totals.unresolved, 2, "{given:?}");
        }
        // Given for one of the two articles.
        let given = [("A-620", 3, Some(25)), ("Z-1", 9, None)];
        let list = order_list(&parts, &acme_by_pack(&given)).unwrap();
        assert_eq!(
            (list.lines[0].packs, list.lines[0].unresolved),
            (Some(3), false)
        );
        assert_eq!(
            (list.lines[1].packs, list.lines[1].unresolved),
            (None, true)
        );
        assert_eq!(
            (
                list.totals.lines,
                list.totals.pieces,
                list.totals.unresolved
            ),
            (1, 25, 1)
        );
        // The same supplier by the piece, and packs given for it: not used.
        let by_piece = OrderRequest {
            pack_suppliers: Vec::new(),
            ..acme_by_pack(&given)
        };
        let list = order_list(&parts, &by_piece).unwrap();
        assert!(!list.supplier.as_ref().unwrap().numbers_are_packs);
        assert_eq!(
            (list.lines[0].packs, list.lines[0].unresolved),
            (None, false)
        );
        assert_eq!((list.totals.lines, list.totals.unresolved), (2, 0));
    }

    /// mitcad#6391: the pieces in a pack of the user's own part numbers fill
    /// the packs of a line that has none given.
    #[test]
    fn a_pack_of_the_users_own_list_fills_the_packs() {
        let mine = |number: &str, pack: Option<u32>| SupplierPart {
            supplier: "Acme".to_owned(),
            supplier_name: "Acme".to_owned(),
            own: true,
            pack,
            ..article(number, "")
        };
        // A part that names the article itself, of the same line.
        let mut cover = part("Cover screw", 5, vec![mine("A-620", Some(10))]);
        cover.named = vec![named("Acme", "A-620", true)];
        let parts = [
            part("M6x20", 20, vec![mine("A-620", Some(10))]),
            cover,
            part("M6 nut", 4, vec![mine("A-6", None)]),
        ];
        let packs_of = |request: &OrderRequest| {
            let list = order_list(&parts, request).unwrap();
            let lines: Vec<(usize, Option<usize>, bool)> = list
                .lines
                .iter()
                .map(|l| (l.pieces, l.packs, l.unresolved))
                .collect();
            (lines, list.totals.lines, list.totals.unresolved)
        };
        // 25 pieces in packs of 10; a number without a pack still waits.
        assert_eq!(
            packs_of(&acme_by_pack(&[])),
            (vec![(25, Some(3), false), (4, None, true)], 1, 1)
        );
        // Given packs come first, but those of other pieces do not count.
        assert_eq!(
            packs_of(&acme_by_pack(&[("A-620", 5, Some(25))])).0[0],
            (25, Some(5), false)
        );
        assert_eq!(
            packs_of(&acme_by_pack(&[("A-620", 5, Some(20))])).0[0],
            (25, Some(3), false)
        );
        // None yet: the line waits, whatever the list says.
        assert_eq!(
            packs_of(&acme_by_pack(&[("A-620", 0, Some(25))])),
            (vec![(25, None, true), (4, None, true)], 0, 2)
        );
        // The pieces that fill whole packs, and a part's own number alone.
        for (pieces, packs) in [(1, 1), (10, 1), (11, 2), (30, 3)] {
            let one = [part("M6x20", pieces, vec![mine("A-620", Some(10))])];
            let list = order_list(&one, &acme_by_pack(&[])).unwrap();
            assert_eq!(list.lines[0].packs, Some(packs), "{pieces}");
        }
        // The same numbers by the piece: no packs.
        let by_piece = OrderRequest {
            pack_suppliers: Vec::new(),
            ..acme_by_pack(&[])
        };
        assert_eq!(
            packs_of(&by_piece),
            (vec![(25, None, false), (4, None, false)], 2, 0)
        );
    }

    /// A form made for the test: two articles a file, with a heading.
    const FORM: UploadForm = UploadForm {
        id: "test",
        name: "Test form",
        extension: "txt",
        separator: ";",
        columns: &[
            UploadColumn::Quantity,
            UploadColumn::PartNumber,
            UploadColumn::Designation,
        ],
        heading: &["Qty", "Article", "Text"],
        line_limit: Some(2),
        quantity: QuantityUnit::Pieces,
        plain_file_name: true,
    };

    #[test]
    fn a_list_over_the_line_limit_is_written_in_several_files() {
        let parts = [
            part("M6x20; long", 4, vec![article("0084 6 20", "8.8")]),
            part("M6x25", 2, vec![article("0084 6 25", "8.8")]),
            part("M6 nut", 6, vec![article("0317 6", "8")]),
        ];
        let lines = order_list(&parts, &wurth_in_finland()).unwrap().lines;
        let files = upload_files(&FORM, &lines, "Gear box 2").unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "Gear_box_2_1.txt");
        // Both spaces of the shop's form, the separator quoted.
        assert_eq!(
            files[0].text,
            "Qty;Article;Text\r\n4;00846  20;\"M6x20; long\"\r\n2;00846  25;M6x25\r\n"
        );
        assert_eq!(files[1].name, "Gear_box_2_2.txt");
        assert_eq!(files[1].text, "Qty;Article;Text\r\n6;03176;M6 nut\r\n");
        // Within the limit: one file, without a number.
        let one = upload_files(&FORM, &lines[..2], "").unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].name, "order.txt");
        // Packs that are not known, and a quantity whose unit is not.
        let packs = UploadForm {
            quantity: QuantityUnit::Packs,
            ..FORM
        };
        assert!(upload_files(&packs, &lines, "order").is_err());
        let unknown = UploadForm {
            quantity: QuantityUnit::Unknown,
            ..FORM
        };
        assert!(upload_files(&unknown, &lines, "order").is_err());
        let refused = OrderRequest {
            form: "template".to_owned(),
            ..wurth_in_finland()
        };
        assert!(order_list(&parts, &refused).is_err());
    }
}
