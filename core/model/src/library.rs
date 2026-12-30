// SPDX-License-Identifier: MIT
//! Components from libraries (mitcad#64, mitcad#63): a library is a git
//! repository of Mitcad designs with a manifest (`mitcad-vcs`, `library`);
//! the model knows none of that. It asks a [`LinkResolver`] for a
//! component's design at a version (a commit) and records where the
//! component came from on the component ([`LibraryRef`]): the library,
//! the commit, the configuration row, the licence and the designation a
//! bill of materials gives it.
//!
//! The version is the one the user chose when inserting the part, kept
//! per component: opening the design reads the part at that commit even
//! when the library has moved on, and only an explicit update
//! (`update_library_parts`) changes it. A part whose library is not on
//! this computer keeps the bodies saved with the design.

pub use mitcad_model_leaves::supplier_part::SupplierPart;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::file::MemoryStore;

/// The licence of MitCad's libraries for Pro and Enterprise subscribers
/// and of its free ones under the same licence (mitcad#6093): a user has
/// full rights to a component in a design of theirs, and it asks nothing of
/// that design (mitcad#6936); the library, and its components on their own,
/// are not passed on. A design records it as any part's licence
/// ([`LibraryRef::license`]), which updates and the library check read.
pub const PART_LIBRARY_LICENSE: &str = "LicenseRef-MitCad-Part-Library-1.0";
/// The licence's name for people.
pub const PART_LIBRARY_LICENSE_NAME: &str = "MitCad Part Library Licence 1.0";
/// Where its text is.
pub const PART_LIBRARY_LICENSE_URL: &str = "https://cloud.mitcad.org/legal/part-library-licence";

/// Whether `license` is the subscriber libraries' ([`PART_LIBRARY_LICENSE`];
/// compared without case, as licence ids are).
pub fn is_part_library_license(license: &str) -> bool {
    license.trim().eq_ignore_ascii_case(PART_LIBRARY_LICENSE)
}

/// A licence as the lists name it for people: the Part Library Licence by
/// its name (mitcad#6093), any other by its SPDX id.
pub fn license_name(license: &str) -> &str {
    if is_part_library_license(license) {
        PART_LIBRARY_LICENSE_NAME
    } else {
        license
    }
}

/// The licence a bill of materials names for a part of the design: none
/// for one under the Part Library Licence, which asks nothing of a design
/// its components are in (mitcad#6936); any other as it is.
pub fn listed_license(license: &str) -> Option<&str> {
    (!is_part_library_license(license)).then_some(license)
}

/// Where a component came from when it came from a library: the
/// component's `library` in the design file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryRef {
    /// The library's id (`mitcad-parts`).
    pub library: String,
    /// Where the library was fetched from (never with credentials).
    pub url: String,
    /// The commit the part is read from: the version chosen for it.
    pub rev: String,
    /// The version's name for people (a tag such as `v1.2.0`), if any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The component's id in the library's manifest.
    pub component: String,
    /// The design's path in the library at that commit.
    pub path: String,
    /// The configuration row it was inserted in (`M5x16`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    /// The part's licence (an SPDX expression), as the library gives it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub license: String,
    /// The library's authors, for the attribution.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    /// The name a bill of materials gives the part (`ISO 4762 M5x16`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designation: String,
    /// Who sells the part, the supplier's article number (the row's own
    /// first) and its product page, as the library gives them (mitcad#375).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part_number: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supplier_url: String,
    /// The standard the part is named by (mitcad#949: `DIN 912`), one of
    /// its row's `standards`; empty when its row names none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub standard: String,
    /// The suppliers' articles of its row (mitcad#949), as the library
    /// gives them, each with its supplier's name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supplier_parts: Vec<SupplierPart>,
    /// The library says its bodies are not for print services
    /// (mitcad#2214, the manifest's `non_printable`): the bodies of this
    /// component and its occurrences must not be sent to a cloud print
    /// service; the rest of the design stays printable. It does not stop
    /// the user's own export or Send to Slicer. Kept with the design so
    /// that it holds without the library.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub non_printable: bool,
    /// The library says its bodies are not sectioned in drawings
    /// (mitcad#3135, the manifest's `not_sectioned`; ISO 128-44: balls,
    /// rollers, pins, keys, fasteners): a section view draws them whole in
    /// their outline without hatching, unless the sheet chooses otherwise.
    /// Kept with the design so that it holds without the library.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_sectioned: bool,
    /// The part of a library design of several parts that this component
    /// is (mitcad#2909, the manifest's `parts`); None for a component
    /// made of the whole design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PartRef>,
    /// The part is linked as its bodies in its row and its design has
    /// options (mitcad#5555: a configuration option or a published
    /// parameter): it has options to change all the same, and a change
    /// makes it a component with options of the library design
    /// (`set_component_parameters`). Set when it is linked or updated.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub options: bool,
}

/// A part of a library design of several parts (mitcad#2909, a
/// component's `parts` in the manifest, `docs/libraries.md`, *Parts*): a
/// named group of the design's bodies, by the names the design gives
/// them, and the mount frames that are its own wherever they lie (a frame
/// it does not name is the part's whose body it lies on). Insert from
/// Library makes one component of each part, all with the same options.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignPart {
    /// 2 to 64 characters of `a-z`, `0-9` and `-`, unique in the component.
    pub id: String,
    /// For people (`Lid`): the part's component is named after it.
    pub name: String,
    /// The names of the design's bodies that make the part.
    #[serde(default)]
    pub bodies: Vec<String>,
    /// Mount frames of the design that are this part's, whatever body
    /// they lie on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounts: Vec<String>,
}

/// Which part of a library design of several parts a component is
/// (mitcad#2909): the part's id and name, and the components inserted
/// together, which share their options: those of the same library
/// component with the same `together` (the first part's component when
/// they were inserted).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartRef {
    pub id: String,
    pub name: String,
    pub together: crate::ids::ComponentUid,
}

impl LibraryRef {
    /// Whether `other` was inserted together with this one from the same
    /// library design of several parts (mitcad#2909).
    pub fn inserted_with(&self, other: &LibraryRef) -> bool {
        match (&self.part, &other.part) {
            (Some(a), Some(b)) => {
                a.together == b.together
                    && self.library == other.library
                    && self.component == other.component
            }
            _ => false,
        }
    }
}

/// The name a part of a library design of several parts takes after the
/// whole design's (mitcad#2909): `Carry case 3x2 Lid`; the part's name
/// alone when the whole has none.
pub fn part_name(whole: &str, part: &str) -> String {
    let whole = whole.trim();
    if whole.is_empty() {
        part.trim().to_owned()
    } else {
        format!("{whole} {}", part.trim())
    }
}

/// The standard tag of a row made to no standard (mitcad#949): a
/// supplier's length outside every standard's table.
pub const NON_STANDARD: &str = "non-standard";

/// The suppliers' articles as one text: each [`SupplierPart::text`],
/// separated by `; ` (the parts list's column).
pub fn supplier_parts_text(parts: &[SupplierPart]) -> String {
    parts
        .iter()
        .map(SupplierPart::text)
        .collect::<Vec<_>>()
        .join("; ")
}

/// What a library's manifest says of one configuration row (mitcad#949,
/// a component's `rows`): the standards it belongs to (`["ISO 4762",
/// "DIN 912"]`, `["non-standard"]`) in the component's order, and the
/// suppliers' articles of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryRow {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standards: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supplier_parts: Vec<SupplierPart>,
}

impl LibraryRow {
    /// Whether the row has the standard `standard` (compared without case
    /// and spaces at the ends).
    pub fn has_standard(&self, standard: &str) -> bool {
        self.standards
            .iter()
            .any(|s| s.trim().eq_ignore_ascii_case(standard.trim()))
    }

    /// Whether a supplier (by id, or by name when `name` is given) has an
    /// article of the row.
    pub fn has_supplier(&self, supplier: &str) -> bool {
        self.supplier_parts.iter().any(|p| {
            p.supplier.trim().eq_ignore_ascii_case(supplier.trim())
                || (!p.supplier_name.trim().is_empty()
                    && p.supplier_name.trim().eq_ignore_ascii_case(supplier.trim()))
        })
    }

    /// The standard the row is named by: `chosen` when the row has it,
    /// else its first; None when it names none.
    pub fn named_standard(&self, chosen: &str) -> Option<&str> {
        if !chosen.trim().is_empty()
            && let Some(own) = self
                .standards
                .iter()
                .find(|s| s.trim().eq_ignore_ascii_case(chosen.trim()))
        {
            return Some(own.trim());
        }
        self.standards
            .iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
    }
}

/// Whether a standard tag is the one of rows made to no standard.
pub fn is_non_standard(standard: &str) -> bool {
    standard.trim().eq_ignore_ascii_case(NON_STANDARD)
}

/// A designation pattern's `{standard}` replaced (mitcad#949): by the
/// standard a row is named by, when its row names standards, else by the
/// component's `standard`. A row of no standard has `{standard}` left
/// empty and ` (non-standard)` after the rest (`M6x6 (non-standard)`).
/// Returns the pattern with `{standard}` replaced and whether the suffix
/// is due.
pub fn standard_in_pattern(
    pattern: &str,
    component_standard: &str,
    named: Option<&str>,
) -> (String, bool) {
    match named {
        Some(tag) if is_non_standard(tag) => (pattern.replace("{standard}", ""), true),
        Some(tag) => (pattern.replace("{standard}", tag), false),
        None => (pattern.replace("{standard}", component_standard), false),
    }
}

impl LibraryRef {
    /// The commit shortened for people, with the label: `v1.2.0
    /// (3f9a2c1)`.
    pub fn version_text(&self) -> String {
        let short: String = self.rev.chars().take(7).collect();
        if self.label.is_empty() {
            short
        } else {
            format!("{} ({short})", self.label)
        }
    }
}

/// What a resolver is asked for: a component of a library at a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRequest {
    pub library: String,
    pub url: String,
    /// A commit id, a tag or another revision the library's repository
    /// knows; the answer gives the commit.
    pub rev: String,
    pub component: String,
}

/// A library component's design at a version, as a resolver reads it.
#[derive(Debug)]
pub struct LibrarySource {
    /// The design file's text.
    pub text: String,
    /// The B-rep data it refers to (a library may be a project with a
    /// store).
    pub store: MemoryStore,
    /// The commit (40 hex digits).
    pub rev: String,
    /// The tag of that commit, if any.
    pub label: String,
    /// The library's id, URL, name, authors.
    pub library: String,
    pub url: String,
    pub library_name: String,
    /// The component's id in the manifest.
    pub component: String,
    pub authors: Vec<String>,
    /// The component's path, name, standard, licence and designation
    /// pattern (`{standard} {config}`; `{name}`, `{config}` and the
    /// options' names in braces are replaced).
    pub path: String,
    pub name: String,
    pub standard: String,
    pub license: String,
    pub designation: String,
    /// The manifest's `supplier`, `part_number` and `supplier_url` of the
    /// component (empty when it has none), and its `build` block as it is
    /// written there (None for a part the BUILD tab does not place;
    /// mitcad#375, `docs/libraries.md`, "BUILD parts").
    pub supplier: Option<String>,
    pub part_number: Option<String>,
    pub supplier_url: Option<String>,
    pub build: Option<serde_json::Value>,
    /// The manifest's `rows` of the component (mitcad#949): each
    /// configuration row's standards and suppliers' articles (with the
    /// suppliers' names), by the row's name; empty when it has none.
    pub rows: std::collections::BTreeMap<String, LibraryRow>,
    /// The manifest's `non_printable` of the component, else of the
    /// library (mitcad#2214): its bodies are not for print services.
    pub non_printable: bool,
    /// The manifest's `not_sectioned` of the component, else of the
    /// library (mitcad#3135): its bodies are drawn uncut in sections.
    pub not_sectioned: bool,
    /// The manifest's `parts` of the component (mitcad#2909): the groups
    /// of its design's bodies that are inserted as components of their
    /// own; empty for a design inserted whole.
    pub parts: Vec<DesignPart>,
}

impl LibrarySource {
    /// The manifest's block of a configuration row (mitcad#949).
    pub fn row(&self, name: &str) -> Option<&LibraryRow> {
        self.rows.get(name)
    }
}

/// A way of joining two profiles as a library lists it (mitcad#7472): the
/// library, the commit it was read at and the manifest's entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LibraryConnection {
    pub library: String,
    pub url: String,
    pub rev: String,
    pub definition: serde_json::Value,
}

/// Reads library components for the model (the application and
/// `mitcad-cli` install one that reads git repositories, `mitcad-vcs`).
pub trait LinkResolver: Send + Sync {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String>;

    /// A connection of a library (mitcad#7472), `request.component` its
    /// id; resolvers of libraries without them have none.
    fn library_connection(&self, request: &LibraryRequest) -> Result<LibraryConnection, String> {
        Err(format!(
            "the library {} lists no connection {}",
            request.library, request.component
        ))
    }

    /// Reads a texture relative to the component's design at the exact
    /// commit returned by `library_source`. Editable copies embed these
    /// bytes so their appearances do not depend on the library's cache.
    /// Resolvers without external images need only `library_source`.
    fn library_texture(&self, request: &LibraryRequest, path: &str) -> Result<Vec<u8>, String> {
        Err(format!(
            "the library resolver cannot read texture {path} of {}",
            request.component
        ))
    }

    /// The base library of materials and print profiles (mitcad#640,
    /// `crate::print_library`): the item files Mitcad's parts library
    /// lists in its newest version (`materials/...`, `print/printers/...`,
    /// `print/processes/...`), each with its path in the library and its
    /// bytes. None when there is none on this computer; resolvers without
    /// libraries have none.
    fn print_library(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        Ok(Vec::new())
    }

    /// Whether the library of `request` is on this computer at the version
    /// asked for (its newest when `rev` is empty), so that its component
    /// is read without fetching anything (mitcad#2691: what an external
    /// client may insert). Resolvers that read no network answer whether
    /// [`LinkResolver::library_source`] reads it.
    fn installed(&self, request: &LibraryRequest) -> bool {
        self.library_source(request).is_ok()
    }

    /// The subscription that getting versions of the library of `request`
    /// needs (`pro` or `enterprise`, mitcad#6093), as the newest version on
    /// this computer was got with; None for an open library and for one
    /// that is not here. It is told, never asked for: a version on this
    /// computer is read whatever it says.
    fn library_subscription(&self, request: &LibraryRequest) -> Option<String> {
        let _ = request;
        None
    }

    /// The component libraries on this computer, each at its newest
    /// version, with their components (mitcad#2691: what an external
    /// client may insert), read without fetching anything. Resolvers that
    /// cannot list theirs have none.
    fn installed_libraries(&self) -> Result<Vec<InstalledLibrary>, String> {
        Ok(Vec::new())
    }

    /// The Build parts of `role` in the component libraries on this
    /// computer, each library at its newest version and read without
    /// fetching anything, that are made for the slot `system` (all of that
    /// role when it is None), best first, each with its configuration
    /// rows (mitcad#4374: Mount Component's slot nut, chosen as the pickers
    /// choose: `library_build_candidates`). Resolvers that cannot list
    /// theirs have none.
    fn build_parts(
        &self,
        role: &str,
        system: Option<&crate::build::System>,
    ) -> Result<Vec<LibraryBuildPart>, String> {
        let _ = (role, system);
        Ok(Vec::new())
    }

    /// The piping components of the libraries on this computer, each library
    /// at its newest version with its components' ends in every size, read
    /// without fetching anything (mitcad#7161). Shared, as they are many and
    /// asked for with every change of the Piping panel. Resolvers that
    /// cannot list theirs have none.
    fn piping_parts(&self) -> Result<Vec<Arc<Vec<crate::piping_parts::PipingPart>>>, String> {
        Ok(Vec::new())
    }

    /// The manifest's `piping` block of the component of `request`
    /// (mitcad#7161), which a design keeps with the part; None for one that
    /// is no piping component.
    fn library_piping(&self, request: &LibraryRequest) -> Option<serde_json::Value> {
        let _ = request;
        None
    }

    /// The sizes that designations name in the component libraries on this
    /// computer, each library at its newest version and read without
    /// fetching anything, and the libraries' suppliers (mitcad#6168: what
    /// an import into My Part Numbers matches). Resolvers that cannot list
    /// their libraries find none.
    fn library_sizes(
        &self,
        designations: &[String],
    ) -> Result<crate::part_numbers::LibrarySizes, String> {
        Ok(crate::part_numbers::LibrarySizes {
            sizes: vec![None; designations.len()],
            suppliers: Vec::new(),
        })
    }
}

/// A Build part of an installed library ([`LinkResolver::build_parts`],
/// mitcad#4374): where to read it (its library, url and version), its id
/// and name, its `build` block and its configuration rows' names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LibraryBuildPart {
    pub library: String,
    pub url: String,
    pub rev: String,
    pub component: String,
    pub name: String,
    pub build: Option<serde_json::Value>,
    pub rows: Vec<String>,
}

/// A component library on this computer at its newest version
/// ([`LinkResolver::installed_libraries`], mitcad#2691).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstalledLibrary {
    pub id: String,
    pub name: String,
    /// Where it was fetched from, without user information.
    pub url: String,
    /// The newest version's commit and its tag (empty for none).
    pub rev: String,
    pub label: String,
    /// The library's licence (an SPDX expression; empty for none).
    pub license: String,
    /// Who gets the version from MitCad Cloud (mitcad#6093): `everyone`,
    /// `pro` or `enterprise`; empty when it is not known. The version is on
    /// this computer, so it is used whatever this says.
    pub access: String,
    /// What the version needs when it is for a newer MitCad and no older
    /// version works here: its components are listed, but not inserted
    /// (mitcad#7272).
    pub needs_mitcad: Option<LibraryNeedsMitcad>,
    /// What a newer version than this one needs, which waits for a newer
    /// MitCad.
    pub newer_needs_mitcad: Option<LibraryNeedsMitcad>,
    pub components: Vec<InstalledComponent>,
}

/// The MitCad that a library's version needs, newer than the running one
/// (mitcad#7272).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryNeedsMitcad {
    /// The library's name for people.
    pub library: String,
    /// The oldest MitCad that can use the version (`0.97.0`).
    pub mitcad: String,
}

/// A component of an [`InstalledLibrary`]: its id and name, its first
/// category, its design's configuration options, rows and default row,
/// and its published parameters (the fields of its form); all empty for a
/// component that is not configurable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstalledComponent {
    pub id: String,
    pub name: String,
    pub category: String,
    pub options: Vec<String>,
    pub rows: Vec<String>,
    pub default_row: Option<String>,
    pub published: Vec<String>,
    /// Whether its design has a thread (mitcad#6716); None when that was
    /// not read.
    pub threads: Option<bool>,
    /// What it is as a bolt, a nut or a washer, by its standard
    /// (mitcad#7429); None for any other component.
    pub fastener: Option<crate::fasteners::Fastener>,
}

static RESOLVER: RwLock<Option<Arc<dyn LinkResolver>>> = RwLock::new(None);

/// Sets the resolver documents use when they have none of their own
/// ([`crate::Document::set_link_resolver`]).
pub fn set_link_resolver(resolver: Option<Arc<dyn LinkResolver>>) {
    *RESOLVER.write().unwrap_or_else(|e| e.into_inner()) = resolver;
}

/// The resolver set for the process, if any.
pub fn link_resolver() -> Option<Arc<dyn LinkResolver>> {
    RESOLVER.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The designation of a part made from a design in the state `state`
/// (its row applied, mitcad#798): the row of the combination its options
/// have (`row` when the parameters have its values, else the first that
/// matches) gives its own designation, else the pattern with
/// `{standard}`, `{name}`, `{config}` (the row's name, empty when the
/// combination is no row) and `{<option>}` (the option's value as text)
/// replaced; without a pattern `{standard} {config}` (or the name for
/// `{standard}` when there is no standard). Spaces are folded.
///
/// A row whose manifest block names standards (mitcad#949) is named by
/// `chosen` when it has that standard, else by its first: `{standard}` is
/// that standard, and a row of no standard is `M6x6 (non-standard)`.
pub(crate) fn designation(
    source: &LibrarySource,
    state: &crate::DocState,
    row: Option<&crate::configurations::ConfigurationRow>,
    chosen: &str,
) -> String {
    let table = &state.configurations;
    let row = table.combination_row(&state.parameters, row.map(|r| r.name.as_str()));
    if let Some(own) = row.and_then(|r| r.designation.as_ref()) {
        return own.clone();
    }
    let pattern = if source.designation.trim().is_empty() {
        if source.standard.trim().is_empty() {
            "{name} {config}"
        } else {
            "{standard} {config}"
        }
    } else {
        source.designation.as_str()
    };
    let named = row
        .and_then(|r| source.row(&r.name))
        .and_then(|r| r.named_standard(chosen));
    let (pattern, non_standard) = standard_in_pattern(pattern, &source.standard, named);
    let mut text = pattern
        .replace("{name}", &source.name)
        .replace("{config}", row.map_or("", |r| r.name.as_str()));
    for (option, value) in table.designation_values(&state.parameters) {
        text = text.replace(&format!("{{{option}}}"), &value);
    }
    if non_standard {
        text.push_str(&format!(" ({NON_STANDARD})"));
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The standard a part made in `row` is named by (mitcad#949), for its
/// [`LibraryRef::standard`]: the row's own `chosen`, else its first; empty
/// when the row names none.
pub(crate) fn row_standard(source: &LibrarySource, row: Option<&str>, chosen: &str) -> String {
    row.and_then(|r| source.row(r))
        .and_then(|r| r.named_standard(chosen))
        .unwrap_or_default()
        .to_owned()
}

/// The suppliers' articles of a row (mitcad#949), as the library gives
/// them.
pub(crate) fn row_supplier_parts(source: &LibrarySource, row: Option<&str>) -> Vec<SupplierPart> {
    row.and_then(|r| source.row(r))
        .map(|r| r.supplier_parts.clone())
        .unwrap_or_default()
}

/// A URL as it may be shown: user information (`user:token@`) left out.
pub fn shown_url(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            match authority.rsplit_once('@') {
                Some((_, host)) => format!("{scheme}://{host}{path}"),
                None => url.to_owned(),
            }
        }
        None => url.to_owned(),
    }
}

/// Standard base64 of binary data (preview images in JSON answers).
pub fn encode_base64(data: &[u8]) -> String {
    crate::base64::encode(data)
}

/// Reads standard base64.
pub fn decode_base64(text: &str) -> Result<Vec<u8>, String> {
    crate::base64::decode(text)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::Document;
    use crate::configurations::{ConfigurationRow, Configurations, OptionValue};
    use crate::expr::Unit;
    use crate::testing::MockKernel;

    fn source(pattern: &str) -> LibrarySource {
        LibrarySource {
            text: String::new(),
            store: MemoryStore::new(),
            rev: String::new(),
            label: String::new(),
            library: "test".to_owned(),
            url: String::new(),
            library_name: String::new(),
            component: "screw".to_owned(),
            authors: Vec::new(),
            path: "screw.mitcad".to_owned(),
            name: "Screw".to_owned(),
            standard: "ISO 4762".to_owned(),
            license: String::new(),
            designation: pattern.to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        }
    }

    fn row(name: &str, size: &str, length: &str, own: Option<&str>) -> ConfigurationRow {
        ConfigurationRow {
            name: name.to_owned(),
            values: BTreeMap::from([
                ("Size".to_owned(), format!("'{size}'")),
                ("Length".to_owned(), length.to_owned()),
            ]),
            designation: own.map(str::to_owned),
            ..ConfigurationRow::default()
        }
    }

    /// mitcad#798: an open table's combination that is no row takes the
    /// pattern with the option values in braces.
    #[test]
    fn a_combination_that_is_no_row_takes_the_pattern() {
        let mut doc = Document::new(MockKernel::default());
        doc.add_parameter_expression("Size", "'M5'", None, "")
            .unwrap();
        doc.add_parameter_expression("Length", "16 mm", Some(Unit::MM), "")
            .unwrap();
        doc.set_configurations(Configurations {
            options: vec!["Size".to_owned(), "Length".to_owned()],
            rows: vec![
                row("M5x16", "M5", "16 mm", None),
                row("M5x20", "M5", "20 mm", Some("Screw M5x20 special")),
            ],
            ..Configurations::default()
        })
        .unwrap();
        let pattern = source("{standard} {Size}x{Length} ({config})");
        let named = doc.configurations().row("M5x16").cloned();
        assert_eq!(
            designation(&pattern, doc.state(), named.as_ref(), ""),
            "ISO 4762 M5x16 (M5x16)"
        );
        // 25 mm: no row; the pattern with the options and no row name.
        let values = BTreeMap::from([("Length".to_owned(), OptionValue::Number(25.0))]);
        let outcome = doc.configure(&values).unwrap();
        assert!(outcome.refused.is_none() && outcome.row.is_none());
        assert_eq!(
            designation(&pattern, doc.state(), named.as_ref(), ""),
            "ISO 4762 M5x25 ()"
        );
        // A row's own designation wins.
        let values = BTreeMap::from([("Length".to_owned(), OptionValue::Number(20.0))]);
        doc.configure(&values).unwrap();
        assert_eq!(
            designation(&pattern, doc.state(), None, ""),
            "Screw M5x20 special"
        );
    }

    /// mitcad#949: a row tagged with standards is named by the chosen one
    /// when it has it, else by its first; a row of no standard says so.
    #[test]
    fn the_designation_follows_the_rows_standard() {
        let mut doc = Document::new(MockKernel::default());
        doc.add_parameter_expression("Size", "'M6'", None, "")
            .unwrap();
        doc.add_parameter_expression("Length", "10 mm", Some(Unit::MM), "")
            .unwrap();
        doc.set_configurations(Configurations {
            options: vec!["Size".to_owned(), "Length".to_owned()],
            rows: vec![
                row("M6x6", "M6", "6 mm", None),
                row("M6x8", "M6", "8 mm", None),
                row("M6x10", "M6", "10 mm", None),
            ],
            ..Configurations::default()
        })
        .unwrap();
        let mut pattern = source("{standard} {Size}x{Length}");
        pattern.standard = "ISO 4762 / DIN 912".to_owned();
        let tagged = |standards: &[&str]| LibraryRow {
            standards: standards.iter().map(|s| (*s).to_owned()).collect(),
            supplier_parts: vec![SupplierPart {
                supplier: "wurth".to_owned(),
                supplier_name: "Würth".to_owned(),
                part_number: "0084 6 10".to_owned(),
                material: "8.8".to_owned(),
                finish: "zinc-plated".to_owned(),
                checked: "2026-10-30".to_owned(),
                ..SupplierPart::default()
            }],
        };
        pattern
            .rows
            .insert("M6x10".to_owned(), tagged(&["ISO 4762", "DIN 912"]));
        pattern.rows.insert("M6x8".to_owned(), tagged(&["DIN 912"]));
        pattern
            .rows
            .insert("M6x6".to_owned(), tagged(&[NON_STANDARD]));
        let at = |doc: &mut Document<MockKernel>, name: &str| {
            doc.apply_configuration(name).unwrap();
            doc.configurations().row(name).cloned()
        };
        // All: the first of the row's standards; DIN 912 chosen.
        let r = at(&mut doc, "M6x10");
        assert_eq!(
            designation(&pattern, doc.state(), r.as_ref(), ""),
            "ISO 4762 M6x10"
        );
        assert_eq!(
            designation(&pattern, doc.state(), r.as_ref(), "DIN 912"),
            "DIN 912 M6x10"
        );
        assert_eq!(row_standard(&pattern, Some("M6x10"), "DIN 912"), "DIN 912");
        assert_eq!(row_standard(&pattern, Some("M6x10"), ""), "ISO 4762");
        // A standard the row lacks: its own first.
        let r = at(&mut doc, "M6x8");
        assert_eq!(
            designation(&pattern, doc.state(), r.as_ref(), "ISO 4762"),
            "DIN 912 M6x8"
        );
        // A row of no standard.
        let r = at(&mut doc, "M6x6");
        assert_eq!(
            designation(&pattern, doc.state(), r.as_ref(), ""),
            "M6x6 (non-standard)"
        );
        // The suppliers' articles as the parts list's text.
        let parts = row_supplier_parts(&pattern, Some("M6x6"));
        assert_eq!(
            supplier_parts_text(&parts),
            "Würth 0084 6 10 (8.8 zinc-plated)"
        );
        // A component without row blocks names its rows as before.
        pattern.rows.clear();
        assert_eq!(
            designation(&pattern, doc.state(), r.as_ref(), "DIN 912"),
            "ISO 4762 / DIN 912 M6x6"
        );
    }
}
