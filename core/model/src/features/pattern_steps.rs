// SPDX-License-Identifier: MIT
//! Increments, a boundary and per-copy overrides of Rectangular, Circular
//! and Path Pattern (mitcad#5440; `core/model-api/src/reference/solid-features.md`,
//! "Pattern increments, boundary and overrides").
//!
//! - Distance Step (`distance_step`, a circular pattern's `angle_step`): the
//!   gap from copy k to copy k + 1 along a direction is the spacing plus
//!   k times the step, so copy k lies at k · spacing + step · k (k − 1) / 2
//!   ([`stepped_position`]). The step follows the spacing's sign (a flipped
//!   direction's copies close up the same way), and a symmetric
//!   direction's copies before the original step the same way back.
//! - Size per Step (`size_step`, percent): copy k along a direction is
//!   (p / 100)^k of the original's size, scaled about its centre as the
//!   patterns' `scale` scales (`pattern::Scaling`, its rule of each
//!   element's own factor); in a grid the factors of the directions
//!   multiply. 0 or less makes no valid copy: the pattern makes none and
//!   warns. Copies of features (without a `scale`, mitcad#5626) are
//!   scaled about where the first original's tool meets the face or
//!   sketch plane it starts on (`Evaluate::scale_anchor`), so that a
//!   smaller cut still opens its face and a smaller boss still stands on
//!   it; a hole's copy is built again with its start on the face, its own
//!   depth and extent and only its diameters scaled
//!   (`Evaluate::scaled_tool`, whatever the Compute Option; tapped,
//!   press-fit and nut-pocket holes and holes with a cut scope too,
//!   mitcad#5645, a thread at the size of its series at or below the
//!   scaled one); a copy that cannot be built at its size is left out
//!   with a warning, and so is a copy of a cut that still opens no face of
//!   the body. A rectangular pattern's `size_step_mode` `in_plane`
//!   (mitcad#5710) scales its copies only in the plane of its first two
//!   directions, about the same point, each keeping its extent along the
//!   plane's normal (`pattern::Scaling`'s `plane`, kept with
//!   [`CopySteps::plane`] for a pattern or mirror of it).
//! - Parameter steps (`param_steps`): copy k along a direction is built
//!   with each named parameter at its value plus k times the step, the
//!   steps of the directions added, as a Table Pattern row builds its copy
//!   (`table_pattern::row_tool`); a copy whose stepped value reaches 0 or
//!   less (from a value above 0) is left out with a warning.
//! - Boundary (Rectangular Pattern): a copy is made only where its place,
//!   the middle of the originals' box carried to the element, lies inside
//!   a planar face or a sketch profile seen along its normal.
//! - Overrides (`overrides`, Rectangular and Circular Pattern): a copy,
//!   picked by its steps along the directions (its cell), lies at its even
//!   place plus its own offsets (lengths along the directions, or angles
//!   about the axes) and turned by its own angle about its place; it takes
//!   no increment.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::extrude::ProfileRef;
use super::geom_ref::{GeomRef, Resolver, Want};
use super::pattern::{PatternObjects, none};
use super::table_pattern::{RowValues, Rows};
use super::{CheckContext, EvalContext, FeatureDef, FeatureEntry, References, ValueInput};
use mitcad_vec3::{add, cross, dot, scale, sub};

use crate::expr::{ParamKind, Unit};
use crate::kernel::{Curve3, Kernel};
use crate::parameters::{ParamId, Parameters};
use crate::transform::Transform;

/// A parameter a pattern's copies step along a direction (mitcad#5440):
/// copy k is built with `parameter` at its value plus k · `step`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamStep<P = ParamId> {
    /// A parameter of the design (a user parameter, or one of the
    /// patterned features' dimensions), by name in a command.
    pub parameter: P,
    /// Added once more at each step, in the parameter's unit; either sign.
    pub step: P,
}

/// One copy of a pattern placed by hand (mitcad#5440): it keeps its own
/// offsets and turn, and takes none of the pattern's increments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyOverride<P = ParamId> {
    /// The copy's steps along the directions (a circular pattern's: about
    /// the axes), direction 1 first: `[2, 1]` the third copy of the
    /// second row. A symmetric direction's copies before the original
    /// have negative steps; steps left out are 0. The steps stay when the
    /// quantities change.
    pub cell: Vec<i32>,
    /// A rectangular pattern's: lengths along the directions, added to the
    /// copy's place.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub offsets: Vec<P>,
    /// A circular pattern's: angles about the axes, added to the copy's
    /// turns.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub angles: Vec<P>,
    /// Turns the copy about its place (the middle of the originals' box
    /// carried there): about the normal of the first two directions (one
    /// direction: about the Z axis made square to it), or about a circular
    /// pattern's first axis.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
}

/// What keeps a rectangular pattern's copies inside (mitcad#5440).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PatternBoundary {
    /// A planar face: its outline, holes included.
    Face { face: GeomRef },
    /// A closed profile of a sketch.
    Profile { profile: ProfileRef },
}

/// Maps a direction's parameter steps with their slots
/// (`direction1.param_steps[0].step`; no prefix: `param_steps[0].step`).
pub(super) fn map_param_steps<P, Q, E>(
    prefix: &str,
    steps: &[ParamStep<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<ParamStep<Q>>, E> {
    let mut out = Vec::with_capacity(steps.len());
    for (i, step) in steps.iter().enumerate() {
        let slot = |field: &str| {
            if prefix.is_empty() {
                format!("param_steps[{i}].{field}")
            } else {
                format!("{prefix}.param_steps[{i}].{field}")
            }
        };
        out.push(ParamStep {
            parameter: f(&slot("parameter"), &step.parameter)?,
            step: f(&slot("step"), &step.step)?,
        });
    }
    Ok(out)
}

/// [`map_param_steps`] of a circular or path pattern's own direction.
pub(super) fn map_own_param_steps<P, Q, E>(
    steps: &[ParamStep<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<ParamStep<Q>>, E> {
    map_param_steps("", steps, f)
}

/// Maps the overrides: `overrides[0].offsets[1]` (a length),
/// `overrides[0].angles[0]` and `overrides[0].angle` (angles).
pub(super) fn map_overrides<P, Q, E>(
    overrides: &[CopyOverride<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<CopyOverride<Q>>, E> {
    let mut out = Vec::with_capacity(overrides.len());
    for (i, over) in overrides.iter().enumerate() {
        let mut offsets = Vec::with_capacity(over.offsets.len());
        for (j, p) in over.offsets.iter().enumerate() {
            offsets.push(f(&format!("overrides[{i}].offsets[{j}]"), p)?);
        }
        let mut angles = Vec::with_capacity(over.angles.len());
        for (j, p) in over.angles.iter().enumerate() {
            angles.push(f(&format!("overrides[{i}].angles[{j}]"), p)?);
        }
        out.push(CopyOverride {
            cell: over.cell.clone(),
            offsets,
            angles,
            angle: over
                .angle
                .as_ref()
                .map(|p| f(&format!("overrides[{i}].angle"), p))
                .transpose()?,
        });
    }
    Ok(out)
}

/// The units of a pattern's parameter steps in a command (mitcad#5440):
/// each step and its parameter slot take the named parameter's own unit
/// (a length, an angle, a count), as a table pattern's variables do.
pub(crate) fn step_units(
    params: &Parameters,
    def: &FeatureDef<ValueInput>,
) -> BTreeMap<String, Unit> {
    let mut lists: Vec<(&str, &[ParamStep<ValueInput>])> = Vec::new();
    match def {
        FeatureDef::RectangularPattern(d) => {
            lists.push(("direction1", &d.direction1.param_steps));
            if let Some(second) = &d.direction2 {
                lists.push(("direction2", &second.param_steps));
            }
            if let Some(third) = &d.direction3 {
                lists.push(("direction3", &third.param_steps));
            }
        }
        FeatureDef::CircularPattern(d) => {
            lists.push(("", &d.param_steps));
            if let Some(second) = &d.axis2 {
                lists.push(("axis2", &second.param_steps));
            }
        }
        FeatureDef::PathPattern(d) => lists.push(("", &d.param_steps)),
        _ => {}
    }
    let mut units = BTreeMap::new();
    for (prefix, steps) in lists {
        let named = map_param_steps(prefix, steps, &mut |slot, value: &ValueInput| {
            Ok::<_, ()>((slot.to_owned(), value.clone()))
        })
        .unwrap_or_default();
        for step in named {
            let (slot, ValueInput::Name(name)) = &step.parameter else {
                continue;
            };
            let Some(unit) = params
                .find(name.trim())
                .and_then(|id| params.get(id))
                .map(|p| p.unit())
            else {
                continue;
            };
            units.insert(slot.clone(), unit);
            units.insert(step.step.0, unit);
        }
    }
    units
}

/// One direction's increments as read (millimetres or radians).
#[derive(Debug, Clone)]
pub(super) struct Steps {
    /// Added to the spacing at each step.
    pub distance: f64,
    /// Each copy's size over the one before it (1: the same).
    pub size: f64,
    /// The parameters stepped and their steps.
    pub params: Vec<(ParamId, f64)>,
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            distance: 0.0,
            size: 1.0,
            params: Vec::new(),
        }
    }
}

/// Reads a direction's increments. A Size per Step that is not a finite
/// number above 0 is read as it is; [`Stepping::sizes`] says so.
pub(super) fn read_steps<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    distance: Option<ParamId>,
    size: Option<ParamId>,
    params: &[ParamStep],
) -> Result<Steps, String> {
    let finite = |ctx: &mut EvalContext<'_, K>, id: ParamId| -> Result<f64, String> {
        let value = ctx.param(id)?;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(format!("{} must be a finite number", ctx.param_name(id)))
        }
    };
    let distance = match distance {
        Some(id) => finite(ctx, id)?,
        None => 0.0,
    };
    let size = match size {
        Some(id) => ctx.param(id)? / 100.0,
        None => 1.0,
    };
    let mut stepped = Vec::with_capacity(params.len());
    for step in params {
        check_stepped(ctx, step.parameter)?;
        stepped.push((step.parameter, finite(ctx, step.step)?));
    }
    Ok(Steps {
        distance,
        size,
        params: stepped,
    })
}

/// A stepped parameter must be a parameter of the design (a user
/// parameter or a feature's dimension) that takes a number: not one of the
/// pattern's own values, not a value a sketch measures, not a text.
fn check_stepped<K: Kernel>(ctx: &EvalContext<'_, K>, id: ParamId) -> Result<(), String> {
    let params = ctx.env.params;
    let param = params
        .get(id)
        .ok_or("a parameter a step names is no longer in the design")?;
    if params.owner(id) == Some(ctx.uid) {
        return Err(
            "a parameter step must name a parameter of the design or of the patterned features"
                .to_owned(),
        );
    }
    if param.kind() == ParamKind::Reference {
        return Err(format!(
            "{} is measured by its sketch and cannot be stepped",
            param.name()
        ));
    }
    if param.unit().is_text() {
        return Err(format!("{} is a text and cannot be stepped", param.name()));
    }
    Ok(())
}

/// Where copy `k` lies along a direction (k negative before the original,
/// a symmetric direction's): k · spacing plus the step for each gap after
/// the first, step · |k| (|k| − 1) / 2, the step following the spacing's
/// sign and k's.
pub(super) fn stepped_position(k: f64, spacing: f64, step: f64) -> f64 {
    let n = k.abs();
    let sign = if spacing < 0.0 { -1.0 } else { 1.0 };
    k * spacing + k.signum() * sign * step * n * (n - 1.0) / 2.0
}

/// What the increments give each element of a pattern: the directions'
/// steps, each element's steps along them (its cell, element order) and
/// whether a copy is overridden (takes no increment).
pub(super) struct Stepping {
    pub steps: Vec<Steps>,
    pub cells: Vec<[i32; 3]>,
    pub overridden: Vec<bool>,
}

/// The Size per Step that makes no valid copy: the pattern makes none.
pub(super) const NO_SIZE: &str =
    "the size per step must be more than 0 %, so the pattern makes no copies";

impl Stepping {
    /// Each element's factor of the Size per Step: the directions' (p /
    /// 100)^|k| multiplied, 1 for an overridden copy; None where nothing
    /// changes size. Err when a Size per Step of a direction with copies
    /// is not above 0: no copy is valid.
    pub(super) fn sizes(&self) -> Result<Option<Vec<f64>>, &'static str> {
        let mut any = false;
        for (d, steps) in self.steps.iter().enumerate() {
            let used = self.cells.iter().any(|c| c[d] != 0);
            if !used || steps.size == 1.0 {
                continue;
            }
            if !steps.size.is_finite() || steps.size <= 0.0 {
                return Err(NO_SIZE);
            }
            any = true;
        }
        if !any {
            return Ok(None);
        }
        Ok(Some(
            self.cells
                .iter()
                .zip(&self.overridden)
                .map(|(cell, overridden)| {
                    if *overridden {
                        return 1.0;
                    }
                    self.steps
                        .iter()
                        .zip(cell)
                        .map(|(steps, k)| steps.size.powi(k.abs()))
                        .product()
                })
                .collect(),
        ))
    }

    /// Whether some parameter is stepped.
    pub(super) fn steps_params(&self) -> bool {
        self.steps.iter().any(|s| !s.params.is_empty())
    }

    /// The parameters element `index` steps and by how much, the steps of
    /// the directions added; empty for an overridden copy.
    pub(super) fn stepped(&self, index: usize) -> BTreeMap<ParamId, f64> {
        let mut out = BTreeMap::new();
        if self.overridden.get(index).copied().unwrap_or(true) {
            return out;
        }
        let Some(cell) = self.cells.get(index) else {
            return out;
        };
        for (steps, k) in self.steps.iter().zip(cell) {
            for (id, step) in &steps.params {
                *out.entry(*id).or_insert(0.0) += f64::from(k.abs()) * step;
            }
        }
        out.retain(|_, by| *by != 0.0);
        out
    }
}

/// The values each copy of `elements` is built with where it steps
/// parameters, as Table Pattern's rows (mitcad#5440): the design's
/// parameters with the stepped values set and the sketches that use them
/// solved again. A copy whose stepped value reaches 0 or less (from above
/// 0), or whose values solve no sketch, is left out of `elements` with a
/// warning naming it. None when no parameter is stepped.
pub(super) fn stepped_rows<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    stepping: &Stepping,
    elements: &mut Vec<super::pattern::Element>,
) -> Result<Option<Rows>, String> {
    if !stepping.steps_params() {
        return Ok(None);
    }
    let sketches: Vec<Arc<FeatureEntry>> = super::table_pattern::sketches_of(ctx, objects);
    let mut values = BTreeMap::new();
    let mut kept = Vec::with_capacity(elements.len());
    for element in elements.drain(..) {
        let stepped = stepping.stepped(element.index as usize);
        if stepped.is_empty() {
            kept.push(element);
            continue;
        }
        let label = element.index.to_string();
        match stepped_values(ctx, &label, &stepped, &sketches) {
            Ok(row) => {
                values.insert(element.index, row);
                kept.push(element);
            }
            Err(why) => ctx.warn(format!("copy {label} is left out: {why}")),
        }
    }
    *elements = kept;
    Ok(Some(super::table_pattern::stepped_rows(values)))
}

/// The values the suppressed copies of a pattern that steps parameters
/// would be built with (mitcad#5891), by element number: their dots, which
/// restore them, are where those values put them
/// (`pattern::suppressed_copy_boxes`), not at the original where a
/// spacing of 0 lets the steps alone place the copies. Quiet: a suppressed
/// copy says nothing, and one whose values fail has its dot moved as the
/// original.
pub(super) fn suppressed_values<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    stepping: &Stepping,
    suppressed: &BTreeSet<u32>,
) -> BTreeMap<u32, RowValues> {
    let mut out = BTreeMap::new();
    if !stepping.steps_params() || suppressed.is_empty() {
        return out;
    }
    let sketches: Vec<Arc<FeatureEntry>> = super::table_pattern::sketches_of(ctx, objects);
    let said = (ctx.warnings.len(), ctx.warning_places.len());
    for index in suppressed.iter().filter(|i| **i > 0) {
        let stepped = stepping.stepped(*index as usize);
        if stepped.is_empty() {
            continue;
        }
        if let Ok(row) = stepped_values(ctx, &index.to_string(), &stepped, &sketches) {
            out.insert(*index, row);
        }
    }
    ctx.warnings.truncate(said.0);
    ctx.warning_places.truncate(said.1);
    out
}

/// The values of one copy: each stepped parameter at its value plus its
/// step, refused where that reaches 0 or less from above 0.
fn stepped_values<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    label: &str,
    stepped: &BTreeMap<ParamId, f64>,
    sketches: &[Arc<FeatureEntry>],
) -> Result<RowValues, String> {
    super::table_pattern::read_copy_inputs(ctx, stepped.keys().copied());
    for id in stepped.keys() {
        ctx.param(*id)?;
    }
    let design = ctx.env.params;
    let mut params = design.clone();
    let changed = set_stepped(&mut params, Some(design), stepped)?;
    super::table_pattern::copy_values(ctx, label, params, changed, sketches)
}

/// Sets each stepped parameter in `params` to its value plus its step
/// (its value in `design` where given, else in `params` as they are by
/// then), and gives the parameters that changed. Refused where that reaches
/// 0 or less from above 0.
pub(crate) fn set_stepped(
    params: &mut Parameters,
    design: Option<&Parameters>,
    stepped: &BTreeMap<ParamId, f64>,
) -> Result<BTreeSet<ParamId>, String> {
    let mut changed = BTreeSet::new();
    for (id, by) in stepped {
        let from = match design {
            Some(design) => design.value(*id),
            None => params.value(*id),
        }
        .ok_or("a parameter a step names is no longer in the design")?;
        let value = from + by;
        if from > 0.0 && value <= 0.0 {
            return Err("a stepped value reaches zero or less there".to_owned());
        }
        let set = params
            .set_value(*id, value)
            .map_err(|e| format!("a stepped value does not fit: {e}"))?;
        changed.extend(set);
    }
    Ok(changed)
}

/// The middle of the box of a pattern's originals where they are: the
/// place a boundary tests and an override turns about.
fn anchor<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
) -> Result<[f64; 3], String> {
    super::pattern::originals_middle(ctx, objects)
        .ok_or_else(|| "the pattern's originals have no place to measure from".to_owned())
}

/// Lazily the anchor: read once when an override's turn or a boundary
/// needs it.
pub(super) struct Anchor(Option<[f64; 3]>);

impl Anchor {
    pub(super) fn new() -> Self {
        Self(None)
    }

    pub(super) fn get<K: Kernel>(
        &mut self,
        ctx: &mut EvalContext<'_, K>,
        objects: &PatternObjects,
    ) -> Result<[f64; 3], String> {
        if let Some(point) = self.0 {
            return Ok(point);
        }
        let point = anchor(ctx, objects)?;
        self.0 = Some(point);
        Ok(point)
    }
}

/// The overrides by their cells (steps left out are 0).
pub(super) fn overrides_by_cell(overrides: &[CopyOverride]) -> BTreeMap<[i32; 3], &CopyOverride> {
    overrides.iter().map(|o| (cell_of(&o.cell), o)).collect()
}

fn cell_of(steps: &[i32]) -> [i32; 3] {
    std::array::from_fn(|i| steps.get(i).copied().unwrap_or(0))
}

/// The axis an override of a rectangular pattern turns its copy about: the
/// normal of the first two directions, else the Z axis made square to the
/// only direction (the Y axis where that runs along Z).
pub(super) fn turn_normal(first: [f64; 3], second: Option<[f64; 3]>) -> [f64; 3] {
    if let Some(second) = second
        && let Some(n) = unit(cross(first, second))
    {
        return n;
    }
    for axis in [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]] {
        if let Some(n) = unit(sub(axis, scale(first, dot(axis, first)))) {
            return n;
        }
    }
    [0.0, 0.0, 1.0]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let length = dot(v, v).sqrt();
    (length > 1e-9).then(|| scale(v, 1.0 / length))
}

/// The elements (by number) whose place lies outside the boundary, seen
/// along its normal; the original is never left out.
pub(super) fn outside<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    boundary: &PatternBoundary,
    objects: &PatternObjects,
    anchor: &mut Anchor,
    all: &[Transform],
) -> Result<BTreeSet<u32>, String> {
    let region = Region::of(ctx, boundary)?;
    let place = anchor.get(ctx, objects)?;
    Ok(all
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, t)| !region.contains(t.apply_point(place)))
        .map(|(i, _)| i as u32)
        .collect())
}

/// A boundary in its plane: the plane's frame and the outline.
struct Region {
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    outline: Outline,
}

enum Outline {
    /// A face's boundary edges as polylines in the plane, each edge on its
    /// own: a point is inside when a ray from it crosses them an odd number
    /// of times.
    Edges(Vec<Vec<[f64; 2]>>),
    /// A sketch profile, decided on its curves.
    Profile(crate::profile::ProfileRegion),
}

/// How far a face's sampled edge may stray from the edge (mm).
const DEVIATION: f64 = 1e-4;

impl Region {
    fn of<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        boundary: &PatternBoundary,
    ) -> Result<Self, String> {
        match boundary {
            PatternBoundary::Face { face } => {
                let GeomRef::Face { body, face: name } = face else {
                    return Err("the boundary must be a planar face or a sketch profile".to_owned());
                };
                let plane = ctx
                    .plane(face)
                    .map_err(|e| format!("the boundary face: {e}"))?;
                let shape = Resolver::shape(&mut *ctx, *body)
                    .map_err(|_| "the boundary face is no longer in the design".to_owned())?;
                let found = super::renamed::face_for(&mut *ctx, (*body, &shape), name)?;
                let curves = ctx
                    .kernel
                    .face_boundary(&shape, &found)
                    .map_err(|e| format!("the boundary face's edges: {e}"))?;
                if curves.is_empty() {
                    return Err("the boundary face has no edges".to_owned());
                }
                let (origin, x, y) = (plane.origin, plane.x_axis, plane.y_axis);
                let edges = curves
                    .iter()
                    .map(|(_, curve)| {
                        polyline(curve)
                            .into_iter()
                            .map(|p| {
                                let d = sub(p, origin);
                                [dot(d, x), dot(d, y)]
                            })
                            .collect()
                    })
                    .collect();
                Ok(Self {
                    origin,
                    x,
                    y,
                    outline: Outline::Edges(edges),
                })
            }
            PatternBoundary::Profile { profile } => {
                let (sketch, mut regions) =
                    super::extrude::profile_regions(ctx, std::slice::from_ref(profile))?;
                let region = regions
                    .pop()
                    .ok_or("the boundary profile is no longer in its sketch")?;
                let frame = sketch.frame;
                Ok(Self {
                    origin: frame.origin,
                    x: frame.x_axis,
                    y: frame.y_axis,
                    outline: Outline::Profile(region),
                })
            }
        }
    }

    fn contains(&self, point: [f64; 3]) -> bool {
        let d = sub(point, self.origin);
        let p = [dot(d, self.x), dot(d, self.y)];
        match &self.outline {
            Outline::Profile(region) => region.encloses(p),
            Outline::Edges(edges) => {
                let mut inside = false;
                for edge in edges {
                    for pair in edge.windows(2) {
                        let (a, b) = (pair[0], pair[1]);
                        if (a[1] > p[1]) != (b[1] > p[1]) {
                            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                            if p[0] < x {
                                inside = !inside;
                            }
                        }
                    }
                }
                inside
            }
        }
    }
}

/// An edge's points from its start to its end, within [`DEVIATION`] of a
/// line or a circle, a spline in fine even steps of its parameter.
fn polyline(curve: &Curve3) -> Vec<[f64; 3]> {
    use mitcad_model_base::curves::{bspline_point, conic_point};
    match curve {
        Curve3::Point(p) => vec![*p],
        Curve3::Line { start, end } => vec![*start, *end],
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let (a, b) = if *closed {
                (0.0, std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            let radius = major.max(*minor).max(DEVIATION * 2.0);
            let per = 2.0 * (1.0 - DEVIATION / radius).clamp(-1.0, 1.0).acos();
            let count = ((b - a).abs() / per.max(1e-6)).ceil().clamp(8.0, 4096.0) as usize;
            (0..=count)
                .map(|i| {
                    let t = a + (b - a) * i as f64 / count as f64;
                    conic_point(*center, *normal, *x_axis, (*major, *minor), t)
                })
                .collect()
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
                return poles.clone();
            }
            let (t0, t1) = (knots[p], knots[poles.len()]);
            let count = (poles.len() * 64).clamp(64, 4096);
            (0..=count)
                .map(|i| {
                    bspline_point(
                        p,
                        poles,
                        weights,
                        knots,
                        t0 + (t1 - t0) * i as f64 / count as f64,
                    )
                })
                .collect()
        }
        Curve3::Helix { center, .. } => vec![*center],
    }
}

/// The references a boundary adds.
pub(super) fn add_boundary_references(boundary: &PatternBoundary, references: &mut References) {
    match boundary {
        PatternBoundary::Face { face } => face.add_to(references),
        PatternBoundary::Profile { profile } => references.feature(profile.sketch),
    }
}

/// A boundary is a planar face or a profile of a sketch still in the design,
/// or one Replace Component marked (its sketch is the missing one,
/// mitcad#7250): the pattern stays, and its evaluation says what it lacks.
pub(super) fn check_boundary(
    ctx: &CheckContext<'_>,
    boundary: &PatternBoundary,
) -> Result<(), String> {
    match boundary {
        PatternBoundary::Face { face } => match face {
            GeomRef::Face { .. } => face.check(ctx, Want::Plane),
            _ => Err("the boundary must be a planar face or a sketch profile".to_owned()),
        },
        PatternBoundary::Profile { profile } if profile.sketch.is_missing() => Ok(()),
        PatternBoundary::Profile { profile } => ctx.sketch(profile.sketch).map(|_| ()),
    }
}

/// The increments, boundary and overrides a pattern has, for its checks.
pub(super) struct Options<'a> {
    pub objects: &'a PatternObjects,
    /// The directions (axes): whether each has a distance step, a size
    /// step and parameter steps.
    pub distance: bool,
    pub size: bool,
    pub params: bool,
    pub boundary: bool,
    pub overrides: &'a [CopyOverride],
    /// How many directions (axes) the pattern has.
    pub dimensions: usize,
    /// Whether the overrides' offsets are angles (a circular pattern's).
    pub turns: bool,
}

/// What the increments, the boundary and the overrides need: copies of
/// features for parameter steps; no components; overrides of copies,
/// each once, within the pattern's directions.
pub(super) fn check_options(options: &Options<'_>) -> Result<(), String> {
    let any = options.distance
        || options.size
        || options.params
        || options.boundary
        || !options.overrides.is_empty();
    if !any {
        return Ok(());
    }
    if matches!(options.objects, PatternObjects::Components { .. }) {
        return Err(
            "a pattern of components has no increments, boundary or copies placed by hand"
                .to_owned(),
        );
    }
    if options.params && !matches!(options.objects, PatternObjects::Features { .. }) {
        return Err(
            "only copies of features take parameter steps: bodies and faces are copied as they are"
                .to_owned(),
        );
    }
    let mut seen = BTreeSet::new();
    for over in options.overrides {
        if over.cell.len() > options.dimensions {
            return Err(format!(
                "a copy placed by hand has steps along {} directions, the pattern has {}",
                over.cell.len(),
                options.dimensions
            ));
        }
        let cell = cell_of(&over.cell);
        if cell == [0; 3] {
            return Err("the original cannot be placed by hand".to_owned());
        }
        if !seen.insert(cell) {
            return Err("a copy is placed by hand twice".to_owned());
        }
        if options.turns && !over.offsets.is_empty() {
            return Err(
                "a circular pattern's copy placed by hand takes angles, not offsets".to_owned(),
            );
        }
        if !options.turns && !over.angles.is_empty() {
            return Err(
                "a rectangular pattern's copy placed by hand takes offsets, not angles".to_owned(),
            );
        }
        if over.offsets.len().max(over.angles.len()) > options.dimensions {
            return Err(
                "a copy placed by hand has more offsets than the pattern has directions".to_owned(),
            );
        }
    }
    Ok(())
}

/// Whether a pattern's copies are left out or built with values of their
/// own by its boundary or parameter steps: its result keeps a
/// [`CopySteps`], without which a pattern or mirror of it cannot repeat
/// its copies (a result stored before mitcad#5454).
pub(super) fn leaves_out(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::RectangularPattern(d) => {
            d.boundary.is_some()
                || std::iter::once(&d.direction1)
                    .chain(&d.direction2)
                    .chain(&d.direction3)
                    .any(|d| !d.param_steps.is_empty())
        }
        FeatureDef::CircularPattern(d) => {
            !d.param_steps.is_empty() || d.axis2.as_ref().is_some_and(|a| !a.param_steps.is_empty())
        }
        FeatureDef::PathPattern(d) => !d.param_steps.is_empty(),
        _ => false,
    }
}

/// Whether a pattern has a Size per Step along any of its directions
/// (mitcad#5626: its copies of features scale about where their tools
/// meet their faces, `pattern::scales_at_contact`).
pub(super) fn steps_sizes(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::RectangularPattern(d) => std::iter::once(&d.direction1)
            .chain(&d.direction2)
            .chain(&d.direction3)
            .any(|d| d.size_step.is_some()),
        FeatureDef::CircularPattern(d) => {
            d.size_step.is_some() || d.axis2.as_ref().is_some_and(|a| a.size_step.is_some())
        }
        FeatureDef::PathPattern(d) => d.size_step.is_some(),
        _ => false,
    }
}

/// What a pattern with a boundary or increments made of its elements
/// (mitcad#5454), kept with its result: the copies a pattern or mirror of
/// it repeats are those it made, each with its own stepped values
/// ([`stored_stepping`], `pattern::originals`), and its panel shows no dot
/// where it made none (`pattern::report_element_points`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CopySteps {
    /// The elements (by number) it makes no copy at although they are not
    /// suppressed: outside its Boundary, a stepped value at 0 or less, or
    /// stepped values that solve no sketch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<u32>,
    /// Each element's steps along the directions (its cell, element
    /// order), as [`Stepping::cells`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<[i32; 3]>,
    /// Each element's: whether it is placed by hand (takes no increment).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overridden: Vec<bool>,
    /// Where its Size per Step scales across the pattern only
    /// (mitcad#5710): the unit normal of the plane of its first two
    /// directions as it resolved them, which a pattern or mirror of it
    /// scales its copies' copies in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<[f64; 3]>,
}

impl Stepping {
    /// What the pattern keeps of its copies: these cells, with
    /// `left_out`.
    pub(super) fn record(&self, left_out: Vec<u32>) -> CopySteps {
        CopySteps {
            left_out,
            cells: self.cells.clone(),
            overridden: self.overridden.clone(),
            plane: None,
        }
    }
}

/// A direction's Size per Step and parameter steps.
type Increments<'a> = (Option<ParamId>, &'a [ParamStep]);

/// Each direction's Size per Step and parameter steps of a pattern, in the
/// order of its cells; None for a feature that has none.
fn increments(def: &FeatureDef) -> Option<Vec<Increments<'_>>> {
    let none: Increments<'_> = (None, &[]);
    Some(match def {
        FeatureDef::RectangularPattern(d) => [
            Some(&d.direction1),
            d.direction2.as_ref(),
            d.direction3.as_ref(),
        ]
        .into_iter()
        .map(|d| d.map_or(none, |d| (d.size_step, &d.param_steps[..])))
        .collect(),
        FeatureDef::CircularPattern(d) => {
            let mut out = vec![(d.size_step, &d.param_steps[..])];
            if let Some(second) = &d.axis2 {
                out.push((second.size_step, &second.param_steps[..]));
            }
            out
        }
        FeatureDef::PathPattern(d) => vec![(d.size_step, &d.param_steps[..])],
        _ => return None,
    })
}

/// The parameters the pattern `def` stepped for its copy at element
/// `index`, and by how much ([`Stepping::stepped`]), read after it was
/// computed: from what its result kept (`record`) and the steps' values
/// (mitcad#6723, `document/copied_holes.rs`).
pub(crate) fn stepped_at(
    def: &FeatureDef,
    record: &CopySteps,
    index: usize,
    value: &dyn Fn(ParamId) -> Option<f64>,
) -> BTreeMap<ParamId, f64> {
    let steps: Vec<Steps> = increments(def)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, params)| Steps {
            params: params
                .iter()
                .filter_map(|step| Some((step.parameter, value(step.step)?)))
                .collect(),
            ..Steps::default()
        })
        .collect();
    if steps.iter().all(|s| s.params.is_empty()) {
        return BTreeMap::new();
    }
    let stepping = Stepping {
        steps,
        cells: record.cells.clone(),
        overridden: record.overridden.clone(),
    };
    stepping.stepped(index)
}

/// A pattern's [`Stepping`] from what its result kept (`record`) and its
/// definition's increments read again (mitcad#5454): the Size per Step's
/// factors and the parameter steps of each copy it made, for a pattern or
/// mirror of it. None where it steps neither.
pub(super) fn stored_stepping<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &FeatureDef,
    record: &CopySteps,
) -> Result<Option<Stepping>, String> {
    let Some(directions) = increments(def) else {
        return Ok(None);
    };
    if directions
        .iter()
        .all(|(size, params)| size.is_none() && params.is_empty())
        || record.cells.is_empty()
    {
        return Ok(None);
    }
    let mut steps = Vec::with_capacity(directions.len());
    for (size, params) in directions {
        steps.push(read_steps(ctx, None, size, params)?);
    }
    Ok(Some(Stepping {
        steps,
        cells: record.cells.clone(),
        overridden: record.overridden.clone(),
    }))
}

/// The values a copy of a stepped pattern's copy is built with
/// (mitcad#5454): `base` (the values of the copy of the pattern that
/// copies it, a row of a table pattern's, or the design's) with each
/// stepped parameter at its value there plus its step, and the sketches
/// that use the parameters changed solved again. Refused where a stepped
/// value reaches 0 or less from above 0.
pub(super) fn values_on<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    base: Option<&RowValues>,
    label: &str,
    stepped: &BTreeMap<ParamId, f64>,
    sketches: &[Arc<FeatureEntry>],
) -> Result<RowValues, String> {
    let Some(base) = base else {
        return stepped_values(ctx, label, stepped, sketches);
    };
    super::table_pattern::read_copy_inputs(ctx, stepped.keys().copied());
    // Read with the design's value too, so a change of it computes the
    // pattern again.
    for id in stepped.keys() {
        ctx.param(*id)?;
    }
    let mut params = base.params().clone();
    let mut changed = base.changed().clone();
    changed.extend(set_stepped(&mut params, None, stepped)?);
    super::table_pattern::copy_values(ctx, label, params, changed, sketches)
}

/// The turn of an override about its copy's place, after the copy's
/// motion `t`.
pub(super) fn turned(
    t: Transform,
    place: [f64; 3],
    normal: [f64; 3],
    angle: f64,
) -> Result<Transform, String> {
    let centre = t.apply_point(place);
    Ok(Transform::rotation(centre, normal, angle)
        .ok_or("the copy has no axis to turn about")?
        .after(&t))
}

/// An offset along a unit direction added to a translation.
pub(super) fn offset_along(at: [f64; 3], direction: [f64; 3], by: f64) -> [f64; 3] {
    add(at, scale(direction, by))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distance_step_changes_each_gap_after_the_first() {
        // Spacing 50, step -2.5: gaps 50, 47.5, 45.
        let at: Vec<f64> = (0..4)
            .map(|k| stepped_position(f64::from(k), 50.0, -2.5))
            .collect();
        assert_eq!(at, vec![0.0, 50.0, 97.5, 142.5]);
        // A flipped direction closes up the same way.
        assert_eq!(stepped_position(3.0, -50.0, -2.5), -142.5);
        // A symmetric direction's copies before the original step back.
        assert_eq!(stepped_position(-2.0, 50.0, 1.25), -101.25);
        // No step: even spacing.
        assert_eq!(stepped_position(5.0, 12.0, 0.0), 60.0);
    }

    #[test]
    fn sizes_are_powers_of_the_step_and_multiply_across_directions() {
        let steps = |size: f64| Steps {
            size,
            ..Steps::default()
        };
        let stepping = Stepping {
            steps: vec![steps(0.9), steps(1.2), Steps::default()],
            cells: vec![[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 1, 0], [2, 1, 0]],
            overridden: vec![false, false, false, false, true],
        };
        let sizes = stepping.sizes().unwrap().unwrap();
        let expected = [1.0, 0.9, 0.81, 1.2, 1.0];
        for (got, want) in sizes.iter().zip(expected) {
            assert!((got - want).abs() < 1e-12, "{sizes:?}");
        }
        // 100 % changes nothing; 0 % or less makes no valid copy.
        let same = Stepping {
            steps: vec![steps(1.0)],
            cells: vec![[0, 0, 0], [1, 0, 0]],
            overridden: vec![false, false],
        };
        assert_eq!(same.sizes(), Ok(None));
        for bad in [0.0, -0.5, f64::NAN] {
            let none = Stepping {
                steps: vec![steps(bad)],
                cells: vec![[0, 0, 0], [1, 0, 0]],
                overridden: vec![false, false],
            };
            assert_eq!(none.sizes(), Err(NO_SIZE));
        }
    }

    #[test]
    fn an_override_turns_about_the_normal_of_the_directions() {
        assert_eq!(
            turn_normal([1.0, 0.0, 0.0], Some([0.0, 1.0, 0.0])),
            [0.0, 0.0, 1.0]
        );
        assert_eq!(turn_normal([1.0, 0.0, 0.0], None), [0.0, 0.0, 1.0]);
        assert_eq!(turn_normal([0.0, 0.0, 1.0], None), [0.0, 1.0, 0.0]);
    }
}
