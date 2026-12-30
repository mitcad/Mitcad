// SPDX-License-Identifier: MIT
//! Connectors at junctions (`build_connect`), panels in a frame
//! (`build_panel`) and removing BUILD parts (`build_remove`).
//!
//! A connector is placed with its first mate's frame on profile `a` (the
//! one whose end meets), on a's side that faces into the frame, at the
//! distance from b's face its second mate's frame lies at, so its other
//! arm lies on profile `b`; its fasteners (nut, screw, washer) go on their
//! frames, a nut into the slot, and the holes it needs are
//! cut into the profiles' derived components. A panel in a frame is sized
//! to the room between the profiles around the picked inner face plus the
//! slots' depth less the clearance (bound lengths keep it so), or keeps a
//! fixed width and says whether it fits; a panel on an outer face lies on
//! it, sized to the outer sides of the frame around it (bound lengths
//! through the profiles keep it so), with its clamps in the picked slot.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use serde::Deserialize;
use serde_json::json;

use crate::clearance::{self, Aside, FastenerClash};
use crate::geometry::{
    V3, add, box_along, dot, inverse, moved_box, norm, parts, scale, sub, unit, x_axis, z_axis,
};
use crate::junctions::Junction;
use crate::parts::{PartInfo, source_state};
use crate::place::{
    PartInput, PlaceAt, Placed, SourceUse, add_bound, add_feature, bounds_of, current_bounds,
    detach, refuse, value_in,
};
use crate::prelude::*;
use crate::{
    BuildItem, BuildMeta, BuildRecord, BuildRole, ConnectorMeta, FastenerMeta, LibrarySourceDef,
    MetaValue, PartRef,
};
use mitcad_model::expr::Unit;
use mitcad_model::features::bound_length::{BoundMode, BoundTo, RayDirection};
use mitcad_model::features::derived_part::{CutBack, DerivedPartDef, Ends};
use mitcad_model::features::extrude::Operation;
use mitcad_model::features::{
    FeatureDef, FrameOverride, GeomRef, JointDef, JointOrigin, OccurrencePath, ValueInput,
};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::features::evaluate_source;
use mitcad_model::joints::{JointKind, Motion, SlideAxis};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::library::LibraryRequest;
use mitcad_model::part_options::PartValue;
use mitcad_model::standards_region::StandardsRegion;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// The fields of `build_connect`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectInput {
    /// A junction (`build_junctions`' id); a post base names `end` instead.
    #[serde(default)]
    pub junction: String,
    /// The connector or wood fastener; left out with `joint`.
    #[serde(default)]
    pub part: PartInput,
    #[serde(default = "yes")]
    pub fasteners: bool,
    #[serde(default = "yes")]
    pub machining: bool,
    #[serde(default)]
    pub name: Option<String>,
    // Timber construction (mitcad#478).
    /// How many screws or nails (default 2).
    #[serde(default)]
    pub count: Option<u32>,
    /// An angle bracket's side of member a: `x+`, `x-`, `y+`, `y-`.
    #[serde(default)]
    pub side: Option<String>,
    /// A post base's member end.
    #[serde(default)]
    pub end: Option<crate::wood::EndInput>,
    /// Joinery instead of a part.
    #[serde(default)]
    pub joint: Option<crate::joinery::JointInput>,
    // A slot connector's side and slot (mitcad#3654).
    /// Its legs swapped between the two profiles, from where the default
    /// rule puts them (`plan_connect_by`).
    #[serde(default)]
    pub flip: bool,
    /// On a side of profile a with two or more slots: which slot (counted
    /// from 1 by the slot frames' numbers), or each slot (one connector per
    /// slot); left out, the default rule's.
    #[serde(default)]
    pub slot: Option<SlotChoice>,
    // The room between fasteners (mitcad#3655).
    /// What its fasteners keep clear of beside the design's: no field of
    /// the command, set where connectors are planned together or anew.
    #[serde(skip)]
    pub aside: Aside,
    // Ways of joining two profiles (mitcad#7472, `connection.rs`).
    /// A library's connection instead of `part`: its parts and its holes in
    /// both profiles.
    #[serde(default)]
    pub connection: Option<crate::ConnectionInput>,
    /// More junctions connected the same way, in one undo step.
    #[serde(default)]
    pub junctions: Vec<String>,
    /// What connects the profiles there now goes first.
    #[serde(default)]
    pub replace: bool,
    /// Only takes what connects them away.
    #[serde(default)]
    pub disconnect: bool,
}

/// Which slot of a side a connector goes on (mitcad#3654): `build_connect`'s
/// `slot`, a number from 1 or `each`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotChoice {
    /// The slot of this number on the side, counted from 1 as the slot
    /// frames are numbered (`slot_x+_1`, `slot_x+_2`, … `slot_x+_10`).
    Number(u32),
    /// Every slot of the side: one connector on each.
    Each,
}

impl<'de> Deserialize<'de> for SlotChoice {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Number(u64),
            Text(String),
        }
        let number = |n: u64| -> Result<SlotChoice, D::Error> {
            u32::try_from(n)
                .ok()
                .filter(|n| *n >= 1)
                .map(SlotChoice::Number)
                .ok_or_else(|| {
                    serde::de::Error::custom(format!("slot {n}: slots are counted from 1"))
                })
        };
        match Raw::deserialize(deserializer)? {
            Raw::Number(n) => number(n),
            Raw::Text(text) if text == "each" => Ok(SlotChoice::Each),
            Raw::Text(text) => match text.trim().parse::<u64>() {
                Ok(n) => number(n),
                Err(_) => Err(serde::de::Error::custom(format!(
                    "slot {text}: a number from 1, or each"
                ))),
            },
        }
    }
}

/// A slot frame's number: the digits after its name's last `_`
/// (`slot_x+_10` is 10), so that slots are counted by number and not by
/// name (mitcad#3654: `_10` sorts before `_2`); None for a name without.
pub(crate) fn slot_number(name: &str) -> Option<u32> {
    name.rsplit_once('_').and_then(|(_, n)| n.parse().ok())
}

/// A direction made to point the canonical way (mitcad#3654): towards +Z,
/// else +Y, else +X, so that a default does not depend on which way round a
/// frame's axis happens to lie.
fn canonical(v: V3) -> V3 {
    for i in [2, 1, 0] {
        if v[i].abs() > 1e-6 {
            return if v[i] < 0.0 { scale(v, -1.0) } else { v };
        }
    }
    v
}

/// How far a connector's centre must lie off another for its default side
/// to tell them apart (mitcad#3654), millimetres.
const LEAN: f64 = 1e-3;

/// The centre of a part's bodies in its own coordinates (mitcad#3654): of
/// their volumes when the kernel measures them, else of their box.
fn body_centre<K: Kernel>(doc: &Document<K>, bodies: &[K::Shape]) -> Option<V3> {
    let mut volume = 0.0;
    let mut moment = [0.0; 3];
    let mut measured = !bodies.is_empty();
    for body in bodies {
        match doc.kernel().mass_properties(body) {
            Ok(m) if m.volume.is_finite() && m.volume.abs() > 1e-12 => {
                volume += m.volume.abs();
                moment = add(moment, scale(m.center, m.volume.abs()));
            }
            _ => {
                measured = false;
                break;
            }
        }
    }
    if measured && volume > 0.0 {
        return Some(scale(moment, 1.0 / volume));
    }
    bounds_of(doc.kernel(), bodies).map(|b| [0, 1, 2].map(|i| (b.min[i] + b.max[i]) / 2.0))
}

/// Where a connector seats with a given mate on profile a's frame: the
/// first mate's frame, the slide's value and its millimetres along the
/// frame, the turn about it and the connector's placement in the BUILD
/// host's coordinates.
struct Seated {
    own: String,
    value: ValueInput,
    tx: f64,
    angle: f64,
    placement: Transform,
}

fn yes() -> bool {
    true
}

/// The fields of `build_panel`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelInput {
    pub at: PlaceAt,
    pub part: PartInput,
    #[serde(default)]
    pub thickness: Option<ValueInput>,
    #[serde(default)]
    pub parameters: BTreeMap<String, ValueInput>,
    #[serde(default)]
    pub name: Option<String>,
    /// A sheet on a face (mitcad#478): more faces it covers.
    #[serde(default)]
    pub faces: Vec<crate::BindInput>,
}

/// What `build_remove` removed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoveResult {
    pub components: Vec<ComponentUid>,
    pub features: Vec<FeatureUid>,
    /// Bound lengths of other parts that ended on it, detached first.
    pub detached: Vec<FeatureUid>,
    /// The components placed on it that stay where they are, freed of it
    /// (mitcad#1811).
    pub freed: Vec<ComponentUid>,
    /// What happened to them, in words, one information each, the
    /// occurrence its place.
    pub notices: Vec<mitcad_model::notice::Notice>,
}

/// A part made from a source and placed by a joint: what connectors,
/// fasteners and panels add.
#[derive(Debug, Clone)]
pub struct Piece {
    pub source: SourceUse,
    pub values: BTreeMap<String, ValueInput>,
    pub name: String,
    /// The joint: its kind and axis, the piece's frame (a mount, or its
    /// design's origin when None), the other side, the flip, the angle and
    /// a slide.
    pub kind: JointKind,
    pub slide: SlideAxis,
    pub own: Option<String>,
    pub own_override: Option<FrameOverride>,
    pub b: JointOrigin,
    pub flip: bool,
    pub angle: f64,
    pub slide_value: Option<(Motion, ValueInput)>,
    pub record: BuildRecord,
}

/// Holes a connector or a part's own ends need: the profile, its frame and
/// the hole, as a hole feature's definition.
#[derive(Debug, Clone)]
pub struct Hole {
    pub component: ComponentUid,
    pub def: serde_json::Value,
}

/// The rule a connector is placed by (mitcad#1115).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectRule {
    /// Before mitcad#1115: on a's side facing b's own axis at every junction
    /// on b's side, from a's end; a nut flipped, a screw's head on the
    /// profile's face. A connector or fastener without `rule` in its record
    /// was placed so.
    First,
    /// Inside the frame at every corner, seated on b's face; a nut into the
    /// slot, a screw's head on the connector's wall.
    Current,
}

/// The `rule` in the record of a connector or fastener placed by the
/// current rule ([`ConnectRule::Current`]).
pub const CONNECT_RULE: u32 = 2;

/// A connector planned: the piece, its fasteners, its holes and where it
/// goes in the BUILD host's coordinates.
#[derive(Debug, Clone)]
pub struct ConnectPlan {
    pub connector: Piece,
    pub fasteners: Vec<Piece>,
    pub holes: Vec<Hole>,
    pub placement: Transform,
    /// The fasteners' frames there.
    pub fastener_frames: Vec<(String, Transform)>,
    pub warnings: Vec<String>,
    pub designation: String,
    pub junction: Junction,
    // Its side and slot (mitcad#3654).
    /// Its second mate on profile a and its first on b: the default
    /// rule's side, turned by `flip`.
    pub flipped: bool,
    /// Whether it can flip: its two mates go on the same kind of frame.
    pub flips: bool,
    /// The slot of a's side it is on, counted from 1 by number, and how
    /// many slots (frames of its mate's kind) that side has.
    pub slot: u32,
    pub slots: u32,
    /// The slot frame of a it is on.
    pub slot_frame: String,
    /// The direction across the slot its body leans to (a side wall's
    /// edge), in the design's coordinates; None when it is even.
    pub leans: Option<V3>,
    // The room between its fasteners (mitcad#3655).
    /// The fasteners no move along their holes keeps clear.
    pub clashes: Vec<FastenerClash>,
    /// What its fasteners fill, for connectors planned with it.
    pub(crate) solids: Vec<clearance::Item>,
}

/// A panel planned.
#[derive(Debug, Clone)]
pub struct PanelPlan {
    pub panel: Piece,
    pub bounds: Vec<PanelBound>,
    pub clamps: Vec<Piece>,
    pub fits: bool,
    pub reason: String,
    pub width: f64,
    pub height: f64,
    pub placement: Transform,
    pub warnings: Vec<String>,
    pub designation: String,
}

/// A bound length that sizes a panel: the parameter, the ray and its
/// target.
#[derive(Debug, Clone)]
pub struct PanelBound {
    pub parameter: String,
    pub from: JointOrigin,
    pub to: BoundTo,
    pub mode: BoundMode,
    pub add: f64,
    pub first: f64,
}

/// The joint origin of a part's frame in the BUILD host.
fn origin_of(path: &[OccurrenceUid], part: FeatureUid, name: &str) -> JointOrigin {
    JointOrigin {
        occurrence: OccurrencePath(path.to_vec()),
        geometry: GeomRef::Mount {
            feature: part,
            name: name.to_owned(),
        },
        direction: None,
        frame_override: None,
    }
}

/// A library reference resolved against the library it came with: its
/// URL and version when it names the same library, else the library's
/// default branch. It is named by the standards of `region`, as the part it
/// comes with (mitcad#7938).
pub(crate) fn request_of(
    reference: &PartRef,
    with: &mitcad_model::library::LibraryRef,
    region: Option<StandardsRegion>,
) -> PartInput {
    let same = reference.library == with.library || reference.library.is_empty();
    PartInput {
        library: Some(if reference.library.is_empty() {
            with.library.clone()
        } else {
            reference.library.clone()
        }),
        url: if !reference.url.is_empty() {
            reference.url.clone()
        } else if same {
            with.url.clone()
        } else {
            String::new()
        },
        rev: Some(if !reference.rev.is_empty() {
            reference.rev.clone()
        } else if same {
            with.rev.clone()
        } else {
            "HEAD".to_owned()
        }),
        component: Some(reference.component.clone()),
        config: reference.config.clone(),
        source: None,
        parameters: BTreeMap::new(),
        section: None,
        standards_region: region,
    }
}

/// Makes a piece in `state`: its source (when new), component, occurrence,
/// derived part and joint; returns the component and the occurrence.
pub(crate) fn make_piece(
    state: &mut DocState,
    piece: &Piece,
    active: ComponentUid,
) -> Result<(ComponentUid, OccurrenceUid, FeatureUid), ModelError> {
    let id = if piece.source.new {
        match state.library_sources.find(
            &piece.source.def.library.library,
            &piece.source.def.library.component,
            &piece.source.def.library.rev,
        ) {
            Some(id) => id,
            None => {
                let mut def = piece.source.def.clone();
                def.id = state.library_sources.next_id();
                let id = def.id;
                state.library_sources.0.push(def);
                id
            }
        }
    } else {
        // Its rows' standards, for a source saved without them, as
        // `make_part` keeps them: the one it is named by is of them
        // (mitcad#7938).
        if piece.record.standard.is_some() {
            state.library_sources.keep(&piece.source.def);
        }
        piece.source.def.id
    };
    let name = state.free_component_name(&piece.name);
    let made = state.assembly.create(Some(&name), None);
    let occurrence = state.assembly.place(made, active, Transform::IDENTITY);
    let part = add_feature(
        state,
        FeatureDef::DerivedPart(DerivedPartDef {
            source: id,
            config: piece.source.config.clone(),
            parameters: piece.values.clone(),
            ends: Ends { a: None, b: None },
            operation: Operation::NewBody,
            cuts: Vec::new(),
            cut_back: CutBack::none(),
            bodies: Vec::new(),
            modeled_threads: false,
        }),
        made,
    )?;
    crate::parts::inherit_appearance(state, part, &piece.source.def);
    let mut position = BTreeMap::new();
    if let Some((motion, value)) = &piece.slide_value {
        position.insert(*motion, value.clone());
    }
    let own = match &piece.own {
        Some(name) => GeomRef::Mount {
            feature: part,
            name: name.clone(),
        },
        None => GeomRef::Origin(mitcad_model::datum::OriginDatum::Xy),
    };
    let joint = add_feature(
        state,
        FeatureDef::Joint(JointDef {
            kind: piece.kind,
            slide_axis: piece.slide,
            a: JointOrigin {
                occurrence: OccurrencePath(vec![occurrence]),
                geometry: own,
                direction: None,
                frame_override: piece.own_override,
            },
            b: piece.b.clone(),
            x_offset: None,
            y_offset: None,
            offset: None,
            angle: (piece.angle.abs() > 1e-12).then_some(ValueInput::Number(piece.angle)),
            flip: piece.flip,
            limits: BTreeMap::new(),
            position,
            start: BTreeMap::new(),
            offset_from: Default::default(),
            gap: None,
            place: None,
            aim: None,
        }),
        active,
    )?;
    let mut record = piece.record.clone();
    record.source = Some(id);
    record.part = Some(part);
    record.joint = Some(joint);
    state.assembly.component_mut(made).expect("made").build = Some(record);
    Ok((made, occurrence, part))
}

/// Makes a planned connector in `state` with its fasteners and the holes
/// `holes` (of its plan's): the component, its occurrence, its derived part
/// and what it added.
fn make_connector(
    state: &mut DocState,
    plan: &ConnectPlan,
    holes: &[Hole],
    active: ComponentUid,
) -> Result<(ComponentUid, OccurrenceUid, FeatureUid, Vec<BuildItem>), ModelError> {
    let (made, occurrence, part) = make_piece(state, &plan.connector, active)?;
    let mut adds = Vec::new();
    for fastener in &plan.fasteners {
        let mut fastener = fastener.clone();
        fastener.b.occurrence = OccurrencePath(vec![occurrence]);
        if let GeomRef::Mount { feature, .. } = &mut fastener.b.geometry {
            *feature = part;
        }
        fastener.record.added_by = Some(made);
        let (c, _, _) = make_piece(state, &fastener, active)?;
        adds.push(BuildItem::Component(c));
    }
    for hole in holes {
        let def: FeatureDef<ValueInput> = serde_json::from_value(hole.def.clone())
            .map_err(|e| refuse(format!("the connector's hole: {e}")))?;
        let uid = add_feature(state, def, hole.component)?;
        adds.push(BuildItem::Feature(uid));
    }
    if let Some(record) = state
        .assembly
        .component_mut(made)
        .and_then(|c| c.build.as_mut())
    {
        record.adds = adds.clone();
    }
    Ok((made, occurrence, part, adds))
}

/// Makes a connector's planned fasteners on its own frames, where it
/// stands (`path` from the BUILD host, `part` its derived part); returns
/// them.
fn make_fasteners(
    state: &mut DocState,
    fasteners: &[Piece],
    connector: ComponentUid,
    path: &[OccurrenceUid],
    part: FeatureUid,
    active: ComponentUid,
) -> Result<Vec<BuildItem>, ModelError> {
    let mut adds = Vec::new();
    for piece in fasteners {
        let mut piece = piece.clone();
        piece.b.occurrence = OccurrencePath(path.to_vec());
        if let GeomRef::Mount { feature, .. } = &mut piece.b.geometry {
            *feature = part;
        }
        piece.record.added_by = Some(connector);
        let (c, _, _) = make_piece(state, &piece, active)?;
        adds.push(BuildItem::Component(c));
    }
    Ok(adds)
}

/// The fasteners and holes a placed connector is given, and the warnings.
type Refit = (Vec<Piece>, Vec<Hole>, Vec<String>);

/// What puts a placed connector's fasteners into it again, planned at its
/// junction as it was placed; `gone` are those it has now, which make way.
/// The holes only when it has none of its own.
fn plan_refit<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    gone: &[ComponentUid],
) -> Result<Refit, ModelError> {
    let (Some(junction), Some(id)) = (info.record.junction.clone(), info.record.source) else {
        return Err(refuse(
            "the connector stands at no junction: its fasteners cannot be put in again",
        ));
    };
    let holes = info
        .record
        .adds
        .iter()
        .any(|item| matches!(item, BuildItem::Feature(_)));
    let mut input = ConnectInput {
        junction,
        part: PartInput {
            source: Some(id),
            config: info.def.as_ref().and_then(|d| d.config.clone()),
            standards_region: info.record.standards_region(),
            ..PartInput::default()
        },
        fasteners: true,
        machining: !holes,
        aside: Aside {
            gone: gone.iter().copied().collect(),
            beside: Vec::new(),
        },
        ..ConnectInput::default()
    };
    if !doc.is_wood_connect(&input) {
        input.flip = info.record.connector_flip;
        input.slot = info.record.connector_slot.map(SlotChoice::Number);
        let plan = doc.plan_connect(&input)?;
        return Ok((plan.fasteners, plan.holes, plan.warnings));
    }
    // Timber: an angle bracket's record does not name its side; the one it
    // stands on, for the warnings (its fasteners are on its own frames
    // either way).
    let at = world_of(doc, info);
    let host = doc.host_placement();
    let stands = |plan: &crate::wood::WoodPlan| {
        plan.placement
            .as_ref()
            .is_some_and(|p| same_place(&at, &host.after(p)))
    };
    let mut plan = doc.plan_wood(&input)?;
    if !stands(&plan) {
        for side in ["x+", "x-", "y+", "y-"] {
            input.side = Some(side.to_owned());
            let other = doc.plan_wood(&input)?;
            if stands(&other) {
                plan = other;
                break;
            }
        }
    }
    Ok((plan.on_lead, Vec::new(), plan.warnings))
}

/// `build_edit` of a connector's `fasteners` (mitcad#6316): put into it
/// anew where it stands, those it has replaced, or taken off. The connector
/// itself stays as it is, with its source, side, slot and holes: removed and
/// connected again, a source nothing else uses would have gone with it.
/// Returns what changed and the warnings.
pub(crate) fn refasten<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
    input: &crate::place::EditInput,
    on: bool,
) -> Result<(Vec<String>, Vec<String>), ModelError> {
    let Some(info) = doc
        .part_info(component)
        .filter(|i| i.record.role == BuildRole::Connector)
    else {
        return Err(refuse(
            "the component is no connector: it brings no fasteners",
        ));
    };
    if info.record.connection.is_some() {
        return Err(refuse(
            "its screws belong to the connection: choose another connection instead",
        ));
    }
    if input.at.is_some()
        || input.rotate.is_some()
        || input.flip.is_some()
        || input.slot.is_some()
        || input.length.is_some()
        || input.ends.is_some()
        || input.tilt.is_some()
        || input.config.is_some()
        || !input.parameters.is_empty()
        || input.machining.is_some()
        || input.grade.is_some()
    {
        return Err(refuse(
            "a connector's fasteners are edited on their own: send the other fields in another build_edit",
        ));
    }
    let old: Vec<ComponentUid> = doc
        .assembly()
        .components
        .iter()
        .filter(|c| {
            c.build
                .as_ref()
                .is_some_and(|b| b.role == BuildRole::Fastener && b.added_by == Some(component))
        })
        .map(|c| c.uid)
        .collect();
    if !on && old.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let removals: Vec<RemovePlan> = old
        .iter()
        .map(|c| doc.plan_remove(*c))
        .collect::<Result<_, _>>()?;
    let (Some(part), Some(path)) = (info.part, doc.placed_in_host(component)) else {
        return Err(refuse("the connector is not placed in the BUILD host"));
    };
    let (fasteners, holes, warnings) = if on {
        plan_refit(doc, &info, &old)?
    } else {
        Refit::default()
    };
    if on && fasteners.is_empty() {
        // Those left out say why (a library that cannot be read).
        return Err(refuse(
            warnings
                .into_iter()
                .next()
                .unwrap_or_else(|| "the connector brings no fasteners".to_owned()),
        ));
    }
    let active = doc.build_host();
    doc.state().editable(active)?;
    let label = format!("Edit {}", info.name);
    doc.apply(|state| {
        for plan in &removals {
            apply_remove(state, plan)?;
        }
        let mut adds = make_fasteners(state, &fasteners, component, &path, part, active)?;
        for hole in &holes {
            let def: FeatureDef<ValueInput> = serde_json::from_value(hole.def.clone())
                .map_err(|e| refuse(format!("the connector's hole: {e}")))?;
            adds.push(BuildItem::Feature(add_feature(state, def, hole.component)?));
        }
        // Without those that are gone, also ones removed before.
        let kept: Vec<BuildItem> = info
            .record
            .adds
            .iter()
            .filter(|item| match item {
                BuildItem::Component(c) => state.assembly.exists(*c),
                BuildItem::Feature(_) => true,
            })
            .cloned()
            .collect();
        if let Some(record) = state
            .assembly
            .component_mut(component)
            .and_then(|c| c.build.as_mut())
        {
            record.adds = kept;
            record.adds.extend(adds);
        }
        Ok((label, ()))
    })?;
    Ok((vec!["fasteners".to_owned()], warnings))
}

/// A slot connector where its junction puts it now that the profiles there
/// are others (mitcad#7465): its joint and the holes it needs edited, its
/// fasteners staying on its frames. One placed by hand elsewhere than at a
/// junction, or by a timber or an outer connector's rules, stays.
pub(crate) fn place_connector_again<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
) -> Result<(), ModelError> {
    let Some(info) = doc.part_info(component) else {
        return Ok(());
    };
    let (Some(junction), Some(joint), Some(id), Some(part)) = (
        info.record.junction.clone(),
        info.record.joint,
        info.record.source,
        info.part,
    ) else {
        return Ok(());
    };
    let slot_connector =
        info.meta.wood.is_none() && info.meta.connector.as_ref().is_some_and(|c| !c.is_outer());
    if !slot_connector {
        return Ok(());
    }
    let holes: Vec<FeatureUid> = info
        .record
        .adds
        .iter()
        .filter_map(|item| match item {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        })
        .collect();
    let plan = doc.plan_connect(&ConnectInput {
        junction,
        part: PartInput {
            source: Some(id),
            config: info.config(),
            ..PartInput::default()
        },
        fasteners: false,
        machining: !holes.is_empty(),
        flip: info.record.connector_flip,
        slot: info.record.connector_slot.map(SlotChoice::Number),
        ..ConnectInput::default()
    })?;
    let mut def =
        joint_input(doc, joint).ok_or_else(|| refuse(format!("{}'s joint is gone", info.name)))?;
    let piece = &plan.connector;
    if let Some(own) = &piece.own {
        def.a.geometry = GeomRef::Mount {
            feature: part,
            name: own.clone(),
        };
    }
    def.b = piece.b.clone();
    def.flip = piece.flip;
    def.angle = (piece.angle.abs() > 1e-12).then_some(ValueInput::Number(piece.angle));
    if let Some((motion, value)) = &piece.slide_value {
        def.position.insert(*motion, value.clone());
    }
    let mut hole_defs = Vec::new();
    if holes.len() == plan.holes.len() {
        for (uid, hole) in holes.iter().zip(&plan.holes) {
            let hole_def: FeatureDef<ValueInput> = serde_json::from_value(hole.def.clone())
                .map_err(|e| refuse(format!("the connector's hole: {e}")))?;
            hole_defs.push((*uid, hole_def));
        }
    }
    let label = format!("Edit {}", info.name);
    doc.apply(|state| {
        state.edit_feature(joint, &FeatureDef::Joint(def))?;
        for (uid, hole_def) in &hole_defs {
            state.edit_feature(*uid, hole_def)?;
        }
        Ok((label, ()))
    })
}

/// The new part's evaluated frames and box in its own coordinates.
pub(crate) fn evaluated<K: Kernel>(
    doc: &Document<K>,
    source: &SourceUse,
    values: &[(String, PartValue)],
) -> Result<(BTreeMap<String, Transform>, Option<BoundingBox>), ModelError> {
    let label = source.def.label();
    let state = source_state(&source.def, source.config.as_deref(), values)
        .map_err(|e| refuse(format!("{label}: {e}")))?;
    let evaluated =
        evaluate_source(doc.kernel(), &state).map_err(|e| refuse(format!("{label}: {e}")))?;
    let bounds = bounds_of(doc.kernel(), &evaluated.bodies);
    Ok((evaluated.mounts, bounds))
}

/// A part's frames by name and its bodies, in its own coordinates.
type FramesAndBodies<S> = (BTreeMap<String, Transform>, Vec<S>);

/// The new part's evaluated frames and bodies in its own coordinates.
pub(crate) fn evaluated_bodies<K: Kernel>(
    doc: &Document<K>,
    source: &SourceUse,
    values: &[(String, PartValue)],
) -> Result<FramesAndBodies<K::Shape>, ModelError> {
    let label = source.def.label();
    let state = source_state(&source.def, source.config.as_deref(), values)
        .map_err(|e| refuse(format!("{label}: {e}")))?;
    let evaluated =
        evaluate_source(doc.kernel(), &state).map_err(|e| refuse(format!("{label}: {e}")))?;
    Ok((evaluated.mounts, evaluated.bodies))
}

/// What a piece of a connector's hardware is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hardware {
    Nut,
    Screw,
    Washer,
}

/// A piece of hardware on one of a connector's frames, read: what it is,
/// whether it is held by its `slot` frame (a nut), whether its own frame's
/// z points towards what it bears on ([`bears_along_z`]), and its box in
/// its own coordinates.
pub(crate) struct Held {
    pub(crate) kind: Hardware,
    pub(crate) in_slot: bool,
    pub(crate) along: bool,
    pub(crate) bounds: Option<BoundingBox>,
}

/// A connector's fastener as `build_upgrade` reads it: its component, its
/// joint and the joint's definition, and what it is.
type HeldJoint = (ComponentUid, FeatureUid, JointDef<ValueInput>, Held);

/// How each piece of hardware on a connector's frame `frame` (in the
/// connector's coordinates) is held there (mitcad#1115): its joint's flip
/// and its own frame's override, and whether the connector's wall was
/// found. A nut's slot frame points into the profile, as the connector's
/// frame does (docs/libraries.md, "The direction of a frame's z axis"):
/// the two agree, not flipped, so that the nut lies in the slot. A screw
/// or a washer bears on the connector's wall: its seat (a screw's head's
/// underside, a washer's face) is moved back by the wall behind the frame,
/// so that it bears on the wall's outer face, a screw also by the washer
/// under it, and its shank points into the profile (mitcad#2001). Held by
/// a mount frame whose z points that way already (a screw's `shaft` frame
/// along the shank, a washer's `hole` frame out of its bearing face), it
/// is not flipped and its frame is shifted along its +z; held by its
/// design's origin (a fastener without mount frames: z out of the head),
/// it is flipped and its frame is shifted along its -z.
pub(crate) fn holds<K: Kernel>(
    doc: &Document<K>,
    bodies: &[K::Shape],
    frame: &Transform,
    held: &[Held],
) -> (Vec<(bool, Option<FrameOverride>)>, bool) {
    let loose: Vec<&Held> = held.iter().filter(|h| !h.in_slot).collect();
    // Under the head: beside the hole, at nine tenths of the head's radius.
    let radius = loose
        .iter()
        .filter_map(|h| h.bounds)
        .map(|b| {
            [b.min[0], b.max[0], b.min[1], b.max[1]]
                .into_iter()
                .fold(0.0_f64, |r, v| r.max(v.abs()))
        })
        .fold(0.0_f64, f64::max);
    let reach = bounds_of(doc.kernel(), bodies).map_or(0.0, |b| norm(sub(b.max, b.min)));
    let wall = if loose.is_empty() {
        None
    } else {
        wall_behind(doc, bodies, frame, 0.9 * radius, reach)
    };
    let washer = loose
        .iter()
        .find(|h| h.kind == Hardware::Washer)
        .and_then(|h| h.bounds)
        .map_or(0.0, |b| b.max[2] - b.min[2]);
    let out = held
        .iter()
        .map(|h| {
            if h.in_slot {
                return (false, None);
            }
            let back = wall.unwrap_or(0.0)
                + if h.kind == Hardware::Screw {
                    washer
                } else {
                    0.0
                };
            let shift = (back > 1e-9).then_some(FrameOverride {
                shift: Some([0.0, 0.0, if h.along { back } else { -back }]),
                ..FrameOverride::default()
            });
            (!h.along, shift)
        })
        .collect();
    (out, wall.is_some() || loose.is_empty())
}

/// How thick the connector's wall is behind its frame `frame` (in its
/// coordinates), along the frame's -z, away from the profile (mitcad#1115):
/// of segments from eight points `radius` around the frame's origin (beside
/// a hole on its axis), each from half a millimetre in front of the
/// frame's plane ([`Kernel::segment_crossings`]: the `.f3d` import's,
/// mitcad#68), those that enter the material at the frame's plane, the
/// nearest point where one leaves it. None when none enters there.
pub(crate) fn wall_behind<K: Kernel>(
    doc: &Document<K>,
    bodies: &[K::Shape],
    frame: &Transform,
    radius: f64,
    reach: f64,
) -> Option<f64> {
    const LEAD: f64 = 0.5;
    let [origin, x, y, z] = parts(frame);
    let back = scale(z, -1.0);
    let span = LEAD + reach;
    let mut wall: Option<f64> = None;
    for k in 0..8 {
        let turn = f64::from(k) * PI / 4.0;
        let start = add(
            origin,
            add(scale(x, radius * turn.cos()), scale(y, radius * turn.sin())),
        );
        let from = sub(start, scale(back, LEAD));
        let to = add(start, scale(back, reach));
        for body in bodies {
            let Ok(hits) = doc.kernel().segment_crossings(body, from, to) else {
                continue;
            };
            // Distances from the frame's plane, along -z.
            let along: Vec<(f64, bool)> = hits
                .iter()
                .map(|(t, enters)| (t * span - LEAD, *enters))
                .collect();
            if let [(enter, true), (leave, false), ..] = along.as_slice()
                && enter.abs() <= 1e-3
            {
                wall = Some(wall.map_or(*leave, |w| w.min(*leave)));
            }
        }
    }
    wall
}

/// Whether a fastener's own frame `own` (its design's origin when None)
/// has its z towards what the fastener bears on (mitcad#2001). Every mount
/// frame's z does (docs/libraries.md, "Mount frames"): a screw's `shaft`
/// frame goes along the shank to the tip, a nut's or a washer's `hole`
/// frame and a `face` frame point out of the face that goes on, and a
/// Build frame points towards the component that mates there. A fastener
/// without mount frames is held by its design's origin, its head's
/// underside (a washer's face) with z out of the head (mitcad#1115); a
/// Build `bore` frame, which has no side, is read so too.
pub(crate) fn bears_along_z(used: &SourceUse, own: Option<&str>) -> bool {
    let Some(name) = own else {
        return false;
    };
    used.meta
        .frames
        .iter()
        .find(|f| f.name == name)
        .is_none_or(|f| f.kind != "bore")
}

/// The own frame a fastener source is held by, and whether it is its
/// `slot` frame (a nut).
pub(crate) fn own_hold(
    used: &SourceUse,
    mounts: &BTreeMap<String, Transform>,
) -> (Option<String>, bool) {
    let own = crate::place::own_frame(&used.meta, mounts, &["slot", "hole", "face"])
        .or_else(|| mounts.keys().next().cloned());
    let in_slot = own.as_deref().is_some_and(|name| {
        used.meta
            .frames
            .iter()
            .any(|f| f.name == name && f.kind == "slot")
    });
    (own, in_slot)
}

/// How far a connector's hole frame may lie off a profile's face and still
/// be on it, mm (mitcad#3653).
const ON_FACE: f64 = 0.5;

/// A slot of a profile in the BUILD host (mitcad#3653): its frame (x along
/// the profile, z out of it) and the profile's placement there, half the
/// slot's opening and the profile's extent along its axis (its own z).
#[derive(Debug, Clone)]
pub(crate) struct HostSlot {
    frame: Transform,
    profile: Transform,
    half: f64,
    along: [f64; 2],
}

/// The slots of the profiles in the BUILD host, in its coordinates.
pub(crate) fn host_slots<K: Kernel>(doc: &Document<K>) -> Vec<HostSlot> {
    let mut out = Vec::new();
    for info in doc.build_parts_info() {
        // A nut's own `slot` frame is no slot to fasten to.
        let slots = info.slots();
        if info.meta.role != BuildRole::Profile || slots.is_empty() {
            continue;
        }
        let (Some(path), Some(bounds)) = (
            doc.placed_in_host(info.component),
            doc.part_bounds(info.component),
        ) else {
            continue;
        };
        let profile = doc.path_transform(&path);
        let opening = info
            .meta
            .slot
            .as_ref()
            .and_then(|s| s.opening.as_ref())
            .and_then(MetaValue::millimetres)
            .or_else(|| info.meta.system.as_ref().and_then(|s| s.slot))
            .unwrap_or(8.0);
        for (_, frame) in slots {
            out.push(HostSlot {
                frame: profile.after(frame),
                profile,
                half: opening / 2.0,
                along: [bounds.min[2], bounds.max[2]],
            });
        }
    }
    out
}

/// Whether a connector's hole frame `hole` (in the BUILD host, z into the
/// profile it fastens to) lies over one of `slots` (mitcad#3653): on the
/// slot's face (within [`ON_FACE`]), facing it, within the slot's opening
/// across it and along the profile's body. The turn about the hole's z
/// that lays a nut along that slot: a quarter turn when the hole's x runs
/// across it.
pub(crate) fn over_slot(hole: &Transform, slots: &[HostSlot]) -> Option<f64> {
    let [h, hx, _, hz] = parts(hole);
    slots.iter().find_map(|slot| {
        let [o, sx, sy, sz] = parts(&slot.frame);
        let d = sub(h, o);
        let local = inverse(&slot.profile).apply_point(h);
        let on = dot(hz, sz) < -1.0 + 1e-6
            && dot(d, sz).abs() <= ON_FACE
            && dot(d, sy).abs() <= slot.half + 1e-6
            && local[2] >= slot.along[0] - 1e-6
            && local[2] <= slot.along[1] + 1e-6;
        let turn = if dot(hx, sx).abs() < 0.5 {
            PI / 2.0
        } else {
            0.0
        };
        on.then_some(turn)
    })
}

/// The frame of a's side a connector goes on and its placement in the
/// BUILD host (mitcad#3653): the slot frame it was planned on
/// (`planned`, `placement`), or the middle of that side (a side with two
/// or more slots, mitcad#2002), the connector moved across by as much,
/// when more of its hole frames lie over slots there: a bracket as wide
/// as a 60 side, its holes across it over both slots, stands centred.
fn centred_on_side<K: Kernel>(
    doc: &Document<K>,
    a: &PartInfo,
    a_path: &[OccurrenceUid],
    planned: (String, Transform),
    (connector, mounts): (&ConnectorMeta, &BTreeMap<String, Transform>),
    placement: Transform,
    slots: &[HostSlot],
) -> (String, Transform) {
    let (name, frame) = planned;
    let holes: Vec<&Transform> = connector
        .fasteners
        .iter()
        .flat_map(|f| f.frames.iter())
        .filter_map(|h| mounts.get(h))
        .collect();
    if holes.is_empty() {
        return (name, placement);
    }
    let over = |at: &Transform| {
        holes
            .iter()
            .filter(|h| over_slot(&at.after(h), slots).is_some())
            .count()
    };
    let [origin, x, _, z] = parts(&frame);
    let Some((middle, at)) = a.middles.iter().find(|(_, m)| {
        let [_, mx, _, mz] = parts(m);
        dot(mx, x) > 1.0 - 1e-9 && dot(mz, z) > 1.0 - 1e-9
    }) else {
        return (name, placement);
    };
    let shift = doc
        .path_transform(a_path)
        .apply_vector(sub(at.translation, origin));
    let centred = Transform::translation(shift).after(&placement);
    if over(&centred) > over(&placement) {
        (middle.clone(), centred)
    } else {
        (name, placement)
    }
}

/// The frames a fastener entry puts hardware on, each with the turn of its
/// nut (mitcad#3653): with hole frames, those of them over a slot of
/// `slots` (none over a slot: none, without a warning); without hole
/// frames, or with none of them in the design (a design made before the
/// library listed them), its face frame, as before.
fn fastener_holes(
    fastener: &FastenerMeta,
    mounts: &BTreeMap<String, Transform>,
    placement: &Transform,
    slots: &[HostSlot],
    label: &str,
    warnings: &mut Vec<String>,
) -> Vec<(String, f64)> {
    let listed: Vec<&String> = fastener
        .frames
        .iter()
        .filter(|name| mounts.contains_key(*name))
        .collect();
    if listed.is_empty() {
        if !fastener.frames.is_empty() {
            warnings.push(format!(
                "{label}'s design has none of the hole frames of {}; its fastener goes on the face frame",
                fastener.frame
            ));
        }
        return vec![(fastener.frame.clone(), 0.0)];
    }
    for name in &fastener.frames {
        if !mounts.contains_key(name) {
            warnings.push(format!("{label} has no frame {name}"));
        }
    }
    listed
        .into_iter()
        .filter_map(|name| {
            over_slot(&placement.after(&mounts[name]), slots).map(|turn| (name.clone(), turn))
        })
        .collect()
}

/// A connector's fasteners planned: the pieces, the frames they go on (in
/// the BUILD host, moved along their holes), what they fill there and what
/// stays too near (mitcad#3655).
#[derive(Default)]
struct FastenerPlan {
    pieces: Vec<Piece>,
    frames: Vec<(String, Transform)>,
    solids: Vec<clearance::Item>,
    clashes: Vec<FastenerClash>,
}

/// A connector's fasteners (`fasteners`, of its source's connector block)
/// on its frames (`shape`: its frames, its bodies and its placement in the
/// BUILD host): each entry's hardware in each of its holes over a slot
/// of `slots` ([`fastener_holes`]), held as [`holds`] says and moved along
/// an elongated hole where it would touch another, the connector or what
/// is `aside` (mitcad#3655, [`clearance::clear`]); what cannot be read goes
/// into `warnings`.
fn fastener_pieces<K: Kernel>(
    doc: &Document<K>,
    source: &SourceUse,
    fasteners: &[FastenerMeta],
    shape: ConnectorShape<'_, K::Shape>,
    slots: &[HostSlot],
    aside: &Aside,
    warnings: &mut Vec<String>,
) -> Result<FastenerPlan, ModelError> {
    let (mounts, bodies, placement) = shape;
    let label = source.def.label();
    let mut placing = Placing::default();
    for fastener in fasteners {
        let holes = fastener_holes(fastener, mounts, placement, slots, &label, warnings);
        fastener_hardware(
            doc,
            source,
            fastener,
            &holes,
            (mounts, bodies, placement),
            slots,
            &mut placing,
            warnings,
        )?;
    }
    let Placing {
        mut pieces,
        in_hole,
        mut frames,
        mut holes,
        mut items,
    } = placing;
    let clashes = clearance::clear(
        doc,
        &mut holes,
        &items,
        aside,
        &clearance::Body {
            shapes: bodies.iter().collect(),
            placement: *placement,
        },
    );
    // The moves, kept in the fasteners' joints: along the connector's hole
    // frame.
    for (piece, hole) in pieces.iter_mut().zip(in_hole) {
        piece.b.frame_override = clearance::along_hole(holes[hole].offset);
    }
    for ((_, frame), hole) in frames.iter_mut().zip(&holes) {
        *frame = frame.after(&Transform::translation([hole.offset, 0.0, 0.0]));
    }
    for item in &mut items {
        let hole = &holes[item.hole];
        item.solid = item.solid.moved(scale(hole.along, hole.offset));
    }
    Ok(FastenerPlan {
        pieces,
        frames,
        solids: items,
        clashes,
    })
}

/// A connector's frames by name, its bodies and its placement.
type ConnectorShape<'a, S> = (&'a BTreeMap<String, Transform>, &'a [S], &'a Transform);

/// A connector's fasteners while its entries are read: the pieces, the
/// hole each is in (an index of `holes`), the holes' frames in the BUILD
/// host, the holes, and what fills them (mitcad#3655).
#[derive(Default)]
struct Placing {
    pieces: Vec<Piece>,
    in_hole: Vec<usize>,
    frames: Vec<(String, Transform)>,
    holes: Vec<clearance::Hole>,
    items: Vec<clearance::Item>,
}

/// A fastener of an entry, read: how it is held, its source, the name of
/// the frame it is held by and its box in that frame's coordinates.
struct ReadPart {
    held: Held,
    used: SourceUse,
    own: Option<String>,
    seat_box: Option<BoundingBox>,
}

/// A fastener entry's hardware in its holes (each a frame and its nut's
/// turn), into `out`.
#[allow(clippy::too_many_arguments)]
fn fastener_hardware<K: Kernel>(
    doc: &Document<K>,
    source: &SourceUse,
    fastener: &FastenerMeta,
    holes: &[(String, f64)],
    (mounts, bodies, placement): ConnectorShape<'_, K::Shape>,
    slots: &[HostSlot],
    out: &mut Placing,
    warnings: &mut Vec<String>,
) -> Result<(), ModelError> {
    let label = source.def.label();
    if holes.is_empty() {
        return Ok(());
    }
    let elongated = holes
        .iter()
        .any(|(name, _)| source.meta.frame(name).is_some_and(|f| f.length.is_some()));
    // All of the entry's hardware read first, once: the washer's
    // thickness and the head's size go into the seats.
    let mut read: Vec<ReadPart> = Vec::new();
    // The screw's shank, for its play in an elongated hole (mitcad#3655).
    let mut shank = None;
    for (kind, reference) in [
        (Hardware::Nut, &fastener.nut),
        (Hardware::Screw, &fastener.screw),
        (Hardware::Washer, &fastener.washer),
    ] {
        let Some(reference) = reference else {
            continue;
        };
        let part = request_of(reference, &source.def.library, source.region);
        let used = match doc.fastener_source(&part) {
            Ok(used) => used,
            Err(e) => {
                warnings.push(format!("fastener {} is left out: {e}", reference.component));
                continue;
            }
        };
        let (fmounts, fbodies) = evaluated_bodies(doc, &used, &[])?;
        let fbounds = bounds_of(doc.kernel(), &fbodies);
        let (own, in_slot) = own_hold(&used, &fmounts);
        let along = bears_along_z(&used, own.as_deref());
        let at = own
            .as_ref()
            .and_then(|name| fmounts.get(name))
            .copied()
            .unwrap_or(Transform::IDENTITY);
        let seat_box = fbounds.map(|b| moved_box(&b, &inverse(&at)));
        if elongated
            && kind == Hardware::Screw
            && let Some(b) = &seat_box
        {
            shank = clearance::shank_width(doc, &fbodies, &at, b, along);
        }
        read.push(ReadPart {
            held: Held {
                kind,
                in_slot,
                along,
                bounds: fbounds,
            },
            used,
            own,
            seat_box,
        });
    }
    let held: Vec<Held> = read
        .iter()
        .map(|r| Held {
            kind: r.held.kind,
            in_slot: r.held.in_slot,
            along: r.held.along,
            bounds: r.held.bounds,
        })
        .collect();
    for (name, turn) in holes {
        let Some(frame) = mounts.get(name) else {
            warnings.push(format!("{label} has no frame {name}"));
            continue;
        };
        let in_host = placement.after(frame);
        let hole = out.holes.len();
        out.frames.push((name.clone(), in_host));
        out.holes.push(clearance::Hole {
            frame: name.clone(),
            along: x_axis(&in_host),
            play: clearance::play_of(source.meta.frame(name), shank, *turn, &in_host, slots),
            offset: 0.0,
        });
        let (ways, found) = holds(doc, bodies, frame, &held);
        if !found {
            warnings.push(format!(
                "{label}: no wall found behind {name}; the screw's head is at the profile's face"
            ));
        }
        for (part, (flip, own_override)) in read.iter().zip(ways) {
            // Where its own frame comes: on the hole's, back by its shift.
            let back = own_override
                .and_then(|o| o.shift)
                .map_or([0.0; 3], |s| scale(s, -1.0));
            let seat = in_host
                .after(&mitcad_model::internal::joints::alignment(*turn, 0.0, flip))
                .after(&Transform::translation(back));
            if let Some(solid) = part
                .seat_box
                .and_then(|b| clearance::Solid::of(&part.held, &b, &seat))
            {
                out.items.push(clearance::Item {
                    hole,
                    kind: part.held.kind,
                    solid,
                    component: None,
                });
            }
            let used = &part.used;
            let flabel = used.def.label();
            let (designation, standard) = used.named(&BTreeMap::new());
            out.in_hole.push(hole);
            out.pieces.push(Piece {
                name: if designation.is_empty() {
                    flabel
                } else {
                    designation
                },
                source: used.clone(),
                values: BTreeMap::new(),
                kind: JointKind::Rigid,
                slide: SlideAxis::Z,
                own: part.own.clone(),
                own_override,
                // On the connector, once it exists (its occurrence and part
                // fill in when it is made).
                b: JointOrigin {
                    occurrence: OccurrencePath::default(),
                    geometry: GeomRef::Mount {
                        feature: mitcad_model::ids::FeatureUid(0),
                        name: name.clone(),
                    },
                    direction: None,
                    frame_override: None,
                },
                flip,
                angle: *turn,
                slide_value: None,
                record: BuildRecord {
                    role: BuildRole::Fastener,
                    rule: Some(CONNECT_RULE),
                    standard,
                    ..BuildRecord::default()
                },
            });
        }
    }
    Ok(())
}

/// Whether two placements are the same within a nanometre.
pub(crate) fn same_place(a: &Transform, b: &Transform) -> bool {
    parts(a)
        .iter()
        .zip(parts(b).iter())
        .all(|(p, q)| (0..3).all(|i| (p[i] - q[i]).abs() <= 1e-6))
}

/// A source the design holds, as BUILD uses it; one without `build` (a
/// screw) as a fastener. What it brings is named by the standards of
/// `region` (mitcad#7938).
fn held_source<K: Kernel>(
    doc: &Document<K>,
    id: crate::SourceId,
    config: Option<String>,
    region: Option<StandardsRegion>,
) -> Option<SourceUse> {
    let part = PartInput {
        source: Some(id),
        config: config.clone(),
        standards_region: region,
        ..PartInput::default()
    };
    if let Ok(used) = doc.source_use(&part) {
        return Some(used);
    }
    let def = doc.state().library_sources.get(id).cloned()?;
    Some(SourceUse {
        meta: BuildMeta {
            role: BuildRole::Fastener,
            ..BuildMeta::default()
        },
        def,
        new: false,
        config,
        region,
    })
}

/// The fasteners of the current rule held the wrong way before
/// mitcad#2001, each with its joint set right: held by a mount frame whose
/// z points towards the connector's wall (a screw's `shaft` frame, a
/// washer's `hole` frame), they were flipped and shifted along their -z as
/// a fastener held by its design's origin is, so that the shank pointed
/// out of the profile and the seat lay on the wall's far side. Not flipped
/// and shifted as far along +z, the same seat lies on the wall's outer
/// face. Each fastener's component, its joint and the joint's definition.
fn reversed_fasteners<K: Kernel>(
    doc: &Document<K>,
) -> Vec<(ComponentUid, FeatureUid, JointDef<ValueInput>)> {
    doc.assembly()
        .components
        .iter()
        .filter_map(|c| {
            let record = c.build.as_ref()?;
            if record.role != BuildRole::Fastener
                || record.rule != Some(CONNECT_RULE)
                || record.added_by.is_none()
            {
                return None;
            }
            let (joint, source) = (record.joint?, record.source?);
            let mut def = joint_input(doc, joint)?;
            let GeomRef::Mount { name, .. } = &def.a.geometry else {
                return None;
            };
            let name = name.clone();
            if !def.flip {
                return None;
            }
            let config = doc
                .part_info(c.uid)
                .and_then(|i| i.def.and_then(|d| d.config));
            let used = held_source(doc, source, config, record.standards_region())?;
            let in_slot = used
                .meta
                .frames
                .iter()
                .any(|f| f.name == name && f.kind == "slot");
            if in_slot || !bears_along_z(&used, Some(&name)) {
                return None;
            }
            def.flip = false;
            if let Some(shift) = def.a.frame_override.as_mut().and_then(|o| o.shift.as_mut()) {
                shift[2] = -shift[2];
            }
            Some((c.uid, joint, def))
        })
        .collect()
}

/// A connector of the current rule whose fasteners sit on face frames that
/// its source now lists hole frames for (mitcad#3653): the connector, its
/// source, those fasteners (components) and the fastener entries of those
/// faces.
struct Unholed {
    connector: ComponentUid,
    source: SourceUse,
    old: Vec<ComponentUid>,
    fasteners: Vec<FastenerMeta>,
}

/// The connectors whose fasteners go into their holes ([`Unholed`]): a slot
/// connector placed by the current rule, its source's fastener entries
/// with hole frames, all of them in its design, and a fastener of its on
/// such an entry's face frame (placed before the library listed the
/// holes, one in the middle of the face).
fn unholed<K: Kernel>(doc: &Document<K>) -> Vec<Unholed> {
    let mut out = Vec::new();
    for c in &doc.assembly().components {
        let Some(record) = c.build.as_ref() else {
            continue;
        };
        if record.role != BuildRole::Connector
            || record.rule != Some(CONNECT_RULE)
            || record.junction.is_none()
            || record.connection.is_some()
        {
            continue;
        }
        // Read without the geometry: what its record and its source say.
        let Some(id) = record.source else {
            continue;
        };
        let config = doc
            .part_info(c.uid)
            .and_then(|i| i.def.and_then(|d| d.config));
        let Some(source) = held_source(doc, id, config, record.standards_region()) else {
            continue;
        };
        let Some(meta) = source.meta.connector.as_ref() else {
            continue;
        };
        if source.meta.role != BuildRole::Connector || source.meta.wood.is_some() || meta.is_outer()
        {
            continue;
        }
        let listed = |name: &String| source.meta.frames.iter().any(|f| f.name == *name);
        let holed: Vec<&FastenerMeta> = meta
            .fasteners
            .iter()
            .filter(|f| !f.frames.is_empty() && f.frames.iter().all(listed))
            .collect();
        if holed.is_empty() {
            continue;
        }
        let mut faces = BTreeSet::new();
        let mut old = Vec::new();
        for f in &doc.assembly().components {
            let Some(r) = f.build.as_ref() else {
                continue;
            };
            if r.role != BuildRole::Fastener || r.added_by != Some(c.uid) {
                continue;
            }
            let Some(def) = r.joint.and_then(|j| joint_input(doc, j)) else {
                continue;
            };
            let GeomRef::Mount { name, .. } = &def.b.geometry else {
                continue;
            };
            if holed.iter().any(|h| h.frame == *name) {
                faces.insert(name.clone());
                old.push(f.uid);
            }
        }
        if old.is_empty() {
            continue;
        }
        let fasteners = holed
            .into_iter()
            .filter(|h| faces.contains(&h.frame))
            .cloned()
            .collect();
        out.push(Unholed {
            connector: c.uid,
            source,
            old,
            fasteners,
        });
    }
    out
}

/// `build_upgrade`'s last step (mitcad#3653): the fasteners of a connector
/// that sit on a face frame its source now lists hole frames for go, and
/// the face's fasteners go into its holes over a slot, as `build_connect`
/// places them now; the connector stays where it is. Adds the connectors
/// and their new fasteners to `moved`. Once done, nothing sits on such a
/// face frame: a second upgrade changes nothing.
fn fill_holes<K: Kernel>(
    doc: &mut Document<K>,
    mut moved: Vec<ComponentUid>,
) -> Result<Vec<ComponentUid>, ModelError> {
    let found = unholed(doc);
    if found.is_empty() {
        return Ok(moved);
    }
    doc.recompute();
    let slots = host_slots(doc);
    let active = doc.build_host();
    doc.state().editable(active)?;
    // Each connector: the plans that remove its old fasteners, where it
    // is, its part and the new fasteners.
    let mut work = Vec::new();
    // The new fasteners keep clear of those of the connectors before
    // them, not of the old ones, which go (mitcad#3655).
    let mut aside = Aside {
        gone: found.iter().flat_map(|i| i.old.iter().copied()).collect(),
        beside: Vec::new(),
    };
    for item in found {
        let (Some(path), Some(part)) = (
            doc.placed_in_host(item.connector),
            doc.part_info(item.connector).and_then(|i| i.part),
        ) else {
            continue;
        };
        let Ok((mounts, bodies)) = evaluated_bodies(doc, &item.source, &[]) else {
            continue;
        };
        let placement = doc.path_transform(&path);
        let mut warnings = Vec::new();
        let Ok(planned) = fastener_pieces(
            doc,
            &item.source,
            &item.fasteners,
            (&mounts, &bodies, &placement),
            &slots,
            &aside,
            &mut warnings,
        ) else {
            continue;
        };
        let removals: Vec<RemovePlan> = item
            .old
            .iter()
            .filter_map(|c| doc.plan_remove(*c).ok())
            .collect();
        if removals.len() != item.old.len() {
            continue;
        }
        aside.beside.extend(planned.solids);
        work.push((
            item.connector,
            item.old,
            removals,
            path,
            part,
            planned.pieces,
        ));
    }
    if work.is_empty() {
        return Ok(moved);
    }
    let made = doc.apply(|state| {
        let mut made = Vec::new();
        for (connector, old, removals, path, part, pieces) in &work {
            for plan in removals {
                apply_remove(state, plan)?;
            }
            let mut adds = Vec::new();
            for piece in pieces {
                let mut piece = piece.clone();
                piece.b.occurrence = OccurrencePath(path.clone());
                if let GeomRef::Mount { feature, .. } = &mut piece.b.geometry {
                    *feature = *part;
                }
                piece.record.added_by = Some(*connector);
                let (c, _, _) = make_piece(state, &piece, active)?;
                adds.push(c);
            }
            if let Some(record) = state
                .assembly
                .component_mut(*connector)
                .and_then(|c| c.build.as_mut())
            {
                record
                    .adds
                    .retain(|item| !matches!(item, BuildItem::Component(c) if old.contains(c)));
                record
                    .adds
                    .extend(adds.iter().map(|c| BuildItem::Component(*c)));
            }
            made.push(*connector);
            made.extend(adds);
        }
        Ok(("Put connectors' fasteners in their holes".to_owned(), made))
    })?;
    for c in made {
        if !moved.contains(&c) {
            moved.push(c);
        }
    }
    Ok(moved)
}

/// A joint's definition in command form.
fn joint_input<K: Kernel>(doc: &Document<K>, joint: FeatureUid) -> Option<JointDef<ValueInput>> {
    let entry = doc.feature(joint)?;
    match crate::parts::as_input(&entry.def, doc.parameters()) {
        FeatureDef::Joint(def) => Some(def),
        _ => None,
    }
}

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub trait ConnectBuild<K: Kernel> {
    /// Plans a connector at a junction.
    fn plan_connect(&self, input: &ConnectInput) -> Result<ConnectPlan, ModelError> {
        self.plan_connect_by(input, ConnectRule::Current)
    }

    /// Plans a connector at a junction by a placing rule (mitcad#1115):
    /// the current one, or the first one, to tell a connector it placed.
    fn plan_connect_by(
        &self,
        input: &ConnectInput,
        rule: ConnectRule,
    ) -> Result<ConnectPlan, ModelError>;

    /// Places the connectors and their fasteners that the first placing
    /// rule placed by the current one (mitcad#1115), in one undo step: a
    /// connector only where it is still where that rule put it (one moved
    /// since stays), a nut or a screw only while its joint is as that rule
    /// made it. Returns the components placed again; nothing changes (no
    /// recompute, no undo step) when there are none.
    fn build_upgrade(&mut self) -> Result<Vec<ComponentUid>, ModelError>;

    /// Places a connector at a junction (`build_connect`): with `slot`
    /// `each`, one on each slot of the side, in one undo step.
    fn build_connect(&mut self, input: &ConnectInput) -> Result<Placed, ModelError>;

    /// Plans what `build_connect` places (mitcad#3654): one connector, or
    /// with `slot` `each` one on each slot of the side, the first slot's
    /// first.
    fn plan_connects(&self, input: &ConnectInput) -> Result<Vec<ConnectPlan>, ModelError>;

    /// `build_edit` of a slot connector's Flip and Slot (mitcad#3654): it is
    /// placed anew at its junction with them (its holes too; its fasteners
    /// stay on its frames), and its record keeps them. None when the edit
    /// has neither or the component is no connector.
    fn edit_connector(
        &mut self,
        component: ComponentUid,
        input: &crate::place::EditInput,
    ) -> Result<Option<Vec<String>>, ModelError>;

    /// Plans a panel on a picked face of a frame's profile.
    fn plan_panel(&self, input: &PanelInput) -> Result<PanelPlan, ModelError>;

    /// Places a panel (`build_panel`).
    fn build_panel(&mut self, input: &PanelInput) -> Result<Placed, ModelError>;

    /// Removes a BUILD part (`build_remove`): the component, what it
    /// added, its bound lengths, and the bound lengths of other parts that
    /// end on it or start from it (detached first, so those parts keep their
    /// lengths). Parts placed on it stay where they are. With `set`, every
    /// member of the component's spacing set goes (mitcad#478).
    fn build_remove_with(&mut self, component: &str, set: bool)
    -> Result<RemoveResult, ModelError>;
}

impl<K: Kernel> ConnectBuild<K> for Document<K> {
    fn plan_connect_by(
        &self,
        input: &ConnectInput,
        rule: ConnectRule,
    ) -> Result<ConnectPlan, ModelError> {
        let junction = self
            .build_junctions(None)
            .into_iter()
            .find(|j| j.id == input.junction)
            .ok_or_else(|| refuse(format!("no junction {}", input.junction)))?;
        let source = self.source_use(&input.part)?;
        let label = source.def.label();
        if source.meta.role != BuildRole::Connector {
            return Err(refuse(format!("{label} is no connector")));
        }
        let connector = source.meta.connector.clone().unwrap_or_default();
        if !connector.junctions.is_empty()
            && !connector.junctions.iter().any(|k| *k == junction.kind)
        {
            return Err(refuse(format!(
                "{label} does not go on an {} junction (it goes on {})",
                junction.kind,
                connector.junctions.join(", ")
            )));
        }
        let a = self
            .part_info(junction.a.component)
            .ok_or_else(|| refuse("the junction's parts are gone"))?;
        let b = self
            .part_info(junction.b.component)
            .ok_or_else(|| refuse("the junction's parts are gone"))?;
        for profile in [&a, &b] {
            if !source.meta.fits(profile.meta.system.as_ref()) {
                return Err(refuse(format!(
                    "the systems do not fit: {label} fits {}, {} is {}",
                    source
                        .meta
                        .systems
                        .iter()
                        .map(|s| s.label())
                        .collect::<Vec<_>>()
                        .join(", "),
                    profile.name,
                    profile
                        .meta
                        .system
                        .as_ref()
                        .map_or_else(|| "of no system".to_owned(), |s| s.label())
                )));
            }
        }
        if let Some(envelope) = &connector.envelope {
            let room = junction.space;
            let need = [&envelope.x, &envelope.y, &envelope.z]
                .map(|v| v.as_ref().and_then(|v| v.millimetres()).unwrap_or(0.0));
            if (0..3).any(|i| need[i] > room[i] + 1e-6) {
                return Err(refuse(format!(
                    "{label} does not fit in the junction's inner corner"
                )));
            }
        }
        let (mounts, bodies) = evaluated_bodies(self, &source, &[])?;
        // The mates: the first on a, the second (or one named for b) on b.
        let mate_a = connector
            .mates
            .iter()
            .find(|m| !m.frame.ends_with('b'))
            .or_else(|| connector.mates.first())
            .cloned()
            .ok_or_else(|| refuse(format!("{label} lists no mates")))?;
        let mate_b = connector
            .mates
            .iter()
            .find(|m| m.frame != mate_a.frame)
            .cloned();
        // Flip swaps the mates (mitcad#3654): only when both go on the same
        // kind of frame, so that either goes where the other did.
        let flips = mate_b
            .as_ref()
            .is_some_and(|m| m.to == mate_a.to && mounts.contains_key(&m.frame));
        if input.flip && !flips {
            return Err(refuse(format!(
                "{label} does not flip: it has no second leg that goes where its first does"
            )));
        }
        let a_path = self
            .placed_in_host(a.component)
            .ok_or_else(|| refuse(format!("{} is not placed in the BUILD host", a.name)))?;
        let a_part = a
            .part
            .ok_or_else(|| refuse(format!("{} has no derived part", a.name)))?;
        let a_end = junction.a.at.clone();
        let a_end_b = a_end == "end_b";
        // a's frame of the mate's kind facing the inner corner: the one
        // turned most towards b.
        let world_a = self.host_placement().after(&self.path_transform(&a_path));
        // The first rule took b's own axis on b's side, wherever along b
        // the junction was (mitcad#1115).
        let on_side = !matches!(junction.b.at.as_str(), "end_a" | "end_b");
        let b_axis = match rule {
            ConnectRule::First if on_side => world_of(self, &b).apply_vector([0.0, 0.0, 1.0]),
            _ => junction.b_axis,
        };
        let candidates: Vec<(&String, &Transform)> = a
            .mounts
            .iter()
            .filter(|(n, _)| a.frame_kind(n) == mate_a.to)
            .collect();
        let facing = |t: &Transform| dot(world_a.apply_vector(z_axis(t)), b_axis);
        // The frames of that side (mitcad#3654): every frame turned as far
        // towards b, by their numbers (`_10` after `_9`). The first rule
        // took the last of them by name.
        let side: Vec<(String, Transform)> = match rule {
            ConnectRule::First => candidates
                .iter()
                .max_by(|x, y| facing(x.1).total_cmp(&facing(y.1)))
                .map(|(n, t)| vec![((*n).clone(), **t)])
                .unwrap_or_default(),
            ConnectRule::Current => {
                // One that goes on a's end goes on the end that meets
                // (mitcad#7472), not on the first of the two.
                let on_end = mate_a.to == "end" && a.frame_kind(&a_end) == "end";
                let best = candidates
                    .iter()
                    .map(|(_, t)| facing(t))
                    .fold(f64::NEG_INFINITY, f64::max);
                let mut side: Vec<(String, Transform)> = candidates
                    .iter()
                    .filter(|(n, t)| {
                        if on_end {
                            **n == a_end
                        } else {
                            facing(t) >= best - 1e-6
                        }
                    })
                    .map(|(n, t)| ((*n).clone(), **t))
                    .collect();
                side.sort_by(|x, y| {
                    slot_number(&x.0)
                        .cmp(&slot_number(&y.0))
                        .then_with(|| x.0.cmp(&y.0))
                });
                side
            }
        };
        if side.is_empty() {
            return Err(refuse(format!(
                "{} has no {} frame for {label}",
                a.name, mate_a.to
            )));
        }
        // Across the side, the canonical way (mitcad#3654): the slots' y
        // axis (their x runs along a, their z out of the side).
        let across = canonical(world_a.apply_vector(parts(&side[0].1)[2]));
        let at_of = |t: &Transform| world_a.apply_point(t.translation);
        let index = match input.slot {
            Some(SlotChoice::Number(n)) => {
                let n = n as usize;
                if !(1..=side.len()).contains(&n) {
                    return Err(refuse(format!(
                        "there is no slot {n} on that side of {}: slots on it: {}",
                        a.name,
                        side.len()
                    )));
                }
                n - 1
            }
            // `each` is planned slot by slot (`plan_connects`); alone, the
            // first.
            Some(SlotChoice::Each) => 0,
            // The default: the first slot by its place across the side, not
            // by its name.
            None => (1..side.len()).fold(0, |best, k| {
                if dot(at_of(&side[k].1), across) < dot(at_of(&side[best].1), across) - 1e-6 {
                    k
                } else {
                    best
                }
            }),
        };
        let (a_frame_name, a_frame) = side[index].clone();
        // How far from the corner the first mate is, and which way its arm
        // to b turns, measured from b's face where a's slot crosses it.
        let slot = world_a.after(&a_frame);
        let along = x_axis(&slot);
        let towards_b = if a_end_b { along } else { scale(along, -1.0) };
        // Where b's face towards a crosses a's slot, from a's end A: the
        // connector's corner seats there (mitcad#1115). On b's side that is
        // a's end itself; where two mitred ends meet, b's inner face lies
        // a section further in. Only along a slot: its x runs along a.
        let seat = if rule == ConnectRule::Current && a.frame_kind(&a_frame_name) == "slot" {
            face_along(self, &b, slot.translation, along, towards_b)
        } else {
            None
        };
        // On a's end nothing runs along a: no length to go back from, and it
        // turns about the end's axis (mitcad#7472).
        let on_end = rule == ConnectRule::Current && a.frame_kind(&a_frame_name) == "end";
        // The connector with mate `first` on a's frame and `second` on b.
        let seat_with = |first: &crate::Mate, second: Option<&crate::Mate>| {
            let own_first = *mounts
                .get(&first.frame)
                .ok_or_else(|| refuse(format!("{label} has no frame {}", first.frame)))?;
            let (h, turn) = match second.and_then(|m| mounts.get(&m.frame)) {
                Some(own_second) => {
                    let n_b = z_axis(own_second);
                    let h = dot(sub(own_first.translation, own_second.translation), n_b).abs();
                    let c = dot(x_axis(&own_first), n_b);
                    let turn = if a_end_b { c < 0.0 } else { c > 0.0 };
                    (h, turn)
                }
                None => (0.0, false),
            };
            let (value, tx) = match (a_end_b && !on_end, a.length) {
                (true, Some((id, l))) => {
                    let back = seat.map_or(0.0, |s| snap(l - s));
                    let d = h + back;
                    (
                        ValueInput::Name(format!(
                            "{} - {}",
                            self.parameters().name(id),
                            mitcad_model::internal::build::round(d)
                        )),
                        l - d,
                    )
                }
                // A profile without a length parameter (library profiles name
                // `build.length`; a part of another source may not): its end B
                // is known only by the seat measured from end A, the
                // connector `h` back from it (mitcad#1150); without a seat it
                // stays `h` from the slot's origin, as before.
                (true, None) => {
                    let tx = seat.map_or(h, |s| snap(s - h));
                    (ValueInput::Number(tx), tx)
                }
                (false, _) => {
                    let d = h + seat.map_or(0.0, snap);
                    (ValueInput::Number(d), d)
                }
            };
            let frame_b = self
                .path_transform(&a_path)
                .after(&a_frame)
                .after(&Transform::translation([tx, 0.0, 0.0]));
            let placed_at = |angle: f64| {
                frame_b
                    .after(&mitcad_model::internal::joints::alignment(angle, 0.0, true))
                    .after(&inverse(&own_first))
            };
            // On an end: the first quarter turn that lays the second mate's
            // x along b's slot.
            let quarter = second
                .and_then(|m| mounts.get(&m.frame))
                .filter(|_| on_end && on_side)
                .and_then(|own_second| {
                    [0.0, 0.5, 1.0, 1.5].into_iter().map(|q| q * PI).find(|q| {
                        let x = placed_at(*q).apply_vector(x_axis(own_second));
                        let along = dot(self.host_placement().apply_vector(x), junction.b_axis);
                        along.abs() > 1.0 - 1e-6
                    })
                });
            let angle = quarter.unwrap_or(if turn { PI } else { 0.0 });
            let placement = placed_at(angle);
            Ok::<Seated, ModelError>(Seated {
                own: first.frame.clone(),
                value,
                tx,
                angle,
                placement,
            })
        };
        let unflipped = seat_with(&mate_a, mate_b.as_ref())?;
        let swapped = match &mate_b {
            Some(m) if flips => Some(seat_with(m, Some(&mate_a))?),
            _ => None,
        };
        // The default side (mitcad#3654), the same whichever profile is a:
        // the body's centre (a side wall's edge) towards the middle of a's
        // side, else the canonical way across it; a connector whose legs
        // differ, its first mate on the profile nearer level (then nearer
        // across Y); one the same either way as it is.
        let host = self.host_placement();
        let centre = body_centre(self, &bodies);
        let slot_at = at_of(&a_frame);
        let towards = if side.len() >= 2 {
            let middle = scale(
                side.iter().fold([0.0; 3], |m, (_, t)| add(m, at_of(t))),
                1.0 / side.len() as f64,
            );
            let off = dot(sub(middle, slot_at), across);
            if off.abs() > 1e-6 {
                scale(across, off.signum())
            } else {
                across
            }
        } else {
            across
        };
        let default_flip = match (&swapped, centre) {
            (Some(p1), Some(c)) if rule == ConnectRule::Current => {
                let c0 = host.after(&unflipped.placement).apply_point(c);
                let c1 = host.after(&p1.placement).apply_point(c);
                let lean = dot(sub(c1, c0), towards);
                if lean.abs() > LEAN {
                    lean > 0.0
                } else if norm(sub(c1, c0)) > LEAN {
                    // Nearer level, then nearer across Y: |z|, then |y| of
                    // the axis.
                    let key = |axis: V3| (axis[2].abs(), axis[1].abs());
                    let ka = key(world_of(self, &a).apply_vector([0.0, 0.0, 1.0]));
                    let kb = key(world_of(self, &b).apply_vector([0.0, 0.0, 1.0]));
                    if (kb.0 - ka.0).abs() > 1e-6 {
                        kb.0 < ka.0
                    } else {
                        kb.1 < ka.1 - 1e-6
                    }
                } else {
                    false
                }
            }
            _ => false,
        };
        let flipped = swapped.is_some() && (default_flip != input.flip);
        let seated = match swapped {
            Some(p1) if flipped => p1,
            _ => unflipped,
        };
        let tx = seated.tx;
        // Which way across the slot its body leans, as placed (a move
        // across to the side's middle below moves its body and the line
        // alike).
        let leans = centre.and_then(|c| {
            let off = dot(
                sub(host.after(&seated.placement).apply_point(c), slot_at),
                across,
            );
            (off.abs() > LEAN).then(|| scale(across, off.signum()))
        });
        // Centred across a's side when more of its holes lie over slots
        // there (mitcad#3653), unless the user chose its slot
        // (mitcad#3654); the first rule (`build_upgrade`'s "where it was")
        // knew no holes.
        let profile_slots = host_slots(self);
        let (a_frame_name, placement) = if rule == ConnectRule::Current && input.slot.is_none() {
            centred_on_side(
                self,
                &a,
                &a_path,
                (a_frame_name, a_frame),
                (&connector, &mounts),
                seated.placement,
                &profile_slots,
            )
        } else {
            (a_frame_name, seated.placement)
        };
        let (designation, standard) = source.named(&BTreeMap::new());
        let name = input.name.clone().unwrap_or_else(|| {
            if designation.is_empty() {
                label.clone()
            } else {
                designation.clone()
            }
        });
        let connector_piece = Piece {
            source: source.clone(),
            values: BTreeMap::new(),
            name,
            kind: JointKind::Slider,
            slide: SlideAxis::X,
            own: Some(seated.own.clone()),
            own_override: None,
            b: origin_of(&a_path, a_part, &a_frame_name),
            flip: true,
            angle: seated.angle,
            slide_value: Some((Motion::Tx, seated.value)),
            record: BuildRecord {
                role: BuildRole::Connector,
                junction: Some(junction.id.clone()),
                rule: Some(CONNECT_RULE),
                // The user's choices, kept to place it anew (mitcad#3654).
                connector_flip: input.flip,
                connector_slot: match input.slot {
                    Some(SlotChoice::Number(n)) => Some(n),
                    _ => None,
                },
                standard,
                ..BuildRecord::default()
            },
        };
        let mut warnings = Vec::new();
        // Its fasteners on their frames.
        let planned = if input.fasteners {
            fastener_pieces(
                self,
                &source,
                &connector.fasteners,
                (&mounts, &bodies, &placement),
                &profile_slots,
                &input.aside,
                &mut warnings,
            )?
        } else {
            FastenerPlan::default()
        };
        // The holes it needs.
        let mut holes = Vec::new();
        if input.machining {
            for machining in &connector.machining {
                let (profile, path, at) = if machining.on == "b" {
                    (&b, self.placed_in_host(b.component), junction.b.at.clone())
                } else {
                    (&a, Some(a_path.clone()), a_end.clone())
                };
                let Some(_path) = path else {
                    continue;
                };
                let frame = match machining.frame.as_str() {
                    "end" if profile.frame_kind(&at) == "end" => Some(at.clone()),
                    "end" => nearest_end_frame(profile, &junction, &world_of(self, profile)),
                    _ if machining.on == "b" => Some(junction.b.at.clone()),
                    _ => Some(a_frame_name.clone()),
                };
                let Some(frame) = frame else {
                    warnings.push(format!(
                        "{} has no {} frame for a hole",
                        profile.name, machining.frame
                    ));
                    continue;
                };
                let Some(local) = profile.mount(&frame).copied() else {
                    continue;
                };
                // The hole's point in the profile: the frame's origin, along
                // a slot at the junction.
                let point = if profile.frame_kind(&frame) == "slot" {
                    let world = world_of(self, profile);
                    let junction_point = if machining.on == "b" {
                        junction.a.frame.translation
                    } else {
                        world.apply_point(local.translation)
                    };
                    let p = inverse(&world).apply_point(junction_point);
                    let along = dot(sub(p, local.translation), x_axis(&local));
                    let along = if machining.on == "b" { along } else { tx };
                    add(local.translation, scale(x_axis(&local), along))
                } else {
                    local.translation
                };
                if let Some(def) = hole_def(profile, &frame, point, &machining.hole) {
                    holes.push(Hole {
                        component: profile.component,
                        def,
                    });
                }
            }
        }
        Ok(ConnectPlan {
            connector: connector_piece,
            fasteners: planned.pieces,
            holes,
            placement,
            fastener_frames: planned.frames,
            warnings,
            designation,
            junction,
            flipped,
            flips,
            slot: u32::try_from(index + 1).unwrap_or(u32::MAX),
            slots: u32::try_from(side.len()).unwrap_or(u32::MAX),
            slot_frame: a_frame_name,
            leans,
            clashes: planned.clashes,
            solids: planned.solids,
        })
    }

    fn build_connect(&mut self, input: &ConnectInput) -> Result<Placed, ModelError> {
        // A library's connection, several junctions, one connected already
        // (mitcad#7472).
        if input.connection.is_some()
            || !input.junctions.is_empty()
            || input.replace
            || input.disconnect
        {
            return crate::connection::ConnectionBuild::build_connection(self, input);
        }
        // Timber (mitcad#478): joinery, wood fasteners, outer connectors.
        if input.joint.is_some() {
            return self.build_joinery(input);
        }
        if self.is_wood_connect(input) {
            return self.build_wood_connect(input);
        }
        // One connector, or one on each slot of the side (mitcad#3654).
        let plans = self.plan_connects(input)?;
        let Some(plan) = plans.first() else {
            return Err(refuse("nothing to connect"));
        };
        let active = self.build_host();
        self.state().editable(active)?;
        let label = format!(
            "Connect {}",
            if plan.designation.is_empty() {
                plan.connector.name.clone()
            } else {
                plan.designation.clone()
            }
        );
        self.apply(|state| {
            let mut made_all = Vec::new();
            let mut holes_made: Vec<serde_json::Value> = Vec::new();
            for plan in &plans {
                // A hole two connectors of `each` both need is cut once.
                let holes: Vec<Hole> = plan
                    .holes
                    .iter()
                    .filter(|h| !holes_made.contains(&h.def))
                    .cloned()
                    .collect();
                holes_made.extend(holes.iter().map(|h| h.def.clone()));
                made_all.push(make_connector(state, plan, &holes, active)?);
            }
            let (made, occurrence, part, adds) = made_all[0].clone();
            let joint = state
                .assembly
                .component(made)
                .and_then(|c| c.build.as_ref())
                .and_then(|r| r.joint);
            let name = state.assembly.name(made);
            let members = if made_all.len() > 1 {
                made_all.iter().map(|m| m.0).collect()
            } else {
                Vec::new()
            };
            Ok((
                label,
                Placed {
                    component: Some(made),
                    occurrence: Some(occurrence),
                    name,
                    features: vec![part],
                    joint,
                    bound: Vec::new(),
                    adds,
                    warnings: plan.warnings.clone(),
                    place: "junction",
                    fits: None,
                    set: Vec::new(),
                    members,
                    ..Placed::default()
                },
            ))
        })
    }

    fn plan_connects(&self, input: &ConnectInput) -> Result<Vec<ConnectPlan>, ModelError> {
        if input.slot != Some(SlotChoice::Each) {
            return Ok(vec![self.plan_connect(input)?]);
        }
        let mut one = input.clone();
        let mut plans: Vec<ConnectPlan> = Vec::new();
        let mut n = 1;
        loop {
            one.slot = Some(SlotChoice::Number(n));
            let plan = self.plan_connect(&one)?;
            // The next one's fasteners keep clear of its (mitcad#3655).
            one.aside.beside.extend(plan.solids.iter().cloned());
            let slots = plan.slots;
            plans.push(plan);
            if n >= slots {
                return Ok(plans);
            }
            n += 1;
        }
    }

    fn edit_connector(
        &mut self,
        component: ComponentUid,
        input: &crate::place::EditInput,
    ) -> Result<Option<Vec<String>>, ModelError> {
        if input.flip.is_none() && input.slot.is_none() {
            return Ok(None);
        }
        let Some(info) = self.part_info(component) else {
            return Ok(None);
        };
        if info.record.role != BuildRole::Connector {
            if input.slot.is_some() {
                return Err(refuse(format!(
                    "{} is no connector: Slot is a connector's",
                    info.name
                )));
            }
            return Ok(None);
        }
        // A connection's Flip (mitcad#7472): made again the other way round.
        if let Some(record) = info.record.connection.clone() {
            if input.slot.is_some() {
                return Err(refuse(format!(
                    "{} is on every slot its connection needs: it has no Slot",
                    info.name
                )));
            }
            let flip = input.flip.unwrap_or(info.record.connector_flip);
            if flip != info.record.connector_flip {
                crate::connection::ConnectionBuild::build_connection(
                    self,
                    &ConnectInput {
                        junction: info.record.junction.clone().unwrap_or_default(),
                        connection: Some(crate::ConnectionInput {
                            library: record.library.clone(),
                            url: record.url.clone(),
                            rev: record.rev.clone(),
                            id: record.id.clone(),
                            mounted: record.mounted,
                            flip,
                            standards_region: record.standards_region,
                        }),
                        replace: true,
                        ..ConnectInput::default()
                    },
                )?;
            }
            return Ok(Some(vec!["flip".to_owned()]));
        }
        let (Some(junction), Some(joint), Some(id), Some(part)) = (
            info.record.junction.clone(),
            info.record.joint,
            info.record.source,
            info.part,
        ) else {
            return Err(refuse(format!(
                "{} is not placed at a junction: it has no Flip or Slot",
                info.name
            )));
        };
        if input.at.is_some()
            || input.rotate.is_some()
            || input.length.is_some()
            || input.ends.is_some()
            || input.tilt.is_some()
            || input.config.is_some()
            || !input.parameters.is_empty()
            || input.machining.is_some()
        {
            return Err(refuse(
                "a connector's Flip and Slot are edited on their own: send the other fields in another build_edit",
            ));
        }
        let config = info.def.as_ref().and_then(|d| d.config.clone());
        let region = info.record.standards_region();
        let Some(source) = held_source(self, id, config.clone(), region) else {
            return Err(refuse(format!("{}'s source is gone", info.name)));
        };
        // Slot connectors only: timber's are placed by their own rules.
        if source.meta.wood.is_some()
            || source.meta.connector.as_ref().is_some_and(|c| c.is_outer())
        {
            return Err(refuse(format!(
                "{} is no slot connector: it has no Flip or Slot",
                info.name
            )));
        }
        let flip = input.flip.unwrap_or(info.record.connector_flip);
        let slot = input.slot.or(info.record.connector_slot);
        // Its holes are placed anew with it when it has them all.
        let holes: Vec<FeatureUid> = info
            .record
            .adds
            .iter()
            .filter_map(|item| match item {
                BuildItem::Feature(f) => Some(*f),
                BuildItem::Component(_) => None,
            })
            .collect();
        // The hardware it brought, placed anew in its holes over slots
        // where it now stands (mitcad#3653), when all of it can go.
        let old: Vec<ComponentUid> = info
            .record
            .adds
            .iter()
            .filter_map(|item| match item {
                BuildItem::Component(c) => Some(*c),
                BuildItem::Feature(_) => None,
            })
            .collect();
        let removals: Vec<RemovePlan> = old
            .iter()
            .filter_map(|c| self.plan_remove(*c).ok())
            .collect();
        let refit = !old.is_empty() && removals.len() == old.len();
        let path = self
            .placed_in_host(component)
            .ok_or_else(|| refuse(format!("{} is not placed in the BUILD host", info.name)))?;
        let active = self.build_host();
        let plan = self.plan_connect(&ConnectInput {
            junction,
            part: PartInput {
                source: Some(id),
                config,
                standards_region: region,
                ..PartInput::default()
            },
            fasteners: refit,
            machining: !holes.is_empty(),
            flip,
            slot: slot.map(SlotChoice::Number),
            // Its old fasteners go: the new ones need not clear them.
            aside: Aside {
                gone: old.iter().copied().filter(|_| refit).collect(),
                beside: Vec::new(),
            },
            ..ConnectInput::default()
        })?;
        let mut def = joint_input(self, joint)
            .ok_or_else(|| refuse(format!("{}'s joint is gone", info.name)))?;
        let piece = &plan.connector;
        if let Some(own) = &piece.own {
            def.a.geometry = GeomRef::Mount {
                feature: part,
                name: own.clone(),
            };
        }
        def.b = piece.b.clone();
        def.flip = piece.flip;
        def.angle = (piece.angle.abs() > 1e-12).then_some(ValueInput::Number(piece.angle));
        if let Some((motion, value)) = &piece.slide_value {
            def.position.insert(*motion, value.clone());
        }
        let mut hole_defs = Vec::new();
        if holes.len() == plan.holes.len() {
            for (uid, hole) in holes.iter().zip(&plan.holes) {
                let hole_def: FeatureDef<ValueInput> = serde_json::from_value(hole.def.clone())
                    .map_err(|e| refuse(format!("the connector's hole: {e}")))?;
                hole_defs.push((*uid, hole_def));
            }
        }
        let mut changed = Vec::new();
        if input.flip.is_some() {
            changed.push("flip".to_owned());
        }
        if input.slot.is_some() {
            changed.push("slot".to_owned());
        }
        let label = format!("Edit {}", info.name);
        self.apply(|state| {
            state.edit_feature(joint, &FeatureDef::Joint(def.clone()))?;
            for (uid, hole_def) in &hole_defs {
                state.edit_feature(*uid, hole_def)?;
            }
            let mut adds = Vec::new();
            if refit {
                for plan in &removals {
                    apply_remove(state, plan)?;
                }
                adds = make_fasteners(state, &plan.fasteners, component, &path, part, active)?;
            }
            if let Some(record) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.build.as_mut())
            {
                record.connector_flip = flip;
                record.connector_slot = slot;
                if refit {
                    record
                        .adds
                        .retain(|item| !matches!(item, BuildItem::Component(c) if old.contains(c)));
                    record.adds.extend(adds);
                }
            }
            Ok((label, ()))
        })?;
        Ok(Some(changed))
    }

    fn build_upgrade(&mut self) -> Result<Vec<ComponentUid>, ModelError> {
        // A connector or a connector's fastener without a rule in its
        // record was placed by the first rule.
        let first: Vec<(ComponentUid, BuildRecord)> = self
            .assembly()
            .components
            .iter()
            .filter_map(|c| Some((c.uid, c.build.clone()?)))
            .filter(|(_, r)| {
                r.rule.is_none()
                    && ((r.role == BuildRole::Connector && r.junction.is_some())
                        || (r.role == BuildRole::Fastener && r.added_by.is_some()))
            })
            .collect();
        // Fasteners of the current rule held the wrong way (mitcad#2001).
        let reversed = reversed_fasteners(self);
        if first.is_empty() && reversed.is_empty() {
            return fill_holes(self, Vec::new());
        }
        // A test hook (mitcad#1151): with MITCAD_TEST_BUILD_UPGRADE_REFUSED
        // set, a design with parts of the first rule is refused as an edit
        // the document refuses would be, so that the callers' handling of
        // a refused upgrade (the design still opens) can be tested.
        if !first.is_empty() && std::env::var_os("MITCAD_TEST_BUILD_UPGRADE_REFUSED").is_some() {
            return Err(refuse(
                "placing the connectors again is refused (MITCAD_TEST_BUILD_UPGRADE_REFUSED)",
            ));
        }
        let connectors: BTreeSet<ComponentUid> = first
            .iter()
            .filter_map(|(c, r)| match r.role {
                BuildRole::Connector => Some(*c),
                _ => r.added_by,
            })
            .collect();
        // Where they are needs the geometry.
        self.recompute();
        let host = self.host_placement();
        let mut edits: Vec<(FeatureUid, JointDef<ValueInput>)> = Vec::new();
        let mut moved = Vec::new();
        let mut marked = Vec::new();
        for (c, joint, def) in reversed {
            edits.push((joint, def));
            moved.push(c);
        }
        for connector in connectors {
            let Some(info) = self.part_info(connector) else {
                continue;
            };
            let Some(id) = info.record.source else {
                continue;
            };
            let config = info.def.as_ref().and_then(|d| d.config.clone());
            let region = info.record.standards_region();
            let Some(source) = held_source(self, id, config.clone(), region) else {
                continue;
            };
            // Slot connectors only: timber's are placed by their own rules.
            if source.meta.role != BuildRole::Connector
                || source.meta.wood.is_some()
                || source.meta.connector.as_ref().is_some_and(|c| c.is_outer())
            {
                continue;
            }
            // The connector, while it is where the first rule put it.
            if info.record.rule.is_none()
                && let (Some(junction), Some(joint)) = (&info.record.junction, info.record.joint)
            {
                let input = ConnectInput {
                    junction: junction.clone(),
                    part: PartInput {
                        source: Some(id),
                        config: config.clone(),
                        ..PartInput::default()
                    },
                    fasteners: false,
                    machining: false,
                    ..ConnectInput::default()
                };
                let at = world_of(self, &info);
                if let (Ok(old), Ok(new)) = (
                    self.plan_connect_by(&input, ConnectRule::First),
                    self.plan_connect_by(&input, ConnectRule::Current),
                ) && same_place(&at, &host.after(&old.placement))
                {
                    if !same_place(&at, &host.after(&new.placement))
                        && let Some(mut def) = joint_input(self, joint)
                    {
                        let piece = &new.connector;
                        def.b = piece.b.clone();
                        def.flip = piece.flip;
                        def.angle =
                            (piece.angle.abs() > 1e-12).then_some(ValueInput::Number(piece.angle));
                        if let Some((motion, value)) = &piece.slide_value {
                            def.position.insert(*motion, value.clone());
                        }
                        edits.push((joint, def));
                        moved.push(connector);
                    }
                    marked.push(connector);
                }
            }
            // Its fasteners, while their joints are as the first rule made
            // them (flipped, held by their own frames as they are).
            let Ok((mounts, bodies)) = evaluated_bodies(self, &source, &[]) else {
                continue;
            };
            let washer_of = |frame: &str| -> Option<String> {
                let meta = source.meta.connector.as_ref()?;
                let f = meta
                    .fasteners
                    .iter()
                    .find(|f| f.frame == frame || f.frames.iter().any(|h| h == frame))?;
                Some(f.washer.as_ref()?.component.clone())
            };
            // Each frame's hardware: (component, joint, its definition,
            // what it is).
            let mut by_frame: BTreeMap<String, Vec<HeldJoint>> = BTreeMap::new();
            for (c, r) in first.iter().filter(|(_, r)| r.added_by == Some(connector)) {
                let (Some(joint), Some(fid)) = (r.joint, r.source) else {
                    continue;
                };
                let Some(def) = joint_input(self, joint) else {
                    continue;
                };
                if !def.flip || def.a.frame_override.is_some() {
                    continue;
                }
                let GeomRef::Mount { name: frame, .. } = &def.b.geometry else {
                    continue;
                };
                let fconfig = self
                    .part_info(*c)
                    .and_then(|i| i.def.and_then(|d| d.config));
                let Some(used) = held_source(self, fid, fconfig, r.standards_region()) else {
                    continue;
                };
                let Ok((_, fbounds)) = evaluated(self, &used, &[]) else {
                    continue;
                };
                let own = match &def.a.geometry {
                    GeomRef::Mount { name, .. } => Some(name.as_str()),
                    _ => None,
                };
                let in_slot = own.is_some_and(|name| {
                    used.meta
                        .frames
                        .iter()
                        .any(|f| f.name == name && f.kind == "slot")
                });
                let along = bears_along_z(&used, own);
                let kind = if in_slot {
                    Hardware::Nut
                } else if washer_of(frame).is_some_and(|w| w == used.def.library.component) {
                    Hardware::Washer
                } else {
                    Hardware::Screw
                };
                by_frame.entry(frame.clone()).or_default().push((
                    *c,
                    joint,
                    def.clone(),
                    Held {
                        kind,
                        in_slot,
                        along,
                        bounds: fbounds,
                    },
                ));
            }
            for (frame, hardware) in by_frame {
                let Some(at) = mounts.get(&frame) else {
                    continue;
                };
                let held: Vec<Held> = hardware
                    .iter()
                    .map(|(_, _, _, h)| Held {
                        kind: h.kind,
                        in_slot: h.in_slot,
                        along: h.along,
                        bounds: h.bounds,
                    })
                    .collect();
                let (ways, _) = holds(self, &bodies, at, &held);
                for ((c, joint, mut def, _), (flip, own_override)) in hardware.into_iter().zip(ways)
                {
                    if def.flip != flip || def.a.frame_override != own_override {
                        def.flip = flip;
                        def.a.frame_override = own_override;
                        edits.push((joint, def));
                        moved.push(c);
                    }
                    marked.push(c);
                }
            }
        }
        if edits.is_empty() {
            return fill_holes(self, Vec::new());
        }
        self.apply(|state| {
            for (joint, def) in &edits {
                state.edit_feature(*joint, &FeatureDef::Joint(def.clone()))?;
            }
            for c in &marked {
                if let Some(record) = state
                    .assembly
                    .component_mut(*c)
                    .and_then(|c| c.build.as_mut())
                {
                    record.rule = Some(CONNECT_RULE);
                }
            }
            Ok(("Place connectors by the current rule".to_owned(), ()))
        })?;
        fill_holes(self, moved)
    }

    fn plan_panel(&self, input: &PanelInput) -> Result<PanelPlan, ModelError> {
        let source = self.source_use(&input.part)?;
        let label = source.def.label();
        if source.meta.role != BuildRole::Panel {
            return Err(refuse(format!("{label} is no panel")));
        }
        let panel = source.meta.panel.clone().unwrap_or_default();
        // A sheet laid on members' faces (mitcad#478).
        if panel.on_face() {
            return self.plan_face_sheet(input, source);
        }
        let geometry = input
            .at
            .geometry
            .clone()
            .ok_or_else(|| refuse("pick a face of one of the frame's profiles"))?;
        let path = self.path_from_host(&input.at.occurrence)?;
        let target = self
            .target(&path)
            .ok_or_else(|| refuse("pick a face of one of the frame's profiles"))?;
        let point_local = input
            .at
            .point
            .map(|p| inverse(&target.placement).apply_point(p));
        let face = match &geometry {
            GeomRef::Face { body, face } => Some((*body, face.clone())),
            _ => None,
        };
        let slot = match &geometry {
            GeomRef::Mount { name, .. } if target.info.frame_kind(name) == "slot" => name.clone(),
            _ => self.pick_slot_of(&target, face.as_ref(), point_local)?,
        };
        let s1 = target
            .frame(&slot)
            .ok_or_else(|| refuse(format!("{} has no frame {slot}", target.info.name)))?;
        let [o1, x1, y1, z1] = parts(&s1);
        let pick = input.at.point.unwrap_or(o1);
        let along_pick = dot(sub(pick, o1), x1);
        let mut warnings = Vec::new();
        // Thickness and the other values.
        let mut values = input.parameters.clone();
        let mut chosen =
            crate::parts::source_option_values(self, &source.def, &input.parameters)?.values;
        let design = source
            .def
            .design
            .state()
            .map_err(|e| refuse(format!("{label}: {e}")))?;
        let parameter =
            |name: &Option<String>| name.clone().filter(|n| design.parameters.find(n).is_some());
        if let Some(thickness) = &input.thickness {
            match panel
                .thickness
                .as_ref()
                .map(|t| t.text())
                .filter(|t| design.parameters.find(t.trim()).is_some())
            {
                Some(name) => {
                    let size = PartValue::Number(value_in(self, thickness, Unit::MM)?);
                    chosen.push((name.trim().to_owned(), size));
                    values.insert(name.trim().to_owned(), thickness.clone());
                }
                None => warnings.push(format!("{label} has a fixed thickness")),
            }
        }
        let width_param = parameter(&panel.width);
        let height_param = parameter(&panel.height);
        let depth = target.info.meta.slot_depth();
        let clearance = panel.clearance();
        let into = 2.0 * (depth - clearance);
        let parts_info = self.build_parts_info();
        let mut bounds = Vec::new();
        let fits;
        let reason;
        let width;
        let height;
        let mut clamp_span: Option<(f64, f64)> = None;
        let placement;
        if panel.on_surface() {
            // On the face, held by clamps, at the size of the frame around
            // it where its sizes are parameters: across from the outer
            // side of the picked profile to that of the profile across,
            // along between the outer sides of the profiles beside (bound
            // lengths through those profiles keep it so).
            let (_, pbounds) = evaluated(self, &source, &chosen)?;
            let b = pbounds.unwrap_or(BoundingBox {
                min: [0.0; 3],
                max: [0.0; 3],
            });
            let mut w = b.max[0] - b.min[0];
            let mut h = b.max[1] - b.min[1];
            let thickness = b.max[2] - b.min[2];
            let mut centre_u = along_pick;
            let mut centre_v = 0.0;
            match surface_extent(self, &parts_info, &target, &s1, along_pick)? {
                Some((across, along)) => {
                    centre_v = (across.min + across.max) / 2.0;
                    if let Some(name) = &height_param {
                        h = across.max - across.min;
                        values.insert(name.clone(), ValueInput::Number(h));
                        if let Some((from, to, behind)) = across.bound {
                            bounds.push(PanelBound {
                                parameter: name.clone(),
                                from,
                                to,
                                mode: BoundMode::Through,
                                add: behind,
                                first: h,
                            });
                        }
                    }
                    if along.bound.is_none() {
                        warnings.push(
                            "no profiles beside: the panel is as long as the profile".to_owned(),
                        );
                    }
                    centre_u = (along.min + along.max) / 2.0;
                    if let Some(name) = &width_param {
                        w = along.max - along.min;
                        values.insert(name.clone(), ValueInput::Number(w));
                        if let Some((from, to, behind)) = along.bound {
                            bounds.push(PanelBound {
                                parameter: name.clone(),
                                from,
                                to,
                                mode: BoundMode::Through,
                                add: behind,
                                first: w,
                            });
                        }
                    }
                }
                None => {
                    warnings.push("no frame around the face: the panel keeps its size".to_owned())
                }
            }
            width = w;
            height = h;
            let centre = add(
                add(add(o1, scale(x1, centre_u)), scale(y1, centre_v)),
                scale(z1, thickness / 2.0),
            );
            placement = mitcad_model::internal::joints::frame(centre, x1, z1);
            // The clamps hold its edge along the picked profile, within that
            // profile.
            let mut lo = centre_u - w / 2.0;
            let mut hi = centre_u + w / 2.0;
            if let Some(own) = self.part_bounds(target.info.component) {
                let (near, far) = box_along(&own, &target.placement, o1, x1);
                lo = lo.max(near);
                hi = hi.min(far);
            }
            clamp_span = Some((lo, hi));
            fits = true;
            reason = String::new();
        } else {
            // The profile across the frame, and those beside.
            let across = facing_slot(
                self,
                &parts_info,
                target.info.component,
                add(o1, scale(x1, along_pick)),
                z1,
                y1,
            )
            .ok_or_else(|| {
                refuse(format!(
                    "the face is not inside a frame: no profile faces {} across it",
                    target.info.name
                ))
            })?;
            let inner_h = dot(sub(across.frame.translation, o1), z1);
            let middle = add(add(o1, scale(x1, along_pick)), scale(z1, inner_h / 2.0));
            let left = facing_slot(
                self,
                &parts_info,
                target.info.component,
                middle,
                scale(x1, -1.0),
                y1,
            );
            let right = facing_slot(self, &parts_info, target.info.component, middle, x1, y1);
            let (inner_w, centre_x) = match (&left, &right) {
                (Some(l), Some(r)) => {
                    let dl = dot(sub(middle, l.frame.translation), x1);
                    let dr = dot(sub(r.frame.translation, middle), x1);
                    (dl + dr, along_pick + (dr - dl) / 2.0)
                }
                _ => {
                    warnings.push("no profiles beside: the panel keeps its width".to_owned());
                    (f64::NAN, along_pick)
                }
            };
            height = inner_h + into;
            width = if inner_w.is_finite() {
                inner_w + into
            } else {
                f64::NAN
            };
            // Values of the sizes, bound to the frame where they are
            // parameters; a fixed one must fit.
            let (pmounts, pbounds) = evaluated(self, &source, &chosen)?;
            let _ = pmounts;
            let actual = pbounds.map(|b| [b.max[0] - b.min[0], b.max[1] - b.min[1]]);
            let mut problems = Vec::new();
            // Whole messages for the width and the height, no English word
            // as a parameter (mitcad#4616).
            let mut check_fixed = |height: bool, inner: f64, size: Option<f64>| {
                let (Some(size), true) = (size, inner.is_finite()) else {
                    return;
                };
                let shown = mitcad_model::internal::build::round(size);
                if size <= inner + 1e-6 {
                    let between = mitcad_model::internal::build::round(inner);
                    problems.push(if height {
                        format!(
                            "its height of {shown} mm does not reach into the slots ({between} mm \
                             between the profiles)"
                        )
                    } else {
                        format!(
                            "its width of {shown} mm does not reach into the slots ({between} mm \
                             between the profiles)"
                        )
                    });
                } else if size > inner + into + 1e-6 {
                    let taken = mitcad_model::internal::build::round(inner + into);
                    problems.push(if height {
                        format!(
                            "its height of {shown} mm is more than the {taken} mm the slots take"
                        )
                    } else {
                        format!(
                            "its width of {shown} mm is more than the {taken} mm the slots take"
                        )
                    });
                }
            };
            match &width_param {
                Some(name) if width.is_finite() => {
                    values.insert(name.clone(), ValueInput::Number(width));
                    if let (Some(l), Some(r)) = (&left, &right) {
                        bounds.push(PanelBound {
                            parameter: name.clone(),
                            from: l.origin.clone(),
                            to: BoundTo {
                                occurrence: r.origin.occurrence.clone(),
                                geometry: r.origin.geometry.clone(),
                            },
                            mode: BoundMode::Face,
                            add: into,
                            first: width,
                        });
                    }
                }
                Some(_) => {}
                None => check_fixed(false, inner_w, actual.map(|a| a[0])),
            }
            match &height_param {
                Some(name) => {
                    values.insert(name.clone(), ValueInput::Number(height));
                    bounds.push(PanelBound {
                        parameter: name.clone(),
                        from: origin_of(&path, target.part()?, &slot),
                        to: BoundTo {
                            occurrence: across.origin.occurrence.clone(),
                            geometry: across.origin.geometry.clone(),
                        },
                        mode: BoundMode::Face,
                        add: into,
                        first: height,
                    });
                }
                None => check_fixed(true, inner_h, actual.map(|a| a[1])),
            }
            fits = problems.is_empty();
            reason = problems.join("; ");
            let centre = add(add(o1, scale(x1, centre_x)), scale(z1, inner_h / 2.0));
            placement = mitcad_model::internal::joints::frame(centre, x1, y1);
        }
        // The middle of the design's box at its new sizes goes there (a
        // design drawn from its corner, or extruded from its XY plane, too).
        let sized = crate::parts::source_option_values(self, &source.def, &values)?.values;
        let placement = match evaluated(self, &source, &sized)?.1 {
            Some(b) => {
                let middle = std::array::from_fn(|i| -(b.min[i] + b.max[i]) / 2.0);
                placement.after(&Transform::translation(middle))
            }
            None => placement,
        };
        // Joined to the picked profile where it goes: its design's origin
        // on the frame of the panel's middle (x along the profile).
        let local = inverse(&target.placement).after(&placement);
        let [lo, lx, _, lz] = parts(&local);
        let b = JointOrigin {
            occurrence: OccurrencePath(path.clone()),
            geometry: GeomRef::Mount {
                feature: target.part()?,
                name: slot.clone(),
            },
            direction: None,
            frame_override: Some(FrameOverride {
                origin: Some(lo),
                z_axis: Some(lz),
                x_axis: Some(lx),
                shift: None,
                relative: None,
                thread_end: false,
            }),
        };
        let (designation, standard) = source.named(&sized.into_iter().collect());
        let name = input.name.clone().unwrap_or_else(|| {
            if designation.is_empty() {
                label.clone()
            } else {
                designation.clone()
            }
        });
        // A surface panel's clamps, at its ends along the profile.
        let mut clamps = Vec::new();
        if panel.on_surface()
            && let Some(clamp) = &panel.clamp
        {
            let part = request_of(clamp, &source.def.library, source.region);
            match self.fastener_source(&part) {
                Ok(used) => {
                    let (cmounts, cbounds) = evaluated(self, &used, &[])?;
                    let own = crate::place::own_frame(&used.meta, &cmounts, &["slot", "face"])
                        .or_else(|| cmounts.keys().next().cloned());
                    // Inset by the clamp's own reach along the slot from
                    // its frame, so that it stays on the profile.
                    let reach = match (own.as_ref().and_then(|n| cmounts.get(n)), &cbounds) {
                        (Some(frame), Some(b)) => {
                            let (near, far) = box_along(
                                b,
                                &Transform::IDENTITY,
                                frame.translation,
                                x_axis(frame),
                            );
                            near.abs().max(far.abs())
                        }
                        _ => 0.0,
                    };
                    let (lo, hi) =
                        clamp_span.unwrap_or((along_pick - width / 2.0, along_pick + width / 2.0));
                    let at = if hi - lo > 2.0 * reach {
                        vec![lo + reach, hi - reach]
                    } else {
                        vec![(lo + hi) / 2.0]
                    };
                    for tx in at {
                        let record = BuildRecord {
                            role: BuildRole::Fastener,
                            standard: used.standard(&BTreeMap::new()),
                            ..BuildRecord::default()
                        };
                        clamps.push(Piece {
                            source: used.clone(),
                            values: BTreeMap::new(),
                            name: used.def.label(),
                            kind: JointKind::Slider,
                            slide: SlideAxis::X,
                            own: own.clone(),
                            own_override: None,
                            b: origin_of(&path, target.part()?, &slot),
                            flip: true,
                            angle: 0.0,
                            slide_value: Some((Motion::Tx, ValueInput::Number(tx))),
                            record,
                        });
                    }
                }
                Err(e) => warnings.push(format!("the clamps are left out: {e}")),
            }
        }
        Ok(PanelPlan {
            panel: Piece {
                source,
                values,
                name,
                kind: JointKind::Rigid,
                slide: SlideAxis::Z,
                own: None,
                own_override: None,
                b,
                flip: false,
                angle: 0.0,
                slide_value: None,
                record: BuildRecord {
                    role: BuildRole::Panel,
                    standard,
                    ..BuildRecord::default()
                },
            },
            bounds,
            clamps,
            fits,
            reason,
            width,
            height,
            placement,
            warnings,
            designation,
        })
    }

    fn build_panel(&mut self, input: &PanelInput) -> Result<Placed, ModelError> {
        let plan = self.plan_panel(input)?;
        let active = self.build_host();
        self.state().editable(active)?;
        let label = format!("Place {}", plan.panel.name);
        self.apply(|state| {
            let (made, occurrence, part) = make_piece(state, &plan.panel, active)?;
            let mut bound = Vec::new();
            for b in &plan.bounds {
                let ray = crate::place::RayPlan {
                    from: b.from.clone(),
                    shift: [0.0; 3],
                    shift_by_joint: false,
                    slide_extra: 0.0,
                    direction: RayDirection::default(),
                    start: [0.0; 3],
                    along: crate::geometry::Z,
                };
                let uid = add_bound(
                    state,
                    active,
                    part,
                    &b.parameter,
                    &ray,
                    None,
                    &b.to,
                    b.mode,
                    Some(ValueInput::Number(b.add)),
                    b.first,
                )?;
                bound.push(uid);
            }
            let mut adds = Vec::new();
            for clamp in &plan.clamps {
                let mut clamp = clamp.clone();
                clamp.record.added_by = Some(made);
                let (c, _, _) = make_piece(state, &clamp, active)?;
                adds.push(BuildItem::Component(c));
            }
            let record = state
                .assembly
                .component_mut(made)
                .and_then(|c| c.build.as_mut())
                .expect("made");
            record.bound = bound.clone();
            record.adds = adds.clone();
            let joint = record.joint;
            let name = state.assembly.name(made);
            Ok((
                label,
                Placed {
                    component: Some(made),
                    occurrence: Some(occurrence),
                    name,
                    features: vec![part],
                    joint,
                    bound,
                    adds,
                    warnings: plan.warnings.clone(),
                    place: "panel",
                    fits: Some((plan.fits, plan.reason.clone())),
                    set: Vec::new(),
                    members: Vec::new(),
                    ..Placed::default()
                },
            ))
        })
    }

    fn build_remove_with(
        &mut self,
        component: &str,
        set: bool,
    ) -> Result<RemoveResult, ModelError> {
        let component = self.component_by_ref(component)?;
        let mut targets = vec![component];
        // A timber frame goes whole, with its fasteners (mitcad#479).
        let frame = self.frame_lead(component).filter(|_| set);
        // Its own component goes with it when nothing else is left in it
        // (mitcad#522).
        let mut frame_component = None;
        if let Some(lead) = frame {
            targets = self.frame_fasteners(lead);
            targets.extend(self.frame_members(lead));
            frame_component = self.frame_component(lead);
        } else if set {
            let lead = self
                .part_info(component)
                .and_then(|i| i.record.set)
                .unwrap_or(component);
            // With the fasteners it was fastened to its hosts with
            // (mitcad#497).
            targets = self.set_fasteners(lead);
            targets.extend(self.set_members(lead));
            if targets.is_empty() {
                targets = vec![component];
            }
        }
        let mut plans = Vec::new();
        for c in &targets {
            plans.push(self.plan_remove(*c)?);
        }
        let label = match plans.as_slice() {
            [one] => format!("Remove {}", one.name),
            _ => format!("Remove {} x{}", plans[0].name, plans.len()),
        };
        // The joints of the members left that met a member going along a
        // sketch line (mitcad#2234): left square, in the same undo step.
        let orphaned = crate::conditions::ConditionsCrateOps::orphaned_joints(self, &targets);
        let depth = self.undo_depth();
        let held = self.held_sides();
        let mut removed = self.apply_deletion(|state| {
            let mut out = RemoveResult::default();
            let mut freed_of = Vec::new();
            for plan in &plans {
                let removed = apply_remove(state, plan)?;
                out.components.extend(removed.components);
                out.features.extend(removed.features);
                out.detached.extend(removed.detached);
                for c in removed.freed {
                    freed_of.push((c, plan.name.clone()));
                }
            }
            // With the sides of the joints that went, what is joined to them
            // stays where it is (mitcad#7950).
            state.hold_sides(out.features.iter().copied(), &BTreeSet::new(), &held);
            // The parts that stayed, freed of what went, in words
            // (mitcad#1811); one a later plan removed is not among them.
            for (c, from) in freed_of {
                if !state.assembly.exists(c) || out.freed.contains(&c) {
                    continue;
                }
                out.freed.push(c);
                out.notices.push(freed_notice(state, c, &from));
            }
            if let Some(c) = frame_component.filter(|c| {
                state.assembly.exists(*c)
                    && state.assembly.children(*c).next().is_none()
                    && !state.features.iter().any(|f| f.component == *c)
            }) {
                out.features
                    .extend(state.delete_components(BTreeSet::from([c])));
                // Not listed in `components`: those are the BUILD parts removed.
            }
            Ok((label.clone(), out))
        })?;
        if !orphaned.is_empty() {
            let writes: Vec<crate::conditions::EndWrite> =
                orphaned.iter().map(|(w, _)| w.clone()).collect();
            // The members are gone either way: joints that cannot be left
            // square are said, not a failure of the removal.
            match crate::conditions::ConditionsCrateOps::write_joints(self, &writes, &label) {
                Ok(()) => {
                    self.merge_undo(depth, &label);
                    removed.notices.extend(
                        orphaned
                            .into_iter()
                            .map(|(_, said)| mitcad_model::Notice::info(said)),
                    );
                }
                Err(e) => removed.notices.push(mitcad_model::Notice::warning(format!(
                    "The joints that met the removed members are kept: {e}"
                ))),
            }
        }
        Ok(removed)
    }
}

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub(crate) trait ConnectCrateOps<K: Kernel> {
    /// A source for a part reference, also one without `build` (a screw
    /// of a fastener library), named by its library or by its source.
    fn fastener_source(&self, part: &PartInput) -> Result<SourceUse, ModelError>;

    /// The slot of a picked face (see `place.rs`).
    fn pick_slot_of(
        &self,
        target: &crate::place::Target,
        face: Option<&(mitcad_model::ids::BodyUid, mitcad_model::topo::FaceName)>,
        point: Option<V3>,
    ) -> Result<String, ModelError>;

    /// What removing a BUILD part takes with it, planned against the
    /// document as it is.
    fn plan_remove(&self, component: ComponentUid) -> Result<RemovePlan, ModelError>;
}

impl<K: Kernel> ConnectCrateOps<K> for Document<K> {
    fn fastener_source(&self, part: &PartInput) -> Result<SourceUse, ModelError> {
        match self.source_use(part) {
            Ok(source) => Ok(source),
            Err(_) if part.source.is_none() => {
                let (Some(library), Some(component)) = (&part.library, &part.component) else {
                    return Err(refuse("a fastener names its library and component"));
                };
                // A source the design holds already, at that version: no
                // library is read (offline, or mitcad-cli without fetched
                // libraries; mitcad#1115).
                if let Some(rev) = &part.rev
                    && let Some(id) = self.state().library_sources.find(library, component, rev)
                {
                    let held = PartInput {
                        source: Some(id),
                        ..part.clone()
                    };
                    if let Ok(source) = self.source_use(&held) {
                        return Ok(source);
                    }
                    let def = self
                        .state()
                        .library_sources
                        .get(id)
                        .cloned()
                        .expect("found");
                    return Ok(SourceUse {
                        meta: BuildMeta {
                            role: BuildRole::Fastener,
                            ..BuildMeta::default()
                        },
                        def,
                        new: false,
                        config: part.config.clone(),
                        region: part.standards_region,
                    });
                }
                let resolver = self
                    .link_resolver()
                    .ok_or_else(|| refuse("no component libraries are set up here"))?;
                let read = resolver
                    .library_source(&LibraryRequest {
                        library: library.clone(),
                        url: part.url.clone(),
                        rev: part.rev.clone().unwrap_or_else(|| "HEAD".to_owned()),
                        component: component.clone(),
                    })
                    .map_err(refuse)?;
                let state = self.state();
                let (def, new) =
                    match state
                        .library_sources
                        .find(&read.library, &read.component, &read.rev)
                    {
                        Some(id) => {
                            let mut kept = state.library_sources.get(id).cloned().expect("found");
                            // Saved without its rows' standards: the one of
                            // the region is among them (mitcad#7938).
                            if part.standards_region.is_some() {
                                kept.take_rows(&read);
                            }
                            (kept, false)
                        }
                        None => (
                            LibrarySourceDef::from_library(state.library_sources.next_id(), &read)
                                .map_err(refuse)?,
                            true,
                        ),
                    };
                Ok(SourceUse {
                    meta: BuildMeta {
                        role: BuildRole::Fastener,
                        ..BuildMeta::default()
                    },
                    def,
                    new,
                    config: part.config.clone(),
                    region: part.standards_region,
                })
            }
            // A source of the design named by its id (Mount Component's
            // Screw, once the design holds that screw): without `build` a
            // fastener, as when its library names it (mitcad#7314).
            Err(e) => {
                let held = part
                    .source
                    .filter(|_| part.section.is_none())
                    .and_then(|id| self.state().library_sources.get(id).cloned());
                match held {
                    Some(def) if def.build.is_none() => Ok(SourceUse {
                        meta: BuildMeta {
                            role: BuildRole::Fastener,
                            ..BuildMeta::default()
                        },
                        def,
                        new: false,
                        config: part.config.clone(),
                        region: part.standards_region,
                    }),
                    _ => Err(e),
                }
            }
        }
    }

    fn pick_slot_of(
        &self,
        target: &crate::place::Target,
        face: Option<&(mitcad_model::ids::BodyUid, mitcad_model::topo::FaceName)>,
        point: Option<V3>,
    ) -> Result<String, ModelError> {
        let mut slots = target.info.slots();
        if let Some((body, face)) = face
            && let Some(shape) = self.body_shape(*body)
            && let Ok(mitcad_model::datum::SurfaceGeometry::Plane { normal, .. }) =
                self.kernel().face_geometry(shape, face)
            && let Some(n) = unit(normal)
        {
            slots.retain(|(_, t)| dot(z_axis(t), n) > 1.0 - 1e-6);
        }
        if let Some(p) = point {
            let distance = |t: &Transform| {
                let [o, x, _, _] = parts(t);
                let d = sub(p, o);
                norm(sub(d, scale(x, dot(d, x))))
            };
            slots.sort_by(|a, b| distance(a.1).total_cmp(&distance(b.1)));
        }
        slots
            .first()
            .map(|(n, _)| (*n).clone())
            .ok_or_else(|| refuse(format!("the face of {} has no slot", target.info.name)))
    }

    fn plan_remove(&self, component: ComponentUid) -> Result<RemovePlan, ModelError> {
        let info = self.part_info(component).ok_or_else(|| {
            refuse(format!(
                "{} is no BUILD part",
                self.assembly().name(component)
            ))
        })?;
        // What goes with it.
        let mut components = BTreeSet::from([component]);
        let mut features = BTreeSet::new();
        for item in &info.record.adds {
            match item {
                BuildItem::Component(c) => {
                    components.insert(*c);
                }
                BuildItem::Feature(f) => {
                    features.insert(*f);
                }
            }
        }
        // Fasteners it added that its record has lost.
        for c in &self.assembly().components {
            if c.build
                .as_ref()
                .is_some_and(|b| b.added_by == Some(component))
            {
                components.insert(c.uid);
            }
        }
        // The frame plates on what goes, with their bolts (mitcad#7286).
        crate::frame_plate::plates_of_removed(self, &mut components, &mut features);
        // Other parts' bound lengths that end on (or start from) what goes.
        let mut others = Vec::new();
        for part in self.build_parts_info() {
            if components.contains(&part.component) {
                continue;
            }
            for bound in &part.record.bound {
                let Some(entry) = self.feature(*bound) else {
                    continue;
                };
                let FeatureDef::BoundLength(b) = &entry.def else {
                    continue;
                };
                let ends_on = |path: &OccurrencePath| {
                    mitcad_model::internal::joints::path_component(
                        self.assembly(),
                        entry.component,
                        &path.0,
                    )
                    .is_ok_and(|c| components.contains(&c))
                };
                if (ends_on(&b.to.occurrence) || ends_on(&b.from.occurrence))
                    && let Some(p) = part.part
                {
                    others.push((part.component, *bound, p));
                }
            }
        }
        // The joints that place what goes, or place something on it. Most
        // go with the derived part their frame is on; one on a design's XY
        // (a panel's, a fastener's without frames) names only the
        // occurrence, which is deleted; one on a face or an edge of what
        // goes (a shaft through its hole) names its occurrence too.
        let removed_parts: BTreeSet<FeatureUid> = components
            .iter()
            .filter_map(|c| self.part_info(*c).and_then(|i| i.part))
            .collect();
        // The other sides of those joints keep where they are (mitcad#1811):
        // a part placed on what goes stays, freed of it; what it was placed
        // on stays too. Side a is the one a joint places.
        let mut sides = Vec::new();
        let mut placed = Vec::new();
        // The paths of the sides that stay: a free part of a flexible
        // occurrence among them stays as that occurrence's own (mitcad#2017).
        let mut paths: Vec<Vec<OccurrenceUid>> = Vec::new();
        for entry in self.features() {
            let FeatureDef::Joint(j) = &entry.def else {
                continue;
            };
            let goes = |side: &JointOrigin| {
                matches!(&side.geometry, GeomRef::Mount { feature, .. } if removed_parts.contains(feature))
                    || mitcad_model::internal::joints::path_component(
                        self.assembly(),
                        entry.component,
                        &side.occurrence.0,
                    )
                    .is_ok_and(|c| components.contains(&c))
                    // On a frame of a component inside one that goes (a
                    // mounted STEP assembly's, mitcad#4345).
                    || side
                        .occurrence
                        .0
                        .first()
                        .and_then(|o| self.assembly().occurrence(*o))
                        .is_some_and(|o| components.contains(&o.component))
            };
            let (a_goes, b_goes) = (goes(&j.a), goes(&j.b));
            if !a_goes && !b_goes {
                continue;
            }
            features.insert(entry.uid);
            // Placed on what goes: side a of a joint whose b goes.
            for (side, gone, on_gone) in [(&j.a, a_goes, b_goes), (&j.b, b_goes, false)] {
                let Some(first) = side.occurrence.0.first() else {
                    continue;
                };
                if gone {
                    continue;
                }
                if !paths.contains(&side.occurrence.0) {
                    paths.push(side.occurrence.0.clone());
                }
                if !sides.contains(first) {
                    sides.push(*first);
                }
                if on_gone && !placed.contains(first) {
                    placed.push(*first);
                }
            }
        }
        let held = self.held_placements(sides.iter().copied());
        let keep: Vec<(OccurrenceUid, Transform)> = sides
            .iter()
            .filter_map(|o| held.get(o).map(|t| (*o, *t)))
            .collect();
        let keep_free = self.held_free_parts(paths.iter().map(Vec::as_slice));
        let freed = placed
            .iter()
            .filter(|o| {
                self.assembly()
                    .occurrence(**o)
                    .is_some_and(|occurrence| !occurrence.grounded)
            })
            .copied()
            .collect();
        Ok(RemovePlan {
            component,
            name: info.name.clone(),
            components,
            features,
            others,
            keep,
            keep_free,
            freed,
        })
    }
}

/// What `build_remove` takes away (one part's): it and what it added, the
/// features that go with them, the other parts' bound lengths to detach
/// and the occurrences to keep where they are.
#[derive(Debug, Clone)]
pub(crate) struct RemovePlan {
    pub component: ComponentUid,
    pub name: String,
    pub components: BTreeSet<ComponentUid>,
    pub features: BTreeSet<FeatureUid>,
    pub others: Vec<(ComponentUid, FeatureUid, FeatureUid)>,
    pub keep: Vec<(OccurrenceUid, Transform)>,
    /// The free parts of flexible occurrences to keep where they are
    /// (mitcad#2017).
    pub keep_free: Vec<mitcad_model::HeldFreePart>,
    /// The occurrences placed on what goes, not grounded: they stay,
    /// freed of it (mitcad#1811).
    pub freed: Vec<OccurrenceUid>,
}

/// Removes what a plan says, in `state`.
pub(crate) fn apply_remove(
    state: &mut DocState,
    plan: &RemovePlan,
) -> Result<RemoveResult, ModelError> {
    let components = &plan.components;
    let component = plan.component;
    // A hole that another connection needs too stays, on that one
    // (mitcad#7472).
    let kept = crate::connection::kept_holes(&state.assembly, components);
    for hole in &kept {
        crate::connection::stand_again(state, hole)?;
    }
    let mut detached = Vec::new();
    for (other, bound, part) in &plan.others {
        if state.position(*bound).is_none() {
            continue;
        }
        detach(state, *other, *bound, *part)?;
        detached.push(*bound);
    }
    // What its joints placed stays where it is (mitcad#1811).
    let held: BTreeMap<OccurrenceUid, Transform> = plan.keep.iter().copied().collect();
    state.hold_placements(plan.keep.iter().map(|(o, _)| *o), &held);
    state.hold_free_parts(&plan.keep_free);
    // A spacing set's lead hands the set to the next member (mitcad#478),
    // and joinery with the parts that go is taken out of the others.
    crate::spacing::hand_over_set(state, components);
    crate::spacing::drop_cuts_with(state, components)?;
    // A timber frame's lead likewise (mitcad#479).
    crate::frames::hand_over_frame(state, components);
    // An end cap's member that stays gets its length back (mitcad#2243).
    crate::end_cap::release_caps(state, components)?;
    // A frame plate's likewise, and an end coped to a member that goes
    // (mitcad#7286).
    crate::frame_plate::release_plates(state, components)?;
    crate::cope::release_copes(state, components)?;
    let mut removed = Vec::new();
    let features: BTreeSet<FeatureUid> = plan
        .features
        .iter()
        .copied()
        .filter(|f| state.position(*f).is_some())
        .filter(|f| !kept.iter().any(|h| h.hole == *f || h.stands_on.contains(f)))
        .collect();
    if !features.is_empty() {
        let mut all = features.clone();
        all.extend(state.dependents(&features));
        removed.extend(state.remove_features(&all));
    }
    for bound in current_bounds(state, component) {
        if !removed.contains(&bound) {
            removed.extend(state.remove_features(&BTreeSet::from([bound])));
        }
    }
    let alive: BTreeSet<ComponentUid> = components
        .iter()
        .copied()
        .filter(|c| state.assembly.exists(*c))
        .collect();
    removed.extend(state.delete_components(alive));
    // The parts placed on it are free of it: no joint of theirs is left to
    // measure from or slide along (mitcad#1811), as a part placed without
    // one.
    let mut freed = Vec::new();
    for occurrence in &plan.freed {
        let Some(c) = state.assembly.occurrence(*occurrence).map(|o| o.component) else {
            continue;
        };
        let lost = state
            .assembly
            .component(c)
            .and_then(|d| d.build.as_ref())
            .and_then(|r| r.joint)
            .is_some_and(|j| state.position(j).is_none());
        if lost
            && let Some(record) = state
                .assembly
                .component_mut(c)
                .and_then(|d| d.build.as_mut())
        {
            record.joint = None;
            record.from = None;
            record.gap = None;
        }
        if !freed.contains(&c) {
            freed.push(c);
        }
    }
    Ok(RemoveResult {
        components: components.iter().copied().collect(),
        features: removed,
        detached,
        freed,
        notices: Vec::new(),
    })
}

/// The information that a part placed on a removed one stays where it was
/// (mitcad#1811): in words with the components' names, its occurrence
/// painted.
pub(crate) fn freed_notice(
    state: &DocState,
    component: ComponentUid,
    from: &str,
) -> mitcad_model::Notice {
    let notice = mitcad_model::Notice::info(format!(
        "{} stays where it was, no longer placed on {from}.",
        state.assembly.name(component)
    ));
    match state.assembly.paths_to(component).into_iter().next() {
        Some(path) if !path.is_empty() => {
            notice.with_places([mitcad_model::notice::NoticePlace::occurrence(
                path.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("/"),
            )])
        }
        _ => notice,
    }
}

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub trait SetMembersBuild<K: Kernel> {
    /// The members of a spacing set, by their lead (mitcad#478), in the
    /// order they were made.
    fn set_members(&self, lead: ComponentUid) -> Vec<ComponentUid>;
}

impl<K: Kernel> SetMembersBuild<K> for Document<K> {
    fn set_members(&self, lead: ComponentUid) -> Vec<ComponentUid> {
        self.assembly()
            .components
            .iter()
            .filter(|c| {
                c.build
                    .as_ref()
                    .is_some_and(|b| b.set == Some(lead) || (c.uid == lead && b.spacing.is_some()))
            })
            .map(|c| c.uid)
            .collect()
    }
}

/// A part's placement in the design.
pub(crate) fn world_of<K: Kernel>(doc: &Document<K>, part: &PartInfo) -> Transform {
    let path = doc.placed_in_host(part.component).unwrap_or_default();
    doc.host_placement().after(&doc.path_transform(&path))
}

/// How far along a line (from `origin` along the unit `along`) the side
/// face of `b` that faces back along it lies (mitcad#1115): of b's sides
/// (not its ends), the one whose outward normal points most against
/// `towards`, the way from the line into b. The sides are those of its
/// section, centred on its axis as the profile layout has it, else of its
/// body's box (a cut end can widen the box of a body that is not exact).
/// None when no side faces back or the line runs along that face.
fn face_along<K: Kernel>(
    doc: &Document<K>,
    b: &PartInfo,
    origin: V3,
    along: V3,
    towards: V3,
) -> Option<f64> {
    let bounds = match b.meta.section_size() {
        Some([w, t]) => BoundingBox {
            min: [-w / 2.0, -t / 2.0, 0.0],
            max: [w / 2.0, t / 2.0, 0.0],
        },
        None => doc.part_bounds(b.component)?,
    };
    let world = world_of(doc, b);
    let mut best: Option<(f64, V3, V3)> = None;
    for k in [0, 1] {
        for (sign, value) in [(1.0, bounds.max[k]), (-1.0, bounds.min[k])] {
            let mut normal = [0.0; 3];
            normal[k] = sign;
            let mut point = [0.0; 3];
            point[k] = value;
            let n = world.apply_vector(normal);
            let facing = -dot(n, towards);
            if best.is_none_or(|(f, _, _)| facing > f) {
                best = Some((facing, world.apply_point(point), n));
            }
        }
    }
    let (facing, point, n) = best?;
    let across = dot(along, n);
    if facing < 0.5 || across.abs() < 1e-6 {
        return None;
    }
    Some(dot(sub(point, origin), n) / across)
}

/// A distance within a nanometre of zero is zero: a value or an expression
/// of a connector's place stays as before where nothing changes it.
fn snap(value: f64) -> f64 {
    if value.abs() < 1e-6 { 0.0 } else { value }
}

/// The end frame of a profile nearest the junction.
fn nearest_end_frame(part: &PartInfo, junction: &Junction, world: &Transform) -> Option<String> {
    let at = junction.a.frame.translation;
    part.mounts
        .iter()
        .filter(|(n, _)| part.frame_kind(n) == "end")
        .min_by(|x, y| {
            let d = |t: &Transform| norm(sub(world.apply_point(t.translation), at));
            d(x.1).total_cmp(&d(y.1))
        })
        .map(|(n, _)| n.clone())
}

/// A hole feature's definition: at `point` on a frame's plane of a
/// profile, into it.
pub(crate) fn hole_def(
    part: &PartInfo,
    frame: &str,
    point: V3,
    hole: &crate::HoleMeta,
) -> Option<serde_json::Value> {
    let feature = part.part?;
    let diameter = hole.diameter.as_ref().and_then(|d| d.millimetres())?;
    let mut def = json!({
        "type": "hole",
        "placement": {"type": "plane", "plane": {"mount": format!("{feature}:mount({frame})")},
                      "points": [point]},
        "diameter": diameter,
        "extent": match hole.depth.as_ref().and_then(|d| d.millimetres()).filter(|_| !hole.through) {
            Some(depth) => json!({"type": "distance", "depth": depth}),
            None => json!({"type": "through_all"}),
        },
    });
    if let Some(thread) = hole.thread.as_ref().filter(|t| !t.trim().is_empty()) {
        def["thread"] = json!({"designation": thread.trim()});
    }
    if let Some(kind) = crate::connection::mouth_def(hole) {
        def["kind"] = kind;
    }
    Some(def)
}

/// A slot frame of another profile that faces a point across a ray: the
/// nearest one along `direction` from `start` whose z points back and that
/// lies in the plane across `normal` through `start`.
pub(crate) struct Facing {
    pub frame: Transform,
    pub origin: JointOrigin,
    /// The part's component and its placement in the BUILD host.
    pub component: ComponentUid,
    pub placement: Transform,
}

fn facing_slot<K: Kernel>(
    doc: &Document<K>,
    parts: &[PartInfo],
    except: ComponentUid,
    start: V3,
    direction: V3,
    normal: V3,
) -> Option<Facing> {
    let direction = unit(direction)?;
    let mut best: Option<(f64, Facing)> = None;
    for part in parts {
        if part.component == except || part.meta.role != BuildRole::Profile {
            continue;
        }
        let Some(path) = doc.placed_in_host(part.component) else {
            continue;
        };
        let Some(feature) = part.part else {
            continue;
        };
        let placement = doc.path_transform(&path);
        for (name, local) in part.slots() {
            let frame = placement.after(local);
            let [o, _, _, z] = crate::geometry::parts(&frame);
            if dot(z, direction) > -1.0 + 1e-6 {
                continue;
            }
            if dot(sub(o, start), normal).abs() > 1e-3 {
                continue;
            }
            let distance = dot(sub(o, start), direction);
            if distance <= 1e-9 {
                continue;
            }
            if best.as_ref().is_none_or(|(d, _)| distance < *d) {
                best = Some((
                    distance,
                    Facing {
                        frame,
                        origin: origin_of(&path, feature, name),
                        component: part.component,
                        placement,
                    },
                ));
            }
        }
    }
    best.map(|(_, f)| f)
}

/// A surface panel's range along one axis of the picked slot frame (from
/// its origin), and the bound length that keeps it: from a frame, through
/// the part of another, and what is added (the first part's side behind
/// its frame).
struct Span {
    min: f64,
    max: f64,
    bound: Option<(JointOrigin, BoundTo, f64)>,
}

/// The frame around the outer face a surface panel is picked on, in the
/// picked slot frame `s1` (x along the profile, y across): across, from the
/// outer side of the picked profile to the outer side of the nearest
/// profile whose slot faces its inner side; along, between the outer sides
/// of the profiles beside the room between them, else the picked profile's
/// length. None when no profile faces it across.
fn surface_extent<K: Kernel>(
    doc: &Document<K>,
    infos: &[PartInfo],
    target: &crate::place::Target,
    s1: &Transform,
    along_pick: f64,
) -> Result<Option<(Span, Span)>, ModelError> {
    let [o1, x1, y1, z1] = crate::geometry::parts(s1);
    let feature = target.part()?;
    let Some(own) = doc.part_bounds(target.info.component) else {
        return Ok(None);
    };
    let to_of = |f: &Facing| BoundTo {
        occurrence: f.origin.occurrence.clone(),
        geometry: f.origin.geometry.clone(),
    };
    // The picked profile's inner side: a slot square to the face and to
    // the profile, with a profile across it.
    let mut best: Option<(f64, V3, V3, String, Facing)> = None;
    for (name, local) in target.info.slots() {
        let frame = target.placement.after(local);
        let [o, _, _, z] = crate::geometry::parts(&frame);
        if dot(z, z1).abs() > 1e-6 || dot(z, x1).abs() > 1e-6 {
            continue;
        }
        let start = add(o, scale(x1, dot(sub(o1, o), x1) + along_pick));
        let Some(across) = facing_slot(doc, infos, target.info.component, start, z, z1) else {
            continue;
        };
        let distance = dot(sub(across.frame.translation, start), z);
        if best.as_ref().is_none_or(|b| distance < b.0) {
            best = Some((distance, start, z, name.clone(), across));
        }
    }
    let Some((inner, start, z, name, across)) = best else {
        return Ok(None);
    };
    let Some(across_box) = doc.part_bounds(across.component) else {
        return Ok(None);
    };
    let behind = box_along(&own, &target.placement, start, scale(z, -1.0)).1;
    let far = box_along(&across_box, &across.placement, start, z).1;
    let side = dot(z, y1);
    let v = dot(sub(start, o1), y1);
    let (a, b) = (v - side * behind, v + side * far);
    let across_span = Span {
        min: a.min(b),
        max: a.max(b),
        bound: Some((
            origin_of(&target.path, feature, &name),
            to_of(&across),
            behind,
        )),
    };
    // Beside the middle of the room across.
    let middle = add(start, scale(z, inner / 2.0));
    let minus_x = scale(x1, -1.0);
    let left = facing_slot(doc, infos, target.info.component, middle, minus_x, z1);
    let right = facing_slot(doc, infos, target.info.component, middle, x1, z1);
    let beside = match (&left, &right) {
        (Some(l), Some(r)) => doc
            .part_bounds(l.component)
            .zip(doc.part_bounds(r.component))
            .map(|(lb, rb)| {
                let u = dot(sub(middle, o1), x1);
                let left_far = box_along(&lb, &l.placement, middle, minus_x).1;
                let right_far = box_along(&rb, &r.placement, middle, x1).1;
                let left_behind = box_along(&lb, &l.placement, l.frame.translation, minus_x).1;
                Span {
                    min: u - left_far,
                    max: u + right_far,
                    bound: Some((l.origin.clone(), to_of(r), left_behind)),
                }
            }),
        _ => None,
    };
    let along = beside.unwrap_or_else(|| {
        let (near, far) = box_along(&own, &target.placement, o1, x1);
        Span {
            min: near,
            max: far,
            bound: None,
        }
    });
    Ok(Some((across_span, along)))
}
