// SPDX-License-Identifier: MIT
//! The parts a setup machines, for its sheet (mitcad#7224): each part's
//! number, revision, description, material, quantity, project and author as
//! a drawing's title block and the bill of materials read them
//! ([`Document::title_text`], [`Document::owner_property_text`]), and how
//! many of it the setup has. What a part is, is what it is in the bill of
//! materials: a component, or a body listed on its own with values of its
//! own. Nothing is asked and an empty value is left out.

use std::collections::{BTreeMap, BTreeSet};

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::material::built_in_material;
use mitcad_model::properties::PropertyOwner;

use super::Document;
use super::setup_sheet::{Words, esc};
use crate::cam::{CamSetup, StockCut, WorkMaterial};
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;

const PART_NUMBER: &str = "Part number";
const REVISION: &str = "Revision";
const DESCRIPTION: &str = "Description";
const MATERIAL: &str = "Material";
const QUANTITY: &str = "Quantity";
const PROJECT: &str = "Project";
const AUTHOR: &str = "Author";

/// What tells a part from another: these come from one place, never a
/// number from the part with a revision from the design.
const IDENTITY: [&str; 3] = [PART_NUMBER, REVISION, DESCRIPTION];

/// The material a setup cuts, by its id and name and what it cuts like.
struct CutMaterial {
    id: Option<String>,
    name: String,
    group: Option<WorkMaterial>,
}

/// The material `setup` cuts, one of the design's (mitcad#7215); none when
/// it has none. The one place that reads it for the sheet's part block.
fn cut_material<K: Kernel>(doc: &Document<K>, setup: &CamSetup) -> Option<CutMaterial> {
    let material = doc.stock_found(setup).material()?;
    Some(CutMaterial {
        id: Some(material.id.clone()),
        name: material.name.clone(),
        group: StockCut::of(material).group,
    })
}

/// A part's own material: its id in the design (none for one typed as a
/// property) and its name.
struct OwnMaterial {
    id: Option<String>,
    name: String,
}

/// Whether a part's own material is the one the setup cuts; none when that
/// cannot be told (a material of the user's own).
fn same_material(own: &OwnMaterial, cut: &CutMaterial) -> Option<bool> {
    let name = own.name.trim();
    if (own.id.is_some() && own.id == cut.id)
        || cut.name.eq_ignore_ascii_case(name)
        || cut.group.is_some_and(|group| {
            [group.label(), group.word()]
                .iter()
                .any(|n| n.eq_ignore_ascii_case(name))
        })
    {
        return Some(true);
    }
    // A built-in material still as MitCad has it, by what it is cut as.
    let built_in = built_in_material(own.id.as_deref()?).filter(|m| m.name == own.name)?;
    match StockCut::of(built_in).group {
        Some(group) => cut.group.map(|cut| cut == group),
        // Nothing a cutting group is of.
        None if matches!(built_in.id.as_str(), "glass" | "water") => Some(false),
        None => None,
    }
}

/// A part of a setup as its sheet lists it; an empty text is one the
/// design does not have.
#[derive(Default)]
struct SheetPart {
    name: String,
    number: String,
    revision: String,
    description: String,
    materials: Vec<OwnMaterial>,
    quantity: String,
    /// The quantity is the bill of materials', not one written.
    quantity_listed: bool,
    project: String,
    author: String,
    /// How many of it the setup machines; none for the whole design's row.
    count: Option<usize>,
}

impl SheetPart {
    fn material_names(&self) -> String {
        let names: Vec<&str> = self.materials.iter().map(|m| m.name.as_str()).collect();
        names.join(", ")
    }

    /// Whether the design says anything of it but its name and count.
    fn known(&self) -> bool {
        !self.materials.is_empty()
            || (!self.quantity_listed && !self.quantity.is_empty())
            || [
                &self.number,
                &self.revision,
                &self.description,
                &self.project,
                &self.author,
            ]
            .iter()
            .any(|text| !text.is_empty())
    }
}

/// A body in a setup and the occurrences that place it (none when they
/// cannot be told).
type Placed = (BodyUid, Option<Vec<OccurrenceUid>>);

/// What a column of the parts' table shows of a part.
type Cell = Box<dyn Fn(&SheetPart) -> String>;

/// The bodies `setup` machines, a machined piece as the body it stands for
/// (as the bill of materials counts it), each once per placement; on a
/// nest's sheet once per copy.
fn setup_bodies<K: Kernel>(doc: &Document<K>, setup: &CamSetup) -> Vec<Placed> {
    if let Ok(Some((n, s))) = doc.cam_nest_sheet(setup) {
        let nest = &doc.state().cam.nests[n];
        return nest
            .copies_on(&nest.layout.sheets[s].id)
            .map(|copy| {
                let path = doc.cam_path(doc.body_component(copy.body), &copy.occurrence);
                (copy.body, path.ok())
            })
            .collect();
    }
    let mut seen: BTreeSet<Placed> = BTreeSet::new();
    let mut placed: Vec<Placed> = Vec::new();
    for (body, _, occurrence) in doc.cam_setup_bodies_at(setup).unwrap_or_default() {
        let path = doc.cam_path(doc.body_component(body), &occurrence).ok();
        let body = doc.machined_occurrences().replaced_by(body).unwrap_or(body);
        let one = (body, path);
        if seen.insert(one.clone()) {
            placed.push(one);
        }
    }
    placed
}

/// How many of a part `bodies` are: each of its components as often as its
/// most placed body, so that a part of several bodies counts once.
fn count_of<K: Kernel>(doc: &Document<K>, bodies: &[Placed]) -> Option<usize> {
    let mut placed: BTreeMap<BodyUid, usize> = BTreeMap::new();
    for (body, _) in bodies {
        *placed.entry(*body).or_default() += 1;
    }
    let mut most: BTreeMap<Option<ComponentUid>, usize> = BTreeMap::new();
    for (body, n) in placed {
        let of = most.entry(doc.body_component(body)).or_default();
        *of = n.max(*of);
    }
    (!most.is_empty()).then(|| most.values().sum())
}

/// An owner's text for the sheet as a title block shows it: a body's own,
/// else its component's; empty when the design has none.
fn text<K: Kernel>(doc: &Document<K>, owner: PropertyOwner, key: &str) -> String {
    let component = match owner {
        PropertyOwner::Component(component) => Some(component),
        PropertyOwner::Body(body) => doc.body_component(body),
        PropertyOwner::Occurrence(_) => None,
    };
    let own = match owner {
        PropertyOwner::Body(_) => doc.owner_property_text(owner, key),
        _ => None,
    };
    own.filter(|v| !v.trim().is_empty())
        .or_else(|| doc.title_text(component, key, DecimalSeparator::default()))
        .map(|v| v.trim().to_owned())
        .unwrap_or_default()
}

/// Whether an owner has a value of its own that tells it from other parts.
fn has_identity<K: Kernel>(doc: &Document<K>, owner: PropertyOwner) -> bool {
    IDENTITY.iter().any(|key| {
        let value = match owner {
            PropertyOwner::Component(component) => {
                doc.component_property_for_title(component, key, DecimalSeparator::default())
            }
            _ => doc.owner_property_text(owner, key),
        };
        value.is_some_and(|v| !v.trim().is_empty())
    })
}

/// How many of an owner the design has by its bill of materials; not said
/// of the design itself and its own bodies, which are there once.
fn listed_quantity<K: Kernel>(
    rows: &[mitcad_model::BomRow],
    list: &[mitcad_model::PartsListRow],
    doc: &Document<K>,
    owner: PropertyOwner,
) -> String {
    let component = match owner {
        PropertyOwner::Component(component) => Some(component),
        PropertyOwner::Body(body) => doc.body_component(body),
        PropertyOwner::Occurrence(_) => None,
    };
    if component.is_none_or(|c| c.is_root()) {
        return String::new();
    }
    let quantity: usize = rows
        .iter()
        .filter(|row| row.owners.contains(&owner))
        .map(|row| row.part.quantity)
        .sum();
    let quantity = match quantity {
        // Bodies listed one by one: their component as often as placed.
        0 => list
            .iter()
            .find(|row| Some(row.component) == component)
            .map_or(0, |row| row.quantity),
        n => n,
    };
    match quantity {
        0 => String::new(),
        n => n.to_string(),
    }
}

/// The parts of `setup` in the order it has them, each once; `design`: the
/// design's name, for what is the design itself.
fn parts_of<K: Kernel>(
    doc: &Document<K>,
    setup: &CamSetup,
    design: Option<&str>,
) -> Vec<SheetPart> {
    const ROOT: PropertyOwner = PropertyOwner::Component(ComponentUid::ROOT);
    let bodies = setup_bodies(doc, setup);
    let in_components = bodies
        .iter()
        .any(|(body, _)| doc.body_component(*body).is_some_and(|c| !c.is_root()));
    // The bill of materials' rows and which components it counts as one:
    // only for a design of components.
    let (rows, list) = match in_components {
        true => (doc.bom_rows(false), doc.parts_list()),
        false => (Vec::new(), Vec::new()),
    };
    let same = doc.counted_as(&list);
    let part_of = |uid: BodyUid| {
        let body = PropertyOwner::Body(uid);
        if doc.body_listed_alone(uid) && has_identity(doc, body) {
            return body;
        }
        let component = doc.body_component(uid).unwrap_or(ComponentUid::ROOT);
        PropertyOwner::Component(same.get(&component).copied().unwrap_or(component))
    };
    let mut owners: BTreeMap<BodyUid, PropertyOwner> = BTreeMap::new();
    let mut parts: Vec<(PropertyOwner, Vec<Placed>)> = Vec::new();
    for placed in bodies {
        let owner = *owners.entry(placed.0).or_insert_with(|| part_of(placed.0));
        match parts.iter_mut().find(|(o, _)| *o == owner) {
            Some((_, of_it)) => of_it.push(placed),
            None => parts.push((owner, vec![placed])),
        }
    }
    // A setup of sketches alone machines the design.
    if parts.is_empty() {
        parts.push((ROOT, Vec::new()));
    }
    let single = parts.len() == 1;
    let of_design = |key: &str| text(doc, ROOT, key);
    let or_design = |own: String, key: &str| if own.is_empty() { of_design(key) } else { own };
    let design_name = || match design {
        Some(name) => name.to_owned(),
        None => doc.assembly().name(ComponentUid::ROOT),
    };
    let mut unnamed = false;
    let mut out: Vec<SheetPart> = Vec::new();
    for (owner, bodies) in &parts {
        let own = has_identity(doc, *owner);
        unnamed |= !own && *owner != ROOT;
        // The only part without values of its own goes by the design's.
        let named_by = if own || !single { *owner } else { ROOT };
        let name = match owner {
            PropertyOwner::Body(body) => match doc.body_component(*body) {
                Some(component) if !component.is_root() => format!(
                    "{} / {}",
                    doc.assembly().name(component),
                    doc.body_name(*body)
                ),
                _ => doc.body_name(*body),
            },
            PropertyOwner::Component(component) if !component.is_root() => {
                doc.assembly().name(*component)
            }
            _ => design_name(),
        };
        let mut quantity = text(doc, *owner, QUANTITY);
        if quantity.is_empty() {
            quantity = text(doc, named_by, QUANTITY);
        }
        let quantity_listed = quantity.is_empty();
        if quantity_listed {
            quantity = listed_quantity(&rows, &list, doc, *owner);
        }
        out.push(SheetPart {
            name,
            number: text(doc, named_by, PART_NUMBER),
            revision: text(doc, named_by, REVISION),
            description: text(doc, named_by, DESCRIPTION),
            materials: own_materials(doc, *owner, bodies),
            quantity,
            quantity_listed,
            project: or_design(text(doc, *owner, PROJECT), PROJECT),
            author: or_design(text(doc, *owner, AUTHOR), AUTHOR),
            count: count_of(doc, bodies),
        });
    }
    // Several parts, some without values of their own: the design's in a
    // row of its own, so that they are never read as one part's.
    if !single
        && unnamed
        && !parts.iter().any(|(owner, _)| *owner == ROOT)
        && has_identity(doc, ROOT)
    {
        out.push(SheetPart {
            name: design_name(),
            number: of_design(PART_NUMBER),
            revision: of_design(REVISION),
            description: of_design(DESCRIPTION),
            quantity: of_design(QUANTITY),
            project: of_design(PROJECT),
            author: of_design(AUTHOR),
            ..SheetPart::default()
        });
    }
    out
}

/// A part's own material as a title block shows it: its property Material,
/// else its bodies' materials, each once; none for a body without one.
fn own_materials<K: Kernel>(
    doc: &Document<K>,
    owner: PropertyOwner,
    bodies: &[Placed],
) -> Vec<OwnMaterial> {
    let written = text(doc, owner, MATERIAL);
    if !written.is_empty() {
        return vec![OwnMaterial {
            id: None,
            name: written,
        }];
    }
    let mut out: Vec<OwnMaterial> = Vec::new();
    for (body, path) in bodies {
        let path = path.as_deref().filter(|p| !p.is_empty());
        if let Some(material) = doc.body_material_named(*body, path)
            && !out.iter().any(|m| m.name == material.name)
        {
            out.push(OwnMaterial {
                id: Some(material.id.clone()),
                name: material.name.clone(),
            });
        }
    }
    out
}

/// The sheet's block of the parts `setup` machines: a table with a row for
/// each and a column for what any of them has, and what the setup cuts
/// when a part's own material is another. Empty for a setup of one part
/// the design says nothing of.
pub(super) fn parts_html<K: Kernel>(
    doc: &Document<K>,
    setup: &CamSetup,
    design: Option<&str>,
    w: &Words<'_>,
) -> String {
    let parts = parts_of(doc, setup, design);
    if let [one] = parts.as_slice()
        && !one.known()
        && one.count.unwrap_or(1) == 1
    {
        return String::new();
    }
    let cut = cut_material(doc, setup);
    let several = parts.len() > 1 || parts.iter().any(|p| p.count.is_some_and(|n| n > 1));
    let mut columns: Vec<(&str, Cell)> = vec![
        ("Part name", Box::new(|p: &SheetPart| p.name.clone())),
        ("Part number", Box::new(|p: &SheetPart| p.number.clone())),
        (
            "Part revision",
            Box::new(|p: &SheetPart| p.revision.clone()),
        ),
        (
            "Part description",
            Box::new(|p: &SheetPart| p.description.clone()),
        ),
    ];
    match &cut {
        Some(cut) => {
            let name = cut.name.clone();
            columns.push((
                "Material cut",
                Box::new(move |p: &SheetPart| match p.count {
                    None if several => String::new(),
                    _ => name.clone(),
                }),
            ));
        }
        None => columns.push(("Part material", Box::new(SheetPart::material_names))),
    }
    columns.push((
        "Part quantity",
        Box::new(|p: &SheetPart| p.quantity.clone()),
    ));
    if several {
        columns.push((
            "Count in the setup",
            Box::new(|p: &SheetPart| p.count.map_or_else(String::new, |n| n.to_string())),
        ));
    }
    columns.push(("Project name", Box::new(|p: &SheetPart| p.project.clone())));
    columns.push(("Part author", Box::new(|p: &SheetPart| p.author.clone())));
    columns.retain(|(_, cell)| parts.iter().any(|p| !cell(p).is_empty()));

    let mut html = String::from("<table class=\"parts\">\n<tr>");
    for (head, _) in &columns {
        html.push_str(&format!("<th>{}</th>", esc(&w.t(head))));
    }
    html.push_str("</tr>\n");
    for part in &parts {
        html.push_str("<tr>");
        for (_, cell) in &columns {
            html.push_str(&format!("<td class=\"text\">{}</td>", esc(&cell(part))));
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</table>\n");
    let Some(cut) = cut else {
        return html;
    };
    // What the parts' own materials are where the setup cuts another, and
    // where nobody can tell whether it does.
    for (same, class, label) in [
        (
            Some(false),
            "warn",
            "The setup cuts another material than the part's own:",
        ),
        (
            None,
            "own-material",
            "The part's own material, by the design:",
        ),
    ] {
        let of: Vec<String> = parts
            .iter()
            .filter_map(|part| {
                let names: Vec<&str> = part
                    .materials
                    .iter()
                    .filter(|own| same_material(own, &cut) == same)
                    .map(|own| own.name.as_str())
                    .collect();
                (!names.is_empty()).then(|| match parts.len() {
                    1 => names.join(", "),
                    _ => format!("{} ({})", part.name, names.join(", ")),
                })
            })
            .collect();
        if !of.is_empty() {
            html.push_str(&format!(
                "<p class=\"{class}\">{} {}</p>\n",
                esc(&w.t(label)),
                esc(&of.join(", "))
            ));
        }
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parts_material_is_compared_only_when_it_can_be() {
        let own = |id: Option<&str>, name: &str| OwnMaterial {
            id: id.map(str::to_owned),
            name: name.to_owned(),
        };
        let built_in = |id: &str| own(Some(id), &built_in_material(id).unwrap().name);
        let cut = |group: WorkMaterial| CutMaterial {
            id: None,
            name: group.label().to_owned(),
            group: Some(group),
        };
        let steel = cut(WorkMaterial::Steel1040);
        assert_eq!(same_material(&built_in("steel"), &steel), Some(true));
        assert_eq!(same_material(&built_in("aluminum"), &steel), Some(false));
        assert_eq!(same_material(&built_in("titanium"), &steel), Some(false));
        // Another alloy of the same metal is another material to cut.
        let alloy = cut(WorkMaterial::Steel4140);
        assert_eq!(same_material(&built_in("steel"), &alloy), Some(false));
        // By its name, and never guessed from one that is the user's own.
        let typed = own(None, "alloy steel 4140");
        assert_eq!(same_material(&typed, &alloy), Some(true));
        assert_eq!(same_material(&own(None, "S355"), &steel), None);
        assert_eq!(same_material(&own(Some("custom1"), "S355"), &steel), None);
        assert_eq!(same_material(&own(Some("steel"), "My steel"), &steel), None);
        // Titanium and cast iron are cut by groups of their own (mitcad#7215).
        let titanium = cut(WorkMaterial::Titanium6Al4V);
        assert_eq!(same_material(&built_in("titanium"), &titanium), Some(true));
        assert_eq!(
            same_material(&built_in("cast_iron"), &titanium),
            Some(false)
        );
        assert_eq!(same_material(&built_in("glass"), &titanium), Some(false));
        // One of the user's own without a cutting group: itself, and no word
        // of how it compares with another.
        let shop = CutMaterial {
            id: Some("custom1".to_owned()),
            name: "S355".to_owned(),
            group: None,
        };
        assert_eq!(
            same_material(&own(Some("custom1"), "S355"), &shop),
            Some(true)
        );
        assert_eq!(same_material(&built_in("steel"), &shop), None);
    }
}
