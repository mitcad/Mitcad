// SPDX-License-Identifier: MIT
//! What BUILD reads of a placed part from the stored design: its record,
//! derived part, source, metadata, mount frames and length at the timeline
//! marker, and the designation, supplier and part number a list gives it.
//! The parts list and the properties read it here, so it stays in the
//! model; BUILD's planning (`mitcad-model-build`, mitcad#777) re-exports it.

use std::collections::{BTreeMap, BTreeSet};

use super::{BuildMeta, BuildRecord, LibrarySourceDef};
use crate::document::{DocState, Document};
use crate::features::FeatureDef;
use crate::features::derived_part::{DerivedPartDef, Ends, Tilt};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::{ParamId, Parameters};
use crate::part_options::{self, PartValue};
use crate::standards_region::{ChosenStandard, StandardsRegion};
use crate::transform::Transform;

/// A BUILD part as the rules see it.
#[derive(Debug, Clone)]
pub struct PartInfo {
    pub component: ComponentUid,
    pub name: String,
    pub record: BuildRecord,
    pub part: Option<FeatureUid>,
    pub def: Option<DerivedPartDef>,
    pub source: Option<LibrarySourceDef>,
    /// The source's configuration row its metadata is read of: the row it
    /// is made in, or the one its options' values choose ([`part_row`]).
    pub row: Option<String>,
    pub meta: BuildMeta,
    /// The mount frames at the marker, in the part's coordinates.
    pub mounts: BTreeMap<String, Transform>,
    /// The middles of its sides with two or more slots (mitcad#2002,
    /// `side_middle.rs`), by name (`side_x+`): frames a profile can stand
    /// on centred across the side. Not among `mounts`, which are the
    /// design's.
    pub middles: BTreeMap<String, Transform>,
    /// The design's parameter that sets its length, and its value.
    pub length: Option<(ParamId, f64)>,
    /// The directions used by the evaluated end cuts.
    pub end_tilts: [Option<Tilt>; 2],
    /// The turns of those that lean in any direction (mitcad#8196).
    pub end_turns: [Option<f64>; 2],
}

impl PartInfo {
    /// A frame by name: a mount frame, else a side's middle.
    pub fn mount(&self, name: &str) -> Option<&Transform> {
        self.mounts.get(name).or_else(|| self.middles.get(name))
    }

    /// The slot frames, by name.
    pub fn slots(&self) -> Vec<(&String, &Transform)> {
        self.mounts
            .iter()
            .filter(|(name, _)| self.frame_kind(name) == "slot")
            .collect()
    }

    /// The frames a part goes on a side at (mitcad#478): the slot frames,
    /// and a member's `face` frames on the sides that have no slot frame.
    pub fn sides(&self) -> Vec<(&String, &Transform)> {
        let mut out = self.slots();
        if self.meta.role != super::BuildRole::Profile {
            return out;
        }
        let faces: Vec<(&String, &Transform)> = self
            .mounts
            .iter()
            .filter(|(name, _)| self.frame_kind(name) == "face")
            .collect();
        for (name, t) in faces {
            let z = super::z_axis(t);
            if !out
                .iter()
                .any(|(_, s)| super::dot(super::z_axis(s), z) > 1.0 - 1e-6)
            {
                out.push((name, t));
            }
        }
        out
    }

    /// Whether a frame is a side frame (a slot, a member's face, or a
    /// side's middle between its slots).
    pub fn is_side(&self, name: &str) -> bool {
        self.is_side_middle(name) || self.sides().iter().any(|(n, _)| *n == name)
    }

    /// Whether a frame is the middle of a side between its slots
    /// (mitcad#2002).
    pub fn is_side_middle(&self, name: &str) -> bool {
        !self.mounts.contains_key(name) && self.middles.contains_key(name)
    }

    /// Whether the part is a timber member (mitcad#478).
    pub fn is_timber(&self) -> bool {
        self.meta.is_timber()
    }

    /// A frame's kind: the metadata's, else `side` for a side's middle
    /// (mitcad#2002), else guessed from its name (`end_a`, `slot_x+_1`).
    pub fn frame_kind(&self, name: &str) -> String {
        if let Some(frame) = self.meta.frame(name).filter(|f| !f.kind.is_empty()) {
            return frame.kind.clone();
        }
        if self.is_side_middle(name) {
            "side".to_owned()
        } else if name == "end_a" || name == "end_b" {
            "end".to_owned()
        } else if name.starts_with("slot") {
            "slot".to_owned()
        } else {
            String::new()
        }
    }

    pub fn is_cut_to_length(&self) -> bool {
        self.meta.length.is_some()
    }

    /// The configuration row it is made in (`DocState::part_row`).
    pub fn config(&self) -> Option<String> {
        self.def.as_ref().and_then(|d| d.config.clone())
    }

    /// The derived part's end cuts.
    pub fn ends(&self) -> Option<&Ends> {
        self.def.as_ref().map(|d| &d.ends)
    }
}

/// The designation of a part made from a source: the own designation of
/// the row of its combination (the row `config` with the part's
/// parameters applied, mitcad#798), else the library's pattern with
/// `{standard}` (the row's own, mitcad#6281), `{name}`, `{config}` (empty
/// when the combination is no row), the options' values and the part's
/// parameters (`{L}`, in millimetres) replaced; without a pattern the name
/// and the row. A row of several standards is named by the one `chosen`
/// (mitcad#7938, [`LibraryRow::standard_by`]).
///
/// [`LibraryRow::standard_by`]: crate::library::LibraryRow::standard_by
pub fn designation(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &BTreeMap<String, PartValue>,
    chosen: Option<&ChosenStandard>,
) -> String {
    let (values, pinned) = given(values);
    designation_of(source, config, &values, &pinned, chosen)
}

/// The values given, in a list, and their names, which bind them.
fn given(values: &BTreeMap<String, PartValue>) -> (Vec<(String, PartValue)>, BTreeSet<String>) {
    let list = values
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    (list, values.keys().cloned().collect())
}

/// What a part placed for a region's standards is named by (mitcad#7938),
/// for its record: the first standard of the region that the row of its
/// combination has. None without a region.
pub fn chosen_standard(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &BTreeMap<String, PartValue>,
    region: Option<StandardsRegion>,
) -> Option<ChosenStandard> {
    let region = region?;
    let (values, pinned) = given(values);
    let (_, row) = named_in_row(source, config, &values, &pinned, None);
    let name = row
        .and_then(|row| source.rows.get(&row))
        .and_then(|row| row.standard_of(region))
        .unwrap_or_default()
        .to_owned();
    Some(ChosenStandard {
        name,
        region: Some(region),
    })
}

/// [`designation`] of a part with its values, numbers and texts, and the
/// names of those bound to the design's parameters
/// (`part_options::part_values`).
pub(crate) fn designation_of(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &[(String, PartValue)],
    pinned: &BTreeSet<String>,
    chosen: Option<&ChosenStandard>,
) -> String {
    named_in_row(source, config, values, pinned, chosen).0
}

/// [`designation_of`], and the name of the row that the part's values
/// match (mitcad#6303: a list gives the part that row's standard and
/// suppliers' articles); None when they match no row.
fn named_in_row(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &[(String, PartValue)],
    pinned: &BTreeSet<String>,
    chosen: Option<&ChosenStandard>,
) -> (String, Option<String>) {
    let state = source.design.state().ok();
    let named = state.as_ref().and_then(|s| {
        let table = &s.configurations;
        match config {
            Some(name) => table.row(name).map(|r| r.name.clone()),
            None => table.default_row().map(|r| r.name.clone()),
        }
    });
    // The design in the part's combination: its row and parameters.
    let configured = state.as_ref().and_then(|_| {
        part_options::configure(source, named.as_deref(), values, pinned)
            .ok()
            .map(|configured| configured.state)
    });
    // By the design's own table: the length option a component cut to
    // length is read with (mitcad#4462) chooses no row, and rows that set
    // nothing (a board's species) are chosen by their names.
    let row = state
        .as_ref()
        .zip(configured.as_ref())
        .and_then(|(own, s)| {
            own.configurations
                .combination_row(&s.parameters, named.as_deref())
                .cloned()
        });
    let row_name = row.as_ref().map(|r| r.name.clone());
    let options = configured
        .as_ref()
        .map(|s| s.configurations.designation_values(&s.parameters))
        .unwrap_or_default();
    if let Some(own) = row.as_ref().and_then(|r| r.designation.clone()) {
        return (own, row_name);
    }
    let pattern = source.library.designation.trim();
    let pattern = if pattern.is_empty() {
        "{name} {config}"
    } else {
        pattern
    };
    // The standard its row is named by (mitcad#949).
    let standard = row
        .as_ref()
        .and_then(|r| source.rows.get(&r.name))
        .and_then(|r| r.standard_by(chosen));
    let (pattern, non_standard) =
        crate::library::standard_in_pattern(pattern, &source.standard, standard);
    let mut text = pattern
        .replace("{name}", &source.label())
        .replace("{config}", row.as_ref().map_or("", |r| r.name.as_str()));
    for (option, value) in &options {
        text = text.replace(&format!("{{{option}}}"), value);
    }
    for (name, value) in values {
        let shown = match value {
            PartValue::Number(number) => super::round(*number),
            PartValue::Text(text) => text.clone(),
        };
        text = text.replace(&format!("{{{name}}}"), &shown);
    }
    if non_standard {
        text.push_str(&format!(" ({})", crate::library::NON_STANDARD));
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (text, row_name)
}

impl PartInfo {
    /// The part's designation with its row and its values as the design's
    /// parameters `params` give them, numbers and texts ([`designation`]);
    /// None for a part made of no source.
    pub fn designation(&self, params: &Parameters) -> Option<String> {
        self.designation_and_row(params).map(|(text, _)| text)
    }

    /// Its designation when the standard it was placed with (mitcad#7938)
    /// makes it another than its row's first standard does: a cut list's
    /// row of such parts is one of its own.
    pub fn designation_by_standard(&self, params: &Parameters) -> Option<String> {
        self.record.standard.as_ref()?;
        let (own, _) = self.designation_and_row(params)?;
        let (first, _) = self.designation_with(params, None)?;
        (own != first).then_some(own)
    }

    /// Its designation, and the row its values match ([`named_in_row`]).
    fn designation_and_row(&self, params: &Parameters) -> Option<(String, Option<String>)> {
        self.designation_with(params, self.record.standard.as_ref())
    }

    fn designation_with(
        &self,
        params: &Parameters,
        chosen: Option<&ChosenStandard>,
    ) -> Option<(String, Option<String>)> {
        let (source, def, part) = (self.source.as_ref()?, self.def.as_ref()?, self.part?);
        let (values, pinned) = part_options::part_values(def, params, part);
        Some(named_in_row(
            source,
            def.config.as_deref(),
            &values,
            &pinned,
            chosen,
        ))
    }
}

impl DocState {
    /// The configuration row the derived part `part` is made in: the row
    /// its options choose in a closed table (mitcad#6281: a Size given in
    /// its parameters, which may follow the design's), else the row it
    /// names (None: its source's default).
    pub fn part_row(&self, part: FeatureUid) -> Option<String> {
        let FeatureDef::DerivedPart(def) = &self.entry(part)?.def else {
            return None;
        };
        let chosen = || {
            let source = self.library_sources.get(def.source)?;
            let design = source.design.state().ok()?;
            let table = &design.configurations;
            if !def.parameters.keys().any(|name| table.is_row_option(name)) {
                return None;
            }
            let (values, pinned) = part_options::part_values(def, &self.parameters, part);
            let made =
                part_options::configure(source, def.config.as_deref(), &values, &pinned).ok()?;
            made.state
                .configurations
                .matching_row(&made.state.parameters)
                .map(|row| row.name.clone())
        };
        chosen().or_else(|| def.config.clone())
    }
}

/// The source's design in the row `config` with a part's `values`; None
/// when it cannot be made so.
fn configured_in(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &BTreeMap<String, PartValue>,
) -> Option<DocState> {
    let list: Vec<(String, PartValue)> =
        values.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    crate::features::derived_part::configured(source, config, &list).ok()
}

/// The source's configuration row a part made in the row `config` with
/// `values` is in (mitcad#6280): the row its options' values choose (Size
/// `HEB 220` set on a part made in the row of `HEB 200`), else `config`.
/// Its `build` block and part number are read of it. Only values other
/// than the length can choose another row, and only rows that give a
/// `build` entry or a part number make a difference: the design is
/// configured only then.
pub fn part_row(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &BTreeMap<String, PartValue>,
) -> Option<String> {
    let own = config.map(str::to_owned);
    let length = source.length_parameter();
    if values.keys().all(|name| Some(name.as_str()) == length) {
        return own;
    }
    let Ok(design) = source.design.state() else {
        return own;
    };
    let table = &design.configurations;
    if source
        .build
        .as_ref()
        .is_none_or(|b| b.get("rows").is_none())
        && table.rows.iter().all(|r| r.part_number.is_none())
    {
        return own;
    }
    let start = config.or_else(|| table.default_row().map(|r| r.name.as_str()));
    configured_in(source, config, values)
        .and_then(|s| {
            s.configurations
                .combination_row(&s.parameters, start)
                .map(|r| r.name.clone())
        })
        .or(own)
}

/// Whether a source's configuration table has a text option (Size
/// `HEB 200`, Material `Steel S355J2`; mitcad#6280).
pub fn has_text_options(source: &LibrarySourceDef) -> bool {
    source.design.state().is_ok_and(|design| {
        design.configurations.options.iter().any(|option| {
            design
                .parameters
                .find(option)
                .and_then(|id| design.parameters.get(id))
                .is_some_and(|p| p.unit().is_text())
        })
    })
}

/// A part's section of a typed size in its combination (mitcad#1328: a
/// steel tube of any size within its options' limits), or with text
/// options (mitcad#6280).
#[derive(Debug, Clone, PartialEq)]
pub struct TypedSection {
    /// The value of the source's area parameter, mm²; None when it has no
    /// such parameter or its value is not above 0.
    pub area: Option<f64>,
    /// The options' values in the table's order, the length's left out
    /// (`B 76.2, T 4.8`; `Size HEB 200, Material Steel S355J2`), then the
    /// texts given to parameters that are no options.
    pub size: String,
}

/// The typed section of a part made in the row `config` (the default row
/// when None) with its `values` applied: the source's parameter `area`
/// (when it names one) and its options but the parameter `length`; None
/// when the source cannot be configured so.
pub fn typed_section(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &BTreeMap<String, PartValue>,
    area: Option<&str>,
    length: Option<&str>,
) -> Option<TypedSection> {
    let state = source.design.state().ok()?;
    let table = &state.configurations;
    let named = match config {
        Some(row) => table.row(row).map(|r| r.name.clone()),
        None => table.default_row().map(|r| r.name.clone()),
    };
    let configured = configured_in(source, named.as_deref(), values)?;
    let parameters = &configured.parameters;
    let options = &configured.configurations.options;
    let texts = configured.configurations.designation_values(parameters);
    let given = values.iter().filter_map(|(name, value)| match value {
        PartValue::Text(text) if !options.contains(name) => Some(format!("{name} {text}")),
        _ => None,
    });
    let size = options
        .iter()
        .filter(|option| Some(option.as_str()) != length)
        .filter_map(|option| Some(format!("{option} {}", texts.get(option)?)))
        .chain(given)
        .collect::<Vec<_>>()
        .join(", ");
    let area = area
        .and_then(|name| parameters.find(name))
        .and_then(|id| parameters.value(id))
        .filter(|a| a.is_finite() && *a > 0.0);
    Some(TypedSection { area, size })
}

/// The part number of a part made in a row: the row's own, else the
/// source's.
pub fn part_number(source: &LibrarySourceDef, config: Option<&str>) -> String {
    let own = source.design.state().ok().and_then(|s| {
        let table = &s.configurations;
        let row = match config {
            Some(name) => table.row(name),
            None => table.default_row(),
        };
        row.and_then(|r| r.part_number.clone())
    });
    own.unwrap_or_else(|| source.part_number.clone())
}

/// A derived part's numbers in millimetres (radians), by name: its sizes.
/// Its texts, which have no number, are left out (mitcad#6280); all of its
/// values are [`part_option_values`].
pub fn part_values(def: &DerivedPartDef, params: &Parameters) -> BTreeMap<String, f64> {
    part_option_values(def, params)
        .into_iter()
        .filter_map(|(name, value)| match value {
            PartValue::Number(number) => Some((name, number)),
            PartValue::Text(_) => None,
        })
        .collect()
}

/// A derived part's values by name: numbers in millimetres (radians) and
/// the texts of its text options (mitcad#6280).
pub fn part_option_values(
    def: &DerivedPartDef,
    params: &Parameters,
) -> BTreeMap<String, PartValue> {
    def.parameters
        .iter()
        .filter_map(|(name, id)| {
            let value = match params.text(*id) {
                Some(text) => PartValue::Text(text.to_owned()),
                None => PartValue::Number(params.value(*id)?),
            };
            Some((name.clone(), value))
        })
        .collect()
}

/// What a list says of a BUILD part: its source's library record, its
/// designation and its article number; of an inserted library part also
/// what it is changed from (mitcad#8163).
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct ListEntry {
    pub library: crate::library::LibraryRef,
    pub designation: String,
    pub part_number: String,
    pub modified: Option<crate::document::Modified>,
}

impl<K: Kernel> Document<K> {
    /// The BUILD part of a component, if it is one.
    pub fn part_info(&self, component: ComponentUid) -> Option<PartInfo> {
        let state = self.state();
        let def = state.assembly.component(component)?;
        let mut record = def.build.clone()?;
        // In the row its options choose (mitcad#6281), which its metadata,
        // its lists and its edits go by.
        let part_def = record.part.and_then(|uid| match &state.entry(uid)?.def {
            FeatureDef::DerivedPart(d) => Some(DerivedPartDef {
                config: state.part_row(uid),
                ..d.clone()
            }),
            _ => None,
        });
        // What it is made from is what its derived part is (mitcad#7465).
        if let Some(part) = &part_def {
            record.source = Some(part.source);
        }
        let source = record
            .source
            .and_then(|id| state.library_sources.get(id).cloned());
        let row = source.as_ref().zip(part_def.as_ref()).and_then(|(s, d)| {
            let values = part_option_values(d, self.parameters());
            part_row(s, d.config.as_deref(), &values)
        });
        let meta = source
            .as_ref()
            .and_then(|s| s.build.as_ref())
            .and_then(|b| BuildMeta::read_row(b, row.as_deref()).ok())
            .unwrap_or_else(|| BuildMeta {
                role: record.role,
                ..BuildMeta::default()
            });
        let output = record
            .part
            .and_then(|uid| self.last_result().result(uid))
            .filter(|r| r.status.is_ok())
            .and_then(|r| r.output.as_ref());
        let end_tilts = output.map_or([None; 2], |o| o.extras.end_tilts);
        let end_turns = output.map_or([None; 2], |o| o.extras.end_turns);
        let mut mounts = output
            .and_then(|o| o.extras.mounts.as_ref())
            .map(|m| (**m).clone())
            .unwrap_or_default();
        // A part made of no library part (a mounted component, mitcad#4345):
        // its own mount frames, those of the components it holds too, in
        // its coordinates.
        if record.part.is_none() && mounts.is_empty() {
            for frame in self.frames_under(component) {
                mounts.entry(frame.frame.spec.name).or_insert(frame.at);
            }
        }
        let middles = super::side_middles(&mounts);
        let length = meta.length.as_ref().and_then(|l| {
            let id = *part_def.as_ref()?.parameters.get(&l.parameter)?;
            Some((id, self.parameters().value(id)?))
        });
        let part = record.part.filter(|_| part_def.is_some());
        Some(PartInfo {
            component,
            name: def.name.clone(),
            record,
            part,
            def: part_def,
            source,
            row,
            meta,
            mounts,
            middles,
            length,
            end_tilts,
            end_turns,
        })
    }

    /// A BUILD part's entry in the parts list, if the component is one made
    /// from a source: with the standard and the suppliers' articles of the
    /// row its values match, however the row was chosen; none when they
    /// match no row (mitcad#6303).
    pub(crate) fn build_list_entry(&self, component: ComponentUid) -> Option<ListEntry> {
        let info = self.part_info(component)?;
        let source = info.source.as_ref()?;
        let def = info.def.as_ref()?;
        let mut library = source.library.clone();
        library.config = def.config.clone();
        let (designation, row) = info.designation_and_row(self.parameters())?;
        library.designation = designation.clone();
        library.standard = row
            .as_deref()
            .and_then(|name| source.rows.get(name))
            .and_then(|r| r.standard_by(info.record.standard.as_ref()))
            .unwrap_or_default()
            .to_owned();
        library.supplier_parts = source.row_supplier_parts(row.as_deref());
        let part_number = part_number(source, info.row.as_deref());
        library.part_number = part_number.clone();
        Some(ListEntry {
            library,
            designation,
            part_number,
            modified: None,
        })
    }

    /// The way a body's wood grain runs when it is set: the body's own
    /// grain direction first (mitcad#4366, `document/body_grain.rs`), else
    /// its part's (mitcad#2604): a Build panel whose Grain is `width` along
    /// its design's x, `height` along its y; a unit vector in the body's
    /// coordinates (its component's, where the panel's design lies). None
    /// for every other body: its textures take each face's longest side
    /// (`appearance::grain_axes_along`).
    pub fn body_grain(&self, body: crate::ids::BodyUid) -> Option<[f64; 3]> {
        if let Some(own) = self.body_own_grain(body) {
            return Some(own);
        }
        let component = self.body_component(body)?;
        let record = self.state().assembly.component(component)?.build.as_ref()?;
        match record.grain.as_deref().map(str::trim) {
            Some("width") => Some([1.0, 0.0, 0.0]),
            Some("height") => Some([0.0, 1.0, 0.0]),
            _ => None,
        }
    }

    /// Whether a body is a Build panel's (mitcad#4366): its Grain is set in
    /// the panel's own Grain row, which also drives the cut list and Nest
    /// Parts.
    pub fn is_build_panel_body(&self, body: crate::ids::BodyUid) -> bool {
        self.body_component(body)
            .and_then(|component| self.part_info(component))
            .is_some_and(|info| info.meta.role == crate::build::BuildRole::Panel)
    }
}
