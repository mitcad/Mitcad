// SPDX-License-Identifier: MIT
//! Mount frames of any part and placing a part by one (mitcad#525;
//! `reference/linked-designs.md`, "Mount frames"; the library side in
//! `docs/libraries.md`, *Mount frames*).
//!
//! A mount frame is a joint origin with a `mount` (or named
//! `mount:<name>`, as BUILD's parts name theirs): where the part lies on
//! a face, goes into a hole or onto a shaft, takes other parts on a grid
//! of cells, or stands on one. Inserting a part keeps its frames as joint
//! origins of its component, so that Joint finds them ready: a copy has
//! the design's own, a linked part gets joint origins on fixed planes
//! where the design has them (read again with its bodies).
//!
//! Placing a part by a frame (`insert_component` with `mount`) snaps the
//! frame onto what was picked, face to face (the joint is flipped), and
//! makes the joint the frame asks for: rigid, planar (free on the face),
//! revolute, cylindrical or a slider along the axis, its free motions
//! driven where the part was placed, so that it moves with what it stands
//! on and a drag still moves it as the joint lets it.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use super::copy::CopySource;
use super::grooves::{GroovePlace, groove_frame};
use super::linked_looks::SourceLook;
use super::mount_size::SizeChoice;
use super::{ComponentCopy, DocState, Document, ModelError, invalid};
use crate::appearance::Appearance;
use crate::assembly::{Assembly, inverse};
use crate::build::value_in;
use crate::datum::{Datum, SurfaceGeometry, Vec3};
use crate::expr::Unit;
use crate::features::geom_ref::{GeomRef, Resolver};
use crate::features::joint::{
    FrameOverride, JointAim, JointDef, JointOrigin, JointOriginDef, MOUNT_PREFIX, MountKind,
    MountSpec, OccurrencePath, evaluated_mount_of, straight_way, turned_along,
};
use crate::features::{FeatureDef, MountThread, ValueInput};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::{
    JointKind, SlideAxis, alignment, apply_override, find_path_from, frame, frame_parts,
    joint_origin_frame, origin_frame, path_component,
};
use crate::kernel::{BoundingBox, Cylinder, Kernel};
use crate::pipe_fit::PipeEnd;
use crate::recompute::Recomputed;
use crate::thread_bore;
use crate::thread_seat::{self, ThreadSeat, ThreadedEnd};
use crate::transform::Transform;
use mitcad_vec3::dot;
use mitcad_vec3::{add, distance, scale, sub, unit};

/// A mount frame of a design: its joint origin and where it is in the
/// design's root coordinates.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct SourceMount {
    pub spec: MountSpec,
    pub feature: FeatureUid,
    pub frame: Transform,
    /// A foot's: how high the design's shown bodies reach above the frame
    /// (along its -z, mm), measured from their bounds (mitcad#2912); None
    /// when not measured or the design has no bodies.
    pub part_height: Option<f64>,
    /// A frame of a component of the design (mitcad#4955): where it is in
    /// that component. None: a frame of the design's root.
    pub inside: Option<FrameInside>,
}

/// Where a mount frame of a component of a design is (mitcad#4955): the
/// design's occurrences from its root down to the component (the first
/// way) and the frame in the component's own coordinates. A design linked
/// with its components puts the frame's joint origin into the component
/// made for that one, so that the frame moves with it (a rod's end with
/// the rod when its slider is driven).
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct FrameInside {
    pub path: Vec<OccurrenceUid>,
    pub local: Transform,
}

impl SourceMount {
    /// How high the part reaches above this frame: the frame's own
    /// `height` when it gives one, else the measured one.
    fn reach(&self) -> Option<f64> {
        self.spec.height_mm().or(self.part_height)
    }
}

/// A mount frame of a placed part: the joint origin and the occurrences
/// from the part's component to the one it is in (empty: the part's own).
#[derive(Debug, Clone, PartialEq)]
pub struct MountFrame {
    pub spec: MountSpec,
    pub path: Vec<OccurrenceUid>,
    pub feature: FeatureUid,
}

/// What an insert made (mitcad#525): the component, its occurrence, its
/// mount frames and, placed by one, the joint and the plan it followed.
#[derive(Debug, Clone, PartialEq)]
pub struct Inserted {
    pub component: ComponentUid,
    pub occurrence: OccurrenceUid,
    pub joint: Option<FeatureUid>,
    pub frames: Vec<MountFrame>,
    pub plan: Option<MountPlan>,
    /// Inserted with options (mitcad#801): the constants the source's rules
    /// moved, and the rule a bound value breaks (the part fails with it).
    pub moves: Vec<crate::part_options::OptionMove>,
    pub broken: Option<crate::part_options::BrokenRule>,
    /// Another occurrence of a component of the design already made from
    /// the same source in the same option values (mitcad#2691,
    /// `component_reuse.rs`), not a new component.
    pub reused: bool,
    /// The other parts of a library design of several parts inserted with
    /// this one (mitcad#2909), each a component of its own; empty for any
    /// other insert.
    pub others: Vec<Inserted>,
}

impl Inserted {
    /// The components the insert made (mitcad#3997): its own unless it is
    /// another occurrence of one the design had, and those of the parts
    /// inserted with it.
    pub fn made(&self) -> Vec<ComponentUid> {
        let mut made: Vec<ComponentUid> = Vec::new();
        if !self.reused {
            made.push(self.component);
        }
        for other in &self.others {
            for component in other.made() {
                if !made.contains(&component) {
                    made.push(component);
                }
            }
        }
        made
    }
}

/// Where `insert_component`'s `mount` places the part: by its frame
/// `frame` (the first when left out) on what `at` picked, turned by
/// `rotate` about the frame's z and lifted by `offset` along it; `flip`
/// turns the target over (a plane's other side, a hole's other end); `gap`
/// (mitcad#7161) is the joint's Gap where two threaded ends meet, their
/// default without it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountInput {
    #[serde(default)]
    pub frame: Option<String>,
    pub at: MountAt,
    #[serde(default)]
    pub rotate: Option<ValueInput>,
    #[serde(default)]
    pub offset: Option<ValueInput>,
    #[serde(default)]
    pub gap: Option<ValueInput>,
    #[serde(default)]
    pub flip: bool,
    /// How the part's size is chosen (mitcad#6398, `mount_size.rs`): by
    /// the hole it goes into; left out: as its row and options say.
    #[serde(default)]
    pub size: Option<super::mount_size::MountSize>,
    /// How the frame is chosen where `frame` does not name it (mitcad#7310,
    /// `mount_choice.rs`): the one that fits what was picked; left out: the
    /// first.
    #[serde(default)]
    pub frame_choice: Option<super::mount_choice::FrameChoice>,
    /// With `frame_choice` and `size`: the frames whose size stays as the
    /// options say, a person having set it.
    #[serde(default)]
    pub size_kept: Vec<String>,
    /// What the joint's z axis is turned towards ([`JointDef::aim`]); left
    /// out: the part stands square on what was picked.
    #[serde(default)]
    pub aim: Option<MountAim>,
}

/// What a placement's joint is aimed at: geometry of an occurrence (a path
/// from the active component), and the angle allowed at each end, radians.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountAim {
    #[serde(default)]
    pub occurrence: String,
    pub geometry: GeomRef,
    pub limit: f64,
}

/// What a mount placement picked: geometry of an occurrence (a path from
/// the active component, uids or names; empty: its own geometry), where it
/// was clicked and the way towards the viewer, both in the active
/// component's coordinates; or, instead of `geometry`, `frame`: one of the
/// occurrence's mount frames by its name (mitcad#6398).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountAt {
    #[serde(default)]
    pub occurrence: String,
    #[serde(default)]
    pub geometry: Option<GeomRef>,
    #[serde(default)]
    pub frame: Option<String>,
    #[serde(default)]
    pub point: Option<Vec3>,
    #[serde(default)]
    pub toward: Option<Vec3>,
}

/// A grid placement: the grid's joint origin and the occurrences from the
/// active component to its component, its cells, and the cells the part
/// takes from `cell` (counted from 0 at the grid's origin along its x and
/// y), its footprint as turned by `turns` quarter turns.
#[derive(Debug, Clone, PartialEq)]
pub struct GridPlace {
    pub feature: FeatureUid,
    pub path: Vec<OccurrenceUid>,
    pub pitch: [f64; 2],
    pub cells: [u32; 2],
    pub cell: [u32; 2],
    pub footprint: [u32; 2],
    pub turns: u32,
    /// The grid's free height above its cells, and how high the part
    /// reaches above its foot (mitcad#2912), mm, when known.
    pub height: Option<f64>,
    pub part_height: Option<f64>,
}

/// What a mount placement does: the part's frame, the joint it makes and
/// its side b (the target), where the frame goes and where the new
/// occurrence is then placed (both in the active component).
#[derive(Debug, Clone, PartialEq)]
pub struct MountPlan {
    pub frame: String,
    pub kind: MountKind,
    pub joint: JointKind,
    pub target: JointOrigin,
    /// The target's name: the occurrence path's, or the component's.
    pub target_name: String,
    pub at: Transform,
    pub placement: Transform,
    pub rotate: Option<ValueInput>,
    pub offset: Option<ValueInput>,
    /// The joint's Gap where two threaded ends meet (mitcad#7161).
    pub gap: Option<ValueInput>,
    pub grid: Option<GridPlace>,
    /// An edge placement's (mitcad#3997): the target's edge frame and the
    /// cell along its edge.
    pub edge: Option<EdgePlace>,
    /// The hole's (or the shaft's) mount frame the part goes on, by its
    /// name, when it is one, and its diameter, mm, when known
    /// (mitcad#6398).
    pub target_frame: Option<String>,
    pub target_diameter: Option<f64>,
    /// The size chosen by the hole (mitcad#6398, mitcad#6920), or why the
    /// hole chose none and the part stays as its options say.
    pub size: Option<super::mount_size::FittedSize>,
    pub size_problem: Option<String>,
    /// Why this frame was taken, when the placement asked for the one that
    /// fits (mitcad#7310).
    pub chosen: Option<super::mount_choice::FrameChosen>,
    /// Where its threaded end stands in the target's (mitcad#6756).
    pub seat: Option<ThreadSeat>,
    /// The shaft groove a ring or a key goes into (mitcad#6397).
    pub groove: Option<GroovePlace>,
    /// What the joint is aimed at.
    pub aim: Option<JointAim>,
}

/// An edge placement (mitcad#3997): a part with a grid placed beside a
/// part with a grid of its pitch, by the face frame of its edge that faces
/// the target's edge frame on the face clicked, keeping the target's
/// orientation. The target's frame: its name, its joint origin and the
/// occurrences from the active component to its component; the cell of the
/// target's grid along the edge the part's first edge cell goes on, the
/// edge's cells, and how many whole cells that is from the target's frame.
/// Where the edge's cells are, for the zones Place Component draws: the
/// centre of the first at the frame's height, the way along the edge, the
/// way across the face into the part from its front, and the pitch along
/// the edge (in the active component's coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePlace {
    pub frame: String,
    pub feature: FeatureUid,
    pub path: Vec<OccurrenceUid>,
    pub cell: u32,
    pub cells: u32,
    pub shift: i64,
    pub start: Vec3,
    pub along: Vec3,
    pub across: Vec3,
    pub pitch: f64,
}

/// What an edge placement takes (mitcad#3997): the part's frame, side b,
/// the target's frame there (in the target component), the angle about it
/// that keeps the target's orientation, and the place.
pub(super) struct EdgeAim<'m> {
    own: &'m SourceMount,
    b: JointOrigin,
    at: Transform,
    angle: f64,
    place: EdgePlace,
}

/// A transform's turn alone, without its translation.
fn turn_of(t: &Transform) -> Transform {
    Transform {
        linear: t.linear,
        translation: [0.0; 3],
    }
}

/// A mount frame of the design at the marker below a component: the
/// frame, its joint origin's frame in its own component and in the
/// component asked for.
#[derive(Debug, Clone)]
pub struct FrameAt {
    pub frame: MountFrame,
    pub local: Transform,
    pub at: Transform,
}

/// What a placement's preview needs (`mount_preview`): the part's name,
/// its frames in its own coordinates, the plan (or why it is refused) and
/// where the active component is in the design, for what stands on the
/// target ([`Document::host_world_on`]).
#[derive(Debug, Clone)]
pub struct MountPreview {
    pub name: String,
    pub frames: Vec<(MountSpec, Transform)>,
    pub plan: Option<Result<MountPlan, String>>,
    pub host: Transform,
    /// A foot aimed at a grid (mitcad#3997): the grid's cells, fitting or
    /// not, for Place Component to draw.
    pub zones: Option<GridZones>,
    /// What each body of the part shows, in the order of
    /// [`Document::mount_preview_shapes`], when asked for (mitcad#6717).
    pub looks: Vec<PlacedLook>,
    /// With its threads modeled (mitcad#7715): how many of them stay
    /// cosmetic in this size. None when they were not asked for modeled.
    pub cosmetic_threads: Option<usize>,
}

/// What a body of a part shows once it is placed (mitcad#6717), for the
/// picture shown while it is placed: its appearance (None: the default
/// look) and those of its faces painted in the part's design, each with the
/// faces' places among the body's faces, and its own grain direction
/// (mitcad#7659), in the part's coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlacedLook {
    pub appearance: Option<Appearance>,
    pub faces: Vec<(Appearance, Vec<u32>)>,
    pub grain: Option<[f64; 3]>,
}

/// What Place Component draws of a grid a foot is aimed at (mitcad#3997):
/// the grid's frame (in the active component's coordinates), its pitch and
/// cells, the first cell and the footprint (as turned) the foot would
/// take, the cells parts stand on, why it does not fit there (none: it
/// does), and whether the grid's system fits the foot.
#[derive(Debug, Clone, PartialEq)]
pub struct GridZones {
    /// The occurrences from the active component to the grid's.
    pub path: Vec<OccurrenceUid>,
    pub frame: Transform,
    pub pitch: [f64; 2],
    pub cells: [u32; 2],
    pub cell: [u32; 2],
    pub footprint: [u32; 2],
    pub taken: Vec<[u32; 2]>,
    pub problem: Option<String>,
    pub fits_system: bool,
}

/// A foot's cells on a grid before they are checked (mitcad#3997): the
/// grid, its pitch and cells, the first cell under the pick for the
/// footprint as turned, the turns, the occurrences from the active
/// component to the grid's component, the cells taken (each with who
/// stands there), and the grid's free height and the part's.
struct FootCells {
    grid: FrameAt,
    pitch: [f64; 2],
    cells: [u32; 2],
    cell: [u32; 2],
    footprint: [u32; 2],
    turns: u32,
    full: Vec<OccurrenceUid>,
    taken: Vec<([u32; 2], String)>,
    room: Option<f64>,
    tall: Option<f64>,
}

/// The part a mount placement's preview reads: a library's component or a
/// design file.
#[derive(Debug, Clone, Copy)]
pub enum MountSource<'a> {
    Library(&'a super::LibraryPart),
    File {
        path: &'a str,
        base: Option<&'a Path>,
    },
}

/// The options a preview's part is inserted with (`insert_component`'s
/// `parameters` and `config`): its user parameters' values, expressions of
/// this design's parameters, and a design file's row (None: its default
/// row; a library part's row is its own `config`). Its frames, their cells
/// and its shape then follow them, as the component inserted would.
#[derive(Debug, Clone, Copy)]
pub struct MountOptions<'a> {
    pub parameters: &'a BTreeMap<String, ValueInput>,
    pub config: Option<&'a str>,
}

/// The mount frames of a design before its marker, each name once (the
/// first): its joint origin and its mount, its values read with the
/// design's parameters (mitcad#2691; a frame whose values are wrong is
/// left out, its joint origin fails), without evaluating any feature.
pub(crate) fn listed_mounts(state: &DocState) -> Vec<(FeatureUid, MountSpec)> {
    let mut seen = BTreeSet::new();
    let end = state.marker.min(state.features.len());
    let params = &state.parameters;
    state.features[..end]
        .iter()
        .filter(|entry| !entry.suppressed)
        .filter_map(|entry| match &entry.def {
            FeatureDef::JointOrigin(def) => {
                let spec = evaluated_mount_of(&entry.name, def, params, &state.features)?.ok()?;
                Some((entry.uid, spec))
            }
            _ => None,
        })
        .filter(|(_, spec)| seen.insert(spec.name.clone()))
        .collect()
}

/// The mount frames of an evaluated design, each name once, with their
/// frames in the design's root coordinates (through the first placement
/// of a frame's component).
pub(crate) fn evaluated_mounts<S>(state: &DocState, result: &Recomputed<S>) -> Vec<SourceMount> {
    let placement = |o: OccurrenceUid| {
        result
            .placements
            .get(&o)
            .copied()
            .unwrap_or(Transform::IDENTITY)
    };
    let mut out = Vec::new();
    for (uid, spec) in listed_mounts(state) {
        let Some(entry) = state.entry(uid) else {
            continue;
        };
        let Some(Datum::Plane(plane)) = result.datums.get(&uid).map(|d| d.value) else {
            continue;
        };
        let local = frame(plane.origin, plane.x_axis, plane.normal());
        let (at, inside) = if entry.component.is_root() {
            (local, None)
        } else {
            let Some(path) = state.assembly.paths_to(entry.component).into_iter().next() else {
                continue;
            };
            let at = path
                .iter()
                .fold(Transform::IDENTITY, |t, o| t.after(&placement(*o)))
                .after(&local);
            (at, Some(FrameInside { path, local }))
        };
        out.push(SourceMount {
            spec,
            feature: uid,
            frame: at,
            part_height: None,
            inside,
        });
    }
    out
}

/// Whether a part's height above a frame is to be measured: a foot's that
/// gives none of its own (mitcad#2912).
fn wants_height(mount: &SourceMount) -> bool {
    mount.spec.kind == MountKind::Foot && mount.spec.height.is_none()
}

/// How high boxes reach above a frame (in the coordinates the boxes'
/// transforms carry them into): the most of -z of their corners there,
/// none below 0. A box turned other than by quarter turns is measured as
/// its corners, a little more than its shape.
fn height_above(frame: &Transform, boxes: &[(Transform, BoundingBox)]) -> Option<f64> {
    let back = inverse(frame);
    boxes
        .iter()
        .flat_map(|(placed, b)| {
            let to_frame = back.after(placed);
            b.corners().map(move |c| -to_frame.apply_point(c)[2])
        })
        .reduce(f64::max)
        .map(|h| h.max(0.0))
}

/// The bounds of the shown bodies of an evaluated design, each with its
/// placement in the design's root coordinates.
fn shown_boxes<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
) -> Vec<(Transform, BoundingBox)> {
    let placement = |o: OccurrenceUid| {
        result
            .placements
            .get(&o)
            .copied()
            .unwrap_or(Transform::IDENTITY)
    };
    let owned = |c: ComponentUid| result.bodies_of(c);
    let a = state.assembly.at_placements(&result.placements);
    let mut out = Vec::new();
    for instance in a.instances(&placement, &owned) {
        let shown = state
            .body_attributes
            .get(&instance.body)
            .is_none_or(|b| b.visible);
        if !(instance.visible && shown) {
            continue;
        }
        let Some(shape) = result.bodies.get(&instance.body) else {
            continue;
        };
        if let Ok(Some(b)) = kernel.bounding_box(&shape.value) {
            out.push((instance.transform, b));
        }
    }
    out
}

/// Measures how high an evaluated design reaches above each of its foot
/// frames that gives no height of its own (mitcad#2912): its shown bodies'
/// bounds, with the options or the row it was evaluated in.
pub(crate) fn measure_feet<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    mounts: &mut [SourceMount],
) {
    if !mounts.iter().any(wants_height) {
        return;
    }
    let boxes = shown_boxes(kernel, state, result);
    for mount in mounts.iter_mut().filter(|m| wants_height(m)) {
        mount.part_height = height_above(&mount.frame, &boxes);
    }
}

/// The occurrences from component `from` down to `to` (the first way);
/// empty when they are the same, None when `to` is not below `from`.
pub(super) fn path_down(
    assembly: &Assembly,
    from: ComponentUid,
    to: ComponentUid,
) -> Option<Vec<OccurrenceUid>> {
    fn walk(
        assembly: &Assembly,
        at: ComponentUid,
        to: ComponentUid,
        path: &mut Vec<OccurrenceUid>,
    ) -> bool {
        if at == to {
            return true;
        }
        if path.len() >= 64 {
            return false;
        }
        let children: Vec<(OccurrenceUid, ComponentUid)> = assembly
            .children(at)
            .map(|o| (o.uid, o.component))
            .collect();
        for (uid, component) in children {
            if path.contains(&uid) {
                continue;
            }
            path.push(uid);
            if walk(assembly, component, to, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    walk(assembly, from, to, &mut path).then_some(path)
}

/// Whether `point` (in the target component's coordinates) is over a
/// grid's cells, with half a cell's margin around them.
fn over_grid(g: &FrameAt, point: Vec3) -> bool {
    let q = inverse(&g.at).apply_point(point);
    let [px, py] = g.frame.spec.pitch_mm().unwrap_or([1.0, 1.0]);
    let [nx, ny] = g.frame.spec.cell_counts().unwrap_or([1, 1]);
    (-px / 2.0..=f64::from(nx) * px + px / 2.0).contains(&q[0])
        && (-py / 2.0..=f64::from(ny) * py + py / 2.0).contains(&q[1])
}

/// Where a pick looks at a grid's plane (mitcad#3997): the click moved along
/// the way towards the viewer onto the plane, so that a click through a
/// hole, on a side face or on a part already standing there takes the cell
/// seen; the click itself without that way, or with it along the plane.
fn on_grid_plane(g: &FrameAt, point: Vec3, toward: Option<Vec3>) -> Vec3 {
    let [origin, _, _, z] = frame_parts(&g.at);
    let Some(way) = toward else {
        return point;
    };
    let across = dot(way, z);
    if across.abs() < 1e-6 {
        return point;
    }
    add(point, scale(way, dot(sub(origin, point), z) / across))
}

/// A fixed plane with a frame's origin, z and x.
pub(crate) fn fixed_plane(at: &Transform) -> GeomRef {
    let [origin, x_axis, _, z_axis] = frame_parts(at);
    GeomRef::FixedPlane {
        origin,
        normal: z_axis,
        x_axis: Some(x_axis),
    }
}

/// A linked part's joint origin for a frame of its design.
fn fixed_origin(mount: &SourceMount) -> JointOriginDef<ValueInput> {
    JointOriginDef {
        geometry: fixed_plane(&mount.frame),
        frame_override: None,
        offset: None,
        angle: None,
        flip: false,
        mount: Some(mount.spec.clone()),
    }
}

/// A free feature name for a frame's joint origin: `mount:<name>`, else
/// with a number.
fn frame_feature_name(taken: &mut BTreeSet<String>, spec: &MountSpec) -> String {
    crate::exchange::unique_name(&format!("{MOUNT_PREFIX}{}", spec.name), taken)
}

/// Adds a linked part's mount frames to its component: a joint origin on
/// a fixed plane for each frame of its design, with its mount.
pub(crate) fn add_linked_mounts(
    state: &mut DocState,
    component: ComponentUid,
    mounts: &[SourceMount],
) -> Result<Vec<MountFrame>, ModelError> {
    let mut taken: BTreeSet<String> = state.features.iter().map(|f| f.name.clone()).collect();
    let mut frames = Vec::with_capacity(mounts.len());
    for mount in mounts {
        let name = frame_feature_name(&mut taken, &mount.spec);
        let def = FeatureDef::JointOrigin(fixed_origin(mount));
        let added = state.add_feature_in(&def, Some(&name), component)?;
        frames.push(MountFrame {
            spec: mount.spec.clone(),
            path: Vec::new(),
            feature: added.uid,
        });
    }
    Ok(frames)
}

/// A linked part's mount frames after its design or row changed: each
/// frame of the same name takes the new place, a new one is added; one the
/// design no longer has stays where it was (joints may use it).
pub(crate) fn update_linked_mounts(
    state: &mut DocState,
    component: ComponentUid,
    mounts: &[SourceMount],
) -> Result<(), ModelError> {
    let mut have: BTreeMap<String, FeatureUid> = BTreeMap::new();
    for entry in state.features.iter().filter(|e| e.component == component) {
        if let FeatureDef::JointOrigin(def) = &entry.def
            && let Some(spec) = &def.mount
        {
            have.entry(spec.name.clone()).or_insert(entry.uid);
        }
    }
    let mut added = Vec::new();
    for mount in mounts {
        match have.get(&mount.spec.name) {
            Some(uid) => {
                let position = state.require(*uid)?;
                let mut entry = (*state.features[position]).clone();
                if let FeatureDef::JointOrigin(def) = &mut entry.def {
                    def.geometry = fixed_plane(&mount.frame);
                    def.mount = Some(mount.spec.numbers());
                }
                state.features[position] = Arc::new(entry);
            }
            None => added.push(mount.clone()),
        }
    }
    if !added.is_empty() {
        add_linked_mounts(state, component, &added)?;
    }
    Ok(())
}

/// The frames' paths once a design linked with its components has put
/// them where they ride (mitcad#4955): each frame's occurrences from the
/// linked component `made` down to the component its joint origin is in
/// (empty for one of `made` itself).
pub(crate) fn frame_paths(state: &DocState, made: ComponentUid, frames: &mut [MountFrame]) {
    for frame in frames.iter_mut() {
        if let Some(entry) = state.entry(frame.feature)
            && let Some(path) = path_down(&state.assembly, made, entry.component)
        {
            frame.path = path;
        }
    }
}

/// A design linked with its components (mitcad#4955) after its design or
/// options changed: its mount frames, each beside `homes` (per frame of
/// `mounts`, the component made for the frame's component and the frame
/// in its coordinates; None for a frame of the root). A frame kept from
/// before takes its new place in the component it is in: the linked
/// component's own (a design linked before frames rode on their parts)
/// at the root's frame, a component made for the frame's one at the frame
/// there, another (the design moved the frame to another part) at the
/// root's frame seen from it; a new one is added where it rides. One the
/// design no longer has stays where it was (joints may use it).
pub(crate) fn update_tree_mounts(
    state: &mut DocState,
    made: ComponentUid,
    mounts: &[SourceMount],
    homes: &[Option<(ComponentUid, Transform)>],
    in_tree: &dyn Fn(ComponentUid) -> bool,
) -> Result<(), ModelError> {
    let mut have: BTreeMap<String, FeatureUid> = BTreeMap::new();
    for entry in state
        .features
        .iter()
        .filter(|e| e.component == made || in_tree(e.component))
    {
        if let FeatureDef::JointOrigin(def) = &entry.def
            && let Some(spec) = &def.mount
        {
            have.entry(spec.name.clone()).or_insert(entry.uid);
        }
    }
    let mut taken: BTreeSet<String> = state.features.iter().map(|f| f.name.clone()).collect();
    for (mount, home) in mounts.iter().zip(homes) {
        match have.get(&mount.spec.name) {
            Some(uid) => {
                let position = state.require(*uid)?;
                let mut entry = (*state.features[position]).clone();
                let at = match home {
                    _ if entry.component == made => mount.frame,
                    Some((component, local)) if *component == entry.component => *local,
                    _ => match path_down(&state.assembly, made, entry.component) {
                        Some(path) => inverse(&path.iter().fold(Transform::IDENTITY, |t, o| {
                            t.after(
                                &state
                                    .assembly
                                    .occurrence(*o)
                                    .map_or(Transform::IDENTITY, |x| x.transform),
                            )
                        }))
                        .after(&mount.frame),
                        None => mount.frame,
                    },
                };
                if let FeatureDef::JointOrigin(def) = &mut entry.def {
                    def.geometry = fixed_plane(&at);
                    def.mount = Some(mount.spec.numbers());
                }
                state.features[position] = Arc::new(entry);
            }
            None => {
                let (component, at) = match home {
                    Some((component, local)) => (*component, *local),
                    None => (made, mount.frame),
                };
                let name = frame_feature_name(&mut taken, &mount.spec);
                let placed = SourceMount {
                    frame: at,
                    ..mount.clone()
                };
                let def = FeatureDef::JointOrigin(fixed_origin(&placed));
                state.add_feature_in(&def, Some(&name), component)?;
            }
        }
    }
    Ok(())
}

/// A copied part's mount frames: the copies of the design's joint
/// origins, each with its mount (a frame named `mount:<name>` gets one)
/// and named after it, apart from the names other features have (a copy's
/// features keep their source's names, mitcad#3831; the frames are named
/// here as before, beside an earlier copy's frames).
pub(crate) fn copied_mounts(
    state: &mut DocState,
    made: ComponentUid,
    listed: &[(FeatureUid, MountSpec)],
    copy: &ComponentCopy,
) -> Vec<MountFrame> {
    let frames_made: BTreeSet<FeatureUid> = listed
        .iter()
        .filter_map(|(source, _)| copy.features.get(source).copied())
        .collect();
    let mut taken: BTreeSet<String> = state
        .features
        .iter()
        .filter(|f| !frames_made.contains(&f.uid))
        .map(|f| f.name.clone())
        .collect();
    let mut frames = Vec::new();
    for (source, spec) in listed {
        let Some(&uid) = copy.features.get(source) else {
            continue;
        };
        let Some(position) = state.position(uid) else {
            continue;
        };
        let mut entry = (*state.features[position]).clone();
        let FeatureDef::JointOrigin(def) = &mut entry.def else {
            continue;
        };
        if def.mount.is_none() {
            def.mount = Some(spec.numbers());
        }
        entry.name = frame_feature_name(&mut taken, spec);
        let component = entry.component;
        state.features[position] = Arc::new(entry);
        let Some(path) = path_down(&state.assembly, made, component) else {
            continue;
        };
        frames.push(MountFrame {
            spec: spec.clone(),
            path,
            feature: uid,
        });
    }
    frames
}

/// Makes a placement's joint in `host` between the new occurrence's frame
/// and the target, flipped (the frames face each other), its free motions
/// driven at 0 where the plan placed the part, and places the occurrence
/// there.
pub(crate) fn attach_mount(
    state: &mut DocState,
    host: ComponentUid,
    occurrence: OccurrenceUid,
    frames: &[MountFrame],
    plan: &MountPlan,
) -> Result<FeatureUid, ModelError> {
    let own = frames
        .iter()
        .find(|f| f.spec.name == plan.frame)
        .ok_or_else(|| invalid(format!("the new part has no mount frame {}", plan.frame)))?;
    let mut path = vec![occurrence];
    path.extend(own.path.iter().copied());
    let position = plan
        .joint
        .motions(SlideAxis::Z)
        .into_iter()
        .map(|m| (m, ValueInput::Number(0.0)))
        .collect();
    let nonzero = |v: &Option<ValueInput>| {
        v.clone()
            .filter(|v| !matches!(v, ValueInput::Number(n) if n.abs() < 1e-12))
    };
    let def = JointDef {
        kind: plan.joint,
        slide_axis: SlideAxis::Z,
        a: JointOrigin {
            occurrence: OccurrencePath(path),
            geometry: GeomRef::Datum(own.feature),
            direction: None,
            frame_override: None,
        },
        b: plan.target.clone(),
        x_offset: None,
        y_offset: None,
        offset: nonzero(&plan.offset),
        angle: nonzero(&plan.rotate),
        flip: true,
        limits: BTreeMap::new(),
        position,
        start: BTreeMap::new(),
        offset_from: Default::default(),
        gap: plan.gap.clone(),
        place: None,
        aim: plan.aim.clone(),
    };
    if let Some(o) = state.assembly.occurrence_mut(occurrence) {
        o.transform = plan.placement;
    }
    Ok(state
        .add_feature_in(&FeatureDef::Joint(def), None, host)?
        .uid)
}

/// Why a foot does not fit its cells on a grid (mitcad#3997; the checks of
/// mitcad#525, mitcad#2912, mitcad#3005 in their order): another pitch,
/// another system, a footprint larger than the grid, a part taller than the
/// grid's free height, cells taken; None when it fits.
fn foot_problem(aim: &Aim<'_>, own: &SourceMount, found: &FootCells) -> Option<String> {
    let foot = &own.spec;
    let (pitch, cells, footprint) = (found.pitch, found.cells, found.footprint);
    if let Some(mine) = foot.pitch_mm() {
        let mine = if found.turns % 2 == 1 {
            [mine[1], mine[0]]
        } else {
            mine
        };
        if (mine[0] - pitch[0]).abs() > 1e-6 || (mine[1] - pitch[1]).abs() > 1e-6 {
            return Some(format!(
                "{} stands on a grid of {} × {} mm; {}'s grid is {} × {} mm",
                aim.label,
                number(mine[0]),
                number(mine[1]),
                aim.target_name,
                number(pitch[0]),
                number(pitch[1])
            ));
        }
    }
    // The systems (mitcad#3997): refused only when both name theirs and the
    // foot's do not include the grid's.
    if !foot.fits_system_of(&found.grid.frame.spec) {
        return Some(
            "This component is made for another grid system than the grid it is placed on."
                .to_owned(),
        );
    }
    if footprint[0] > cells[0] || footprint[1] > cells[1] {
        return Some(format!(
            "{} takes {} × {} cells, more than {}'s grid of {} × {} cells",
            aim.label, footprint[0], footprint[1], aim.target_name, cells[0], cells[1]
        ));
    }
    // The grid's ceiling (mitcad#2912): the part with its gap.
    if let (Some(room), Some(tall)) = (found.room, found.tall)
        && tall + aim.offset > room + 1e-6
    {
        return Some(if aim.offset > 1e-9 {
            format!(
                "{} is {} mm tall and lifted {} mm; {}'s grid has room for {} mm",
                aim.label,
                number(tall),
                number(aim.offset),
                aim.target_name,
                number(room)
            )
        } else {
            format!(
                "{} is {} mm tall; {}'s grid has room for {} mm",
                aim.label,
                number(tall),
                aim.target_name,
                number(room)
            )
        });
    }
    let wanted = block(found.cell, footprint);
    let mut taken: Vec<[u32; 2]> = Vec::new();
    let mut by: Vec<String> = Vec::new();
    for (c, occupant) in &found.taken {
        if wanted.contains(c) {
            if !taken.contains(c) {
                taken.push(*c);
            }
            if !by.contains(occupant) {
                by.push(occupant.clone());
            }
        }
    }
    if taken.is_empty() {
        return None;
    }
    taken.sort_unstable();
    by.sort();
    // One whole message for one cell and for several (mitcad#3005).
    let (cells, grid, occupants) = (cells_text(&taken), &aim.target_name, and_list(&by));
    Some(if taken.len() == 1 {
        format!("the cell {cells} of {grid}'s grid is taken by {occupants}")
    } else {
        format!("the cells {cells} of {grid}'s grid are taken by {occupants}")
    })
}

/// The cells of a block from `cell`, `size` cells each way.
fn block(cell: [u32; 2], size: [u32; 2]) -> Vec<[u32; 2]> {
    (cell[0]..cell[0] + size[0])
        .flat_map(|i| (cell[1]..cell[1] + size[1]).map(move |j| [i, j]))
        .collect()
}

/// The first cell of a block of `size` cells centred at `along` (mm from
/// the grid's origin), within `cells`.
fn first_cell(along: f64, pitch: f64, size: u32, cells: u32) -> u32 {
    let first = (along / pitch - f64::from(size) / 2.0).round();
    first.clamp(0.0, f64::from(cells.saturating_sub(size))) as u32
}

/// Quarter turns of an angle (radians), when it is a whole number of them.
fn quarter_turns(angle: f64) -> Option<u32> {
    let quarters = angle / FRAC_PI_2;
    let whole = quarters.round();
    ((quarters - whole).abs() < 1e-6).then(|| (whole as i64).rem_euclid(4) as u32)
}

/// "(1, 0)", "(1, 0) and (2, 0)", "(0, 0), (1, 0) and (2, 0)".
/// The cells as a person reads them: counted from 1, as Place
/// Component's card says them (the `cell` fields count from 0).
fn cells_text(cells: &[[u32; 2]]) -> String {
    let parts: Vec<String> = cells
        .iter()
        .map(|c| format!("({}, {})", c[0] + 1, c[1] + 1))
        .collect();
    and_list(&parts)
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == rounded.trunc() {
        format!("{rounded:.0}")
    } else {
        format!("{rounded}")
    }
}

/// What a target gives a frame: a plane, an axis (a cylinder's when it is
/// a cylindrical face; with its diameter, a cylinder's or a circular
/// edge's) or nothing a part mounts on.
pub(super) enum TargetClass {
    Plane,
    Axis(Option<Cylinder>, Option<f64>),
    Other(String),
}

/// Where a hole or shaft frame goes (mitcad#6398): side b, the frame there
/// in the picked component's coordinates, the mount frame it is (its name)
/// when it is one, and the hole's or shaft's diameter when known.
struct AxisPlace {
    b: JointOrigin,
    at: Transform,
    frame: Option<String>,
    diameter: Option<f64>,
}

/// What a placement on an axis picked ([`Document::hole_picked`]), in the
/// design's coordinates: where the component goes in with the way out of
/// the hole, the occurrences from the root to it, the body picked (none for
/// a mount frame), the mount frame it goes on, the diameter of that frame or
/// of the wall or the rim picked, and the frame's thread.
pub(super) struct HolePicked {
    pub axis: thread_bore::Line,
    pub path: Vec<OccurrenceUid>,
    pub body: Option<crate::ids::BodyUid>,
    pub frame: Option<String>,
    pub diameter: Option<f64>,
    pub thread: Option<MountThread>,
}

/// What a pick for a pipe end is (mitcad#7161, [`Document::pipe_pick`]):
/// the occurrences from the active component to the one picked in, that
/// component, the geometry, where it was clicked in the component's
/// coordinates, whether it is flat, and a round one's diameter when known.
pub(super) struct PipePick {
    pub path: Vec<OccurrenceUid>,
    pub component: ComponentUid,
    pub geometry: GeomRef,
    pub point: Option<Vec3>,
    pub flat: bool,
    pub diameter: Option<f64>,
}

/// A hole's mount frame (mitcad#6398): its component, its joint origin,
/// where it is in that component (its z out of the hole's face) and its
/// diameter when it gives one.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleFrame {
    pub component: ComponentUid,
    pub feature: FeatureUid,
    pub at: Transform,
    pub diameter: Option<f64>,
}

/// Whether a frame is at `origin` with its z along `out` (mitcad#6398):
/// the hole's end a pick gives is that frame's.
fn frame_there(frame: &Transform, origin: Vec3, out: Vec3) -> bool {
    let [at, _, _, z] = frame_parts(frame);
    distance(at, origin) <= super::mount_setup::MOUNT_TOLERANCE && dot(z, out) >= 1.0 - 1e-9
}

impl DocState {
    /// The threaded ends (mitcad#6756) that read their size from a feature
    /// of `going` have it as their own from now on.
    #[doc(hidden)]
    pub fn keep_thread_sizes(&mut self, going: &BTreeSet<FeatureUid>) {
        for position in 0..self.features.len() {
            let FeatureDef::JointOrigin(def) = &self.features[position].def else {
                continue;
            };
            let reads = def
                .mount
                .as_ref()
                .and_then(|mount| mount.thread.as_ref())
                .is_some_and(|thread| thread.features.iter().any(|f| going.contains(f)));
            if !reads {
                continue;
            }
            let mut entry = (*self.features[position]).clone();
            if let FeatureDef::JointOrigin(def) = &mut entry.def
                && let Some(thread) = def.mount.as_mut().and_then(|m| m.thread.as_mut())
            {
                thread.keep_size(&self.features, &self.parameters);
            }
            self.features[position] = Arc::new(entry);
        }
    }
}

/// Whether a hole's frame is at `origin` ([`frame_there`]), or its thread's
/// rim is (mitcad#6756: a socket whose frame lies at its thread's end).
fn rim_there(found: &FrameAt, origin: Vec3, out: Vec3) -> bool {
    let rim = ThreadedEnd::of(&found.frame.spec, found.at).map_or(0.0, |end| end.rim());
    let at = found.at.after(&Transform::translation([0.0, 0.0, rim]));
    frame_there(&found.at, origin, out) || frame_there(&at, origin, out)
}

/// A placement's context: the part, what was picked (its geometry, a named
/// frame's joint origin), the inputs' values.
pub(super) struct Aim<'a> {
    label: &'a str,
    host: ComponentUid,
    pub path: Vec<OccurrenceUid>,
    pub target: ComponentUid,
    target_name: String,
    pub geometry: GeomRef,
    /// The click and the way towards the viewer, in the target
    /// component's coordinates.
    pub point: Option<Vec3>,
    pub toward: Option<Vec3>,
    /// Where the target component is shown in the active one's coordinates,
    /// which the click was given in: the target's placement there, but for
    /// an active component inside a flexible occurrence that holds the
    /// target elsewhere (mitcad#7891).
    pub seen: Transform,
    pub rotate: f64,
    offset: f64,
    flip: bool,
}

/// What a placed body shows of what its design gives it (mitcad#6717): the
/// appearance the body takes, its painted faces' by appearance and its grain
/// direction.
fn placed_look(look: SourceLook) -> PlacedLook {
    let mut faces: Vec<(Appearance, Vec<u32>)> = Vec::new();
    for (face, appearance) in look.face_looks {
        match faces.iter_mut().find(|(a, _)| *a == appearance) {
            Some((_, painted)) => painted.push(face),
            None => faces.push((appearance, vec![face])),
        }
    }
    PlacedLook {
        appearance: look.appearance,
        faces,
        grain: look.grain.map(|grain| grain.0),
    }
}

impl<K: Kernel> Document<K> {
    /// The mount frames of the design `source` (read from `file`),
    /// evaluated.
    pub(super) fn design_mounts(
        &self,
        source: &DocState,
        file: &str,
    ) -> Result<Vec<SourceMount>, ModelError> {
        let result = self.recompute_linked(source, file)?;
        let mut mounts = evaluated_mounts(source, &result);
        measure_feet(&self.kernel, source, &result, &mut mounts);
        Ok(mounts)
    }

    /// [`measure_feet`] for a component of this design placed again
    /// (another occurrence of a component with options, mitcad#2912,
    /// mitcad#2949): the feet of `mounts` (its frames, by name) measured in
    /// `source`, its design in the values it has, as the first insert
    /// measured them, so that a second insert onto a grid with a height is
    /// checked as the first. The height is the part's above the frame, so
    /// the frames' coordinates do not matter. `file` names the design's file.
    pub(super) fn measure_source_feet(
        &self,
        source: &DocState,
        file: &str,
        mounts: &mut [SourceMount],
    ) -> Result<(), ModelError> {
        if !mounts.iter().any(wants_height) {
            return Ok(());
        }
        let measured = self.design_mounts(source, file)?;
        for mount in mounts.iter_mut().filter(|m| wants_height(m)) {
            mount.part_height = measured
                .iter()
                .find(|m| m.spec.name == mount.spec.name)
                .and_then(|m| m.part_height);
        }
        Ok(())
    }

    /// The mount frames at the marker in `component` and the components
    /// placed in it, with their frames there, as the component's own design
    /// has them; for one of its occurrences [`Document::frames_in`].
    pub fn frames_under(&self, component: ComponentUid) -> Vec<FrameAt> {
        self.frames_in(&[], component)
    }

    /// [`Document::frames_under`] for the occurrence of `component` that
    /// the path `above` ends in: what a flexible occurrence on it moves is
    /// where its joints have it there (mitcad#7891).
    pub fn frames_in(&self, above: &[OccurrenceUid], component: ComponentUid) -> Vec<FrameAt> {
        let a = &self.state.assembly;
        let end = self.state.marker.min(self.state.features.len());
        let mut out = Vec::new();
        for entry in &self.state.features[..end] {
            if entry.suppressed {
                continue;
            }
            let FeatureDef::JointOrigin(def) = &entry.def else {
                continue;
            };
            // Its values as the parameters give them now (mitcad#2691).
            let Some(Ok(spec)) = evaluated_mount_of(
                &entry.name,
                def,
                &self.state.parameters,
                &self.state.features,
            ) else {
                continue;
            };
            let Some(path) = path_down(a, component, entry.component) else {
                continue;
            };
            let Some(Datum::Plane(plane)) = self.datum(entry.uid) else {
                continue;
            };
            let local = frame(plane.origin, plane.x_axis, plane.normal());
            out.push(FrameAt {
                at: self.path_transform_in(above, &path).after(&local),
                local,
                frame: MountFrame {
                    spec,
                    path,
                    feature: entry.uid,
                },
            });
        }
        out
    }

    /// The mount frames a link to the design of `component` gives the
    /// linked component (mitcad#7193): those in it and in the components
    /// placed in it, each name once (the first), where they are in its
    /// coordinates now.
    pub(super) fn mounts_for_link(&self, component: ComponentUid) -> Vec<SourceMount> {
        let mut seen = BTreeSet::new();
        self.frames_under(component)
            .into_iter()
            .filter(|f| seen.insert(f.frame.spec.name.clone()))
            .map(|f| SourceMount {
                spec: f.frame.spec,
                feature: f.frame.feature,
                frame: f.at,
                part_height: None,
                inside: None,
            })
            .collect()
    }

    /// What a pick is for a mount: a plane, an axis or neither.
    pub(super) fn target_class(&self, geometry: &GeomRef) -> TargetClass {
        let of_datum = |datum: Datum| match datum {
            Datum::Plane(_) => TargetClass::Plane,
            Datum::Axis(_) => TargetClass::Axis(None, None),
            Datum::Point(_) => TargetClass::Other("a point".to_owned()),
        };
        match geometry {
            GeomRef::Origin(origin) => of_datum(origin.datum()),
            GeomRef::Datum(uid) => match self.datum(*uid) {
                Some(datum) => of_datum(datum),
                None => TargetClass::Other(format!("{uid}, which has no result at the marker")),
            },
            GeomRef::FixedPlane { .. } | GeomRef::Mount { .. } => TargetClass::Plane,
            GeomRef::FixedAxis { .. } => TargetClass::Axis(None, None),
            GeomRef::Face { body, face } => {
                let mut r = self.resolver();
                let shape = match r.shape(*body) {
                    Ok(shape) => shape,
                    Err(e) => return TargetClass::Other(e),
                };
                let face = match crate::features::renamed::face_for(&mut r, (*body, &shape), face) {
                    Ok(face) => face,
                    Err(e) => return TargetClass::Other(e),
                };
                match self.kernel().face_geometry(&shape, &face) {
                    Ok(SurfaceGeometry::Plane { .. }) => TargetClass::Plane,
                    Ok(SurfaceGeometry::Cylinder { .. } | SurfaceGeometry::Cone { .. }) => {
                        let cylinder = self.kernel().face_cylinder(&shape, &face).ok();
                        let diameter = cylinder.as_ref().map(|c| 2.0 * c.radius);
                        TargetClass::Axis(cylinder, diameter)
                    }
                    Ok(other) => TargetClass::Other(format!("a {} face", other.kind())),
                    Err(e) => TargetClass::Other(crate::notice::about_place(
                        crate::notice::NoticePlace::face(face.to_string()),
                        &e.to_string(),
                    )),
                }
            }
            GeomRef::Edge { body, edge } => {
                let mut r = self.resolver();
                let shape = match r.shape(*body) {
                    Ok(shape) => shape,
                    Err(e) => return TargetClass::Other(e),
                };
                let edge = match crate::features::renamed::edge_for(&mut r, (*body, &shape), edge) {
                    Ok(edge) => edge,
                    Err(e) => return TargetClass::Other(e),
                };
                match self.kernel().edge_geometry(&shape, &edge) {
                    Ok(crate::datum::CurveGeometry::Circle { radius, .. }) => {
                        TargetClass::Axis(None, Some(2.0 * radius))
                    }
                    Ok(other) => TargetClass::Other(format!("a {} edge", other.kind())),
                    Err(e) => TargetClass::Other(crate::notice::about_place(
                        crate::notice::NoticePlace::edge(edge.to_string()),
                        &e.to_string(),
                    )),
                }
            }
            other => TargetClass::Other(format!("{other}")),
        }
    }

    /// The component a geometry reference belongs to, when it names one.
    fn owner_of(&self, geometry: &GeomRef) -> Option<ComponentUid> {
        match geometry {
            GeomRef::Face { body, .. }
            | GeomRef::Edge { body, .. }
            | GeomRef::Vertex { body, .. }
            | GeomRef::Body(body) => self.body_component(*body),
            GeomRef::Datum(uid)
            | GeomRef::SketchCurves { sketch: uid, .. }
            | GeomRef::SketchPoint { sketch: uid, .. }
            | GeomRef::Mount { feature: uid, .. } => self.feature(*uid).map(|f| f.component),
            _ => None,
        }
    }

    /// Plans a placement of a part with mount frames `mounts` (its
    /// design's, in its coordinates) by `input`; refused with the reason
    /// when the pick does not take the frame, a grid's cells are taken or
    /// the values cannot be.
    pub(crate) fn plan_mount(
        &self,
        mounts: &[SourceMount],
        input: &MountInput,
        label: &str,
    ) -> Result<MountPlan, ModelError> {
        let names = || {
            let names: Vec<String> = mounts.iter().map(|m| m.spec.name.clone()).collect();
            and_list(&names)
        };
        let own = match &input.frame {
            Some(name) => mounts
                .iter()
                .find(|m| m.spec.name == *name)
                .ok_or_else(|| {
                    invalid(if mounts.is_empty() {
                        format!("{label} has no mount frames")
                    } else {
                        format!(
                            "{label} has no mount frame {name} (its frames: {})",
                            names()
                        )
                    })
                })?,
            None => mounts
                .first()
                .ok_or_else(|| invalid(format!("{label} has no mount frames to place it by")))?,
        };
        let (aim, placement) = self.mount_aim(input, label)?;
        let (rotate, offset) = (aim.rotate, aim.offset);
        // Beside a part with a grid of the same pitch (mitcad#3997): a click
        // on its edge's side face takes the part's facing edge frame, unless
        // a frame, a turn or a flip was chosen by hand.
        if input.frame.is_none()
            && !input.flip
            && rotate.abs() < 1e-12
            && let Some(edge) = self.edge_target(mounts, &aim, &aim.geometry)
        {
            let at = placement.after(&edge.at);
            let placed = at
                .after(&alignment(edge.angle, offset, true))
                .after(&inverse(&edge.own.frame));
            let angle = (edge.angle.abs() > 1e-12).then_some(ValueInput::Number(edge.angle));
            // The zones in the active component's coordinates.
            let mut place = edge.place;
            place.start = placement.apply_point(place.start);
            place.along = placement.apply_vector(place.along);
            place.across = placement.apply_vector(place.across);
            return Ok(MountPlan {
                frame: edge.own.spec.name.clone(),
                kind: edge.own.spec.kind,
                joint: JointKind::Rigid,
                target: edge.b,
                target_name: aim.target_name,
                at,
                placement: placed,
                rotate: angle,
                offset: input.offset.clone(),
                gap: None,
                grid: None,
                edge: Some(place),
                target_frame: None,
                target_diameter: None,
                size: None,
                size_problem: None,
                chosen: None,
                seat: None,
                groove: None,
                aim: None,
            });
        }
        // A ring's or a key's frame on a shaft groove (mitcad#6397).
        if let Some((feature, standard)) = self.standard_groove(&aim.geometry) {
            let own = match &input.frame {
                Some(_) => own,
                None => groove_frame(mounts, |m| &m.spec, standard).unwrap_or(own),
            };
            if let Some(made_for) = &own.spec.groove {
                if made_for.standard != standard {
                    return Err(invalid(format!(
                        "{label} is made for a groove of {}, and this groove is of {}: select a groove of its standard",
                        made_for.standard.name(),
                        standard.name()
                    )));
                }
                let (b, at_local) = self.groove_target(&aim, feature)?;
                let at = placement.after(&at_local);
                let placed = at
                    .after(&alignment(rotate, offset, true))
                    .after(&inverse(&own.frame));
                return Ok(MountPlan {
                    frame: own.spec.name.clone(),
                    kind: own.spec.kind,
                    joint: own.spec.joint,
                    target: b,
                    target_name: aim.target_name,
                    at,
                    placement: placed,
                    rotate: input.rotate.clone(),
                    offset: input.offset.clone(),
                    gap: None,
                    grid: None,
                    edge: None,
                    target_frame: None,
                    target_diameter: None,
                    size: None,
                    size_problem: None,
                    chosen: None,
                    seat: None,
                    groove: self.groove_place(feature, standard, made_for),
                    aim: None,
                });
            }
        }
        // A foot away from a baseplate grid stands by the part's face frame
        // when it has one (a bin's base: its foot frame is at the height it
        // seats in a socket, so on a flat face the bin would sink by that).
        let own = if own.spec.kind == MountKind::Foot && !self.foot_on_grid(&aim, &aim.geometry) {
            mounts
                .iter()
                .find(|m| m.spec.kind == MountKind::Face)
                .unwrap_or(own)
        } else {
            own
        };
        let (mut target_frame, mut target_diameter) = (None, None);
        // A pipe end (mitcad#7161) goes on any other one, whatever the kinds
        // of the two frames, and stands on a flat face.
        let pipe = self.pipe_target(&aim, own)?;
        let (mut b, at_local, grid) = match (own.spec.kind, pipe) {
            (_, Some(place)) => {
                target_frame = place.frame;
                target_diameter = place.diameter;
                (place.b, place.at, None)
            }
            (MountKind::Face | MountKind::Grid, None) => {
                let (b, at) = self.face_target(&aim, &aim.geometry)?;
                (b, at, None)
            }
            (MountKind::Hole | MountKind::Shaft, None) => {
                let place = self.axis_target(&aim, &aim.geometry, own.spec.kind)?;
                target_frame = place.frame;
                target_diameter = place.diameter;
                (place.b, place.at, None)
            }
            // On the ground (a fixed plane, mitcad#2868: Place Component's
            // click on no geometry) or on a flat face with no baseplate grid
            // under the click, a foot stands as a face frame does, at the
            // click, turned by any angle: there are no cells.
            (MountKind::Foot, None) if !self.foot_on_grid(&aim, &aim.geometry) => {
                let (b, at) = self.face_target(&aim, &aim.geometry)?;
                (b, at, None)
            }
            (MountKind::Foot, None) => {
                let (b, at, grid) = self.grid_target(&aim, &aim.geometry, own)?;
                (b, at, Some(grid))
            }
        };
        let at = placement.after(&at_local);
        // Threaded ends (mitcad#6756): as deep as the joint puts them, at
        // the ends' default gap.
        let gap = match &input.gap {
            Some(value) => Some(value_in(self, value, Unit::MM)?),
            None => None,
        };
        crate::features::joint::check_gap(gap).map_err(invalid)?;
        let seat = self.mount_seat(own, &mut b, gap, offset);
        let depth = offset + seat.as_ref().map_or(0.0, |s| s.shift);
        let far = match &input.aim {
            Some(aim) => Some(self.joint_aim(aim)?),
            None => None,
        };
        let turned = match &far {
            Some(aim) => self.aimed_at(&at, aim)?,
            None => at,
        };
        let placed = turned
            .after(&alignment(rotate, depth, true))
            .after(&inverse(&own.frame));
        Ok(MountPlan {
            frame: own.spec.name.clone(),
            kind: own.spec.kind,
            joint: own.spec.joint,
            target: b,
            target_name: aim.target_name,
            at,
            placement: placed,
            rotate: input.rotate.clone(),
            offset: input.offset.clone(),
            gap: input.gap.clone().filter(|_| seat.is_some()),
            grid,
            edge: None,
            target_frame,
            target_diameter,
            size: None,
            size_problem: None,
            chosen: None,
            seat,
            groove: None,
            aim: far,
        })
    }

    /// A placement's aim as its joint keeps it.
    fn joint_aim(&self, aim: &MountAim) -> Result<JointAim, ModelError> {
        let a = &self.state.assembly;
        let path = find_path_from(a, a.active, &aim.occurrence)
            .ok_or_else(|| invalid("aim: its component is not in this design"))?;
        Ok(JointAim {
            to: JointOrigin {
                occurrence: OccurrencePath(path),
                geometry: aim.geometry.clone(),
                direction: None,
                frame_override: None,
            },
            limit: aim.limit,
        })
    }

    /// The frame `at` of the active component turned towards what `aim`
    /// points at.
    fn aimed_at(&self, at: &Transform, aim: &JointAim) -> Result<Transform, ModelError> {
        let local = joint_origin_frame(&mut self.resolver(), &aim.to).map_err(invalid)?;
        let far = self.path_transform(&aim.to.occurrence.0).after(&local);
        Ok(match straight_way(at, &far) {
            Some((_, along, _)) => turned_along(at, along),
            None => *at,
        })
    }

    /// Where the pipe end `own` goes (mitcad#7161) when the pick is another
    /// pipe end, whose frame it then takes, or a flat face; None for any
    /// other pick, and for a frame that is no pipe end, which go by the
    /// frame's kind.
    fn pipe_target(
        &self,
        aim: &Aim<'_>,
        own: &SourceMount,
    ) -> Result<Option<AxisPlace>, ModelError> {
        if own.spec.port.is_none() {
            return Ok(None);
        }
        let frames = self.frames_in(&aim.path, aim.target);
        if let Some(found) = self.frame_picked(&frames, &aim.geometry)
            && PipeEnd::of(&found.frame.spec).is_some()
        {
            return self.on_axis_frame(aim, found, aim.flip).map(Some);
        }
        Ok(match self.target_class(&aim.geometry) {
            TargetClass::Plane => {
                let (b, at) = self.face_target(aim, &aim.geometry)?;
                Some(AxisPlace {
                    b,
                    at,
                    frame: None,
                    diameter: None,
                })
            }
            // A weld's end and a flange, whose frames lie on a face, stand
            // at a round end's rim or a hole's.
            TargetClass::Axis(..) if own.spec.kind == MountKind::Face => {
                Some(self.axis_target(aim, &aim.geometry, MountKind::Hole)?)
            }
            _ => None,
        })
    }

    /// Where a part placed by its frame `own` on the target `b` stands when
    /// both are threaded ends (mitcad#6756), at `gap` or their default. A
    /// threaded end on an ordinary body goes in or on by the body's hole or
    /// round end, when that has a thread or fits its own (mitcad#6920):
    /// `b` then says so, for the joint.
    fn mount_seat(
        &self,
        own: &SourceMount,
        b: &mut JointOrigin,
        gap: Option<f64>,
        offset: f64,
    ) -> Option<ThreadSeat> {
        let a = ThreadedEnd::of(&own.spec, own.frame)?;
        let (b, local_b) = match self.threaded_end(b) {
            Some(end) => end,
            None => {
                let (found, local) = self
                    .body_end(b, &a.thread)
                    .filter(|(found, _)| found.takes)?;
                b.frame_override
                    .get_or_insert_with(FrameOverride::default)
                    .thread_end = true;
                (found.end, local)
            }
        };
        thread_seat::seat((&a, &own.frame), (&b, &local_b), true, gap, offset)
    }

    /// The threaded end a joint's origin is on (mitcad#6756) and the
    /// origin's frame, both in the component its path ends in.
    pub(super) fn threaded_end(&self, origin: &JointOrigin) -> Option<(ThreadedEnd, Transform)> {
        let end = self.marker_features();
        let point = thread_seat::threaded_point(end, &self.state.parameters, &origin.geometry)?;
        let at = origin_frame(&mut self.resolver(), &origin.geometry).ok()?;
        let local = joint_origin_frame(&mut self.resolver(), origin).ok()?;
        Some((ThreadedEnd::of(&point, at)?, local))
    }

    /// What the ordinary body at a joint's origin `origin` offers the
    /// threaded end `other` (mitcad#6920) and the origin's frame, both in the
    /// component its path ends in, and whether the end goes there: it has a
    /// thread, or a diameter that thread is for.
    fn body_end(
        &self,
        origin: &JointOrigin,
        other: &MountThread,
    ) -> Option<(thread_bore::BodyEnd, Transform)> {
        let local = joint_origin_frame(&mut self.resolver(), origin).ok()?;
        let steps = self.body_steps();
        let design = thread_bore::Design {
            features: self.marker_features(),
            params: &self.state.parameters,
            sources: &self.state.library_sources,
            history: Some(self.body_history(&steps)),
        };
        let found = thread_bore::body_end(&mut self.resolver(), &design, origin, &local, other)?;
        Some((found, local))
    }

    /// [`Document::body_end`] of an origin that says a threaded end stands
    /// there, as the recompute takes it; None for any other origin.
    pub(super) fn body_end_kept(
        &self,
        origin: &JointOrigin,
        other: &MountThread,
    ) -> Option<(ThreadedEnd, Transform)> {
        if !origin.frame_override.is_some_and(|o| o.thread_end) {
            return None;
        }
        if let Some((found, local)) = self.body_end(origin, other) {
            return Some((found.end, local));
        }
        let local = joint_origin_frame(&mut self.resolver(), origin).ok()?;
        Some((thread_bore::unknown_end(&local, other), local))
    }

    /// The features before the timeline marker.
    pub(super) fn marker_features(&self) -> &[Arc<crate::features::FeatureEntry>] {
        &self.state.features[..self.state.marker.min(self.state.features.len())]
    }

    /// What a placement picked for a pipe end (mitcad#7161); refused in
    /// words where a component cannot stand on it.
    pub(super) fn pipe_pick(&self, input: &MountInput) -> Result<PipePick, ModelError> {
        let (aim, _) = self.mount_aim(input, "")?;
        let (flat, diameter) = match self.target_class(&aim.geometry) {
            TargetClass::Plane => (true, None),
            TargetClass::Axis(_, diameter) => (false, diameter),
            TargetClass::Other(_) => {
                return Err(invalid(
                    "Select the end of a piping component, a round end, a hole, a flat face or a \
                     plane.",
                ));
            }
        };
        Ok(PipePick {
            path: aim.path,
            component: aim.target,
            geometry: aim.geometry,
            point: aim.point,
            flat,
            diameter,
        })
    }

    /// The hole a placement picked for a frame of the kind `own`
    /// (mitcad#6398, mitcad#6920), or for a `hole` frame the round end it
    /// goes onto. Refused as [`Document::plan_mount`] refuses it.
    pub(super) fn hole_picked(
        &self,
        input: &MountInput,
        label: &str,
        own: MountKind,
    ) -> Result<HolePicked, ModelError> {
        let (aim, placement) = self.mount_aim(input, label)?;
        let place = self.axis_target(&aim, &aim.geometry, own)?;
        let mut path = self.host_path();
        path.extend(place.b.occurrence.0.iter().copied());
        let at = self
            .host_world_on(&place.b.occurrence.0)
            .after(&placement)
            .after(&place.at);
        let axis = thread_bore::Line::new(at.translation, at.apply_vector([0.0, 0.0, 1.0]))
            .ok_or_else(|| invalid("the hole picked has no axis".to_owned()))?;
        let body = match &aim.geometry {
            GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } => Some(*body),
            _ => None,
        };
        let thread = place.frame.as_ref().and_then(|_| {
            let point = thread_seat::threaded_point(
                self.marker_features(),
                &self.state.parameters,
                &place.b.geometry,
            )?;
            point.thread
        });
        Ok(HolePicked {
            axis,
            path,
            body,
            frame: place.frame,
            diameter: place.diameter,
            thread,
        })
    }

    /// The hole mount frame a reference names (mitcad#6398): its joint
    /// origin, or the frame of a derived part one of its component's joint
    /// origins is on; None for anything else.
    pub fn hole_frame(&self, geometry: &GeomRef) -> Option<HoleFrame> {
        let component = self.owner_of(geometry)?;
        let frames = self.frames_under(component);
        let found = self.frame_picked(&frames, geometry)?;
        (found.frame.spec.kind == MountKind::Hole).then(|| HoleFrame {
            component,
            feature: found.frame.feature,
            at: found.local,
            diameter: found.frame.spec.diameter_mm(),
        })
    }

    /// The hole mount frame of `component` itself where a hole opens
    /// (mitcad#6398): at `mouth` within the mount tolerance, its z along
    /// `out`, both in the component's coordinates.
    pub fn hole_frame_at(
        &self,
        component: ComponentUid,
        mouth: Vec3,
        out: Vec3,
    ) -> Option<HoleFrame> {
        let found = self.frames_under(component).into_iter().find(|f| {
            f.frame.spec.kind == MountKind::Hole
                && f.frame.path.is_empty()
                && frame_there(&f.local, mouth, out)
        })?;
        Some(HoleFrame {
            component,
            feature: found.frame.feature,
            at: found.local,
            diameter: found.frame.spec.diameter_mm(),
        })
    }

    /// The mount frame of `frames` a pick names: its joint origin, or the
    /// frame of a derived part its joint origin is on (`F7:mount(hole)`).
    pub(super) fn frame_picked<'f>(
        &self,
        frames: &'f [FrameAt],
        geometry: &GeomRef,
    ) -> Option<&'f FrameAt> {
        let own = |f: &&FrameAt| f.frame.path.is_empty();
        match geometry {
            GeomRef::Datum(uid) => frames.iter().filter(own).find(|f| f.frame.feature == *uid),
            GeomRef::Mount { .. } => frames.iter().filter(own).find(|f| {
                self.feature(f.frame.feature).is_some_and(|entry| {
                    matches!(&entry.def, FeatureDef::JointOrigin(def) if def.geometry == *geometry)
                })
            }),
            _ => None,
        }
    }

    /// A hole or shaft frame's target that is a mount frame (mitcad#6398):
    /// the frame's joint origin, turned over with `flip`.
    fn on_axis_frame(
        &self,
        aim: &Aim<'_>,
        found: &FrameAt,
        flip: bool,
    ) -> Result<AxisPlace, ModelError> {
        let mut over = FrameOverride::default();
        if flip {
            over.z_axis = Some(scale(frame_parts(&found.local)[3], -1.0));
        }
        let at = found
            .at
            .after(&inverse(&found.local))
            .after(&apply_override(&found.local, &over).map_err(invalid)?);
        let mut path = aim.path.clone();
        path.extend(found.frame.path.iter().copied());
        Ok(AxisPlace {
            b: JointOrigin {
                occurrence: OccurrencePath(path),
                geometry: GeomRef::Datum(found.frame.feature),
                direction: None,
                frame_override: (over != FrameOverride::default()).then_some(over),
            },
            at,
            frame: Some(found.frame.spec.name.clone()),
            diameter: found.frame.spec.diameter_mm(),
        })
    }

    /// A placement's context (mitcad#525): the target the pick is in, the
    /// click and the way towards the viewer in its coordinates, the inputs'
    /// values; and where the target is in the active component.
    pub(super) fn mount_aim<'a>(
        &self,
        input: &MountInput,
        label: &'a str,
    ) -> Result<(Aim<'a>, Transform), ModelError> {
        let a = &self.state.assembly;
        let host = a.active;
        let mut path = find_path_from(a, host, &input.at.occurrence).ok_or_else(|| {
            invalid(format!(
                "no occurrence {} in {}",
                input.at.occurrence,
                a.name(host)
            ))
        })?;
        let mut target = path_component(a, host, &path).map_err(invalid)?;
        let geometry = match (&input.at.geometry, &input.at.frame) {
            (Some(geometry), None) => geometry.clone(),
            // A mount frame by its name (mitcad#6398), also one of a
            // component placed in the occurrence's.
            (None, Some(name)) => {
                let frames = self.frames_under(target);
                let Some(found) = frames.iter().find(|f| f.frame.spec.name == *name) else {
                    let of = a.name(target);
                    if frames.is_empty() {
                        return Err(invalid(format!("{of} has no mount frames")));
                    }
                    let names: Vec<String> =
                        frames.iter().map(|f| f.frame.spec.name.clone()).collect();
                    return Err(invalid(format!(
                        "{of} has no mount frame {name} (its frames: {})",
                        and_list(&names)
                    )));
                };
                path.extend(found.frame.path.iter().copied());
                target = path_component(a, host, &path).map_err(invalid)?;
                GeomRef::Datum(found.frame.feature)
            }
            _ => {
                return Err(invalid(
                    "a placement goes on picked geometry or on a mount frame named by `frame`: \
                     give one of them",
                ));
            }
        };
        if let Some(owner) = self.owner_of(&geometry)
            && owner != target
        {
            return Err(invalid(format!(
                "{} is in {}, not in {}",
                geometry,
                a.name(owner),
                a.name(target)
            )));
        }
        let placement = self.path_transform(&path);
        // The click is where the target is shown (mitcad#7891).
        let seen = self.path_transform_in(&self.host_path(), &path);
        let back = inverse(&seen);
        let rotate = match &input.rotate {
            Some(value) => value_in(self, value, Unit::DEG)?,
            None => 0.0,
        };
        let offset = match &input.offset {
            Some(value) => value_in(self, value, Unit::MM)?,
            None => 0.0,
        };
        let aim = Aim {
            label,
            host,
            target_name: if path.is_empty() {
                a.name(host)
            } else {
                a.path_name(&path)
            },
            point: input.at.point.map(|p| back.apply_point(p)),
            toward: input.at.toward.and_then(unit).map(|t| back.apply_vector(t)),
            seen,
            path,
            target,
            geometry,
            rotate,
            offset,
            flip: input.flip,
        };
        Ok((aim, placement))
    }

    /// An edge placement's target (mitcad#3997), when the pick is a flat
    /// face of a part with a grid and the face carries one of that part's
    /// edge frames: a face frame whose origin lies in the face's plane, its
    /// z the face's outward normal, across the grid of the frame's own
    /// occurrence. The new part keeps the target's orientation (its grid's z
    /// the target grid's, turned about it by the first quarter turn, none
    /// first, that makes its pitch the target's) and goes by its face frame
    /// whose z then meets the target frame's (the opposite edge); along the
    /// edge the click picks a cell, the offset from the target frame in
    /// whole pitches, kept on the target's cells. None: the face click works
    /// as any other.
    pub(super) fn edge_target<'m>(
        &self,
        mounts: &'m [SourceMount],
        aim: &Aim<'_>,
        geometry: &GeomRef,
    ) -> Option<EdgeAim<'m>> {
        let new_grid = mounts.iter().find(|m| m.spec.kind == MountKind::Grid)?;
        let pitch = new_grid.spec.pitch_mm()?;
        let frames = self.frames_in(&aim.path, aim.target);
        // One of the target's edge frames picked itself (its joint origin
        // lies in the side face, so a click there may take it): as the face
        // it is on, by that frame.
        let picked = match geometry {
            GeomRef::Datum(uid) => frames
                .iter()
                .find(|f| f.frame.feature == *uid && f.frame.spec.kind == MountKind::Face),
            _ => None,
        };
        let (face_origin, normal) = match picked {
            Some(frame) => {
                let [origin, _, _, z] = frame_parts(&frame.at);
                (origin, z)
            }
            None => {
                if !matches!(geometry, GeomRef::Face { .. })
                    || !matches!(self.target_class(geometry), TargetClass::Plane)
                {
                    return None;
                }
                let face = origin_frame(&mut self.resolver(), geometry).ok()?;
                let [origin, _, _, normal] = frame_parts(&face);
                (origin, normal)
            }
        };
        let point = aim.point.unwrap_or(face_origin);
        // The target's edge frames on the face, each with the grid of its
        // own occurrence across it; the nearest to the click.
        let mut found: Option<(f64, &FrameAt, &FrameAt)> = None;
        for edge in frames
            .iter()
            .filter(|f| f.frame.spec.kind == MountKind::Face)
        {
            if picked.is_some_and(|p| p.frame.feature != edge.frame.feature) {
                continue;
            }
            let [origin, _, _, z] = frame_parts(&edge.at);
            if dot(sub(origin, face_origin), normal).abs() > 1e-6 || dot(z, normal) < 1.0 - 1e-6 {
                continue;
            }
            let Some(grid) = frames.iter().find(|g| {
                g.frame.spec.kind == MountKind::Grid
                    && g.frame.path == edge.frame.path
                    && dot(frame_parts(&g.at)[3], z).abs() < 1e-6
            }) else {
                continue;
            };
            let far = distance(point, origin);
            if found.is_none_or(|(d, _, _)| far < d) {
                found = Some((far, edge, grid));
            }
        }
        let (_, edge, grid) = found?;
        let [edge_origin, edge_x, edge_y, edge_z] = frame_parts(&edge.at);
        let [grid_origin, grid_x, grid_y, grid_z] = frame_parts(&grid.at);
        let target_pitch = grid.frame.spec.pitch_mm()?;
        let cells = grid.frame.spec.cell_counts()?;
        // Along the edge: the grid's axis across the edge frame's z.
        let (along, step, count) = if dot(grid_x, edge_z).abs() < dot(grid_y, edge_z).abs() {
            (grid_x, target_pitch[0], cells[0])
        } else {
            (grid_y, target_pitch[1], cells[1])
        };
        // Whole cells from the target's frame to the click, kept on the
        // grid's cells.
        let mut shift = (dot(sub(point, edge_origin), along) / step).round() as i64;
        let from = (dot(sub(edge_origin, grid_origin), along) / step).floor() as i64;
        let last = i64::from(count) - 1;
        if (0..=last).contains(&from) {
            shift = shift.clamp(-from, last - from);
        }
        let cell = u32::try_from((from + shift).clamp(0, last.max(0))).unwrap_or(0);
        // The new part turned as the target: its grid's z the target's, its
        // grid's x the target's turned by the first quarter turn (none
        // first) whose pitch, so turned, is the target's and that gives it a
        // face frame meeting the target frame.
        let fits = |turns: u32| {
            let own = if turns % 2 == 1 {
                [pitch[1], pitch[0]]
            } else {
                pitch
            };
            (own[0] - target_pitch[0]).abs() < 1e-6 && (own[1] - target_pitch[1]).abs() < 1e-6
        };
        let (turn, own) = (0..4u32).filter(|t| fits(*t)).find_map(|turns| {
            let turn = turn_of(&grid.at)
                .after(&alignment(f64::from(turns) * FRAC_PI_2, 0.0, false))
                .after(&inverse(&turn_of(&new_grid.frame)));
            let own = mounts
                .iter()
                .filter(|m| m.spec.kind == MountKind::Face)
                .find(|m| {
                    let z = turn.apply_vector(frame_parts(&m.frame)[3]);
                    dot(z, edge_z) < -1.0 + 1e-6
                })?;
            Some((turn, own))
        })?;
        // The angle about the target frame's z that turns the part so: the
        // joint flips the frames face to face (half a turn about x).
        let about = inverse(&turn_of(&edge.at))
            .after(&turn)
            .after(&turn_of(&own.frame))
            .after(&alignment(0.0, 0.0, true));
        if about.linear[2][2] < 1.0 - 1e-6 {
            return None;
        }
        let angle = about.linear[1][0].atan2(about.linear[0][0]);
        let moved = scale(along, shift as f64 * step);
        let over = FrameOverride {
            shift: (shift != 0)
                .then(|| [dot(moved, edge_x), dot(moved, edge_y), dot(moved, edge_z)]),
            ..FrameOverride::default()
        };
        let at = edge
            .at
            .after(&inverse(&edge.local))
            .after(&apply_override(&edge.local, &over).ok()?);
        let path: Vec<OccurrenceUid> = aim.path.iter().chain(&edge.frame.path).copied().collect();
        let b = JointOrigin {
            occurrence: OccurrencePath(path.clone()),
            geometry: GeomRef::Datum(edge.frame.feature),
            direction: None,
            frame_override: (over != FrameOverride::default()).then_some(over),
        };
        Some(EdgeAim {
            own,
            b,
            at,
            angle,
            place: EdgePlace {
                frame: edge.frame.spec.name.clone(),
                feature: edge.frame.feature,
                path,
                cell,
                cells: count,
                shift,
                // The first cell's centre: the frame's, `from` cells back.
                start: add(edge_origin, scale(along, -(from as f64) * step)),
                along,
                across: scale(grid_z, -1.0),
                pitch: step,
            },
        })
    }

    /// A face mount's target: a plane (a flat face, a construction or
    /// origin plane, a joint origin), its frame moved in its plane to the
    /// click (`shift`), turned over with `flip`. Returns side b and the
    /// frame in the target component's coordinates.
    fn face_target(
        &self,
        aim: &Aim<'_>,
        geometry: &GeomRef,
    ) -> Result<(JointOrigin, Transform), ModelError> {
        match self.target_class(geometry) {
            TargetClass::Plane => {}
            TargetClass::Axis(..) => {
                return Err(invalid(format!(
                    "{} lies on a face: pick a flat face or a plane, not a round one",
                    aim.label
                )));
            }
            TargetClass::Other(what) => {
                return Err(invalid(format!(
                    "{} lies on a face: pick a flat face or a plane, not {what}",
                    aim.label
                )));
            }
        }
        let local = origin_frame(&mut self.resolver(), geometry)
            .map_err(|e| invalid(format!("{geometry}: {e}")))?;
        let mut over = FrameOverride::default();
        if aim.flip {
            over.z_axis = Some(scale(frame_parts(&local)[3], -1.0));
        }
        let turned = apply_override(&local, &over).map_err(invalid)?;
        if let Some(point) = aim.point {
            let s = inverse(&turned).apply_point(point);
            if s[0].abs() > 1e-9 || s[1].abs() > 1e-9 {
                over.shift = Some([s[0], s[1], 0.0]);
            }
        }
        let at = apply_override(&local, &over).map_err(invalid)?;
        Ok((self.side_b(aim, geometry, over), at))
    }

    /// A hole or shaft mount's target: an axis (a cylindrical face, a
    /// circular edge, an axis), at the end of a cylinder towards the viewer
    /// (`toward`; the other with `flip`) with z out of that end, else at
    /// the edge's centre with z towards the viewer. A shaft frame (`own`)
    /// goes on a hole's mount frame and a hole frame on a shaft's
    /// (mitcad#6398): the frame picked, turned over with `flip`; and the
    /// hole frame of the picked part at the end of the hole a shaft goes
    /// in from, so that a click on the hole's rim or wall finds it.
    fn axis_target(
        &self,
        aim: &Aim<'_>,
        geometry: &GeomRef,
        own: MountKind,
    ) -> Result<AxisPlace, ModelError> {
        let frames = self.frames_in(&aim.path, aim.target);
        if let Some(found) = self.frame_picked(&frames, geometry) {
            return match (own, found.frame.spec.kind) {
                (MountKind::Shaft, MountKind::Hole) | (MountKind::Hole, MountKind::Shaft) => {
                    self.on_axis_frame(aim, found, aim.flip)
                }
                (MountKind::Shaft, _) => Err(invalid(format!(
                    "{} goes into a hole: the mount frame picked is no hole's",
                    aim.label
                ))),
                _ => Err(invalid(format!(
                    "{} goes onto a shaft: the mount frame picked is no shaft's",
                    aim.label
                ))),
            };
        }
        let (cylinder, diameter) = match self.target_class(geometry) {
            TargetClass::Axis(cylinder, diameter) => (cylinder, diameter),
            TargetClass::Plane => {
                return Err(invalid(format!(
                    "{} goes into a hole or onto a shaft: pick its round face or its rim",
                    aim.label
                )));
            }
            TargetClass::Other(what) => {
                return Err(invalid(format!(
                    "{} goes into a hole or onto a shaft: pick its round face or its rim, not \
                     {what}",
                    aim.label
                )));
            }
        };
        let (local, rim, out) = self.axis_end(geometry, cylinder.as_ref(), aim.toward, aim.flip)?;
        let z = frame_parts(&local)[3];
        if own == MountKind::Shaft
            && matches!(geometry, GeomRef::Face { .. } | GeomRef::Edge { .. })
            && let Some(found) = frames
                .iter()
                .find(|f| f.frame.spec.kind == MountKind::Hole && rim_there(f, rim, out))
        {
            let mut place = self.on_axis_frame(aim, found, false)?;
            place.diameter = place.diameter.or(diameter);
            return Ok(place);
        }
        let mut over = FrameOverride::default();
        if dot(out, z) < 1.0 - 1e-9 {
            over.z_axis = Some(out);
        }
        let turned = apply_override(&local, &over).map_err(invalid)?;
        let s = inverse(&turned).apply_point(rim);
        if s.iter().any(|v| v.abs() > 1e-9) {
            over.shift = Some(s);
        }
        let at = apply_override(&local, &over).map_err(invalid)?;
        Ok(AxisPlace {
            b: self.side_b(aim, geometry, over),
            at,
            frame: None,
            diameter,
        })
    }

    /// The end of a round face or an axis that a pick is at: the geometry's
    /// own frame, the middle of the end (a cylinder's `toward` the viewer,
    /// the other with `flip`; else the frame's origin) and the way out of it.
    pub(super) fn axis_end(
        &self,
        geometry: &GeomRef,
        cylinder: Option<&Cylinder>,
        toward: Option<Vec3>,
        flip: bool,
    ) -> Result<(Transform, Vec3, Vec3), ModelError> {
        let local = origin_frame(&mut self.resolver(), geometry)
            .map_err(|e| invalid(format!("{geometry}: {e}")))?;
        let [origin, _, _, z] = frame_parts(&local);
        let towards = |direction: Vec3| toward.is_none_or(|t| dot(direction, t) >= 0.0);
        let (rim, out) = match cylinder {
            Some(c) => {
                let along = unit(c.axis.direction).unwrap_or(z);
                let low = c.axis.origin;
                let high = add(low, scale(along, c.length));
                if towards(along) != flip {
                    (high, along)
                } else {
                    (low, scale(along, -1.0))
                }
            }
            None => {
                if towards(z) != flip {
                    (origin, z)
                } else {
                    (origin, scale(z, -1.0))
                }
            }
        };
        Ok((local, rim, out))
    }

    /// A ring's or a key's target (mitcad#6397): the frame of the shaft
    /// groove `feature`, which follows the groove when it moves or changes
    /// its size. Returns side b and the frame in the target component's
    /// coordinates.
    fn groove_target(
        &self,
        aim: &Aim<'_>,
        feature: FeatureUid,
    ) -> Result<(JointOrigin, Transform), ModelError> {
        if aim.flip {
            return Err(invalid(format!(
                "{} sits in its groove one way: turn off Flip",
                aim.label
            )));
        }
        let geometry = GeomRef::Mount {
            feature,
            name: crate::features::shaft_groove::MOUNT.to_owned(),
        };
        let at = origin_frame(&mut self.resolver(), &geometry).map_err(invalid)?;
        Ok((self.side_b(aim, &geometry, FrameOverride::default()), at))
    }

    fn side_b(&self, aim: &Aim<'_>, geometry: &GeomRef, over: FrameOverride) -> JointOrigin {
        JointOrigin {
            occurrence: OccurrencePath(aim.path.clone()),
            geometry: geometry.clone(),
            direction: None,
            frame_override: (over != FrameOverride::default()).then_some(over),
        }
    }

    /// Whether a foot picked at `geometry` stands on a grid: the grid's
    /// joint origin itself, or a pick in a component with grids whose click
    /// is over one of them (or that has no click). The ground never is.
    pub(super) fn foot_on_grid(&self, aim: &Aim<'_>, geometry: &GeomRef) -> bool {
        if matches!(geometry, GeomRef::FixedPlane { .. }) {
            return false;
        }
        let grids: Vec<FrameAt> = self
            .frames_in(&aim.path, aim.target)
            .into_iter()
            .filter(|f| f.frame.spec.kind == MountKind::Grid)
            .collect();
        if let GeomRef::Datum(uid) = geometry
            && grids.iter().any(|g| g.frame.feature == *uid)
        {
            return true;
        }
        if grids.is_empty() {
            return false;
        }
        let Some(point) = aim.point else {
            return true;
        };
        grids
            .iter()
            .any(|g| over_grid(g, on_grid_plane(g, point, aim.toward)))
    }

    /// A foot's target: a grid of the picked part (its joint origin when
    /// that was picked, else the one the click is on), the cells under the
    /// click for the footprint as `rotate` turns it (quarter turns only),
    /// refused when one of them is taken or the part reaches above the
    /// grid's free height. Returns side b, the frame in the target
    /// component's coordinates and the grid's place.
    fn grid_target(
        &self,
        aim: &Aim<'_>,
        geometry: &GeomRef,
        own: &SourceMount,
    ) -> Result<(JointOrigin, Transform, GridPlace), ModelError> {
        let found = self.foot_cells(aim, geometry, own)?;
        if let Some(problem) = foot_problem(aim, own, &found) {
            return Err(invalid(problem));
        }
        let FootCells {
            grid,
            pitch,
            cells,
            cell,
            footprint,
            turns,
            full,
            room,
            tall,
            ..
        } = found;
        let shift = [
            (f64::from(cell[0]) + f64::from(footprint[0]) / 2.0) * pitch[0],
            (f64::from(cell[1]) + f64::from(footprint[1]) / 2.0) * pitch[1],
            0.0,
        ];
        let over = FrameOverride {
            shift: Some(shift),
            ..FrameOverride::default()
        };
        let at = grid
            .at
            .after(&inverse(&grid.local))
            .after(&apply_override(&grid.local, &over).map_err(invalid)?);
        let b = JointOrigin {
            occurrence: OccurrencePath(full.clone()),
            geometry: GeomRef::Datum(grid.frame.feature),
            direction: None,
            frame_override: Some(over),
        };
        let place = GridPlace {
            feature: grid.frame.feature,
            path: full,
            pitch,
            cells,
            cell,
            footprint,
            turns,
            height: room,
            part_height: tall,
        };
        Ok((b, at, place))
    }

    /// A foot's cells on a grid of the picked part (mitcad#3997; its joint
    /// origin when that was picked, else the one the pick looks at), the
    /// cells under the pick's way to the grid's plane for the footprint as
    /// `rotate` turns it (quarter turns only), not checked yet.
    fn foot_cells(
        &self,
        aim: &Aim<'_>,
        geometry: &GeomRef,
        own: &SourceMount,
    ) -> Result<FootCells, ModelError> {
        let foot = &own.spec;
        let grids: Vec<FrameAt> = self
            .frames_in(&aim.path, aim.target)
            .into_iter()
            .filter(|f| f.frame.spec.kind == MountKind::Grid)
            .collect();
        let picked = match geometry {
            GeomRef::Datum(uid) => grids.iter().find(|g| g.frame.feature == *uid),
            _ => None,
        };
        let score = |g: &FrameAt| -> (u8, f64) {
            let Some(point) = aim.point else {
                return (0, 0.0);
            };
            let q = inverse(&g.at).apply_point(point);
            let seen = on_grid_plane(g, point, aim.toward);
            (u8::from(!over_grid(g, seen)), q[2].abs())
        };
        let grid = picked
            .or_else(|| {
                grids
                    .iter()
                    .min_by(|a, b| score(a).partial_cmp(&score(b)).unwrap_or(Ordering::Equal))
            })
            .ok_or_else(|| {
                invalid(format!(
                    "{} has no baseplate grid for {} to stand on",
                    aim.target_name, aim.label
                ))
            })?;
        let pitch = grid.frame.spec.pitch_mm().unwrap_or([1.0, 1.0]);
        let cells = grid.frame.spec.cell_counts().unwrap_or([1, 1]);
        let turns = quarter_turns(aim.rotate).ok_or_else(|| {
            invalid(format!(
                "on a grid {} turns in quarter turns (0, 90, 180 or 270 deg)",
                aim.label
            ))
        })?;
        let odd = turns % 2 == 1;
        let swap = |v: [u32; 2]| if odd { [v[1], v[0]] } else { v };
        let footprint = swap(foot.footprint_counts().unwrap_or([1, 1]));
        // The cells under the pick's way to the grid's plane (mitcad#3997).
        let cell = match aim.point {
            Some(point) => {
                let seen = on_grid_plane(grid, point, aim.toward);
                let q = inverse(&grid.at).apply_point(seen);
                [
                    first_cell(q[0], pitch[0], footprint[0], cells[0]),
                    first_cell(q[1], pitch[1], footprint[1], cells[1]),
                ]
            }
            None => [0, 0],
        };
        let full: Vec<OccurrenceUid> = aim.path.iter().chain(&grid.frame.path).copied().collect();
        let taken = self.grid_taken(aim.host, &full, grid.frame.feature, pitch);
        Ok(FootCells {
            grid: grid.clone(),
            pitch,
            cells,
            cell,
            footprint,
            turns,
            full,
            taken,
            room: grid.frame.spec.height_mm(),
            tall: own.reach(),
        })
    }

    /// A foot aimed at a grid (mitcad#3997): the grid's cells, fitting or
    /// not, in the active component's coordinates; None when the placement
    /// is no foot's on a grid.
    pub(crate) fn foot_zones(
        &self,
        mounts: &[SourceMount],
        input: &MountInput,
        label: &str,
    ) -> Option<GridZones> {
        let own = match &input.frame {
            Some(name) => mounts.iter().find(|m| m.spec.name == *name)?,
            None => mounts.first()?,
        };
        if own.spec.kind != MountKind::Foot {
            return None;
        }
        let (aim, placement) = self.mount_aim(input, label).ok()?;
        if !self.foot_on_grid(&aim, &aim.geometry) {
            return None;
        }
        let found = self.foot_cells(&aim, &aim.geometry, own).ok()?;
        let problem = foot_problem(&aim, own, &found);
        let mut taken: Vec<[u32; 2]> = found.taken.iter().map(|(c, _)| *c).collect();
        taken.sort_unstable();
        taken.dedup();
        Some(GridZones {
            path: found.full,
            frame: placement.after(&found.grid.at),
            pitch: found.pitch,
            cells: found.cells,
            cell: found.cell,
            footprint: found.footprint,
            taken,
            problem,
            fits_system: own.spec.fits_system_of(&found.grid.frame.spec),
        })
    }

    /// The cells of a grid that parts placed on it take: the joints in
    /// `host` whose side b is the grid (through `path`) and whose side a is
    /// a foot, each cell with the occurrence that stands there.
    pub(crate) fn grid_taken(
        &self,
        host: ComponentUid,
        path: &[OccurrenceUid],
        grid: FeatureUid,
        pitch: [f64; 2],
    ) -> Vec<([u32; 2], String)> {
        let a = &self.state.assembly;
        let params = self.parameters();
        let end = self.state.marker.min(self.state.features.len());
        let mut out = Vec::new();
        for entry in &self.state.features[..end] {
            if entry.suppressed || entry.component != host {
                continue;
            }
            let FeatureDef::Joint(joint) = &entry.def else {
                continue;
            };
            if joint.b.occurrence.0.as_slice() != path || joint.b.geometry != GeomRef::Datum(grid) {
                continue;
            }
            let GeomRef::Datum(foot) = &joint.a.geometry else {
                continue;
            };
            let Some(foot) = self.state.entry(*foot) else {
                continue;
            };
            let FeatureDef::JointOrigin(def) = &foot.def else {
                continue;
            };
            if def.mount.as_ref().is_none_or(|s| s.kind != MountKind::Foot) {
                continue;
            }
            // Its footprint as the parameters give it now (mitcad#2691).
            let Some(Ok(spec)) = evaluated_mount_of(
                &foot.name,
                def,
                &self.state.parameters,
                &self.state.features,
            ) else {
                continue;
            };
            let angle = joint.angle.and_then(|id| params.value(id)).unwrap_or(0.0);
            let turns = quarter_turns(angle).unwrap_or(0);
            let own = spec.footprint_counts().unwrap_or([1, 1]);
            let size = if turns % 2 == 1 {
                [own[1], own[0]]
            } else {
                own
            };
            let shift = joint
                .b
                .frame_override
                .and_then(|o| o.shift)
                .unwrap_or([0.0; 3]);
            let first =
                |s: f64, p: f64, n: u32| (s / p - f64::from(n) / 2.0).round().max(0.0) as u32;
            let cell = [
                first(shift[0], pitch[0], size[0]),
                first(shift[1], pitch[1], size[1]),
            ];
            let name = joint
                .a
                .occurrence
                .0
                .first()
                .map_or_else(|| a.name(host), |o| a.occurrence_name(*o));
            for c in block(cell, size) {
                out.push((c, name.clone()));
            }
        }
        out
    }

    /// A placement's preview (`mount_preview`): the part's name and frames
    /// and, with `input`, the plan or why it is refused; with `looks` what
    /// its bodies show too (mitcad#6717), with `modeled_threads` a library
    /// part's threads modeled as the insert would have them (mitcad#7715);
    /// nothing changes.
    pub fn mount_preview(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: Option<&MountInput>,
        looks: bool,
        modeled_threads: bool,
    ) -> Result<MountPreview, ModelError> {
        // The frame that fits, when it is asked for (mitcad#7310).
        let taken = match input {
            Some(input) => Some(self.choose_frame(source, options, input)?),
            None => None,
        };
        let input = taken.as_ref().map(|taken| &taken.mount);
        // The size the hole asks for (mitcad#6398); refused as a placement
        // is, the part then shown as its row and options say.
        let sized = taken.as_ref().map_or(Ok(SizeChoice::default()), |taken| {
            self.size_of_taken(source, options, taken)
        });
        let (SizeChoice { size, problem }, refused) = match sized {
            Ok(choice) => (choice, None),
            Err(e) => (SizeChoice::default(), Some(e.to_string())),
        };
        let (state, name) = self.sized_source(source, options, size.as_ref(), input)?;
        let (state, cosmetic_threads) = self.threads_as_placed(state, &name, modeled_threads)?;
        let (mounts, looks) = if looks {
            self.mounts_and_looks(source, &state, &name)?
        } else {
            (self.design_mounts(&state, &name)?, Vec::new())
        };
        let plan = input.map(|input| {
            if let Some(refused) = refused {
                return Err(refused);
            }
            let mut plan = self
                .plan_mount(&mounts, input, &name)
                .map_err(|e| e.to_string())?;
            plan.size = size;
            plan.size_problem = problem;
            plan.chosen = taken.as_ref().and_then(|taken| taken.chosen.clone());
            Ok(plan)
        });
        let zones = input.and_then(|input| self.foot_zones(&mounts, input, &name));
        let host = match (&plan, &zones) {
            (Some(Ok(plan)), _) => self.host_world_on(&plan.target.occurrence.0),
            (_, Some(zones)) => self.host_world_on(&zones.path),
            _ => self.host_world(),
        };
        Ok(MountPreview {
            name,
            frames: mounts.iter().map(|m| (m.spec.clone(), m.frame)).collect(),
            plan,
            host,
            zones,
            looks,
            cosmetic_threads,
        })
    }

    /// The mount frames of the part's design `state`, as
    /// [`Document::design_mounts`] gives them, and what each of its bodies
    /// shows (mitcad#6717): what `insert_component` gives the body, read
    /// where the insert reads it.
    fn mounts_and_looks(
        &self,
        source: MountSource<'_>,
        state: &DocState,
        name: &str,
    ) -> Result<(Vec<SourceMount>, Vec<PlacedLook>), ModelError> {
        let resolver;
        let request;
        let folder;
        let origin = match source {
            MountSource::Library(part) => {
                request = part.request();
                resolver = self.link_resolver();
                match &resolver {
                    Some(resolver) => CopySource::Library {
                        resolver: &**resolver,
                        request: &request,
                    },
                    None => CopySource::Document(None),
                }
            }
            MountSource::File { path, base } => {
                folder = std::path::absolute(super::components::resolve_path(path, base))
                    .ok()
                    .and_then(|file| file.parent().map(Path::to_path_buf));
                CopySource::Document(folder.as_deref())
            }
        };
        let shapes = self.design_shapes_chosen(state, name, Some(&origin), None)?;
        let looks = shapes.looks.into_iter().map(placed_look).collect();
        Ok((shapes.mounts, looks))
    }

    /// The shapes of a part placed as a mount placement would place it, in
    /// the design's coordinates (`analysis_shape` `mount_preview`); without
    /// `input` where `insert_component` without `mount` and `transform`
    /// drops it in, at the active component's origin (mitcad#2868: Place
    /// Component's preview before a pick). `modeled_threads` as
    /// [`Document::mount_preview`] takes it.
    pub fn mount_preview_shapes(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: Option<&MountInput>,
        modeled_threads: bool,
    ) -> Result<Vec<K::Shape>, ModelError> {
        let taken = match input {
            Some(input) => Some(self.choose_frame(source, options, input)?),
            None => None,
        };
        let input = taken.as_ref().map(|taken| &taken.mount);
        let size = match &taken {
            Some(taken) => self.size_of_taken(source, options, taken)?.size,
            None => None,
        };
        let (state, name) = self.sized_source(source, options, size.as_ref(), input)?;
        let (state, _) = self.threads_as_placed(state, &name, modeled_threads)?;
        let (bodies, mounts) = self.design_shapes(&state, &name)?;
        let world = match input {
            Some(input) => {
                let plan = self.plan_mount(&mounts, input, &name)?;
                self.host_world_on(&plan.target.occurrence.0)
                    .after(&plan.placement)
            }
            None => self.host_world(),
        };
        bodies
            .iter()
            .map(|body| {
                self.kernel()
                    .transform_shape(&body.shape, &world, None)
                    .map_err(|e| invalid(format!("{name}: {e}")))
            })
            .collect()
    }

    /// The part's design, in `options` when it is inserted with options: in
    /// its row, with the values set and its rules' cascade run, as
    /// `insert_component` configures it; on a shaft groove also with the
    /// groove's size and length (mitcad#6397).
    pub(super) fn mount_source(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: Option<&MountInput>,
    ) -> Result<(DocState, String), ModelError> {
        let (state, name) = self.mount_design(source)?;
        let bound = input.and_then(|input| {
            self.groove_values(&state, input, options.as_ref().map(|o| o.parameters))
        });
        let options = match &bound {
            Some(parameters) => Some(MountOptions {
                parameters,
                config: options.and_then(|o| o.config),
            }),
            None => options,
        };
        let Some(options) = options else {
            return Ok((state, name));
        };
        // The row as the insert takes it: a library part's own, a file's
        // `config`.
        let row = match source {
            MountSource::Library(part) => part.config.as_deref(),
            MountSource::File { .. } => options.config,
        };
        let (values, pinned) = super::component_options::trial_values_in(
            &self.state.parameters,
            &state,
            &name,
            options.parameters,
        )?;
        let configured = crate::part_options::configure_state(&state, &name, row, &values, &pinned)
            .map_err(invalid)?;
        Ok((configured.state, name))
    }

    /// The design of a part to place, as it is.
    pub(super) fn mount_design(
        &self,
        source: MountSource<'_>,
    ) -> Result<(DocState, String), ModelError> {
        match source {
            MountSource::Library(part) => self.library_design(part),
            MountSource::File { path, base } => self.file_design(path, base),
        }
    }

    /// The active component's first placement in the design, from the root;
    /// empty for the root and for a component placed nowhere.
    pub fn host_path(&self) -> Vec<OccurrenceUid> {
        let a = &self.state.assembly;
        crate::links::first_path(a, a.active, None).unwrap_or_default()
    }

    /// Where the active component is in the design: its first placement.
    pub fn host_world(&self) -> Transform {
        self.path_transform(&self.host_path())
    }

    /// Takes what stands on the component at `path` (from the active
    /// component), in the active component's coordinates as its own joints
    /// have it, to where the design shows it (mitcad#7891). That is
    /// [`Document::host_world`], but for a component edited inside a
    /// flexible occurrence that holds `path` elsewhere.
    pub fn host_world_on(&self, path: &[OccurrenceUid]) -> Transform {
        let above = self.host_path();
        let host = self.path_transform(&above);
        let own = self.path_transform(path);
        let seen = self.path_transform_in(&above, path);
        if own == seen {
            host
        } else {
            host.after(&seen).after(&inverse(&own))
        }
    }
}
