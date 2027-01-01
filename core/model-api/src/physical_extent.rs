// SPDX-License-Identifier: MIT
//! The extent in Physical Properties (mitcad#1095, reference/construction-measure.md "Physical
//! Properties", the `properties` row): which bodies a `properties` query
//! covers (the bodies asked for, the bodies of the components asked for
//! with their sub-components', else every body), each with the occurrences
//! that place it in the design; a body's box along the design's axes at
//! one placement and its face, edge and vertex counts; and their totals.
//! The placed masses and centres (mitcad#1110): each body's physical
//! properties computed once per density and moved to its placements
//! ([`PlacedProperties`]), shared by the `properties` query (`analysis.rs`)
//! and the `center_of_mass` query (`center_of_mass.rs`), so that both
//! count the same bodies at the same places.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::accepted_overlaps::measured_in_job;
use mitcad_model::analysis::{self, PhysicalProperties};
use mitcad_model::features::{FeatureDef, OccurrencePath};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::internal::features::is_mesh;
use mitcad_model::kernel::{BoundingBox, Kernel, KernelError, TopologyCounts};
use mitcad_model::parameters::ParamId;
use mitcad_model::transform::Transform;
use mitcad_model::{AppliedMass, MassOverride, MassTarget, ResolvedMass, overridden_properties};
use mitcad_model::{BodyView, Document, InstanceView};

/// A component of a `properties` query's `components`: its uid or name, or
/// `{"component": …, "occurrence": …}` with either or both: `occurrence`
/// (a path from the root by uids, `"O1/O4"`, or by names, `"Arm:1/Pin:2"`)
/// places the component, which then counts only as placed there; without
/// it, every placement of the component counts.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum ComponentArg {
    Name(String),
    Fields(ComponentFields),
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ComponentFields {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    occurrence: Option<String>,
}

/// A place of a body in the design: an occurrence path and the transform
/// from the body's component's coordinates into the design's.
#[derive(Debug, Clone)]
pub(super) struct Placement {
    pub transform: Transform,
    /// The occurrences from the root down to the body's component; empty
    /// for the root's own bodies.
    pub path: Vec<OccurrenceUid>,
    /// The occurrences' names joined by `/` (`Arm:1/Pin:2`); empty for the
    /// root's bodies.
    pub path_name: String,
    /// How much of the path the query measures whole (mitcad#5822): the
    /// depth of the component asked for (0 for the whole design; past the
    /// path for a body asked for alone), from which down the components'
    /// and occurrences' mass overrides count
    /// ([`mitcad_model::Document::applied_mass_override`]).
    pub from: usize,
}

impl Placement {
    /// A body placed nowhere, in its own coordinates.
    pub const OWN: Placement = Placement {
        transform: Transform::IDENTITY,
        path: Vec::new(),
        path_name: String::new(),
        from: 0,
    };

    fn of(instance: &InstanceView, from: usize) -> Self {
        Self {
            transform: instance.transform,
            path: instance.path.clone(),
            path_name: instance.path_name.clone(),
            from,
        }
    }

    /// The occurrence path for [`Document::body_material`]: none for the
    /// root's bodies.
    pub fn material_path(&self) -> Option<&[OccurrenceUid]> {
        (!self.path.is_empty()).then_some(self.path.as_slice())
    }
}

/// The bodies' placements a query takes, each occurrence path of a body
/// once (a body asked for and in a component asked for counts once there,
/// measured as the widest of them measures it).
#[derive(Default)]
struct Placements {
    found: BTreeMap<BodyUid, Vec<Placement>>,
    seen: BTreeSet<(BodyUid, Vec<OccurrenceUid>)>,
}

impl Placements {
    fn add(&mut self, instance: &InstanceView, from: usize) {
        if self.seen.insert((instance.body, instance.path.clone())) {
            self.found
                .entry(instance.body)
                .or_default()
                .push(Placement::of(instance, from));
        } else if let Some(kept) = self
            .found
            .get_mut(&instance.body)
            .and_then(|kept| kept.iter_mut().find(|p| p.path == instance.path))
        {
            kept.from = kept.from.min(from);
        }
    }

    /// A body's placements, taken out (none: placed nowhere here).
    fn take(&mut self, body: BodyUid) -> Option<Vec<Placement>> {
        self.found.remove(&body)
    }
}

/// What a `properties` query covers.
pub(super) struct PropertiesScope<'a, S> {
    /// Each body once, with the placements the query takes, in the
    /// assembly's order (empty: the body is placed nowhere, its own
    /// coordinates are taken).
    pub bodies: Vec<(BodyView<'a, S>, Vec<Placement>)>,
    /// The components asked for: `uid`, `name` and, when given, the
    /// `occurrence` (its path name).
    pub components: Vec<Value>,
    /// The bodies left out though every body, or their component, was
    /// asked for: wings that only are references (mitcad#7196).
    pub left_out: Vec<BodyUid>,
}

/// A body's box and counts; what the kernel cannot give is left out.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Extent {
    pub bbox: Option<BoundingBox>,
    pub counts: Option<TopologyCounts>,
}

impl Extent {
    /// Adds `bbox` and `faces`, `edges`, `vertices` to a body's (or the
    /// total's) JSON.
    pub fn write(&self, value: &mut Value) {
        if let Some(bbox) = &self.bbox {
            value["bbox"] = bbox_json(bbox);
        }
        if let Some(counts) = &self.counts {
            value["faces"] = json!(counts.faces);
            value["edges"] = json!(counts.edges);
            value["vertices"] = json!(counts.vertices);
        }
    }

    /// Takes in a body's: the box around both, the counts summed (of the
    /// bodies that have them).
    pub fn add(&mut self, other: &Extent) {
        if let Some(b) = &other.bbox {
            self.bbox = Some(self.bbox.map_or(*b, |a| a.union(b)));
        }
        if let Some(c) = &other.counts {
            let sum = self.counts.unwrap_or_default();
            self.counts = Some(TopologyCounts {
                faces: sum.faces + c.faces,
                edges: sum.edges + c.edges,
                vertices: sum.vertices + c.vertices,
            });
        }
    }
}

fn bbox_json(b: &BoundingBox) -> Value {
    // + 0.0 turns -0.0 into 0.0.
    let v = |p: [f64; 3]| p.map(|x| x + 0.0);
    let size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
    json!({"min": v(b.min), "max": v(b.max), "size": v(size)})
}

/// Properties placed by `t`: the centre of mass and the principal axes
/// moved, the inertia tensor turned into the design's axes (L I Lᵀ). Mass,
/// volume, area and the principal moments stay: occurrences place their
/// components rigidly.
fn placed(p: &PhysicalProperties, t: &Transform) -> PhysicalProperties {
    let l = &t.linear;
    let mut moved = *p;
    moved.center_of_mass = t.apply_point(p.center_of_mass);
    moved.inertia = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            (0..3)
                .map(|a| {
                    (0..3)
                        .map(|b| l[i][a] * p.inertia[a][b] * l[j][b])
                        .sum::<f64>()
                })
                .sum()
        })
    });
    moved.principal_axes = p.principal_axes.map(|axis| t.apply_vector(axis));
    moved
}

/// The bodies' physical properties at their placements (mitcad#1110):
/// each body's computed once per density, in its component's coordinates,
/// and then moved to each placement.
pub(super) struct PlacedProperties<'d, K: Kernel> {
    doc: &'d Document<K>,
    computed: BTreeMap<(BodyUid, u64), PhysicalProperties>,
}

impl<'d, K: Kernel> PlacedProperties<'d, K> {
    pub fn new(doc: &'d Document<K>) -> Self {
        Self {
            doc,
            computed: BTreeMap::new(),
        }
    }

    /// The properties of body `uid` (`shape`, named `name` in an error)
    /// with `density` (g/cm³) at `placement`.
    pub fn at(
        &mut self,
        uid: BodyUid,
        shape: &K::Shape,
        name: &str,
        density: f64,
        placement: &Placement,
    ) -> Result<PhysicalProperties, ApiError> {
        let key = (uid, density.to_bits());
        let local = match self.computed.get(&key) {
            Some(found) => *found,
            None => {
                // (A job's Cancel stops it, mitcad#7910.)
                let found = measured_in_job(self.doc, || {
                    self.doc
                        .kernel()
                        .physical_properties(shape, density)
                        .map_err(|e| ApiError(format!("{name}: {e}")))
                })?;
                self.computed.insert(key, found);
                found
            }
        };
        Ok(placed(&local, &placement.transform))
    }
}

/// A body placement a total counts (mitcad#5822), as the caller measures
/// it.
pub(super) struct Counted<'a, S> {
    pub uid: BodyUid,
    pub shape: &'a S,
    pub name: &'a str,
    pub placement: &'a Placement,
    /// g/cm³ of the material it has there; none without one.
    pub density: Option<f64>,
}

/// A placement's values with the mass overrides resolved.
pub(super) struct RowMass {
    /// At its density, or at 1 g/cm³ without one (its volume's center).
    pub calculated: PhysicalProperties,
    /// Its body's own override (at this placement or everywhere).
    pub own: Option<(AppliedMass, ResolvedMass)>,
    /// The group (a component's or an occurrence's override) that stands
    /// for it in the totals.
    pub covered_by: Option<usize>,
    pub density: Option<f64>,
}

impl RowMass {
    /// What it weighs on its own: its override's values, else the
    /// calculated ones with a material; none without either.
    pub fn own_values(&self) -> Option<(&PhysicalProperties, bool, bool)> {
        match &self.own {
            Some((_, resolved)) => Some((
                &resolved.properties,
                resolved.center_known,
                resolved.inertia_known,
            )),
            None => self.density.map(|_| (&self.calculated, true, true)),
        }
    }
}

/// A component's or an occurrence's override where it stands for its
/// bodies, once.
pub(super) struct GroupMass {
    pub applied: AppliedMass,
    /// The occurrences that place the overridden component.
    pub prefix: Vec<OccurrenceUid>,
    /// The rows it stands for.
    pub rows: Vec<usize>,
    pub resolved: ResolvedMass,
    /// Its bodies' own values together, when each has a mass.
    pub calculated: Option<PhysicalProperties>,
}

/// The placements' values with the overrides resolved, and what stands
/// for them.
pub(super) struct Resolution {
    pub rows: Vec<RowMass>,
    pub groups: Vec<GroupMass>,
}

/// What a total over a [`Resolution`] counts.
#[derive(Default)]
pub(super) struct Totals {
    /// The mass-bearing parts: the rows not covered with a mass, and the
    /// groups.
    pub parts: Vec<PhysicalProperties>,
    /// Placements counted: those with a mass and those covered.
    pub counted: usize,
    /// Placements without a material, an override or a covering one.
    pub without_material: usize,
    /// Parts whose center or inertia neither was given nor could be
    /// estimated.
    pub center_unknown: usize,
    pub inertia_unknown: usize,
    /// Overrides counted (the bodies' and the groups').
    pub overridden: usize,
}

impl Resolution {
    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for row in &self.rows {
            if row.covered_by.is_some() {
                totals.counted += 1;
                continue;
            }
            match row.own_values() {
                Some((values, center, inertia)) => {
                    totals.parts.push(*values);
                    totals.counted += 1;
                    totals.overridden += usize::from(row.own.is_some());
                    totals.center_unknown += usize::from(!center);
                    totals.inertia_unknown += usize::from(!inertia);
                }
                None => totals.without_material += 1,
            }
        }
        for group in &self.groups {
            totals.parts.push(group.resolved.properties);
            totals.overridden += 1;
            totals.center_unknown += usize::from(!group.resolved.center_known);
            totals.inertia_unknown += usize::from(!group.resolved.inertia_known);
        }
        totals
    }

    /// The mass a row adds to the total (`counted_mass`): its own, or for
    /// the first row of a group the group's and 0 for the others; none
    /// without a mass.
    pub fn counted_mass(&self, row: usize) -> Option<f64> {
        let found = &self.rows[row];
        match found.covered_by {
            Some(group) => {
                let group = &self.groups[group];
                Some(if group.rows.first() == Some(&row) {
                    group.resolved.properties.mass
                } else {
                    0.0
                })
            }
            None => found.own_values().map(|(values, _, _)| values.mass),
        }
    }
}

/// Resolves the mass overrides of `counted` (mitcad#5822): each body's
/// own override where no component's or occurrence's stands for it, each
/// of those once with its estimate from the bodies it covers (their own
/// values when each has a mass, else their volumes at one density).
pub(super) fn resolve_masses<K: Kernel>(
    doc: &Document<K>,
    computed: &mut PlacedProperties<'_, K>,
    counted: &[Counted<'_, K::Shape>],
) -> Result<Resolution, ApiError> {
    let mut rows = Vec::with_capacity(counted.len());
    let mut groups: Vec<GroupMass> = Vec::new();
    let mut by_group: BTreeMap<(Vec<OccurrenceUid>, Vec<BodyUid>), usize> = BTreeMap::new();
    for (i, c) in counted.iter().enumerate() {
        let path = &c.placement.path;
        let applied = doc.applied_mass_override(c.uid, path, c.placement.from);
        // A body that counts nowhere (no material, no override) is not
        // measured: the totals leave it out.
        let calculated = if c.density.is_some() || applied.is_some() {
            computed.at(
                c.uid,
                c.shape,
                c.name,
                c.density.unwrap_or(1.0),
                c.placement,
            )?
        } else {
            PhysicalProperties {
                volume: 0.0,
                area: 0.0,
                mass: 0.0,
                center_of_mass: [0.0; 3],
                inertia: [[0.0; 3]; 3],
                principal_moments: [0.0; 3],
                principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            }
        };
        let mut row = RowMass {
            calculated,
            own: None,
            covered_by: None,
            density: c.density,
        };
        match applied.as_ref().map(|a| (a, a.group(path))) {
            Some((applied, Some(key))) => {
                let group = *by_group.entry(key.clone()).or_insert_with(|| {
                    groups.push(GroupMass {
                        applied: applied.clone(),
                        prefix: key.0,
                        rows: Vec::new(),
                        resolved: overridden_properties(&applied.value, None, &Transform::IDENTITY),
                        calculated: None,
                    });
                    groups.len() - 1
                });
                groups[group].rows.push(i);
                row.covered_by = Some(group);
                // Its own override still shows on its own, as when it is
                // measured alone.
                if let Some(own) = doc.applied_mass_override(c.uid, path, usize::MAX) {
                    let resolved = overridden_properties(
                        &own.value,
                        Some(&calculated),
                        &c.placement.transform,
                    );
                    row.own = Some((own, resolved));
                }
            }
            Some((applied, None)) => {
                let resolved = overridden_properties(
                    &applied.value,
                    Some(&calculated),
                    &c.placement.transform,
                );
                row.own = Some((applied.clone(), resolved));
            }
            None => {}
        }
        rows.push(row);
    }
    for group in &mut groups {
        let weighed: Option<Vec<PhysicalProperties>> = group
            .rows
            .iter()
            .map(|&i| rows[i].own_values().map(|(values, _, _)| *values))
            .collect();
        group.calculated = weighed.as_deref().map(analysis::combine);
        let estimate = match &group.calculated {
            Some(calculated) => *calculated,
            // A body without a mass: their volumes at one density.
            None => {
                let mut uniform = Vec::with_capacity(group.rows.len());
                for &i in &group.rows {
                    let c = &counted[i];
                    uniform.push(computed.at(c.uid, c.shape, c.name, 1.0, c.placement)?);
                }
                analysis::combine(&uniform)
            }
        };
        group.resolved = overridden_properties(
            &group.applied.value,
            Some(&estimate),
            &doc.path_transform(&group.prefix),
        );
    }
    Ok(Resolution { rows, groups })
}

/// A mass override's target as the commands take it: `body` (with
/// `occurrence`, a path by uids, for one placement), `component` or
/// `occurrence`; with `name`, what the user calls it.
pub(super) fn mass_target_json<K: Kernel>(doc: &Document<K>, target: &MassTarget) -> Value {
    let path = |path: &[OccurrenceUid]| OccurrencePath(path.to_vec()).to_string();
    let mut value = match target {
        MassTarget::Body(body) => json!({"body": body}),
        MassTarget::BodyAt(body, at) => json!({"body": body, "occurrence": path(at)}),
        MassTarget::Component(component) => json!({"component": component}),
        MassTarget::Occurrence(at) => {
            let mut value = json!({"occurrence": path(at)});
            if let Some(o) = at.last().and_then(|o| doc.assembly().occurrence(*o)) {
                value["component"] = json!(o.component);
            }
            value
        }
    };
    value["name"] = json!(doc.mass_target_name(target));
    value
}

/// A stored override's values as the command takes them: `mass` (kg),
/// `center` (mm) and `inertia` (`ixx` … `iyz`, kg mm²), in the target's
/// own coordinates.
pub(super) fn mass_values_json(value: &MassOverride) -> Value {
    let mut stored = json!({"mass": value.mass});
    if let Some(center) = value.center {
        stored["center"] = json!(center);
    }
    if let Some(inertia) = &value.inertia {
        let [xx, yy, zz, xy, xz, yz] = MassOverride::six(inertia);
        stored["inertia"] =
            json!({"ixx": xx, "iyy": yy, "izz": zz, "ixy": xy, "ixz": xz, "iyz": yz});
    }
    stored
}

/// The linked component whose design gives an override (`inherited`,
/// mitcad#8185).
pub(super) fn inherited_from_json<K: Kernel>(doc: &Document<K>, from: ComponentUid) -> Value {
    json!({"component": from, "name": doc.assembly().name(from)})
}

/// What a resolved override says of itself (`mass_override`): its
/// `target` (with the `bodies` of it that it stands for, when not all), the
/// `stored` values, which values are `manual` (`mass`, `center`,
/// `inertia`), which are `unavailable` (neither given nor to be estimated:
/// no volume), and `inherited` when a linked design gives it.
pub(super) fn mass_override_json<K: Kernel>(
    doc: &Document<K>,
    applied: &AppliedMass,
    resolved: &ResolvedMass,
) -> Value {
    let mut manual = vec!["mass"];
    if applied.value.center.is_some() {
        manual.push("center");
    }
    if applied.value.inertia.is_some() {
        manual.push("inertia");
    }
    let mut unavailable = Vec::new();
    if !resolved.center_known {
        unavailable.push("center");
    }
    if !resolved.inertia_known {
        unavailable.push("inertia");
    }
    let mut target = mass_target_json(doc, &applied.target);
    if !applied.part.is_empty() {
        target["bodies"] = json!(applied.part);
        target["name"] = json!(doc.applied_mass_name(applied));
    }
    let mut value = json!({
        "target": target,
        "stored": mass_values_json(&applied.value),
        "manual": manual,
    });
    if !unavailable.is_empty() {
        value["unavailable"] = json!(unavailable);
    }
    if let Some(from) = applied.inherited {
        value["inherited"] = inherited_from_json(doc, from);
    }
    value
}

/// What the Properties window names, groups and highlights a placed body
/// by (mitcad#1816): its component (`component`, `component_name` and
/// `component_bodies`, the component's own body count without a wing that is
/// only its structure's reference (mitcad#7196); none for the root's
/// bodies), its occurrence path by uids (`path`, `O1/O4`; none for the
/// root's), and `part`, a placed part's definition with its values (the
/// source, row, parameters, ends and cuts) and the body's index as text,
/// the same for bodies of equal parts.
pub(super) struct BodyIdentities {
    counts: BTreeMap<ComponentUid, usize>,
}

impl BodyIdentities {
    pub fn new<K: Kernel>(doc: &Document<K>) -> Self {
        let mut counts = BTreeMap::new();
        for view in doc.bodies() {
            if doc.is_reference_body(view.uid) {
                continue;
            }
            if let Some(component) = doc.body_component(view.uid) {
                *counts.entry(component).or_insert(0) += 1;
            }
        }
        Self { counts }
    }

    pub fn write<K: Kernel>(
        &self,
        doc: &Document<K>,
        uid: BodyUid,
        placement: &Placement,
        value: &mut Value,
    ) {
        if let Some(component) = doc.body_component(uid).filter(|c| !c.is_root()) {
            value["component"] = json!(component);
            value["component_name"] = json!(doc.assembly().name(component));
            value["component_bodies"] = json!(self.counts.get(&component).copied().unwrap_or(1));
        }
        if !placement.path.is_empty() {
            value["path"] = json!(OccurrencePath(placement.path.clone()).to_string());
        }
        if let Some(part) = part_key(doc, uid) {
            value["part"] = json!(part);
        }
    }
}

/// A body of a placed part (`derived_part`): its definition with the
/// parameters' values in place of their ids and without the joinery's
/// partners, and the body's index; none for another body.
fn part_key<K: Kernel>(doc: &Document<K>, uid: BodyUid) -> Option<String> {
    let entry = doc.feature(uid.feature)?;
    let FeatureDef::DerivedPart(def) = &entry.def else {
        return None;
    };
    let params = doc.parameters();
    let mut valued = def
        .map_params(&mut |_: &str, id: &ParamId| params.value(*id).ok_or(()))
        .ok()?;
    for cut in &mut valued.cuts {
        cut.with = None;
        cut.junction = None;
    }
    let text = serde_json::to_string(&valued).ok()?;
    Some(format!("{text}#{}", uid.index))
}

/// The box of the shape placed by `t`, along the design's axes: the shape's
/// own box moved when `t` only moves it, else the kernel's box of the shape
/// as placed, or that of a moved copy from a kernel without one (a rotation
/// turns the box).
pub(super) fn placed_box<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    t: &Transform,
) -> Result<Option<BoundingBox>, KernelError> {
    let turn = Transform {
        linear: t.linear,
        translation: [0.0; 3],
    };
    if turn.is_identity() {
        let shift = t.translation;
        return Ok(kernel.bounding_box(shape)?.map(|b| BoundingBox {
            min: std::array::from_fn(|i| b.min[i] + shift[i]),
            max: std::array::from_fn(|i| b.max[i] + shift[i]),
        }));
    }
    match kernel.placed_bounding_box(shape, t) {
        Err(KernelError::Unsupported(_)) => {}
        found => return found,
    }
    let moved = if t.is_rigid() {
        kernel.move_shape(shape, t, None)?
    } else {
        kernel.transform_shape(shape, t, None)?
    };
    kernel.bounding_box(&moved)
}

/// Has the kernel measure the bodies where they are placed, on all cores,
/// before a query asks for them one after another (mitcad#8051: 250
/// different bodies of a few heavy faces each were measured on one core).
/// Without `boxes` their integrals alone. (A job's Cancel stops it.)
pub(super) fn measure_ahead<K: Kernel>(
    doc: &Document<K>,
    items: &[(&K::Shape, Transform)],
    boxes: bool,
) -> Result<(), ApiError> {
    if items.len() < 2 {
        return Ok(());
    }
    measured_in_job(doc, || match doc.kernel().measure_ahead(items, boxes) {
        // A kernel that keeps no measures: each when it is asked for.
        Ok(()) | Err(KernelError::Unsupported(_)) => Ok(()),
        Err(e) => Err(ApiError(e.to_string())),
    })
}

/// The document's methods of this module, as an extension trait
/// (mitcad#777).
pub(super) trait PhysicalExtentOps<K: Kernel> {
    /// The bodies of a `properties` query: those of `bodies` (in that
    /// order, each with all its placements), then those of `components`
    /// with their sub-components' (in the document's order, placed as the
    /// components are); every body with all its placements when both are
    /// empty. A body has each occurrence path once. A wing that only is
    /// its structure's reference counts when it is in `bodies` only
    /// (mitcad#7196).
    fn properties_scope(
        &self,
        bodies: &[BodyUid],
        components: &[ComponentArg],
    ) -> Result<PropertiesScope<'_, K::Shape>, ApiError>;

    /// A body's box along the design's axes, of the shape placed by `t`;
    /// none from a kernel without boxes or moves.
    fn placed_extent(
        &self,
        shape: &K::Shape,
        t: &Transform,
        name: &str,
    ) -> Result<Option<BoundingBox>, ApiError>;

    /// A body's face, edge and vertex counts (none for a mesh body or from
    /// a kernel without them).
    fn body_counts(&self, shape: &K::Shape, name: &str)
    -> Result<Option<TopologyCounts>, ApiError>;
}

impl<K: Kernel> PhysicalExtentOps<K> for Document<K> {
    fn properties_scope(
        &self,
        bodies: &[BodyUid],
        components: &[ComponentArg],
    ) -> Result<PropertiesScope<'_, K::Shape>, ApiError> {
        let instances = self.instances();
        let mut placements = Placements::default();
        if bodies.is_empty() && components.is_empty() {
            for i in &instances {
                placements.add(i, 0);
            }
            return Ok(PropertiesScope {
                bodies: self
                    .physical_bodies()
                    .into_iter()
                    .map(|view| {
                        let placed = placements.take(view.uid).unwrap_or_default();
                        (view, placed)
                    })
                    .collect(),
                components: Vec::new(),
                left_out: self.reference_wing_bodies(),
            });
        }
        // No bodies asked for besides the components: none (an empty list
        // means every body to `chosen_bodies`).
        let chosen = if bodies.is_empty() {
            Vec::new()
        } else {
            super::analysis::chosen_bodies(self, bodies)?
        };
        let named: BTreeSet<BodyUid> = chosen.iter().map(|view| view.uid).collect();
        // A body asked for is measured alone: only its own override.
        for i in instances.iter().filter(|i| named.contains(&i.body)) {
            placements.add(i, usize::MAX);
        }
        let assembly = self.assembly();
        let mut described = Vec::new();
        let references: BTreeSet<BodyUid> = self
            .reference_wing_bodies()
            .into_iter()
            .filter(|body| !named.contains(body))
            .collect();
        let mut left_out = BTreeSet::new();
        for arg in components {
            let (component, path) = self.component_scope(arg)?;
            let mut description = json!({"uid": component, "name": assembly.name(component)});
            if let Some(path) = path.as_ref().filter(|p| !p.is_empty()) {
                description["occurrence"] = json!(assembly.path_name(path));
                description["path"] = json!(OccurrencePath(path.clone()).to_string());
            }
            // Its own mass overrides (mitcad#5822): the definition's and
            // the occurrence's asked for, as stored.
            if !component.is_root()
                && let Some(value) = self.mass_override(&MassTarget::Component(component))
            {
                description["component_override"] = mass_values_json(value);
            }
            if let Some(path) = path.as_ref().filter(|p| !p.is_empty())
                && let Some(value) = self.mass_override(&MassTarget::Occurrence(path.clone()))
            {
                description["occurrence_override"] = mass_values_json(value);
            }
            // And what its linked design gives it (mitcad#8185), which
            // counts while it has none of its own.
            let gives = |target: MassTarget| {
                self.inherited_mass_override(&target)
                    .map(|(_, value)| mass_values_json(&value))
            };
            if let Some(value) = gives(MassTarget::Component(component)) {
                description["component_inherited"] = value;
            }
            if let Some(path) = path.as_ref().filter(|p| !p.is_empty())
                && let Some(value) = gives(MassTarget::Occurrence(path.clone()))
            {
                description["occurrence_inherited"] = value;
            }
            described.push(description);
            let within = |i: &InstanceView| match &path {
                Some(path) => i.path.starts_with(path),
                None => {
                    component.is_root()
                        || i.component == component
                        || i.path.iter().any(|o| {
                            assembly
                                .occurrence(*o)
                                .is_some_and(|o| o.component == component)
                        })
                }
            };
            // Measured whole from the component's placement down: its own
            // override and those below it count (mitcad#5822).
            let from = |i: &InstanceView| match &path {
                Some(path) => path.len(),
                None if component.is_root() => 0,
                None => i
                    .path
                    .iter()
                    .position(|o| {
                        assembly
                            .occurrence(*o)
                            .is_some_and(|o| o.component == component)
                    })
                    .map_or(usize::MAX, |k| k + 1),
            };
            for i in instances.iter().filter(|&i| within(i)) {
                if references.contains(&i.body) {
                    left_out.insert(i.body);
                } else {
                    placements.add(i, from(i));
                }
            }
        }
        let mut scoped: Vec<_> = chosen
            .into_iter()
            .map(|view| {
                let placed = placements.take(view.uid).unwrap_or_default();
                (view, placed)
            })
            .collect();
        // The components' bodies, each once, in the document's order;
        // bodies of imports in progress are no bodies of the design.
        for view in self.bodies() {
            if let Some(placed) = placements.take(view.uid) {
                scoped.push((view, placed));
            }
        }
        Ok(PropertiesScope {
            bodies: scoped,
            components: described,
            left_out: left_out.into_iter().collect(),
        })
    }

    fn placed_extent(
        &self,
        shape: &K::Shape,
        t: &Transform,
        name: &str,
    ) -> Result<Option<BoundingBox>, ApiError> {
        // (A job's Cancel stops it, as the integrals.)
        measured_in_job(self, || match placed_box(self.kernel(), shape, t) {
            Ok(found) => Ok(found),
            // A kernel without boxes or moves: no box.
            Err(KernelError::Unsupported(_)) => Ok(None),
            Err(e) => Err(ApiError(format!("{name}: {e}"))),
        })
    }

    fn body_counts(
        &self,
        shape: &K::Shape,
        name: &str,
    ) -> Result<Option<TopologyCounts>, ApiError> {
        let kernel = self.kernel();
        // A mesh body's faces are its triangles' groups, not faces on
        // surfaces: its counts are left out.
        if is_mesh(kernel, shape) {
            return Ok(None);
        }
        match kernel.topology_counts(shape) {
            Ok(counts) => Ok(Some(counts)),
            Err(KernelError::Unsupported(_)) => Ok(None),
            Err(e) => Err(ApiError(format!("{name}: {e}"))),
        }
    }
}

/// [`PhysicalExtentOps::properties_scope`]'s component lookup.
pub(super) trait ComponentScopeOps {
    /// The component of an entry and the path of the occurrence that
    /// places it, when one is given (empty for the root).
    fn component_scope(
        &self,
        arg: &ComponentArg,
    ) -> Result<(ComponentUid, Option<Vec<OccurrenceUid>>), ApiError>;

    /// A component by its uid (`C2`) or name.
    fn component_by_text(&self, text: &str) -> Result<ComponentUid, ApiError>;
}

impl<K: Kernel> ComponentScopeOps for Document<K> {
    fn component_scope(
        &self,
        arg: &ComponentArg,
    ) -> Result<(ComponentUid, Option<Vec<OccurrenceUid>>), ApiError> {
        let (component, occurrence) = match arg {
            ComponentArg::Name(name) => (Some(name.as_str()), None),
            ComponentArg::Fields(fields) => {
                (fields.component.as_deref(), fields.occurrence.as_deref())
            }
        };
        let assembly = self.assembly();
        let path = occurrence
            .map(|text| {
                assembly.find_path(text).ok_or_else(|| {
                    ApiError(format!(
                        "there is no occurrence “{}”; the components query lists them",
                        text.trim()
                    ))
                })
            })
            .transpose()?;
        let placed = path.as_ref().map(|path| {
            path.last()
                .and_then(|o| assembly.occurrence(*o))
                .map_or(ComponentUid::ROOT, |o| o.component)
        });
        let named = component
            .map(|text| self.component_by_text(text))
            .transpose()?;
        match (named, placed) {
            (Some(named), Some(placed)) if named != placed => Err(ApiError(format!(
                "occurrence {} does not place {}",
                occurrence.unwrap_or_default().trim(),
                assembly.name(named)
            ))),
            (Some(component), _) | (None, Some(component)) => Ok((component, path)),
            (None, None) => Err(ApiError(
                "an entry of components needs a component or an occurrence".to_owned(),
            )),
        }
    }

    fn component_by_text(&self, text: &str) -> Result<ComponentUid, ApiError> {
        let text = text.trim();
        let assembly = self.assembly();
        if let Ok(uid) = text.parse::<ComponentUid>()
            && assembly.exists(uid)
        {
            return Ok(uid);
        }
        std::iter::once(ComponentUid::ROOT)
            .chain(assembly.components.iter().map(|c| c.uid))
            .find(|uid| assembly.name(*uid) == text)
            .ok_or_else(|| ApiError(format!("there is no component “{text}”")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A placement turned 90 degrees about Z moves the centre and the
    /// principal axes and swaps the X and Y moments of the tensor; mass,
    /// volume and the principal moments stay.
    #[test]
    fn a_turned_placement_turns_the_inertia_tensor() {
        let p = PhysicalProperties {
            volume: 8000.0,
            area: 2400.0,
            mass: 0.0628,
            center_of_mass: [10.0, 0.0, 0.0],
            inertia: [[1.0, 0.5, 0.0], [0.5, 2.0, 0.0], [0.0, 0.0, 3.0]],
            principal_moments: [1.0, 2.0, 3.0],
            principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let t = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [100.0, 0.0, 0.0],
        };
        let moved = placed(&p, &t);
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-12;
        assert!(
            moved
                .center_of_mass
                .iter()
                .zip([100.0, 10.0, 0.0])
                .all(|(a, b)| near(*a, b))
        );
        let expected = [[2.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 3.0]];
        assert!(
            moved
                .inertia
                .iter()
                .flatten()
                .zip(expected.iter().flatten())
                .all(|(a, b)| near(*a, *b)),
            "{:?}",
            moved.inertia
        );
        assert!(near(moved.principal_axes[0][1], 1.0) && near(moved.principal_axes[1][0], -1.0));
        assert_eq!(
            (moved.mass, moved.volume, moved.principal_moments),
            (p.mass, p.volume, p.principal_moments)
        );
    }
}
