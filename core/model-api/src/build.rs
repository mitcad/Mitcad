// SPDX-License-Identifier: MIT
//! Commands and queries of the BUILD tab (mitcad#375; `reference/build.md`,
//! "BUILD: profile assemblies"): placing, editing, connecting, panels and
//! removing, the preview of each, the parts, the junctions and the cut
//! list. Frames in answers are in the design's coordinates; lengths are
//! millimetres and angles radians.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::build_connections as connections;
use super::dispatch::named_enum;
use super::piping::PipingApi;
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::expr::Unit;
use mitcad_model::features::bound_length::BoundMode;
use mitcad_model::features::derived_part::{EndCut, Ends, PartCut, Tilt};
use mitcad_model::features::{FeatureDef, GeomRef, OccurrencePath, ValueInput};
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::internal::features::{Evaluated, evaluate_source};
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model::part_options::PartValue;
use mitcad_model::transform::Transform;
use mitcad_model_build::internal::{LengthPlan, Plan, SourceUse, Spot};
use mitcad_model_build::prelude::*;
use mitcad_model_build::{
    BuildRole, ConnectInput, CutListOptions, EditInput, ExistingMember, FastenerClash, Members,
    MitreCut, PanelInput, PartInput, PlaceInput, Placed,
};

/// What a placing's ray meets: the occurrence path, the face and the
/// length to it.
type RayHit = (Vec<OccurrenceUid>, GeomRef, f64);

/// A preview's source evaluations by their values (mitcad#487): one
/// request's parts share one source.
type Evaluations<S> = Vec<(Vec<(String, PartValue)>, Evaluated<S>)>;

/// What a preview cuts and moves of a source's bodies: `touch` the end
/// that touches the target (end B when flipped), kept where the plan put
/// it when the length differs from the plan's; `ends` the end cuts at the
/// length; `rip` a box taken away, in the part's coordinates (a set's last
/// board, mitcad#478).
#[derive(Default)]
struct PreviewCuts<'a> {
    touch: Option<(&'a str, [f64; 3])>,
    ends: Option<(&'a Ends<ValueInput>, f64)>,
    rip: Option<&'a PartCut<ValueInput>>,
    bound_length: bool,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    // The variants are named after the commands (`build_place`, ...), read from `cmd`.
    #[allow(clippy::enum_variant_names)]
    pub(crate) enum BuildCommand {
        "build_place" => BuildPlace(Box<PlaceInput>),
        "build_edit" => BuildEdit(Box<EditInput>),
        "build_connect" => BuildConnect(Box<ConnectInput>),
        "build_panel" => BuildPanel(Box<PanelInput>),
        "build_remove" => BuildRemove {
            component: String,
            #[serde(default)]
            set: bool,
        },
        // Timber frames (mitcad#479).
        "build_frame" => BuildFrame(Box<mitcad_model_build::FrameInput>),
        // Fasteners swapped in place (mitcad#497).
        "build_swap_fasteners" => BuildSwapFasteners(Box<mitcad_model_build::SwapInput>),
        // Connectors placed by the first rule placed again (mitcad#1115).
        "build_upgrade" => BuildUpgrade {},
        // End caps of profiles (mitcad#2243).
        "build_end_cap" => BuildEndCap(Box<mitcad_model_build::EndCapInput>),
        // Panel joints: a panel's edge in a dado, rabbet or groove (mitcad#2604).
        "build_panel_joint" => BuildPanelJoint(Box<mitcad_model_build::PanelJointInput>),
        // Mount Component (mitcad#4345): a component's mount setup, the
        // mount, a mount edited and its holes brought along.
        "build_mount_setup" => BuildMountSetup(Box<MountSetupCommand>),
        "build_mount" => BuildMount(Box<mitcad_model_build::BuildMountInput>),
        "build_mount_edit" => BuildMountEdit(Box<MountEditCommand>),
        "build_mount_refresh" => BuildMountRefresh {
            component: String,
            /// Every mount of its operation that is out of date (mitcad#7328).
            #[serde(default)]
            set: bool,
        },
        // A mount dissolved into separate features (mitcad#4578), with
        // `set` its whole operation or it alone (mitcad#7328).
        "build_mount_dissolve" => BuildMountDissolve {
            component: String,
            #[serde(default)]
            set: Option<bool>,
        },
        // A mount removed, its component kept (mitcad#4578).
        "build_mount_remove" => BuildMountRemove {
            component: String,
            #[serde(default)]
            set: Option<bool>,
        },
        // A shaft mounted into a hole (mitcad#4605).
        "build_mount_shaft" => BuildMountShaft(Box<mitcad_model_build::BuildMountShaftInput>),
        // A mount taken out of its set (mitcad#7328).
        "build_mount_take_out" => BuildMountTakeOut {
            component: String,
        },
        // Piping components joined end by end (mitcad#7161).
        "build_piping" => BuildPiping(Box<mitcad_model_build::PipingInput>),
        "build_piping_edit" => BuildPipingEdit(Box<mitcad_model_build::PipingEdit>),
        "build_piping_remove" => BuildPipingRemove { occurrence: String },
        // Steel frames' plates and all their welds at once (mitcad#7286).
        "build_frame_plate" => BuildFramePlate(Box<mitcad_model_build::FramePlateInput>),
        "build_weld_frame" => BuildWeldFrame(Box<mitcad_model_build::FrameWeldInput>),
        // Ends of profiles trimmed to a face (mitcad#8196).
        "build_trim" => BuildTrim(Box<mitcad_model_build::TrimInput>),
    }
}

/// The `build_mount_setup` command (mitcad#4345): a component's mount face
/// and its mount holes, picked on its bodies.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountSetupCommand {
    component: String,
    face: GeomRef,
    holes: Vec<GeomRef>,
    #[serde(default)]
    name: Option<String>,
}

/// The `build_mount_edit` command (mitcad#4345): a mounted component's
/// fields of `build_mount` changed (`at` with `from` and `offset`,
/// `across`, `rotate`, `flip`, `side`, `face`, `holes`, `hole`,
/// `hardware`; on a flat face `at` with `geometry` and `point`, `place`,
/// `center`, `existing`, `holes_in`, mitcad#6892), the others kept.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountEditCommand {
    component: String,
    #[serde(default)]
    at: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    across: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    rotate: Option<Value>,
    #[serde(default)]
    flip: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    side: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    face: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    holes: Option<Value>,
    #[serde(default)]
    hole: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    hardware: Option<Value>,
    // On a flat face (mitcad#6892).
    #[serde(default, deserialize_with = "given")]
    place: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    center: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    existing: Option<Value>,
    #[serde(default, deserialize_with = "given")]
    holes_in: Option<Value>,
    /// The region whose standards new hardware is named by (mitcad#7938).
    #[serde(default, deserialize_with = "given")]
    standards_region: Option<Value>,
    /// The whole repeated set edited as one (mitcad#4374): `count` and
    /// `distance`, each kept when left out.
    #[serde(default)]
    repeat: Option<Value>,
    /// A pattern of the mounted component (mitcad#4374): a Rectangular,
    /// Circular or Path Pattern or a Mirror definition of components, its
    /// copies mounted where it puts them; no other field with it.
    #[serde(default)]
    pattern: Option<Value>,
}

/// A field of `build_mount_edit` given, null included (mitcad#4533): a
/// null clears what the record keeps (`side` found from the pick again, no
/// `across`, `rotate`, `face`, `holes` or `hardware`); left out, it is kept.
fn given<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

impl MountEditCommand {
    /// The fields given, as `build_mount`'s.
    fn change(&self) -> Map<String, Value> {
        [
            ("at", &self.at),
            ("across", &self.across),
            ("rotate", &self.rotate),
            ("flip", &self.flip),
            ("side", &self.side),
            ("face", &self.face),
            ("holes", &self.holes),
            ("hole", &self.hole),
            ("hardware", &self.hardware),
            ("place", &self.place),
            ("center", &self.center),
            ("existing", &self.existing),
            ("holes_in", &self.holes_in),
            ("standards_region", &self.standards_region),
            ("repeat", &self.repeat),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.clone().map(|v| (key.to_owned(), v)))
        .collect()
    }
}

/// The mounts a command's `set` asks for (mitcad#7328).
fn mounts_asked(set: Option<bool>) -> mitcad_model_build::MountsAsked {
    use mitcad_model_build::MountsAsked;
    match set {
        None => MountsAsked::Set,
        Some(true) => MountsAsked::Operation,
        Some(false) => MountsAsked::One,
    }
}

/// The `build_mount_holes` query (mitcad#4345): the holes of a component's
/// mount face, all of them or those of a picked hole's diameter.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountHolesQuery {
    component: String,
    #[serde(default)]
    face: Option<GeomRef>,
    #[serde(default)]
    like: Option<GeomRef>,
}

/// What a mount made, as `build_mount` answers.
fn mounted_json(m: &mitcad_model_build::Mounted) -> Value {
    json!({
        "component": m.component,
        "occurrence": m.occurrence,
        "joint": m.joint,
        "plane": m.plane,
        "points": m.points,
        "holes": m.holes,
        "hardware": m.hardware,
        "copies": m.copies,
        "warnings": m.warnings,
    })
}

/// The `build_mount_holes` query.
pub(crate) fn mount_holes_json<K: Kernel>(
    doc: &Document<K>,
    query: &MountHolesQuery,
) -> Result<Value, ApiError> {
    let component = doc.component_by_ref(&query.component)?;
    // Without a face only whether the component has its setup.
    let holes = match &query.face {
        Some(face) => doc.mount_holes_on(component, face, query.like.as_ref())?,
        None => Vec::new(),
    };
    // Where the component is first placed in the design, for the holes'
    // marks.
    let world = doc
        .assembly()
        .paths_to(component)
        .first()
        .map(|p| doc.path_transform(p))
        .unwrap_or(Transform::IDENTITY);
    let list: Vec<Value> = holes
        .iter()
        .map(|h| {
            json!({
                "body": h.body,
                "centre": h.centre,
                "world": world.apply_point(h.centre),
                "diameter": h.diameter,
                "edge": h.rim.as_ref().map(ToString::to_string),
                "face": h.face.as_ref().map(ToString::to_string),
                "slot": h.slot,
            })
        })
        .collect();
    Ok(json!({
        "component": component,
        "holes": list,
        "count": holes.len(),
        "setup": doc.has_mount_setup(component),
    }))
}

/// The `build_mounts` query (mitcad#4345): the mounted components, each with
/// how it is mounted and whether its holes are out of date (a later
/// timeline step moved it), with the reason in words.
pub(crate) fn mounts_json<K: Kernel>(doc: &Document<K>) -> Value {
    use mitcad_model_build::MountBuild;
    let stale = doc.mounts_out_of_date();
    // What each mount's cell holds besides its own features (mitcad#4578).
    let folds = mitcad_model_build::mount_folds(doc);
    // The operation each mount is in (mitcad#7328).
    let operations = mitcad_model_build::mount_operations(doc.assembly());
    let operation_of: BTreeMap<ComponentUid, usize> = operations
        .iter()
        .enumerate()
        .flat_map(|(k, o)| o.mounts.iter().map(move |c| (*c, k)))
        .collect();
    let list: Vec<Value> = doc
        .mounted_components()
        .into_iter()
        .map(|(component, mount)| {
            let off = stale.iter().find(|s| s.component == component);
            let fold = folds.get(&component);
            let operation = operation_of.get(&component).map(|k| &operations[*k]);
            // What the mount made (mitcad#4533: the application opens Mount
            // Component's panel on any of them to edit the mount): its
            // joint, its points, holes and hardware, and the component's
            // occurrence in the Build host; the features it added (the
            // linked points and the holes, mitcad#4374: the timeline marks
            // them when out of date), and the set it is a copy in.
            let record = doc
                .assembly()
                .component(component)
                .and_then(|c| c.build.as_ref());
            let occurrence = doc
                .placed_in_host(component)
                .and_then(|p| p.first().copied());
            let features: Vec<_> = record
                .map(|r| {
                    r.adds
                        .iter()
                        .filter_map(|item| match item {
                            mitcad_model_build::BuildItem::Feature(f) => Some(*f),
                            mitcad_model_build::BuildItem::Component(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "features": features,
                "component": component,
                "name": doc.assembly().name(component),
                "occurrence": occurrence,
                "joint": record.and_then(|r| r.joint),
                "adds": record.map(|r| r.adds.clone()).unwrap_or_default(),
                "mount": mount,
                "out_of_date": off.is_some(),
                // The timeline's mount cell (mitcad#4578): the hardware
                // the mount added with each part's derived part and joint
                // (the features the cell stands for besides the joint,
                // points and holes), and the repeated set it is in.
                "hardware": mount_hardware_json(doc, record),
                "set": record.and_then(|r| r.set),
                // What made it with others (mitcad#7328: the timeline shows
                // an operation as one cell): the operation by its first
                // mount, its kind, and whether the others' spacing is no
                // longer even without this one.
                "operation": operation.map(|o| o.mounts[0]),
                "operation_kind": operation.map(|o| o.kind.as_str()),
                "breaks_spacing": operation.is_some_and(|o| o.between.contains(&component)),
                // The cell is a container for what the mount did
                // (mitcad#4578): the component's mount setup frames this
                // mount holds (a shared setup in its earliest mount's
                // cell only) and, for a copy the mount made, the copy's
                // own features.
                "setup": fold.map(|f| f.setup.clone()).unwrap_or_default(),
                "component_features": fold
                    .map(|f| f.component_features.clone())
                    .unwrap_or_default(),
                "copied": fold.is_some_and(|f| f.copied),
                "message": off.map(|_| format!(
                    "The holes of {} are out of date: a later step moved it. Bring them \
                     along to cut them where it is now.",
                    doc.assembly().name(component)
                )),
            })
        })
        .collect();
    json!({"mounts": list, "count": list.len()})
}

/// The hardware a mount added (mitcad#4578: the timeline's mount cell and
/// its list): each screw, washer and nut with its name, its derived part
/// and the joint that places it.
fn mount_hardware_json<K: Kernel>(
    doc: &Document<K>,
    record: Option<&mitcad_model_build::BuildRecord>,
) -> Vec<Value> {
    let Some(record) = record else {
        return Vec::new();
    };
    record
        .adds
        .iter()
        .filter_map(|item| match item {
            mitcad_model_build::BuildItem::Component(c) => Some(*c),
            mitcad_model_build::BuildItem::Feature(_) => None,
        })
        .map(|c| {
            let own = doc.assembly().component(c).and_then(|d| d.build.as_ref());
            json!({
                "component": c,
                "name": doc.assembly().name(c),
                "part": own.and_then(|r| r.part),
                "joint": own.and_then(|r| r.joint),
            })
        })
        .collect()
}

/// The `build_mount_preview` query (mitcad#4345): what `build_mount` would
/// make, in the design's coordinates.
pub(crate) fn mount_preview_json<K: Kernel>(
    doc: &Document<K>,
    input: &mitcad_model_build::BuildMountInput,
) -> Result<Value, ApiError> {
    use mitcad_model_build::MountBuild;
    let plan = doc.plan_mount_preview(input)?;
    let mut value = mitcad_model_build::mount_plan_json(&plan, &doc.host_placement());
    // The move from where the component is to where it goes, and its
    // occurrence (mitcad#4533): the application draws it there.
    if let Some((moved, path)) = mitcad_model_build::mount_plan_move(doc, &plan) {
        value["moved"] = json!(mitcad_model::assembly::matrix_rows(&moved));
        value["occurrence"] = json!(path);
    }
    // With `repeat` (mitcad#4606), where each copy goes: its offset and
    // the move from where the component is now, the first's not repeated.
    let copies = mitcad_model_build::mount_repeat_plans(doc, input, &plan)?;
    if !copies.is_empty() {
        let listed: Vec<Value> = copies
            .iter()
            .map(|copy| {
                let mut entry = json!({
                    "offset": copy.side().map(|_| copy.offset),
                    "side": copy.side(),
                    // One on a face that cannot be mounted (mitcad#6892).
                    "blocked": copy.blocked.as_ref().map(|(message, _)| message),
                });
                if let Some((moved, _)) = mitcad_model_build::mount_plan_move(doc, copy) {
                    entry["moved"] = json!(mitcad_model::assembly::matrix_rows(&moved));
                }
                entry
            })
            .collect();
        value["copies"] = json!(listed);
    }
    Ok(value)
}

/// The `build_mount_shaft_preview` query (mitcad#4605): what
/// `build_mount_shaft` would do, in the design's coordinates; with `point`
/// and no hole, the shaft's ghost with its tip at the pointer.
pub(crate) fn mount_shaft_preview_json<K: Kernel>(
    doc: &Document<K>,
    input: &mitcad_model_build::BuildMountShaftInput,
) -> Result<Value, ApiError> {
    use mitcad_model_build::MountShaftBuild;
    let plan = doc.plan_mount_shaft(input)?;
    let mut value = mitcad_model_build::shaft_plan_json(&plan, &doc.host_placement());
    if let Some((moved, path)) = mitcad_model_build::shaft_plan_move(doc, &plan) {
        value["moved"] = json!(mitcad_model::assembly::matrix_rows(&moved));
        value["occurrence"] = json!(path);
    }
    Ok(value)
}

/// The `build_end_caps` query (mitcad#2243): the design's end caps and,
/// with `ends` and a `thickness`, what `build_end_cap` would make of them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EndCapsQuery {
    #[serde(default)]
    ends: Vec<mitcad_model_build::CapAt>,
    #[serde(default)]
    thickness: Option<ValueInput>,
    #[serde(default)]
    inset: Option<ValueInput>,
    #[serde(default)]
    ratio: Option<ValueInput>,
    #[serde(default)]
    chamfer: Option<ValueInput>,
    #[serde(default)]
    direction: mitcad_model::features::end_cap::CapDirection,
}

/// The `build_clashes` query (mitcad#6316): the connectors whose fasteners
/// are checked, or fasteners of theirs (uids or names); left out, every
/// connector of the design.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClashesQuery {
    #[serde(default)]
    components: Option<Vec<String>>,
}

/// A BUILD end cap as answers give it (mitcad#2243).
fn cap_json(cap: &mitcad_model_build::CapInfo) -> Value {
    json!({
        "component": cap.component,
        "feature": cap.feature,
        "member": cap.member,
        "end": cap.end.as_str(),
        "direction": cap.direction.as_str(),
        "thickness": cap.thickness,
        "inset": cap.inset,
        "ratio": cap.ratio,
        "chamfer": cap.chamfer,
    })
}

/// What a timber frame's command made (mitcad#479).
fn framed_json(framed: &mitcad_model_build::internal::Framed) -> Value {
    json!({
        "component": framed.lead,
        "frame": framed.lead,
        // Its own component in the host (mitcad#522).
        "frame_component": framed.component,
        "name": framed.name,
        "kind": framed.kind,
        "members": framed.members.iter()
            .map(|(c, key)| json!({"component": c, "member": key}))
            .collect::<Vec<_>>(),
        "count": framed.members.len(),
        "fasteners": framed.fasteners,
        "relaid": framed.relaid,
        "warnings": framed.warnings,
        "junction": framed.junction.as_ref().map(|j| j.to_json()),
        // A wall's plates made of pieces (mitcad#536).
        "splices": framed.splices,
    })
}

/// The `build_junctions` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JunctionsQuery {
    #[serde(default)]
    components: Option<Vec<String>>,
}

/// The `build_end_meets` query (mitcad#1940).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EndMeetsQuery {
    #[serde(default)]
    component: Option<String>,
    /// false: only where the ends are (the Ends command's labels).
    #[serde(default = "yes")]
    meets: bool,
}

fn yes() -> bool {
    true
}

/// The `build_cut_list` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CutListQuery {
    #[serde(default)]
    kerf: Option<f64>,
    /// The design's welds as `welds`, as the `welds` query lists them
    /// (mitcad#2644).
    #[serde(default)]
    welds: bool,
    /// Rough sizes (mitcad#2604, step 5): what each wooden part's rough
    /// stock adds to its finished size.
    #[serde(default)]
    allowance: Option<Allowance>,
    /// Prices (mitcad#2604, step 5): each row's and sheet's cost and the
    /// total.
    #[serde(default)]
    prices: Vec<Price>,
}

/// What rough stock adds to a wooden part's finished size, mm (zero or
/// more): along the grain (a member's length, a panel's side the grain
/// runs along), across it and to the thickness.
#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Allowance {
    #[serde(default)]
    length: f64,
    #[serde(default)]
    width: f64,
    #[serde(default)]
    thickness: f64,
}

/// What a price is per: a running metre, a square metre or a cubic metre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PriceUnit {
    M,
    M2,
    M3,
}

/// A price of a source's parts (every source's without `source`) per
/// `per`, in the design's currency (a plain number).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Price {
    #[serde(default)]
    source: Option<String>,
    per: PriceUnit,
    price: f64,
}

/// The cost of a row of `source` from its running metres, area (m²) and
/// volume (m³), by the first price of its source, else the first without
/// a source, whose unit the row has; none when no price fits.
fn row_cost(prices: &[Price], source: &Value, amounts: [Option<f64>; 3]) -> Option<f64> {
    let fits = |p: &Price| {
        let amount = match p.per {
            PriceUnit::M => amounts[0],
            PriceUnit::M2 => amounts[1],
            PriceUnit::M3 => amounts[2],
        };
        amount.map(|a| a * p.price)
    };
    let own = prices
        .iter()
        .filter(|p| {
            p.source
                .as_deref()
                .is_some_and(|s| source.as_str() == Some(s))
        })
        .find_map(fits);
    own.or_else(|| prices.iter().filter(|p| p.source.is_none()).find_map(fits))
}

/// A frame as answers give it.
fn frame_json(t: &Transform) -> Value {
    let [origin, x_axis, y_axis, z_axis] = mitcad_model::internal::build::parts(t);
    json!({"origin": origin, "x_axis": x_axis, "y_axis": y_axis, "z_axis": z_axis})
}

/// A member along a sketch line's plan with its ends as its joints make
/// them (mitcad#5893): its end A moved along its axis, its length between
/// its ends so made, its end cuts the shared miters'.
fn joined_plan(member: &mitcad_model_build::LineMember) -> Plan {
    let mut plan = member.plan.clone();
    plan.placement =
        plan.placement
            .after(&Transform::translation([0.0, 0.0, member.ends.offsets[0]]));
    match &mut plan.length {
        LengthPlan::Bound { first, .. } => *first = member.length,
        LengthPlan::Value(value, v) => {
            *value = ValueInput::Number(member.length);
            *v = member.length;
        }
        LengthPlan::None => {}
    }
    let [a, b] = member.ends.cuts.clone();
    plan.own_ends = Ends { a, b };
    plan
}

fn path_text(path: &[OccurrenceUid]) -> String {
    OccurrencePath(path.to_vec()).to_string()
}

fn ends_json(
    ends: &Ends,
    tilts: [Option<Tilt>; 2],
    turns: [Option<f64>; 2],
    angle: &dyn Fn(ParamId) -> Option<f64>,
) -> Value {
    let cut = |c: &Option<EndCut>, tilt: Option<Tilt>, turn: Option<f64>| match c {
        Some(c) => {
            let mut cut = json!({
                "angle": angle(c.angle),
                "tilt": tilt.or(c.tilt).unwrap_or_default().as_str(),
            });
            // One that leans any way (mitcad#8196): the tilt is the nearest.
            if let Some(turn) = turn {
                cut["turn_angle"] = json!(turn);
            }
            cut
        }
        None => Value::Null,
    };
    json!({"a": cut(&ends.a, tilts[0], turns[0]), "b": cut(&ends.b, tilts[1], turns[1])})
}

/// Gives an answer the connectors' fasteners that have too little room
/// (mitcad#3655): `clashes` for agents, each with its fasteners, frames and
/// overlap; and a warning per kind, its places the fasteners' occurrences,
/// and the boxes (in the design) of those only planned. An answer without
/// any stays as it is.
fn add_clashes<K: Kernel>(doc: &Document<K>, answer: &mut Value, clashes: &[FastenerClash]) {
    use mitcad_model::notice::{Notice, NoticePlace, to_json};
    if clashes.is_empty() {
        return;
    }
    let host = doc.host_placement();
    let mut warned: Vec<(String, Vec<NoticePlace>)> = Vec::new();
    for clash in clashes {
        let message = clash.message();
        let of_placed = clash.fasteners.iter().filter_map(|c| {
            let path = doc.assembly().paths_to(*c).into_iter().next()?;
            Some(NoticePlace::occurrence(path_text(&path)))
        });
        let of_planned = clash.boxes.iter().map(|b| {
            let b = mitcad_model::internal::build::moved_box(b, &host);
            NoticePlace::Box {
                min: b.min,
                max: b.max,
            }
        });
        let places: Vec<NoticePlace> = of_placed.chain(of_planned).collect();
        match warned.iter_mut().find(|(known, _)| *known == message) {
            Some((_, known)) => known.extend(places),
            None => warned.push((message, places)),
        }
    }
    let mut warnings = answer["warnings"].as_array().cloned().unwrap_or_default();
    warnings.extend(warned.iter().map(|(message, _)| json!(message)));
    answer["warnings"] = Value::Array(warnings);
    let notices: Vec<Notice> = warned
        .into_iter()
        .map(|(message, places)| Notice::warning(message).with_places(places))
        .collect();
    answer["notices"] = to_json(&notices);
    answer["clashes"] = clashes
        .iter()
        .map(|c| {
            json!({"with": c.with.as_str(), "fasteners": c.fasteners, "frames": c.frames,
                   "overlap": c.overlap})
        })
        .collect();
}

/// What `build_edit` with `part` or `components` did (mitcad#7465): each
/// component with what changed and its warnings, and what of the old parts
/// has no counterpart on the new one.
fn parts_edited_json(done: &mitcad_model_build::PartsEdited) -> Value {
    let components: Vec<Value> = done
        .components
        .iter()
        .map(|c| {
            json!({"component": c.component, "name": c.name, "changed": c.changed,
                   "warnings": c.warnings})
        })
        .collect();
    json!({
        "changed": done.changed,
        "components": components,
        "unmatched": unmatched_json(done),
        "warnings": done.warnings,
    })
}

/// The references that have no counterpart, as `build_edit` lists them.
fn unmatched_json(done: &mitcad_model_build::PartsEdited) -> Vec<Value> {
    done.unmatched
        .iter()
        .map(
            |u| json!({"feature": u.feature, "name": u.name, "field": u.field, "reason": u.reason}),
        )
        .collect()
}

/// `replace_component`'s answer for a Build profile made from another
/// library profile in its place (mitcad#7465): the component is the one
/// it was, or the picked occurrence's own.
pub(crate) fn replaced_part_json<K: Kernel>(
    doc: &Document<K>,
    replaced: ComponentUid,
    component: ComponentUid,
    done: &mitcad_model_build::PartsEdited,
) -> Value {
    let a = doc.assembly();
    let occurrences: Vec<_> = a.occurrences_of(component).map(|o| o.uid).collect();
    let references: Vec<Value> = done
        .unmatched
        .iter()
        .map(|u| {
            json!({"feature": u.feature, "drawing": null, "feature_name": u.name,
                   "slot": u.field, "matched": null, "message": u.reason})
        })
        .collect();
    let mut answer = json!({
        "component": component,
        "name": a.name(component),
        "replaced": replaced,
        "removed": false,
        "occurrences": occurrences,
        "references": references,
        "unmatched": done.unmatched.len(),
        "inserted_name": null,
        "build_part": true,
    });
    let mut warnings: Vec<String> = done
        .components
        .iter()
        .flat_map(|c| c.warnings.iter().cloned())
        .collect();
    warnings.extend(done.warnings.iter().cloned());
    if !warnings.is_empty() {
        answer["warnings"] = json!(warnings);
    }
    answer
}

/// Where a placed part's axis is, and that a lying one was lifted
/// (mitcad#7465), in the coordinates `at.point` is given in.
fn add_axis(value: &mut Value, axis: Option<mitcad_model_build::PlacedAxis>) {
    let Some(axis) = axis else {
        return;
    };
    // No rounding noise, and never -0.
    let tidy = |v: [f64; 3]| v.map(|n| (n * 1e6).round() / 1e6 + 0.0);
    value["axis"] = json!({"start": tidy(axis.start), "direction": tidy(axis.direction)});
    if let Some((by, direction)) = axis.lifted {
        let by = (by * 1e6).round() / 1e6;
        value["lifted"] = json!({"distance": by, "direction": tidy(direction)});
        value["note"] = json!(format!(
            "it lies on the plane: its axis is {} mm above the point, so that it rests there. \
             To have the axis at the point, give the point that much lower",
            mitcad_model::internal::build::round(by)
        ));
    }
}

fn placed_json<K: Kernel>(doc: &Document<K>, placed: &Placed) -> Value {
    // The part's derived part and its mount frames (mitcad#7465), which the
    // next command names it by.
    let info = placed.component.and_then(|c| doc.part_info(c));
    let mut value = json!({
        "component": placed.component,
        "occurrence": placed.occurrence,
        "name": placed.name,
        "part": info.as_ref().and_then(|i| i.part),
        "mounts": info.map(|i| i.mounts.into_keys().collect::<Vec<_>>()).unwrap_or_default(),
        "features": placed.features,
        "joint": placed.joint,
        "bound": placed.bound,
        "adds": placed.adds,
        "warnings": placed.warnings,
        "place": placed.place,
    });
    if !placed.set.is_empty() {
        value["set"] = json!(placed.set);
        value["count"] = json!(placed.set.len());
    }
    // Members along sketch lines (mitcad#1965).
    if !placed.members.is_empty() {
        value["members"] = json!(placed.members);
        value["count"] = json!(placed.members.len());
    }
    // The frame they are (mitcad#5579): its name, lead, own component and
    // its occurrence in the host, and its timeline group.
    if let Some(frame) = &placed.frame {
        value["frame"] = json!({
            "name": frame.name,
            "lead": frame.lead,
            "component": frame.component,
            "occurrence": frame.occurrence,
            "group": frame.group,
        });
    }
    // The profiles placed earlier that they were joined to (mitcad#7751).
    if !placed.existing.is_empty() {
        value["existing"] = json!(placed.existing);
    }
    if let Some((fits, reason)) = &placed.fits {
        value["fits"] = json!(fits);
        value["reason"] = if reason.is_empty() {
            Value::Null
        } else {
            json!(reason)
        };
    }
    // The connections made with it (mitcad#7472).
    if !placed.connections.is_empty() || placed.other_end {
        value["connections"] = json!(placed.connections);
        value["other_end"] = json!(placed.other_end);
    }
    if !placed.notices.is_empty() {
        value["notices"] = mitcad_model::notice::to_json(&placed.notices);
    }
    value
}

/// What a preview request is: a connector's, a panel's or a placing's.
enum PreviewInput {
    Place(Box<PlaceInput>),
    Panel(Box<PanelInput>),
    Connect(Box<ConnectInput>),
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait BuildCrateOps<K: Kernel> {
    fn run_build_command(&mut self, command: BuildCommand) -> Result<Value, ApiError>;

    /// The `build_preview` query.
    fn build_preview_json(&self, fields: Map<String, Value>) -> Result<Value, ApiError>;

    /// What a ray from `start` along `along` (design coordinates) meets
    /// first: a frame of another BUILD part facing it, within that part's
    /// box; with the path, the frame and the length the mode gives.
    fn ray_target(
        &self,
        start: mitcad_model::internal::build::V3,
        along: mitcad_model::internal::build::V3,
        except: Option<ComponentUid>,
        mode: BoundMode,
    ) -> Option<RayHit>;

    /// The preview's shapes (`analysis_shape` with `build_preview`): the
    /// new part's bodies in the design's coordinates; a spacing set's every
    /// member, the last one ripped when the set rips it (mitcad#487).
    fn build_preview_shape(&self, fields: Map<String, Value>)
    -> Result<Option<K::Shape>, ApiError>;

    /// The `build_host` query (mitcad#394): the component BUILD places
    /// parts in, its name, its path from the root (uids, "" for the root)
    /// and the active component; paths and points of the BUILD commands
    /// are from and in it.
    fn host_json(&self) -> Value;

    /// The `build_parts` query.
    fn build_parts_json(&self) -> Value;

    /// The `build_junctions` query.
    fn build_junctions_json(&self, query: &JunctionsQuery) -> Result<Value, ApiError>;

    /// The `build_cut_list` query.
    fn build_cut_list_json(&self, query: &CutListQuery) -> Result<Value, ApiError>;

    /// The `build_end_meets` query (mitcad#1940).
    fn build_end_meets_json(&self, query: &EndMeetsQuery) -> Result<Value, ApiError>;

    /// The `build_end_caps` query (mitcad#2243).
    fn build_end_caps_json(&self, query: &EndCapsQuery) -> Result<Value, ApiError>;

    /// The `build_clashes` query (mitcad#6316).
    fn build_clashes_json(&self, query: &ClashesQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> BuildCrateOps<K> for Document<K> {
    fn run_build_command(&mut self, command: BuildCommand) -> Result<Value, ApiError> {
        Ok(match command {
            BuildCommand::BuildPlace(input) => {
                let placed = self.build_place(&input)?;
                let mut value = placed_json(self, &placed);
                let axis = placed
                    .component
                    .and_then(|c| Some((self.part_info(c)?, self.placed_in_host(c)?)))
                    .and_then(|(info, path)| {
                        let at = self.path_transform(&path);
                        mitcad_model_build::placed_axis(self, &input, &info.mounts, &at)
                    });
                add_axis(&mut value, axis);
                // A set fastened to its hosts (mitcad#497): the junctions
                // given fasteners.
                if input.spacing.as_ref().is_some_and(|s| s.fastener.is_some())
                    && let Some(lead) = placed.set.first()
                {
                    value["fasteners"] = json!(self.set_fasteners(*lead).len());
                }
                value
            }
            // Another part, or several components at once (mitcad#7465).
            BuildCommand::BuildEdit(input)
                if input.part.is_some() || !input.components.is_empty() =>
            {
                match self.build_edit_parts(&input)? {
                    Some(done) => {
                        let mut answer = parts_edited_json(&done);
                        if done.changed.first().is_some_and(|c| c == "frame") {
                            self.add_lines_frame(&input.component, &mut answer);
                        }
                        answer
                    }
                    // With a frame's `corners`: the frame edited as one.
                    None => {
                        let (changed, warnings) = self.build_edit_warned(&input)?;
                        let mut answer = json!({"changed": changed, "warnings": warnings});
                        self.add_lines_frame(&input.component, &mut answer);
                        answer
                    }
                }
            }
            // A mounted component edited (mitcad#4345): mounted again with
            // its offset, turn and flip, its holes edited in place.
            BuildCommand::BuildEdit(input)
                if self
                    .component_by_ref(&input.component)
                    .ok()
                    .and_then(|c| self.part_info(c))
                    .is_some_and(|i| i.record.role == BuildRole::Mounted) =>
            {
                use mitcad_model_build::MountBuild;
                let component = self.component_by_ref(&input.component)?;
                let mut change = Map::new();
                if let Some(at) = &input.at {
                    let mut moved = Map::new();
                    if let Some(offset) = &at.offset {
                        moved.insert("offset".to_owned(), json!(offset));
                    }
                    if let Some(from) = at.from {
                        moved.insert("from".to_owned(), json!(from.as_str()));
                    }
                    change.insert("at".to_owned(), Value::Object(moved));
                }
                if let Some(rotate) = &input.rotate {
                    change.insert("rotate".to_owned(), json!(rotate));
                }
                if let Some(flip) = input.flip {
                    change.insert("flip".to_owned(), json!(flip));
                }
                let made = self.build_mount_again(component, &Value::Object(change))?;
                let mut answer = mounted_json(&made);
                answer["changed"] = json!(["placement"]);
                answer
            }
            // A timber frame laid out again (mitcad#479).
            BuildCommand::BuildEdit(input) if input.frame.is_some() => {
                let component = self.component_by_ref(&input.component)?;
                let frame = input.frame.clone().unwrap_or_default();
                let framed = self.edit_frame(component, &frame, input.config.as_ref())?;
                let mut answer = framed_json(&framed);
                answer["changed"] = json!(framed.changed);
                answer
            }
            BuildCommand::BuildFrame(input) => framed_json(&self.build_frame(&input)?),
            BuildCommand::BuildEdit(input) => {
                // Before the edit: a new size can rename the component.
                let edited = self.component_by_ref(&input.component).ok();
                let (changed, warnings) = self.build_edit_warned(&input)?;
                let frame_edit = changed.first().is_some_and(|c| c == "frame");
                let mut answer = json!({"changed": changed});
                // The joints a frame's `corners` could not make as asked,
                // in words, as the placing gives them (mitcad#5983).
                if !warnings.is_empty() {
                    answer["warnings"] = json!(warnings);
                }
                // A frame along sketch lines edited as one (mitcad#5579):
                // its name, own component and members.
                if frame_edit {
                    self.add_lines_frame(&input.component, &mut answer);
                }
                // A spacing set's members after it was laid out again.
                if input.spacing.is_some()
                    && let Ok(c) = self.component_by_ref(&input.component)
                {
                    let lead = self.part_info(c).and_then(|i| i.record.set).unwrap_or(c);
                    let members = self.set_members(lead);
                    answer["set"] = json!(members);
                    answer["count"] = json!(members.len());
                    answer["fasteners"] = json!(self.set_fasteners(lead).len());
                }
                // A connector's fasteners placed anew (mitcad#3655), or one
                // of them in another size (mitcad#6316).
                if (input.fasteners == Some(true)
                    || input.flip.is_some()
                    || input.slot.is_some()
                    || input.config.is_some()
                    || !input.parameters.is_empty())
                    && let Some(c) = edited
                {
                    let clashes = self.clashes_of(&self.connectors_of(&[c]));
                    add_clashes(self, &mut answer, &clashes);
                }
                answer
            }
            BuildCommand::BuildConnect(input) => {
                let placed = self.build_connect(&input)?;
                let mut value = placed_json(self, &placed);
                if input.joint.is_some() {
                    value["cuts"] = json!(self.joinery_json(&placed.features, &input.junction));
                }
                // Its fasteners without room (mitcad#3655), those of each
                // connector with `slot` `each`.
                let connectors: Vec<ComponentUid> = if placed.members.is_empty() {
                    placed.component.into_iter().collect()
                } else {
                    placed.members.clone()
                };
                let clashes = self.clashes_of(&connectors);
                add_clashes(self, &mut value, &clashes);
                value
            }
            BuildCommand::BuildPanel(input) => {
                let placed = self.build_panel(&input)?;
                placed_json(self, &placed)
            }
            BuildCommand::BuildRemove { component, set } => {
                let before = self.state().clone();
                let removed = self.build_remove_with(&component, set)?;
                let mut reply = json!({"removed": {
                    "components": removed.components,
                    "features": removed.features,
                    "detached": removed.detached,
                    // The parts placed on it that stay, freed of it
                    // (mitcad#1811).
                    "freed": removed.freed,
                }});
                // What stayed, in words (mitcad#1811), and the cut-scope
                // exclusions it dropped (mitcad#1236).
                let mut notices = removed.notices;
                notices.extend(self.state().dropped_exclusions(&before));
                if !notices.is_empty() {
                    reply["notices"] = mitcad_model::notice::to_json(&notices);
                }
                reply
            }
            BuildCommand::BuildSwapFasteners(input) => {
                let swapped = self.build_swap_fasteners(&input)?;
                let mut answer = json!({
                    "swapped": swapped.components,
                    "count": swapped.components.len(),
                    "designation": swapped.designation,
                    "sizes": swapped.sizes.iter().map(|(c, config, size)| json!({
                        "component": c,
                        "config": config,
                        "diameter": size.map(|s| s.0),
                        "length": size.map(|s| s.1),
                    })).collect::<Vec<_>>(),
                    "warnings": swapped.warnings,
                });
                // Their connectors' fasteners without room (mitcad#6316).
                let clashes = self.clashes_of(&self.connectors_of(&swapped.components));
                add_clashes(self, &mut answer, &clashes);
                answer
            }
            BuildCommand::BuildUpgrade {} => {
                let placed = self.build_upgrade()?;
                let mut answer = json!({"upgraded": placed, "count": placed.len()});
                // Their fasteners without room (mitcad#3655).
                let clashes = self.clashes_of(&placed);
                add_clashes(self, &mut answer, &clashes);
                answer
            }
            // Piping (mitcad#7161, `piping.rs`).
            BuildCommand::BuildPiping(input) => {
                let made = self.piping_place(&input)?;
                self.piping_placed_json(&made)
            }
            BuildCommand::BuildPipingEdit(input) => {
                let edited = self.piping_edit(&input)?;
                self.piping_edited_json(&edited)
            }
            BuildCommand::BuildPipingRemove { occurrence } => {
                let occurrence = self.occurrence_ref(&occurrence)?;
                let name = mitcad_model_build::piping_remove(self, occurrence)?;
                json!({"occurrence": occurrence, "name": name})
            }
            // Frame plates and a frame's welds (mitcad#7286).
            BuildCommand::BuildFramePlate(input) => crate::frame_plates::plates_made(self, &input)?,
            BuildCommand::BuildWeldFrame(input) => crate::frame_plates::welds_made(self, &input)?,
            // Ends trimmed to a face (mitcad#8196).
            BuildCommand::BuildTrim(input) => crate::build_trims::trimmed(self, &input)?,
            // End caps (mitcad#2243).
            BuildCommand::BuildEndCap(input) => {
                let made = self.build_end_cap(&input)?;
                let caps: Vec<Value> = made
                    .iter()
                    .map(|c| {
                        json!({
                            "component": c.component,
                            "occurrence": c.occurrence,
                            "member": c.member,
                            "end": c.end.as_str(),
                            "name": c.name,
                            "new": c.new,
                            "designation": self.end_cap_designation(c.component),
                        })
                    })
                    .collect();
                json!({"caps": caps, "count": caps.len()})
            }
            // Mount Component (mitcad#4345).
            BuildCommand::BuildMountSetup(input) => {
                let component = self.component_by_ref(&input.component)?;
                let done = self.mount_setup(&mitcad_model::MountSetupInput {
                    component,
                    face: input.face.clone(),
                    holes: input.holes.clone(),
                    name: input.name.clone(),
                })?;
                json!({
                    "component": component,
                    "face": {"feature": done.face.0, "name": done.face.1},
                    "holes": done.holes.iter().map(|(f, name, d)| json!({
                        "feature": f, "name": name, "diameter": d,
                    })).collect::<Vec<_>>(),
                })
            }
            BuildCommand::BuildMount(input) => {
                use mitcad_model_build::MountBuild;
                mounted_json(&self.build_mount(&input)?)
            }
            BuildCommand::BuildMountEdit(input) => {
                use mitcad_model_build::MountBuild;
                let component = self.component_by_ref(&input.component)?;
                let change = Value::Object(input.change());
                // With `pattern`, its copies mounted where the pattern puts
                // them (mitcad#4374); with `repeat`, the whole repeated set
                // as one.
                let made = if let Some(pattern) = &input.pattern {
                    if !input.change().is_empty() {
                        return Err(ApiError(
                            "a pattern of a mounted component takes no other fields".to_owned(),
                        ));
                    }
                    let def: FeatureDef<ValueInput> = serde_json::from_value(pattern.clone())
                        .map_err(|e| ApiError(format!("the pattern: {e}")))?;
                    self.build_mount_pattern(component, &def)?
                } else if input.repeat.is_some() {
                    self.build_mount_set_edit(component, &change)?
                } else {
                    self.build_mount_again(component, &change)?
                };
                mounted_json(&made)
            }
            BuildCommand::BuildMountRefresh { component, set } => {
                use mitcad_model_build::MountBuild;
                let uid = self.component_by_ref(&component)?;
                if set {
                    json!({"component": uid, "refreshed": self.build_mount_refresh_all(uid)?})
                } else {
                    self.build_mount_refresh(uid)?;
                    json!({"component": uid})
                }
            }
            // A mount dissolved (mitcad#4578): its record dropped, what it
            // made kept.
            BuildCommand::BuildMountDissolve { component, set } => {
                use mitcad_model_build::MountDissolveBuild;
                let uid = self.component_by_ref(&component)?;
                let dissolved = self.build_mount_dissolve(uid, mounts_asked(set))?;
                json!({
                    "component": uid,
                    "dissolved": dissolved.components,
                    "features": dissolved.features,
                    "hardware": dissolved.hardware,
                })
            }
            // A mount removed (mitcad#4578): what it made goes, the
            // component stays where it is, unmounted.
            BuildCommand::BuildMountRemove { component, set } => {
                use mitcad_model_build::MountDissolveBuild;
                let uid = self.component_by_ref(&component)?;
                let removed = self.build_mount_remove(uid, mounts_asked(set))?;
                json!({
                    "component": uid,
                    "unmounted": removed.components,
                    "removed": {
                        "features": removed.features,
                        "components": removed.hardware,
                    },
                })
            }
            // A shaft mounted into a hole (mitcad#4605).
            BuildCommand::BuildMountShaft(input) => {
                use mitcad_model_build::MountShaftBuild;
                mounted_json(&self.build_mount_shaft(&input)?)
            }
            // A mount taken out of its set (mitcad#7328): a mount of its
            // own, nothing moved.
            BuildCommand::BuildMountTakeOut { component } => {
                use mitcad_model_build::MountDissolveBuild;
                let uid = self.component_by_ref(&component)?;
                let taken = self.build_mount_take_out(uid)?;
                json!({
                    "component": uid,
                    "rest": taken.rest,
                    "rest_kind": taken.kind.map(|k| k.as_str()),
                })
            }
            // Panel joints (mitcad#2604).
            BuildCommand::BuildPanelJoint(input) => {
                let plan = self.build_panel_joint(&input)?;
                let cut = |c: &PartCut<ValueInput>| {
                    let size: Vec<f64> = c
                        .size
                        .iter()
                        .map(|v| value_in(self, v, Unit::MM).unwrap_or(f64::NAN))
                        .collect();
                    json!({"kind": c.kind, "size": size, "depth": c.depth})
                };
                json!({
                    "kind": plan.kind.as_str(),
                    "panel": plan.panel,
                    "into": plan.into,
                    "parameter": plan.parameter,
                    "size": plan.size,
                    "depth": plan.depth,
                    "cut": cut(&plan.cut),
                    "shoulders": plan
                        .panel_cuts
                        .iter()
                        .rev()
                        .take(plan.shoulders)
                        .rev()
                        .map(cut)
                        .collect::<Vec<_>>(),
                    "features": [plan.into_part, plan.panel_part],
                })
            }
        })
    }

    fn build_clashes_json(&self, query: &ClashesQuery) -> Result<Value, ApiError> {
        let components: Vec<ComponentUid> = match &query.components {
            Some(given) => given
                .iter()
                .map(|c| self.component_by_ref(c))
                .collect::<Result<_, _>>()?,
            None => self.assembly().components.iter().map(|c| c.uid).collect(),
        };
        let clashes = self.clashes_of(&self.connectors_of(&components));
        let mut answer = json!({"clashes": [], "warnings": [], "notices": []});
        add_clashes(self, &mut answer, &clashes);
        Ok(answer)
    }

    fn build_end_caps_json(&self, query: &EndCapsQuery) -> Result<Value, ApiError> {
        let caps: Vec<Value> = self
            .end_caps()
            .iter()
            .map(|cap| {
                let mut value = cap_json(cap);
                value["designation"] = json!(self.end_cap_designation(cap.component));
                value
            })
            .collect();
        let mut answer = json!({"caps": caps});
        let Some(thickness) = &query.thickness else {
            return Ok(answer);
        };
        let input = mitcad_model_build::EndCapInput {
            ends: query.ends.clone(),
            thickness: thickness.clone(),
            inset: query.inset.clone(),
            ratio: query.ratio.clone(),
            chamfer: query.chamfer.clone(),
            direction: query.direction,
        };
        let value = |v: &ValueInput| value_in(self, v, Unit::MM).unwrap_or(f64::NAN);
        let t = value(thickness);
        let mut plates = Vec::new();
        let mut problems = Vec::new();
        match self.plan_end_caps(&input) {
            Ok(plans) => {
                for plan in plans {
                    match plan {
                        Ok(plan) => {
                            let (outline, along) = mitcad_model_build::internal::plate_outline(
                                &plan,
                                t,
                                query.direction,
                            );
                            plates.push(json!({
                                "component": plan.member,
                                "end": plan.end.as_str(),
                                "cap": plan.existing,
                                "outline": outline,
                                "along": along,
                                "size": [plan.plate.width(), plan.plate.height()],
                                "thickness": t,
                                "area": plan.plate.area(),
                                "disc": plan.plate.is_disc(),
                            }));
                        }
                        Err((component, text)) => {
                            problems.push(json!({"component": component, "problem": text}));
                        }
                    }
                }
            }
            Err(e) => problems.push(json!({"component": null, "problem": e.to_string()})),
        }
        answer["plates"] = json!(plates);
        answer["problems"] = json!(problems);
        Ok(answer)
    }

    fn build_preview_json(&self, fields: Map<String, Value>) -> Result<Value, ApiError> {
        let problems = |e: mitcad_model::ModelError| json!({"problems": [e.to_string()]});
        // A timber frame's members (mitcad#479).
        if let Some(frame) = fields.get("frame") {
            let input: mitcad_model_build::FrameInput = super::parse(frame.clone(), "frame")?;
            let component = match fields.get("component").and_then(Value::as_str) {
                Some(c) => Some(self.component_by_ref(c)?),
                None => None,
            };
            return Ok(self
                .preview_frame(&input, component)
                .unwrap_or_else(problems));
        }
        Ok(match self.preview_input(fields)? {
            PreviewInput::Place(input) => match self.preview_place(&input) {
                Ok(plan) => {
                    let mut value = match self.place_preview_json(&input, &plan) {
                        Ok(value) => value,
                        Err(error) => return Ok(json!({"problems": [error.to_string()]})),
                    };
                    add_axis(
                        &mut value,
                        mitcad_model_build::placed_axis(
                            self,
                            &input,
                            &plan.mounts,
                            &plan.placement,
                        ),
                    );
                    // Members along sketch lines (mitcad#1965): each one's
                    // frame at its end A and its length, its ends as its
                    // joints make them (mitcad#5893).
                    if input.lines.is_some() {
                        match self.line_plan(&input) {
                            Ok(planned) => {
                                let active = self.host_placement();
                                let mut frames = Vec::new();
                                let mut lengths = Vec::new();
                                let mut ends = Vec::new();
                                for member in &planned.members {
                                    let plan = joined_plan(member);
                                    let world = active.after(&plan.placement);
                                    let end_a = plan
                                        .mounts
                                        .get("end_a")
                                        .map_or([0.0; 3], |t| t.translation);
                                    frames.push(frame_json(&mitcad_model::internal::build::frame(
                                        world.apply_point(end_a),
                                        world.apply_vector(mitcad_model::internal::build::X),
                                        world.apply_vector(mitcad_model::internal::build::Z),
                                    )));
                                    lengths.push(match &plan.length {
                                        LengthPlan::Value(_, v) => json!(v),
                                        LengthPlan::Bound { first, .. } => json!(first),
                                        LengthPlan::None => Value::Null,
                                    });
                                    // Its end cuts, as `build_parts`' `ends`
                                    // (mitcad#5893).
                                    let cut = |c: &Option<EndCut<ValueInput>>| match c {
                                        Some(EndCut {
                                            angle: ValueInput::Number(angle),
                                            tilt,
                                            ..
                                        }) => json!({"angle": angle,
                                                     "tilt": tilt.unwrap_or_default().as_str()}),
                                        _ => Value::Null,
                                    };
                                    ends.push(json!({"a": cut(&member.ends.cuts[0]),
                                                     "b": cut(&member.ends.cuts[1])}));
                                }
                                // The joints and their conditions
                                // (mitcad#2200): which member runs through.
                                let joints: Vec<Value> = planned
                                    .joints
                                    .iter()
                                    .map(|j| {
                                        json!({
                                            "at": active.apply_point(j.at),
                                            "kind": j.kind,
                                            "condition": j.condition.as_str(),
                                            "members": j.members,
                                            "through": j.through,
                                        })
                                    })
                                    .collect();
                                // The first member's points a click aligns
                                // the members by (mitcad#7752).
                                let align_points: Vec<Value> = planned
                                    .members
                                    .first()
                                    .map(|m| m.align_points.as_slice())
                                    .unwrap_or_default()
                                    .iter()
                                    .map(|(align, at)| {
                                        json!({"align": align.as_str(),
                                               "at": active.apply_point(*at)})
                                    })
                                    .collect();
                                value["lines"] = json!({
                                    "count": frames.len(),
                                    "frames": frames,
                                    "lengths": lengths,
                                    "ends": ends,
                                    "joints": joints,
                                    "align_points": align_points,
                                });
                                // The profiles placed earlier that they join
                                // (mitcad#7751).
                                if input.lines.as_ref().is_some_and(|l| l.existing) {
                                    value["lines"]["existing"] = planned
                                        .existing
                                        .iter()
                                        .map(|m| self.existing_json(m))
                                        .collect();
                                    let notes: Vec<&str> =
                                        planned.notes.iter().map(|n| n.message.as_str()).collect();
                                    value["lines"]["notes"] = json!(notes);
                                    // The same with the profiles each is
                                    // about (mitcad#7888).
                                    value["lines"]["notices"] =
                                        mitcad_model::notice::to_json(&planned.notes);
                                    value["lines"]["left_out"] = json!(planned.left_out);
                                }
                            }
                            Err(e) => value = problems(e),
                        }
                    }
                    // A spacing set (mitcad#478): its members' frames.
                    if let Some(spacing) = &input.spacing {
                        match self.plan_set(&input, spacing) {
                            Ok(set) => {
                                let active = self.host_placement();
                                let frames: Vec<Value> = set
                                    .plans
                                    .iter()
                                    .map(|p| {
                                        let world = active.after(&p.placement);
                                        let end_a = p
                                            .mounts
                                            .get("end_a")
                                            .map_or([0.0; 3], |t| t.translation);
                                        frame_json(&mitcad_model::internal::build::frame(
                                            world.apply_point(end_a),
                                            world.apply_vector(mitcad_model::internal::build::X),
                                            world.apply_vector(mitcad_model::internal::build::Z),
                                        ))
                                    })
                                    .collect();
                                value["spacing"] = json!({
                                    "count": frames.len(),
                                    "frames": frames,
                                    "rip": set.rip.is_some(),
                                });
                            }
                            Err(e) => value = problems(e),
                        }
                    }
                    // What a connection is picked by, and the one asked for
                    // as it would be made (mitcad#7472).
                    value["meets"] = self.meets_json(&input, &plan);
                    if input.connection.is_some() {
                        let tried = connections::trial(self, |doc| doc.build_place(&input));
                        value["connection"] = match tried {
                            Some(Ok((doc, placed))) => connections::trial_json(&doc, &placed),
                            Some(Err(e)) => json!({"problem": e.to_string()}),
                            None => Value::Null,
                        };
                    }
                    value
                }
                Err(e) => problems(e),
            },
            // A library's connection, or several junctions at once
            // (mitcad#7472).
            PreviewInput::Connect(input) if joins(&input) => {
                match connections::trial(self, |doc| doc.build_connect(&input)) {
                    Some(Ok((doc, placed))) => json!({
                        "place": "junction",
                        "junction": input.junction,
                        "connection": connections::trial_json(&doc, &placed),
                        "warnings": placed.warnings,
                        "notices": mitcad_model::notice::to_json(&placed.notices),
                        "body": "see analysis_shape",
                        "problems": [],
                    }),
                    Some(Err(e)) => problems(e),
                    None => json!({"problems": ["the connection cannot be shown here"]}),
                }
            }
            PreviewInput::Panel(input) => match self.plan_panel(&input) {
                Ok(plan) => {
                    let world = self.host_placement().after(&plan.placement);
                    json!({
                        "frame": frame_json(&world),
                        "place": "panel",
                        "fits": plan.fits,
                        "reason": if plan.reason.is_empty() { Value::Null } else { json!(plan.reason) },
                        "width": finite(plan.width),
                        "height": finite(plan.height),
                        "bound": plan.bounds.iter().map(|b| b.parameter.clone()).collect::<Vec<_>>(),
                        "designation": plan.designation,
                        "warnings": plan.warnings,
                        "body": "see analysis_shape",
                        "problems": [],
                    })
                }
                Err(e) => problems(e),
            },
            // Joinery and timber connections (mitcad#478).
            PreviewInput::Connect(input) if input.joint.is_some() => {
                let joint = input.joint.clone().unwrap_or_default();
                match self.plan_joinery(&input.junction, &joint) {
                    Ok((cuts, warnings)) => json!({
                        "place": "junction",
                        "junction": input.junction,
                        "cuts": cuts.iter().map(|c| json!({
                            "component": c.component,
                            "kind": c.cut.kind,
                            "size": c.cut.size.iter()
                                .map(|v| value_in(self, v, Unit::MM).ok())
                                .collect::<Vec<_>>(),
                        })).collect::<Vec<_>>(),
                        "warnings": warnings,
                        "problems": [],
                    }),
                    Err(e) => problems(e),
                }
            }
            PreviewInput::Connect(input) if self.is_wood_connect(&input) => {
                match self.plan_wood(&input) {
                    Ok(plan) => {
                        let active = self.host_placement();
                        let mut parts: Vec<String> =
                            plan.pieces.iter().map(|p| p.name.clone()).collect();
                        parts.extend(plan.on_lead.iter().map(|p| p.name.clone()));
                        json!({
                            "frame": plan.placement.map(|t| frame_json(&active.after(&t))),
                            "place": "junction",
                            "junction": plan.junction,
                            "fasteners": plan.frames.iter().map(|(name, t)| {
                                json!({"frame": name, "at": frame_json(&active.after(t))})
                            }).collect::<Vec<_>>(),
                            "fastener_parts": parts,
                            "size": plan.size.as_ref().map(|s| json!({
                                "config": s.config, "diameter": s.diameter, "length": s.length})),
                            "warnings": plan.warnings,
                            "body": "see analysis_shape",
                            "problems": [],
                        })
                    }
                    Err(e) => problems(e),
                }
            }
            PreviewInput::Connect(input) => match self.plan_connects(&input) {
                Ok(plans) => {
                    let plan = &plans[0];
                    let active = self.host_placement();
                    let machining: Vec<Value> = plan
                        .holes
                        .iter()
                        .map(|h| {
                            // A thread on a core bore's wall (mitcad#8176).
                            if let Some(bore) = &h.bore {
                                let part = self.part_info(h.component).and_then(|i| i.part);
                                return json!({"component": h.component,
                                    "at": part.map(|p| format!("{p}:mount({})", bore.end)),
                                    "point": bore.point,
                                    "diameter": bore.diameter,
                                    "depth": h.def["length"],
                                    "thread": h.def["thread"]["designation"]});
                            }
                            json!({"component": h.component,
                                   "at": h.def["placement"]["plane"]["mount"],
                                   "point": h.def["placement"]["points"][0],
                                   "diameter": h.def["diameter"],
                                   "depth": h.def["extent"]["depth"],
                                   "thread": h.def["thread"]["designation"]})
                        })
                        .collect();
                    let clashes: Vec<FastenerClash> = plans
                        .iter()
                        .flat_map(|p| p.clashes.iter().cloned())
                        .collect();
                    let mut answer = json!({
                        "frame": frame_json(&active.after(&plan.placement)),
                        "place": "junction",
                        "junction": plan.junction.id,
                        "fasteners": plan.fastener_frames.iter().map(|(name, t)| {
                            json!({"frame": name, "at": frame_json(&active.after(t))})
                        }).collect::<Vec<_>>(),
                        "fastener_parts": plan.fasteners.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
                        "machining": machining,
                        "warnings": plan.warnings,
                        "body": "see analysis_shape",
                        "problems": [],
                        // Its side and slot (mitcad#3654).
                        "flip": input.flip,
                        "flipped": plan.flipped,
                        "flips": plan.flips,
                        "slot": plan.slot,
                        "slots": plan.slots,
                        "slot_frame": plan.slot_frame,
                        "leans": plan.leans,
                        "frames": plans.iter().map(|p| frame_json(&active.after(&p.placement)))
                            .collect::<Vec<_>>(),
                    });
                    // Its fasteners without room (mitcad#3655).
                    add_clashes(self, &mut answer, &clashes);
                    answer
                }
                Err(e) => problems(e),
            },
        })
    }

    fn ray_target(
        &self,
        start: mitcad_model::internal::build::V3,
        along: mitcad_model::internal::build::V3,
        except: Option<ComponentUid>,
        mode: BoundMode,
    ) -> Option<RayHit> {
        use mitcad_model::internal::build::{
            box_along, dot, in_box, moved_box, ray_plane, unit, z_axis,
        };
        let along = unit(along)?;
        let active = self.host_placement();
        let mut best: Option<(f64, Vec<OccurrenceUid>, GeomRef, f64)> = None;
        for info in self.build_parts_info() {
            if Some(info.component) == except {
                continue;
            }
            let (Some(path), Some(part), Some(bounds)) = (
                self.placed_in_host(info.component),
                info.part,
                self.part_bounds(info.component),
            ) else {
                continue;
            };
            let world = active.after(&self.path_transform(&path));
            let world_box = moved_box(&bounds, &world);
            for (name, local) in &info.mounts {
                let kind = info.frame_kind(name);
                if kind != "slot" && kind != "end" && !info.is_side(name) {
                    continue;
                }
                let frame = world.after(local);
                let n = z_axis(&frame);
                if dot(n, along) > -1e-6 {
                    continue;
                }
                let Some(t) = ray_plane(start, along, frame.translation, n) else {
                    continue;
                };
                if t <= 1e-6 {
                    continue;
                }
                let point = mitcad_model::internal::build::add(
                    start,
                    mitcad_model::internal::build::scale(along, t),
                );
                if !in_box(point, &world_box, 1e-3) {
                    continue;
                }
                if best.as_ref().is_none_or(|(d, ..)| t < *d) {
                    let far = box_along(&bounds, &world, start, along).1;
                    let value = match mode {
                        BoundMode::Face | BoundMode::ToFace | BoundMode::ToOrigin => t,
                        BoundMode::Centre => (t + far) / 2.0,
                        BoundMode::Through => far,
                    };
                    best = Some((
                        t,
                        path.clone(),
                        GeomRef::Mount {
                            feature: part,
                            name: name.clone(),
                        },
                        value,
                    ));
                }
            }
        }
        best.map(|(_, path, geometry, value)| (path, geometry, value))
    }

    fn build_preview_shape(
        &self,
        fields: Map<String, Value>,
    ) -> Result<Option<K::Shape>, ApiError> {
        // The source evaluated once per set of values: a set's members
        // share them but for their lengths.
        let mut evaluations = Vec::new();
        let request = self.preview_input(fields)?;
        // The parts of the connection asked for (mitcad#7472).
        let mut joined = match &request {
            PreviewInput::Place(input) if input.connection.is_some() => {
                match connections::trial(self, |doc| doc.build_place(input)) {
                    Some(Ok((doc, placed))) => connections::trial_bodies(&doc, &placed),
                    _ => Vec::new(),
                }
            }
            PreviewInput::Connect(input) if joins(input) => {
                match connections::trial(self, |doc| doc.build_connect(input)) {
                    Some(Ok((doc, placed))) => connections::trial_bodies(&doc, &placed),
                    Some(Err(e)) => return Err(e.into()),
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        let mut shapes = match request {
            PreviewInput::Connect(input) if joins(&input) => Vec::new(),
            // Members along sketch lines (mitcad#1965): each one with its
            // ends as its joints make them (mitcad#5893); run from its
            // frame's start as placed.
            PreviewInput::Place(input) if input.lines.is_some() => {
                let mut shapes = Vec::new();
                let planned = self.line_plan(&input)?;
                for member in planned.members {
                    let plan = joined_plan(&member);
                    let shown = PlaceInput {
                        flip: false,
                        ..member.input
                    };
                    shapes.extend(self.placing_preview_bodies(
                        &shown,
                        &plan,
                        None,
                        &mut evaluations,
                    )?);
                }
                // Those placed earlier that they change, as they will be
                // (mitcad#7751): drawn in place of the ones shown now.
                for member in planned.existing.iter().filter(|m| m.changed) {
                    let mut values = member.values.clone();
                    if let Some(meta) = &member.source.meta.length {
                        values.insert(meta.parameter.clone(), ValueInput::Number(member.length));
                    }
                    let cuts = PreviewCuts {
                        touch: Some(("end_a", member.end_a)),
                        ends: Some((&member.ends, member.length)),
                        bound_length: true,
                        ..PreviewCuts::default()
                    };
                    // Its source and its row are not the new ones'.
                    shapes.extend(self.preview_bodies(
                        &member.source,
                        &values,
                        member.placement,
                        cuts,
                        &mut Vec::new(),
                    )?);
                }
                shapes
            }
            PreviewInput::Place(input) => match &input.spacing {
                Some(spacing) => {
                    let set = self.plan_set(&input, spacing)?;
                    let last = set.plans.len().saturating_sub(1);
                    let mut shapes = Vec::new();
                    for (i, plan) in set.plans.iter().enumerate() {
                        let rip = if i == last { set.rip.as_ref() } else { None };
                        shapes.extend(self.placing_preview_bodies(
                            &input,
                            plan,
                            rip,
                            &mut evaluations,
                        )?);
                    }
                    shapes
                }
                None => {
                    let plan = self.preview_place(&input)?;
                    self.placing_preview_bodies(&input, &plan, None, &mut evaluations)?
                }
            },
            PreviewInput::Panel(input) => {
                let plan = self.plan_panel(&input)?;
                self.preview_bodies(
                    &plan.panel.source,
                    &plan.panel.values,
                    plan.placement,
                    PreviewCuts::default(),
                    &mut evaluations,
                )?
            }
            PreviewInput::Connect(input) => {
                if input.joint.is_some() {
                    return Ok(None);
                }
                if self.is_wood_connect(&input) {
                    let plan = self.plan_wood(&input)?;
                    match (plan.lead, plan.placement) {
                        (Some(lead), Some(placement)) => self.preview_bodies(
                            &lead.source,
                            &BTreeMap::new(),
                            placement,
                            PreviewCuts::default(),
                            &mut evaluations,
                        )?,
                        _ => return Ok(None),
                    }
                } else {
                    // One connector, or one on each slot (mitcad#3654).
                    let mut bodies = Vec::new();
                    for plan in self.plan_connects(&input)? {
                        bodies.extend(self.preview_bodies(
                            &plan.connector.source,
                            &BTreeMap::new(),
                            plan.placement,
                            PreviewCuts::default(),
                            &mut evaluations,
                        )?);
                    }
                    bodies
                }
            }
        };
        shapes.append(&mut joined);
        Ok(match shapes.len() {
            0 => None,
            1 => shapes.pop(),
            _ => Some(
                self.kernel()
                    .compound(&shapes)
                    .map_err(|e| ApiError(e.to_string()))?,
            ),
        })
    }

    fn host_json(&self) -> Value {
        let a = self.assembly();
        let host = self.build_host();
        let path = if host.is_root() {
            String::new()
        } else {
            a.paths_to(host)
                .first()
                .map(|p| path_text(p))
                .unwrap_or_default()
        };
        json!({
            "component": host,
            "name": a.name(host),
            "path": path,
            "active": a.active,
        })
    }

    fn build_parts_json(&self) -> Value {
        let params = self.parameters();
        let angle = |id: ParamId| params.value(id);
        // End caps (mitcad#2243).
        let caps = self.end_caps();
        let frame_plates = self.frame_plates();
        // The members the fasteners' seats are measured on, each once.
        let members = Members::new(self);
        let parts: Vec<Value> = self
            .build_parts_info()
            .into_iter()
            .map(|info| {
                let config = info.config();
                let designation = info.designation(params);
                let part_number = info
                    .source
                    .as_ref()
                    .map(|s| mitcad_model::internal::build::part_number(s, info.row.as_deref()));
                let bound = info.record.bound.iter().find_map(|uid| {
                    let entry = self.feature(*uid)?;
                    let FeatureDef::BoundLength(b) = &entry.def else {
                        return None;
                    };
                    Some(json!({
                        "feature": uid,
                        "parameter": params.name(b.parameter),
                        "to": {"occurrence": b.to.occurrence.to_string(), "geometry": b.to.geometry},
                        "mode": b.mode.as_str(),
                        // The offset of a length to a face (mitcad#1630),
                        // else the overlap or gap.
                        "add": b.add.and_then(|id| params.value(id)).unwrap_or(0.0),
                    }))
                });
                let (flip, rotate) = match info.record.joint.and_then(|j| self.feature(j)) {
                    Some(entry) => match &entry.def {
                        FeatureDef::Joint(j) => (
                            matches!(&j.a.geometry, GeomRef::Mount { name, .. } if name == "end_b"),
                            j.angle.and_then(|id| params.value(id)).unwrap_or(0.0),
                        ),
                        _ => (false, 0.0),
                    },
                    None => (false, 0.0),
                };
                // A connector at a junction sits on its own frames, never on
                // `end_b`: its Flip is in its record (mitcad#6326).
                let flip = if info.record.role == BuildRole::Connector && info.record.junction.is_some() {
                    info.record.connector_flip
                } else {
                    flip
                };
                let machining: Vec<Value> = self
                    .part_machining(&info)
                    .into_iter()
                    .filter(|(_, m)| m.connector.is_none())
                    .map(|(_, m)| {
                        json!({
                            "end": if m.at == "end_b" { "b" } else { "a" },
                            "hole": {"diameter": m.diameter, "depth": m.depth, "thread": m.thread},
                        })
                    })
                    .collect();
                let mut part = json!({
                    "component": info.component,
                    "name": info.name,
                    "role": info.record.role.as_str(),
                    "source": info.record.source,
                    "part": info.part,
                    "joint": info.record.joint,
                    "designation": designation,
                    "supplier": info.source.as_ref().map(|s| s.supplier.clone()),
                    "part_number": part_number,
                    "config": config,
                    "length": info.length.map(|(_, l)| l),
                    "ends": info.ends().map(|e| ends_json(
                        e,
                        info.end_tilts,
                        info.end_turns.map(mitcad_model::features::end_trim::between_tilts),
                        &angle,
                    )),
                    "bound": bound,
                    "flip": flip,
                    "rotate": rotate,
                    "tilt": info.record.tilt.unwrap_or(0.0),
                    "added_by": info.record.added_by,
                    "adds": info.record.adds,
                    "junction": info.record.junction,
                    "from": info.record.from.map(|f| f.as_str()),
                    "machining": machining,
                    "seating": self.wood_seating_json(&members, &info),
                    // Timber construction (mitcad#478).
                    "kind": info.is_timber().then_some("timber"),
                    "grade": info.record.grade.clone().or_else(|| {
                        info.meta.material.as_ref().map(|m| m.grade.clone()).filter(|g| !g.is_empty())
                    }),
                    "set": info.record.set,
                    // (Not a mounted component's: its series is kept there,
                    // mitcad#7328, which `build_mounts` gives.)
                    "spacing": info.record.spacing.as_ref()
                        .filter(|_| info.record.role != BuildRole::Mounted)
                        .map(|s| json!({
                        "definition": s["spacing"], "count": s["count"]})),
                    "cuts": info.def.as_ref().map(|d| d.cuts.iter().map(|c| json!({
                        "kind": c.kind, "with": c.with, "junction": c.junction,
                        "size": c.size.map(|id| params.value(id)),
                    })).collect::<Vec<_>>()).unwrap_or_default(),
                    // A profiled board's (mitcad#477).
                    "board": info.meta.board.as_ref().map(|b| json!({
                        "profile": b.profile, "cover": info.meta.cover_width(),
                        "joined": b.is_joined(),
                    })),
                    // Timber frames (mitcad#479).
                    "frame": info.record.frame,
                    // The frame's own component (mitcad#522).
                    "frame_component": info.record.frame.and_then(|l| self.frame_component(l)),
                    "member": info.record.member,
                    "framing": info.record.framing.as_ref().map(|f| json!({
                        "definition": f["frame"], "count": f["count"],
                        // A frame along sketch lines' (mitcad#5579): its
                        // name and the lines picked.
                        "name": f.get("frame").and_then(|d| d.get("name")).or_else(|| f.get("name")),
                        "lines": f.get("lines"),
                        // How its joints are treated now (mitcad#5893):
                        // `mitre`, `butt`, `none` or `custom`.
                        "corners": f.get("lines").and_then(|_| self.lines_frame_corners(info.component))})),
                });
                // The frame's name (a timber frame's or one along sketch
                // lines', mitcad#5579), on every member.
                part["frame_name"] = json!(info.record.frame.and_then(|lead| {
                    let framing = self.assembly().component(lead)?.build.as_ref()?.framing.as_ref()?;
                    framing
                        .get("frame")
                        .and_then(|d| d.get("name"))
                        .or_else(|| framing.get("name"))
                        .cloned()
                }));
                // Which frame it is: `timber` or `lines` (along sketch
                // lines, mitcad#5579); null in none.
                part["frame_kind"] = json!(info.record.frame.and_then(|lead| {
                    let framing = self.assembly().component(lead)?.build.as_ref()?.framing.as_ref()?;
                    Some(if framing.get("lines").is_some() {
                        "lines"
                    } else {
                        "timber"
                    })
                }));
                // Centred between these profiles (mitcad#1401).
                part["gap"] = json!(info.record.gap);
                // A profile whose section is a region of a sketch of the
                // design (mitcad#5762): the sketch and the region; null for
                // a library's part.
                part["section"] = json!(info.source.as_ref().and_then(|s| s.section.clone()));
                // A panel's grain (mitcad#2604): its own, else along its
                // longer side; null for other parts.
                if info.meta.role == BuildRole::Panel
                    && let Some(b) = self.part_bounds(info.component)
                {
                    let (grain, own) = mitcad_model_build::grain_of(
                        info.record.grain.as_deref(),
                        b.max[0] - b.min[0],
                        b.max[1] - b.min[1],
                    );
                    part["grain"] = json!({"along": grain.as_str(), "set": own});
                } else {
                    part["grain"] = Value::Null;
                }
                // A panel's edge banding (mitcad#2604, step 5); null without.
                part["edge_banding"] = json!(info.record.edge_banding);
                // End caps (mitcad#2243): a cap's member, end and values,
                // its plate as its designation; a member's caps by end
                // and how far each end is cut back for an inward one.
                if let Some(cap) = caps.iter().find(|c| c.component == info.component) {
                    part["end_cap"] = cap_json(cap);
                    part["designation"] = json!(self.end_cap_designation(info.component));
                }
                let on = |end: mitcad_model::features::end_cap::CapEnd| {
                    caps.iter()
                        .find(|c| c.member == info.component && c.end == end)
                        .map(|c| c.component)
                };
                part["end_caps"] = json!({
                    "a": on(mitcad_model::features::end_cap::CapEnd::A),
                    "b": on(mitcad_model::features::end_cap::CapEnd::B),
                });
                // A frame's plate, a member's plates by end and its coped
                // ends (mitcad#7286).
                crate::frame_plates::add_to_part(self, &frame_plates, &info, &mut part);
                crate::build_trims::add_to_part(self, &info, &mut part);
                // A profile with slots: the library's caps of its system
                // come first (End Cap's panel says so).
                part["slotted"] = json!(!info.slots().is_empty());
                part["cut_back"] = json!(info.def.as_ref().map(|d| json!({
                    "a": d.cut_back.a.and_then(|id| params.value(id)),
                    "b": d.cut_back.b.and_then(|id| params.value(id)),
                })));
                // Its offset from `from`, as `build_edit`'s `at.offset`
                // takes it (mitcad#1885).
                // On a plane or a face (mitcad#2046): its offset along the
                // normal, as `build_edit`'s `at.offset` takes it there.
                let ground = mitcad_model_build::ground_offset(self, info.component);
                part["offset"] = json!(
                    mitcad_model_build::side_offset(self, info.component).or(ground)
                );
                part["ground"] = json!(ground.is_some());
                // Where the ends `from` names are, in the design
                // (mitcad#6293).
                part["from_ends"] = json!(
                    mitcad_model_build::side_from_ends(self, info.component)
                        .map(|(a, b)| json!({"a": a, "b": b}))
                );
                // A profile placed in parallel (mitcad#2201): the target and
                // its frame, how it stands across the side, its turn (also
                // as `rotate`, which its joint does not turn) and whether
                // its length is the target's.
                part["parallel"] = match mitcad_model_build::parallel_of(self, info.component) {
                    Some(p) => {
                        part["rotate"] = json!(p.rotate);
                        json!({"target": p.target, "frame": p.frame,
                               "across": p.across.map(mitcad_model_build::Across::as_str),
                               "rotate": p.rotate,
                               "length": if p.matched { "match" } else { "typed" }})
                    }
                    None => Value::Null,
                };
                // A member along an edge (mitcad#1814): its edge frame,
                // whose definition has the edge, the face and the offsets,
                // and how it lies.
                part["along"] = match mitcad_model_build::along_of(self, info.component) {
                    Some(along) => {
                        let mut value = json!({"feature": along.frames, "joint": along.joint, "lie": along.lie});
                        // Along a sketch line (mitcad#1965).
                        if let Some(line) = along.line {
                            value["line"] = json!({
                                "align": line.align.as_str(),
                                "rotate": line.rotate,
                                "flip": line.reversed,
                            });
                        }
                        value
                    }
                    None => Value::Null,
                };
                // A part that slides on another (a carriage on its rail,
                // mitcad#2088): its slide drags, within its travel limits
                // (`{min, max, default_min, default_max}` in mm from the
                // rail's end A; null for a part that slides on no length).
                part["slides"] = json!(self.build_part_slides(info.component));
                part["limits"] = match mitcad_model_build::travel_of(self, info.component) {
                    Some(t) => json!({"min": t.min, "max": t.max,
                                      "default_min": t.default_min, "default_max": t.default_max}),
                    None => Value::Null,
                };
                part
            })
            .collect();
        json!({"parts": parts})
    }

    fn build_junctions_json(&self, query: &JunctionsQuery) -> Result<Value, ApiError> {
        let only = match &query.components {
            Some(list) => Some(
                list.iter()
                    .map(|c| self.component_ref(c))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            None => None,
        };
        let active = self.host_placement();
        let side = |s: &mitcad_model_build::JunctionSide| {
            // The part's own axes at end A.
            let world = active.after(&self.path_transform(&s.occurrence));
            let end_a = self
                .part_info(s.component)
                .and_then(|i| i.mount("end_a").copied())
                .map_or([0.0; 3], |t| t.translation);
            let own = mitcad_model::internal::build::frame(
                world.apply_point(end_a),
                world.apply_vector(mitcad_model::internal::build::X),
                world.apply_vector(mitcad_model::internal::build::Z),
            );
            json!({
                "component": s.component,
                "occurrence": path_text(&s.occurrence),
                "at": s.at,
                "frame": frame_json(&own),
                "at_frame": frame_json(&s.frame),
            })
        };
        let junctions: Vec<Value> = self
            .build_junctions(only.as_deref())
            .iter()
            .map(|j| {
                let mut value = json!({
                    "id": j.id,
                    "kind": j.kind,
                    "a": side(&j.a),
                    "b": side(&j.b),
                    "angle": j.angle,
                    "systems": j.systems.iter().map(|s| s.as_ref().map(|s| s.label())).collect::<Vec<_>>(),
                    "space": {"x": j.space[0], "y": j.space[1], "z": j.space[2]},
                    "connectors": j.connectors,
                    // What connects them, and the junctions joined alike
                    // (mitcad#7472).
                    "connection": connections::connection_json(self, j),
                    "alike": connections::alike(j),
                });
                for (name, s) in [("a", &j.a), ("b", &j.b)] {
                    if let Some(info) = self.part_info(s.component) {
                        let part = connections::placed_side_json(&info);
                        value[name]["part"] = part["part"].clone();
                        value[name]["bores"] = part["bores"].clone();
                    }
                }
                // Two timber members (mitcad#478): how fasteners go.
                let timber = |c| self.part_info(c).is_some_and(|i| i.is_timber());
                if timber(j.a.component)
                    && timber(j.b.component)
                    && let Some(f) = self.fastening(j)
                {
                    value["wood"] = mitcad_model_build::internal::wood_json(&f, j);
                }
                value
            })
            .collect();
        Ok(json!({"junctions": junctions}))
    }

    fn build_end_meets_json(&self, query: &EndMeetsQuery) -> Result<Value, ApiError> {
        let only = match &query.component {
            Some(c) => Some(self.component_ref(c)?),
            None => None,
        };
        let active = self.host_placement();
        let end_name = |b: bool| if b { "b" } else { "a" };
        let ends: Vec<Value> = self
            .build_end_meets(only, query.meets)
            .iter()
            .map(|e| {
                let leans: Map<String, Value> = ["x", "-x", "y", "-y"]
                    .iter()
                    .zip(e.leans)
                    .map(|(t, v)| ((*t).to_owned(), json!(active.apply_vector(v))))
                    .collect();
                let (meets, why) = match &e.meets {
                    Ok(m) => (
                        json!({
                            "component": m.other,
                            "occurrence": path_text(&m.other_path),
                            "end": end_name(m.other_end_b),
                            "angle": m.angle,
                            "lengthen": m.lengthen[0],
                            "other_lengthen": m.lengthen[1],
                            "tilt": m.tilts[0].as_str(),
                            "other_tilt": m.tilts[1].as_str(),
                            "away": m.away.as_str(),
                            "across": [m.across[0].as_str(), m.across[1].as_str()],
                            "problem": m.problem,
                        }),
                        Value::Null,
                    ),
                    Err(why) if why.is_empty() => (Value::Null, Value::Null),
                    Err(why) => (Value::Null, json!(why)),
                };
                // The joint it is in and its condition (mitcad#2200).
                let joint = match &e.joint {
                    Some(j) => json!({
                        "kind": j.kind.as_str(),
                        "component": j.other,
                        "end": j.other_end_b.map(end_name),
                        "condition": j.condition.as_str(),
                        "through": j.through,
                        "problem": j.problem,
                        "warning": j.warning,
                    }),
                    None => Value::Null,
                };
                json!({
                    "component": e.component,
                    "occurrence": path_text(&e.path),
                    "end": end_name(e.end_b),
                    "point": active.apply_point(e.point),
                    "out": active.apply_vector(e.out),
                    "leans": leans,
                    "meets": meets,
                    "why": why,
                    "joint": joint,
                    // What coping it is (mitcad#7286).
                    "cope": e.cope.as_ref().map(|c| json!({
                        "components": c.to,
                        "coped": c.coped,
                        "gap": c.gap,
                        "angle": c.angle,
                        "problem": c.problem,
                    })),
                })
            })
            .collect();
        Ok(json!({"ends": ends, "near": mitcad_model_build::NEAR}))
    }

    fn build_cut_list_json(&self, query: &CutListQuery) -> Result<Value, ApiError> {
        let kerf = query.kerf.unwrap_or(CutListOptions::default().kerf);
        if !(kerf.is_finite() && kerf >= 0.0) {
            return Err(ApiError(format!(
                "the kerf must be zero or more, got {kerf}"
            )));
        }
        if let Some(a) = &query.allowance
            && ![a.length, a.width, a.thickness]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0)
        {
            return Err(ApiError("the allowances must be zero or more".to_owned()));
        }
        if query
            .prices
            .iter()
            .any(|p| !(p.price.is_finite() && p.price >= 0.0))
        {
            return Err(ApiError("a price must be zero or more".to_owned()));
        }
        let list = self.build_cut_list(CutListOptions { kerf });
        let end = |e: &Option<(f64, mitcad_model::features::derived_part::Tilt)>,
                   turn: Option<f64>| match e {
            Some((angle, tilt)) => {
                let mut cut = json!({"angle": angle, "tilt": tilt.as_str()});
                // One trimmed to a face leans any way (mitcad#8196).
                if let Some(turn) = turn {
                    cut["turn_angle"] = json!(turn);
                }
                cut
            }
            None => Value::Null,
        };
        let has_timber = list.timber.is_some();
        let profiled = list.timber.is_some_and(|t| t.area.is_some());
        let rows: Vec<Value> = list
            .rows
            .iter()
            .map(|r| {
                let mut row = json!({
                    "source": r.source,
                    "designation": r.designation,
                    "supplier": r.supplier,
                    "part_number": r.part_number,
                    "config": r.config,
                    "length": r.length,
                    "ends": {"a": end(&r.ends[0], r.turns[0]), "b": end(&r.ends[1], r.turns[1])},
                    "machining": r.machining.iter().map(|m| match &m.kind {
                        // Joinery (mitcad#478).
                        Some(kind) => json!({
                            "at": null, "kind": kind, "size": m.size, "with": m.with,
                            "depth": m.depth, "diameter": null, "thread": null,
                            "connector": null,
                        }),
                        None => {
                            let mut hole = json!({
                                "at": m.at, "diameter": m.diameter, "depth": m.depth,
                                "thread": m.thread, "connector": m.connector,
                            });
                            // Where it is on the profile (mitcad#7472).
                            if let Some(place) = &m.place {
                                hole["place"] = json!(place);
                                hole["own"] = json!(m.own);
                            }
                            hole
                        }
                    }).collect::<Vec<_>>(),
                    // How each end is ordered with its holes (mitcad#7472).
                    "codes": {"a": r.codes[0], "b": r.codes[1]},
                    "features": r.features,
                    "quantity": r.quantity,
                    "mass": r.mass,
                    "components": r.components,
                    // A timber frame's members by frame (mitcad#522).
                    "frame": r.frame,
                });
                // A section of a typed size (mitcad#1328): its options.
                if let Some(size) = &r.size {
                    row["size"] = json!(size);
                }
                // Coped ends and ends cut to a level plate (mitcad#7286).
                for (name, angles) in [("coped", &r.coped), ("level", &r.level)] {
                    if angles.iter().any(Option::is_some) {
                        row[name] = json!({"a": angles[0], "b": angles[1]});
                    }
                }
                // The timber columns, only in a design with timber.
                if has_timber {
                    let t = r.timber.as_ref();
                    row["kind"] = json!(t.map(|_| "timber"));
                    row["material"] = json!(t.map(|t| json!({
                        "species": t.material.species, "finish": t.material.finish,
                        "grade": t.grade, "density": t.material.density.as_ref()
                            .and_then(|d| d.millimetres()),
                    })));
                    row["nominal"] = json!(t.and_then(|t| t.nominal.map(|n| {
                        let mut nominal = json!({"width": n[0], "height": n[1]});
                        // Its name as sold (`2x4`, mitcad#3210), when it has one.
                        if let Some(name) = &t.nominal_name {
                            nominal["name"] = json!(name);
                        }
                        nominal
                    })));
                    row["section"] = json!(t.map(|t| json!({
                        "width": t.section[0], "height": t.section[1]})));
                    row["availability"] = json!(t.and_then(|t| t.availability.clone()));
                    row["running_metres"] = json!(t.map(|t| t.running_metres));
                    row["volume"] = json!(t.map(|t| t.volume));
                }
                // Profiled boards' columns (mitcad#477), only in a design
                // with profiled boards.
                if profiled {
                    let b = r.timber.as_ref().and_then(|t| t.board.as_ref());
                    row["profile"] = json!(b.map(|b| b.profile.clone()));
                    row["cover"] = json!(b.map(|b| b.cover));
                    row["area"] = json!(b.map(|b| b.area));
                }
                // A timber member's rough size (mitcad#2604, step 5).
                if let (Some(a), Some(t)) = (&query.allowance, r.timber.as_ref()) {
                    row["rough"] = json!({"length": r.length + a.length,
                                          "width": t.section[0] + a.width,
                                          "thickness": t.section[1] + a.thickness});
                }
                if !query.prices.is_empty() {
                    let t = r.timber.as_ref();
                    let metres = r.length * r.quantity as f64 / 1000.0;
                    let area = t.and_then(|t| t.board.as_ref()).map(|b| b.area);
                    row["cost"] = json!(row_cost(
                        &query.prices,
                        &row["source"],
                        [Some(metres), area, t.map(|t| t.volume)]
                    ));
                }
                row
            })
            .collect();
        let stock: Vec<Value> = list
            .stock
            .iter()
            .map(|s| {
                let mut entry = json!({
                    "source": s.source,
                    "designation": s.designation,
                    "stock_length": s.stock_length,
                    "pieces": s.pieces,
                    "bars": s.bars,
                    "needed": s.needed,
                    "offcut": s.offcut,
                    "too_long": s.too_long,
                });
                if s.config.is_some() {
                    entry["config"] = json!(s.config);
                }
                if !s.stock_lengths.is_empty() {
                    entry["stock_lengths"] = json!(s.stock_lengths);
                }
                entry
            })
            .collect();
        let other: Vec<Value> = self.parts_list_json()["rows"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|row| {
                row["component"]
                    .as_str()
                    .and_then(|c| c.parse::<ComponentUid>().ok())
                    // A connector that comes mounted is ordered by its
                    // profile's code (mitcad#7472).
                    .is_none_or(|c| !list.cut.contains(&c) && !list.mounted.contains(&c))
            })
            .collect();
        // End caps' plates (mitcad#2243).
        let plates: Vec<Value> = list
            .plates
            .iter()
            .map(|p| {
                json!({
                    "designation": p.designation,
                    "width": p.width,
                    "height": p.height,
                    "thickness": p.thickness,
                    "area": p.area,
                    "disc": p.disc,
                    "material": p.material,
                    "quantity": p.quantity,
                    "mass": p.mass,
                    "components": p.components,
                    "members": p.members,
                    "holes": p.holes,
                    "frame": p.frame,
                })
            })
            .collect();
        let mut answer = json!({"rows": rows, "stock": stock, "kerf": kerf, "other": other,
                                "plates": plates});
        // The profiles and panels without a row, and why (mitcad#7465).
        answer["left_out"] = list
            .left_out
            .iter()
            .map(|(component, reason)| json!({"component": component, "reason": reason}))
            .collect();
        // The panels by their size as cut (mitcad#2604), with their totals.
        let sheets: Vec<Value> = list
            .sheets
            .iter()
            .map(|s| {
                let mut sheet = json!({
                    "source": s.source,
                    "designation": s.designation,
                    "supplier": s.supplier,
                    "part_number": s.part_number,
                    "config": s.config,
                    "width": s.width,
                    "height": s.height,
                    "thickness": s.thickness,
                    "grain": s.grain.as_str(),
                    "grain_set": s.grain_set,
                    "material": {"species": s.material.species, "product": s.material.product},
                    "machining": s.machining,
                    "quantity": s.quantity,
                    "components": s.components,
                    "area": s.area,
                    "volume": s.volume,
                    "board_feet": s.board_feet,
                    "mass": s.mass,
                    // Edge banding (mitcad#2604, step 5): the banded edges
                    // and the band's thickness, the size to cut before
                    // banding, the bands' length over the quantity.
                    "edge_banding": s.edge_banding,
                    "cut_width": s.cut_width,
                    "cut_height": s.cut_height,
                    "banding_length": s.banding_length,
                });
                // Where its panels lie on the design's nests (mitcad#2604,
                // step 5; Nest Parts, mitcad#3362): each copy of a body of
                // its components, by its nest and key.
                let nested: Vec<Value> = self
                    .cam()
                    .nests
                    .iter()
                    .flat_map(|nest| {
                        nest.layout
                            .copies
                            .iter()
                            .filter(|c| {
                                self.body_component(c.body)
                                    .is_some_and(|k| s.components.contains(&k))
                            })
                            .map(move |c| {
                                json!({"nest": nest.id, "name": nest.name, "sheet": c.sheet,
                                       "key": c.key})
                            })
                    })
                    .collect();
                sheet["nested"] = json!(nested);
                // Its rough size (mitcad#2604, step 5): the length
                // allowance along the grain.
                if let Some(a) = &query.allowance {
                    let along_width = s.grain.as_str() == "width";
                    let (wa, ha) = if along_width {
                        (a.length, a.width)
                    } else {
                        (a.width, a.length)
                    };
                    // From the size to cut before banding (mitcad#2604:
                    // the same as its size without bands).
                    sheet["rough"] = json!({"width": s.cut_width + wa, "height": s.cut_height + ha,
                                            "thickness": s.thickness + a.thickness});
                }
                if !query.prices.is_empty() {
                    sheet["cost"] = json!(row_cost(
                        &query.prices,
                        &sheet["source"],
                        [None, Some(s.area), Some(s.volume)]
                    ));
                }
                sheet
            })
            .collect();
        // The cost of the rows and sheets a price fits (mitcad#2604, step
        // 5): only when prices are given.
        if !query.prices.is_empty() {
            let total: f64 = answer["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(sheets.iter())
                .filter_map(|r| r["cost"].as_f64())
                .sum();
            answer["cost"] = json!(total);
        }
        answer["sheets"] = json!(sheets);
        answer["sheet_totals"] = json!({
            "area": list.sheets.iter().map(|s| s.area).sum::<f64>(),
            "volume": list.sheets.iter().map(|s| s.volume).sum::<f64>(),
            "board_feet": list.sheets.iter().map(|s| s.board_feet).sum::<f64>(),
            "mass": list.sheets.iter().map(|s| s.mass.unwrap_or(0.0) * s.quantity as f64).sum::<f64>(),
            "banding_length": list.sheets.iter().map(|s| s.banding_length).sum::<f64>(),
        });
        if let Some(t) = &list.timber {
            answer["timber"] = json!(true);
            answer["totals"] = json!({
                "running_metres": t.running_metres, "volume": t.volume, "mass": t.mass});
            if let Some(area) = t.area {
                answer["profiled"] = json!(true);
                answer["totals"]["area"] = json!(area);
            }
        }
        // The welds (mitcad#2644).
        Ok(super::welds::with_welds(self, query.welds, answer))
    }
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait BuildLocal<K: Kernel> {
    /// What a connection of a placing is picked by (mitcad#7472): the
    /// systems and parts of the profile whose end meets (a) and of the
    /// other (b), as a junction of `build_junctions` has them; null where
    /// it meets no profile.
    fn meets_json(&self, input: &PlaceInput, plan: &Plan) -> Value;

    /// The kind of junction a profile placed on another's side or end makes
    /// there, as `build_junctions` will say it.
    fn meeting_kind(&self, plan: &Plan) -> &'static str;

    /// The frame along sketch lines `component` is in, or is, in the
    /// answer of an edit of the whole (mitcad#5579): its name, own
    /// component and members.
    fn add_lines_frame(&self, component: &str, answer: &mut Value);

    /// The joinery cuts of a junction in derived parts (mitcad#478):
    /// `{component, kind, size}`.
    fn joinery_json(&self, parts: &[mitcad_model::ids::FeatureUid], junction: &str) -> Vec<Value>;

    /// Reads a preview request (`build_preview`, `analysis_shape`):
    /// build_place's, build_panel's or build_connect's fields.
    fn preview_input(&self, fields: Map<String, Value>) -> Result<PreviewInput, ApiError>;

    /// What a placing's ray meets and the new part's length: a length
    /// given is the value; else what the ray gives, else the source's
    /// default. The preview's shape is cut to the same length.
    fn place_preview_length(
        &self,
        input: &PlaceInput,
        plan: &Plan,
    ) -> Result<(Option<RayHit>, Option<f64>), ApiError>;

    /// A placing's preview.
    fn place_preview_json(&self, input: &PlaceInput, plan: &Plan) -> Result<Value, ApiError>;

    /// A placing's bodies in the design's coordinates, as the preview shows
    /// them: a bound length (or none given) is the ray's, as the query
    /// says, not the source's default; `rip` a set's last member's rip.
    fn placing_preview_bodies(
        &self,
        input: &PlaceInput,
        plan: &Plan,
        rip: Option<&PartCut<ValueInput>>,
        evaluations: &mut Evaluations<K::Shape>,
    ) -> Result<Vec<K::Shape>, ApiError>;

    /// A profile placed earlier that new ones along sketch lines join, as
    /// the placing leaves it (mitcad#7751).
    fn existing_json(&self, member: &ExistingMember) -> Value;

    /// A source's bodies at `values`, placed by `placement` in the BUILD
    /// host, with `cuts`; the source evaluated once per values in
    /// `evaluations`.
    fn preview_bodies(
        &self,
        source: &SourceUse,
        values: &BTreeMap<String, ValueInput>,
        placement: Transform,
        cuts: PreviewCuts<'_>,
        evaluations: &mut Evaluations<K::Shape>,
    ) -> Result<Vec<K::Shape>, ApiError>;

    /// Physical head-top distance from a wood fastener's unchanged entry
    /// face. Positive is sunk into the member; negative stands proud.
    /// The members are looked up in `known`.
    fn wood_seating_json(
        &self,
        known: &Members<'_, K>,
        info: &mitcad_model::internal::build::PartInfo,
    ) -> Option<Value>;
}

/// Whether a connecting is of a library's connection or of several
/// junctions at once (mitcad#7472).
fn joins(input: &ConnectInput) -> bool {
    input.connection.is_some() || !input.junctions.is_empty() || input.replace || input.disconnect
}

impl<K: Kernel> BuildLocal<K> for Document<K> {
    fn meets_json(&self, input: &PlaceInput, plan: &Plan) -> Value {
        let own = (
            plan.source.meta.system.as_ref().map(|s| s.label()),
            connections::side_json(
                &plan.source.meta,
                Some(plan.source.def.library.component.as_str()),
            ),
        );
        if plan.source.meta.role != BuildRole::Profile || own.0.is_none() {
            return Value::Null;
        }
        // Along sketch lines the members meet each other.
        let other = if input.lines.is_some() {
            Some(own.clone())
        } else {
            plan.target
                .as_ref()
                .filter(|t| t.info.meta.role == BuildRole::Profile)
                .filter(|_| matches!(plan.place, "side" | "end"))
                .map(|t| {
                    (
                        t.info.meta.system.as_ref().map(|s| s.label()),
                        connections::placed_side_json(&t.info),
                    )
                })
        };
        let Some(other) = other.filter(|o| o.0.is_some()) else {
            return Value::Null;
        };
        // On a side its own end meets; across an end the other's does.
        let (a, b) = if plan.place == "end" {
            (other, own)
        } else {
            (own, other)
        };
        // Along sketch lines the joints are of several kinds: none said.
        let kind = if input.lines.is_some() {
            Value::Null
        } else {
            json!(self.meeting_kind(plan))
        };
        json!({"kind": kind, "systems": [a.0, b.0], "a": a.1, "b": b.1})
    }

    fn meeting_kind(&self, plan: &Plan) -> &'static str {
        use mitcad_model::internal::build::{dot, inverse};
        let (Some(target), Spot::Joint(joint)) = (&plan.target, &plan.spot) else {
            return "T";
        };
        if let Some(end) = &joint.end {
            // Straight on from the end, or turned to a corner there.
            let axis = target
                .placement
                .apply_vector(mitcad_model::internal::build::Z);
            return if dot(end.direction, axis).abs() > 1.0 - 1e-6 {
                "inline"
            } else {
                "L"
            };
        }
        let Some(bounds) = self.part_bounds(target.info.component) else {
            return "T";
        };
        // On a side: a corner within the section's size of an end.
        let foot = inverse(&target.placement).apply_point(joint.frame_b.translation)[2];
        let section = (bounds.max[0] - bounds.min[0]).max(bounds.max[1] - bounds.min[1]);
        let from_end = (foot - bounds.min[2]).min(bounds.max[2] - foot);
        if from_end <= section + 1e-3 { "L" } else { "T" }
    }

    fn add_lines_frame(&self, component: &str, answer: &mut Value) {
        if let Ok(c) = self.component_by_ref(component)
            && let Some((lead, def)) = self.lines_frame(c)
        {
            let members = self.lines_frame_members(lead);
            answer["frame"] = json!({
                "name": def.name,
                "lead": lead,
                "component": self.frame_component(lead),
                "members": members,
                "count": members.len(),
                // How its joints are treated now (mitcad#5893).
                "corners": self.lines_frame_corners(lead),
            });
        }
    }

    fn joinery_json(&self, parts: &[mitcad_model::ids::FeatureUid], junction: &str) -> Vec<Value> {
        let params = self.parameters();
        let mut out = Vec::new();
        for part in parts {
            let Some(entry) = self.feature(*part) else {
                continue;
            };
            let FeatureDef::DerivedPart(d) = &entry.def else {
                continue;
            };
            for c in d
                .cuts
                .iter()
                .filter(|c| c.junction.as_deref() == Some(junction))
            {
                out.push(json!({
                    "component": entry.component,
                    "kind": c.kind,
                    "size": c.size.map(|id| params.value(id)),
                }));
            }
        }
        out
    }

    fn preview_input(&self, mut fields: Map<String, Value>) -> Result<PreviewInput, ApiError> {
        fields.remove("query");
        fields.remove("shape");
        let value = Value::Object(fields);
        if value.get("junction").is_some()
            || value.get("junctions").is_some()
            || value.get("end").is_some()
            || value.get("joint").is_some()
        {
            return super::parse(value, "build_preview")
                .map(|input| PreviewInput::Connect(Box::new(input)));
        }
        let part: PartInput = super::parse(value["part"].clone(), "part")?;
        let panel = self
            .source_use(&part)
            .is_ok_and(|s| s.meta.role == BuildRole::Panel);
        if panel {
            super::parse(value, "build_preview").map(|input| PreviewInput::Panel(Box::new(input)))
        } else {
            super::parse(value, "build_preview").map(|input| PreviewInput::Place(Box::new(input)))
        }
    }

    fn place_preview_length(
        &self,
        input: &PlaceInput,
        plan: &Plan,
    ) -> Result<(Option<RayHit>, Option<f64>), ApiError> {
        let world = self.host_placement().after(&plan.placement);
        let flip = input.flip;
        let touch = plan
            .mounts
            .get(if flip { "end_b" } else { "end_a" })
            .copied();
        let start = touch.map_or(world.translation, |t| world.apply_point(t.translation));
        let along = world.apply_vector(if flip {
            [0.0, 0.0, -1.0]
        } else {
            mitcad_model::internal::build::Z
        });
        let mode = match &plan.length {
            LengthPlan::Bound { mode, .. } => *mode,
            _ => BoundMode::Face,
        };
        let hit = self.ray_target(
            start,
            along,
            plan.target.as_ref().map(|t| t.info.component),
            mode,
        );
        // A member by two points without a length is as long as their
        // distance, whatever the ray meets (mitcad#478); the ray still
        // names the target an auto length would bind to.
        let given = matches!(
            input.length,
            Some(mitcad_model_build::LengthInput::Value(_))
        ) || (input.to.is_some() && input.length.is_none())
            // Along an edge the edge and its offsets give it (mitcad#1814).
            || input.along.is_some()
            // In parallel the target's length or the typed one (mitcad#2201).
            || plan.place == "parallel";
        let mut length_value = match (&plan.length, &hit) {
            (LengthPlan::None, _) => None,
            (LengthPlan::Bound { first, .. }, _) => Some(*first),
            (LengthPlan::Value(_, v), _) if given => Some(*v),
            (_, Some(hit)) => Some(hit.2),
            (LengthPlan::Value(_, v), None) => Some(*v),
        };
        if let (Some(meta), Some(length)) = (&plan.source.meta.length, length_value) {
            let mut values = plan.values.clone();
            values.insert(meta.parameter.clone(), ValueInput::Number(length));
            let mut chosen = mitcad_model_build::internal::source_option_values(
                self,
                &plan.source.def,
                &values,
            )?;
            if matches!(plan.length, LengthPlan::Bound { .. }) {
                chosen.pinned.insert(meta.parameter.clone());
            }
            let configured = mitcad_model_build::internal::source_state_with_options(
                &plan.source.def,
                plan.source.config.as_deref(),
                &chosen,
            )
            .map_err(ApiError)?;
            let parameter = configured
                .state
                .parameters
                .find(&meta.parameter)
                .ok_or_else(|| ApiError("the length parameter is missing".into()))?;
            length_value = Some(
                configured
                    .state
                    .parameters
                    .value(parameter)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| ApiError("the configured length is not finite".into()))?,
            );
        }
        Ok((hit, length_value))
    }

    fn place_preview_json(&self, input: &PlaceInput, plan: &Plan) -> Result<Value, ApiError> {
        let active = self.host_placement();
        let world = active.after(&plan.placement);
        let end_a = plan.mounts.get("end_a").map_or([0.0; 3], |t| t.translation);
        let frame = mitcad_model::internal::build::frame(
            world.apply_point(end_a),
            world.apply_vector(mitcad_model::internal::build::X),
            world.apply_vector(mitcad_model::internal::build::Z),
        );
        let params = |c: &Option<EndCut<ValueInput>>| match c {
            Some(c) => json!({
                "angle": value_in(self, &c.angle, Unit::DEG).ok(),
                "tilt": c.tilt.unwrap_or_default().as_str(),
            }),
            None => Value::Null,
        };
        let mut ends = json!({"a": params(&plan.own_ends.a), "b": params(&plan.own_ends.b)});
        if let Some((part, b, cut)) = &plan.target_ends {
            ends["target"] = json!({
                "part": part,
                "end": if *b { "b" } else { "a" },
                "angle": value_in(self, &cut.angle, Unit::DEG).ok(),
                "tilt": cut.tilt.unwrap_or_default().as_str(),
            });
        }
        let bound_to = match &plan.length {
            LengthPlan::Bound { to, .. } => Some((**to).clone()),
            _ => None,
        };
        let (hit, length_value) = self.place_preview_length(input, plan)?;
        let mode = match &plan.length {
            LengthPlan::Bound { mode, .. } => *mode,
            _ => BoundMode::Face,
        };
        let given = matches!(
            input.length,
            Some(mitcad_model_build::LengthInput::Value(_))
        );
        let default = match &plan.length {
            LengthPlan::Value(_, v) if !given => Some(*v),
            LengthPlan::Bound { source_default, .. } => Some(*source_default),
            _ => None,
        };
        let target = match (bound_to, &hit) {
            (Some(to), _) => {
                json!({"occurrence": to.occurrence.to_string(), "geometry": to.geometry})
            }
            (None, Some((path, geometry, _))) => {
                json!({"occurrence": path_text(path), "geometry": geometry})
            }
            (None, None) => Value::Null,
        };
        // Snaps along the slot of a side placement (mitcad#394): where the
        // new part's near face may go, and the point on the slot where the
        // part then stands (its middle along the slot).
        let mut snaps = Vec::new();
        let mut snapped = Value::Null;
        // In parallel (mitcad#2201) the side as a part on it, without snaps:
        // its offset is typed.
        let parallel = plan.place == "parallel";
        if (plan.place == "side" || parallel)
            && let (Some(target), Spot::Joint(joint)) = (&plan.target, &plan.spot)
            && let GeomRef::Mount { name, .. } = &joint.b.geometry
            && let Some(slot) = target.info.mount(name)
            && let Some(side) = &joint.side
        {
            let to_world = active.after(&target.placement).after(slot);
            let middle = (side.near + side.far) / 2.0;
            let at = |offset: f64| to_world.apply_point([offset - side.near + middle, 0.0, 0.0]);
            // The profile a line-up is with (mitcad#1886).
            let with = |l: &mitcad_model_build::internal::LineUp| {
                json!({"component": l.component, "occurrence": path_text(&l.path),
                       "name": l.name})
            };
            for s in side.snaps().into_iter().filter(|_| !parallel) {
                let mut snap = json!({"kind": s.kind, "offset": s.offset, "point": at(s.offset)});
                if let Some(l) = s.with {
                    snap["with"] = with(l);
                }
                snaps.push(snap);
            }
            // The reference the placement is bound to and the offset from
            // it, as `at.from` and `at.offset` take them (mitcad#417).
            snapped = json!({"kind": side.snapped, "from": side.from.as_str(),
                             "offset": side.from_offset, "point": at(side.offset),
                             "width": side.far - side.near,
                             "long_point": side.long_point,
                             "foot": active.apply_point(joint.frame_b.translation),
                             "normal": active.apply_vector(mitcad_model::internal::build::z_axis(&to_world)),
                             "along": active.apply_vector(mitcad_model::internal::build::x_axis(&to_world))});
            // How it stands across a side with several slots (mitcad#2002):
            // `middle` centred between them, `slot` on one; null on a side
            // with one slot.
            snapped["across"] = json!(side.across);
            // The free stretch it stands in (mitcad#1401): its ends from
            // end A and the profiles around it, for a change of From.
            snapped["with"] = side.line.as_ref().map_or(Value::Null, with);
            snapped["gap"] = match &side.gap {
                Some(g) => json!({"start": g.start, "end": g.end,
                                  "a": g.a.as_ref().map(|s| s.component),
                                  "b": g.b.as_ref().map(|s| s.component)}),
                None => Value::Null,
            };
        }
        // On an end (mitcad#417): straight or turned, the turns the panel
        // offers, a corner's offset and the mitre it gets.
        let mut end = Value::Null;
        if let Spot::Joint(joint) = &plan.spot
            && let Some(e) = &joint.end
        {
            let host = |v: mitcad_model::internal::build::V3| active.apply_vector(v);
            let mitre = match &e.mitre {
                Some(m) => {
                    let cut = match m.cut {
                        MitreCut::New => "new",
                        MitreCut::Existing => "existing",
                        MitreCut::Shared => "shared",
                        MitreCut::None => "none",
                    };
                    let own = plan.own_ends.a.as_ref().or(plan.own_ends.b.as_ref());
                    let angle = match m.cut {
                        MitreCut::Existing => plan.target_ends.as_ref().map(|(_, _, c)| &c.angle),
                        _ => own.map(|c| &c.angle),
                    };
                    json!({"cut": cut,
                           "angle": angle.and_then(|a| value_in(self, a, Unit::DEG).ok())})
                }
                None => json!({"cut": "none", "angle": null}),
            };
            end = json!({
                "zone": e.zone,
                "direction": host(e.direction),
                "turns": e.turns.map(host),
                "offset": e.offset,
                "mitre": mitre,
            });
        }
        // A corner the bound length closes (mitcad#485).
        let closing = match &plan.closing {
            Some(c) => json!({
                "component": c.component,
                "end": if c.end_b { "b" } else { "a" },
                "mitre": if c.cut.is_some() { "shared" } else { "none" },
                "angle": c.cut.as_ref().and_then(|cut| value_in(self, &cut.angle, Unit::DEG).ok()),
            }),
            None => Value::Null,
        };
        // A member by two points (mitcad#509): what each point is on, the
        // ends cut back to a member, and whether it lies on a plane.
        let points = match &plan.between {
            Some(b) => {
                let point = |i: usize| match &b.on[i] {
                    Some((component, name)) => {
                        json!({"on": component, "name": name, "cut": b.cut[i]})
                    }
                    None => json!({"on": null, "name": null, "cut": b.cut[i]}),
                };
                json!({"start": point(0), "end": point(1),
                       "lies": if b.plane { "plane" } else { "free" }})
            }
            None => Value::Null,
        };
        // In parallel (mitcad#2201): the target and its frame the profile
        // lies on, how it stands across the side, its turn, whether its
        // length is the target's, and the side's outward normal.
        let parallel_shown = match (&plan.target, &plan.spot) {
            (Some(target), Spot::Joint(joint)) if parallel => {
                let frame_name = match &joint.b.geometry {
                    GeomRef::Mount { name, .. } => name.clone(),
                    _ => String::new(),
                };
                let target_length = target.info.length.map(|(id, _)| self.parameters().name(id));
                let matched = plan
                    .source
                    .meta
                    .length
                    .as_ref()
                    .and_then(|m| plan.values.get(&m.parameter))
                    .is_some_and(|v| {
                        matches!(v, ValueInput::Name(n) if Some(n.trim()) == target_length.as_deref())
                    });
                let rotate = match &input.rotate {
                    Some(v) => value_in(self, v, Unit::DEG).unwrap_or(0.0),
                    None => 0.0,
                };
                let normal = target
                    .info
                    .mount(&frame_name)
                    .map(|t| active.after(&target.placement).after(t))
                    .map(|t| mitcad_model::internal::build::z_axis(&t));
                json!({
                    "target": target.info.component,
                    "occurrence": path_text(&target.path),
                    "frame": frame_name,
                    "across": joint.side.as_ref().and_then(|s| s.across),
                    "rotate": rotate,
                    "length": if matched { "match" } else { "typed" },
                    "normal": normal,
                })
            }
            _ => Value::Null,
        };
        Ok(json!({
            "frame": frame_json(&frame),
            "place": plan.place,
            "parallel": parallel_shown,
            "closing": closing,
            "points": points,
            "length": {
                "value": length_value,
                "default": default,
                "target": target,
                "mode": mode.as_str(),
            },
            "ends": ends,
            "tilt": plan.tilt,
            "snaps": snaps,
            "side": snapped,
            "end": end,
            "host": self.host_json(),
            "designation": plan.designation,
            "box": plan.bounds.as_ref().map(|b| json!({"min": b.min, "max": b.max})),
            "warnings": plan.warnings,
            "body": "see analysis_shape",
            "problems": [],
        }))
    }

    fn placing_preview_bodies(
        &self,
        input: &PlaceInput,
        plan: &Plan,
        rip: Option<&PartCut<ValueInput>>,
        evaluations: &mut Evaluations<K::Shape>,
    ) -> Result<Vec<K::Shape>, ApiError> {
        let mut values = plan.values.clone();
        let mut cuts = PreviewCuts {
            rip,
            bound_length: matches!(plan.length, LengthPlan::Bound { .. }),
            ..PreviewCuts::default()
        };
        if let (Some(meta), (_, Some(length))) = (
            &plan.source.meta.length,
            self.place_preview_length(input, plan)?,
        ) {
            values.insert(meta.parameter.clone(), ValueInput::Number(length));
            let end = if input.flip { "end_b" } else { "end_a" };
            cuts.touch = plan.mounts.get(end).map(|t| (end, t.translation));
            // Its end cuts as the part will have them (mitres, a tilt's
            // foot, mitcad#443 and #444).
            cuts.ends = Some((&plan.own_ends, length));
        }
        self.preview_bodies(&plan.source, &values, plan.placement, cuts, evaluations)
    }

    fn existing_json(&self, member: &ExistingMember) -> Value {
        let world = self.host_placement().after(&member.placement);
        let cut = |c: &Option<EndCut<ValueInput>>| match c {
            Some(c) => json!({"angle": value_in(self, &c.angle, Unit::DEG).ok(),
                              "tilt": c.tilt.unwrap_or_default().as_str()}),
            None => Value::Null,
        };
        // Its path from the design's root, which the view leaves out while
        // the preview draws it changed.
        let mut path = self.build_host_path();
        path.extend(member.path.iter().copied());
        json!({
            "component": member.component,
            "occurrence": path_text(&path),
            "name": member.name,
            "was": member.was,
            "length": member.length,
            "changed": member.changed,
            "frame": frame_json(&mitcad_model::internal::build::frame(
                world.apply_point(member.end_a),
                world.apply_vector(mitcad_model::internal::build::X),
                world.apply_vector(mitcad_model::internal::build::Z),
            )),
            "ends": {"a": cut(&member.ends.a), "b": cut(&member.ends.b)},
        })
    }

    fn preview_bodies(
        &self,
        source: &SourceUse,
        values: &BTreeMap<String, ValueInput>,
        mut placement: Transform,
        cuts: PreviewCuts<'_>,
        evaluations: &mut Evaluations<K::Shape>,
    ) -> Result<Vec<K::Shape>, ApiError> {
        let PreviewCuts {
            touch,
            ends,
            rip,
            bound_length,
        } = cuts;
        let mut chosen =
            mitcad_model_build::internal::source_option_values(self, &source.def, values)?;
        if bound_length && let Some(meta) = &source.meta.length {
            chosen.pinned.insert(meta.parameter.clone());
        }
        let configured = mitcad_model_build::internal::source_state_with_options(
            &source.def,
            source.config.as_deref(),
            &chosen,
        )
        .map_err(ApiError)?;
        let normalized = chosen.normalized(&configured).map_err(ApiError)?;
        let known = evaluations
            .iter()
            .position(|(options, _)| *options == normalized);
        let index = match known {
            Some(i) => i,
            None => {
                let evaluated =
                    evaluate_source(self.kernel(), &configured.state).map_err(ApiError)?;
                evaluations.push((normalized, evaluated));
                evaluations.len() - 1
            }
        };
        let evaluated = &evaluations[index].1;
        if let Some((end, was)) = touch
            && let Some(now) = evaluated.mounts.get(end)
        {
            let shift = mitcad_vec3::sub(was, now.translation);
            placement = placement.after(&Transform::translation(shift));
        }
        let world = self.host_placement().after(&placement);
        let kernel = self.kernel();
        let failed = |e: mitcad_model::kernel::KernelError| ApiError(e.to_string());
        let section = mitcad_model_build::internal::bounds_of(kernel, &evaluated.bodies);
        // A set's last board ripped (mitcad#478): its box as the derived
        // part cuts it.
        let rip_tool = match rip {
            Some(cut) => {
                let mm = |v: &[ValueInput; 3]| -> Result<[f64; 3], ApiError> {
                    Ok([
                        value_in(self, &v[0], Unit::MM)?,
                        value_in(self, &v[1], Unit::MM)?,
                        value_in(self, &v[2], Unit::MM)?,
                    ])
                };
                let size = mm(&cut.size)?;
                let spec = mitcad_model::transform::PrimitiveSpec {
                    feature: mitcad_model::ids::FeatureUid(0),
                    frame: mitcad_model::profile::SketchFrame {
                        origin: mm(&cut.origin)?,
                        x_axis: cut.x,
                        y_axis: cut.y,
                    },
                    shape: mitcad_model::transform::PrimitiveShape::Box {
                        length: size[0],
                        width: size[1],
                        height: size[2],
                    },
                };
                Some(kernel.primitive(&spec).map_err(failed)?)
            }
            None => None,
        };
        let mut shapes = Vec::new();
        for body in &evaluated.bodies {
            let mut body = body.clone();
            if let Some((cuts, length)) = &ends {
                for b in [false, true] {
                    let Some(cut) = cuts.end(b) else { continue };
                    let angle = value_in(self, &cut.angle, Unit::DEG)?;
                    if angle.abs() <= 1e-12 {
                        continue;
                    }
                    // One trimmed to a face leans any way (mitcad#8196).
                    let lean = match &cut.turn_angle {
                        Some(turn) => mitcad_model::features::end_trim::turned_lean(value_in(
                            self,
                            turn,
                            Unit::DEG,
                        )?),
                        None => cut.tilt.unwrap_or_default().lean(),
                    };
                    let low = match &cut.low {
                        Some(low) => Some(value_in(self, low, Unit::MM)?),
                        None => None,
                    };
                    let Some(plane) = mitcad_model::internal::features::turned_end_plane(
                        section.as_ref(),
                        b,
                        *length,
                        angle,
                        lean,
                        low,
                    ) else {
                        continue;
                    };
                    let tool = mitcad_model::internal::features::end_tool(
                        kernel,
                        mitcad_model::ids::FeatureUid(0),
                        b,
                        *length,
                        plane,
                    )
                    .map_err(failed)?;
                    let output = kernel
                        .boolean(mitcad_model::kernel::BooleanOp::Cut, &[&body], &tool)
                        .map_err(failed)?;
                    if let Some(piece) = output.pieces.into_iter().find(|p| p.sources.contains(&0))
                    {
                        body = piece.shape;
                    }
                }
            }
            if let Some(tool) = &rip_tool {
                let output = kernel
                    .boolean(mitcad_model::kernel::BooleanOp::Cut, &[&body], tool)
                    .map_err(failed)?;
                if let Some(piece) = output.pieces.into_iter().find(|p| p.sources.contains(&0)) {
                    body = piece.shape;
                }
            }
            shapes.push(
                kernel
                    .transform_shape(&body, &world, None)
                    .map_err(failed)?,
            );
        }
        Ok(shapes)
    }

    fn wood_seating_json(
        &self,
        known: &Members<'_, K>,
        info: &mitcad_model::internal::build::PartInfo,
    ) -> Option<Value> {
        info.meta.wood.as_ref()?;
        info.record.junction.as_ref()?;
        let joint = info.record.joint?;
        let entry = self.entry_point_in(known, joint)?;
        let member = known.get(info.component)?;
        let axis = info
            .mounts
            .iter()
            .find(|(name, _)| {
                *name == "axis" || info.meta.frame(name).is_some_and(|f| f.kind == "shaft")
            })?
            .1;
        let local_z = mitcad_model::internal::build::z_axis(axis);
        // A box gives an exact axial extent only for an axis-aligned
        // source. Oblique sources can seat by a named frame, but need a
        // directional kernel extent query for this physical measurement.
        if !mitcad_model_build::internal::shaft_axis_is_aligned(local_z) {
            return None;
        }
        let z = member.placement.apply_vector(local_z);
        let (distance, tip) = member
            .bounds
            .corners()
            .map(|p| {
                mitcad_model::internal::build::dot(
                    mitcad_model::internal::build::sub(member.placement.apply_point(p), entry),
                    z,
                )
            })
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        // The junction's members its shaft passes through (mitcad#521).
        let junction = info.record.junction.as_deref().unwrap_or_default();
        let (met, of) = self.shaft_members(known, junction, entry, z, distance, tip);
        Some(json!({"head_top_distance": distance, "tip_distance": tip,
                    "members": met, "of": of}))
    }
}

/// A number for JSON, null when it is not finite.
fn finite(v: f64) -> Value {
    if v.is_finite() { json!(v) } else { Value::Null }
}
