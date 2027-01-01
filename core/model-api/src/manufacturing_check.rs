// SPDX-License-Identifier: MIT
//! The `manufacturing_check` query (mitcad#7292, see
//! `reference/construction-measure.md`, "Manufacturing check"): whether the
//! components of bodies can be made by the Manufacturing Method each has,
//! for Inspect › Manufacturing Check and for agents. Per component the
//! method and where it came from, the limits used with where each came
//! from, and what was found: what is wrong in words, how much, what is
//! needed, the cure, and where (faces by name, a box in the design's
//! coordinates).
//!
//! The measuring is shared: the rays, balls and walls of the kept analyses
//! in `mitcad_model::manufacturing`, the print queries `design_review`
//! asks (`print_checks.rs`), the Flat Pattern and the Folding of a sheet,
//! the directions, tools and machines of CNC setups. A file per method:
//! `manufacturing_check/sheet.rs`, `milling.rs`, `printing.rs`,
//! `molding.rs`; the limits in `limits.rs`.
//!
//! What was found of a component is kept by all it depends on (its bodies'
//! shapes and places, the method, the limits, and what the method reads of
//! the design), so that a component that did not change is not worked out
//! again. In a model job its Cancel stops the check, and the query answers
//! that it was cancelled. Nothing in the design changes.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::print::{PrintBody, PrintLocal};
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::exchange::{BodyKind, FacedTriangleMesh, MeshTolerance};
use mitcad_model::expr::LengthUnit;
use mitcad_model::features::OccurrencePath;
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::features::thread::length_text;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::{BoundingBox, FaceInfo, Kernel};
use mitcad_model::manufacturing::limits::LimitGroup;
use mitcad_model::manufacturing::{CylinderFace, Patch, Surface};
use mitcad_model::notice::FeatureError;
use mitcad_model::print_analysis::{ExactFaces, WallError};
use mitcad_model::transform::Transform;
use mitcad_model::{
    AnalysisDef, ComponentMethod, Document, InstanceView, ManufacturingAnalysis,
    ManufacturingMethod,
};
use mitcad_vec3::{Vec3, add_scaled, dot, sub};

mod limits;
mod milling;
mod molding;
mod printing;
mod sheet;

use limits::Limits;

fn yes() -> bool {
    true
}

/// `manufacturing_check`: the fields of a kept check's definition, or its
/// name; a method for every component in place of its own; and whether the
/// components are checked or only listed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ManufacturingQuery {
    /// A kept check's name, instead of the fields of a definition.
    #[serde(default)]
    name: Option<String>,
    /// Empty: every visible solid body.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// Checks as if every component were made so; the design keeps its
    /// methods.
    #[serde(default)]
    method: Option<String>,
    /// The user's limits by their keys.
    #[serde(default)]
    limits: BTreeMap<String, f64>,
    /// A mold's pull direction, as Draft Analysis'.
    #[serde(default)]
    pull: Option<GeomRef>,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    flip: bool,
    /// The project's folder, for its tool libraries.
    #[serde(default)]
    project: Option<String>,
    /// False: the components with their methods and limits, and what is
    /// known of those that did not change since they were checked.
    #[serde(default = "yes")]
    check: bool,
}

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    /// It cannot be made so.
    Problem,
    /// Costly or risky.
    Warning,
    /// A fact worth knowing.
    Info,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Self::Problem => "problem",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

/// What a finding's numbers are, for who reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Measure {
    None,
    Length,
    Angle,
    Area,
    Count,
}

impl Measure {
    fn word(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Length => Some("length"),
            Self::Angle => Some("angle"),
            Self::Area => Some("area"),
            Self::Count => Some("count"),
        }
    }
}

/// Where a finding is: a body's faces (in the kernel's order) and the box
/// round the place in the body's own coordinates.
#[derive(Debug, Clone)]
pub(super) struct Place {
    pub faces: Vec<usize>,
    pub bounds: Option<(Vec3, Vec3)>,
}

impl From<&Patch> for Place {
    fn from(patch: &Patch) -> Self {
        Self {
            faces: patch.faces.clone(),
            bounds: Some((patch.min, patch.max)),
        }
    }
}

/// One thing found.
#[derive(Debug, Clone)]
pub(super) struct Finding {
    /// Its kind for agents, and as a heading of several.
    pub kind: &'static str,
    pub title: &'static str,
    pub level: Level,
    /// What is wrong, how much and what is needed.
    pub message: String,
    /// The cure.
    pub advice: String,
    pub measured: Option<f64>,
    pub needed: Option<f64>,
    pub measure: Measure,
    pub place: Option<Place>,
}

impl Finding {
    pub fn new(
        kind: &'static str,
        title: &'static str,
        level: Level,
        message: impl Into<String>,
        advice: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            title,
            level,
            message: message.into(),
            advice: advice.into(),
            measured: None,
            needed: None,
            measure: Measure::None,
            place: None,
        }
    }

    pub fn measuring(mut self, measure: Measure, measured: f64, needed: Option<f64>) -> Self {
        self.measure = measure;
        self.measured = Some(measured);
        self.needed = needed;
        self
    }

    pub fn at(mut self, place: impl Into<Place>) -> Self {
        self.place = Some(place.into());
        self
    }

    /// At a place known only when there is one.
    pub fn at_place(mut self, place: Option<Place>) -> Self {
        self.place = place;
        self
    }
}

/// A body as the checks measure it: its triangles with their faces, the
/// faces' names and surfaces, in its own coordinates; where it is shown.
pub(super) struct Solid {
    pub body: BodyUid,
    pub placement: Transform,
    /// The occurrence it is shown by; none for the design's own.
    pub occurrence: Option<String>,
    pub faced: FacedTriangleMesh,
    /// The mesh's, mm.
    deviation: f64,
    infos: Vec<FaceInfo>,
    /// By the faces' order; empty where the kernel does not say.
    surfaces: Vec<SurfaceGeometry>,
}

impl Solid {
    fn read<K: Kernel>(
        part: &Part<'_, K>,
        index: usize,
        tolerance: &MeshTolerance,
    ) -> Result<Self, ApiError> {
        let body = &part.bodies[index];
        let kernel = part.doc.kernel();
        let faced = kernel
            .triangle_mesh_faces(body.shape, tolerance)
            .map_err(|e| ApiError(e.to_string()))?;
        part.doc.print_stop()?;
        let infos = kernel.faces(body.shape).unwrap_or_default();
        let surfaces = match kernel.face_geometries(body.shape) {
            // The same faces in the same order.
            Ok(found)
                if found.len() == infos.len()
                    && found.iter().zip(&infos).all(|(a, b)| a.0 == b.names) =>
            {
                found.into_iter().map(|(_, surface)| surface).collect()
            }
            _ => Vec::new(),
        };
        // (A stopped kernel's faces and surfaces are none.)
        part.doc.print_stop()?;
        Ok(Self {
            body: body.uid,
            placement: body.placement,
            occurrence: part.occurrences[index].clone(),
            faced,
            deviation: tolerance.deviation,
            infos,
            surfaces,
        })
    }

    fn surface(&self) -> Surface<'_> {
        Surface::new(&self.faced.mesh, &self.faced.faces)
    }

    /// The exact faces behind the mesh, for the walls of the body `shape` this
    /// is, or with `outside` for the slots round it (mitcad#8036).
    fn exact<K: Kernel>(
        &self,
        kernel: &K,
        shape: &K::Shape,
        outside: bool,
    ) -> Result<ExactFaces<'_>, ApiError> {
        ExactFaces::of(
            kernel,
            shape,
            &self.faced,
            self.deviation,
            &Transform::IDENTITY,
            outside,
        )
        .map_err(|e| ApiError(e.to_string()))
    }

    pub fn surface_of(&self, face: usize) -> Option<&SurfaceGeometry> {
        self.surfaces.get(face)
    }

    /// The faces' surfaces with their order, those known.
    pub fn surfaces(&self) -> impl Iterator<Item = (usize, &SurfaceGeometry)> {
        self.surfaces.iter().enumerate()
    }

    /// The cylindrical faces, each inside or outside its cylinder by the
    /// way its triangles look.
    fn cylinders(&self, surface: &Surface<'_>) -> Vec<CylinderFace> {
        let mut towards: BTreeMap<usize, f64> = BTreeMap::new();
        for t in 0..surface.len() {
            let face = surface.face(t);
            let Some(SurfaceGeometry::Cylinder { origin, axis, .. }) = self.surface_of(face) else {
                continue;
            };
            let Some(normal) = surface.normals[t] else {
                continue;
            };
            let from = sub(surface.places[surface.corners[t][0]], *origin);
            let radial = add_scaled(from, *axis, -dot(from, *axis));
            *towards.entry(face).or_default() += dot(radial, normal) * surface.areas[t];
        }
        towards
            .into_iter()
            .filter_map(|(face, outward)| match self.surface_of(face)? {
                SurfaceGeometry::Cylinder {
                    origin,
                    axis,
                    radius,
                } => Some(CylinderFace {
                    face,
                    origin: *origin,
                    axis: mitcad_vec3::unit(*axis)?,
                    radius: *radius,
                    internal: outward < 0.0,
                }),
                _ => None,
            })
            .collect()
    }

    /// The flat faces' normals and areas.
    fn flats(&self) -> Vec<(Vec3, f64)> {
        self.surfaces
            .iter()
            .zip(&self.infos)
            .filter_map(|(surface, info)| match surface {
                SurfaceGeometry::Plane { normal, .. } => Some((*normal, info.area)),
                _ => None,
            })
            .collect()
    }

    /// A finding as the answer has it: its places by the faces' names, its
    /// box where the design shows the body.
    fn json(&self, finding: &Finding) -> Value {
        let mut value = finding_json(finding);
        let mut places = Vec::new();
        let place = |kind: &str, name: Option<&String>| {
            let mut place = json!({"kind": kind, "body": self.body});
            if let Some(name) = name {
                place["name"] = json!(name);
            }
            if let Some(occurrence) = &self.occurrence {
                place["occurrence"] = json!(occurrence);
            }
            place
        };
        if let Some(found) = &finding.place {
            for face in &found.faces {
                if let Some(name) = self.infos.get(*face).and_then(|f| f.names.first()) {
                    places.push(place("face", Some(name)));
                }
            }
            if let Some((min, max)) = found.bounds
                && min[0] <= max[0]
            {
                let (min, max) = placed_box(&self.placement, min, max);
                value["min"] = json!(min);
                value["max"] = json!(max);
            }
        }
        if places.is_empty() {
            places.push(place("body", None));
        }
        value["body"] = json!(self.body);
        value["places"] = json!(places);
        value
    }
}

/// A box moved with a placement: the box round its corners.
fn placed_box(placement: &Transform, min: Vec3, max: Vec3) -> (Vec3, Vec3) {
    let corners: Vec<Vec3> = BoundingBox { min, max }
        .corners()
        .map(|c| placement.apply_point(c))
        .collect();
    let least = std::array::from_fn(|a| corners.iter().map(|c| c[a]).fold(f64::INFINITY, f64::min));
    let most = std::array::from_fn(|a| {
        corners
            .iter()
            .map(|c| c[a])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    (least, most)
}

fn finding_json(finding: &Finding) -> Value {
    json!({
        "kind": finding.kind,
        "title": finding.title,
        "level": finding.level.word(),
        "message": finding.message,
        "advice": finding.advice,
        "measured": finding.measured,
        "needed": finding.needed,
        "measure": finding.measure.word(),
        "places": [],
    })
}

/// A component as one check has it: its bodies to check, where they are
/// shown, and what was asked.
pub(super) struct Part<'a, K: Kernel> {
    pub doc: &'a Document<K>,
    pub component: ComponentUid,
    pub bodies: Vec<PrintBody<'a, K::Shape>>,
    pub occurrences: Vec<Option<String>>,
    pub def: &'a ManufacturingAnalysis,
    pub project: Option<&'a str>,
    pub instances: &'a [InstanceView],
    pub unit: LengthUnit,
}

/// Walls that were not measured: the job was cancelled, or the kernel could
/// not.
pub(super) fn unmeasured(error: WallError) -> ApiError {
    match error {
        WallError::Cancelled => stopped(mitcad_model::Cancelled),
        WallError::Unmeasured(error) => ApiError(error),
    }
}

impl<K: Kernel> Part<'_, K> {
    /// A length as the messages show it, to a hundredth of a millimetre.
    pub fn length(&self, mm: f64) -> String {
        // (A nonbreaking space between the number and its unit.)
        length_text((mm * 1000.0).round() / 1000.0, self.unit).replace(' ', "\u{a0}")
    }

    /// A length needed, rounded up so that what is said is enough.
    pub fn at_least(&self, mm: f64) -> String {
        self.length((mm * 100.0 - 1e-6).ceil() / 100.0)
    }

    pub fn cancelled(&self) -> impl Fn() -> bool + Sync + use<K> {
        let monitor = self.doc.monitor().cloned();
        move || monitor.as_ref().is_some_and(|m| m.is_cancelled())
    }
}

/// A work of the leaves that stopped because the job was cancelled.
pub(super) fn stopped(_: mitcad_model::Cancelled) -> ApiError {
    ApiError::from(mitcad_model::ModelError::Cancelled)
}

/// What a method found, and what it says besides (how it chose the pull).
#[derive(Default)]
pub(super) struct Checked {
    pub findings: Vec<Value>,
    pub notes: Vec<String>,
    /// A mold's pull in design coordinates, and whether it was picked.
    pub pull: Option<(Vec3, bool)>,
}

/// The findings kept, by all they depend on.
#[derive(Default)]
struct Kept {
    entries: Mutex<VecDeque<(u128, Arc<Value>)>>,
}

/// More components than a check is likely to have.
const KEPT: usize = 512;

impl Kept {
    fn found(&self, key: u128) -> Option<Arc<Value>> {
        let entries = self.entries.lock().ok()?;
        entries
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, value)| Arc::clone(value))
    }

    fn is_empty(&self) -> bool {
        self.entries.lock().is_ok_and(|entries| entries.is_empty())
    }

    fn keep(&self, key: u128, value: Arc<Value>) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|(k, _)| *k != key);
            entries.push_back((key, value));
            while entries.len() > KEPT {
                entries.pop_front();
            }
        }
    }
}

/// The methods' checks.
fn group_of(method: ManufacturingMethod) -> Option<LimitGroup> {
    Some(match method {
        ManufacturingMethod::SheetMetal => LimitGroup::Sheet,
        ManufacturingMethod::Milling => LimitGroup::Milling,
        ManufacturingMethod::Printing => LimitGroup::Printing,
        ManufacturingMethod::Molding => LimitGroup::Molding,
        ManufacturingMethod::Turning
        | ManufacturingMethod::CutToLength
        | ManufacturingMethod::Other => return None,
    })
}

/// The document's method of the Manufacturing Check, as an extension trait
/// (mitcad#777).
pub(super) trait ManufacturingOps<K: Kernel> {
    fn manufacturing_check_json(&self, query: &ManufacturingQuery) -> Result<Value, ApiError>;
}

/// The check asked for: a kept one by its name, or the query's own.
fn definition<K: Kernel>(
    doc: &Document<K>,
    query: &ManufacturingQuery,
) -> Result<ManufacturingAnalysis, ApiError> {
    let Some(name) = &query.name else {
        let def = ManufacturingAnalysis {
            bodies: query.bodies.clone(),
            limits: query.limits.clone(),
            pull: query.pull.clone(),
            occurrence: query.occurrence.clone(),
            flip: query.flip,
        };
        def.check().map_err(ApiError)?;
        return Ok(def);
    };
    if !query.bodies.is_empty() || !query.limits.is_empty() || query.pull.is_some() {
        return Err(ApiError(
            "give a kept check's name or the bodies, the limits and the pull, not both".to_owned(),
        ));
    }
    let analysis = doc
        .analyses()
        .iter()
        .find(|a| &a.name == name)
        .ok_or_else(|| ApiError(format!("there is no analysis {name}")))?;
    match &analysis.def {
        AnalysisDef::Manufacturing(def) => Ok(def.clone()),
        _ => Err(ApiError(format!("{name} is not a manufacturing check"))),
    }
}

/// The components to check, each with its bodies in the order given, and
/// what is left out with why.
struct Listed {
    parts: Vec<(ComponentUid, Vec<BodyUid>)>,
    left_out: Vec<Value>,
}

fn listed<K: Kernel>(
    doc: &Document<K>,
    def: &ManufacturingAnalysis,
    instances: &[InstanceView],
) -> Listed {
    let every = def.bodies.is_empty();
    let bodies: Vec<BodyUid> = if every {
        let mut shown = Vec::new();
        for instance in instances.iter().filter(|i| i.visible) {
            if !shown.contains(&instance.body) {
                shown.push(instance.body);
            }
        }
        shown
    } else {
        def.bodies.clone()
    };
    let mut out = Listed {
        parts: Vec::new(),
        left_out: Vec::new(),
    };
    for body in bodies {
        let Some(component) = doc.body_component(body) else {
            continue;
        };
        let kind = doc
            .body_shape(body)
            .and_then(|shape| doc.kernel().body_kind(shape).ok())
            .unwrap_or(BodyKind::Solid);
        // A picked mesh body is checked as what it is; of all bodies only
        // the solid ones are.
        let taken = match kind {
            BodyKind::Solid => true,
            BodyKind::Mesh => !every,
            BodyKind::Sheet | BodyKind::Empty => false,
        };
        if !taken {
            if !every {
                out.left_out.push(json!({
                    "body": body, "name": doc.body_name(body), "why": "not_solid"}));
            }
            continue;
        }
        match out.parts.iter_mut().find(|(c, _)| *c == component) {
            Some((_, of)) => of.push(body),
            None => out.parts.push((component, vec![body])),
        }
    }
    out.parts.retain(|(component, _)| {
        let made = doc.manufacturing_method(*component, None) != ComponentMethod::NotMade;
        if !made {
            out.left_out.push(json!({
                "component": component,
                "name": doc.assembly().name(*component),
                "why": "purchased"}));
        }
        made
    });
    out
}

impl<K: Kernel> ManufacturingOps<K> for Document<K> {
    fn manufacturing_check_json(&self, query: &ManufacturingQuery) -> Result<Value, ApiError> {
        let def = definition(self, query)?;
        if let Err(error) = self.manufacturing_analysis_check(&def) {
            return Ok(json!({"error": error}));
        }
        let asked = match &query.method {
            None => None,
            Some(text) => Some(ManufacturingMethod::parse(text).ok_or_else(|| {
                let all: Vec<&str> = ManufacturingMethod::ALL
                    .iter()
                    .map(|m| m.as_str())
                    .collect();
                ApiError(format!(
                    "{text} is no manufacturing method; the methods are {}",
                    all.join(", ")
                ))
            })?),
        };
        let instances = self.instances();
        let Listed { parts, left_out } = listed(self, &def, &instances);
        let mut components = Vec::with_capacity(parts.len());
        for (component, uids) in parts {
            self.print_stop()?;
            let bodies = match self.print_bodies(&uids) {
                Ok(bodies) => bodies,
                Err(error) => return Ok(json!({"error": error})),
            };
            let occurrences = uids
                .iter()
                .map(|uid| shown_by(&instances, *uid))
                .collect::<Vec<_>>();
            let own = self.manufacturing_method(component, None);
            let (method, from) = match (asked, own) {
                (Some(method), _) => (Some(method), "query"),
                (None, ComponentMethod::Chosen(method)) => (Some(method), "chosen"),
                (None, ComponentMethod::Automatic(method)) => (Some(method), "automatic"),
                (None, _) => (None, "none"),
            };
            let part = Part {
                doc: self,
                component,
                bodies,
                occurrences,
                def: &def,
                project: query.project.as_deref(),
                instances: &instances,
                unit: self.parameters().context().default_length_unit,
            };
            let mut value = json!({
                "component": component,
                "name": self.assembly().name(component),
                "bodies": uids,
                "method": method.map(ManufacturingMethod::as_str),
                "method_from": from,
                "method_text": match asked {
                    Some(method) => method.as_str().to_owned(),
                    None => own.text(),
                },
                "limits": [],
                "findings": [],
                "problems": 0,
                "warnings": 0,
                "notes": [],
            });
            match method.map(|m| (m, group_of(m))) {
                None => value["status"] = json!("choose_method"),
                Some((_, None)) => value["status"] = json!("not_checked"),
                Some((_, Some(group))) => check_part(&part, group, query.check, &mut value)?,
            }
            components.push(value);
        }
        // Those with findings first, the worst before.
        let count = |value: &Value, key: &str| value[key].as_u64().unwrap_or_default();
        components.sort_by_key(|v| std::cmp::Reverse((count(v, "problems"), count(v, "warnings"))));
        let total = |key: &str| components.iter().map(|v| count(v, key)).sum::<u64>();
        Ok(json!({
            "problems": total("problems"),
            "warnings": total("warnings"),
            "components": components,
            "left_out": left_out,
        }))
    }
}

/// The occurrence a body is shown by, as Print Analysis takes it: its first
/// shown placement, else its first.
fn shown_by(instances: &[InstanceView], body: BodyUid) -> Option<String> {
    let of = |i: &&InstanceView| i.body == body;
    instances
        .iter()
        .filter(of)
        .find(|i| i.visible)
        .or_else(|| instances.iter().find(of))
        .filter(|i| !i.path.is_empty())
        .map(|i| OccurrencePath(i.path.clone()).to_string())
}

/// A component with a method that has checks: its limits, and with `run`
/// what the check finds.
fn check_part<K: Kernel>(
    part: &Part<'_, K>,
    group: LimitGroup,
    run: bool,
    value: &mut Value,
) -> Result<(), ApiError> {
    // What the method reads of the design; it is part of what the findings
    // are kept by.
    let prepared = match group {
        LimitGroup::Sheet => sheet::prepare(part).map(Prepared::Sheet),
        LimitGroup::Milling => milling::prepare(part).map(Prepared::Milling),
        LimitGroup::Printing => printing::prepare(part).map(Prepared::Printing),
        LimitGroup::Molding => molding::prepare(part).map(Prepared::Molding),
    };
    let prepared = match prepared {
        Ok(prepared) => prepared,
        Err(error) => return failed(part, error, value),
    };
    value["limits"] = prepared.limits().json();
    let kept = part.doc.side_cache::<Kept>();
    if !run && kept.is_empty() {
        value["status"] = json!("waiting");
        return Ok(());
    }
    let mut fp = Fingerprint::new("manufacturing-check-v1");
    for (body, occurrence) in part.bodies.iter().zip(&part.occurrences) {
        fp.str(&body.uid.to_string()).u128(body.version);
        fp.str(&json!([body.placement, occurrence]).to_string());
    }
    fp.str(part.unit.symbol());
    fp.str(&format!("{group:?}"));
    fp.str(&prepared.limits().json().to_string());
    fp.str(&prepared.inputs(part)?.to_string());
    let key = fp.finish();
    let (found, again) = match kept.found(key) {
        Some(found) => (found, true),
        // Listed only: what is known of it, and nothing worked out.
        None if !run => {
            value["status"] = json!("waiting");
            return Ok(());
        }
        None => {
            let run = || match &prepared {
                Prepared::Sheet(p) => sheet::check(part, p),
                Prepared::Milling(p) => milling::check(part, p),
                Prepared::Printing(p) => printing::check(part, p),
                Prepared::Molding(p) => molding::check(part, p),
            };
            // A cancel stops the kernel inside its operations too: the
            // triangles of a large flat face with many holes take seconds.
            let checked = match part.doc.monitor() {
                Some(monitor) => part.doc.kernel().interruptible(monitor, run),
                None => run(),
            };
            // What a stopped operation answered is no finding, and nothing
            // of it is kept.
            part.doc.print_stop()?;
            let checked = match checked {
                Ok(checked) => checked,
                Err(error) => return failed(part, error, value),
            };
            let mut found = json!({"findings": checked.findings, "notes": checked.notes});
            if let Some((pull, picked)) = checked.pull {
                found["pull"] = json!({
                    "direction": pull,
                    "from": if picked { "given" } else { "automatic" },
                });
            }
            let found = Arc::new(found);
            kept.keep(key, Arc::clone(&found));
            (found, false)
        }
    };
    for field in ["findings", "notes", "pull"] {
        if let Some(of) = found.get(field) {
            value[field] = of.clone();
        }
    }
    let count = |level: Level| {
        found["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["level"] == level.word())
            .count()
    };
    let (problems, warnings) = (count(Level::Problem), count(Level::Warning));
    value["problems"] = json!(problems);
    value["warnings"] = json!(warnings);
    value["status"] = json!(if problems + warnings == 0 {
        "no_problems"
    } else {
        "findings"
    });
    // Nothing of it changed since the last check.
    value["unchanged"] = json!(again);
    Ok(())
}

/// A check that could not be done says why; a cancelled one ends the query.
fn failed<K: Kernel>(
    part: &Part<'_, K>,
    error: ApiError,
    value: &mut Value,
) -> Result<(), ApiError> {
    if part.doc.monitor().is_some_and(|m| m.is_cancelled()) {
        return Err(error);
    }
    value["status"] = json!("failed");
    value["error"] = json!(FeatureError::from_text(&error.0).message);
    Ok(())
}

/// What a method read of the design before its check.
enum Prepared {
    Sheet(sheet::Prepared),
    Milling(milling::Prepared),
    Printing(printing::Prepared),
    Molding(molding::Prepared),
}

impl Prepared {
    fn limits(&self) -> &Limits {
        match self {
            Self::Sheet(p) => &p.limits,
            Self::Milling(p) => &p.limits,
            Self::Printing(p) => &p.limits,
            Self::Molding(p) => &p.limits,
        }
    }

    /// What the findings depend on besides the bodies and the limits.
    fn inputs<K: Kernel>(&self, part: &Part<'_, K>) -> Result<Value, ApiError> {
        Ok(match self {
            Self::Sheet(p) => p.inputs(part),
            Self::Milling(p) => p.inputs.clone(),
            Self::Printing(p) => p.inputs(part)?,
            Self::Molding(p) => p.inputs.clone(),
        })
    }
}
