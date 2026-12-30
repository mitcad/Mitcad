// SPDX-License-Identifier: MIT
//! The manifests of libraries (mitcad#64, mitcad#63): what a library
//! repository's `mitcad-library.json` says, and what is wrong with it. The
//! format is documented in `docs/libraries.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub use mitcad_model::library::{
    DesignPart, LibraryRow, NON_STANDARD, PART_LIBRARY_LICENSE, PART_LIBRARY_LICENSE_NAME,
    PART_LIBRARY_LICENSE_URL, SupplierPart, is_part_library_license,
};

/// The manifest at a library repository's root.
pub const LIBRARY_MANIFEST: &str = "mitcad-library.json";
/// The largest manifest read.
pub const MAX_MANIFEST: usize = 4 << 20;
/// The largest preview image.
pub const MAX_PREVIEW: usize = 512 << 10;
/// The largest component design read from a library.
pub const MAX_COMPONENT: usize = 64 << 20;

/// Licences MitCad accepts for shared libraries, with what a user of such
/// a part should know (not legal advice).
pub const ACCEPTED_LICENSES: [(&str, &str); 10] = [
    ("CC0-1.0", "No conditions."),
    (
        "CC-BY-4.0",
        "Credit the authors when you share designs that contain it.",
    ),
    (
        "CC-BY-SA-4.0",
        "Credit the authors; designs you share that contain it may need the same license.",
    ),
    (
        "MIT",
        "Keep the copyright and license notice when you share it.",
    ),
    (
        "Apache-2.0",
        "Keep the copyright, license and notice files when you share it.",
    ),
    (
        "BSD-2-Clause",
        "Keep the copyright and license notice when you share it.",
    ),
    (
        "BSD-3-Clause",
        "Keep the copyright and license notice when you share it.",
    ),
    (
        "CERN-OHL-P-2.0",
        "A permissive hardware license: keep the notices.",
    ),
    (
        "CERN-OHL-W-2.0",
        "A weakly reciprocal hardware license: changes to it are shared under the same license.",
    ),
    (
        "CERN-OHL-S-2.0",
        "A strongly reciprocal hardware license: designs you share that contain it may need the \
         same license.",
    ),
];

/// What a user of a part of MitCad's own closed or free libraries should
/// know (mitcad#6093, mitcad#6936).
/// The licence is known, shown and searched as the accepted ones are, but
/// offered for no library or project: only MitCad's own subscriber
/// libraries carry it.
pub const PART_LIBRARY_NOTE: &str = "Use the components in your designs with no conditions; do not pass on the library, or its \
     components on their own.";

/// The licences a component of a subscriber library may have of its own
/// beside the library's: those that ask nothing of the work they are part
/// of (MitCad Cloud takes the same).
const PART_LIBRARY_COMPONENT_LICENSES: [&str; 5] = [
    "CC0-1.0",
    "CC-BY-4.0",
    "MIT",
    "Apache-2.0",
    "CERN-OHL-P-2.0",
];

/// What a user should know about a licence, when it is an accepted one or
/// the subscriber libraries'.
pub fn license_note(license: &str) -> Option<&'static str> {
    if is_part_library_license(license) {
        return Some(PART_LIBRARY_NOTE);
    }
    ACCEPTED_LICENSES
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(license.trim()))
        .map(|(_, note)| *note)
}

/// A category of a library's components. Categories make a tree of groups
/// (mitcad#527): `parent` names another category of the library by its
/// id, and `name` may be a path of names (`Wood/Dimensioned timber`); a
/// category with neither is a group at the top. Libraries share a group
/// by its names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub parent: String,
}

/// A component's `category`: one category's id or a list of them
/// (mitcad#527), the first its home (its folder, the group a one-group
/// view shows it in).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryIds(pub Vec<String>);

impl CategoryIds {
    pub fn one(id: impl Into<String>) -> Self {
        let id = id.into();
        if id.is_empty() {
            Self::default()
        } else {
            Self(vec![id])
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|id| id.trim().is_empty())
    }
}

impl Serialize for CategoryIds {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [] => serializer.serialize_str(""),
            [one] => serializer.serialize_str(one),
            many => many.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for CategoryIds {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            One(String),
            Many(Vec<String>),
        }
        Ok(match Written::deserialize(deserializer)? {
            Written::One(id) => Self::one(id),
            Written::Many(ids) => Self(ids),
        })
    }
}

/// The group a category stands for (mitcad#527): its names from the top
/// group down and, for each name, the place in the manifest's list of the
/// category that names it (the groups' order; one the list does not have
/// comes after all).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GroupPath {
    pub category: String,
    #[serde(rename = "path")]
    pub names: Vec<String>,
    pub order: Vec<usize>,
}

/// A component of a library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestComponent {
    pub id: String,
    /// The design in the repository (`bolts/iso4762.mitcad`).
    pub path: String,
    /// Its category, or a list of them, the first its home (mitcad#527).
    #[serde(default, skip_serializing_if = "CategoryIds::is_empty")]
    pub category: CategoryIds,
    /// More categories it is listed in, after those of `category`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub standard: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Search words and tags (`socket head`, `DIN 912`).
    #[serde(default, alias = "tags", skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// A PNG image of the default configuration.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preview: String,
    /// PNG images of single configuration rows by the row's name
    /// (mitcad#484: a timber size seen from its end); a row without one
    /// shows `preview`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub row_previews: BTreeMap<String, String>,
    /// The component's own licence; the library's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// How a bill of materials names a part (`ISO 4762 {config}`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designation: String,
    /// Who sells the part (mitcad#375); shown where it is chosen and
    /// listed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier: String,
    /// The supplier's article number; a configuration row's own
    /// `part_number` comes first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part_number: String,
    /// The supplier's product page (https).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier_url: String,
    /// What the BUILD tab needs to place the part (`docs/libraries.md`,
    /// "BUILD parts"), kept as written so that newer fields survive; read
    /// with [`super::build::BuildPart`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<serde_json::Value>,
    /// The mount frames of a part that is no BUILD part (mitcad#525,
    /// `docs/libraries.md`, *Mount frames*), kept as written; read with
    /// [`super::mounts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounts: Option<serde_json::Value>,
    /// Its configuration rows' standards and suppliers' articles by the
    /// row's name (mitcad#949, `docs/libraries.md`, *Standards and
    /// suppliers of rows*).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rows: BTreeMap<String, LibraryRow>,
    /// Not for print services (mitcad#2214): `true` or `false`, over the
    /// library's `non_printable`; left out: the library's.
    #[serde(
        default,
        deserialize_with = "print_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub non_printable: Option<bool>,
    /// Not sectioned in drawings (mitcad#3135, ISO 128-44: balls, rollers,
    /// pins, keys, fasteners): `true` or `false`, over the library's
    /// `not_sectioned`; left out: the library's.
    #[serde(
        default,
        deserialize_with = "section_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub not_sectioned: Option<bool>,
    /// The parts of a design of several parts (mitcad#2909,
    /// `docs/libraries.md`, *Parts*): named groups of its bodies, each
    /// inserted as a component of its own with the same options; checked
    /// in [`super::parts`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<DesignPart>,
    /// What the Piping tool needs of the component (mitcad#7161,
    /// `docs/libraries.md`, *Piping components*), kept as written; read
    /// with [`super::piping`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piping: Option<serde_json::Value>,
    /// Metric, inch or both (mitcad#7713), for the pickers' Units filter;
    /// left out: read from its standards and keywords
    /// ([`Manifest::unit_system_of`]).
    #[serde(
        default,
        deserialize_with = "super::units::unit_system_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub unit_system: Option<super::units::UnitSystem>,
    /// Which part of the world its standards are of (mitcad#7833), for the
    /// pickers' Standards filter; left out: read from the standards it and
    /// its rows name ([`ManifestComponent::regions`]).
    #[serde(
        default,
        deserialize_with = "super::regions::standards_regions_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub standards_regions: Option<Vec<super::regions::Region>>,
}

/// A manifest's `non_printable` (mitcad#2214): `true` or `false`; any
/// other value refuses the manifest with the reason.
fn print_flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::Bool(flag) => Ok(Some(flag)),
        other => Err(D::Error::custom(format!(
            "non_printable is true or false, not {other}"
        ))),
    }
}

/// A manifest's `not_sectioned` (mitcad#3135): `true` or `false`; any
/// other value refuses the manifest with the reason.
fn section_flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::Bool(flag) => Ok(Some(flag)),
        other => Err(D::Error::custom(format!(
            "not_sectioned is true or false, not {other}"
        ))),
    }
}

impl ManifestComponent {
    /// The ids of its categories, its home first, each once.
    pub fn category_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = Vec::new();
        for id in self.category.0.iter().chain(&self.categories) {
            let id = id.trim();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// Its home category's id (the first), empty for none.
    pub fn home_category(&self) -> &str {
        self.category_ids().first().copied().unwrap_or("")
    }

    /// Whether `id` is one of its categories.
    pub fn in_category(&self, id: &str) -> bool {
        self.category_ids().contains(&id.trim())
    }

    /// The standards its rows name (mitcad#949), each once: those its
    /// `standard` names in that order, then in the order the rows (`order`,
    /// the table's) first name them, `non-standard` last.
    pub fn row_standards(&self, order: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut odd = false;
        // The rows in the table's order, then any the order does not name.
        let ordered = order.iter().filter_map(|name| self.rows.get(name));
        for row in ordered.chain(self.rows.values()) {
            for standard in row.standards.iter().map(|s| s.trim()) {
                if standard.is_empty() {
                    continue;
                }
                if is_non_standard_tag(standard) {
                    odd = true;
                } else if !out.iter().any(|s| s.eq_ignore_ascii_case(standard)) {
                    out.push(standard.to_owned());
                }
            }
        }
        // The component's own order first (`ISO 4762 / DIN 912`: ISO
        // before DIN), then as the rows name them.
        let own = self.standard.to_ascii_lowercase();
        out.sort_by_key(|s| own.find(&s.to_ascii_lowercase()).unwrap_or(usize::MAX));
        if odd {
            out.push(NON_STANDARD.to_owned());
        }
        out
    }

    /// The ids of the suppliers with articles on its rows (mitcad#949),
    /// each once, in the order of the library's `suppliers`.
    pub fn row_suppliers<'a>(&self, suppliers: &'a [Supplier]) -> Vec<&'a Supplier> {
        suppliers
            .iter()
            .filter(|s| {
                self.rows
                    .values()
                    .any(|r| r.supplier_parts.iter().any(|p| p.supplier == s.id))
            })
            .collect()
    }
}

/// A supplier a library's rows refer to (mitcad#949, the manifest's
/// `suppliers`): a stable id, its name for people and its own site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Supplier {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

/// Whether a text is a date `YYYY-MM-DD` (a supplier's article's
/// `checked`).
pub fn valid_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    let number = |s: &str, digits: usize| -> Option<u32> {
        if s.len() == digits && s.bytes().all(|b| b.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    matches!(
        (number(year, 4), number(month, 2), number(day, 2)),
        (Some(_), Some(1..=12), Some(1..=31))
    )
}

/// The names of a category's own path (`Wood/Dimensioned timber`): its
/// parts between the slashes, trimmed, the empty ones left out.
pub(super) fn path_names(text: &str) -> Vec<String> {
    text.split('/')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `mitcad-library.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The library's own version (`1.2.0`), matching its tag `v1.2.0`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub library_version: String,
    /// An SPDX licence expression for every component without its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub homepage: String,
    /// Where the data came from (standards' tables, other sources) and
    /// their licences.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// The oldest MitCad that can use the library (`0.97.0`,
    /// [`super::needs`]). A value that is no version stops nothing.
    #[serde(
        default,
        deserialize_with = "version_text",
        skip_serializing_if = "String::is_empty"
    )]
    pub min_mitcad: String,
    #[serde(default = "millimetres")]
    pub units: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub components: Vec<ManifestComponent>,
    /// The library's materials, printers and process profiles of print
    /// settings (mitcad#640): one item file each, in `materials/`,
    /// `print/printers/` and `print/processes/` (`docs/libraries.md`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<ManifestItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub printers: Vec<ManifestItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<ManifestItem>,
    /// The suppliers the rows' articles name (mitcad#949).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppliers: Vec<Supplier>,
    /// The ids this library had before (mitcad#949: `mitcad-fasteners`,
    /// which became `mitcad-parts`): a fetched library of such an id is
    /// not listed beside this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    /// Not for print services (mitcad#2214): every component's bodies must
    /// not be sent to a cloud print service, unless a component says
    /// `false`. Set by hand by the library's authors; never inferred.
    #[serde(
        default,
        deserialize_with = "print_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub non_printable: Option<bool>,
    /// Not sectioned in drawings (mitcad#3135, ISO 128-44): every
    /// component's bodies are drawn whole in a section view, unless a
    /// component says `false`.
    #[serde(
        default,
        deserialize_with = "section_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub not_sectioned: Option<bool>,
    /// Ways of joining two profiles (mitcad#7472, [`super::connections`]),
    /// kept as they are written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<serde_json::Value>,
}

/// A material or print profile a manifest lists (mitcad#640): its id and
/// its item file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestItem {
    pub id: String,
    pub path: String,
}

/// A version given as a text; any other value as the text it is written
/// with, which is no version and is told (mitcad#7272).
pub(super) fn version_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text,
        serde_json::Value::Number(number) => format!("{number} (a number)"),
        other => other.to_string(),
    })
}

fn millimetres() -> String {
    "mm".to_owned()
}

pub const LIBRARY_FORMAT: &str = "mitcad-library";

/// What is wrong with a manifest: errors make it unusable, warnings are
/// told.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Problems {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// The drop of each path of the designs' flow data at 1 m/s
    /// (mitcad#7193), for a person to see a wrong unit by: no problem.
    #[serde(skip)]
    pub drops: Vec<String>,
}

impl Problems {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub(crate) fn error(&mut self, text: impl Into<String>) {
        self.errors.push(text.into());
    }

    pub(crate) fn warn(&mut self, text: impl Into<String>) {
        self.warnings.push(text.into());
    }
}

/// Whether `id` is a library or component id: 2 to 64 of `a-z`, `0-9`
/// and `-`, starting with a letter or digit.
pub fn valid_id(id: &str) -> bool {
    (2..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

/// Whether `path` is a path inside a repository a library may name:
/// relative, with `/`, without `.`, `..`, `.git` or empty parts.
pub fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.eq_ignore_ascii_case(".git")
        })
}

/// Reads JSON of at most [`MAX_MANIFEST`] bytes.
pub fn read_json<T: for<'de> Deserialize<'de>>(data: &[u8], what: &str) -> Result<T, String> {
    if data.len() > MAX_MANIFEST {
        return Err(format!(
            "{what} is {} bytes, more than the {} a manifest may have",
            data.len(),
            MAX_MANIFEST
        ));
    }
    let text = std::str::from_utf8(data).map_err(|_| format!("{what} is not UTF-8 text"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|e| format!("{what}: {e}"))
}

impl Manifest {
    /// The component of `id`.
    pub fn component(&self, id: &str) -> Option<&ManifestComponent> {
        self.components.iter().find(|c| c.id == id)
    }

    /// A component's licence: its own, else the library's.
    pub fn license_of(&self, component: &ManifestComponent) -> Option<String> {
        component
            .license
            .clone()
            .or_else(|| self.license.clone())
            .filter(|l| !l.trim().is_empty())
    }

    /// Whether a component is not for print services (mitcad#2214): its
    /// own `non_printable`, else the library's; printable by default.
    pub fn non_printable_of(&self, component: &ManifestComponent) -> bool {
        component
            .non_printable
            .or(self.non_printable)
            .unwrap_or(false)
    }

    /// Whether a component is not sectioned in drawings (mitcad#3135): its
    /// own `not_sectioned`, else the library's; sectioned by default.
    pub fn not_sectioned_of(&self, component: &ManifestComponent) -> bool {
        component
            .not_sectioned
            .or(self.not_sectioned)
            .unwrap_or(false)
    }

    /// The group of the category `id` (mitcad#527): its parents' names,
    /// then its own (its `name`, a path of names, else its id). A category
    /// the list does not have is a group of its id at the top; an unknown
    /// parent, or one that would close a cycle, ends the path there.
    pub fn group_path(&self, id: &str) -> GroupPath {
        let mut path = GroupPath {
            category: id.to_owned(),
            ..GroupPath::default()
        };
        let mut seen = Vec::new();
        self.add_group_names(id, &mut seen, &mut path);
        path
    }

    fn add_group_names<'a>(&'a self, id: &'a str, seen: &mut Vec<&'a str>, path: &mut GroupPath) {
        let Some((at, category)) = self.categories.iter().enumerate().find(|(_, c)| c.id == id)
        else {
            path.names.push(id.to_owned());
            path.order.push(self.categories.len());
            return;
        };
        seen.push(id);
        let parent = category.parent.trim();
        if !parent.is_empty()
            && !seen.contains(&parent)
            && self.categories.iter().any(|c| c.id == parent)
        {
            self.add_group_names(parent, seen, path);
        }
        let mut own = path_names(&category.name);
        if own.is_empty() {
            own.push(id.to_owned());
        }
        for name in own {
            path.names.push(name);
            path.order.push(at);
        }
    }

    /// The groups of a component: one per category, its home first.
    pub fn component_groups(&self, component: &ManifestComponent) -> Vec<GroupPath> {
        component
            .category_ids()
            .into_iter()
            .map(|id| self.group_path(id))
            .collect()
    }

    /// The categories' tree's problems (mitcad#527): a parent that is no
    /// category of the library, and categories that are each other's
    /// parents. Warnings: such a group is shown at the top, or where the
    /// cycle is cut.
    fn group_problems(&self, out: &mut Problems) {
        let by_id: BTreeMap<&str, &Category> =
            self.categories.iter().map(|c| (c.id.as_str(), c)).collect();
        let mut cycles: BTreeSet<Vec<&str>> = BTreeSet::new();
        for category in &self.categories {
            let parent = category.parent.trim();
            if parent.is_empty() {
                continue;
            }
            if !by_id.contains_key(parent) {
                out.warn(format!(
                    "the category {}: its parent {parent} is not one of the library's \
                     categories; the group is shown at the top",
                    category.id
                ));
                continue;
            }
            // Up its parents: back to itself is a cycle.
            let mut chain = vec![category.id.as_str()];
            let mut at = category;
            while let Some(&up) = by_id.get(at.parent.trim()) {
                if up.id == category.id {
                    let mut members = chain.clone();
                    members.sort_unstable();
                    if cycles.insert(members) {
                        out.warn(format!(
                            "the categories {} -> {} are each other's parents (a cycle); the \
                             groups are cut where the cycle closes",
                            chain.join(" -> "),
                            category.id
                        ));
                    }
                    break;
                }
                if chain.contains(&up.id.as_str()) {
                    // A cycle further up, not through this category.
                    break;
                }
                chain.push(up.id.as_str());
                at = up;
            }
        }
    }

    /// What is wrong with the manifest itself (files are checked where
    /// they are read).
    pub fn problems(&self) -> Problems {
        let mut out = Problems::default();
        if self.format != LIBRARY_FORMAT {
            out.error(format!(
                "the format is {}, not {LIBRARY_FORMAT}",
                self.format
            ));
        }
        if self.version != 1 {
            out.error(format!(
                "version {} of the library format is not one this MitCad reads (1)",
                self.version
            ));
        }
        if !valid_id(&self.id) {
            out.error(format!(
                "{} is no library id (2 to 64 of a-z, 0-9 and -)",
                self.id
            ));
        }
        if self.name.trim().is_empty() {
            out.error("the library has no name");
        }
        match self.license.as_deref().map(str::trim) {
            None | Some("") => {
                if self.components.iter().any(|c| c.license.is_none()) {
                    out.warn(
                        "the library names no license; components without one are not shown \
                         unless asked for",
                    );
                }
            }
            Some(license) if license_note(license).is_none() => out.warn(format!(
                "the license {license} is not one MitCad accepts for shared libraries"
            )),
            Some(_) => {}
        }
        if !self.min_mitcad.trim().is_empty() && !super::needs::is_mitcad_version(&self.min_mitcad)
        {
            out.warn(format!(
                "min_mitcad is {}, which is not a version of MitCad (such as 0.97.0)",
                self.min_mitcad.trim()
            ));
        }
        if self.units != "mm" {
            out.warn(format!(
                "the library's units are {}; MitCad's libraries are in mm",
                self.units
            ));
        }
        let categories: BTreeSet<&str> = self.categories.iter().map(|c| c.id.as_str()).collect();
        self.group_problems(&mut out);
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for (i, c) in self.components.iter().enumerate() {
            let label = if c.id.is_empty() {
                format!("components[{i}]")
            } else {
                c.id.clone()
            };
            if !valid_id(&c.id) {
                out.error(format!("{label}: {} is no component id", c.id));
            } else if !ids.insert(c.id.as_str()) {
                out.error(format!("{label}: the id is used twice"));
            }
            if !valid_path(&c.path) || !crate::is_design_file(&c.path) {
                out.error(format!(
                    "{label}: {} is no path of a design in the library (relative, with /, \
                     ending in .mitcad)",
                    c.path
                ));
            } else if !paths.insert(c.path.as_str()) {
                out.warn(format!(
                    "{label}: another component has the design {}",
                    c.path
                ));
            }
            if c.name.trim().is_empty() {
                out.error(format!("{label}: no name"));
            }
            for category in c.category_ids() {
                if !categories.contains(category) {
                    out.warn(format!(
                        "{label}: the category {category} is not in the library's categories"
                    ));
                }
            }
            if !c.preview.is_empty() && (!valid_path(&c.preview) || !c.preview.ends_with(".png")) {
                out.error(format!(
                    "{label}: {} is no path of a PNG image in the library",
                    c.preview
                ));
            }
            for (row, path) in &c.row_previews {
                if !valid_path(path) || !path.ends_with(".png") {
                    out.error(format!(
                        "{label}: the preview of row {row}, {path}, is no path of a PNG image in \
                         the library"
                    ));
                }
            }
            if let Some(license) = c.license.as_deref()
                && license_note(license).is_none()
            {
                out.warn(format!(
                    "{label}: the license {license} is not one MitCad accepts for shared \
                     libraries"
                ));
            }
            // A subscriber library's components and an open library's do
            // not mix their licences (mitcad#6093).
            if let Some(license) = c.license.as_deref().map(str::trim)
                && license_note(license).is_some()
            {
                let subscriber = self.license.as_deref().is_some_and(is_part_library_license);
                if subscriber
                    && !is_part_library_license(license)
                    && !PART_LIBRARY_COMPONENT_LICENSES
                        .iter()
                        .any(|id| id.eq_ignore_ascii_case(license))
                {
                    out.warn(format!(
                        "{label}: a subscriber library takes no component under the license \
                         {license}"
                    ));
                } else if !subscriber && is_part_library_license(license) {
                    out.warn(format!(
                        "{label}: only a library under the MitCad Part Library Licence has \
                         components under it"
                    ));
                }
            }
            if !c.supplier_url.is_empty() && !c.supplier_url.starts_with("https://") {
                out.error(format!(
                    "{label}: the supplier_url {} is no https:// address",
                    c.supplier_url
                ));
            }
            if !c.part_number.trim().is_empty() && c.supplier.trim().is_empty() {
                out.warn(format!(
                    "{label}: a part number without a supplier says nothing about where to buy it"
                ));
            }
            super::build::check_component(self, c, &label, &mut out);
            // Mount frames of any part (mitcad#525).
            super::mounts::check_component(c, &label, &mut out);
            // The rows' standards and articles (mitcad#949).
            self.row_problems(c, &label, &mut out);
            // The parts of a design of several parts (mitcad#2909).
            super::parts::check_component(c, &label, &mut out);
            // Piping components (mitcad#7161).
            super::piping::check_component(c, &label, &mut out);
        }
        // Ways of joining profiles (mitcad#7472).
        super::connections::check(self, &mut out);
        self.supplier_problems(&mut out);
        // Materials and print profiles (mitcad#640): files in their
        // folders, each id once per list.
        for (field, folder, items) in [
            ("materials", "materials/", &self.materials),
            ("printers", "print/printers/", &self.printers),
            ("processes", "print/processes/", &self.processes),
        ] {
            let mut ids = BTreeSet::new();
            for (i, item) in items.iter().enumerate() {
                if !valid_path(&item.path)
                    || !item.path.starts_with(folder)
                    || !item.path.ends_with(".json")
                {
                    out.error(format!(
                        "{field}[{i}]: {} is no path of a .json file in {folder}",
                        item.path
                    ));
                }
                if item.id.trim().is_empty() {
                    out.error(format!("{field}[{i}]: no id"));
                } else if !ids.insert(item.id.as_str()) {
                    out.error(format!("{field}[{i}]: the id {} is used twice", item.id));
                }
            }
        }
        out
    }

    /// The suppliers' problems (mitcad#949): each needs an id (as a
    /// component's) used once and a name; its site is an https address.
    fn supplier_problems(&self, out: &mut Problems) {
        let mut ids = BTreeSet::new();
        for (i, supplier) in self.suppliers.iter().enumerate() {
            if !valid_id(&supplier.id) {
                out.error(format!(
                    "suppliers[{i}]: {} is no supplier id (2 to 64 of a-z, 0-9 and -)",
                    supplier.id
                ));
            } else if !ids.insert(supplier.id.as_str()) {
                out.error(format!(
                    "suppliers[{i}]: the id {} is used twice",
                    supplier.id
                ));
            }
            if supplier.name.trim().is_empty() {
                out.error(format!("suppliers[{i}]: no name"));
            }
            if !supplier.url.is_empty() && !supplier.url.starts_with("https://") {
                out.error(format!(
                    "suppliers[{i}]: the url {} is no https:// address",
                    supplier.url
                ));
            }
        }
        for id in &self.replaces {
            if !valid_id(id) {
                out.error(format!("replaces: {id} is no library id"));
            } else if id == &self.id {
                out.error(format!("replaces: {id} is the library's own id"));
            }
        }
    }

    /// A component's rows' problems (mitcad#949): an article names one of
    /// the library's `suppliers`, has a part number and a `checked` date;
    /// a standard is no empty text.
    fn row_problems(&self, c: &ManifestComponent, label: &str, out: &mut Problems) {
        for (row, block) in &c.rows {
            if block.standards.iter().any(|s| s.trim().is_empty()) {
                out.error(format!("{label}: the row {row} names an empty standard"));
            }
            if block.standards.iter().any(|s| is_non_standard_tag(s)) && block.standards.len() > 1 {
                out.warn(format!(
                    "{label}: the row {row} is {NON_STANDARD} and names standards as well"
                ));
            }
            for (i, part) in block.supplier_parts.iter().enumerate() {
                let at = format!("{label}: the row {row}'s supplier_parts[{i}]");
                if !self.suppliers.iter().any(|s| s.id == part.supplier) {
                    out.error(format!(
                        "{at}: the supplier {} is not one of the library's suppliers",
                        part.supplier
                    ));
                }
                if part.part_number.trim().is_empty() {
                    out.error(format!("{at}: no part number"));
                }
                if !part.checked.is_empty() && !valid_date(&part.checked) {
                    out.error(format!(
                        "{at}: checked {} is no date (YYYY-MM-DD)",
                        part.checked
                    ));
                } else if part.checked.is_empty() {
                    out.warn(format!("{at}: no date it was checked"));
                }
                // The one region of an article whose supplier's part
                // numbers differ by country (mitcad#950).
                if !part.region.is_empty()
                    && !mitcad_model::supplier_shops::valid_region(&part.region)
                {
                    out.error(format!(
                        "{at}: region {} is no region code (two letters A-Z: FI)",
                        part.region
                    ));
                }
            }
        }
    }

    /// The suppliers' articles of a component's row, each with its
    /// supplier's name (mitcad#949).
    pub fn named_supplier_parts(&self, c: &ManifestComponent, row: &str) -> Vec<SupplierPart> {
        c.rows
            .get(row)
            .map(|block| {
                block
                    .supplier_parts
                    .iter()
                    .map(|part| self.named_part(part))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// An article with its supplier's name from `suppliers`. What only the
    /// user's own list gives an article (mitcad#6168) is no field of a
    /// manifest.
    pub fn named_part(&self, part: &SupplierPart) -> SupplierPart {
        let mut named = SupplierPart {
            own: false,
            pack: None,
            product_page: String::new(),
            ..part.clone()
        };
        if named.supplier_name.trim().is_empty()
            && let Some(supplier) = self.suppliers.iter().find(|s| s.id == part.supplier)
        {
            named.supplier_name = supplier.name.clone();
        }
        named
    }

    /// A component's rows' blocks with the suppliers' names (as
    /// [`mitcad_model::library::LibrarySource::rows`] has them).
    pub fn named_rows(&self, c: &ManifestComponent) -> BTreeMap<String, LibraryRow> {
        c.rows
            .iter()
            .map(|(name, block)| {
                let named = LibraryRow {
                    standards: block.standards.clone(),
                    supplier_parts: block
                        .supplier_parts
                        .iter()
                        .map(|part| self.named_part(part))
                        .collect(),
                };
                (name.clone(), named)
            })
            .collect()
    }

    /// The item files of materials and print profiles the manifest lists
    /// (mitcad#640), materials first.
    pub fn print_items(&self) -> impl Iterator<Item = &ManifestItem> {
        self.materials
            .iter()
            .chain(&self.printers)
            .chain(&self.processes)
    }
}

fn is_non_standard_tag(standard: &str) -> bool {
    mitcad_model::library::is_non_standard(standard)
}
