// SPDX-License-Identifier: MIT
//! My Part Numbers against the libraries (mitcad#6168;
//! `mitcad_model::part_numbers`): the designations of the sizes of the
//! fetched libraries' components, which an import into the user's list is
//! matched by, and the user's numbers put beside the libraries' articles in
//! the library commands' answers (`supplier_parts`, `suppliers`), so that
//! the pickers' Supplier filters and Supplier Articles have them. The
//! libraries and the designs are left as they are.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use gix::ObjectId;
use mitcad_model::configurations::{ConfigurationRow, constant_text_in};
use mitcad_model::expr::Unit;
use mitcad_model::library::{NON_STANDARD, SupplierPart, standard_in_pattern};
use mitcad_model::part_numbers::{self, LibrarySizes, PartNumbers, folded};
use mitcad_model::part_options::CutLength;
use serde::Deserialize;
use serde_json::{Value, json};

use super::manifest::{Manifest, ManifestComponent, Supplier};
use super::{LibraryCache, LibraryRepo, RepoKind};
use crate::VcsError;
use crate::api::{optional, text};

/// The designations of one size of a component: a configuration row, or
/// the component itself when its design has no rows.
#[derive(Debug, Clone, Default, PartialEq)]
struct SizeNames {
    row: Option<String>,
    /// By each standard the row belongs to.
    names: Vec<String>,
    /// Those with a length the user chooses (`Slot cover L=350`).
    lengths: Vec<LengthName>,
}

impl SizeNames {
    /// Whether one of its designations is `name`.
    #[cfg(test)]
    fn has(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name) || self.has_length(name)
    }

    /// Whether `name` is its designation with a length the component is cut
    /// to.
    fn has_length(&self, name: &str) -> bool {
        self.lengths.iter().any(|l| l.has(name))
    }
}

/// A designation with a length in it: the text before and after the number
/// and the shortest and longest in millimetres.
#[derive(Debug, Clone, PartialEq)]
struct LengthName {
    before: String,
    after: String,
    min: f64,
    max: f64,
}

impl LengthName {
    fn has(&self, name: &str) -> bool {
        name.strip_prefix(self.before.as_str())
            .and_then(|rest| rest.strip_suffix(self.after.as_str()))
            .filter(|number| number.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
            // As a designation writes it: not `0350` or `350.0`.
            .and_then(|number| {
                number
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.to_string() == number)
            })
            .is_some_and(|mm| mm > 0.0 && mm >= self.min && mm <= self.max)
    }
}

/// What the designations need of a design: its table and parameters.
#[derive(Deserialize)]
struct TableOnly {
    #[serde(default)]
    configurations: Option<Value>,
    #[serde(default)]
    parameters: Vec<Value>,
}

/// The sizes of a component's design at a commit; read once per process,
/// as a commit never changes.
fn sizes_of(
    repo: &LibraryRepo,
    commit: ObjectId,
    component: &ManifestComponent,
) -> Arc<Vec<SizeNames>> {
    type Read = HashMap<(ObjectId, String), Arc<Vec<SizeNames>>>;
    static READ: Mutex<Option<Read>> = Mutex::new(None);
    let key = (commit, component.id.clone());
    if let Some(sizes) = READ
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|read| read.get(&key))
    {
        return sizes.clone();
    }
    let design = repo
        .read(commit, &component.path)
        .ok()
        .flatten()
        .and_then(|data| serde_json::from_slice::<TableOnly>(&data).ok());
    let Some(design) = design else {
        return Arc::default();
    };
    let sizes = Arc::new(sizes_in(design, component));
    READ.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key, sizes.clone());
    sizes
}

fn sizes_in(design: TableOnly, component: &ManifestComponent) -> Vec<SizeNames> {
    // Each parameter's expression and unit, for the options a row leaves.
    let parameters: BTreeMap<String, (String, Option<Unit>)> = design
        .parameters
        .iter()
        .filter_map(|p| {
            let unit = p.get("unit").and_then(Value::as_str);
            Some((
                p.get("name")?.as_str()?.to_owned(),
                (
                    p.get("expression")?.as_str()?.to_owned(),
                    unit.and_then(|u| Unit::parse(u).ok()),
                ),
            ))
        })
        .collect();
    let table = design
        .configurations
        .and_then(|table| {
            super::api::design_table(
                &json!({"configurations": table, "parameters": design.parameters}),
            )
        })
        .unwrap_or_default();
    let naming = RowNaming {
        component,
        options: &table.options,
        parameters: &parameters,
        length: CutLength::of(component.build.as_ref()),
    };
    if table.rows.is_empty() {
        vec![naming.size(None)]
    } else {
        table.rows.iter().map(|r| naming.size(Some(r))).collect()
    }
}

/// How the parts made of a component's rows are designated, as
/// `mitcad_model::part_options::combination` does it for one part.
struct RowNaming<'a> {
    component: &'a ManifestComponent,
    options: &'a [String],
    parameters: &'a BTreeMap<String, (String, Option<Unit>)>,
    length: Option<CutLength>,
}

impl RowNaming<'_> {
    fn size(&self, row: Option<&ConfigurationRow>) -> SizeNames {
        let mut out = SizeNames {
            row: row.map(|r| r.name.clone()),
            ..SizeNames::default()
        };
        if let Some(own) = row.and_then(|r| r.designation.as_ref()) {
            out.names.push(folded(own));
            return out;
        }
        let component = self.component;
        let pattern = if !component.designation.trim().is_empty() {
            component.designation.as_str()
        } else if row.is_none() && !self.options.is_empty() {
            // Named by its options' values: no size of its own.
            return out;
        } else if component.standard.trim().is_empty() {
            "{name} {config}"
        } else {
            "{standard} {config}"
        };
        let tags: Vec<&str> = row
            .and_then(|r| component.rows.get(&r.name))
            .into_iter()
            .flat_map(|block| &block.standards)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if tags.is_empty() {
            self.name(pattern, row, None, &mut out);
        }
        for tag in tags {
            self.name(pattern, row, Some(tag), &mut out);
        }
        out
    }

    /// Adds the designation by one standard to a size's.
    fn name(
        &self,
        pattern: &str,
        row: Option<&ConfigurationRow>,
        tag: Option<&str>,
        out: &mut SizeNames,
    ) {
        let (pattern, non_standard) = standard_in_pattern(pattern, &self.component.standard, tag);
        let mut text = pattern
            .replace("{name}", &self.component.name)
            .replace("{config}", row.map_or("", |r| r.name.as_str()));
        // A length that the row does not give is the user's to choose.
        let length = self
            .length
            .as_ref()
            .filter(|l| row.is_none_or(|r| !r.values.contains_key(&l.parameter)));
        for option in self.options {
            if length.is_some_and(|l| l.parameter == *option) {
                continue;
            }
            let (expression, unit) = self
                .parameters
                .get(option)
                .map_or((None, None), |(e, u)| (Some(e), *u));
            let value = row
                .and_then(|r| r.values.get(option))
                .or(expression)
                .and_then(|e| constant_text_in(e, unit));
            if let Some(value) = value {
                text = text.replace(&format!("{{{option}}}"), &value);
            }
        }
        if non_standard {
            text.push_str(&format!(" ({NON_STANDARD})"));
        }
        let text = folded(&text);
        if let Some(length) = length
            && let Some((before, after)) = text.split_once(&format!("{{{}}}", length.parameter))
        {
            let limit = |given: &Option<String>, none: f64| {
                given
                    .as_deref()
                    .and_then(|e| constant_text_in(e, None)?.parse::<f64>().ok())
                    .unwrap_or(none)
            };
            if !has_placeholder(before) && !has_placeholder(after) {
                out.lengths.push(LengthName {
                    before: before.to_owned(),
                    after: after.to_owned(),
                    min: limit(&length.min, 0.0),
                    max: limit(&length.max, f64::INFINITY),
                });
            }
        } else if !has_placeholder(&text) && !text.is_empty() && !out.names.contains(&text) {
            out.names.push(text);
        }
    }
}

/// Whether a designation has a value in braces that nothing gave.
fn has_placeholder(text: &str) -> bool {
    text.split_once('{')
        .is_some_and(|(_, rest)| rest.contains('}'))
}

fn known_suppliers(manifest: &Manifest) -> Vec<(String, String)> {
    manifest
        .suppliers
        .iter()
        .map(|s| (s.id.clone(), s.name.clone()))
        .collect()
}

/// The user's numbers of a component's sizes.
#[derive(Debug, Default)]
pub(super) struct OwnArticles {
    list: Arc<PartNumbers>,
    known: Vec<(String, String)>,
    /// Those of each row, and of a component without rows (None).
    rows: BTreeMap<Option<String>, Vec<SupplierPart>>,
    /// Every one of the component's sizes and lengths.
    all: Vec<SupplierPart>,
}

impl OwnArticles {
    /// The numbers of `component`; nothing is read without a list.
    pub(super) fn of(
        repo: &LibraryRepo,
        commit: ObjectId,
        manifest: &Manifest,
        component: &ManifestComponent,
    ) -> Self {
        let list = part_numbers::current();
        if list.is_empty() {
            return Self::default();
        }
        let known = known_suppliers(manifest);
        let mut rows = BTreeMap::new();
        let mut all = Vec::new();
        for size in sizes_of(repo, commit, component).iter() {
            let own = list.articles(size.names.iter().map(String::as_str), &known);
            if !size.lengths.is_empty() {
                all.extend(list.articles_where(|name| size.has_length(name), &known));
            }
            if !own.is_empty() {
                all.extend(own.iter().cloned());
                rows.insert(size.row.clone(), own);
            }
        }
        Self {
            list,
            known,
            rows,
            all,
        }
    }

    /// The user's articles of a row, then the library's.
    pub(super) fn row(&self, row: &str, library: Vec<SupplierPart>) -> Vec<SupplierPart> {
        let own = self.rows.get(&Some(row.to_owned())).cloned();
        part_numbers::merged(own.unwrap_or_default(), library)
    }

    /// The user's articles of a component without rows.
    pub(super) fn whole(&self) -> &[SupplierPart] {
        self.rows
            .get(&None::<String>)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The user's articles of the combination of options designated so (in
    /// its row, if it is one), then the library's.
    pub(super) fn combination(
        &self,
        row: Option<&str>,
        designation: &str,
        library: Vec<SupplierPart>,
    ) -> Vec<SupplierPart> {
        let row = self.rows.get(&row.map(str::to_owned));
        let own = match row {
            Some(own) => own.clone(),
            None => self.list.articles([designation], &self.known),
        };
        part_numbers::merged(own, library)
    }

    /// The suppliers with articles of the component: the library's as the
    /// manifest gives them, then the user's others (`own`).
    pub(super) fn suppliers(&self, library: &[&Supplier]) -> Vec<Value> {
        let mut out: Vec<Value> = library.iter().map(|s| json!(s)).collect();
        let mut ids: BTreeSet<String> = library.iter().map(|s| s.id.to_lowercase()).collect();
        for article in &self.all {
            if ids.insert(article.supplier.to_lowercase()) {
                out.push(
                    json!({"id": article.supplier, "name": article.supplier_name,
                                "own": true}),
                );
            }
        }
        out
    }

    /// Whether an article of the component is `supplier`'s (its id or
    /// name, compared without case).
    pub(super) fn has_supplier(&self, supplier: &str) -> bool {
        let wanted = supplier.trim().to_lowercase();
        self.all.iter().any(|a| {
            a.supplier.to_lowercase() == wanted || a.supplier_name.to_lowercase() == wanted
        })
    }

    /// Whether an article of the component has the part number.
    pub(super) fn has_part_number(&self, number: &str) -> bool {
        self.all
            .iter()
            .any(|a| a.part_number.trim().eq_ignore_ascii_case(number.trim()))
    }
}

/// The sizes that `designations` name in the fetched libraries at their
/// newest versions, and the libraries' suppliers
/// (`LinkResolver::library_sizes`). Without designations only the
/// suppliers: no design is read.
pub(super) fn library_sizes(cache: &LibraryCache, designations: &[String]) -> LibrarySizes {
    let mut found: BTreeMap<&str, Option<Vec<String>>> =
        designations.iter().map(|d| (d.as_str(), None)).collect();
    let mut suppliers: Vec<(String, String)> = Vec::new();
    for repo in cache.clones_read(&[]).read {
        let Ok(Some(head)) = repo.head() else {
            continue;
        };
        if repo.kind(head) != RepoKind::Library {
            continue;
        }
        let Some(commit) = repo
            .newest()
            .ok()
            .flatten()
            .and_then(|version| repo.resolve(&version.rev).ok())
        else {
            continue;
        };
        let Ok(manifest) = repo.manifest(commit) else {
            continue;
        };
        for supplier in known_suppliers(&manifest) {
            if !suppliers.iter().any(|(id, _)| *id == supplier.0) {
                suppliers.push(supplier);
            }
        }
        if found.is_empty() {
            continue;
        }
        for component in &manifest.components {
            for size in sizes_of(&repo, commit, component).iter() {
                let mut add = |name: &str, names: &[String]| {
                    if let Some(sizes) = found.get_mut(name) {
                        let sizes = sizes.get_or_insert_default();
                        for name in names {
                            if !sizes.contains(name) {
                                sizes.push(name.clone());
                            }
                        }
                    }
                };
                for name in &size.names {
                    add(name, &size.names);
                }
                if !size.lengths.is_empty() {
                    for name in designations.iter().filter(|d| size.has_length(d)) {
                        // The same length by the size's other standards.
                        let names: Vec<String> = size
                            .lengths
                            .iter()
                            .filter_map(|l| {
                                let own = size.lengths.iter().find(|own| own.has(name))?;
                                let number = name
                                    .strip_prefix(own.before.as_str())?
                                    .strip_suffix(own.after.as_str())?;
                                Some(format!("{}{number}{}", l.before, l.after))
                            })
                            .collect();
                        add(name, &names);
                    }
                }
            }
        }
    }
    LibrarySizes {
        sizes: designations
            .iter()
            .map(|d| found.get(d.as_str()).cloned().flatten())
            .collect(),
        suppliers,
    }
}

/// The ids of the shops of `shops` that are suppliers of the user's list:
/// chosen in every region, beside the region's shops (`supplier_shops`'
/// `chosen`).
pub(super) fn chosen_own(cache: &LibraryCache, shops: &[String]) -> Vec<String> {
    let list = part_numbers::current();
    if list.is_empty() || shops.is_empty() {
        return Vec::new();
    }
    list.suppliers(&library_sizes(cache, &[]).suppliers)
        .into_iter()
        .map(|s| s.id)
        .filter(|id| {
            shops
                .iter()
                .any(|shop| shop.trim().to_lowercase() == id.to_lowercase())
        })
        .collect()
}

/// The commands of the user's list: `my_part_numbers`,
/// `import_my_part_numbers` and `remove_my_part_numbers`, with the fields
/// and answers the model's query and commands of the same names have.
pub(super) fn command(
    name: &str,
    command: &Value,
    cache: &LibraryCache,
) -> Result<Value, VcsError> {
    let flag = |key: &str| command.get(key).and_then(Value::as_bool).unwrap_or(false);
    let find = |designations: &[String]| -> Result<LibrarySizes, String> {
        Ok(library_sizes(cache, designations))
    };
    let answer = match name {
        "my_part_numbers" => part_numbers::list_json(flag("csv"), &find),
        "import_my_part_numbers" => {
            let headings = match command.get("headings") {
                None | Some(Value::Null) => part_numbers::Headings::new(),
                Some(given) => serde_json::from_value(given.clone())
                    .map_err(|e| VcsError::Command(format!("headings: {e}")))?,
            };
            // An empty text is an empty file, which the import says.
            let text = command.get("text").and_then(Value::as_str).unwrap_or("");
            part_numbers::import_json(text, flag("check"), &headings, &find)
        }
        _ => part_numbers::remove_json(text(command, "supplier")?, &find),
    };
    answer.map_err(VcsError::Command)
}

/// The commands' answers as text for people (`mitcad-cli library
/// numbers`); the list as CSV when it was asked for.
pub(super) fn describe(command: &Value, answer: &Value) -> String {
    use std::fmt::Write;
    let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
    if let Some(csv) = answer["csv"].as_str() {
        return csv.to_owned();
    }
    let mut out = String::new();
    match optional(command, "cmd").unwrap_or("") {
        "my_part_numbers" => {
            let _ = writeln!(out, "My Part Numbers: {}", answer["count"]);
            for supplier in answer["suppliers"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "  {}: {}", s(&supplier["name"]), supplier["count"]);
            }
        }
        "import_my_part_numbers" => {
            let refused = answer["unmatched"].as_array().map_or(0, Vec::len);
            let _ = writeln!(
                out,
                "{} new, {} changed, {} the same, {refused} not matched{}",
                answer["new"],
                answer["changed"],
                answer["same"],
                if command["check"] == true {
                    "; nothing saved"
                } else {
                    ""
                }
            );
            for row in answer["unmatched"].as_array().into_iter().flatten() {
                let _ = writeln!(
                    out,
                    "  line {}: {}: {}",
                    row["line"],
                    s(&row["designation"]),
                    s(&row["reason"])
                );
            }
        }
        _ => {
            let _ = writeln!(
                out,
                "Removed {} part numbers of {}",
                answer["removed"],
                s(&answer["supplier"])
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn component(value: Value) -> ManifestComponent {
        serde_json::from_value(value).unwrap()
    }

    fn sizes(design: Value, manifest: Value) -> Vec<SizeNames> {
        sizes_in(
            serde_json::from_value(design).unwrap(),
            &component(manifest),
        )
    }

    #[test]
    fn a_row_is_designated_by_each_of_its_standards() {
        let design = json!({
            "parameters": [{"name": "Size", "expression": "'M6'", "unit": "Text"},
                           {"name": "Length", "expression": "20 mm", "unit": "mm"}],
            "configurations": {"options": ["Size", "Length"], "closed": true, "rows": [
                {"name": "M6x20", "values": {"Size": "'M6'", "Length": "20 mm"}},
                {"name": "M6x6", "values": {"Size": "'M6'", "Length": "6 mm"}},
                {"name": "M6x20 A2", "values": {"Size": "'M6'", "Length": "20 mm"},
                 "designation": "ISO 4762 M6x20, A2"}]}});
        let read = sizes(
            design,
            json!({"id": "screw", "path": "screw.mitcad", "name": "Screw", "standard": "ISO 4762",
                   "designation": "{standard} {Size}x{Length}",
                   "rows": {"M6x20": {"standards": ["ISO 4762", "DIN 912"]},
                            "M6x6": {"standards": ["non-standard"]}}}),
        );
        assert_eq!(read[0].row.as_deref(), Some("M6x20"));
        assert_eq!(read[0].names, ["ISO 4762 M6x20", "DIN 912 M6x20"]);
        assert_eq!(read[1].names, ["M6x6 (non-standard)"]);
        assert_eq!(read[2].names, ["ISO 4762 M6x20, A2"]);
        assert!(read[0].has("DIN 912 M6x20") && !read[0].has("DIN 912 M6x2"));
    }

    #[test]
    fn a_length_is_matched_within_the_components_limits() {
        let read = sizes(
            json!({"parameters": [{"name": "L", "expression": "1000 mm", "unit": "mm"}]}),
            json!({"id": "cover", "path": "cover.mitcad", "name": "Cover",
                   "designation": "Slot cover L={L}",
                   "build": {"length": {"parameter": "L", "min": "10 mm", "max": "1000 mm"}}}),
        );
        assert_eq!(read.len(), 1);
        assert!(read[0].row.is_none() && read[0].names.is_empty());
        assert!(read[0].has("Slot cover L=350") && read[0].has("Slot cover L=12.5"));
        for other in [
            "Slot cover L=5",
            "Slot cover L=1001",
            "Slot cover L=0350",
            "Slot cover L=",
            "Slot cover L=x",
            "Slot cover",
        ] {
            assert!(!read[0].has(other), "{other}");
        }
    }

    #[test]
    fn a_component_without_rows_is_one_size() {
        let read = sizes(
            json!({"parameters": []}),
            json!({"id": "bracket", "path": "bracket.mitcad", "name": "Bracket 40"}),
        );
        assert_eq!(read[0].names, ["Bracket 40"]);
        // A value nothing gives: no designation to match.
        let read = sizes(
            json!({"parameters": []}),
            json!({"id": "bracket", "path": "bracket.mitcad", "name": "Bracket",
                   "designation": "Bracket {Colour}"}),
        );
        assert!(read[0].names.is_empty());
    }
}
