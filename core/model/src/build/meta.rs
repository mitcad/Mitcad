// SPDX-License-Identifier: MIT
//! What a library's `build` block says about a part (`docs/libraries.md`,
//! "BUILD parts"), read leniently: unknown fields are left out, so newer
//! libraries stay readable, and a value is a number of millimetres or a
//! text with its unit (`"30 mm"`, `"0.9 kg"`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::BuildRole;

/// A part's BUILD metadata.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct BuildMeta {
    pub role: BuildRole,
    /// A profile's system.
    pub system: Option<System>,
    /// The systems a connector, nut or cap fits.
    pub systems: Vec<System>,
    /// A cut-to-length part's length.
    pub length: Option<LengthMeta>,
    /// The hole spacing kept from end A (rails, racks).
    pub pitch: Option<Pitch>,
    /// A profile's outer size.
    pub section: Option<Section>,
    pub slot: Option<SlotMeta>,
    pub mass_per_metre: Option<MetaValue>,
    pub frames: Vec<FrameMeta>,
    pub connector: Option<ConnectorMeta>,
    pub panel: Option<PanelMeta>,
    pub linear: Option<LinearMeta>,
    // Timber construction (mitcad#478).
    /// `timber` for a timber member; empty for other parts.
    pub kind: String,
    /// A member's nominal section (its actual one is `section`).
    pub nominal: Option<Section>,
    pub material: Option<MaterialMeta>,
    /// `standard` or `less common`.
    pub availability: Option<String>,
    /// A wood screw's or nail's sizes.
    pub wood: Option<WoodMeta>,
    /// A profiled board's section (mitcad#477).
    pub board: Option<BoardMeta>,
    /// A section of typed sizes (mitcad#1328: a steel tube of any size
    /// within its options' limits): the source design's parameter whose
    /// value is the section's area in mm². The cut list's mass is that
    /// area in the part's combination times the density and the length.
    pub area_parameter: Option<String>,
    // Ways of joining profiles (mitcad#7472).
    /// The supplier's machining codes for a profile's ends.
    pub machining_codes: Vec<MachiningCode>,
}

impl BuildMeta {
    /// The metadata of a source's `build` block.
    pub fn read(build: &Value) -> Result<Self, String> {
        serde_json::from_value(build.clone()).map_err(|e| format!("its build block: {e}"))
    }

    /// The metadata of a part made in a configuration row (mitcad#478):
    /// the block's `rows` entry of that row (the default row's when None)
    /// deep-merged over the block (objects key by key, other values
    /// replace).
    pub fn read_row(build: &Value, row: Option<&str>) -> Result<Self, String> {
        Self::read(&merged_row(build, row))
    }

    /// Whether the part is a timber member.
    pub fn is_timber(&self) -> bool {
        self.kind.eq_ignore_ascii_case("timber")
    }

    /// A member's actual section, width (along X) and height (along Y),
    /// mm.
    pub fn section_size(&self) -> Option<[f64; 2]> {
        section_values(self.section.as_ref()?)
    }

    /// A member's nominal section, mm.
    pub fn nominal_size(&self) -> Option<[f64; 2]> {
        section_values(self.nominal.as_ref()?)
    }

    /// A member's nominal section's name as it is sold (`2x4`, mitcad#3210:
    /// lumber of nominal inch sizes); None when the nominal is a size in
    /// millimetres only.
    pub fn nominal_name(&self) -> Option<String> {
        self.nominal
            .as_ref()?
            .name
            .as_ref()?
            .as_str()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
    }

    /// The material's density, kg/m3.
    pub fn density(&self) -> Option<f64> {
        self.material
            .as_ref()?
            .density
            .as_ref()?
            .millimetres()
            .filter(|d| *d > 0.0)
    }

    /// A member's section area, mm²: a profiled board's own (mitcad#477),
    /// else the actual width times the thickness.
    pub fn section_area(&self) -> Option<f64> {
        if let Some(area) = self
            .board
            .as_ref()
            .and_then(|b| b.area.as_ref())
            .and_then(MetaValue::millimetres)
            .filter(|a| a.is_finite() && *a > 0.0)
        {
            return Some(area);
        }
        self.section_size().map(|[w, t]| w * t)
    }

    /// The width a profiled board covers, mm (mitcad#477): its `cover`,
    /// else its actual width; None for a part that is no profiled board.
    pub fn cover_width(&self) -> Option<f64> {
        let board = self.board.as_ref()?;
        board
            .cover
            .as_ref()
            .and_then(MetaValue::millimetres)
            .filter(|c| *c > 0.0)
            .or_else(|| self.section_size().map(|[w, _]| w))
    }

    /// A board laid edge to edge in a row (tongue and groove, shiplap,
    /// feather-edge, mitcad#477): its cover width, the step of a row;
    /// None for one laid with a gap (a deck board, a plain board).
    pub fn joined_cover(&self) -> Option<f64> {
        self.board
            .as_ref()
            .filter(|b| b.is_joined())
            .and_then(|_| self.cover_width())
    }
}

/// A profiled board's section (mitcad#477; `docs/libraries.md`, "Timber
/// parts"): its profile, the width it covers, its area and the sizes of
/// its joint.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct BoardMeta {
    /// `tongue_and_groove`, `shiplap`, `feather_edge` or `deck`.
    pub profile: String,
    /// The width it covers in a row (the visible width).
    pub cover: Option<MetaValue>,
    /// The section's area, mm².
    pub area: Option<MetaValue>,
    /// A tongue and groove's tongue: `{length, thickness}`.
    pub tongue: Option<TongueMeta>,
    /// A shiplap's or feather-edge board's overlap.
    pub overlap: Option<MetaValue>,
    /// A deck board's edge radius.
    pub edge_radius: Option<MetaValue>,
    /// The grooves of a grooved face (0: smooth).
    pub grooves: Option<f64>,
}

/// A tongue's size.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct TongueMeta {
    pub length: Option<MetaValue>,
    pub thickness: Option<MetaValue>,
}

impl BoardMeta {
    /// Whether boards of this profile are laid edge to edge, each joining
    /// the next (tongue and groove, shiplap, feather-edge).
    pub fn is_joined(&self) -> bool {
        matches!(
            self.profile.as_str(),
            "tongue_and_groove" | "shiplap" | "feather_edge"
        )
    }

    /// The profile for people: `tongue and groove`.
    pub fn profile_text(&self) -> String {
        self.profile.replace('_', " ")
    }
}

/// A section's width and height in millimetres.
fn section_values(section: &Section) -> Option<[f64; 2]> {
    Some([
        section.width.as_ref()?.millimetres()?,
        section.height.as_ref()?.millimetres()?,
    ])
}

/// A build block with its row's entry of `rows` merged over it: the row
/// named, else the default row (the block itself).
pub fn merged_row(build: &Value, row: Option<&str>) -> Value {
    let mut out = build.clone();
    let overlay = row.and_then(|r| build.get("rows")?.get(r)).cloned();
    if let Some(map) = out.as_object_mut() {
        map.remove("rows");
    }
    if let Some(overlay) = overlay {
        deep_merge(&mut out, &overlay);
    }
    out
}

fn deep_merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in b {
                match a.get_mut(key) {
                    Some(existing) => deep_merge(existing, value),
                    None => {
                        a.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (into, from) => *into = from.clone(),
    }
}

/// A material: a timber member's species, finish, grade, density and
/// moisture, or a product (a sheet, a metal part) and its density.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialMeta {
    pub species: String,
    /// `sawn`, `planed` or `dimensioned`.
    pub finish: String,
    pub grade: String,
    /// kg/m3.
    pub density: Option<MetaValue>,
    /// %.
    pub moisture: Option<MetaValue>,
    pub product: String,
}

/// A wood screw's or nail's sizes (its row's).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct WoodMeta {
    /// `screw` or `nail`.
    pub kind: String,
    pub diameter: Option<MetaValue>,
    pub length: Option<MetaValue>,
    pub head: Option<MetaValue>,
    /// `head_top`, `head_underside`, or the name of a seat mount frame.
    pub seat: Option<String>,
}

impl WoodMeta {
    pub fn diameter_mm(&self) -> Option<f64> {
        self.diameter.as_ref()?.millimetres()
    }

    pub fn length_mm(&self) -> Option<f64> {
        self.length.as_ref()?.millimetres()
    }
}

/// What an outer connector (a bracket, a hanger, a post base) fits.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct FitMeta {
    /// `angle`, `hanger` or `post_base`.
    pub kind: String,
    /// The carried member's section, either way round.
    pub section: Option<Vec<MetaValue>>,
    /// The range of the carried member's smaller section dimension.
    pub width: Option<Vec<MetaValue>>,
}

impl BuildMeta {
    /// The frame of this name, if the part lists it.
    pub fn frame(&self, name: &str) -> Option<&FrameMeta> {
        self.frames.iter().find(|f| f.name == name)
    }

    /// The part's mass per metre in kilograms, if it has one.
    pub fn kilograms_per_metre(&self) -> Option<f64> {
        self.mass_per_metre.as_ref().and_then(MetaValue::kilograms)
    }

    /// Whether a part that lists `systems` fits a profile of `system`
    /// (one without a list fits any).
    pub fn fits(&self, system: Option<&System>) -> bool {
        if self.systems.is_empty() {
            return true;
        }
        match system {
            Some(system) => self.systems.iter().any(|s| s.fits(system)),
            None => false,
        }
    }

    /// The slot's depth less the clearance a panel leaves in it.
    pub fn slot_depth(&self) -> f64 {
        self.slot
            .as_ref()
            .and_then(|s| s.depth.as_ref())
            .and_then(MetaValue::millimetres)
            .unwrap_or(0.0)
    }
}

/// A value of the metadata: a number of millimetres, or a text with its
/// unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetaValue {
    Number(f64),
    Text(String),
}

impl MetaValue {
    /// The value in millimetres (a length); None for a text that is not
    /// one.
    pub fn millimetres(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Text(text) => crate::expr::evaluate(
                text,
                &(),
                &crate::parameters::default_context(),
                crate::expr::Unit::MM,
            )
            .ok()
            .map(|q| q.value),
        }
    }

    /// A mass in kilograms: a number is kilograms, a text `0.9 kg` or
    /// `900 g`.
    pub fn kilograms(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Text(text) => {
                let text = text.trim();
                let split = text.find(|c: char| c.is_alphabetic()).unwrap_or(text.len());
                let number: f64 = text[..split].trim().replace(',', ".").parse().ok()?;
                match text[split..].trim() {
                    "" | "kg" => Some(number),
                    "g" => Some(number / 1000.0),
                    "t" => Some(number * 1000.0),
                    _ => None,
                }
            }
        }
    }

    /// The text of the value as an expression (`30 mm`, a parameter
    /// name).
    pub fn text(&self) -> String {
        match self {
            Self::Number(value) => format!("{value} mm"),
            Self::Text(text) => text.clone(),
        }
    }
}

/// A slot system: the type (`I`, `B`), the slot width (mm) and the
/// series (the grid, mm).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct System {
    #[serde(rename = "type")]
    pub kind: String,
    pub slot: Option<f64>,
    pub grid: Option<f64>,
}

impl System {
    /// Whether a part made for this system fits a profile of `profile`:
    /// the same type and slot, and the same grid when this one names it.
    pub fn fits(&self, profile: &System) -> bool {
        let same = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            (None, _) => true,
            (Some(_), None) => false,
        };
        self.kind.eq_ignore_ascii_case(&profile.kind)
            && same(self.slot, profile.slot)
            && same(self.grid, profile.grid)
    }

    /// `B8` (`B8/30` with the grid), for messages and answers.
    pub fn label(&self) -> String {
        let number = |v: f64| {
            if v.fract() == 0.0 {
                format!("{v:.0}")
            } else {
                format!("{v}")
            }
        };
        let mut text = self.kind.clone();
        if let Some(slot) = self.slot {
            text.push_str(&number(slot));
        }
        if let Some(grid) = self.grid {
            text.push('/');
            text.push_str(&number(grid));
        }
        text
    }
}

/// A cut-to-length part's length: the source's parameter, its limits and
/// the stock lengths it is sold in.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LengthMeta {
    pub parameter: String,
    pub min: Option<MetaValue>,
    pub max: Option<MetaValue>,
    pub stock: Vec<MetaValue>,
    /// The length the design has, when the library says.
    pub default: Option<MetaValue>,
}

impl LengthMeta {
    /// Why a length is outside the limits, if it is.
    pub fn outside(&self, length: f64) -> Option<String> {
        if !length.is_finite() || length <= 0.0 {
            return Some(format!(
                "the length must be greater than zero, got {length} mm"
            ));
        }
        if let Some(min) = self.min.as_ref().and_then(MetaValue::millimetres)
            && length < min - 1e-9
        {
            return Some(format!(
                "the length {} mm is shorter than the part's shortest, {} mm",
                round(length),
                round(min)
            ));
        }
        if let Some(max) = self.max.as_ref().and_then(MetaValue::millimetres)
            && length > max + 1e-9
        {
            return Some(format!(
                "the length {} mm is longer than the part's longest, {} mm",
                round(length),
                round(max)
            ));
        }
        None
    }

    /// The stock lengths in millimetres, longest first.
    pub fn stock_lengths(&self) -> Vec<f64> {
        let mut out: Vec<f64> = self
            .stock
            .iter()
            .filter_map(MetaValue::millimetres)
            .filter(|l| *l > 0.0)
            .collect();
        out.sort_by(|a, b| b.total_cmp(a));
        out
    }
}

/// A number for messages: at most three decimals, no trailing zeros.
#[doc(hidden)]
pub fn round(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pitch {
    pub distance: Option<MetaValue>,
    pub first: Option<MetaValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Section {
    pub width: Option<MetaValue>,
    pub height: Option<MetaValue>,
    /// A nominal section's name as it is sold (`2x4`, mitcad#3210), when
    /// it is no size in millimetres; any other value is left out.
    pub name: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SlotMeta {
    pub depth: Option<MetaValue>,
    pub opening: Option<MetaValue>,
    pub inner_width: Option<MetaValue>,
    /// How thick the slot's lips are, from the side to where it widens
    /// (mitcad#7472); measured on the profile when left out.
    pub lip: Option<MetaValue>,
}

/// A mount frame the part lists: a `mount:<name>` joint origin of its
/// design.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct FrameMeta {
    pub name: String,
    /// `end`, `slot`, `bore`, `face`, `rail`, `shaft`, `hole`.
    pub kind: String,
    /// What may mate there; anything that fits the system when empty.
    pub accepts: Vec<BuildRole>,
    pub diameter: Option<MetaValue>,
    /// An elongated hole's length, along the frame's x (mitcad#3655); None
    /// for a round one.
    pub length: Option<MetaValue>,
}

impl FrameMeta {
    pub fn accepts(&self, role: BuildRole) -> bool {
        self.accepts.is_empty() || self.accepts.contains(&role)
    }
}

/// A library part named by a connector (a nut, a screw, a panel's clamp).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PartRef {
    pub library: String,
    pub url: String,
    pub rev: String,
    pub component: String,
    pub config: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ConnectorMeta {
    /// `L`, `T`, `cross`, `inline`, `surface`.
    pub junctions: Vec<String>,
    /// `inner_corner`, `outer`, `end`, `through`.
    pub space: String,
    pub mates: Vec<Mate>,
    pub fasteners: Vec<FastenerMeta>,
    pub machining: Vec<Machining>,
    /// The room an inner-corner connector takes.
    pub envelope: Option<Envelope>,
    /// `outer` for a bracket, hanger or post base (mitcad#478).
    pub placement: String,
    pub fit: Option<FitMeta>,
}

impl ConnectorMeta {
    pub fn is_outer(&self) -> bool {
        self.placement == "outer"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Envelope {
    pub x: Option<MetaValue>,
    pub y: Option<MetaValue>,
    pub z: Option<MetaValue>,
}

/// Which frame of the connector mates with which frame kind of the
/// junction's profiles.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Mate {
    pub frame: String,
    pub to: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct FastenerMeta {
    pub frame: String,
    pub nut: Option<PartRef>,
    pub screw: Option<PartRef>,
    pub washer: Option<PartRef>,
    // Wood fasteners of an outer connector (mitcad#478).
    pub nail: Option<PartRef>,
    /// The connector's hole frames, one fastener each.
    pub frames: Vec<String>,
    pub count: Option<u32>,
    /// The member they are driven into: `a` or `b`.
    pub on: String,
    // A connection's screw along the profile's axis (mitcad#7472).
    /// What its head bears on: `lip` (the inside of profile b's slot lips)
    /// or `far` (the floor of the slot on b's far side); empty for a
    /// fastener on a connector's frame.
    pub seat: String,
    /// From there to the head's underside, away from profile a (a
    /// connector's plate between them).
    pub under: Option<MetaValue>,
}

/// What a connector needs cut into a profile.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Machining {
    /// `a` (the profile whose end meets) or `b`.
    pub on: String,
    /// `end` or `slot`; a connection's also `side` (across profile a, from
    /// one of its sides) and `far` (into b from its far side, mitcad#7472).
    pub frame: String,
    /// A hole across profile a: `along` profile b (the default) or
    /// `across` it, turned 90 degrees (mitcad#7472).
    pub turn: String,
    /// A hole across profile a: its axis's distance from where the
    /// connection's body bears in b's slot, instead of the hole's
    /// `from_end`: the distance from the end is this less b's slot lips
    /// (mitcad#7472).
    pub from_seat: Option<MetaValue>,
    pub hole: HoleMeta,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct HoleMeta {
    pub diameter: Option<MetaValue>,
    pub depth: Option<MetaValue>,
    pub thread: Option<String>,
    // A connection's holes (mitcad#7472).
    /// A counterbore or a countersink at its mouth; None: simple.
    pub kind: Option<HoleMouth>,
    /// The distance of a hole across profile a from its end.
    pub from_end: Option<MetaValue>,
    /// How far a hole across profile a goes past the core's axis, instead
    /// of `depth`: a barrel's length does not follow the profile's width.
    pub past_core: Option<MetaValue>,
    /// Across the whole profile, whatever `depth` says.
    pub through: bool,
}

/// A hole's mouth: `{"type": "counterbore", "diameter", "depth"}` or
/// `{"type": "countersink", "diameter", "angle"}` (mitcad#7472).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HoleMouth {
    #[serde(rename = "type")]
    pub kind: String,
    pub diameter: Option<MetaValue>,
    /// A counterbore's; the depth of the slot it goes through when left out.
    pub depth: Option<MetaValue>,
    /// A countersink's full angle in degrees; 90 when left out.
    pub angle: Option<f64>,
}

/// A supplier's machining code for a profile's end (mitcad#7472): ordered
/// by its name when the end's holes are exactly these.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachiningCode {
    /// As the supplier writes it (`D5,5+D5,5V`).
    pub code: String,
    /// What it means, for people.
    pub name: String,
    pub holes: Vec<CodeHole>,
    /// The end's connector comes mounted.
    pub mounted: bool,
    /// The connection (its id) a mounted code comes with; any when empty.
    pub connection: String,
}

/// One hole of a machining code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeHole {
    /// `end` (into the end) or `side` (across the profile).
    pub at: String,
    pub diameter: Option<MetaValue>,
    pub thread: Option<String>,
    /// `counterbore` or `countersink`; empty: simple.
    pub kind: String,
    /// Across the whole profile.
    pub through: Option<bool>,
    /// A side hole's distance from the end; one without it stands for no
    /// hole.
    pub from_end: Option<MetaValue>,
    /// The axis of the section a side hole runs along: `x` or `y`; either
    /// when empty.
    pub axis: String,
}

/// A way of joining two profiles that a library lists
/// (`docs/libraries.md`, "Connections"; mitcad#7472).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ConnectionMeta {
    pub id: String,
    pub name: String,
    pub systems: Vec<System>,
    /// The only profiles it fits, by their component ids; any when empty.
    pub only: Vec<String>,
    /// Profiles it does not fit.
    pub not: Vec<String>,
    pub junctions: Vec<String>,
    pub space: String,
    /// The connector's body; None for a screw alone.
    pub part: Option<PartRef>,
    /// The body's frame it is held by: its origin lies on profile a's bore
    /// axis, where the body bears (`bears_on`).
    pub frame: String,
    /// The body's frame whose z goes into profile b's slot and x along it.
    pub along: String,
    /// What the origin of `frame` lies on: `lip` (the inside of b's slot
    /// lips, the default) or `end` (profile a's end).
    pub bears_on: String,
    pub screws: Vec<FastenerMeta>,
    pub machining: Vec<Machining>,
    pub supplier: String,
    /// Sold mounted in the profile too.
    pub mountable: bool,
    /// Where its sizes come from.
    pub source: String,
}

impl ConnectionMeta {
    /// Reads a library's connection.
    pub fn read(value: &Value) -> Result<Self, String> {
        serde_json::from_value(value.clone()).map_err(|e| format!("the connection: {e}"))
    }

    /// Whether it fits a profile of `system` whose component is `id`.
    pub fn fits(&self, system: Option<&System>, id: &str) -> bool {
        (self.only.is_empty() || self.only.iter().any(|o| o == id))
            && !self.not.iter().any(|n| n == id)
            && system.is_some_and(|s| self.systems.iter().any(|c| c.fits(s)))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PanelMeta {
    /// `slot` or `surface`.
    pub mount: String,
    /// A value, or the source's parameter that sets it.
    pub thickness: Option<MetaValue>,
    /// The parameters that size it; none for a fixed width or height.
    pub width: Option<String>,
    pub height: Option<String>,
    /// Left in the slot's depth, 0.5 mm when left out.
    pub clearance: Option<MetaValue>,
    pub clamp: Option<PartRef>,
}

impl PanelMeta {
    pub fn clearance(&self) -> f64 {
        self.clearance
            .as_ref()
            .and_then(MetaValue::millimetres)
            .unwrap_or(0.5)
    }

    pub fn on_surface(&self) -> bool {
        self.mount == "surface"
    }

    /// A sheet laid on a member's face (mitcad#478).
    pub fn on_face(&self) -> bool {
        self.mount == "face"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LinearMeta {
    /// `rail`, `carriage`, `shaft`, `bearing`, ...
    pub kind: String,
    pub mate: Option<LinearMate>,
    /// What parts that go together share (a carriage and its rail: `HGW15`).
    pub size: Option<MetaValue>,
}

/// Whether two linear parts' sizes match: the same length, or the same
/// text without case; a part without a size fits any.
pub fn same_size(a: Option<&MetaValue>, b: Option<&MetaValue>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return true;
    };
    match (a.millimetres(), b.millimetres()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a.text().trim().eq_ignore_ascii_case(b.text().trim()),
    }
}

/// How a part moves on another: its frame, the frame kind of the other
/// part, the joint kind and its axis.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LinearMate {
    pub frame: String,
    pub on: String,
    pub joint: String,
    pub axis: String,
}
