// SPDX-License-Identifier: MIT
//! Queries on construction geometry and analysis (F5): datums, physical
//! properties, measurement, interference, sections and comparison with a
//! STEP file, their text form for `mitcad-cli`, and shapes for display.
//! See `reference/README.md`.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write;

use serde::Deserialize;
use serde_json::{Value, json};

use super::accepted_overlaps::{
    Checked, Judgement, accepted_lines, grown_line, in_job, measured_in_job,
};
use super::interference_motion::{
    MotionAsk, MotionInput, checked_motion, motion_text, over_motion, place_along,
};
use super::measure_axes::{self, Element};
use super::measure_sketch_picks::sketch_pick;
use super::physical_extent::{
    BodyIdentities, ComponentArg, Counted, Extent, PhysicalExtentOps, PlacedProperties, Placement,
    mass_override_json, measure_ahead, resolve_masses,
};
use super::prelude::*;
use super::thread_joints::{JointSide, ThreadJoint, joint_of, thread_lines};
use super::wing_structures::WingStructuresOps;
use super::{ApiError, parse, read_json};
use mitcad_model::analysis::{
    self, CompareOptions, Comparison, Measurement, PhysicalProperties, Selection, Separation,
};
use mitcad_model::datum::{Datum, DatumPlane, OriginDatum, SurfaceGeometry, Vec3};
use mitcad_model::features::construction::{DisplaySize, DrawnExtent, DrawnSource};
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::features::sheet_edges::single_free_edge;
use mitcad_model::features::{OccurrencePath, Opening};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::internal::joints::path_component;
use mitcad_model::kernel::{Kernel, KernelError, Plane};
use mitcad_model::sketch::Ref;
use mitcad_model::topo::{EdgeName, FaceName, TopoName, VertexName};
use mitcad_model::transform::Transform;
use mitcad_model::{BodyView, Document, MeasurePick, ModelError};

/// Size of the shapes that stand for datums in measurements, mm: large
/// enough to act as unbounded.
const DATUM_EXTENT: f64 = 1e5;

/// The most pairs an `interference` check of the whole design (no
/// `bodies`) makes without a warning in its answer (mitcad#2577: about 100
/// bodies, 4950 pairs, took 159 s over live MCP); 1000 pairs are about 45
/// bodies.
const INTERFERENCE_PAIRS_WARNED: usize = 1000;

/// The `interference` answer's warning (mitcad#2577), for an agent: a check
/// of every body of the design (`whole`) of more pairs than
/// [`INTERFERENCE_PAIRS_WARNED`].
fn interference_warning(whole: bool, bodies: usize) -> Option<String> {
    let pairs = bodies * bodies.saturating_sub(1) / 2;
    (whole && pairs > INTERFERENCE_PAIRS_WARNED).then(|| {
        format!(
            "Every pair of the design's {bodies} bodies was checked ({pairs} pairs, more than \
             {INTERFERENCE_PAIRS_WARNED}); such a check can take minutes. Give bodies to check \
             only those that can meet."
        )
    })
}

/// The `interference` answer's warning about the pairs whose overlap could
/// not be computed (mitcad#6392), for an agent: each by its two bodies'
/// names, as the answer's `uncomputed` lists them.
fn uncomputed_warning(uncomputed: &[Value]) -> Option<String> {
    let named: Vec<String> = uncomputed
        .iter()
        .map(|pair| {
            format!(
                "{} and {}",
                interference_side(pair, 0),
                interference_side(pair, 1)
            )
        })
        .collect();
    match named.as_slice() {
        [] => None,
        [pair] => Some(format!(
            "The overlap of {pair} could not be computed: they are not known to be clear of each \
             other."
        )),
        pairs => Some(format!(
            "The overlaps of these pairs of bodies could not be computed: {}. They are not known \
             to be clear of each other.",
            pairs.join("; ")
        )),
    }
}

/// Two planes whose normals are closer than this (radians, either way) are
/// parallel for Measure's offset (mitcad#646): the tolerance assembly
/// constraints hold directions to.
const PARALLEL: f64 = mitcad_model::internal::constraints::ANGULAR;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DatumsQuery {
    /// Lists the origin datums first.
    #[serde(default)]
    origin: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DatumQuery {
    /// A construction feature (`F3`) or an origin datum (`xy`).
    uid: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PropertiesQuery {
    /// Empty for all bodies at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// g/cm³ for bodies without a material, instead of the default
    /// material's.
    #[serde(default)]
    density: Option<f64>,
    /// g/cm³ per body, overriding everything else.
    #[serde(default)]
    densities: BTreeMap<BodyUid, f64>,
    /// Components whose bodies count, sub-components' included, besides
    /// `bodies` (mitcad#1095, `physical_extent.rs`).
    #[serde(default)]
    components: Vec<ComponentArg>,
    /// The unit the bodies' material temperatures are written in, `C` or
    /// `F` (mitcad#1213: the user's preference); the preferred unit when left out.
    #[serde(default)]
    temperature: Option<String>,
}

/// A body, a face, edge, open edge or vertex of it, a datum, or a sketch's
/// curve or point.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SelectionInput {
    #[serde(default)]
    body: Option<BodyUid>,
    #[serde(default)]
    face: Option<FaceName>,
    #[serde(default)]
    edge: Option<EdgeName>,
    #[serde(default)]
    vertex: Option<VertexName>,
    /// One open edge of a surface body (mitcad#6374), an edge of one face
    /// only, which has no name: the opening it lies on, with `at`.
    #[serde(default)]
    opening: Option<Opening>,
    /// The point that picks one edge of `opening`, the nearest, in the
    /// coordinates of the body (its component's).
    #[serde(default)]
    at: Option<[f64; 3]>,
    /// A construction feature (`F5`) or an origin datum by its id or name
    /// in any case (`xy`, `XY`, `origin`; mitcad#985).
    #[serde(default)]
    datum: Option<String>,
    /// A planar or 3D sketch (mitcad#6968), with one of its curves
    /// (`curve`, `c<n>`) or points (`point`, `p<n>`).
    #[serde(default)]
    sketch: Option<FeatureUid>,
    #[serde(default)]
    curve: Option<Ref>,
    #[serde(default)]
    point: Option<Ref>,
    /// The occurrence that places the body or datum in the design, a path
    /// from the root (`"O1/O4"`, mitcad#646), also by the occurrences'
    /// names (`"Arm:1/Pin:2"`, mitcad#985); left out, the owner's only
    /// placement (none in the root).
    #[serde(default)]
    occurrence: Option<String>,
    /// The entity form `ui_state` lists the selection in and `ui_select`
    /// takes (mitcad#985): `kind` (`face`, `edge`, `vertex`, `body`,
    /// `plane`, `axis`, `point`, `sketch_curve` or `sketch_point`),
    /// `owner` (the body, the datum or the sketch) and `name` (the face,
    /// edge or vertex name, or the sketch's curve or point; empty
    /// otherwise), with `occurrence`. In place of the fields above.
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    name: Option<String>,
    /// What `ui_state` adds to an entity, taken and not used, so that an
    /// entity can be passed on unchanged.
    #[serde(default, rename = "geometry")]
    _geometry: Option<Value>,
    #[serde(default, rename = "reference")]
    _reference: Option<Value>,
    #[serde(default, rename = "text")]
    _text: Option<Value>,
}

/// An open edge as the view names a picked one (mitcad#6374).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenEdgeName {
    opening: Opening,
    at: [f64; 3],
}

/// A selection as fields, or as text: a datum (`xy`, `F5`), or a body
/// (uid or name) with an optional `/` and the name of a face, edge or
/// vertex (`Body1/E{…|…}`).
#[derive(Debug, Clone)]
pub(super) enum SelectionArg {
    Text(String),
    Fields(Box<SelectionInput>),
}

impl<'de> Deserialize<'de> for SelectionArg {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        match Value::deserialize(deserializer)? {
            Value::String(text) => Ok(Self::Text(text)),
            value => serde_json::from_value(value)
                .map(|fields| Self::Fields(Box::new(fields)))
                .map_err(D::Error::custom),
        }
    }
}

impl SelectionArg {
    fn describe(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Fields(fields) => fields.describe(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeasureQuery {
    a: SelectionArg,
    #[serde(default)]
    b: Option<SelectionArg>,
    /// Include the exact maximum nearest-face gap when supported (#661).
    #[serde(default)]
    face_range: bool,
    /// The explode view the 3D view shows the design by (mitcad#2328):
    /// the picks are measured where it shows them.
    #[serde(default)]
    explode: Option<ShownExplode>,
    /// Where a click hit `a` and `b` (mitcad#3551: Measure's callout of the
    /// last pick points there), in the coordinates of the pick's body (its
    /// component's); answered as the pick's `at` in the design's
    /// coordinates, placed as the pick is measured (its occurrence, the
    /// explode view).
    #[serde(default)]
    a_at: Option<[f64; 3]>,
    #[serde(default)]
    b_at: Option<[f64; 3]>,
}

/// An explode view at a time of its animation, as the 3D view shows it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShownExplode {
    name: String,
    /// Seconds into its animation; every step done when left out.
    #[serde(default)]
    time: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InterferenceQuery {
    /// Each body where the design places it (mitcad#2685): a uid for
    /// every placement of the body, `{"body", "occurrence"}` for one.
    #[serde(default)]
    bodies: Vec<InterferenceTarget>,
    /// A kept interference check (mitcad#2664) by its name: its bodies,
    /// every body at the marker when it has none.
    #[serde(default)]
    name: Option<String>,
    /// mm³; smaller overlaps are not reported.
    #[serde(default = "min_volume")]
    min_volume: f64,
    /// Whether mating cosmetic threads are recognised (mitcad#6575,
    /// `thread_joints.rs`); left out: as the kept check has it, else yes.
    #[serde(default)]
    threads: Option<bool>,
    /// Over a motion (mitcad#7238, `interference_motion.rs`), not where the
    /// design shows the bodies; left out: the kept check's.
    #[serde(default)]
    motion: Option<Box<MotionInput>>,
    /// The least clearance wanted over the motion, mm (0: collisions only);
    /// left out: the kept check's.
    #[serde(default)]
    clearance: Option<f64>,
    /// The equal steps the bodies are placed at first.
    #[serde(default)]
    steps: Option<u32>,
    /// How long the check over the motion may take, s.
    #[serde(default)]
    time_limit: Option<f64>,
}

pub(super) fn min_volume() -> f64 {
    1e-6
}

/// A body an `interference` check takes (mitcad#2685): its uid
/// (`"F2.b0"`), every placement of the body in the design, or `{"body",
/// "occurrence"}`, the body where that occurrence path from the root
/// places it, the path by ids or names as `measure` takes it (mitcad#985).
#[derive(Debug, Clone)]
pub(super) struct InterferenceTarget {
    body: BodyUid,
    /// None: every placement of the body.
    occurrence: Option<String>,
}

impl<'de> Deserialize<'de> for InterferenceTarget {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Given {
            Uid(BodyUid),
            Placed(Placed),
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Placed {
            body: BodyUid,
            #[serde(default)]
            occurrence: Option<String>,
        }
        match Given::deserialize(d).map_err(|_| {
            serde::de::Error::custom(
                "expected a body id like \"F3.b0\" or {\"body\": \"F3.b0\", \
                 \"occurrence\": \"O1/O4\"}",
            )
        })? {
            Given::Uid(body) => Ok(Self {
                body,
                occurrence: None,
            }),
            Given::Placed(Placed { body, occurrence }) => Ok(Self { body, occurrence }),
        }
    }
}

impl From<&mitcad_model::InterferenceBody> for InterferenceTarget {
    fn from(kept: &mitcad_model::InterferenceBody) -> Self {
        Self {
            body: kept.body,
            occurrence: kept.occurrence.as_ref().map(ToString::to_string),
        }
    }
}

impl InterferenceTarget {
    /// As a kept check lists it (mitcad#7238).
    fn kept<K: Kernel>(
        &self,
        doc: &Document<K>,
    ) -> Result<mitcad_model::InterferenceBody, ApiError> {
        Ok(mitcad_model::InterferenceBody {
            body: self.body,
            occurrence: self
                .occurrence
                .as_deref()
                .map(|text| doc.occurrence_path(text))
                .transpose()?,
        })
    }
}

/// A body as the design places it, for `interference` (mitcad#2685).
pub(super) struct CheckedInstance<'a, S> {
    pub(super) uid: BodyUid,
    pub(super) name: String,
    /// In the body's own coordinates.
    pub(super) shape: &'a S,
    /// From the body's coordinates into the design's.
    pub(super) placed: Transform,
    /// The occurrences from the root down to the body's component; empty
    /// for the root's bodies (and a component placed nowhere).
    pub(super) occurrence: OccurrencePath,
}

/// Two bodies of an `interference` answer: their uids and names, and which
/// placements they are (mitcad#2685), where a component places either:
/// their paths by ids and by names.
pub(super) fn pair_json<K: Kernel>(
    doc: &Document<K>,
    a: &CheckedInstance<'_, K::Shape>,
    b: &CheckedInstance<'_, K::Shape>,
) -> Value {
    let mut pair = json!({"a": a.uid, "b": b.uid, "names": [a.name, b.name]});
    if !(a.occurrence.is_empty() && b.occurrence.is_empty()) {
        let assembly = doc.assembly();
        pair["occurrences"] = json!([a.occurrence, b.occurrence]);
        pair["occurrence_names"] = json!([
            assembly.path_name(&a.occurrence.0),
            assembly.path_name(&b.occurrence.0)
        ]);
    }
    pair
}

/// An instance of the design to check for interference (mitcad#2685).
fn checked_instance<'a, K: Kernel>(
    doc: &'a Document<K>,
    instance: &mitcad_model::InstanceView,
) -> Result<CheckedInstance<'a, K::Shape>, ApiError> {
    Ok(CheckedInstance {
        uid: instance.body,
        name: instance.name.clone(),
        shape: doc.require_body(instance.body)?,
        placed: instance.transform,
        occurrence: OccurrencePath(instance.path.clone()),
    })
}

/// Adds an instance to check unless that placement of its body is there
/// already (mitcad#2685): a body would overlap itself.
fn add_once<'a, S>(checked: &mut Vec<CheckedInstance<'a, S>>, instance: CheckedInstance<'a, S>) {
    if !checked
        .iter()
        .any(|c| c.uid == instance.uid && c.occurrence == instance.occurrence)
    {
        checked.push(instance);
    }
}

/// Whether one rigid motion places all the instances.
fn placed_alike<S>(checked: &[CheckedInstance<'_, S>]) -> bool {
    checked.windows(2).all(|w| w[0].placed == w[1].placed)
        && checked.first().is_none_or(|c| c.placed.is_rigid())
}

/// The instances' shapes where the design places them (mitcad#2685): their
/// own when one rigid motion places them all (their overlaps are the same
/// there), else each moved by its placement. `moved` holds the copies.
pub(super) fn placed_shapes<'s, K: Kernel>(
    kernel: &K,
    checked: &'s [CheckedInstance<'s, K::Shape>],
    moved: &'s mut Vec<Option<K::Shape>>,
) -> Result<Vec<&'s K::Shape>, ApiError> {
    let same = placed_alike(checked);
    *moved = checked
        .iter()
        .map(|c| {
            if same || c.placed.is_identity() {
                Ok(None)
            } else {
                kernel
                    .transform_shape(c.shape, &c.placed, None)
                    .map(Some)
                    .map_err(kernel_error("interference"))
            }
        })
        .collect::<Result<_, _>>()?;
    let moved: &'s [Option<K::Shape>] = moved;
    Ok(checked
        .iter()
        .zip(moved)
        .map(|(c, m)| m.as_ref().unwrap_or(c.shape))
        .collect())
}

/// From each instance's body into the coordinates its shape was checked in
/// ([`placed_shapes`]): its placement where it was moved, none where all are
/// checked where they are made.
pub(super) fn placements<S>(checked: &[CheckedInstance<'_, S>]) -> Vec<Transform> {
    let same = placed_alike(checked);
    checked
        .iter()
        .map(|c| if same { Transform::IDENTITY } else { c.placed })
        .collect()
}

/// An interference pair's side as text (mitcad#2685): the body's name, and
/// where a component places it, the occurrence's names in brackets.
fn interference_side(pair: &Value, i: usize) -> String {
    let name = pair["names"][i].as_str().unwrap_or_default();
    match pair["occurrence_names"][i]
        .as_str()
        .filter(|n| !n.is_empty())
    {
        Some(place) => format!("{name} ({place})"),
        None => name.to_owned(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SectionQuery {
    /// A plane reference (`"xy"`, `"F5"`, a planar face or a fixed plane
    /// `{"origin": [...], "normal": [...]}`).
    plane: GeomRef,
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// Section each visible occurrence in design coordinates, as displayed.
    /// Omission retains the original local body query contract.
    #[serde(default)]
    world: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CompareStepQuery {
    /// Path of the STEP file.
    file: String,
    /// MitCad's side; empty for all bodies at the marker that an export of
    /// the design writes.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// A body of the file by name or index; all bodies of the file when
    /// left out.
    #[serde(default)]
    step_body: Option<Value>,
    #[serde(default)]
    samples: Option<usize>,
    #[serde(default)]
    fuzzy: Option<f64>,
    /// Limits: the comparison passes when the largest deviation (mm) and
    /// the relative volume difference stay within them.
    #[serde(default)]
    max_deviation: Option<f64>,
    #[serde(default)]
    max_relative: Option<f64>,
    /// The volume booleans are left out when every point was sampled and
    /// none lies farther than this from the other side, mm (mitcad#2373:
    /// a body against its mirror image, coincident, took five minutes).
    #[serde(default)]
    booleans_above: Option<f64>,
}

/// `analysis_shape` requests.
#[derive(Debug, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
enum ShapeRequest {
    /// A datum as a face, edge or vertex of the given size.
    Datum {
        uid: String,
        #[serde(default = "datum_size")]
        size: f64,
    },
    /// The section faces (or `curves`) of a body.
    Section {
        plane: GeomRef,
        body: BodyUid,
        #[serde(default)]
        occurrence: Option<OccurrencePath>,
        #[serde(default)]
        curves: bool,
    },
    /// A body without the half-space on the plane's normal side.
    Clip {
        plane: GeomRef,
        body: BodyUid,
        #[serde(default)]
        occurrence: Option<OccurrencePath>,
    },
    /// The overlap of two bodies where the design places them, in the
    /// design's coordinates (mitcad#2685): each a uid (its component's only
    /// placement) or `{"body", "occurrence"}`.
    Interference {
        a: InterferenceTarget,
        b: InterferenceTarget,
        /// Without what mating cosmetic threads overlap by design, where
        /// something else is left (mitcad#6575).
        #[serde(default)]
        threads: bool,
        /// Where a motion puts the two (mitcad#7238), with `at`.
        #[serde(default)]
        motion: Option<Box<MotionInput>>,
        /// The joint's value (mm, radians) or the study's step.
        #[serde(default)]
        at: Option<f64>,
    },
    /// The developed solid of a body's valid Flat Pattern (mitcad#210), in
    /// the body's coordinates; none for an invalid one.
    FlatPattern { body: BodyUid },
}

fn datum_size() -> f64 {
    100.0
}

/// `analysis_clips`: several bodies clipped at one plane (mitcad#438).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipsRequest {
    plane: GeomRef,
    bodies: Vec<ClipTarget>,
}

/// A body of `analysis_clips`, as the `clip` shape request gives it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipTarget {
    body: BodyUid,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    /// The body as the previewed command leaves it (mitcad#943), in place
    /// of the body at the marker: a feature preview shown cut by Section
    /// Analysis or Hide Above Sketch.
    #[serde(default)]
    preview: bool,
    /// Where the view places the body in the design (a preview's moved
    /// occurrence, a body the preview makes): the plane is taken into the
    /// body's coordinates by this rigid placement instead of by
    /// `occurrence` (mitcad#943).
    #[serde(default)]
    transform: Option<Transform>,
}

/// A query `analysis` answers as text.
#[derive(Debug, Deserialize)]
#[serde(tag = "query", rename_all = "snake_case")]
enum TextQuery {
    Properties(PropertiesQuery),
    Measure(MeasureQuery),
    Interference(InterferenceQuery),
    Section(SectionQuery),
    CompareStep(CompareStepQuery),
    Datums(DatumsQuery),
    // Recompute speed (P10).
    RecomputeTimes,
}

/// How many of the slowest features the text of `recompute_times` lists.
const SLOWEST: usize = 10;

pub(super) fn kernel_error(what: &str) -> impl Fn(KernelError) -> ApiError + '_ {
    move |e| ApiError(format!("{what}: {e}"))
}

fn round(value: f64) -> f64 {
    // + 0.0 turns -0.0 into 0.0 in text.
    value + 0.0
}

fn point(p: Vec3) -> String {
    format!(
        "[{:.3}, {:.3}, {:.3}]",
        round(p[0]),
        round(p[1]),
        round(p[2])
    )
}

/// The JSON of a datum.
pub(super) fn datum_json(datum: &Datum) -> Value {
    // + 0.0 turns -0.0 into 0.0.
    let v = |v: Vec3| v.map(|x| x + 0.0);
    match datum {
        Datum::Plane(plane) => json!({"type": "plane", "origin": v(plane.origin),
            "normal": v(plane.normal()), "x_axis": v(plane.x_axis), "y_axis": v(plane.y_axis)}),
        Datum::Axis(axis) => {
            json!({"type": "axis", "origin": v(axis.origin), "direction": v(axis.direction)})
        }
        Datum::Point(point) => json!({"type": "point", "point": v(point.point)}),
    }
}

/// Where the application draws a construction plane or axis (mitcad#1827):
/// `source` (`display_size`: its resize handles' size, `fitted`: what it is
/// made from, `default`: nothing to measure), a plane's `rect` {`center`,
/// `x_axis`, `y_axis`, `width`, `height`}, an axis's `segment` {`start`,
/// `end`} and `length`; `size` too where it is drawn at a size (the square's
/// side, a rectangle's `[width, height]`, the line's length) rather than
/// fitted.
pub(super) fn drawn_json(drawn: &DrawnExtent, source: DrawnSource) -> Value {
    let v = |v: Vec3| v.map(|x| x + 0.0);
    let (mut value, size) = match *drawn {
        DrawnExtent::Rect {
            center,
            x_axis,
            y_axis,
            width,
            height,
            ..
        } => (
            json!({"rect": {"center": v(center), "x_axis": v(x_axis), "y_axis": v(y_axis),
                "width": width, "height": height}}),
            json!(DisplaySize::Rectangle([width, height]).simplified()),
        ),
        DrawnExtent::Segment { start, end, .. } => {
            let length = mitcad_vec3::distance(start, end);
            (
                json!({"segment": {"start": v(start), "end": v(end)}, "length": length}),
                json!(length),
            )
        }
    };
    value["source"] = json!(source.name());
    if source != DrawnSource::Fitted {
        value["size"] = size;
    }
    value
}

fn properties_json(p: &PhysicalProperties) -> Value {
    json!({
        "volume": p.volume,
        "area": p.area,
        "mass": p.mass,
        "center_of_mass": p.center_of_mass,
        "inertia": p.inertia,
        "principal_moments": p.principal_moments,
        "principal_axes": p.principal_axes,
    })
}

fn measurement_json(m: &Measurement) -> Value {
    let mut value = json!({"kind": m.kind});
    let fields = [("volume", m.volume), ("area", m.area), ("length", m.length)];
    for (key, field) in fields {
        if let Some(v) = field {
            value[key] = json!(v);
        }
    }
    if let Some(p) = m.point {
        value["point"] = json!(p);
    }
    if let Some(c) = m.circle {
        value["circle"] = json!({"center": c.center, "axis": c.axis, "radius": c.radius,
                                 "sweep": c.sweep});
    }
    // A rim's wall (mitcad#6404): a field of its own, as the edge is no circle.
    if let Some(radius) = m.wall_radius {
        value["wall"] = json!({"diameter": 2.0 * radius, "radius": radius});
    }
    if let Some(v) = m.boundary_length {
        value["boundary_length"] = json!(v);
    }
    // A face's outline and holes apart (planar mitcad#4132, curved mitcad#4688).
    if let (Some(outer), Some(inner)) = (m.outer_boundary_length, m.inner_boundary_length) {
        value["outer_boundary_length"] = json!(outer);
        value["inner_boundary_length"] = json!(inner);
    }
    value
}

fn separation_json(s: &Separation) -> Value {
    json!({"distance": s.distance, "on_a": s.on_a, "on_b": s.on_b, "inside": s.inside,
           "angle": s.angle})
}

fn comparison_json(c: &Comparison) -> Value {
    let deviation = |d: &analysis::Deviation| {
        json!({"max": d.max, "rms": d.rms, "at": d.at, "samples": d.samples, "points": d.points,
               "every_face": d.every_face})
    };
    json!({
        "step_bodies": c.step_bodies,
        "volume": c.volume_a,
        "step_volume": c.volume_b,
        "volume_only_mitcad": c.a_minus_b,
        "volume_only_step": c.b_minus_a,
        "relative_difference": c.relative_difference,
        "max_deviation": c.max_deviation,
        "complete": c.complete,
        "mitcad_to_step": deviation(&c.a_to_b),
        "step_to_mitcad": deviation(&c.b_to_a),
        "bounds_difference": c.bounds_difference,
    })
}

impl SelectionInput {
    /// Whether it gives a sketch's curve or point, or a part of one
    /// (mitcad#6968).
    fn names_sketch(&self) -> bool {
        self.sketch.is_some() || self.curve.is_some() || self.point.is_some()
    }

    fn describe(&self) -> String {
        if let Some(datum) = &self.datum {
            return datum.clone();
        }
        if let (Some(sketch), Some(entity)) = (self.sketch, self.curve.or(self.point)) {
            return format!("{sketch}/{entity}");
        }
        if let Some(kind) = &self.kind {
            let owner = self.owner.as_deref().unwrap_or_default();
            return match self.name.as_deref().filter(|name| !name.is_empty()) {
                Some(name) => format!("{owner} {kind} {name}"),
                None => format!("{kind} {owner}"),
            };
        }
        let body = self.body.map(|b| b.to_string()).unwrap_or_default();
        if self.opening.is_some() {
            return format!("{body} open edge");
        }
        match (&self.face, &self.edge, &self.vertex) {
            (Some(face), _, _) => format!("{body} face {face}"),
            (_, Some(edge), _) => format!("{body} edge {edge}"),
            (_, _, Some(vertex)) => format!("{body} vertex {vertex}"),
            _ => body,
        }
    }
}

/// A selection resolved to a shape and a name in it, with the motion that
/// places the shape in the design's coordinates (its occurrence's,
/// mitcad#646), and its plane, axis, line or point in the design's
/// coordinates where it has one (mitcad#647).
///
/// The shape is the body's own, not a moved copy (mitcad#981): a copy of
/// a body with thousands of faces (modelled threads) took a large part of
/// a second for each face the selection card measured, while a face's
/// area, an edge's length and their circles move with the motion.
/// [`placed_shape`] moves it where a measurement needs it placed.
struct Resolved<S> {
    shape: S,
    name: Option<TopoName>,
    element: Option<Element>,
    /// From the shape's coordinates into the design's; the identity for
    /// the root's bodies and for datums (made where they are).
    placed: Transform,
    /// The occurrence the selection gave, by ids (mitcad#985: a path
    /// given by names is answered as ids).
    occurrence: Option<OccurrencePath>,
}

impl<S> Resolved<S> {
    fn selection(&self) -> Selection<'_, S> {
        Selection {
            shape: &self.shape,
            name: self.name.as_ref(),
        }
    }
}

/// The resolved shape moved into the design's coordinates: itself when
/// nothing moves it, else a moved copy of the whole body.
fn placed_shape<K: Kernel>(
    kernel: &K,
    resolved: &Resolved<K::Shape>,
    what: &str,
) -> Result<K::Shape, ApiError> {
    if resolved.placed.is_identity() {
        return Ok(resolved.shape.clone());
    }
    kernel
        .transform_shape(&resolved.shape, &resolved.placed, None)
        .map_err(kernel_error(what))
}

/// One selection measured (mitcad#981): in its body's coordinates, its
/// point and circle then moved into the design's, when a rigid motion
/// places it (sizes stay as they are); else on a placed copy.
fn measure_resolved<K: Kernel>(
    kernel: &K,
    resolved: &Resolved<K::Shape>,
    what: &str,
) -> Result<Measurement, ApiError> {
    let t = resolved.placed;
    if t.is_rigid() {
        let mut found = kernel
            .measure(&resolved.selection())
            .map_err(kernel_error(what))?;
        if !t.is_identity() {
            found.point = found.point.map(|p| t.apply_point(p));
            if let Some(circle) = found.circle.as_mut() {
                circle.center = t.apply_point(circle.center);
                circle.axis = t.apply_vector(circle.axis);
            }
        }
        return Ok(found);
    }
    let shape = placed_shape(kernel, resolved, what)?;
    kernel
        .measure(&Selection {
            shape: &shape,
            name: resolved.name.as_ref(),
        })
        .map_err(kernel_error(what))
}

/// Two selections in one frame, to measure between them (mitcad#981):
/// their bodies' own shapes when one rigid motion places both (two faces
/// of one body or occurrence), with that motion to move the points found
/// into the design's coordinates; else each placed in the design, with
/// the identity.
fn common_frame<K: Kernel>(
    kernel: &K,
    a: &Resolved<K::Shape>,
    b: &Resolved<K::Shape>,
    what: &str,
) -> Result<(K::Shape, K::Shape, Transform), ApiError> {
    if a.placed == b.placed && a.placed.is_rigid() {
        return Ok((a.shape.clone(), b.shape.clone(), a.placed));
    }
    Ok((
        placed_shape(kernel, a, what)?,
        placed_shape(kernel, b, what)?,
        Transform::IDENTITY,
    ))
}

/// What the kernel found between two selections in a common frame, moved
/// into the design's coordinates by `t` (distances and angles stay).
fn moved_separation(mut found: Separation, t: &Transform) -> Separation {
    if !t.is_identity() {
        found.on_a = t.apply_point(found.on_a);
        found.on_b = t.apply_point(found.on_b);
    }
    found
}

/// What [`Document::measure_picks`] finds for a measurement object
/// (mitcad#649).
#[derive(Clone)]
pub(super) struct MeasuredPicks {
    /// The only pick measured alone (its circle, a round face's or edge's).
    pub(super) single: Option<Measurement>,
    /// Between the two picks.
    pub(super) between: Option<Separation>,
    /// Each pick's plane, axis, line or point in the design's coordinates.
    pub(super) elements: [Option<Element>; 2],
    /// What an annotation's automatic place looks at (mitcad#894), in the
    /// design's coordinates: the corners of the bounding boxes of the
    /// picks' bodies (none for datums), and the unit normals of the planar
    /// faces at the picks (a planar face picked and the faces it meets,
    /// the two faces an edge lies between, the faces at a vertex).
    pub(super) extent: Vec<Vec3>,
    pub(super) faces: Vec<Vec3>,
    /// Each pick's own outline (mitcad#902): the corners of a picked
    /// face's box in the design's coordinates, where a plane's extension
    /// line leaves it; empty for other picks or where the kernel cannot
    /// say.
    pub(super) outlines: [Vec<Vec3>; 2],
}

/// How many measured picks [`MeasureCache`] keeps at least.
const CACHED_MEASURES: usize = 256;

/// Picks measured before (mitcad#716), by the fingerprint of what they
/// were measured from ([`Document::picks_key`]: the picks as named, their
/// bodies' shape versions and placements, their datums as placed). The
/// annotations are answered again after every command, and measuring two
/// large faces can take long, so only picks whose bodies, placements or
/// datums changed are measured again. Separate from modelling results:
/// measuring changes no state. Failures are not kept. The least recently
/// used go first, beyond [`CACHED_MEASURES`] or as many as the current
/// annotations use ([`MeasureCache::hold`]), whichever is more.
#[derive(Default)]
pub(crate) struct MeasureCache {
    entries: std::sync::Mutex<VecDeque<(u128, MeasuredPicks)>>,
    /// How many keys the current annotations use at most.
    held: std::sync::atomic::AtomicUsize,
}

impl MeasureCache {
    /// Keeps at least `keys` measured picks (mitcad#758): the annotations
    /// ask for theirs in the same order after every command, so a cache
    /// smaller than that would drop each key before it is asked for again
    /// and measure every annotation each time.
    pub(super) fn hold(&self, keys: usize) {
        self.held.store(keys, std::sync::atomic::Ordering::Relaxed);
    }

    fn found(&self, key: u128) -> Option<MeasuredPicks> {
        // A hit moves to the back.
        let mut entries = self.entries.lock().ok()?;
        let i = entries.iter().position(|(k, _)| *k == key)?;
        let entry = entries.remove(i)?;
        let picks = entry.1.clone();
        entries.push_back(entry);
        Some(picks)
    }

    fn keep(&self, key: u128, picks: MeasuredPicks) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|(k, _)| *k != key);
            entries.push_back((key, picks));
            let most = CACHED_MEASURES.max(self.held.load(std::sync::atomic::Ordering::Relaxed));
            while entries.len() > most {
                entries.pop_front();
            }
        }
    }
}

/// The nearest points of picks found before (mitcad#6677,
/// [`AnalysisOps::nearest_on_pick`]), by the pick's key
/// ([`AnalysisOps::picks_key`]) and the point asked about: the annotations
/// are answered again after every command, and only a leader whose body,
/// placement or point changed asks the kernel again. A pick the kernel
/// found none on is kept as such. The least recently used go first, as in
/// [`MeasureCache`].
#[derive(Default)]
pub(crate) struct NearestCache {
    entries: std::sync::Mutex<VecDeque<(u128, Option<Vec3>)>>,
}

impl NearestCache {
    fn found(&self, key: u128) -> Option<Option<Vec3>> {
        // A hit moves to the back.
        let mut entries = self.entries.lock().ok()?;
        let i = entries.iter().position(|(k, _)| *k == key)?;
        let entry = entries.remove(i)?;
        entries.push_back(entry);
        Some(entry.1)
    }

    fn keep(&self, key: u128, point: Option<Vec3>, most: usize) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|(k, _)| *k != key);
            entries.push_back((key, point));
            while entries.len() > most {
                entries.pop_front();
            }
        }
    }
}

/// A measurement object's pick (mitcad#649) as a selection given as fields.
fn selection_arg(pick: &MeasurePick) -> SelectionArg {
    SelectionArg::Fields(Box::new(SelectionInput {
        body: pick.body,
        face: pick.face.clone(),
        edge: pick.edge.clone(),
        vertex: pick.vertex.clone(),
        datum: pick.datum.clone(),
        occurrence: pick.occurrence.as_ref().map(ToString::to_string),
        ..SelectionInput::default()
    }))
}

/// How many placements or occurrences an error lists at most
/// (mitcad#985).
const LISTED: usize = 10;

/// An origin datum by its id or its name, in any case (`xy`, `XY`, `x`,
/// `Origin`; mitcad#985).
fn origin_datum(id: &str) -> Option<OriginDatum> {
    let id = id.trim();
    OriginDatum::ALL
        .into_iter()
        .find(|origin| origin.id().eq_ignore_ascii_case(id))
}

/// Two names the same but for case.
fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// A document's analyses for the application: Section Analysis and its
/// clipped bodies, prepared off the UI thread. An extension trait
/// (mitcad#777), so that the api can live in a crate above the model.
pub trait AnalysisApi<K: Kernel> {
    /// A query prepared to be answered later without the document, on any
    /// thread (mitcad#438): `{"query": "section", ...}`, Section Analysis'
    /// area and length, as [`Document::query`] answers it now. What it
    /// holds of the bodies stays as it is when the document changes, and
    /// shares no sub-shape with them ([`Kernel::detach_all`]), so that
    /// nothing this thread writes into the bodies meanwhile is read there.
    fn prepare_query(&self, json: &str) -> Result<PreparedQuery<K>, ApiError>;

    /// Answers an analysis query (`properties`, `measure`, `interference`,
    /// `section`, `compare_step`, `datums` or `recompute_times`) as pretty
    /// JSON or as text (`mitcad-cli`; the slowest features of a recompute
    /// first).
    fn analysis(&self, json: &str, as_json: bool) -> Result<String, ApiError>;

    /// A shape for display: a datum, a section, a clipped body or the
    /// overlap of two bodies (see `reference/assemblies.md`). None when there is none
    /// (an empty section or no overlap).
    fn analysis_shape(&self, json: &str) -> Result<Option<K::Shape>, ApiError>;

    /// The `clip` shapes of [`Document::analysis_shape`] for several bodies
    /// at one plane, worked out together (the OCCT kernel clips them on
    /// all cores, mitcad#438): one result per body, in the request's order,
    /// each with the error `clip` would give it (see `reference/construction-measure.md`).
    fn analysis_clips(&self, json: &str) -> Result<Vec<Result<K::Shape, ApiError>>, ApiError>;

    /// [`Document::analysis_clips`] prepared to be worked out later without
    /// the document, on any thread (Section Analysis off the UI thread,
    /// mitcad#438): each body detached ([`Kernel::detach_all`]: a copy that
    /// shares no sub-shape with it, or the body itself when the plane
    /// passes it, its clip then told from its kept box), with the plane in
    /// its coordinates, or the error its clip gives. What it holds stays as
    /// it is when the document changes, and nothing this thread writes into
    /// the bodies meanwhile (the view's meshes, a model job's) is read
    /// there. A body the plane cuts comes back as what is left of its copy
    /// (the copy itself when the clip leaves it whole after all).
    fn prepare_clips(&self, json: &str) -> Result<PreparedClips<K>, ApiError>;
}

impl<K: Kernel> AnalysisApi<K> for Document<K> {
    fn prepare_query(&self, json: &str) -> Result<PreparedQuery<K>, ApiError> {
        let PreparableQuery::Section(query) = parse(read_json(json)?, "prepared query")?;
        Ok(PreparedQuery(self.prepare_section(&query, true)?))
    }

    fn analysis(&self, json: &str, as_json: bool) -> Result<String, ApiError> {
        let value = read_json(json)?;
        if as_json {
            let result: Value = serde_json::from_str(&self.query(json)?).expect("valid JSON");
            return Ok(serde_json::to_string_pretty(&result).expect("serializes") + "\n");
        }
        let query: TextQuery = parse(value, "analysis query")?;
        let mut text = String::new();
        match query {
            TextQuery::Properties(q) => {
                let result = self.properties_json(&q)?;
                for body in result["bodies"].as_array().into_iter().flatten() {
                    properties_text(&mut text, body);
                }
                // Components' and occurrences' mass overrides (mitcad#5822),
                // each once for the bodies it stands for.
                for group in result["overrides"].as_array().into_iter().flatten() {
                    let _ = writeln!(
                        text,
                        "Mass override of {} for {} placed bodies: mass {:.6} kg, center of mass {}",
                        group["target"]["name"].as_str().unwrap_or_default(),
                        group["bodies"].as_u64().unwrap_or(0),
                        group["mass"].as_f64().unwrap_or(0.0),
                        if group["center_of_mass"].is_array() {
                            point(vec3(&group["center_of_mass"]))
                        } else {
                            "unavailable".to_owned()
                        }
                    );
                }
                let total = &result["total"];
                extent_text(&mut text, "Total ", total);
                match total["mass"].as_f64() {
                    Some(mass) => {
                        let _ = writeln!(
                            text,
                            "Total: mass {:.6} kg, volume {:.3} mm3, center of mass {}",
                            mass,
                            total["volume"].as_f64().unwrap_or(0.0),
                            if total["center_of_mass"].is_array() {
                                point(vec3(&total["center_of_mass"]))
                            } else {
                                "unavailable".to_owned()
                            }
                        );
                    }
                    // Bodies without a material (mitcad#1817): no mass.
                    None => {
                        let _ = writeln!(
                            text,
                            "Total: volume {:.3} mm3, no mass: {} without a material",
                            total["volume"].as_f64().unwrap_or(0.0),
                            total["no_material"].as_u64().unwrap_or(0)
                        );
                    }
                }
            }
            TextQuery::Measure(q) => {
                let result = self.measure_json(&q)?;
                measurement_text(&mut text, &q.a.describe(), &result["a"]);
                if let Some(b) = &q.b {
                    measurement_text(&mut text, &b.describe(), &result["b"]);
                    let between = &result["between"];
                    let main = between["main"].as_str().unwrap_or("distance");
                    let distance = between[main].as_f64().unwrap_or(0.0);
                    let minimum = between["distance"].as_f64().unwrap_or(0.0);
                    let points = &between["main_points"];
                    let _ = writeln!(
                        text,
                        "Distance: {:.6} mm (main: {}), from {} to {}{}",
                        distance,
                        main,
                        point(vec3(&points[0])),
                        point(vec3(&points[1])),
                        if between["inside"] == json!(true) {
                            " (inside)"
                        } else {
                            ""
                        }
                    );
                    if main == "offset" && (minimum - distance).abs() > 1e-6 {
                        let _ = writeln!(
                            text,
                            "Minimum distance: {:.6} mm, from {} to {}",
                            minimum,
                            point(vec3(&between["on_a"])),
                            point(vec3(&between["on_b"]))
                        );
                    }
                    if let Some(angle) = between["angle"].as_f64() {
                        let _ = writeln!(text, "Angle: {:.6}°", angle.to_degrees());
                    }
                    if let Some(offset) = between["offset"].as_f64() {
                        let _ = writeln!(text, "Offset: {offset:.6} mm");
                    }
                    if let Some(d) = between["axis_distance"].as_f64() {
                        let _ = writeln!(
                            text,
                            "Axis distance: {d:.6} mm, from {} to {}",
                            point(vec3(&between["axis_points"][0])),
                            point(vec3(&between["axis_points"][1]))
                        );
                    }
                    if let Some(d) = between["center_distance"].as_f64() {
                        let _ = writeln!(text, "Center distance: {d:.6} mm");
                    }
                    if let Some(d) = between["max_distance"].as_f64() {
                        let _ = writeln!(
                            text,
                            "Maximum distance: {d:.6} mm, from {} to {}",
                            point(vec3(&between["max_points"][0])),
                            point(vec3(&between["max_points"][1]))
                        );
                    }
                }
            }
            TextQuery::Interference(q) => {
                let result = self.interference_json(&q)?;
                // Over a motion (mitcad#7238).
                if result["motion"].is_object() {
                    text.push_str(&motion_text(&result, interference_side));
                    return Ok(text);
                }
                let pairs = result["pairs"].as_array().cloned().unwrap_or_default();
                // Threaded joints apart (mitcad#6575).
                let (joints, pairs): (Vec<Value>, Vec<Value>) =
                    pairs.into_iter().partition(|pair| pair["kind"] == "thread");
                let _ = writeln!(text, "Interferences: {}", pairs.len());
                for pair in pairs {
                    let volume = pair["remaining_volume"]
                        .as_f64()
                        .or_else(|| pair["volume"].as_f64());
                    let _ = writeln!(
                        text,
                        "  {} and {}: {:.3} mm3",
                        interference_side(&pair, 0),
                        interference_side(&pair, 1),
                        volume.unwrap_or(0.0)
                    );
                    for line in thread_lines(&pair).into_iter().chain(grown_line(&pair)) {
                        let _ = writeln!(text, "    {line}");
                    }
                }
                // The overlaps that are meant, never left out (mitcad#7242).
                if let Some(accepted) = result["accepted"].as_array() {
                    for line in accepted_lines(accepted, interference_side) {
                        let _ = writeln!(text, "{line}");
                    }
                }
                if !joints.is_empty() {
                    let _ = writeln!(text, "Threaded joints: {}", joints.len());
                    for pair in joints {
                        let _ = writeln!(
                            text,
                            "  {} and {}",
                            interference_side(&pair, 0),
                            interference_side(&pair, 1)
                        );
                        for line in thread_lines(&pair) {
                            let _ = writeln!(text, "    {line}");
                        }
                    }
                }
                if let Some(warning) = result["warning"].as_str() {
                    let _ = writeln!(text, "Warning: {warning}");
                }
            }
            TextQuery::Section(q) => {
                let result = self.section_json(&q)?;
                for body in result["bodies"].as_array().into_iter().flatten() {
                    let _ = writeln!(
                        text,
                        "{} ({}): {} faces, area {:.3} mm2, {} edges, length {:.3} mm",
                        body["name"].as_str().unwrap_or_default(),
                        body["uid"].as_str().unwrap_or_default(),
                        body["faces"],
                        body["area"].as_f64().unwrap_or(0.0),
                        body["edges"],
                        body["length"].as_f64().unwrap_or(0.0)
                    );
                }
                // A plane past every body (mitcad#824).
                let count = |key: &str| result[key].as_u64().unwrap_or(0);
                if count("cut") == 0 && count("kept") + count("removed") > 0 {
                    let _ = writeln!(
                        text,
                        "The plane cuts no body: {} kept whole, {} removed whole",
                        count("kept"),
                        count("removed")
                    );
                }
            }
            TextQuery::CompareStep(q) => {
                let result = self.compare_step_json(&q)?;
                comparison_text(&mut text, &result);
            }
            TextQuery::Datums(q) => {
                for datum in self.datums_json(&q).as_array().into_iter().flatten() {
                    datum_text(&mut text, datum);
                }
            }
            TextQuery::RecomputeTimes => {
                let result = self.recompute_times_json();
                let ms = |v: &Value| v["ms"].as_f64().unwrap_or(0.0);
                let mut features = result["features"].as_array().cloned().unwrap_or_default();
                let _ = writeln!(
                    text,
                    "Recompute: {} features in {:.1} ms",
                    features.len(),
                    ms(&result)
                );
                features.sort_by(|a, b| ms(b).total_cmp(&ms(a)));
                for feature in features.iter().take(SLOWEST) {
                    let _ = writeln!(
                        text,
                        "  {} {} ({}): {:.1} ms",
                        feature["uid"].as_str().unwrap_or_default(),
                        feature["name"].as_str().unwrap_or_default(),
                        feature["type"].as_str().unwrap_or_default(),
                        ms(feature)
                    );
                }
            }
        }
        Ok(text)
    }

    fn analysis_shape(&self, json: &str) -> Result<Option<K::Shape>, ApiError> {
        let value = read_json(json)?;
        // A BUILD part before it is placed (mitcad#375).
        if value.get("shape").and_then(Value::as_str) == Some("build_preview")
            && let Value::Object(fields) = value
        {
            return self.build_preview_shape(fields);
        }
        // A part placed by a mount frame before it is (mitcad#525).
        if value.get("shape").and_then(Value::as_str) == Some("mount_preview")
            && let Value::Object(mut fields) = value
        {
            fields.remove("shape");
            return self.mount_preview_shape(fields);
        }
        let request: ShapeRequest = parse(value, "shape request")?;
        let kernel = self.kernel();
        match request {
            ShapeRequest::Datum { uid, size } => {
                let (_, name, datum) = self.datum_by_id(&uid)?;
                if !(size > 0.0 && size.is_finite()) {
                    return Err(ApiError(format!(
                        "the size must be greater than zero, got {size}"
                    )));
                }
                kernel
                    .datum_shape(&datum, size)
                    .map(Some)
                    .map_err(kernel_error(&name))
            }
            ShapeRequest::Section {
                plane,
                body,
                occurrence,
                curves,
            } => {
                let plane = self.analysis_body_plane(&plane, body, occurrence.as_ref())?;
                let section = kernel
                    .section(self.require_body(body)?, &plane)
                    .map_err(kernel_error("section"))?;
                let count = if curves {
                    section.edge_count
                } else {
                    section.face_count
                };
                Ok((count > 0).then_some(if curves {
                    section.curves
                } else {
                    section.faces
                }))
            }
            ShapeRequest::Clip {
                plane,
                body,
                occurrence,
            } => {
                let plane = self.analysis_body_plane(&plane, body, occurrence.as_ref())?;
                kernel
                    .clip(self.require_body(body)?, &plane)
                    .map(Some)
                    .map_err(kernel_error("section"))
            }
            ShapeRequest::Interference {
                a,
                b,
                threads,
                motion,
                at,
            } => {
                let mut checked = [self.placed_target(&a)?, self.placed_target(&b)?];
                if let Some(motion) = &motion {
                    place_along(self, motion, at, &mut checked)?;
                }
                let mut moved = Vec::new();
                let shapes = placed_shapes(kernel, &checked, &mut moved)?;
                let found = kernel
                    .interferences(&shapes, min_volume())
                    .map_err(kernel_error("interference"))?;
                let Some(overlap) = found.into_iter().next() else {
                    return Ok(None);
                };
                let overlap = if threads {
                    let known = self.mating_threads_on(&checked.iter().map(|c| c.uid).collect());
                    let placed = placements(&checked);
                    let pair = [0, 1].map(|i| JointSide::new(&known, checked[i].uid, &placed[i]));
                    joint_of(kernel, &overlap, &pair, min_volume())
                        .left
                        .unwrap_or(overlap.shape)
                } else {
                    overlap.shape
                };
                // Found where both are made: moved into the design.
                let placed = checked[0].placed;
                if moved.iter().all(Option::is_none) && !placed.is_identity() {
                    return kernel
                        .transform_shape(&overlap, &placed, None)
                        .map(Some)
                        .map_err(kernel_error("interference"));
                }
                Ok(Some(overlap))
            }
            ShapeRequest::FlatPattern { body } => Ok(self.flat_pattern_shape(body)),
        }
    }

    fn analysis_clips(&self, json: &str) -> Result<Vec<Result<K::Shape, ApiError>>, ApiError> {
        Ok(self.clip_inputs(json, false)?.run(self.kernel()))
    }

    fn prepare_clips(&self, json: &str) -> Result<PreparedClips<K>, ApiError> {
        self.clip_inputs(json, true)
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait AnalysisOps<K: Kernel> {
    fn datums_json(&self, query: &DatumsQuery) -> Value;

    fn datum_json(&self, query: &DatumQuery) -> Result<Value, ApiError>;

    fn properties_json(&self, query: &PropertiesQuery) -> Result<Value, ApiError>;

    /// What places a pick's component in the design (its occurrence's
    /// transform; none in the root): what an annotation keeps in the pick's
    /// own coordinates follows it with this (mitcad#702).
    fn pick_transform(&self, pick: &MeasurePick) -> Result<Transform, ApiError>;

    /// `pick` by the names its body has now, where it names the wall of a
    /// hole cut into a sheet, or its rim, by the cut's own name and the sheet
    /// was built again since, or the other way (mitcad#7790).
    fn pick_named_now(&self, pick: &MeasurePick) -> MeasurePick;

    /// What a measurement object's picks give at the marker (mitcad#649,
    /// `measurements.rs`): placed in the design as the `measure` query
    /// places them, the first measured alone when there is no second (its
    /// circle), else their separation, and each pick's plane, axis, line or
    /// point. Measured once, then taken from the [`MeasureCache`] while what
    /// they are measured from is the same (mitcad#716).
    fn measure_picks(
        &self,
        a: &MeasurePick,
        b: Option<&MeasurePick>,
    ) -> Result<MeasuredPicks, ApiError>;

    /// The point of a body's face, edge or whole body picked nearest `to`
    /// (mitcad#6677), both in the design's coordinates: on the bounded
    /// geometry the pick names now ([`Kernel::nearest_point`]). None for
    /// other picks (a vertex, a datum, a sketch's geometry) and where the
    /// kernel finds none. Asked once, then kept ([`NearestCache`]).
    fn nearest_on_pick(&self, pick: &MeasurePick, to: Vec3) -> Option<Vec3>;

    /// The fingerprint of what a measurement object's picks are measured
    /// from (mitcad#716), found without the kernel: each pick as named, its
    /// body's shape version (the recompute cache's, which changes whenever
    /// the shape does), component and placement, or its datum as placed.
    /// Picks of the same key measure the same. Fails as measuring would
    /// when a pick's body or datum is not there.
    fn picks_key(&self, a: &MeasurePick, b: Option<&MeasurePick>) -> Result<u128, ApiError>;

    fn measure_json(&self, query: &MeasureQuery) -> Result<Value, ApiError>;

    fn interference_json(&self, query: &InterferenceQuery) -> Result<Value, ApiError>;

    fn section_json(&self, query: &SectionQuery) -> Result<Value, ApiError>;

    fn compare_step_json(&self, query: &CompareStepQuery) -> Result<Value, ApiError>;

    /// Body attributes in the `bodies` query, when they are not the default.
    fn add_body_attributes(&self, uid: BodyUid, value: &mut Value);

    /// What places a component's coordinates in the design (mitcad#1119: a
    /// comment's body or free point), as a pick's are placed: the
    /// occurrence given (which must place `owner`), else the owner's only
    /// placement; none in the root. `what` names it in an error.
    fn component_transform(
        &self,
        owner: Option<ComponentUid>,
        occurrence: Option<&OccurrencePath>,
        what: &str,
    ) -> Result<Transform, ApiError>;

    /// A body as a selection gives it (mitcad#1737, `assembly_path.rs`): a
    /// uid or name, or fields with an `occurrence` as `measure` takes
    /// them; its shape in its own coordinates and what places it in the
    /// design. A face, edge, vertex or datum is refused; `what` names the
    /// selection in the error.
    fn placed_body(&self, arg: &SelectionArg, what: &str)
    -> Result<PlacedBody<K::Shape>, ApiError>;

    /// The exact separation of two picks in the design's coordinates
    /// (mitcad#2519, `min_distance.rs`), as the `measure` query measures
    /// two selections: each placed by its occurrence, then
    /// [`Kernel::measure_between`]. Not kept: the caller keeps it by
    /// [`AnalysisOps::picks_key`].
    fn pick_separation(&self, a: &MeasurePick, b: &MeasurePick) -> Result<Separation, ApiError>;
}

/// A body placed in the design (mitcad#1737): [`AnalysisOps::placed_body`].
pub(super) struct PlacedBody<S> {
    pub(super) uid: BodyUid,
    pub(super) name: String,
    /// In the body's own coordinates.
    pub(super) shape: S,
    /// From the body's coordinates into the design's.
    pub(super) placed: Transform,
    /// The occurrence the selection gave, by ids.
    pub(super) occurrence: Option<OccurrencePath>,
}

impl<K: Kernel> AnalysisOps<K> for Document<K> {
    fn datums_json(&self, query: &DatumsQuery) -> Value {
        let mut datums = Vec::new();
        if query.origin {
            for origin in OriginDatum::ALL {
                let mut value = datum_json(&origin.datum());
                value["uid"] = json!(origin.id());
                value["name"] = json!(origin.display_name());
                datums.push(value);
            }
        }
        for view in self.datums() {
            let mut value = datum_json(&view.datum);
            value["uid"] = json!(view.uid);
            value["name"] = json!(view.name);
            // Drawn at the size its resize handles set (mitcad#1748), else
            // over what it is made from (mitcad#1827).
            if let Some(size) = self.datum_display_size(view.uid) {
                value["display_size"] = json!(size);
            }
            if let Some(offset) = self.datum_display_offset(view.uid) {
                value["display_offset"] = json!(offset);
            }
            if let Some((drawn, source)) = self.datum_drawn(view.uid) {
                value["drawn"] = drawn_json(&drawn, source);
            }
            // Drawn at a size on the screen (Keep Screen Size, mitcad#4634).
            if self.datum_screen_size(view.uid) {
                value["screen_size"] = json!(true);
            }
            if let Some(folder) = super::components::feature_folder(self, view.uid) {
                value["folder"] = json!(folder);
            }
            datums.push(value);
        }
        Value::Array(datums)
    }

    fn datum_json(&self, query: &DatumQuery) -> Result<Value, ApiError> {
        let (uid, name, datum) = self.datum_by_id(&query.uid)?;
        let mut value = datum_json(&datum);
        if let Ok(feature) = uid.parse::<FeatureUid>() {
            if let Some(size) = self.datum_display_size(feature) {
                value["display_size"] = json!(size);
            }
            if let Some(offset) = self.datum_display_offset(feature) {
                value["display_offset"] = json!(offset);
            }
            if let Some((drawn, source)) = self.datum_drawn(feature) {
                value["drawn"] = drawn_json(&drawn, source);
            }
            if self.datum_screen_size(feature) {
                value["screen_size"] = json!(true);
            }
            if let Some(folder) = super::components::feature_folder(self, feature) {
                value["folder"] = json!(folder);
            }
        }
        value["uid"] = json!(uid);
        value["name"] = json!(name);
        Ok(value)
    }

    fn properties_json(&self, query: &PropertiesQuery) -> Result<Value, ApiError> {
        if let Some(density) = query.density.filter(|d| !(*d > 0.0 && d.is_finite())) {
            return Err(ApiError(format!(
                "the density must be greater than zero, got {density}"
            )));
        }
        // The materials' properties in the design's units (mitcad#1213).
        let temperature = super::materials::temperature_of(query.temperature.as_deref())?;
        let system = super::materials::MaterialsOps::material_system(self);
        let mut bodies = Vec::new();
        // The placements the totals count, resolved with the mass
        // overrides once all are known (mitcad#5822); the geometry's
        // volume and area, which no override changes.
        let mut counted: Vec<Counted<'_, K::Shape>> = Vec::new();
        let (mut volume, mut area) = (0.0, 0.0);
        // One entry per placement of a body, its properties, box and
        // material where the occurrence places it (mitcad#1095, #1110).
        let scope = self.properties_scope(&query.bodies, &query.components)?;
        let mut computed = PlacedProperties::new(self);
        let mut extent = Extent::default();
        let identities = BodyIdentities::new(self);
        let own = [Placement::OWN];
        let mut placed_shapes = Vec::new();
        for (view, placements) in &scope.bodies {
            let placements = if placements.is_empty() {
                &own[..]
            } else {
                placements.as_slice()
            };
            placed_shapes.extend(placements.iter().map(|p| (view.shape, p.transform)));
        }
        measure_ahead(self, &placed_shapes, true)?;
        for (BodyView { uid, name, shape }, placements) in &scope.bodies {
            let (uid, name, shape) = (*uid, name.as_str(), *shape);
            let placements = if placements.is_empty() {
                &own[..]
            } else {
                placements.as_slice()
            };
            let counts = self.body_counts(shape, name)?;
            for placement in placements {
                // Its own material, else the nearest component default up
                // its occurrence path (mitcad#640); `density` stands for
                // the default. A body with neither has no material, so no
                // density and no mass (mitcad#1817): never steel unasked.
                let (made_of, source) = self.body_material(uid, placement.material_path());
                let (material, density) = match query.densities.get(&uid) {
                    Some(density) if *density > 0.0 && density.is_finite() => {
                        (Value::Null, Some(*density))
                    }
                    Some(density) => {
                        return Err(ApiError(format!(
                            "the density of {uid} must be greater than zero, got {density}"
                        )));
                    }
                    None => match (source, query.density) {
                        (mitcad_model::MaterialSource::Default, Some(density)) => {
                            (Value::Null, Some(density))
                        }
                        (mitcad_model::MaterialSource::Default, None) => (Value::Null, None),
                        _ => (json!(made_of.id), Some(made_of.density)),
                    },
                };
                // Its volume, area and center (of its volume) at any one
                // density.
                let properties =
                    computed.at(uid, shape, name, density.unwrap_or(1.0), placement)?;
                let mut value = properties_json(&properties);
                value["uid"] = json!(uid);
                value["name"] = json!(name);
                if !placement.path_name.is_empty() {
                    value["occurrence"] = json!(placement.path_name);
                }
                // None set anywhere: `no_material`, no density and no mass
                // (mitcad#1816's flag, mitcad#1817's rule: never a default
                // standing in).
                value["material"] = material;
                match density {
                    Some(density) => value["density"] = json!(density),
                    None => {
                        value["no_material"] = json!(true);
                        if let Some(fields) = value.as_object_mut() {
                            for key in ["mass", "inertia", "principal_moments"] {
                                fields.remove(key);
                            }
                        }
                    }
                }
                identities.write(self, uid, placement, &mut value);
                if !value["material"].is_null() {
                    // Its name as the materials list shows it (a library
                    // part's `Spruce`, mitcad#1817).
                    value["material_name"] = json!(made_of.name);
                    value["material_properties"] = json!(super::materials::material_property_rows(
                        made_of,
                        system,
                        temperature
                    ));
                    // The same rows in each unit system, so the window's
                    // unit choice only changes what it shows (mitcad#2905).
                    let mut by_units = serde_json::Map::new();
                    for each in [
                        mitcad_model::material_units::UnitSystem::Metric,
                        mitcad_model::material_units::UnitSystem::Imperial,
                    ] {
                        by_units.insert(
                            each.id().to_owned(),
                            json!(super::materials::material_property_rows(
                                made_of,
                                each,
                                temperature
                            )),
                        );
                    }
                    value["material_properties_by_units"] = Value::Object(by_units);
                }
                let placed = Extent {
                    bbox: self.placed_extent(shape, &placement.transform, name)?,
                    counts,
                };
                placed.write(&mut value);
                extent.add(&placed);
                bodies.push(value);
                volume += properties.volume;
                area += properties.area;
                counted.push(Counted {
                    uid,
                    shape,
                    name,
                    placement,
                    density,
                });
            }
        }
        // Mass overrides (mitcad#5822): a body's own replaces its mass,
        // center and inertia; a component's or an occurrence's stands for
        // the bodies it covers once, in `overrides`.
        let resolution = resolve_masses(self, &mut computed, &counted)?;
        for (i, row) in resolution.rows.iter().enumerate() {
            let value = &mut bodies[i];
            if let Some((applied, resolved)) = &row.own {
                let mut calculated = json!({"center_of_mass": value["center_of_mass"]});
                for key in ["mass", "inertia"] {
                    if let Some(found) = value.get(key) {
                        calculated[key] = found.clone();
                    }
                }
                let p = &resolved.properties;
                value["mass"] = json!(p.mass);
                if resolved.center_known {
                    value["center_of_mass"] = json!(p.center_of_mass);
                }
                if resolved.inertia_known {
                    value["inertia"] = json!(p.inertia);
                    value["principal_moments"] = json!(p.principal_moments);
                    value["principal_axes"] = json!(p.principal_axes);
                } else if let Some(fields) = value.as_object_mut() {
                    for key in ["inertia", "principal_moments", "principal_axes"] {
                        fields.remove(key);
                    }
                }
                value["calculated"] = calculated;
                value["mass_override"] = mass_override_json(self, applied, resolved);
                if let Some(fields) = value.as_object_mut() {
                    fields.remove("no_material");
                }
            }
            if let Some(group) = row.covered_by {
                value["covered_by"] = json!(group);
            }
            if let Some(mass) = resolution.counted_mass(i) {
                value["counted_mass"] = json!(mass);
            }
        }
        let overrides: Vec<Value> = resolution
            .groups
            .iter()
            .map(|group| {
                let p = &group.resolved.properties;
                let mut value = mass_override_json(self, &group.applied, &group.resolved);
                value["path"] = json!(OccurrencePath(group.prefix.clone()).to_string());
                value["occurrence"] = json!(self.assembly().path_name(&group.prefix));
                value["bodies"] = json!(group.rows.len());
                value["mass"] = json!(p.mass);
                if group.resolved.center_known {
                    value["center_of_mass"] = json!(p.center_of_mass);
                }
                if group.resolved.inertia_known {
                    value["inertia"] = json!(p.inertia);
                    value["principal_moments"] = json!(p.principal_moments);
                    value["principal_axes"] = json!(p.principal_axes);
                }
                if let Some(c) = &group.calculated {
                    value["calculated"] = json!({"mass": c.mass,
                        "center_of_mass": c.center_of_mass, "inertia": c.inertia});
                }
                value
            })
            .collect();
        let totals = resolution.totals();
        let total = analysis::combine(&totals.parts);
        let mut result = json!({
            "bodies": bodies,
            "total": {"volume": volume, "area": area, "mass": total.mass,
                      "center_of_mass": total.center_of_mass, "inertia": total.inertia},
            // The design's unit system: what the window shows by default
            // (mitcad#2905).
            "units": system.id(),
        });
        // The design's decimals of masses, areas and volumes (mitcad#3189),
        // when not the automatic ones.
        if let Some(decimals) = self.physical_decimals() {
            result["decimals"] = json!(decimals);
        }
        // Its Thousands separator of property values (mitcad#4791), when
        // on: the window's check box shows it.
        if self.thousands_separator() {
            result["thousands_separator"] = json!(true);
        }
        extent.write(&mut result["total"]);
        // Bodies without a material (mitcad#1817): the total has no mass,
        // and so no center of mass or inertia, but how many they are; and
        // the mass and center of what has a mass (`known_mass`,
        // `known_center_of_mass`, mitcad#5822: the window's summary).
        if totals.without_material > 0 {
            if let Some(fields) = result["total"].as_object_mut() {
                for key in ["mass", "inertia", "center_of_mass"] {
                    fields.remove(key);
                }
            }
            result["total"]["no_material"] = json!(totals.without_material);
            if !totals.parts.is_empty() {
                result["total"]["known_mass"] = json!(total.mass);
                if totals.center_unknown == 0 {
                    result["total"]["known_center_of_mass"] = json!(total.center_of_mass);
                }
            }
        }
        // An override whose center or inertia could not be had (mitcad#5822):
        // none of the total either, never an invented one.
        let mut unavailable = Vec::new();
        if totals.center_unknown > 0 {
            unavailable.extend(["center", "inertia"]);
        } else if totals.inertia_unknown > 0 {
            unavailable.push("inertia");
        }
        if !unavailable.is_empty() {
            if let Some(fields) = result["total"].as_object_mut() {
                for key in &unavailable {
                    fields.remove(if *key == "center" {
                        "center_of_mass"
                    } else {
                        "inertia"
                    });
                }
            }
            result["total"]["unavailable"] = json!(unavailable);
        }
        if totals.overridden > 0 {
            result["total"]["overridden"] = json!(totals.overridden);
        }
        if !overrides.is_empty() {
            result["overrides"] = Value::Array(overrides);
        }
        if !scope.components.is_empty() {
            result["components"] = Value::Array(scope.components);
        }
        self.tell_left_out(&scope.left_out, &mut result);
        Ok(result)
    }

    fn pick_transform(&self, pick: &MeasurePick) -> Result<Transform, ApiError> {
        let owner = match (&pick.datum, pick.body) {
            (Some(id), None) => id
                .parse::<FeatureUid>()
                .ok()
                .and_then(|uid| self.feature(uid))
                .map(|entry| entry.component),
            (None, Some(body)) => self.body_component(body),
            // A sketch's curve or point (mitcad#5780): its sketch's.
            _ => pick
                .sketch
                .and_then(|uid| self.feature(uid))
                .map(|entry| entry.component),
        };
        self.selection_transform(owner, pick.occurrence.as_ref(), "the pick")
    }

    fn pick_named_now(&self, pick: &MeasurePick) -> MeasurePick {
        let mut pick = pick.clone();
        let Some(body) = pick.body else {
            return pick;
        };
        let face = pick.face.clone().map(TopoName::Face);
        if let Some(TopoName::Face(face)) = face.and_then(|name| self.named_now(body, &name)) {
            pick.face = Some(face);
        }
        let edge = pick.edge.clone().map(TopoName::Edge);
        if let Some(TopoName::Edge(edge)) = edge.and_then(|name| self.named_now(body, &name)) {
            pick.edge = Some(edge);
        }
        let vertex = pick.vertex.clone().map(TopoName::Vertex);
        if let Some(TopoName::Vertex(vertex)) = vertex.and_then(|name| self.named_now(body, &name))
        {
            pick.vertex = Some(vertex);
        }
        pick
    }

    fn measure_picks(
        &self,
        a: &MeasurePick,
        b: Option<&MeasurePick>,
    ) -> Result<MeasuredPicks, ApiError> {
        let key = self.picks_key(a, b)?;
        if let Some(found) = self.side_cache::<MeasureCache>().found(key) {
            return Ok(found);
        }
        let found = self.measure_picks_now(a, b)?;
        self.side_cache::<MeasureCache>().keep(key, found.clone());
        Ok(found)
    }

    fn nearest_on_pick(&self, pick: &MeasurePick, to: Vec3) -> Option<Vec3> {
        if pick.body.is_none() || pick.vertex.is_some() {
            return None;
        }
        let mut fp = Fingerprint::new("nearest-on-pick-v1");
        fp.u128(self.picks_key(pick, None).ok()?);
        for c in to {
            fp.f64(c);
        }
        let key = fp.finish();
        let cache = self.side_cache::<NearestCache>();
        if let Some(found) = cache.found(key) {
            return found;
        }
        let point = self.nearest_on_pick_now(pick, to);
        cache.keep(
            key,
            point,
            CACHED_MEASURES.max(self.annotations().len() + 1),
        );
        point
    }

    fn picks_key(&self, a: &MeasurePick, b: Option<&MeasurePick>) -> Result<u128, ApiError> {
        let mut fp = Fingerprint::new("measured-picks-v1");
        self.pick_key(&mut fp, a)?;
        fp.bool(b.is_some());
        if let Some(b) = b {
            self.pick_key(&mut fp, b)?;
        }
        Ok(fp.finish())
    }

    fn measure_json(&self, query: &MeasureQuery) -> Result<Value, ApiError> {
        let kernel = self.kernel();
        // Where an explode view shows the picks (mitcad#2328).
        let explode = query
            .explode
            .as_ref()
            .map(|shown| self.explode_state(&shown.name, shown.time))
            .transpose()
            .map_err(|e| ApiError(e.to_string()))?;
        let resolve = |arg: &SelectionArg| -> Result<Resolved<K::Shape>, ApiError> {
            let resolved = self.resolve_selection(arg)?;
            match &explode {
                Some(explode) => self.shown_by(resolved, arg, explode),
                None => Ok(resolved),
            }
        };
        // In a model job (the selection card's reads, a live MCP query) the
        // job's Cancel stops the measuring (mitcad#7910: a body's area and
        // volume can take seconds); for tests the job's delay
        // (RecomputeMonitor::set_test_delay) makes it that much longer.
        if let Some(monitor) = self.monitor() {
            monitor.test_pause();
            if monitor.is_cancelled() {
                return Err(ModelError::Cancelled.into());
            }
        }
        let measured = |resolved: &Resolved<K::Shape>, arg: &SelectionArg| {
            measured_in_job(self, || measure_resolved(kernel, resolved, &arg.describe()))
        };
        let a = resolve(&query.a)?;
        let mut value = json!({
            "a": measurement_json(&measured(&a, &query.a)?),
        });
        add_axis_json(&mut value["a"], a.element.as_ref());
        add_torus_json(&mut value["a"], torus_of(kernel, &a));
        add_plane_json(&mut value["a"], a.element.as_ref());
        add_line_json(&mut value["a"], a.element.as_ref());
        add_occurrence_json(&mut value["a"], a.occurrence.as_ref());
        add_click_json(&mut value["a"], query.a_at, &a.placed);
        if let Some(flat) = flat_pattern_boundary_json(self, &query.a) {
            value["a"]["flat_pattern"] = flat;
        }
        if let Some(b_input) = &query.b {
            let b = resolve(b_input)?;
            value["b"] = measurement_json(&measured(&b, b_input)?);
            add_axis_json(&mut value["b"], b.element.as_ref());
            add_torus_json(&mut value["b"], torus_of(kernel, &b));
            add_plane_json(&mut value["b"], b.element.as_ref());
            add_line_json(&mut value["b"], b.element.as_ref());
            add_occurrence_json(&mut value["b"], b.occurrence.as_ref());
            add_click_json(&mut value["b"], query.b_at, &b.placed);
            if let Some(flat) = flat_pattern_boundary_json(self, b_input) {
                value["b"]["flat_pattern"] = flat;
            }
            let (shape_a, shape_b, placed) = common_frame(kernel, &a, &b, "measure")?;
            let in_frame_a = Selection {
                shape: &shape_a,
                name: a.name.as_ref(),
            };
            let in_frame_b = Selection {
                shape: &shape_b,
                name: b.name.as_ref(),
            };
            let between = kernel
                .measure_between(&in_frame_a, &in_frame_b)
                .map_err(kernel_error("measure"))?;
            let between = moved_separation(between, &placed);
            value["between"] = separation_json(&between);
            value["between"]["main"] = json!("distance");
            value["between"]["main_points"] = json!([between.on_a, between.on_b]);
            if query.face_range {
                if value["a"]["kind"] != "face" || value["b"]["kind"] != "face" {
                    return Err(ApiError("face_range needs two faces".into()));
                }
                // A failure to compute the optional maximum must not discard
                // the exact minimum, nor return an old maximum to the caller.
                value["between"]["maximum_distance"] = json!(
                    kernel
                        .maximum_face_gap(&in_frame_a, &in_frame_b)
                        .ok()
                        .flatten()
                );
            }
            if let (Some(ea), Some(eb)) = (&a.element, &b.element) {
                // Two parallel planes (planar faces or datum planes): their
                // distance along the normal (mitcad#646).
                if let (Some(pa), Some(pb)) = (element_plane(ea), element_plane(eb))
                    && let Some((offset, points)) = plane_distance(&pa, &pb, &between)
                {
                    value["between"]["offset"] = json!(offset);
                    value["between"]["main"] = json!("offset");
                    value["between"]["main_points"] = json!(points);
                }
                // Axes, directions and normals (mitcad#647): the angle the
                // kernel has no answer for, and the axes' distances.
                let found = measure_axes::between(ea, eb, PARALLEL);
                if value["between"]["angle"].is_null()
                    && let Some(angle) = found.angle
                {
                    value["between"]["angle"] = json!(angle);
                }
                if let (Some(d), Some(points)) = (found.axis_distance, found.axis_points) {
                    value["between"]["axis_distance"] = json!(d);
                    value["between"]["axis_points"] = json!(points);
                }
                if let Some(d) = found.center_distance {
                    value["between"]["center_distance"] = json!(d);
                }
            }
            // Two round picks with parallel axes: their farthest points
            // across the axes (mitcad#5531), where both lie on the picks.
            if value["between"]["axis_distance"].is_number()
                && let Some(points) = farthest_on_picks(kernel, &a, &b)
            {
                value["between"]["max_distance"] =
                    json!(mitcad_vec3::distance(points[0], points[1]) + 0.0);
                value["between"]["max_points"] = json!(points);
            }
        }
        if query.face_range && query.b.is_none() {
            return Err(ApiError("face_range needs two faces".into()));
        }
        Ok(value)
    }

    fn interference_json(&self, query: &InterferenceQuery) -> Result<Value, ApiError> {
        // A kept check's bodies (mitcad#2664), or why they are not there.
        let kept: Vec<InterferenceTarget>;
        let mut recognise = true;
        let mut over = MotionAsk {
            motion: query
                .motion
                .as_ref()
                .map(|motion| checked_motion(self, motion))
                .transpose()?,
            clearance: query.clearance,
            steps: query.steps,
            time_limit: query.time_limit,
        };
        let targets: &[InterferenceTarget] = match &query.name {
            Some(name) => {
                if !query.bodies.is_empty() {
                    return Err(ApiError(
                        "give a kept interference check's name or the bodies, not both".to_owned(),
                    ));
                }
                let analysis = self
                    .analyses()
                    .iter()
                    .find(|a| &a.name == name)
                    .ok_or_else(|| ApiError(format!("there is no analysis {name}")))?;
                let mitcad_model::AnalysisDef::Interference(def) = &analysis.def else {
                    return Err(ApiError(format!("{name} is not an interference check")));
                };
                self.interference_check(def).map_err(ApiError)?;
                recognise = def.threads;
                if over.motion.is_none() {
                    over.motion.clone_from(&def.motion);
                    if def.motion.is_some() {
                        over.clearance.get_or_insert(def.clearance);
                    }
                }
                kept = def.bodies.iter().map(InterferenceTarget::from).collect();
                &kept
            }
            None => &query.bodies,
        };
        // Each body where the design places it (mitcad#2685): a component
        // placed twice is two bodies to check, also against each other.
        let bodies = self.interference_instances(targets)?;
        let recognise = query.threads.unwrap_or(recognise);
        if let Some(over) = over.checked()? {
            let targets = targets
                .iter()
                .map(|target| target.kept(self))
                .collect::<Result<_, _>>()?;
            return over_motion(self, &bodies, targets, recognise, query.min_volume, &over);
        }
        let mut moved = Vec::new();
        let shapes = placed_shapes(self.kernel(), &bodies, &mut moved)?;
        // In a model job (a live MCP query, mitcad#2540) the job's Cancel
        // stops the pairs' booleans and the query answers that it was
        // cancelled; for tests the job's delay
        // (RecomputeMonitor::set_test_delay) makes the check that much
        // longer, ending early on a cancel.
        let found = match self.monitor() {
            Some(monitor) => {
                monitor.test_pause();
                if monitor.is_cancelled() {
                    return Err(ModelError::Cancelled.into());
                }
                let found = self.kernel().interruptible(monitor, || {
                    self.kernel().interference_check(&shapes, query.min_volume)
                });
                if monitor.is_cancelled() {
                    return Err(ModelError::Cancelled.into());
                }
                found
            }
            None => self.kernel().interference_check(&shapes, query.min_volume),
        }
        .map_err(kernel_error("interference"))?;
        // The mating cosmetic threads of the pairs found (mitcad#6575).
        let involved = found
            .pairs
            .iter()
            .filter(|_| recognise)
            .flat_map(|pair| [bodies[pair.first].uid, bodies[pair.second].uid])
            .collect();
        let known = self.mating_threads_on(&involved);
        let placed = placements(&bodies);
        let joint = |pair: &analysis::Interference<K::Shape>| {
            let sides = [pair.first, pair.second]
                .map(|i| JointSide::new(&known, bodies[i].uid, &placed[i]));
            joint_of(self.kernel(), pair, &sides, query.min_volume)
        };
        let joints: Vec<Option<ThreadJoint<K::Shape>>> = {
            let all = || {
                found
                    .pairs
                    .iter()
                    .map(|pair| recognise.then(|| joint(pair)))
                    .collect()
            };
            match self.monitor() {
                Some(monitor) => {
                    let joints = self.kernel().interruptible(monitor, all);
                    if monitor.is_cancelled() {
                        return Err(ModelError::Cancelled.into());
                    }
                    joints
                }
                None => all(),
            }
        };
        // What of it the design accepts (mitcad#7242).
        let checked = Checked {
            bodies: &bodies,
            shapes: &shapes,
            placed: &placed,
            found: &found,
            joints: &joints,
            whole: targets.is_empty(),
        };
        let judgement = in_job(self, || Judgement::of(self, &checked))?;
        let pair_of =
            |first: usize, second: usize| pair_json(self, &bodies[first], &bodies[second]);
        let mut pairs: Vec<Value> = Vec::new();
        let mut taken: Vec<(usize, Value)> = Vec::new();
        for (at, (i, joint)) in found.pairs.iter().zip(&joints).enumerate() {
            let mut pair = pair_of(i.first, i.second);
            pair["volume"] = json!(i.volume);
            if let Some(joint) = joint {
                joint.write(&mut pair);
            }
            if judgement.write(self, at, &mut pair) {
                taken.push((at, pair));
            } else {
                pairs.push(pair);
            }
        }
        let mut answer = json!({"bodies": bodies.len(), "pairs": pairs});
        let accepted = judgement.rows(self, &checked, taken, pair_of);
        if !accepted.is_empty() {
            answer["accepted"] = Value::Array(accepted);
        }
        // The pairs the check has no answer for (mitcad#6392): named beside
        // the others, never left out as if they were clear.
        let uncomputed: Vec<Value> = found
            .uncomputed
            .iter()
            .map(|&(first, second)| pair_of(first, second))
            .collect();
        let warnings: Vec<String> = uncomputed_warning(&uncomputed)
            .into_iter()
            .chain(interference_warning(targets.is_empty(), bodies.len()))
            .collect();
        if !uncomputed.is_empty() {
            answer["uncomputed"] = Value::Array(uncomputed);
        }
        if !warnings.is_empty() {
            answer["warning"] = json!(warnings.join(" "));
        }
        Ok(answer)
    }

    fn section_json(&self, query: &SectionQuery) -> Result<Value, ApiError> {
        self.prepare_section(query, false)?.run(self.kernel())
    }

    fn compare_step_json(&self, query: &CompareStepQuery) -> Result<Value, ApiError> {
        // The bodies that an export of the design writes (mitcad#7196).
        let bodies = if query.bodies.is_empty() {
            self.physical_bodies()
        } else {
            self.chosen_bodies(&query.bodies)?
        };
        if bodies.is_empty() {
            return Err(ApiError("there are no bodies to compare".to_owned()));
        }
        let shapes: Vec<&K::Shape> = bodies.iter().map(|b| b.shape).collect();
        let mut options = CompareOptions::default();
        if let Some(samples) = query.samples {
            options.samples = samples;
        }
        if let Some(fuzzy) = query.fuzzy {
            options.fuzzy = fuzzy;
        }
        if let Some(above) = query.booleans_above {
            options.booleans_above = above;
        }
        options.step_body = match &query.step_body {
            None => None,
            Some(Value::String(name)) => Some(name.clone()),
            Some(Value::Number(index)) if index.is_u64() => Some(index.to_string()),
            Some(other) => {
                return Err(ApiError(format!(
                    "step_body is a body name or index, got {other}"
                )));
            }
        };
        let comparison = self
            .kernel()
            .compare_step(&shapes, &query.file, &options)
            .map_err(kernel_error(&query.file))?;
        let mut value = comparison_json(&comparison);
        value["bodies"] = json!(bodies.iter().map(|b| b.uid).collect::<Vec<_>>());
        if query.max_deviation.is_some() || query.max_relative.is_some() {
            let mut exceeded = Vec::new();
            let within = |limit: f64| comparison.max_deviation <= limit;
            if let Some(limit) = query.max_deviation.filter(|limit| !within(*limit)) {
                exceeded.push(format!(
                    "max deviation {} mm > {limit} mm",
                    comparison.max_deviation
                ));
            }
            if let Some(limit) = query.max_relative {
                match comparison.relative_difference {
                    Some(relative) if relative <= limit => {}
                    Some(relative) => {
                        exceeded.push(format!("relative difference {relative} > {limit}"))
                    }
                    None => exceeded.push("the volume difference failed".to_owned()),
                }
            }
            value["pass"] = json!(exceeded.is_empty());
            value["exceeded"] = json!(exceeded);
        }
        Ok(value)
    }

    fn add_body_attributes(&self, uid: BodyUid, value: &mut Value) {
        let attributes = self.body_attributes(uid);
        if !attributes.visible {
            value["visible"] = json!(false);
        }
        // Named by a text formula (mitcad#3861): the formula, and why the
        // name is not its value now (null when it is).
        if let Some(formula) = self.body_name_formula(uid) {
            value["name_formula"] = json!({"formula": formula.formula, "problem": formula.problem});
        }
        // Drawn see-through (mitcad#1093).
        if attributes.transparent {
            value["transparent"] = json!(true);
        }
        // The folder of the Bodies folder it is in (mitcad#1802).
        if let Some(folder) = &attributes.folder {
            value["folder"] = json!(folder);
        }
        // A new body made from another (a pattern's copy, a piece of a
        // split) without a material or appearance of its own shows its
        // source's (mitcad#3103), with the body it was made from.
        let holder = self.material_holder(uid);
        let material = attributes
            .material
            .clone()
            .or_else(|| holder.and_then(|holder| self.body_attributes(holder).material));
        if let Some(material) = material {
            value["material"] = json!(material);
        }
        let takes_material = attributes.material.is_none() && holder.is_some_and(|h| h != uid);
        let takes_look = attributes.appearance.is_none() && self.body_appearance(uid).is_some();
        if (takes_material || takes_look)
            && let Some(from) = self.made_from(uid)
        {
            value["made_from"] = json!(from);
        }
        // Whose material it shows when not its own, and what it takes once
        // its own is cleared (mitcad#3158: the Material tool's Default).
        if takes_material && let Some(holder) = holder {
            value["material_from"] = json!(holder);
        }
        if let Some(from) = self.made_from_material_holder(uid)
            && let Some(material) = self.body_attributes(from).material
        {
            value["default_material"] = json!(material);
            value["default_material_from"] = json!(from);
        }
        // The same of its appearance (the Appearance tool's Default).
        if let Some(from) = self.made_from_appearance_holder(uid) {
            if takes_look {
                value["appearance_from"] = json!(from);
            }
            value["default_appearance_from"] = json!(from);
        }
        if let Some(appearance) = self.body_appearance(uid) {
            value["appearance"] = json!(appearance);
            // Not its material's: set by hand (mitcad#640).
            if self.appearance_set_by_hand(uid) {
                value["appearance_set_by_hand"] = json!(true);
            }
        } else if let Some(look) = self.component_look(uid) {
            // Its component's, with the default material it is made of
            // (mitcad#6570): shown, not its own.
            value["component_appearance"] = json!(look);
        }
        // The way its wood grain runs when it is set: its own (mitcad#4366),
        // else its Build panel's (mitcad#2604); the views lay their wood
        // textures along it. `grain_own` when it is the body's own; a
        // Build panel's body says so, its Grain being set in the panel.
        if let Some(grain) = self.body_grain(uid) {
            value["grain"] = json!(grain);
        }
        if self.body_own_grain(uid).is_some() {
            value["grain_own"] = json!(true);
        }
        if self.is_build_panel_body(uid) {
            value["build_panel"] = json!(true);
        }
        // Faces with their own appearance (mitcad#53), with the faces each
        // finds at the marker; first the appearances that follow features'
        // faces (mitcad#5754), by their `feature` instead of a `face`.
        // Before all of them, the faces that show the appearance of a face
        // they came from (Combine's Keep Appearances, mitcad#5759), each
        // with `kept` and the body it came from: a face named twice takes
        // the later entry, and no face the others paint is among them.
        let faces = self.face_appearances(uid);
        let kept = self.kept_face_looks(uid);
        if !faces.is_empty() || !kept.is_empty() {
            value["face_appearances"] = json!(
                kept.into_iter()
                    .map(|k| {
                        json!({"face": k.face, "appearance": k.appearance, "faces": [k.face],
                               "kept": true, "from": k.from})
                    })
                    .chain(faces.into_iter().map(|f| {
                        let mut entry = match f.feature {
                            Some(feature) => json!({"feature": feature,
                                                    "appearance": f.appearance,
                                                    "faces": f.faces}),
                            None => json!({"face": f.face, "appearance": f.appearance,
                                           "faces": f.faces}),
                        };
                        // Its filament material (mitcad#5758), when it has
                        // one of its own.
                        if let Some(material) = f.material {
                            entry["filament_material"] = json!(material);
                        }
                        entry
                    }))
                    .collect::<Vec<_>>()
            );
        }
        // The print bed face (mitcad#731), with the faces it finds at the
        // marker or why it cannot lie on the bed.
        if let Some(bed) = self.print_bed_face_json(uid) {
            value["print_bed_face"] = bed;
        }
        // Its relief in the 3D print (mitcad#6169).
        if let Some(print) = super::print_appearances::body_json(self, uid) {
            value["print_appearance"] = print;
        }
        // The print orientation (mitcad#2910): that face, or a direction
        // down in the body's own coordinates.
        if let Some(orientation) = self.print_orientation_json(uid) {
            value["print_orientation"] = orientation;
        }
        // Bindings (mitcad#800): the expressions the values above follow,
        // the parameters they use, and why one gives no value.
        if attributes.has_bindings() {
            if let Some(text) = &attributes.appearance_expr {
                value["appearance_expr"] = json!(text);
            }
            if let Some(text) = &attributes.material_expr {
                value["material_expr"] = json!(text);
            }
            if let Some(text) = &attributes.visible_when {
                value["visible_when"] = json!(text);
            }
            if !attributes.face_appearance_exprs.is_empty() {
                value["face_appearance_exprs"] = json!(attributes.face_appearance_exprs);
            }
            value["dependencies"] = json!(self.state().body_binding_parameters(uid));
            let warnings = self.state().body_binding_warnings(uid);
            if !warnings.is_empty() {
                value["warnings"] = json!(warnings);
            }
        }
    }

    fn component_transform(
        &self,
        owner: Option<ComponentUid>,
        occurrence: Option<&OccurrencePath>,
        what: &str,
    ) -> Result<Transform, ApiError> {
        self.selection_transform(owner, occurrence, what)
    }

    fn placed_body(
        &self,
        arg: &SelectionArg,
        what: &str,
    ) -> Result<PlacedBody<K::Shape>, ApiError> {
        let fields = self.selection_fields(arg)?;
        let named = fields.face.is_some() || fields.edge.is_some() || fields.vertex.is_some();
        let Some(uid) = fields.body.filter(|_| !named && fields.datum.is_none()) else {
            return Err(ApiError(format!(
                "{what} must be a body (a uid or name, or {{\"body\", \"occurrence\"}}), got {}",
                arg.describe()
            )));
        };
        let resolved = self.resolve_selection(arg)?;
        Ok(PlacedBody {
            uid,
            name: self.body_name(uid),
            shape: resolved.shape,
            placed: resolved.placed,
            occurrence: resolved.occurrence,
        })
    }

    fn pick_separation(&self, a: &MeasurePick, b: &MeasurePick) -> Result<Separation, ApiError> {
        let ra = self.resolve_selection(&selection_arg(a))?;
        let rb = self.resolve_selection(&selection_arg(b))?;
        let kernel = self.kernel();
        let (shape_a, shape_b, placed) = common_frame(kernel, &ra, &rb, "minimum distance")?;
        let between = kernel
            .measure_between(
                &Selection {
                    shape: &shape_a,
                    name: ra.name.as_ref(),
                },
                &Selection {
                    shape: &shape_b,
                    name: rb.name.as_ref(),
                },
            )
            .map_err(kernel_error("minimum distance"))?;
        Ok(moved_separation(between, &placed))
    }
}

/// An occurrence path from the root by ids, names or both
/// ([`AnalysisLocal::occurrence_path`]), for the commands of the direction of
/// gravity (mitcad#1713).
pub(crate) fn occurrence_path_of<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<OccurrencePath, ApiError> {
    doc.occurrence_path(text)
}

/// The placements an `interference` target takes in
/// ([`AnalysisLocal::interference_instances`]), for accepted overlaps
/// (mitcad#7242).
pub(super) fn instances_of<'a, K: Kernel>(
    doc: &'a Document<K>,
    target: &InterferenceTarget,
) -> Result<Vec<CheckedInstance<'a, K::Shape>>, ApiError> {
    doc.interference_instances(std::slice::from_ref(target))
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait AnalysisLocal<K: Kernel> {
    /// The datum of a construction feature (`F3`) or an origin datum (`xy`).
    fn datum_by_id(&self, id: &str) -> Result<(String, String, Datum), ApiError>;

    /// The bodies asked for, or all at the marker; each must exist there.
    fn chosen_bodies(&self, uids: &[BodyUid]) -> Result<Vec<BodyView<'_, K::Shape>>, ApiError>;

    /// What an `interference` check checks (mitcad#2685): each body where
    /// the design places it, in the order given; every body's placements
    /// at the marker when none is given. A uid takes in every placement of
    /// the body (the machined pieces a machined occurrence shows in its
    /// place, mitcad#2131), or the body itself where its component is
    /// placed nowhere; `{"body", "occurrence"}` the one placement there.
    /// A placement given twice is checked once.
    fn interference_instances(
        &self,
        targets: &[InterferenceTarget],
    ) -> Result<Vec<CheckedInstance<'_, K::Shape>>, ApiError>;

    /// One body of an interference as placed (mitcad#2685): at its
    /// occurrence, else where its component's only placement places it.
    fn placed_target(
        &self,
        target: &InterferenceTarget,
    ) -> Result<CheckedInstance<'_, K::Shape>, ApiError>;

    /// The fields of a selection given as text, or in the entity form
    /// (mitcad#985).
    fn selection_fields(&self, arg: &SelectionArg) -> Result<SelectionInput, ApiError>;

    /// A body by its uid (`F2.b0`) or its name at the marker.
    fn body_by_text(&self, text: &str) -> Result<BodyUid, ApiError>;

    /// The fields of a selection given in the entity form `ui_state` lists
    /// (`kind`, `owner`, `name`, `occurrence`; mitcad#985); the selection
    /// itself when given as fields.
    fn entity_fields(&self, input: &SelectionInput) -> Result<SelectionInput, ApiError>;

    /// An occurrence path from the root by occurrence ids (`O1/O4`), by
    /// the occurrences' names as the `components` query gives them
    /// (`Arm:1/Pin:2`), or both mixed (mitcad#985); `""` is the root. Ids
    /// alone are taken as they are (`selection_transform` checks them); a
    /// name that matches no occurrence where the path has got to, or
    /// several, is refused with the occurrences there. A name matches in
    /// any case, and a component's name alone matches its only occurrence
    /// there.
    fn occurrence_path(&self, text: &str) -> Result<OccurrencePath, ApiError>;

    /// Paths from the root for an error (mitcad#985): `O1/O4 (Arm:1/Pin:2)`
    /// each, at most [`LISTED`], then how many more.
    fn placements_text(&self, paths: &[Vec<OccurrenceUid>]) -> String;

    /// Where `what` of the component `owner` is placed, for an error
    /// (mitcad#985).
    fn placed_at(&self, owner: ComponentUid, what: &str) -> String;

    /// The transform of a selection's owner into the design (mitcad#646):
    /// that of the occurrence given (which must place `owner`), else of the
    /// owner's only placement; none in the root or for a component placed
    /// nowhere. A component placed more than once needs its occurrence.
    fn selection_transform(
        &self,
        owner: Option<ComponentUid>,
        occurrence: Option<&OccurrencePath>,
        what: &str,
    ) -> Result<Transform, ApiError>;

    /// A selection placed in the design (mitcad#646): a body's shape with
    /// its occurrence's transform (not applied: [`Resolved::placed`],
    /// mitcad#981), a datum moved, with its plane, axis, line or point in
    /// the design's coordinates (mitcad#647).
    fn resolve_selection(&self, arg: &SelectionArg) -> Result<Resolved<K::Shape>, ApiError>;

    /// A selection resolved, moved where an explode view shows it
    /// (mitcad#2328): a body by the explode's motion of its occurrence (or
    /// of itself, a body of the view's component), a datum with its
    /// occurrence's.
    fn shown_by(
        &self,
        resolved: Resolved<K::Shape>,
        arg: &SelectionArg,
        explode: &mitcad_model::ExplodeState,
    ) -> Result<Resolved<K::Shape>, ApiError>;

    /// The plane, axis, line or point of a face, edge or vertex for Measure
    /// (mitcad#647), in the body's coordinates: a cylinder's, cone's or
    /// torus's axis, a sphere's centre, a planar face's plane
    /// (`Kernel::face_plane`, its normal out of the material), a straight
    /// edge, a circle's or arc's axis through its centre, a vertex's
    /// point. None for other faces and curves.
    fn measure_element(&self, shape: &K::Shape, name: &TopoName) -> Option<Element>;

    fn pick_key(&self, fp: &mut Fingerprint, pick: &MeasurePick) -> Result<(), ApiError>;

    /// [`Document::measure_picks`] by the kernel.
    fn measure_picks_now(
        &self,
        a: &MeasurePick,
        b: Option<&MeasurePick>,
    ) -> Result<MeasuredPicks, ApiError>;

    /// [`AnalysisOps::nearest_on_pick`] asked of the kernel.
    fn nearest_on_pick_now(&self, pick: &MeasurePick, to: Vec3) -> Option<Vec3>;

    /// What an annotation of these picks is placed by (mitcad#894,
    /// [`MeasuredPicks::extent`] and [`MeasuredPicks::faces`]): the corners
    /// of their bodies' boxes and the normals of the planar faces at them,
    /// in the design's coordinates. What the kernel cannot give is left
    /// out.
    fn pick_surroundings(&self, picks: &[&MeasurePick]) -> (Vec<Vec3>, Vec<Vec3>);

    /// A pick's own outline (mitcad#902, [`MeasuredPicks::outlines`]): the
    /// corners of the picked face's box, placed; empty for other picks.
    fn pick_outline(&self, pick: &MeasurePick) -> Vec<Vec3>;

    fn plane_of(&self, input: &GeomRef) -> Result<DatumPlane, ApiError>;

    /// An occurrence-aware display request receives a design-space plane
    /// and returns a local shape, ready for the caller's usual placement.
    fn analysis_body_plane(
        &self,
        input: &GeomRef,
        body: BodyUid,
        occurrence: Option<&OccurrencePath>,
    ) -> Result<DatumPlane, ApiError>;

    /// The bodies `section` cuts and their planes, for
    /// [`PreparedSection::run`] (mitcad#438): here, or with `detach`
    /// without the document on another thread, the bodies then detached
    /// ([`Kernel::detach_all`]).
    fn prepare_section(
        &self,
        query: &SectionQuery,
        detach: bool,
    ) -> Result<PreparedSection<K>, ApiError>;

    /// The bodies `section` cuts, each with the plane in its coordinates.
    fn section_inputs(&self, query: &SectionQuery) -> Result<PreparedSection<K>, ApiError>;

    fn clip_inputs(&self, json: &str, detach: bool) -> Result<PreparedClips<K>, ApiError>;
}

impl<K: Kernel> AnalysisLocal<K> for Document<K> {
    fn datum_by_id(&self, id: &str) -> Result<(String, String, Datum), ApiError> {
        if let Some(origin) = origin_datum(id) {
            return Ok((
                origin.id().to_owned(),
                origin.display_name().to_owned(),
                origin.datum(),
            ));
        }
        let uid: FeatureUid = id.trim().parse().map_err(|_| {
            ApiError(format!(
                "invalid datum {id}: a construction feature (\"F5\") or an origin datum \
                 (\"xy\", \"xz\", \"yz\", \"x\", \"y\", \"z\", \"origin\")"
            ))
        })?;
        let entry = self
            .feature(uid)
            .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
        let datum = self.datum(uid).ok_or_else(|| {
            ApiError(format!(
                "{} ({uid}) has no datum at the timeline marker",
                entry.name
            ))
        })?;
        Ok((uid.to_string(), entry.name.clone(), datum))
    }

    fn chosen_bodies(&self, uids: &[BodyUid]) -> Result<Vec<BodyView<'_, K::Shape>>, ApiError> {
        if uids.is_empty() {
            return Ok(self.live_bodies());
        }
        uids.iter()
            .map(|uid| {
                Ok(BodyView {
                    uid: *uid,
                    name: self.body_name(*uid),
                    shape: self.require_body(*uid)?,
                })
            })
            .collect()
    }

    fn interference_instances(
        &self,
        targets: &[InterferenceTarget],
    ) -> Result<Vec<CheckedInstance<'_, K::Shape>>, ApiError> {
        let instances = self.instances();
        let machined = self.machined_occurrences();
        // A machined occurrence's piece counts as the body it stands for.
        let source = |body: BodyUid| machined.replaced_by(body).unwrap_or(body);
        let mut checked = Vec::new();
        if targets.is_empty() {
            // The bodies the check took before placements counted
            // (`Document::bodies`), each where the design places it; not a
            // wing that its structure is made in (mitcad#7196).
            let chosen: std::collections::BTreeSet<BodyUid> =
                self.physical_bodies().iter().map(|b| b.uid).collect();
            for instance in instances
                .iter()
                .filter(|i| chosen.contains(&source(i.body)))
            {
                add_once(&mut checked, checked_instance(self, instance)?);
            }
            return Ok(checked);
        }
        for target in targets {
            if target.occurrence.is_some() {
                add_once(&mut checked, self.placed_target(target)?);
                continue;
            }
            self.require_body(target.body)?;
            let mut found = false;
            for instance in instances.iter().filter(|i| source(i.body) == target.body) {
                add_once(&mut checked, checked_instance(self, instance)?);
                found = true;
            }
            // A component placed nowhere: the body where it is made, as a
            // selection of it is placed (`selection_transform`).
            if !found {
                add_once(&mut checked, self.placed_target(target)?);
            }
        }
        Ok(checked)
    }

    fn placed_target(
        &self,
        target: &InterferenceTarget,
    ) -> Result<CheckedInstance<'_, K::Shape>, ApiError> {
        let body = target.body;
        let shape = self.require_body(body)?;
        let given = target
            .occurrence
            .as_deref()
            .map(|text| self.occurrence_path(text))
            .transpose()?;
        let owner = self.body_component(body);
        let placed = self.selection_transform(owner, given.as_ref(), &format!("body {body}"))?;
        // The path that places it: the one given, else the owner's only
        // placement (none in the root or where it is placed nowhere).
        let occurrence = given.unwrap_or_else(|| {
            owner
                .filter(|owner| !owner.is_root())
                .and_then(
                    |owner| match self.live_assembly().paths_to(owner).as_slice() {
                        [path] => Some(OccurrencePath(path.clone())),
                        _ => None,
                    },
                )
                .unwrap_or_default()
        });
        Ok(CheckedInstance {
            uid: body,
            name: self.body_name(body),
            shape,
            placed,
            occurrence,
        })
    }

    fn selection_fields(&self, arg: &SelectionArg) -> Result<SelectionInput, ApiError> {
        let text = match arg {
            SelectionArg::Fields(fields) => return self.entity_fields(fields),
            SelectionArg::Text(text) => text,
        };
        if origin_datum(text).is_some() || text.trim().parse::<FeatureUid>().is_ok() {
            return Ok(SelectionInput {
                datum: Some(text.clone()),
                ..SelectionInput::default()
            });
        }
        let (body, name) = match text.split_once('/') {
            Some((body, name)) => (body, Some(name)),
            None => (text.as_str(), None),
        };
        let mut fields = SelectionInput {
            body: Some(self.body_by_text(body)?),
            ..SelectionInput::default()
        };
        match name.map(str::parse::<TopoName>).transpose() {
            Ok(None) => {}
            Ok(Some(TopoName::Face(face))) => fields.face = Some(face),
            Ok(Some(TopoName::Edge(edge))) => fields.edge = Some(edge),
            Ok(Some(TopoName::Vertex(vertex))) => fields.vertex = Some(vertex),
            Err(e) => return Err(ApiError(e.to_string())),
        }
        Ok(fields)
    }

    fn body_by_text(&self, text: &str) -> Result<BodyUid, ApiError> {
        let text = text.trim();
        match text.parse::<BodyUid>() {
            Ok(uid) => Ok(uid),
            Err(_) => self
                .bodies()
                .iter()
                .find(|b| b.name == text)
                .map(|b| b.uid)
                .ok_or_else(|| {
                    ApiError(format!("there is no body “{text}” at the timeline marker"))
                }),
        }
    }

    fn entity_fields(&self, input: &SelectionInput) -> Result<SelectionInput, ApiError> {
        let Some(kind) = input.kind.as_deref().map(str::trim) else {
            if input.owner.is_some() || input.name.is_some() {
                return Err(ApiError(
                    "a selection's \"owner\" and \"name\" go with its \"kind\" (the entity \
                     form ui_state lists)"
                        .to_owned(),
                ));
            }
            return Ok(input.clone());
        };
        if input.body.is_some()
            || input.face.is_some()
            || input.edge.is_some()
            || input.vertex.is_some()
            || input.datum.is_some()
            || input.opening.is_some()
            || input.at.is_some()
            || input.names_sketch()
        {
            return Err(ApiError(
                "a selection is an entity (\"kind\", \"owner\", \"name\", \"occurrence\") or \
                 fields (\"body\" with \"face\", \"edge\" or \"vertex\", \"datum\", or \
                 \"sketch\" with \"curve\" or \"point\", with \"occurrence\"), not both"
                    .to_owned(),
            ));
        }
        let owner = input
            .owner
            .as_deref()
            .map(str::trim)
            .filter(|owner| !owner.is_empty())
            .ok_or_else(|| ApiError(format!("the {kind} entity has no \"owner\"")))?;
        let name = input.name.as_deref().map(str::trim).unwrap_or_default();
        let mut fields = SelectionInput {
            occurrence: input.occurrence.clone(),
            ..SelectionInput::default()
        };
        match kind {
            // An open edge as the view names it (mitcad#6374).
            "edge" if name.starts_with('{') => {
                let edge: OpenEdgeName = serde_json::from_str(name).map_err(|e| {
                    ApiError(format!(
                        "the edge entity's \"name\" {name} is no open edge ({{\"at\": [x, y, z], \
                         \"opening\": {{\"faces\": [...]}}}}): {e}"
                    ))
                })?;
                fields.body = Some(self.body_by_text(owner)?);
                fields.opening = Some(edge.opening);
                fields.at = Some(edge.at);
            }
            "face" | "edge" | "vertex" => {
                fields.body = Some(self.body_by_text(owner)?);
                let wrong = || {
                    ApiError(format!(
                        "the {kind} entity's \"name\" {name} is no {kind} name of body {owner}"
                    ))
                };
                match (kind, name.parse::<TopoName>().map_err(|_| wrong())?) {
                    ("face", TopoName::Face(face)) => fields.face = Some(face),
                    ("edge", TopoName::Edge(edge)) => fields.edge = Some(edge),
                    ("vertex", TopoName::Vertex(vertex)) => fields.vertex = Some(vertex),
                    _ => return Err(wrong()),
                }
            }
            "body" | "plane" | "axis" | "point" if !name.is_empty() => {
                return Err(ApiError(format!(
                    "a {kind} entity has an empty \"name\", not {name}"
                )));
            }
            "body" => fields.body = Some(self.body_by_text(owner)?),
            "plane" | "axis" | "point" => fields.datum = Some(owner.to_owned()),
            // A sketch's curve or point (mitcad#6968); resolve_selection
            // checks that the name is of the kind given.
            "sketch_curve" | "sketch_point" => {
                let wrong = || {
                    ApiError(format!(
                        "the {kind} entity's \"owner\" {owner} and \"name\" {name} are no sketch \
                         and one of its curves (c<n>) or points (p<n>)"
                    ))
                };
                fields.sketch = Some(owner.parse().map_err(|_| wrong())?);
                let entity: Ref = name.parse().map_err(|_| wrong())?;
                if kind == "sketch_curve" {
                    fields.curve = Some(entity);
                } else {
                    fields.point = Some(entity);
                }
            }
            other => {
                return Err(ApiError(format!(
                    "a {other} entity cannot be measured: a selection is a face, edge, vertex, \
                     body, plane, axis, point, sketch curve or sketch point"
                )));
            }
        }
        Ok(fields)
    }

    fn occurrence_path(&self, text: &str) -> Result<OccurrencePath, ApiError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(OccurrencePath::default());
        }
        let parts: Vec<&str> = text.split('/').map(str::trim).collect();
        if let Ok(ids) = parts
            .iter()
            .map(|part| part.parse::<OccurrenceUid>())
            .collect::<Result<Vec<_>, _>>()
        {
            return Ok(OccurrencePath(ids));
        }
        let assembly = self.assembly();
        let mut parent = ComponentUid::ROOT;
        let mut path: Vec<OccurrenceUid> = Vec::new();
        for part in parts {
            let children: Vec<(OccurrenceUid, ComponentUid)> = assembly
                .children(parent)
                .map(|o| (o.uid, o.component))
                .collect();
            let matching = |same: &dyn Fn(OccurrenceUid, ComponentUid) -> bool| {
                children
                    .iter()
                    .copied()
                    .filter(|(uid, component)| same(*uid, *component))
                    .collect::<Vec<_>>()
            };
            let mut found = matching(&|uid: OccurrenceUid, _: ComponentUid| {
                uid.to_string() == part || assembly.occurrence_name(uid) == part
            });
            if found.is_empty() {
                found = matching(&|uid: OccurrenceUid, _: ComponentUid| {
                    same_name(&assembly.occurrence_name(uid), part)
                });
            }
            if found.is_empty() {
                // A component's name alone: its only occurrence there.
                found = matching(&|_: OccurrenceUid, component: ComponentUid| {
                    same_name(&assembly.name(component), part)
                });
            }
            let listed = |among: &[(OccurrenceUid, ComponentUid)]| {
                let paths: Vec<Vec<OccurrenceUid>> = among
                    .iter()
                    .map(|(uid, _)| {
                        let mut full = path.clone();
                        full.push(*uid);
                        full
                    })
                    .collect();
                self.placements_text(&paths)
            };
            match found.as_slice() {
                [(uid, component)] => {
                    path.push(*uid);
                    parent = *component;
                }
                [] if children.is_empty() => {
                    return Err(ApiError(format!(
                        "invalid occurrence path “{text}”: there is no occurrence {part}, \
                         {} places no occurrences",
                        assembly.name(parent)
                    )));
                }
                [] => {
                    return Err(ApiError(format!(
                        "invalid occurrence path “{text}”: there is no occurrence {part} in \
                         {}; its occurrences are {}",
                        assembly.name(parent),
                        listed(&children)
                    )));
                }
                several => {
                    return Err(ApiError(format!(
                        "invalid occurrence path “{text}”: {part} in {} is any of {}; give \
                         one by its name or id",
                        assembly.name(parent),
                        listed(several)
                    )));
                }
            }
        }
        Ok(OccurrencePath(path))
    }

    fn placements_text(&self, paths: &[Vec<OccurrenceUid>]) -> String {
        let assembly = self.assembly();
        let listed: Vec<String> = paths
            .iter()
            .take(LISTED)
            .map(|path| {
                if path.is_empty() {
                    "\"\" (the root)".to_owned()
                } else {
                    format!(
                        "{} ({})",
                        OccurrencePath(path.clone()),
                        assembly.path_name(path)
                    )
                }
            })
            .collect();
        let text = listed.join(", ");
        if paths.len() > LISTED {
            format!(
                "{text}, … and {} more; the instances query lists them",
                paths.len() - LISTED
            )
        } else {
            text
        }
    }

    fn placed_at(&self, owner: ComponentUid, what: &str) -> String {
        if owner.is_root() {
            return format!("{what} is in the root: give no occurrence, or \"\"");
        }
        let paths = self.live_assembly().paths_to(owner);
        if paths.is_empty() {
            return format!(
                "{what} is in {}, which is placed nowhere in the design",
                self.assembly().name(owner)
            );
        }
        format!("{what} is placed at {}", self.placements_text(&paths))
    }

    fn selection_transform(
        &self,
        owner: Option<ComponentUid>,
        occurrence: Option<&OccurrencePath>,
        what: &str,
    ) -> Result<Transform, ApiError> {
        if let Some(path) = occurrence {
            // A path that does not exist, runs through the wrong parent or
            // ends elsewhere: the error names where the owner is placed
            // (mitcad#985).
            let wrong = match path_component(self.assembly(), ComponentUid::ROOT, &path.0) {
                Ok(component) if owner.is_none_or(|owner| owner == component) => {
                    return Ok(self.path_transform(&path.0));
                }
                Ok(_) => format!("occurrence {path} does not place {what}"),
                Err(e) => e,
            };
            return Err(ApiError(match owner {
                Some(owner) => format!("{wrong}; {}", self.placed_at(owner, what)),
                None => format!("{wrong}; the components query lists the occurrences"),
            }));
        }
        let Some(owner) = owner.filter(|owner| !owner.is_root()) else {
            return Ok(Transform::IDENTITY);
        };
        // (Of the placements still in the design, mitcad#8216.)
        match self.live_assembly().paths_to(owner).as_slice() {
            [] => Ok(Transform::IDENTITY),
            [path] => Ok(self.path_transform(path)),
            paths => Err(ApiError(format!(
                "{what} is in a component placed {} times: {}; give one as occurrence",
                paths.len(),
                self.placements_text(paths)
            ))),
        }
    }

    fn shown_by(
        &self,
        mut resolved: Resolved<K::Shape>,
        arg: &SelectionArg,
        explode: &mitcad_model::ExplodeState,
    ) -> Result<Resolved<K::Shape>, ApiError> {
        let input = &self.selection_fields(arg)?;
        let (owner, body) = match (&input.datum, input.body, input.sketch) {
            (Some(id), None, None) => (
                id.trim()
                    .parse::<FeatureUid>()
                    .ok()
                    .and_then(|uid| self.feature(uid))
                    .map(|entry| entry.component),
                None,
            ),
            (None, Some(body), None) => (self.body_component(body), Some(body)),
            (None, None, Some(sketch)) => (self.feature(sketch).map(|entry| entry.component), None),
            _ => return Ok(resolved),
        };
        // Its path from the root: the one given, else the owner's only
        // placement (as `selection_transform` places it).
        let path = match &resolved.occurrence {
            Some(path) => path.0.clone(),
            None => owner
                .filter(|owner| !owner.is_root())
                .and_then(
                    |owner| match self.live_assembly().paths_to(owner).as_slice() {
                        [path] => Some(path.clone()),
                        _ => None,
                    },
                )
                .unwrap_or_default(),
        };
        let motion = self.explode_motion(explode, &path, body);
        if motion.is_identity() {
            return Ok(resolved);
        }
        resolved.element = resolved
            .element
            .as_ref()
            .and_then(|element| measure_axes::moved_element(element, &motion));
        if body.is_some() || input.sketch.is_some() {
            resolved.placed = motion.after(&resolved.placed);
        } else {
            // A datum's shape is made where it is in the design.
            resolved.shape = self
                .kernel()
                .transform_shape(&resolved.shape, &motion, None)
                .map_err(kernel_error("measure"))?;
        }
        Ok(resolved)
    }

    fn resolve_selection(&self, arg: &SelectionArg) -> Result<Resolved<K::Shape>, ApiError> {
        let input = &self.selection_fields(arg)?;
        // By ids or names (mitcad#985); answered as ids.
        let occurrence = input
            .occurrence
            .as_deref()
            .map(|text| self.occurrence_path(text))
            .transpose()?;
        let names = [
            input.face.as_ref().map(|f| TopoName::Face(f.clone())),
            input.edge.as_ref().map(|e| TopoName::Edge(e.clone())),
            input.vertex.as_ref().map(|v| TopoName::Vertex(v.clone())),
        ];
        let mut names = names.into_iter().flatten();
        let name = names.next();
        if names.next().is_some() || (name.is_some() && input.opening.is_some()) {
            return Err(ApiError(
                "a selection names one face, edge, open edge or vertex".to_owned(),
            ));
        }
        // An open edge (mitcad#6374): its opening and the point on it.
        let open_edge = match (&input.opening, input.at) {
            (Some(opening), Some(at)) => Some((opening, at)),
            (None, None) => None,
            _ => {
                return Err(ApiError(
                    "an open edge is given by its \"opening\" and a point on it, \"at\"".to_owned(),
                ));
            }
        };
        // A sketch's curve or point (mitcad#6968).
        if input.names_sketch() {
            let entity = match (input.curve, input.point) {
                (Some(curve), None) if !curve.is_point() => Some(curve),
                (None, Some(point)) if point.is_point() => Some(point),
                _ => None,
            };
            let alone = input.datum.is_none()
                && input.body.is_none()
                && name.is_none()
                && open_edge.is_none();
            let (Some(sketch), Some(entity), true) = (input.sketch, entity, alone) else {
                return Err(ApiError(
                    "a sketch's curve or point is given by its \"sketch\" and one \"curve\" \
                     (c<n>) or \"point\" (p<n>)"
                        .to_owned(),
                ));
            };
            let picked = sketch_pick(self, sketch, entity)?;
            let owner = self.feature(sketch).map(|entry| entry.component);
            let placed = self.selection_transform(owner, occurrence.as_ref(), &input.describe())?;
            return Ok(Resolved {
                shape: picked.shape,
                name: picked.name,
                element: picked
                    .element
                    .and_then(|element| measure_axes::moved_element(&element, &placed)),
                placed,
                occurrence,
            });
        }
        match (&input.datum, input.body) {
            (Some(id), None) if name.is_none() && open_edge.is_none() => {
                let (_, label, datum) = self.datum_by_id(id)?;
                // A construction feature's datum is in its component's
                // coordinates; an origin datum in the occurrence's given.
                let owner = id
                    .trim()
                    .parse::<FeatureUid>()
                    .ok()
                    .and_then(|uid| self.feature(uid))
                    .map(|entry| entry.component);
                let transform = self.selection_transform(owner, occurrence.as_ref(), &label)?;
                let datum = moved_datum(&datum, &transform);
                let shape = self
                    .kernel()
                    .datum_shape(&datum, DATUM_EXTENT)
                    .map_err(kernel_error(&label))?;
                let element = measure_axes::datum_element(&datum);
                Ok(Resolved {
                    shape,
                    name: None,
                    element,
                    placed: Transform::IDENTITY,
                    occurrence,
                })
            }
            (None, Some(body)) => {
                let local = self.require_body(body)?;
                let transform = self.selection_transform(
                    self.body_component(body),
                    occurrence.as_ref(),
                    &format!("body {body}"),
                )?;
                // An open edge is measured on a copy of that edge alone,
                // by the copy's name (mitcad#6374); any other pick on the
                // body itself.
                let (shape, name) = match open_edge {
                    Some((opening, at)) => {
                        let maker = self
                            .feature(body.feature)
                            .map_or_else(|| body.feature.to_string(), |e| e.name.clone());
                        let (copy, edge) =
                            single_free_edge(self.kernel(), body, &maker, local, opening, at)
                                .map_err(ApiError)?;
                        (copy, Some(TopoName::Edge(edge)))
                    }
                    None => (local.clone(), name),
                };
                // The pick's plane, axis, line or point in its body's
                // coordinates, then placed.
                let element = name
                    .as_ref()
                    .and_then(|name| self.measure_element(&shape, name))
                    .and_then(|element| measure_axes::moved_element(&element, &transform));
                // The body itself, placed only where a measurement needs it
                // (placed_shape, mitcad#981).
                Ok(Resolved {
                    shape,
                    name,
                    element,
                    placed: transform,
                    occurrence,
                })
            }
            _ => Err(ApiError(
                "a selection is {\"body\": ...} with an optional \"face\", \"edge\" or \
                 \"vertex\" (or \"opening\" and \"at\", an open edge), {\"datum\": ...}, or \
                 {\"sketch\": ...} with a \"curve\" or a \"point\", each with an optional \
                 \"occurrence\", or an entity as ui_state lists it ({\"kind\", \"owner\", \
                 \"name\", \"occurrence\"})"
                    .to_owned(),
            )),
        }
    }

    fn measure_element(&self, shape: &K::Shape, name: &TopoName) -> Option<Element> {
        // Shared with the measured parameter (mitcad#5597).
        measure_axes::element_of(self.kernel(), shape, name)
    }

    fn pick_key(&self, fp: &mut Fingerprint, pick: &MeasurePick) -> Result<(), ApiError> {
        let named = serde_json::to_string(pick).map_err(|e| ApiError(e.to_string()))?;
        fp.str(&named);
        // A sketch's curve or point (mitcad#5780): as the sketch solves it.
        if pick.is_sketch() {
            return super::annotation_sketch_picks::sketch_pick_key(self, fp, pick);
        }
        match (&pick.datum, pick.body) {
            (Some(id), None) => {
                // As `resolve_selection` places it.
                let (_, label, datum) = self.datum_by_id(id)?;
                let owner = id
                    .parse::<FeatureUid>()
                    .ok()
                    .and_then(|uid| self.feature(uid))
                    .map(|entry| entry.component);
                let transform =
                    self.selection_transform(owner, pick.occurrence.as_ref(), &label)?;
                fp.str(&format!("{:?}", moved_datum(&datum, &transform)));
            }
            (None, Some(body)) => {
                self.require_body(body)?;
                let owner = self.body_component(body);
                let transform = self.selection_transform(
                    owner,
                    pick.occurrence.as_ref(),
                    &format!("body {body}"),
                )?;
                fp.u128(self.body_version(body).unwrap_or(0))
                    .str(&format!("{owner:?}"));
                for row in &transform.linear {
                    for v in row {
                        fp.f64(*v);
                    }
                }
                for v in &transform.translation {
                    fp.f64(*v);
                }
            }
            // No pick: measuring it says why.
            _ => {}
        }
        Ok(())
    }

    fn measure_picks_now(
        &self,
        a: &MeasurePick,
        b: Option<&MeasurePick>,
    ) -> Result<MeasuredPicks, ApiError> {
        // A note's sketch curve or point (mitcad#5780): no kernel measure,
        // its point where the sketch solves it; nothing measured between it
        // and another pick.
        if a.is_sketch() || b.is_some_and(MeasurePick::is_sketch) {
            if b.is_some() {
                return Err(ApiError(
                    super::annotation_sketch_picks::NOTE_ONLY.to_owned(),
                ));
            }
            return super::annotation_sketch_picks::sketch_measured(self, a);
        }
        let a = &self.pick_named_now(a);
        let b = b.map(|b| self.pick_named_now(b));
        let b = b.as_ref();
        let a_arg = selection_arg(a);
        let ra = self.resolve_selection(&a_arg)?;
        let kernel = self.kernel();
        let Some(b) = b else {
            let single = measure_resolved(kernel, &ra, &a_arg.describe())?;
            let (extent, faces) = self.pick_surroundings(&[a]);
            return Ok(MeasuredPicks {
                single: Some(single),
                between: None,
                elements: [ra.element, None],
                extent,
                faces,
                outlines: [self.pick_outline(a), Vec::new()],
            });
        };
        let rb = self.resolve_selection(&selection_arg(b))?;
        let (shape_a, shape_b, placed) = common_frame(kernel, &ra, &rb, "measure")?;
        let between = kernel
            .measure_between(
                &Selection {
                    shape: &shape_a,
                    name: ra.name.as_ref(),
                },
                &Selection {
                    shape: &shape_b,
                    name: rb.name.as_ref(),
                },
            )
            .map_err(kernel_error("measure"))?;
        let between = moved_separation(between, &placed);
        let (extent, faces) = self.pick_surroundings(&[a, b]);
        Ok(MeasuredPicks {
            single: None,
            between: Some(between),
            elements: [ra.element, rb.element],
            extent,
            faces,
            outlines: [self.pick_outline(a), self.pick_outline(b)],
        })
    }

    fn nearest_on_pick_now(&self, pick: &MeasurePick, to: Vec3) -> Option<Vec3> {
        let pick = self.pick_named_now(pick);
        let resolved = self.resolve_selection(&selection_arg(&pick)).ok()?;
        let kernel = self.kernel();
        let t = resolved.placed;
        // In the body's own coordinates where a rigid motion places it, as
        // it is measured (measure_resolved); else on a placed copy.
        if t.is_rigid() {
            let local = mitcad_model::assembly::inverse(&t).apply_point(to);
            return kernel
                .nearest_point(&resolved.selection(), local)
                .ok()
                .map(|p| t.apply_point(p));
        }
        let shape = placed_shape(kernel, &resolved, "the nearest point").ok()?;
        kernel
            .nearest_point(
                &Selection {
                    shape: &shape,
                    name: resolved.name.as_ref(),
                },
                to,
            )
            .ok()
    }

    fn pick_surroundings(&self, picks: &[&MeasurePick]) -> (Vec<Vec3>, Vec<Vec3>) {
        let kernel = self.kernel();
        let mut extent = Vec::new();
        let mut normals: Vec<Vec3> = Vec::new();
        for pick in picks {
            let Some(body) = pick.body else {
                continue;
            };
            let Some(local) = self.body_shape(body) else {
                continue;
            };
            let Ok(transform) = self.selection_transform(
                self.body_component(body),
                pick.occurrence.as_ref(),
                &format!("body {body}"),
            ) else {
                continue;
            };
            // The body's box in its own coordinates, its corners placed.
            if let Ok(Some(bounds)) = kernel.bounding_box(local) {
                extent.extend(bounds.corners().map(|c| transform.apply_point(c)));
            }
            let mut faces: Vec<FaceName> = Vec::new();
            if let Some(face) = &pick.face {
                faces.push(face.clone());
                // The faces it meets: those its edges lie between.
                for edge in kernel.edges(local).unwrap_or_default() {
                    let Some(name) = edge.name.and_then(|n| n.parse::<EdgeName>().ok()) else {
                        continue;
                    };
                    let [first, second] = name.faces();
                    if first == face && second != face {
                        faces.push(second.clone());
                    } else if second == face && first != face {
                        faces.push(first.clone());
                    }
                }
            }
            if let Some(edge) = &pick.edge {
                faces.extend(edge.faces().iter().cloned());
            }
            if let Some(vertex) = &pick.vertex {
                faces.extend(vertex.faces().iter().cloned());
            }
            for face in &faces {
                let Ok(plane) = kernel.face_plane(local, face) else {
                    continue;
                };
                if let Some(normal) = mitcad_vec3::unit(transform.apply_vector(plane.normal))
                    && !normals
                        .iter()
                        .any(|n| (mitcad_vec3::dot(*n, normal).abs() - 1.0).abs() < 1e-12)
                {
                    normals.push(normal);
                }
            }
        }
        (extent, normals)
    }

    fn pick_outline(&self, pick: &MeasurePick) -> Vec<Vec3> {
        let (Some(body), Some(face)) = (pick.body, &pick.face) else {
            return Vec::new();
        };
        let Some(local) = self.body_shape(body) else {
            return Vec::new();
        };
        let Ok(transform) = self.selection_transform(
            self.body_component(body),
            pick.occurrence.as_ref(),
            &format!("body {body}"),
        ) else {
            return Vec::new();
        };
        let kernel = self.kernel();
        // The face and its pieces after splits, by the shape's face order.
        let indices: Vec<usize> = kernel
            .faces(local)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter(|(_, info)| {
                info.names.iter().any(|name| {
                    name.parse::<FaceName>()
                        .is_ok_and(|named| named.matches(face))
                })
            })
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            return Vec::new();
        }
        kernel
            .face_bounding_boxes(local, &indices)
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .flat_map(|bounds| bounds.corners().collect::<Vec<_>>())
            .map(|corner| transform.apply_point(corner))
            .collect()
    }

    fn plane_of(&self, input: &GeomRef) -> Result<DatumPlane, ApiError> {
        self.resolve_plane(input).map_err(ApiError)
    }

    fn analysis_body_plane(
        &self,
        input: &GeomRef,
        body: BodyUid,
        occurrence: Option<&OccurrencePath>,
    ) -> Result<DatumPlane, ApiError> {
        let Some(path) = occurrence else {
            return self.plane_of(input);
        };
        // As a selection's occurrence, the error names where the body is
        // placed (mitcad#985).
        let placed = |wrong: String| match self.body_component(body) {
            Some(component) => ApiError(format!(
                "{wrong}; {}",
                self.placed_at(component, &format!("body {body}"))
            )),
            None => ApiError(wrong),
        };
        let owner = path_component(self.assembly(), ComponentUid::ROOT, &path.0).map_err(placed)?;
        if self.body_component(body) != Some(owner) {
            return Err(placed(format!(
                "occurrence {path} does not own body {body}"
            )));
        }
        let plane = self.analysis_plane(input, None).map_err(ApiError)?;
        let inverse = mitcad_model::assembly::inverse(&self.path_transform(&path.0));
        Ok(DatumPlane {
            origin: inverse.apply_point(plane.origin),
            x_axis: inverse.apply_vector(plane.x_axis),
            y_axis: inverse.apply_vector(plane.y_axis),
        })
    }

    fn prepare_section(
        &self,
        query: &SectionQuery,
        detach: bool,
    ) -> Result<PreparedSection<K>, ApiError> {
        let mut prepared = self.section_inputs(query)?;
        if detach {
            let items: Vec<(&K::Shape, DatumPlane)> = prepared
                .items
                .iter()
                .filter_map(|item| match item {
                    SectionInput::Cut(shape, plane) => Some((shape, *plane)),
                    _ => None,
                })
                .collect();
            let detached = self.kernel().detach_all(&items);
            let planes: Vec<DatumPlane> = items.iter().map(|(_, plane)| *plane).collect();
            prepared.items = detached
                .into_iter()
                .zip(planes)
                .map(|(detached, plane)| match detached {
                    Ok(Some(copy)) => SectionInput::Cut(copy, plane),
                    Ok(None) => SectionInput::Passes,
                    Err(error) => SectionInput::Failed(error),
                })
                .collect();
        }
        Ok(prepared)
    }

    fn section_inputs(&self, query: &SectionQuery) -> Result<PreparedSection<K>, ApiError> {
        if query.world {
            // Validate explicit body filters even when no occurrence is visible.
            for body in &query.bodies {
                self.require_body(*body)?;
            }
            let plane = self.analysis_plane(&query.plane, None).map_err(ApiError)?;
            let fixed = GeomRef::FixedPlane {
                origin: plane.origin,
                normal: plane.normal(),
                x_axis: Some(plane.x_axis),
            };
            // Each occurrence's body with the plane in its coordinates, all
            // sectioned at once (on all cores in the OCCT kernel, mitcad#438).
            let mut bodies = Vec::new();
            let mut items = Vec::new();
            let mut sides = Vec::new();
            for instance in self.instances().into_iter().filter(|i| {
                i.visible && (query.bodies.is_empty() || query.bodies.contains(&i.body))
            }) {
                let occurrence = OccurrencePath(instance.path);
                let local = self.analysis_body_plane(&fixed, instance.body, Some(&occurrence))?;
                let shape = self.require_body(instance.body)?;
                sides.push(clip_side(self.kernel(), shape, &local));
                items.push(SectionInput::Cut(shape.clone(), local));
                bodies.push((
                    json!({"uid": instance.body, "name": instance.name,
                        "occurrence": occurrence, "component": instance.component}),
                    instance.name,
                ));
            }
            return Ok(PreparedSection {
                plane,
                bodies,
                items,
                sides,
            });
        }
        let plane = self.plane_of(&query.plane)?;
        let mut bodies = Vec::new();
        let mut items = Vec::new();
        let mut sides = Vec::new();
        for BodyView { uid, name, shape } in self.chosen_bodies(&query.bodies)? {
            sides.push(clip_side(self.kernel(), shape, &plane));
            items.push(SectionInput::Cut(shape.clone(), plane));
            bodies.push((json!({"uid": uid, "name": name}), name));
        }
        Ok(PreparedSection {
            plane,
            bodies,
            items,
            sides,
        })
    }

    fn clip_inputs(&self, json: &str, detach: bool) -> Result<PreparedClips<K>, ApiError> {
        let request: ClipsRequest = parse(read_json(json)?, "clips request")?;
        let mut items: Vec<Result<ClipInput<K>, ApiError>> = request
            .bodies
            .iter()
            .map(|target| -> Result<ClipInput<K>, ApiError> {
                let plane = match &target.transform {
                    Some(placement) => {
                        let plane = self.plane_of(&request.plane)?;
                        let inverse = mitcad_model::assembly::inverse(placement);
                        DatumPlane {
                            origin: inverse.apply_point(plane.origin),
                            x_axis: inverse.apply_vector(plane.x_axis),
                            y_axis: inverse.apply_vector(plane.y_axis),
                        }
                    }
                    None => self.analysis_body_plane(
                        &request.plane,
                        target.body,
                        target.occurrence.as_ref(),
                    )?,
                };
                let shape = if target.preview {
                    self.preview_body(target.body).ok_or_else(|| {
                        ApiError(format!("body {} is not in the preview", target.body))
                    })?
                } else {
                    self.require_body(target.body)?
                };
                Ok(ClipInput {
                    shape: shape.clone(),
                    plane,
                })
            })
            .collect();
        let mut detached_flags = vec![false; items.len()];
        if detach {
            let bodies: Vec<(&K::Shape, DatumPlane)> = items
                .iter()
                .filter_map(|item| item.as_ref().ok().map(|input| (&input.shape, input.plane)))
                .collect();
            let detached = self.kernel().detach_all(&bodies);
            let mut detached = detached.into_iter();
            for (item, flag) in items.iter_mut().zip(&mut detached_flags) {
                if item.is_err() {
                    continue;
                }
                match detached.next() {
                    Some(Ok(Some(copy))) => {
                        if let Ok(input) = item {
                            input.shape = copy;
                            *flag = true;
                        }
                    }
                    Some(Ok(None)) => {}
                    Some(Err(error)) => *item = Err(kernel_error("section")(error)),
                    None => *item = Err(ApiError("not detached".to_owned())),
                }
            }
        }
        Ok(PreparedClips {
            items,
            detached: detached_flags,
        })
    }
}

/// A body of [`PreparedClips`]: the shape its clip cuts (a detached copy,
/// or the body itself) and the plane in its coordinates.
struct ClipInput<K: Kernel> {
    shape: K::Shape,
    plane: DatumPlane,
}

/// `analysis_clips` prepared from the document ([`Document::prepare_clips`],
/// mitcad#438): worked out without it, on any thread.
pub struct PreparedClips<K: Kernel> {
    items: Vec<Result<ClipInput<K>, ApiError>>,
    /// Whether each item's shape is a detached copy. Kept beside the items,
    /// not in [`ClipInput`] (mitcad#1659): there the bool's spare values
    /// tagged the `Err` items, and rustc 1.99 (LLVM 23) compiled the
    /// bridge's `detached` of an `Err` item to return that tag byte (2) as
    /// the bool, which C++ took for true. A bool of its own holds 0 or 1.
    detached: Vec<bool>,
}

impl<K: Kernel> PreparedClips<K> {
    /// How many bodies it clips.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// What the clip of body `index` reads: the shape and whether it is a
    /// detached copy (else the body itself, which the plane passes); none
    /// for a body with an error.
    pub fn input(&self, index: usize) -> Option<(&K::Shape, bool)> {
        match self.items.get(index) {
            Some(Ok(input)) => Some((&input.shape, self.detached[index])),
            _ => None,
        }
    }

    /// The clips, one per body in the request's order, each with the error
    /// `clip` would give it (see `reference/construction-measure.md`).
    pub fn run(&self, kernel: &K) -> Vec<Result<K::Shape, ApiError>> {
        let mut results = Vec::with_capacity(self.items.len());
        let mut items = Vec::new();
        let mut slots = Vec::new();
        for item in &self.items {
            match item {
                Ok(input) => {
                    slots.push(results.len());
                    items.push((&input.shape, input.plane));
                    results.push(Err(ApiError("not clipped".to_owned())));
                }
                Err(error) => results.push(Err(error.clone())),
            }
        }
        for (slot, clipped) in slots.into_iter().zip(kernel.clip_all(&items)) {
            results[slot] = clipped.map_err(kernel_error("section"));
        }
        results
    }
}

/// The queries [`Document::prepare_query`] prepares.
#[derive(Debug, Deserialize)]
#[serde(tag = "query", rename_all = "snake_case")]
enum PreparableQuery {
    Section(SectionQuery),
}

/// A query prepared from the document ([`Document::prepare_query`],
/// mitcad#438): answered without it, on any thread.
pub struct PreparedQuery<K: Kernel>(PreparedSection<K>);

impl<K: Kernel> PreparedQuery<K> {
    /// The query's answer, as the document gave it when it was prepared.
    pub fn run(&self, kernel: &K) -> Result<Value, ApiError> {
        self.0.run(kernel)
    }
}

/// What `section` cuts: the plane (the world's or the bodies'), each body's
/// own fields of the answer with its name for errors, and each body's
/// input, and what the clip does with each body (told from its box when
/// it was prepared, mitcad#824).
struct PreparedSection<K: Kernel> {
    plane: DatumPlane,
    bodies: Vec<(Value, String)>,
    items: Vec<SectionInput<K>>,
    sides: Vec<ClipSide>,
}

/// What Section Analysis' clip does with a body (mitcad#824), as the
/// bridge's `analysis::clip_side` tells it from the body's box: keeps it
/// whole (its box behind the plane, touching it at most), removes it whole
/// (its box on the normal side, touching the plane at most), or cuts it
/// (the box crosses the plane, or the body has no box).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipSide {
    Cut,
    Kept,
    Removed,
}

impl ClipSide {
    fn as_str(self) -> &'static str {
        match self {
            ClipSide::Cut => "cut",
            ClipSide::Kept => "kept",
            ClipSide::Removed => "removed",
        }
    }
}

/// How far a box may reach past the plane and still lie on one side of it:
/// OCCT's `Precision::Confusion()`, which `analysis::clip_side` allows.
const CLIP_SIDE_TOLERANCE: f64 = 1e-7;

/// [`ClipSide`] of `shape` at `plane` (in the shape's coordinates), from
/// the kernel's box of the shape: the same box the clip reads in the OCCT
/// kernel, kept with the body once measured.
fn clip_side<K: Kernel>(kernel: &K, shape: &K::Shape, plane: &DatumPlane) -> ClipSide {
    let Ok(Some(bounds)) = kernel.bounding_box(shape) else {
        return ClipSide::Cut;
    };
    let normal = plane.normal();
    // The least and the greatest signed distance of the box's corners.
    let (mut low, mut high) = (0.0, 0.0);
    let corners = bounds.min.iter().zip(&bounds.max);
    for (((min, max), origin), n) in corners.zip(&plane.origin).zip(&normal) {
        let a = (min - origin) * n;
        let b = (max - origin) * n;
        low += a.min(b);
        high += a.max(b);
    }
    if high <= CLIP_SIDE_TOLERANCE {
        ClipSide::Kept
    } else if low >= -CLIP_SIDE_TOLERANCE {
        ClipSide::Removed
    } else {
        ClipSide::Cut
    }
}

/// A body of [`PreparedSection`].
enum SectionInput<K: Kernel> {
    /// The shape to section (the body, or a detached copy) with the plane
    /// in its coordinates.
    Cut(K::Shape, DatumPlane),
    /// The plane passes the body ([`Kernel::detach_all`]): an empty section.
    Passes,
    /// The body could not be detached.
    Failed(KernelError),
}

impl<K: Kernel> PreparedSection<K> {
    /// All the bodies sectioned at once (on all cores in the OCCT kernel,
    /// mitcad#438); the first body whose section fails is the error.
    fn run(&self, kernel: &K) -> Result<Value, ApiError> {
        let cut: Vec<(&K::Shape, DatumPlane)> = self
            .items
            .iter()
            .filter_map(|item| match item {
                SectionInput::Cut(shape, plane) => Some((shape, *plane)),
                _ => None,
            })
            .collect();
        let mut sections = kernel.section_all(&cut).into_iter();
        let (mut length, mut area) = (0.0, 0.0);
        let mut bodies = Vec::with_capacity(self.bodies.len());
        // How many bodies the clip cuts, keeps whole and removes whole
        // (mitcad#824): none cut tells the panel why the section is empty.
        let mut counts = [0usize; 3];
        for (((fields, name), item), side) in self.bodies.iter().zip(&self.items).zip(&self.sides) {
            let (edges, faces, body_length, body_area, holes) = match item {
                SectionInput::Cut(..) => {
                    let section = sections
                        .next()
                        .unwrap_or(Err(KernelError::Failed("not sectioned".to_owned())))
                        .map_err(kernel_error(name))?;
                    (
                        section.edge_count,
                        section.face_count,
                        section.length,
                        section.area,
                        section.hole_count,
                    )
                }
                SectionInput::Passes => (0, 0, 0.0, 0.0, 0),
                SectionInput::Failed(error) => return Err(kernel_error(name)(error.clone())),
            };
            length += body_length;
            area += body_area;
            let mut body = fields.clone();
            body["edges"] = json!(edges);
            body["faces"] = json!(faces);
            body["length"] = json!(body_length);
            body["area"] = json!(body_area);
            // The faces' inner loops: the openings the plane passes through
            // (mitcad#6051).
            body["holes"] = json!(holes);
            body["clip"] = json!(side.as_str());
            counts[match side {
                ClipSide::Cut => 0,
                ClipSide::Kept => 1,
                ClipSide::Removed => 2,
            }] += 1;
            bodies.push(body);
        }
        let [cut, kept, removed] = counts;
        Ok(
            json!({"plane": {"origin": self.plane.origin, "normal": self.plane.normal()},
                  "bodies": bodies, "length": length, "area": area,
                  "cut": cut, "kept": kept, "removed": removed}),
        )
    }
}

/// A datum moved by `t` (into the design, by its occurrence's transform).
fn moved_datum(datum: &Datum, t: &Transform) -> Datum {
    match datum {
        Datum::Plane(p) => Datum::Plane(DatumPlane {
            origin: t.apply_point(p.origin),
            x_axis: t.apply_vector(p.x_axis),
            y_axis: t.apply_vector(p.y_axis),
        }),
        Datum::Axis(a) => Datum::Axis(mitcad_model::datum::DatumAxis {
            origin: t.apply_point(a.origin),
            direction: t.apply_vector(a.direction),
        }),
        Datum::Point(p) => Datum::Point(mitcad_model::datum::DatumPoint {
            point: t.apply_point(p.point),
        }),
    }
}

/// The plane of a planar face or a datum plane.
pub(super) fn element_plane(element: &Element) -> Option<Plane> {
    match element {
        Element::Plane { origin, normal } => Some(Plane {
            origin: *origin,
            normal: *normal,
        }),
        _ => None,
    }
}

/// A selection's `axis` {`origin`, `direction`} in the measure query's
/// answer (mitcad#647), where it has one.
fn add_axis_json(value: &mut Value, element: Option<&Element>) {
    if let Some((origin, direction)) = element.and_then(Element::axis) {
        // + 0.0 turns -0.0 into 0.0.
        let v = |v: Vec3| v.map(|x| x + 0.0);
        value["axis"] = json!({"origin": v(origin), "direction": v(direction)});
    }
}

/// A straight edge's `line` {`origin`, `direction`} in the measure query's
/// answer (mitcad#8215): its start and the unit direction to its end, as
/// `axis` is a round face's.
fn add_line_json(value: &mut Value, element: Option<&Element>) {
    if let Some(Element::Line { start, end }) = element
        && let Some(direction) = mitcad_vec3::unit(mitcad_vec3::sub(*end, *start))
    {
        // + 0.0 turns -0.0 into 0.0.
        let v = |v: Vec3| v.map(|x| x + 0.0);
        value["line"] = json!({"origin": v(*start), "direction": v(direction)});
    }
}

/// A planar face's or datum plane's `plane` {`origin`, `normal`} in the
/// measure query's answer (mitcad#714): the middle of the face on its
/// plane and its normal out of the material, as `axis` is a cylinder's.
fn add_plane_json(value: &mut Value, element: Option<&Element>) {
    if let Some(Element::Plane { origin, normal }) = element {
        // + 0.0 turns -0.0 into 0.0.
        let v = |v: &Vec3| v.map(|x| x + 0.0);
        value["plane"] = json!({"origin": v(origin), "normal": v(normal)});
    }
}

/// How much a torus's major radius must exceed its tube radius for the
/// ring to have an opening (mitcad#3101): the kernel's precision, mm.
const TORUS_OPENING: f64 = 1e-7;

/// The supporting torus of a toroidal face (mitcad#3101): its major and
/// tube radii in the design's sizes. The face's own surface, so a trimmed
/// face (a fillet's quarter ring, an imported face) gives its whole ring.
/// A rigid motion or a mirror keeps the sizes; another placement (a
/// scale) is measured on the placed shape. None for other picks.
fn torus_of<K: Kernel>(kernel: &K, resolved: &Resolved<K::Shape>) -> Option<(f64, f64)> {
    let Some(TopoName::Face(face)) = &resolved.name else {
        return None;
    };
    let geometry = if resolved.placed.is_orthogonal() {
        kernel.face_geometry(&resolved.shape, face).ok()?
    } else {
        let shape = placed_shape(kernel, resolved, "measure").ok()?;
        kernel.face_geometry(&shape, face).ok()?
    };
    match geometry {
        SurfaceGeometry::Torus {
            major_radius,
            minor_radius,
            ..
        } if major_radius.is_finite() && minor_radius.is_finite() && minor_radius > 0.0 => {
            Some((major_radius.abs(), minor_radius))
        }
        _ => None,
    }
}

/// A toroidal face's `torus` in the measure query's answer (mitcad#3101):
/// `major_radius`, `tube_radius`, `outer_diameter` (twice the sum of the
/// two) and `inner_diameter` (twice their difference), the last only when
/// the ring has an opening (its major radius larger than its tube
/// radius).
fn add_torus_json(value: &mut Value, torus: Option<(f64, f64)>) {
    let Some((major, tube)) = torus else {
        return;
    };
    let mut ring = json!({
        "major_radius": major,
        "tube_radius": tube,
        "outer_diameter": 2.0 * (major + tube),
    });
    if major - tube > TORUS_OPENING {
        ring["inner_diameter"] = json!(2.0 * (major - tube));
    }
    value["torus"] = ring;
}

/// The farthest points of two round picks with parallel axes
/// (`measure_axes::farthest_on_picks`, mitcad#5531), only where each lies
/// on its pick: a partial face or an arc that does not reach there has no
/// Maximum distance (nothing approximated).
fn farthest_on_picks<K: Kernel>(
    kernel: &K,
    a: &Resolved<K::Shape>,
    b: &Resolved<K::Shape>,
) -> Option<[Vec3; 2]> {
    let round = |r: &Resolved<K::Shape>| {
        measure_axes::round_pick(kernel, &r.shape, r.name.as_ref()?, &r.placed)
    };
    measure_axes::farthest_on_picks(kernel, &round(a)?, &round(b)?, PARALLEL)
}

/// The occurrence a selection gave, as ids (mitcad#985): a path given by
/// names is answered resolved.
fn add_occurrence_json(value: &mut Value, occurrence: Option<&OccurrencePath>) {
    if let Some(path) = occurrence {
        value["occurrence"] = json!(path);
    }
}

/// A whole sheet body's Flat Pattern boundary (mitcad#5421, GitHub
/// mitcad/Mitcad#1740; construction-measure.md "Measure: a sheet body's
/// Flat Pattern boundary lengths"): the developed blank's
/// `outer_boundary_length`, `inner_boundary_length` (its holes and
/// cut-outs) and their sum `boundary_length`, as the Flat Pattern DXF
/// cuts them; `refusal` (in words, with the agent's `detail` where it
/// says more) when the pattern cannot be developed. None for a face,
/// edge, vertex or datum and for a body that is no sheet.
fn flat_pattern_boundary_json<K: Kernel>(doc: &Document<K>, arg: &SelectionArg) -> Option<Value> {
    let input = doc.selection_fields(arg).ok()?;
    if input.datum.is_some()
        || input.face.is_some()
        || input.edge.is_some()
        || input.vertex.is_some()
        || input.opening.is_some()
    {
        return None;
    }
    Some(match doc.flat_pattern_boundary(input.body?)? {
        Ok(lengths) => json!({
            "outer_boundary_length": lengths.outer,
            "inner_boundary_length": lengths.inner,
            "boundary_length": lengths.outer + lengths.inner,
        }),
        Err(refusal) => {
            let mut value = json!({"refusal": refusal.message});
            if !refusal.detail.is_empty() {
                value["detail"] = json!(refusal.detail);
            }
            value
        }
    })
}

/// A pick's click (mitcad#3551) in the design's coordinates, placed as the
/// pick is (its occurrence, the explode view); none without a finite click.
fn add_click_json(value: &mut Value, at: Option<[f64; 3]>, placed: &Transform) {
    if let Some(at) = at.filter(|p| p.iter().all(|c| c.is_finite())) {
        value["at"] = json!(placed.apply_point(at));
    }
}

/// The offset of two parallel planes (mitcad#646): the distance between
/// them along their normal, never negative; None unless their normals are
/// parallel or opposite within [`PARALLEL`].
pub(super) fn plane_offset(a: &Plane, b: &Plane) -> Option<f64> {
    use mitcad_vec3::{cross, dot, norm, sub, unit};
    let (na, nb) = (unit(a.normal)?, unit(b.normal)?);
    // The sine of the angle between the normal lines.
    if norm(cross(na, nb)) > PARALLEL.sin() {
        return None;
    }
    // + 0.0 turns -0.0 into 0.0.
    Some(dot(sub(b.origin, a.origin), na).abs() + 0.0)
}

/// The plane gap and its perpendicular dimension. Where the finite faces
/// overlap, keep the kernel's common projection; otherwise start at the
/// first face's middle (or datum origin), not at its nearest edge.
fn plane_distance(a: &Plane, b: &Plane, minimum: &Separation) -> Option<(f64, [Vec3; 2])> {
    use mitcad_vec3::{add_scaled, dot, sub, unit};
    let offset = plane_offset(a, b)?;
    let from = if (minimum.distance - offset).abs() <= 1e-6 {
        minimum.on_a
    } else {
        a.origin
    };
    let normal = unit(b.normal)?;
    let foot = add_scaled(from, normal, -dot(sub(from, b.origin), normal));
    Some((offset, [from, foot]))
}

fn vec3(value: &Value) -> Vec3 {
    std::array::from_fn(|i| value[i].as_f64().unwrap_or(f64::NAN))
}

fn properties_text(text: &mut String, body: &Value) {
    let number = |key: &str| body[key].as_f64().unwrap_or(f64::NAN);
    let material = match body["material"].as_str() {
        // A built-in one by its name, the woods too (mitcad#1706).
        Some(id) => mitcad_model::material::built_in_material(id)
            .map(|m| m.name.as_str())
            .or_else(|| body["material_name"].as_str())
            .unwrap_or(id)
            .to_owned(),
        None => "custom".to_owned(),
    };
    // A body of a component: where its occurrence places it (mitcad#1110).
    let placed = body["occurrence"]
        .as_str()
        .map(|path| format!(" in {path}"))
        .unwrap_or_default();
    // No material (mitcad#1817): no density, mass or moments; unless a mass
    // override gives them (mitcad#5822).
    let manual = body.get("mass_override").is_some();
    if body["no_material"].as_bool() == Some(true) && !manual {
        let _ = writeln!(
            text,
            "{} ({}){placed}: no material",
            body["name"].as_str().unwrap_or_default(),
            body["uid"].as_str().unwrap_or_default()
        );
        let _ = writeln!(
            text,
            "    no mass, volume {:.3} mm3, area {:.3} mm2",
            number("volume"),
            number("area")
        );
        let _ = writeln!(
            text,
            "    center of mass {}",
            point(vec3(&body["center_of_mass"]))
        );
        extent_text(text, "    ", body);
        return;
    }
    let made_of = if body["density"].is_number() {
        format!("{material}, density {} g/cm3", number("density"))
    } else {
        "no material".to_owned()
    };
    let _ = writeln!(
        text,
        "{} ({}){placed}: {made_of}{}",
        body["name"].as_str().unwrap_or_default(),
        body["uid"].as_str().unwrap_or_default(),
        if manual {
            ", manual mass properties"
        } else {
            ""
        }
    );
    let _ = writeln!(
        text,
        "    mass {:.6} kg, volume {:.3} mm3, area {:.3} mm2",
        number("mass"),
        number("volume"),
        number("area")
    );
    let _ = writeln!(
        text,
        "    center of mass {}",
        point(vec3(&body["center_of_mass"]))
    );
    let inertia = &body["inertia"];
    let _ = writeln!(
        text,
        "    inertia at the center of mass (kg mm2): Ixx {:.6}, Iyy {:.6}, Izz {:.6}, Ixy {:.6}, Iyz {:.6}, Ixz {:.6}",
        round(inertia[0][0].as_f64().unwrap_or(0.0)),
        round(inertia[1][1].as_f64().unwrap_or(0.0)),
        round(inertia[2][2].as_f64().unwrap_or(0.0)),
        round(inertia[0][1].as_f64().unwrap_or(0.0)),
        round(inertia[1][2].as_f64().unwrap_or(0.0)),
        round(inertia[0][2].as_f64().unwrap_or(0.0))
    );
    let moments = vec3(&body["principal_moments"]);
    let _ = writeln!(
        text,
        "    principal moments (kg mm2): {:.6}, {:.6}, {:.6}",
        moments[0], moments[1], moments[2]
    );
    extent_text(text, "    ", body);
}

/// A body's or the total's box and counts (mitcad#1095), where the answer
/// has them.
fn extent_text(text: &mut String, indent: &str, value: &Value) {
    let bbox = &value["bbox"];
    if bbox.is_object() {
        let size = vec3(&bbox["size"]);
        let _ = writeln!(
            text,
            "{indent}bounding box {} to {}, size {:.3} x {:.3} x {:.3} mm",
            point(vec3(&bbox["min"])),
            point(vec3(&bbox["max"])),
            round(size[0]),
            round(size[1]),
            round(size[2])
        );
    }
    if let (Some(faces), Some(edges), Some(vertices)) = (
        value["faces"].as_u64(),
        value["edges"].as_u64(),
        value["vertices"].as_u64(),
    ) {
        let _ = writeln!(
            text,
            "{indent}{faces} faces, {edges} edges, {vertices} vertices"
        );
    }
}

fn measurement_text(text: &mut String, label: &str, m: &Value) {
    let mut parts = Vec::new();
    for (key, unit) in [("volume", "mm3"), ("area", "mm2"), ("length", "mm")] {
        if let Some(v) = m[key].as_f64() {
            parts.push(format!("{key} {v:.6} {unit}"));
        }
    }
    // A face's outer boundary and holes together (mitcad#3551).
    if let Some(v) = m["boundary_length"].as_f64() {
        parts.push(format!("boundary length {v:.6} mm"));
    }
    // A face's outline and holes apart (planar mitcad#4132, curved mitcad#4688).
    if let (Some(outer), Some(inner)) = (
        m["outer_boundary_length"].as_f64(),
        m["inner_boundary_length"].as_f64(),
    ) {
        parts.push(format!("outer boundary length {outer:.6} mm"));
        parts.push(format!("inner boundary length {inner:.6} mm"));
    }
    if m.get("point").is_some() {
        parts.push(format!("at {}", point(vec3(&m["point"]))));
    }
    if let Some(circle) = m.get("circle") {
        // The diameter (mitcad#194) from the radius before rounding.
        let radius = circle["radius"].as_f64().unwrap_or(0.0);
        parts.push(format!(
            "radius {radius:.6} mm, diameter {:.6} mm, center {}",
            2.0 * radius,
            point(vec3(&circle["center"]))
        ));
    }
    if let Some(wall) = m.get("wall") {
        // The cylindrical face a rim goes round (mitcad#6404).
        parts.push(format!(
            "cylinder radius {:.6} mm, cylinder diameter {:.6} mm",
            wall["radius"].as_f64().unwrap_or(0.0),
            wall["diameter"].as_f64().unwrap_or(0.0)
        ));
    }
    if let Some(axis) = m.get("axis") {
        parts.push(format!(
            "axis through {} along {}",
            point(vec3(&axis["origin"])),
            point(vec3(&axis["direction"]))
        ));
    }
    if let Some(torus) = m.get("torus") {
        // A toroidal face's ring (mitcad#3101).
        if let Some(inner) = torus["inner_diameter"].as_f64() {
            parts.push(format!("inner diameter {inner:.6} mm"));
        }
        parts.push(format!(
            "outer diameter {:.6} mm, tube radius {:.6} mm",
            torus["outer_diameter"].as_f64().unwrap_or(0.0),
            torus["tube_radius"].as_f64().unwrap_or(0.0)
        ));
    }
    let _ = writeln!(
        text,
        "{label} ({}): {}",
        m["kind"].as_str().unwrap_or_default(),
        parts.join(", ")
    );
}

fn comparison_text(text: &mut String, c: &Value) {
    let pass = c.get("pass").and_then(Value::as_bool);
    let number = |key: &str| c[key].as_f64();
    let _ = writeln!(
        text,
        "Compared with: {}",
        c["step_bodies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        text,
        "Volume: {:.3} mm3, STEP {:.3} mm3",
        number("volume").unwrap_or(0.0),
        number("step_volume").unwrap_or(0.0)
    );
    match number("relative_difference") {
        Some(relative) => {
            let _ = writeln!(
                text,
                "Only in MitCad {:.6} mm3, only in STEP {:.6} mm3, relative difference {:.3e}",
                number("volume_only_mitcad").unwrap_or(0.0),
                number("volume_only_step").unwrap_or(0.0),
                relative
            );
        }
        None => {
            let _ = writeln!(text, "The volume difference could not be computed");
        }
    }
    let _ = writeln!(
        text,
        "Max deviation: {:.6} mm (MitCad to STEP {:.6} mm, STEP to MitCad {:.6} mm)",
        number("max_deviation").unwrap_or(0.0),
        c["mitcad_to_step"]["max"].as_f64().unwrap_or(0.0),
        c["step_to_mitcad"]["max"].as_f64().unwrap_or(0.0)
    );
    let _ = writeln!(
        text,
        "Bounding box difference: {:.6} mm",
        number("bounds_difference").unwrap_or(0.0)
    );
    match pass {
        Some(true) => {
            let _ = writeln!(text, "Within the limits");
        }
        Some(false) => {
            let exceeded: Vec<&str> = c["exceeded"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let _ = writeln!(text, "Limits exceeded: {}", exceeded.join(", "));
        }
        None => {}
    }
}

fn datum_text(text: &mut String, datum: &Value) {
    let label = format!(
        "{} ({}): {}",
        datum["name"].as_str().unwrap_or_default(),
        datum["uid"].as_str().unwrap_or_default(),
        datum["type"].as_str().unwrap_or_default()
    );
    let _ = match datum["type"].as_str() {
        Some("plane") => writeln!(
            text,
            "{label} at {}, normal {}",
            point(vec3(&datum["origin"])),
            point(vec3(&datum["normal"]))
        ),
        Some("axis") => writeln!(
            text,
            "{label} through {}, direction {}",
            point(vec3(&datum["origin"])),
            point(vec3(&datum["direction"]))
        ),
        _ => writeln!(text, "{label} at {}", point(vec3(&datum["point"]))),
    };
}

/// The bodies a query names (all when empty), for `physical_extent.rs`
/// (mitcad#1095), which cannot reach the local trait.
pub(super) fn chosen_bodies<'a, K: Kernel>(
    doc: &'a Document<K>,
    uids: &[BodyUid],
) -> Result<Vec<BodyView<'a, K::Shape>>, ApiError> {
    doc.chosen_bodies(uids)
}

/// A picked edge's curves (every edge its name gives) in its body's
/// coordinates and the placement that puts them where the design shows
/// them, for the curvature comb (mitcad#2520, `curvature_comb.rs`), which
/// cannot reach the local trait. `item` is a selection as `measure` takes
/// it (`{"body", "edge", "occurrence"}`); anything but an edge is refused.
pub(super) fn picked_edge_curves<K: Kernel>(
    doc: &Document<K>,
    item: &Value,
) -> Result<(Vec<mitcad_model::kernel::Curve3>, Transform), ApiError> {
    let arg: SelectionArg = parse(item.clone(), "an edge")?;
    let resolved = doc.resolve_selection(&arg)?;
    let Some(name @ TopoName::Edge(_)) = &resolved.name else {
        return Err(ApiError(format!("{} is not an edge", arg.describe())));
    };
    let curves = doc
        .kernel()
        .curves_of(&resolved.shape, name)
        .map_err(kernel_error("curvature comb"))?;
    Ok((curves, resolved.placed))
}

/// Where a component's geometry (a sketch's) is in the design: placed by
/// `occurrence` (a path by ids or names), else by the component's only
/// placement; the identity in the root (mitcad#2520).
pub(super) fn component_placement<K: Kernel>(
    doc: &Document<K>,
    owner: ComponentUid,
    occurrence: Option<&str>,
    what: &str,
) -> Result<Transform, ApiError> {
    let path = occurrence
        .map(|text| doc.occurrence_path(text))
        .transpose()?;
    doc.selection_transform(Some(owner), path.as_ref(), what)
}

#[cfg(test)]
mod boundary_split_tests {
    use super::{Measurement, measurement_json, measurement_text};

    // A planar face with holes (mitcad#4132): the measure query gives its
    // outline and its holes apart beside the total; the CLI's text names
    // them after it. A face without holes keeps the total alone.
    #[test]
    fn a_face_with_holes_has_its_outline_and_holes_apart() {
        let inner = 12.0 * std::f64::consts::PI;
        let drilled = Measurement {
            kind: "face".to_owned(),
            area: Some(537.168),
            boundary_length: Some(100.0 + inner),
            outer_boundary_length: Some(100.0),
            inner_boundary_length: Some(inner),
            ..Measurement::default()
        };
        let value = measurement_json(&drilled);
        assert_eq!(value["boundary_length"].as_f64(), Some(100.0 + inner));
        assert_eq!(value["outer_boundary_length"].as_f64(), Some(100.0));
        assert_eq!(value["inner_boundary_length"].as_f64(), Some(inner));
        let mut text = String::new();
        measurement_text(&mut text, "top", &value);
        assert!(
            text.contains(
                "boundary length 137.699112 mm, outer boundary length 100.000000 mm, \
                 inner boundary length 37.699112 mm"
            ),
            "{text}"
        );

        let plain = Measurement {
            kind: "face".to_owned(),
            area: Some(600.0),
            boundary_length: Some(100.0),
            ..Measurement::default()
        };
        let value = measurement_json(&plain);
        assert_eq!(value["boundary_length"].as_f64(), Some(100.0));
        assert!(value.get("outer_boundary_length").is_none());
        assert!(value.get("inner_boundary_length").is_none());
        let mut text = String::new();
        measurement_text(&mut text, "top", &value);
        assert!(!text.contains("outer boundary length"), "{text}");
    }
}

#[cfg(test)]
mod rim_wall_6404_tests {
    use super::{Measurement, measurement_json, measurement_text};

    // A rim that is no circle has the cylindrical face's diameter in a
    // field of its own and no `circle`; the text says it is the cylinder's.
    #[test]
    fn a_rims_wall_is_no_circle_of_the_edge() {
        let rim = Measurement {
            kind: "edge".to_owned(),
            length: Some(19.479367),
            wall_radius: Some(3.1),
            ..Measurement::default()
        };
        let value = measurement_json(&rim);
        assert_eq!(value["wall"]["diameter"].as_f64(), Some(6.2));
        assert_eq!(value["wall"]["radius"].as_f64(), Some(3.1));
        assert_eq!(value["length"].as_f64(), Some(19.479367));
        assert!(value.get("circle").is_none(), "{value}");
        let mut text = String::new();
        measurement_text(&mut text, "rim", &value);
        assert_eq!(
            text,
            "rim (edge): length 19.479367 mm, cylinder radius 3.100000 mm, \
             cylinder diameter 6.200000 mm\n"
        );

        let free = Measurement {
            wall_radius: None,
            ..rim
        };
        let value = measurement_json(&free);
        assert!(value.get("wall").is_none(), "{value}");
    }
}
