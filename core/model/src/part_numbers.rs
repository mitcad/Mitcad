// SPDX-License-Identifier: MIT
//! My Part Numbers (mitcad#6168; `docs/libraries.md`, "The user's own part
//! numbers"): the user's list of any supplier's part numbers for the sizes
//! of the libraries' components. It is one file ([`FILE`]) in the user's
//! library folder beside their materials
//! ([`crate::print_library::user_library`]), never in a design or a
//! library: what a design keeps of a library stays the library's, and the
//! user's numbers are put beside them when a list is shown.
//!
//! An entry names its size by the designation the bill of materials shows
//! (`ISO 4762 M6x20, 8.8 zinc plated`) and keeps the size's other
//! designations (`DIN 912 M6x20, 8.8 zinc plated`) in `also`, so that a
//! part named by another of its row's standards has the number too. An
//! import takes only designations that a library on this computer has a
//! size for ([`LibrarySizes`], which the library side finds); nothing is
//! guessed from one that is nearly the same.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::library::SupplierPart;
use crate::parameters_csv::{records, write_record};

/// The list's file in the user's library folder.
pub const FILE: &str = "part-numbers.json";
/// The file's `format`.
pub const FORMAT: &str = "mitcad-part-numbers";
/// The largest CSV text read.
pub const MAX_CSV: usize = 16 << 20;

/// The list as the application names it, in messages.
const NAME: &str = "My Part Numbers";

/// One part number of the user's list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartNumber {
    /// The size's designation, as the bill of materials shows it.
    pub designation: String,
    /// The supplier's name, as the user writes it.
    pub supplier: String,
    /// The part number as the user wrote it: a text, with its leading
    /// zeros and the spaces inside.
    pub part_number: String,
    /// The material as the library names it; may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// Pieces in a pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<u32>,
    /// The product's page, an https address; may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub product_page: String,
    /// The size's other designations, found when it was imported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

impl PartNumber {
    fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.designation.as_str()).chain(self.also.iter().map(String::as_str))
    }

    /// The number as an article of its size (`supplier_parts`), marked as
    /// the user's own.
    fn article(&self, known: &[(String, String)]) -> SupplierPart {
        let (supplier, supplier_name) = supplier_identity(&self.supplier, known);
        SupplierPart {
            supplier,
            supplier_name,
            part_number: self.part_number.clone(),
            material: self.material.clone(),
            own: true,
            pack: self.pack,
            product_page: self.product_page.clone(),
            ..SupplierPart::default()
        }
    }
}

/// The user's list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartNumbers {
    numbers: Vec<PartNumber>,
    /// The entries of each designation.
    by_name: HashMap<String, Vec<usize>>,
}

/// The file as it is written.
#[derive(Serialize, Deserialize)]
struct ListFile {
    format: String,
    version: u32,
    numbers: Vec<PartNumber>,
}

/// What the libraries on this computer say of the designations asked for:
/// all the designations of the size each one names (itself among them), or
/// None for a designation no size has; and the libraries' suppliers (id
/// and name).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibrarySizes {
    pub sizes: Vec<Option<Vec<String>>>,
    pub suppliers: Vec<(String, String)>,
}

/// A designation with its spaces folded, as the libraries give theirs.
pub fn folded(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The id and name of the supplier a user names: those of the supplier of
/// `known` (a library's, id and name) or of MitCad's own list
/// ([`crate::supplier_shops::SUPPLIERS`]) that has the name or id, so that
/// the user's numbers and the library's are one supplier's; else the name
/// itself, as a component's own supplier is.
pub fn supplier_identity(name: &str, known: &[(String, String)]) -> (String, String) {
    let shops = crate::supplier_shops::SUPPLIERS
        .iter()
        .map(|s| (s.id, s.name));
    known
        .iter()
        .map(|(id, name)| (id.as_str(), name.as_str()))
        .chain(shops)
        .find(|(id, known)| same(id, name) || same(known, name))
        .map_or_else(
            || (name.trim().to_owned(), name.trim().to_owned()),
            |(id, known)| {
                let shown = if known.trim().is_empty() { name } else { known };
                (id.trim().to_owned(), shown.trim().to_owned())
            },
        )
}

impl PartNumbers {
    pub fn new(numbers: Vec<PartNumber>) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, number) in numbers.iter().enumerate() {
            for name in number.names() {
                let entries = by_name.entry(folded(name)).or_default();
                if !entries.contains(&i) {
                    entries.push(i);
                }
            }
        }
        Self { numbers, by_name }
    }

    /// Reads the list of a user's library folder; empty when it has none.
    pub fn read(folder: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(folder.join(FILE)) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("{NAME} could not be read: {e}")),
        };
        let file: ListFile = serde_json::from_str(&text)
            .map_err(|e| format!("The file of {NAME} could not be read: {e}"))?;
        if file.format != FORMAT {
            return Err(format!("The file of {NAME} is not a list of part numbers"));
        }
        if file.version > 1 {
            return Err(format!("{NAME} was written by a newer MitCad"));
        }
        Ok(Self::new(file.numbers))
    }

    /// Writes the list into a user's library folder.
    pub fn write(&self, folder: &Path) -> Result<(), String> {
        let file = ListFile {
            format: FORMAT.to_owned(),
            version: 1,
            numbers: self.numbers.clone(),
        };
        let mut text = serde_json::to_string_pretty(&file).expect("a list serializes");
        text.push('\n');
        std::fs::create_dir_all(folder)
            .and_then(|()| crate::file::write_atomically(&folder.join(FILE), text.as_bytes()))
            .map_err(|e| format!("{NAME} could not be saved: {e}"))
    }

    pub fn is_empty(&self) -> bool {
        self.numbers.is_empty()
    }

    pub fn numbers(&self) -> &[PartNumber] {
        &self.numbers
    }

    /// The entries of the size that has one of these designations, in the
    /// list's order.
    fn of_size<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> BTreeSet<usize> {
        names
            .into_iter()
            .filter_map(|name| self.by_name.get(&folded(name)))
            .flatten()
            .copied()
            .collect()
    }

    /// The user's articles of the size that has one of these
    /// designations; `known`: the suppliers (id and name) to know theirs by.
    pub fn articles<'a>(
        &self,
        names: impl IntoIterator<Item = &'a str>,
        known: &[(String, String)],
    ) -> Vec<SupplierPart> {
        if self.is_empty() {
            return Vec::new();
        }
        self.of_size(names)
            .into_iter()
            .map(|i| self.numbers[i].article(known))
            .collect()
    }

    /// The user's articles of the entries whose designation `is_of_size`
    /// takes: a component cut to length has no list of its designations.
    pub fn articles_where(
        &self,
        is_of_size: impl Fn(&str) -> bool,
        known: &[(String, String)],
    ) -> Vec<SupplierPart> {
        self.numbers
            .iter()
            .filter(|n| n.names().any(&is_of_size))
            .map(|n| n.article(known))
            .collect()
    }

    /// The suppliers of the list, by name, with how many numbers each has.
    pub fn suppliers(&self, known: &[(String, String)]) -> Vec<OwnSupplier> {
        let mut out: Vec<OwnSupplier> = Vec::new();
        for number in &self.numbers {
            let (id, name) = supplier_identity(&number.supplier, known);
            match out.iter_mut().find(|s| same(&s.id, &id)) {
                Some(supplier) => supplier.count += 1,
                None => out.push(OwnSupplier { id, name, count: 1 }),
            }
        }
        out.sort_by_key(|s| s.name.to_lowercase());
        out
    }

    /// The list as CSV: the headings of [`HEADINGS`], then a record per
    /// number; an import reads the same list back.
    pub fn csv(&self) -> String {
        let mut out = String::new();
        write_record(&mut out, &HEADINGS);
        for n in &self.numbers {
            let pack = n.pack.map(|p| p.to_string()).unwrap_or_default();
            write_record(
                &mut out,
                &[
                    n.designation.as_str(),
                    n.supplier.as_str(),
                    n.part_number.as_str(),
                    n.material.as_str(),
                    pack.as_str(),
                    n.product_page.as_str(),
                ],
            );
        }
        out
    }
}

/// A supplier of the user's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnSupplier {
    pub id: String,
    pub name: String,
    /// How many numbers of the list are its.
    pub count: usize,
}

/// The user's articles before the library's: the user's number of a
/// supplier and size comes before the library's, and a library's article
/// with the very number the user has is not listed twice.
pub fn merged(own: Vec<SupplierPart>, library: Vec<SupplierPart>) -> Vec<SupplierPart> {
    if own.is_empty() {
        return library;
    }
    let rest: Vec<SupplierPart> = library
        .into_iter()
        .filter(|article| {
            !own.iter().any(|mine| {
                same(&mine.supplier, &article.supplier)
                    && mine.part_number.trim() == article.part_number.trim()
            })
        })
        .collect();
    let mut out = own;
    out.extend(rest);
    out
}

/// The list of the user's library folder, read again when its file
/// changed; empty when it has none or cannot be read (the commands of the
/// list say why).
pub fn current() -> Arc<PartNumbers> {
    type Stamp = Option<(SystemTime, u64)>;
    static READ: RwLock<Option<(PathBuf, Stamp, Arc<PartNumbers>)>> = RwLock::new(None);
    let Some(folder) = crate::print_library::user_library() else {
        return Arc::default();
    };
    let stamp: Stamp = std::fs::metadata(folder.join(FILE))
        .ok()
        .and_then(|m| Some((m.modified().ok()?, m.len())));
    if stamp.is_none() {
        return Arc::default();
    }
    if let Some((at, read, list)) = READ.read().unwrap_or_else(|e| e.into_inner()).as_ref()
        && *at == folder
        && *read == stamp
    {
        return list.clone();
    }
    let list = Arc::new(PartNumbers::read(&folder).unwrap_or_default());
    *READ.write().unwrap_or_else(|e| e.into_inner()) = Some((folder, stamp, list.clone()));
    list
}

/// The columns the list is written with.
pub const HEADINGS: [&str; 6] = [
    "Designation",
    "Supplier",
    "Part Number",
    "Material",
    "Pieces in Pack",
    "Product Page",
];

/// The headings each column of [`HEADINGS`] is read by (compared without
/// case), the first that the file has: the list's own, then those of a
/// saved bill of materials (its Component column has the designation).
const READ_AS: [(&str, &[&str]); 6] = [
    ("designation", &["designation", "component"]),
    ("supplier", &["supplier"]),
    ("part_number", &["part number", "supplier part number"]),
    ("material", &["material"]),
    ("pack", &["pieces in pack", "pack", "pack size"]),
    ("product_page", &["product page"]),
];

/// Further headings by a column's key (`designation`, `supplier`,
/// `part_number`, `material`, `pack`, `product_page`): those the
/// application shows in the user's language.
pub type Headings = BTreeMap<String, Vec<String>>;

/// A row of a list read from CSV. A column the file lacks is None.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CsvRow {
    /// The line of the file it starts on (the heading is line 1).
    pub line: usize,
    pub designation: String,
    pub supplier: String,
    pub part_number: String,
    pub material: Option<String>,
    pub pack: Option<String>,
    pub product_page: Option<String>,
    /// It has more cells than the heading.
    pub too_long: bool,
}

/// The place of each column of [`READ_AS`] in a heading.
fn columns(header: &[String], headings: &Headings) -> [Option<usize>; 6] {
    let header: Vec<String> = header.iter().map(|h| folded(h).to_lowercase()).collect();
    let mut out = [None; 6];
    for (place, (key, names)) in out.iter_mut().zip(READ_AS) {
        let further = headings.get(key).into_iter().flatten();
        *place = names
            .iter()
            .map(|name| (*name).to_owned())
            .chain(further.map(|name| folded(name).to_lowercase()))
            .filter(|name| !name.is_empty())
            .find_map(|name| header.iter().position(|h| *h == name));
    }
    out
}

/// Reads a list from CSV: the heading names the columns, in any order; the
/// separator is the comma, semicolon or tab that the heading's columns are
/// found with.
pub fn read_csv(text: &str, headings: &Headings) -> Result<Vec<CsvRow>, String> {
    if text.len() > MAX_CSV {
        return Err("The file is too large for a list of part numbers".to_owned());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err("The file is empty".to_owned());
    }
    let mut failed = None;
    let mut best: Option<[Option<usize>; 6]> = None;
    let found = |columns: &[Option<usize>; 6]| columns.iter().flatten().count();
    for separator in [',', ';', '\t'] {
        let read = match records(text, separator) {
            Ok(read) => read,
            Err(e) => {
                failed.get_or_insert(format!("The file could not be read: {e}"));
                continue;
            }
        };
        let Some((_, header)) = read.first() else {
            continue;
        };
        let at = columns(header, headings);
        if at[..3].iter().all(Option::is_some) {
            return Ok(csv_rows(&read[1..], header.len(), at));
        }
        if best.as_ref().is_none_or(|b| found(&at) > found(b)) {
            best = Some(at);
        }
    }
    match (best, failed) {
        // Some of the columns are there: the ones that are missing.
        (Some(at), failed) if failed.is_none() || found(&at) > 0 => {
            let missing: Vec<&str> = HEADINGS[..3]
                .iter()
                .zip(at)
                .filter(|(_, place)| place.is_none())
                .map(|(heading, _)| *heading)
                .collect();
            Err(format!(
                "The file's first line has to name the columns Designation (or Component), Supplier and Part Number; missing: {}",
                missing.join(", ")
            ))
        }
        (_, Some(failed)) => Err(failed),
        _ => Err("The file is empty".to_owned()),
    }
}

fn csv_rows(records: &[(usize, Vec<String>)], width: usize, at: [Option<usize>; 6]) -> Vec<CsvRow> {
    let mut out = Vec::new();
    for (line, cells) in records {
        // A row of empty cells is an empty line.
        if cells.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let cell =
            |column: usize| at[column].map(|i| cells.get(i).map_or("", |c| c.trim()).to_owned());
        out.push(CsvRow {
            line: *line,
            designation: folded(&cell(0).unwrap_or_default()),
            supplier: cell(1).unwrap_or_default(),
            part_number: cell(2).unwrap_or_default(),
            material: cell(3),
            pack: cell(4),
            product_page: cell(5),
            too_long: cells.iter().skip(width).any(|c| !c.trim().is_empty()),
        });
    }
    out
}

/// A row of the file that is not taken, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unmatched {
    pub line: usize,
    pub designation: String,
    pub supplier: String,
    pub part_number: String,
    pub reason: String,
}

/// What an import does, or would do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Import {
    pub new: usize,
    pub changed: usize,
    pub same: usize,
    pub unmatched: Vec<Unmatched>,
    /// The list after it.
    pub list: PartNumbers,
}

/// Whether a text is an https address with a host.
fn is_https(text: &str) -> bool {
    text.strip_prefix("https://").is_some_and(|rest| {
        !rest.is_empty()
            && !rest.starts_with(['/', '?', '#'])
            && !rest.contains(char::is_whitespace)
            && !rest.contains(char::is_control)
    })
}

/// A row's pieces in a pack: None for an empty cell.
fn pack_of(text: &str) -> Result<Option<u32>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(n) if n > 0 => Ok(Some(n)),
        _ => Err("The pieces in a pack are not a whole number above zero".to_owned()),
    }
}

impl PartNumbers {
    /// What importing `rows` gives, with `sizes`: each row's size as the
    /// libraries name it ([`LibrarySizes`], a row each). Nothing is saved.
    ///
    /// A supplier has one number for a size and material. A row changes the
    /// entry of its size, supplier and material; a row whose number the
    /// list has already, with another material, changes that entry's
    /// material. Where the file has no Material column, a row takes the
    /// supplier's one entry of the size.
    pub fn import(&self, rows: &[CsvRow], libraries: &LibrarySizes) -> Import {
        let mut out = Import::default();
        let mut numbers = self.numbers.clone();
        let mut by_name = self.by_name.clone();
        // The entries a row of this file gave.
        let mut given: BTreeSet<usize> = BTreeSet::new();
        let supplier_id = |name: &str| {
            supplier_identity(name, &libraries.suppliers)
                .0
                .to_lowercase()
        };
        for (i, row) in rows.iter().enumerate() {
            let size = libraries.sizes.get(i).and_then(Option::as_ref);
            let refused = |reason: String| Unmatched {
                line: row.line,
                designation: row.designation.clone(),
                supplier: row.supplier.clone(),
                part_number: row.part_number.clone(),
                reason,
            };
            let (names, pack) = match checked(row, size) {
                Ok(checked) => checked,
                Err(reason) => {
                    out.unmatched.push(refused(reason));
                    continue;
                }
            };
            let wanted = supplier_id(&row.supplier);
            let of_supplier: Vec<usize> = names
                .iter()
                .filter_map(|name| by_name.get(name))
                .flatten()
                .copied()
                .collect::<BTreeSet<usize>>()
                .into_iter()
                .filter(|&n| supplier_id(&numbers[n].supplier) == wanted)
                .collect();
            let of_material = |n: &&usize| {
                row.material
                    .as_ref()
                    .is_none_or(|m| same(m, &numbers[**n].material))
            };
            // A size, supplier and material the file has given before.
            if let Some(&n) = of_supplier
                .iter()
                .filter(|n| given.contains(*n))
                .find(of_material)
            {
                if numbers[n].part_number == row.part_number {
                    out.same += 1;
                } else {
                    out.unmatched.push(refused(
                        "An earlier row gives this supplier another part number for the size"
                            .to_owned(),
                    ));
                }
                continue;
            }
            let kept: Vec<usize> = of_supplier
                .iter()
                .copied()
                .filter(|n| !given.contains(n))
                .collect();
            let is_number = |n: &&usize| numbers[**n].part_number == row.part_number;
            let entry = match kept
                .iter()
                .find(|n| of_material(n) && is_number(n))
                .copied()
            {
                Some(n) => Some(n),
                None if row.material.is_some() => kept
                    .iter()
                    .find(of_material)
                    .or_else(|| kept.iter().find(is_number))
                    .copied(),
                None if kept.len() > 1 => {
                    out.unmatched.push(refused(
                        "The list has several part numbers of this supplier for the size; add a Material column to tell them apart"
                            .to_owned(),
                    ));
                    continue;
                }
                None => kept.first().copied(),
            };
            let old = entry.map(|n| numbers[n].clone());
            let mut number = old.clone().unwrap_or_else(|| PartNumber {
                designation: row.designation.clone(),
                supplier: row.supplier.clone(),
                ..PartNumber::default()
            });
            number.part_number.clone_from(&row.part_number);
            if let Some(material) = &row.material {
                number.material.clone_from(material);
            }
            if row.pack.is_some() {
                number.pack = pack;
            }
            if let Some(page) = &row.product_page {
                number.product_page.clone_from(page);
            }
            match &old {
                None => out.new += 1,
                Some(old) if *old == number => out.same += 1,
                Some(_) => out.changed += 1,
            }
            // The size's designations as the libraries have them now.
            let own = folded(&number.designation);
            number.also = names.iter().filter(|n| **n != own).cloned().collect();
            let n = entry.unwrap_or(numbers.len());
            for name in std::iter::once(&own).chain(&number.also) {
                let entries = by_name.entry(name.clone()).or_default();
                if !entries.contains(&n) {
                    entries.push(n);
                }
            }
            if n == numbers.len() {
                numbers.push(number);
            } else {
                numbers[n] = number;
            }
            given.insert(n);
        }
        out.list = PartNumbers::new(numbers);
        out
    }

    /// The list without a supplier's numbers, and how many they were.
    pub fn without(&self, supplier: &str, known: &[(String, String)]) -> (PartNumbers, usize) {
        let wanted = supplier_identity(supplier, known).0;
        let kept: Vec<PartNumber> = self
            .numbers
            .iter()
            .filter(|n| !same(&supplier_identity(&n.supplier, known).0, &wanted))
            .cloned()
            .collect();
        let removed = self.numbers.len() - kept.len();
        (PartNumbers::new(kept), removed)
    }
}

/// A row that can be taken: its size's designations and its pieces in a
/// pack; else the reason it cannot.
fn checked(
    row: &CsvRow,
    size: Option<&Vec<String>>,
) -> Result<(BTreeSet<String>, Option<u32>), String> {
    let reason = if row.too_long {
        "The row has more cells than the heading; a text with the separator in it needs quotes"
    } else if row.designation.is_empty() {
        "The row has no designation"
    } else if row.part_number.is_empty() {
        "The row has no part number"
    } else if row.supplier.is_empty() {
        "The row has no supplier"
    } else if row.supplier.contains('|') {
        "A supplier's name cannot have a vertical bar"
    } else if size.is_none() {
        "No library on this computer has a size with this designation"
    } else if row
        .product_page
        .as_ref()
        .is_some_and(|page| !page.is_empty() && !is_https(page))
    {
        "The product page is not an https address"
    } else {
        ""
    };
    if !reason.is_empty() {
        return Err(reason.to_owned());
    }
    let pack = pack_of(row.pack.as_deref().unwrap_or(""))?;
    let mut names: BTreeSet<String> = size.into_iter().flatten().map(|n| folded(n)).collect();
    names.insert(row.designation.clone());
    Ok((names, pack))
}

fn folder() -> Result<PathBuf, String> {
    crate::print_library::user_library()
        .ok_or_else(|| format!("There is no library folder to keep {NAME} in"))
}

/// Finds the sizes of designations in the libraries on this computer.
pub type FindSizes<'a> = dyn Fn(&[String]) -> Result<LibrarySizes, String> + 'a;

/// The list as JSON (`my_part_numbers`): `suppliers`, `count`, `numbers`
/// and, asked for, the list as `csv`.
pub fn list_json(csv: bool, find: &FindSizes<'_>) -> Result<Value, String> {
    let list = PartNumbers::read(&folder()?)?;
    let suppliers = if list.is_empty() {
        Vec::new()
    } else {
        list.suppliers(&find(&[])?.suppliers)
    };
    let mut out = json!({
        "suppliers": suppliers,
        "count": list.numbers.len(),
        "numbers": list.numbers,
    });
    if csv {
        out["csv"] = json!(list.csv());
    }
    Ok(out)
}

/// Imports a CSV text into the list (`import_my_part_numbers`); with
/// `check` only says what it would do.
pub fn import_json(
    text: &str,
    check: bool,
    headings: &Headings,
    find: &FindSizes<'_>,
) -> Result<Value, String> {
    let folder = folder()?;
    let list = PartNumbers::read(&folder)?;
    let rows = read_csv(text, headings)?;
    let designations: Vec<String> = rows.iter().map(|r| r.designation.clone()).collect();
    let import = list.import(&rows, &find(&designations)?);
    // Also when only the sizes' other designations changed.
    let save = !check && import.list != list;
    if save {
        import.list.write(&folder)?;
    }
    Ok(json!({
        "rows": rows.len(),
        "new": import.new,
        "changed": import.changed,
        "same": import.same,
        "unmatched": import.unmatched,
        "saved": save,
    }))
}

/// Removes a supplier's numbers from the list (`remove_my_part_numbers`).
pub fn remove_json(supplier: &str, find: &FindSizes<'_>) -> Result<Value, String> {
    let folder = folder()?;
    let list = PartNumbers::read(&folder)?;
    let (kept, removed) = list.without(supplier, &find(&[])?.suppliers);
    if removed == 0 {
        return Err(format!("{NAME} has no part numbers of this supplier"));
    }
    kept.write(&folder)?;
    Ok(json!({"supplier": supplier.trim(), "removed": removed}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const M6X20: &str = "ISO 4762 M6x20, 8.8 zinc plated";
    const M6X25: &str = "ISO 4762 M6x25, 8.8 zinc plated";

    /// The libraries' answer: M6x20 (named by two standards) and M6x25.
    fn libraries(rows: &[CsvRow]) -> LibrarySizes {
        let sizes = [
            vec![
                M6X20.to_owned(),
                "DIN 912 M6x20, 8.8 zinc plated".to_owned(),
            ],
            vec![M6X25.to_owned()],
        ];
        LibrarySizes {
            sizes: rows
                .iter()
                .map(|r| sizes.iter().find(|s| s.contains(&r.designation)).cloned())
                .collect(),
            suppliers: vec![("bolts-r-us".to_owned(), "Bolts R Us".to_owned())],
        }
    }

    fn import(list: &PartNumbers, text: &str) -> Import {
        let rows = read_csv(text, &Headings::new()).unwrap();
        list.import(&rows, &libraries(&rows))
    }

    fn counts(import: &Import) -> [usize; 4] {
        [
            import.new,
            import.changed,
            import.same,
            import.unmatched.len(),
        ]
    }

    #[test]
    fn the_heading_names_the_columns_whatever_the_order_and_separator() {
        let wanted = CsvRow {
            line: 2,
            designation: M6X20.to_owned(),
            supplier: "Screw Shop".to_owned(),
            part_number: "0012 34".to_owned(),
            pack: Some("100".to_owned()),
            ..CsvRow::default()
        };
        for text in [
            format!(
                "Designation,Supplier,Part Number,Pieces in Pack\n\"{M6X20}\",Screw Shop,0012 34,100\n"
            ),
            // Commas inside, no quotes needed with another separator.
            format!(
                "\u{feff}part number;pieces in pack;supplier;component\r\n0012 34;100;Screw Shop;{M6X20}\r\n"
            ),
            format!(
                "Quantity\tComponent\tSupplier\tPart Number\tPack\n4\t  {M6X20}\tScrew Shop\t 0012 34 \t100\n\t\t\t\t\n"
            ),
        ] {
            assert_eq!(
                read_csv(&text, &Headings::new()).unwrap(),
                std::slice::from_ref(&wanted),
                "{text}"
            );
        }
        // The application's headings in the user's language.
        let headings = Headings::from([
            ("designation".to_owned(), vec!["Bauteil".to_owned()]),
            ("supplier".to_owned(), vec!["Lieferant".to_owned()]),
            ("part_number".to_owned(), vec!["Teilenummer".to_owned()]),
        ]);
        let german = format!("Bauteil;Lieferant;Teilenummer\n{M6X20};Screw Shop;0012 34\n");
        assert_eq!(read_csv(&german, &headings).unwrap().len(), 1);
        let error = read_csv(&german, &Headings::new()).unwrap_err();
        assert!(
            error.ends_with("missing: Designation, Supplier, Part Number"),
            "{error}"
        );
        let error = read_csv("Component,Supplier\nx,y\n", &Headings::new()).unwrap_err();
        assert!(error.ends_with("missing: Part Number"), "{error}");
        assert!(read_csv(" \n", &Headings::new()).is_err());
    }

    #[test]
    fn an_import_counts_its_rows_and_the_same_file_changes_nothing() {
        let text = format!(
            "Designation,Supplier,Part Number\n\
             \"{M6X20}\",Screw Shop,0012 34\n\
             \"{M6X25}\",Screw Shop,0012 35\n\
             \"ISO 4762 M6x21, 8.8 zinc plated\",Screw Shop,0012 36\n\
             \"iso 4762 m6x20, 8.8 zinc plated\",Screw Shop,0012 37\n\
             \"{M6X25}\",Screw Shop,\n"
        );
        let first = import(&PartNumbers::default(), &text);
        assert_eq!(counts(&first), [2, 0, 0, 3]);
        // Nothing is guessed from a near match: another length, another case.
        let reasons: Vec<(usize, &str)> = first
            .unmatched
            .iter()
            .map(|u| (u.line, u.reason.as_str()))
            .collect();
        assert_eq!(
            reasons,
            [
                (
                    4,
                    "No library on this computer has a size with this designation"
                ),
                (
                    5,
                    "No library on this computer has a size with this designation"
                ),
                (6, "The row has no part number"),
            ]
        );
        // The number is a text: its zeros and the space inside are kept.
        assert_eq!(first.list.numbers()[0].part_number, "0012 34");
        assert_eq!(
            first.list.numbers()[0].also,
            ["DIN 912 M6x20, 8.8 zinc plated"]
        );
        let again = import(&first.list, &text);
        assert_eq!(counts(&again), [0, 0, 2, 3]);
        assert_eq!(again.list, first.list);
        // The list's own CSV gives the same list back.
        let own = import(&first.list, &first.list.csv());
        assert_eq!(counts(&own), [0, 0, 2, 0]);
        assert_eq!(own.list, first.list);
        // Another number of the size, by its other standard: a change of it.
        let changed = import(
            &first.list,
            "Designation;Supplier;Part Number\nDIN 912 M6x20, 8.8 zinc plated;screw shop;99\n",
        );
        assert_eq!(counts(&changed), [0, 1, 0, 0]);
        assert_eq!(changed.list.numbers().len(), 2);
        assert_eq!(changed.list.numbers()[0].part_number, "99");
        assert_eq!(changed.list.numbers()[0].designation, M6X20);
    }

    #[test]
    fn a_supplier_has_a_number_for_each_material_of_a_size() {
        let two = format!(
            "Designation;Supplier;Part Number;Material\n{M6X20};Shop;1;A2\n{M6X20};Shop;2;A4\n{M6X20};Shop;3;A4\n{M6X20};Shop;2;A4\n"
        );
        let first = import(&PartNumbers::default(), &two);
        // The third gives A4 a second number; the fourth repeats the second.
        assert_eq!(counts(&first), [2, 0, 1, 1]);
        assert_eq!(counts(&import(&first.list, &two)), [0, 0, 3, 1]);
        // A material changed for the same number, and a number for the same
        // material.
        let changed = import(
            &first.list,
            &format!(
                "Designation;Supplier;Part Number;Material\n{M6X20};Shop;1;A2-70\n{M6X20};Shop;22;A4\n"
            ),
        );
        assert_eq!(counts(&changed), [0, 2, 0, 0]);
        assert_eq!(changed.list.numbers().len(), 2);
        // Without a Material column which of the two is meant is not known,
        // unless the number says it; the material stays.
        let bare = import(
            &first.list,
            &format!("Designation;Supplier;Part Number\n{M6X20};Shop;5\n"),
        );
        assert_eq!(counts(&bare), [0, 0, 0, 1]);
        let known = import(
            &first.list,
            &format!("Designation;Supplier;Part Number\n{M6X20};Shop;2\n"),
        );
        assert_eq!(counts(&known), [0, 0, 1, 0]);
        assert_eq!(known.list, first.list);
    }

    #[test]
    fn what_a_row_gives_is_checked() {
        let read = import(
            &PartNumbers::default(),
            &format!(
                "Designation;Supplier;Part Number;Pieces in Pack;Product Page\n\
                 {M6X20};Shop;1;100;https://shop.example/1\n\
                 {M6X25};Shop;2;many;\n\
                 {M6X25};Shop;2;0;\n\
                 {M6X25};Shop;2;;http://shop.example/2\n\
                 {M6X25};;2;;\n\
                 ;Shop;2;;\n\
                 {M6X25};A|B;2;;\n\
                 {M6X25};Shop;2;;;more\n"
            ),
        );
        assert_eq!(counts(&read), [1, 0, 0, 7]);
        assert_eq!(read.list.numbers()[0].pack, Some(100));
        let lines: Vec<usize> = read.unmatched.iter().map(|u| u.line).collect();
        assert_eq!(lines, [3, 4, 5, 6, 7, 8, 9]);
        // An empty cell clears the field, a missing column keeps it.
        let list = read.list;
        let kept = import(
            &list,
            &format!("Designation;Supplier;Part Number\n{M6X20};Shop;1\n"),
        );
        assert_eq!(counts(&kept), [0, 0, 1, 0]);
        let cleared = import(
            &list,
            &format!("Designation;Supplier;Part Number;Pieces in Pack\n{M6X20};Shop;1;\n"),
        );
        assert_eq!(counts(&cleared), [0, 1, 0, 0]);
        assert_eq!(cleared.list.numbers()[0].pack, None);
        assert_eq!(
            cleared.list.numbers()[0].product_page,
            "https://shop.example/1"
        );
    }

    #[test]
    fn the_users_articles_come_before_the_librarys() {
        let known = [("bolts-r-us".to_owned(), "Bolts R Us".to_owned())];
        let list = import(
            &PartNumbers::default(),
            &format!(
                "Designation;Supplier;Part Number;Product Page\n\
                 {M6X20};bolts r us;77;https://shop.example/77\n\
                 {M6X20};würth;0084 6 20;\n\
                 {M6X25};Shop;5;\n"
            ),
        )
        .list;
        let article = |supplier: &str, number: &str| SupplierPart {
            supplier: supplier.to_owned(),
            part_number: number.to_owned(),
            ..SupplierPart::default()
        };
        let own = list.articles(["DIN 912 M6x20, 8.8 zinc plated"], &known);
        let all = merged(
            own,
            vec![article("wurth", "0084 6 20"), article("bolts-r-us", "BRU")],
        );
        // The names and ids of the suppliers MitCad and the library know;
        // the number both have is listed once.
        let texts: Vec<String> = all.iter().map(SupplierPart::text).collect();
        assert_eq!(
            texts,
            [
                "Bolts R Us 77 (my number)",
                "Würth 0084 6 20 (my number)",
                "bolts-r-us BRU"
            ]
        );
        assert_eq!(all[0].supplier, "bolts-r-us");
        assert_eq!(all[0].product_page, "https://shop.example/77");
        assert!(list.articles([M6X25, M6X20], &known).len() == 3);
        assert!(list.articles(["ISO 4762 M6x21"], &known).is_empty());

        let suppliers = list.suppliers(&known);
        let named: Vec<(&str, usize)> = suppliers
            .iter()
            .map(|s| (s.name.as_str(), s.count))
            .collect();
        assert_eq!(named, [("Bolts R Us", 1), ("Shop", 1), ("Würth", 1)]);
        let (kept, removed) = list.without("Würth", &known);
        assert_eq!((kept.numbers().len(), removed), (2, 1));
        assert_eq!(list.without("Nobody", &known).1, 0);
    }
}
