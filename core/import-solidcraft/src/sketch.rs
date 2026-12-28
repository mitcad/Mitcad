// SPDX-License-Identifier: MIT
//! Sketches: the file's points, curves, constraints and dimensions as a
//! Mitcad sketch definition, and the profiles features select from it.
//!
//! - Points become `p<n>`, curves `c<n>` (one id space); the fixed sketch
//!   origin becomes a fixed point at (0, 0) when something uses it. Points
//!   of linked (projected) geometry are fixed where the file has them; a
//!   link to a face, an edge or a vertex follows its source as a linked
//!   projection ([`super::sketch_links`], mitcad#5634).
//! - Lines, circles, arcs (counter-clockwise), ellipses, splines (control
//!   points, or fit points: `fitted_spline`) and conics (MitCad's `conic`
//!   with the same ends, apex and Rho, mitcad#2236). Construction lines,
//!   centerlines and infinite lines are construction geometry.
//! - Constraints and dimensions of the same meaning; a dimension's value
//!   is its parameter (`d1 = width`); an angle from line a to line b is the
//!   sector between the rays (the second reversed with `flip`); a point
//!   placed by parameters (`exprs`) gets signed horizontal and vertical
//!   distances from the origin. The angle of a line from the x axis is a
//!   horizontal or vertical relation for a level or upright line of a
//!   fixed value, else the angle between the line's direction and the
//!   sketch's own x axis (mitcad#4447: a fixed construction line from the
//!   origin, as MitCad's sketch axes are, mitcad#500), the sector of the
//!   signed angle's size. A distance to a circle's near or far edge is a
//!   tangent dimension, as is a slot's overall length between its caps,
//!   and an arc's sweep its angle (mitcad#7141). Left out, with the reason
//!   in the report: pattern relations (the copies stay where they are), a
//!   line's angle of a formula that is level or upright now, a distance to
//!   a circle along an axis and one between circles that cross.
//! - Offsets ([`super::sketch_offsets`], mitcad#3980): an offset of lines
//!   and arcs, or of a circle, as the sketch's offset record, its distance
//!   the file's parameter; a driven one's curves held by relations, its
//!   distance a driven dimension. Offsets of splines, ellipses and conics,
//!   and those whose corner arcs come and go, are left out with the reason.
//!   An outline's corner roles of a newer format (none of them retired)
//!   are read as its curves, a profile selected by an offset's outline is
//!   the region it bounds, and a sketch refused with its offset records
//!   comes in with them left out, the rest of its relations kept
//!   (mitcad#3985).
//! - Equation curves (format 44, mitcad#2237): the sketch's own equation
//!   curves on their fit point splines, the formulas kept; one whose
//!   variable takes its range's unit (format 46) gets that unit
//!   (`variable_unit`, mitcad#2264), its formulas as they are.
//! - 3D curves ([`super::spatial`], mitcad#2157): a 3D sketch of their own,
//!   the sketch itself when it has nothing else, else right after it
//!   (`<name> 3D`).

use std::collections::HashMap;

use mitcad_model::{ComponentUid, FeatureUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::expr::Measure;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds::{ProfileSel, SketchFeature};
use mitcad_solidcraft::sketch::{ConstraintKind, CurveKind, Sketch};
use serde_json::{Value, json};

use super::params::{Local, Reads};
use super::planes::Frame;
use super::report::SketchReport;
use super::spatial::SpatialMade;
use super::{Importer, MapResult, Mapped, NotMapped};

/// A sketch made.
#[derive(Debug, Clone)]
pub(crate) struct SketchMade {
    pub uid: FeatureUid,
    /// The file's point and curve ids and the Mitcad ones.
    pub points: HashMap<String, String>,
    pub curves: HashMap<String, String>,
    /// The sketch's frame in its component's coordinates.
    pub frame: Frame,
    /// The file's sketch (for profiles by curves).
    pub sketch: Sketch,
    /// The 3D sketch of its 3D curves (mitcad#2157): the sketch itself
    /// when it has nothing else (`uid` is then the 3D sketch's).
    pub spatial: Option<SpatialMade>,
}

impl SketchMade {
    pub fn curve(&self, id: &str) -> Result<String, String> {
        self.curves
            .get(id)
            .cloned()
            .ok_or_else(|| format!("the sketch has no curve {id}"))
    }

    pub fn point(&self, id: &str) -> Result<String, String> {
        self.points
            .get(id)
            .cloned()
            .ok_or_else(|| format!("the sketch has no point {id}"))
    }

    /// A path along curves of the sketch: the planar form for its curves,
    /// the typed 3D form for its 3D curves (mitcad#2157).
    pub fn path(&self, ids: &[String]) -> Result<Value, String> {
        if let Some(sp) = &self.spatial
            && !ids.is_empty()
            && ids.iter().all(|id| sp.wire(id).is_some())
        {
            return sp.path(ids);
        }
        let curves: Vec<String> = ids
            .iter()
            .map(|c| self.curve(c))
            .collect::<Result<_, _>>()?;
        Ok(json!({"sketch": self.uid.to_string(), "curves": curves}))
    }

    /// A point as a reference: the sketch's, or a 3D curve's node
    /// (`w3:1`, format 52) as the 3D sketch's point.
    pub fn point_ref(&self, id: &str) -> Result<Value, String> {
        if let Some(sp) = &self.spatial
            && let Some(p) = sp.node(id)
        {
            return Ok(json!({"sketch": sp.uid.to_string(), "point": p}));
        }
        Ok(json!({"sketch": self.uid.to_string(), "point": self.point(id)?}))
    }

    /// A curve as a reference: the sketch's, or a 3D curve of one piece as
    /// the 3D sketch's.
    pub fn curve_ref(&self, id: &str) -> Result<Value, String> {
        if let Some(sp) = &self.spatial
            && let Some(w) = sp.wire(id)
        {
            return match w.curves.as_slice() {
                [c] => Ok(json!({"sketch": sp.uid.to_string(), "curve": c})),
                _ => Err(format!("the 3D curve {id} came in as several curves")),
            };
        }
        Ok(json!({"sketch": self.uid.to_string(), "curve": self.curve(id)?}))
    }
}

/// Whether a sketch holds 3D curves only (its planar part no more than the
/// origin), so the 3D sketch is the sketch itself.
fn only_3d(s: &Sketch) -> bool {
    let wire_links = wire_links(s);
    !s.wires.is_empty()
        && s.curves.is_empty()
        && s.points.iter().all(|p| p.id == "origin")
        && s.patterns.is_empty()
        && s.offsets.is_empty()
        && s.freeform_offsets.is_empty()
        && s.freeform_chain_offsets.is_empty()
        && s.equations.is_empty()
        && s.links.iter().all(|l| {
            l.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| wire_links.iter().any(|w| w == id))
        })
}

/// The links that own 3D curves.
pub(super) fn wire_links(s: &Sketch) -> Vec<String> {
    s.wires
        .iter()
        .filter_map(|w| w.get("link").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

/// The translated definition and what was left out.
pub(super) struct Translated {
    pub entities: Vec<Value>,
    pub constraints: Vec<Value>,
    pub dimensions: Vec<Value>,
    pub points: HashMap<String, String>,
    pub curves: HashMap<String, String>,
    pub dropped: Vec<String>,
    /// What was left out counted (its sketch patterns, its offsets), each
    /// a whole note (mitcad#3077).
    pub counted_out: Vec<String>,
    pub constraints_mapped: usize,
    pub dimensions_mapped: usize,
    /// The formulas of its equation curves (mitcad#2237), as the sketch
    /// definition keeps them.
    pub equations: Vec<Value>,
    /// Its offsets as the sketch's offset records (mitcad#3980,
    /// [`super::sketch_offsets`]).
    pub offsets: Vec<Value>,
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A SolidCraft equation curve (format 44) as the sketch's record of
    /// its formulas (mitcad#2237): `explicit` without `x`, `parametric`
    /// with it; its parameters by their MitCad names, its variable as it
    /// is; its fit point spline's points fixed, closed where the file's
    /// spline is periodic. Why one cannot keep its formulas comes back.
    fn equation_curve(&mut self, s: &Sketch, q: &Value, t: &mut Translated) -> Result<(), String> {
        use mitcad_model::sketch::equation::{EquationCurve, VariableUnit};
        let text = |key: &str| q.get(key).and_then(Value::as_str).map(str::to_owned);
        let file_curve = text("curve").ok_or("it names no curve")?;
        // `number` (format 46; before it every variable): a plain number;
        // `range`: the unit of the range (mitcad#2264).
        let file_unit = text("variable_unit").unwrap_or_else(|| "number".to_owned());
        if file_unit != "number" && file_unit != "range" {
            return Err(format!(
                "its variable's unit {file_unit} is not one this import knows"
            ));
        }
        let curve = t
            .curves
            .get(&file_curve)
            .cloned()
            .ok_or_else(|| format!("the sketch has no curve {file_curve}"))?;
        let at = t
            .entities
            .iter()
            .position(|e| e["id"] == json!(curve))
            .ok_or_else(|| format!("the curve {file_curve} did not come in"))?;
        if t.entities[at]["type"] != "fitted_spline" {
            return Err(format!("{file_curve} is not a spline through fit points"));
        }
        let x = text("x").filter(|x| !x.trim().is_empty());
        let y = text("y").ok_or("it has no formula y")?;
        let start = text("start").ok_or("it has no start")?;
        let end = text("end").ok_or("it has no end")?;
        let tolerance = q
            .get("tolerance")
            .and_then(Value::as_f64)
            .unwrap_or(mitcad_model::sketch::equation::DEFAULT_TOLERANCE)
            .clamp(1e-6, 10.0);
        let variable = if x.is_some() { "t" } else { "x" };
        // The range: where the variable is a length, a plain end is in the
        // design's unit; a plain `x` counts that unit too.
        let ends = [&start, &end].map(|e| self.params.measure(e));
        let length = if file_unit == "range" {
            ends.contains(&Measure::LENGTH)
        } else {
            x.is_none()
        };
        let range = Reads::Range { length };
        let mut start = self.params.expression(self.doc, &start, &range)?;
        let mut end = self.params.expression(self.doc, &end, &range)?;
        // MitCad's plain `x` counts the unit of its own design, and its
        // plain `t` takes no length (mitcad#7173).
        let mut variable_text = variable.to_owned();
        if file_unit == "number"
            && let Some((one, ratio)) = self.params.other_unit(self.doc)
        {
            if x.is_none() {
                variable_text = format!("({variable} / {ratio})");
            } else {
                for (bound, is) in [&mut start, &mut end].into_iter().zip(ends) {
                    if is == Measure::LENGTH {
                        *bound = format!("({bound}) / {one}");
                    }
                }
            }
        }
        let variable_unit = if file_unit == "range" {
            self.range_unit(&start, &end)?
        } else {
            VariableUnit::Plain
        };
        // A plain number in a sine is in degrees (format 69) unless an
        // older design keeps radians, which MitCad's formulas take.
        let radians = q.get("radians_trig").and_then(Value::as_bool) == Some(true);
        let reads = Reads::Formula { degrees: !radians };
        let local = [Local {
            name: variable,
            text: variable_text,
            measure: match variable_unit {
                VariableUnit::Plain => Measure::PLAIN,
                VariableUnit::Length => Measure::LENGTH,
                VariableUnit::Angle => Measure::ANGLE,
            },
        }];
        let y = self.params.expression_with(self.doc, &y, &reads, &local)?;
        let x = match x {
            Some(x) => Some(self.params.expression_with(self.doc, &x, &reads, &local)?),
            None => None,
        };
        let mut record = json!({
            "curve": curve,
            "mode": if x.is_some() { "parametric" } else { "explicit" },
            "y": y,
            "start": start,
            "end": end,
            "tolerance": tolerance,
        });
        if let Some(x) = x {
            record["x"] = json!(x);
        }
        if !variable_unit.is_plain() {
            record["variable_unit"] = json!(variable_unit);
        }
        // Refused here rather than with the whole sketch.
        let read: EquationCurve =
            serde_json::from_value(record.clone()).map_err(|e| e.to_string())?;
        read.check_fields()?;
        // A curve that returns to its start: closed, smooth there.
        let periodic = s.curves.iter().any(|c| {
            c.id == file_curve && matches!(c.kind, CurveKind::Spline { periodic: true, .. })
        });
        let points: Vec<Value> = t.entities[at]["points"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if periodic && points.len() >= 3 {
            t.entities[at]["closed"] = json!(true);
            let note = format!("{file_curve}: periodic (taken as an open spline)");
            t.dropped.retain(|d| *d != note);
        }
        // Its points are fixed for the solver; the formulas place them.
        for e in t.entities.iter_mut() {
            if points.contains(&e["id"]) {
                e["fixed"] = json!(true);
            }
        }
        t.equations.push(record);
        Ok(())
    }

    /// The unit of an equation curve's range, its (MitCad) expressions
    /// `start` and `end` (mitcad#2264): a length or an angle, a plain
    /// number where both are plain; the variable of a file's `range` curve
    /// is that.
    fn range_unit(
        &self,
        start: &str,
        end: &str,
    ) -> Result<mitcad_model::sketch::equation::VariableUnit, String> {
        use mitcad_model::expr::{Dims, Value as ExprValue};
        use mitcad_model::sketch::equation::VariableUnit;
        let table = self.doc.parameters().table();
        let mut found = Dims::NONE;
        for (name, text) in [("start", start), ("end", end)] {
            let dims = match table.evaluate_value(text) {
                Ok(ExprValue::Number(q)) => q.dims,
                Ok(ExprValue::Text(_)) => return Err(format!("its {name} is a text")),
                Err(e) => return Err(format!("its {name} does not evaluate: {e}")),
            };
            if dims.is_dimensionless() {
                continue;
            }
            if !found.is_dimensionless() && found != dims {
                return Err(format!(
                    "its range's start and end have different units ({found} and {dims})"
                ));
            }
            found = dims;
        }
        if found == Dims::LENGTH {
            Ok(VariableUnit::Length)
        } else if found == Dims::ANGLE {
            Ok(VariableUnit::Angle)
        } else if found.is_dimensionless() {
            Ok(VariableUnit::Plain)
        } else {
            Err(format!(
                "its range has units ({found}), neither a length nor an angle"
            ))
        }
    }

    pub(super) fn sketch(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let s: SketchFeature = f.typed()?;
        // 3D curves only: the 3D sketch is the sketch (mitcad#2157).
        if only_3d(&s.sketch) {
            let (spatial, notes) =
                self.spatial_sketch(f.id, &f.name, &s.sketch, f.component, component)?;
            self.sketches.insert(
                f.id,
                SketchMade {
                    uid: spatial.uid,
                    points: HashMap::new(),
                    curves: HashMap::new(),
                    frame: Frame::XY,
                    sketch: s.sketch.clone(),
                    spatial: Some(spatial),
                },
            );
            return Ok(Mapped::partial(notes));
        }
        let mut names = f.param_names.iter().map(String::as_str);
        let plane =
            self.plane_for_sketch(&s.plane, s.sketch.plane_translation, &mut names, component)?;
        let mark = self.params.pending_mark();
        let mut t = self.translate_sketch(&s.sketch)?;
        // Its links to faces, edges and vertices follow them as linked
        // projections (mitcad#5634, `sketch_links`).
        let mut projections = self.link_projections(&s.sketch, &mut t, component);
        let definition = |t: &Translated, projections: &[Value]| {
            let mut def = json!({
                "type": "sketch",
                "plane": plane.geom,
                "entities": t.entities,
                "constraints": t.constraints,
                "dimensions": t.dimensions,
                "equations": t.equations,
                "offsets": t.offsets,
            });
            if !projections.is_empty() {
                def["projections"] = json!(projections);
            }
            if let Some(frame) = &plane.frame {
                def["frame"] = json!({"origin": frame.0, "x_axis": frame.1, "y_axis": frame.2});
            }
            def
        };
        let mut def = definition(&t, &projections);
        let mut added = self.add(&def, Some(&f.name), component);
        // A sketch the solver refuses with its offset records comes in with
        // them left out (their curves where the file solved them) and the
        // rest of its relations kept (mitcad#3985).
        let mut without_offsets = None;
        if added.is_err() && !t.offsets.is_empty() {
            self.params.forget_pending_since(mark);
            without_offsets = Some(super::sketch_offsets::NOT_SOLVED);
            t = self.translate_sketch_with(&s.sketch, without_offsets)?;
            projections = self.link_projections(&s.sketch, &mut t, component);
            def = definition(&t, &projections);
            added = self.add(&def, Some(&f.name), component);
        }
        // A sketch that does not evaluate with its links following their
        // sources keeps their curves where the file has them, as links the
        // import does not map, with the reason (mitcad#5634).
        if let Err(e) = &added
            && !projections.is_empty()
        {
            let why = e.clone();
            self.params.forget_pending_since(mark);
            t = self.translate_sketch_with(&s.sketch, without_offsets)?;
            t.dropped.push(format!(
                "its links to geometry stay where the file has them: the sketch does not evaluate with them following their faces and edges ({why})"
            ));
            projections = Vec::new();
            def = definition(&t, &projections);
            added = self.add(&def, Some(&f.name), component);
        }
        let uid = match added {
            Ok(uid) => uid,
            Err(e) => {
                self.params.forget_pending();
                // A sketch the solver refuses with its constraints comes in
                // without them, its geometry where the file has it.
                let mut bare = def.clone();
                bare["constraints"] = json!([]);
                bare["dimensions"] = json!([]);
                bare["offsets"] = json!([]);
                let uid = self.add(&bare, Some(&f.name), component).map_err(|e2| {
                    NotMapped::Failed(format!("{e}; without its constraints: {e2}"))
                })?;
                self.report.sketches.push(SketchReport {
                    id: f.id,
                    name: f.name.clone(),
                    points: s.sketch.points.len(),
                    curves: s.sketch.curves.len(),
                    constraints: s.sketch.counts().0,
                    dimensions: s.sketch.counts().1,
                    constraints_mapped: 0,
                    dimensions_mapped: 0,
                    dropped: vec![format!("every constraint: {e}")],
                });
                let mut notes = vec![format!(
                    "the sketch came in without its constraints and dimensions: {e}"
                )];
                let spatial = self.spatial_after(f, &s, component, &mut notes);
                self.record_sketch(
                    f,
                    uid,
                    component,
                    &s,
                    t.points,
                    t.curves,
                    plane.world,
                    spatial,
                );
                return Ok(Mapped::partial(notes));
            }
        };
        // Links whose saved curves no longer match their sources come again
        // from the sources as they are now (mitcad#5634).
        let again = if projections.is_empty() {
            Vec::new()
        } else {
            self.project_links_again(uid, &mut t)
        };
        let (constraints, dimensions) = s.sketch.counts();
        let mut notes = plane.notes;
        notes.extend(again);
        notes.extend(t.counted_out.iter().cloned());
        if !t.dropped.is_empty() {
            notes.push(format!("left out of the sketch: {}", t.dropped.join(", ")));
        }
        self.report.sketches.push(SketchReport {
            id: f.id,
            name: f.name.clone(),
            points: s.sketch.points.len(),
            curves: s.sketch.curves.len(),
            constraints,
            dimensions,
            constraints_mapped: t.constraints_mapped,
            dimensions_mapped: t.dimensions_mapped,
            dropped: t.dropped.into_iter().chain(t.counted_out).collect(),
        });
        let spatial = self.spatial_after(f, &s, component, &mut notes);
        self.record_sketch(
            f,
            uid,
            component,
            &s,
            t.points,
            t.curves,
            plane.world,
            spatial,
        );
        Ok(Mapped::partial(notes))
    }

    /// The 3D sketch of a sketch's 3D curves, right after it (`<name>
    /// 3D`); its notes, or why it did not come in, among the sketch's.
    fn spatial_after(
        &mut self,
        f: &Feature,
        s: &SketchFeature,
        component: ComponentUid,
        notes: &mut Vec<String>,
    ) -> Option<SpatialMade> {
        if s.sketch.wires.is_empty() {
            return None;
        }
        let name = format!("{} 3D", f.name);
        match self.spatial_sketch(f.id, &name, &s.sketch, f.component, component) {
            Ok((made, more)) => {
                notes.extend(more);
                Some(made)
            }
            Err(NotMapped::Failed(e) | NotMapped::Unmapped(e)) => {
                notes.push(format!("its 3D curves did not come in: {e}"));
                None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_sketch(
        &mut self,
        f: &Feature,
        uid: FeatureUid,
        _component: ComponentUid,
        s: &SketchFeature,
        points: HashMap<String, String>,
        curves: HashMap<String, String>,
        world: Option<Frame>,
        spatial: Option<SpatialMade>,
    ) {
        let frame = self
            .doc
            .sketch_output(uid)
            .map(|o| Frame {
                o: o.frame.origin,
                x: o.frame.x_axis,
                y: o.frame.y_axis,
            })
            .or(world)
            .unwrap_or(Frame::XY);
        self.sketches.insert(
            f.id,
            SketchMade {
                uid,
                points,
                curves,
                frame,
                sketch: s.sketch.clone(),
                spatial,
            },
        );
    }

    pub(super) fn translate_sketch(&mut self, s: &Sketch) -> Result<Translated, NotMapped> {
        self.translate_sketch_with(s, None)
    }

    /// [`Self::translate_sketch`]; with `without_offsets`, every offset of
    /// lines, arcs and circles is left out for that reason (the sketch was
    /// refused with them, mitcad#3985).
    pub(super) fn translate_sketch_with(
        &mut self,
        s: &Sketch,
        without_offsets: Option<&'static str>,
    ) -> Result<Translated, NotMapped> {
        let mut t = Translated {
            entities: Vec::new(),
            constraints: Vec::new(),
            dimensions: Vec::new(),
            points: HashMap::new(),
            curves: HashMap::new(),
            dropped: Vec::new(),
            counted_out: Vec::new(),
            constraints_mapped: 0,
            dimensions_mapped: 0,
            equations: Vec::new(),
            offsets: Vec::new(),
        };
        // Which points something uses (the origin only then).
        let mut used = vec![false; s.points.len()];
        for c in &s.curves {
            for p in point_ids(&c.kind) {
                if let Some(u) = used.get_mut(p) {
                    *u = true;
                }
            }
        }
        for c in &s.constraints {
            for p in constraint_points(&c.kind) {
                if let Some(u) = used.get_mut(p) {
                    *u = true;
                }
            }
        }
        let mut next = 1usize;
        let mut point_ids_of: Vec<Option<String>> = vec![None; s.points.len()];
        let mut fixed_by_constraint = vec![false; s.points.len()];
        for c in &s.constraints {
            if let ConstraintKind::Fix { p } = c.kind
                && let Some(f) = fixed_by_constraint.get_mut(p)
            {
                *f = true;
            }
        }
        let mut origin: Option<String> = None;
        for (i, p) in s.points.iter().enumerate() {
            if i == 0 && p.id == "origin" && !used[0] && !s.points.iter().any(|q| q.exprs.is_some())
            {
                continue;
            }
            let id = format!("p{next}");
            next += 1;
            let fixed = p.fixed || p.link.is_some() || fixed_by_constraint[i];
            let mut e = json!({"id": id, "type": "point", "at": p.pos});
            if fixed {
                e["fixed"] = json!(true);
            }
            t.entities.push(e);
            if i == 0 && p.id == "origin" {
                origin = Some(id.clone());
            }
            t.points.insert(p.id.clone(), id.clone());
            point_ids_of[i] = Some(id);
        }
        let pid =
            |i: usize| -> Result<String, String> {
                point_ids_of.get(i).cloned().flatten().ok_or_else(|| {
                    format!("a curve uses point {i}, which the sketch does not have")
                })
            };
        let mut curve_ids_of: Vec<Option<String>> = vec![None; s.curves.len()];
        for (i, c) in s.curves.iter().enumerate() {
            let id = format!("c{next}");
            next += 1;
            let mut e = match &c.kind {
                CurveKind::Line { a, b } => {
                    json!({"id": id, "type": "line", "start": pid(*a)?, "end": pid(*b)?})
                }
                CurveKind::Circle { c: center, r } => {
                    json!({"id": id, "type": "circle", "center": pid(*center)?, "radius": r})
                }
                CurveKind::Arc { c: center, a, b } => {
                    json!({"id": id, "type": "arc", "center": pid(*center)?,
                    "start": pid(*a)?, "end": pid(*b)?})
                }
                CurveKind::Ellipse { c: center, m, r } => json!({"id": id, "type": "ellipse",
                    "center": pid(*center)?, "major": pid(*m)?, "minor_radius": r}),
                CurveKind::Spline {
                    pts,
                    control,
                    degree,
                    periodic,
                    nurbs,
                    handles,
                } => {
                    let ids: Vec<String> = pts.iter().map(|p| pid(*p)).collect::<Result<_, _>>()?;
                    if *periodic {
                        t.dropped
                            .push(format!("{}: periodic (taken as an open spline)", c.id));
                    }
                    // Dragged tangent handles (format 55): MitCad fits the
                    // spline through its points with tangents of its own.
                    if !handles.is_empty() && !*control {
                        t.dropped.push(format!(
                            "{}: its tangent handles (it runs through its fit points as MitCad fits them)",
                            c.id
                        ));
                    }
                    if *control {
                        let mut e =
                            json!({"id": id, "type": "spline", "degree": degree, "control": ids});
                        // Its own knots and weights (format 49), as MitCad's
                        // spline takes them.
                        if let Some(n) = nurbs {
                            e["knots"] = json!(n.knots);
                            if !n.weights.is_empty() {
                                e["weights"] = json!(n.weights);
                            }
                        }
                        e
                    } else {
                        json!({"id": id, "type": "fitted_spline", "points": ids})
                    }
                }
                // A conic with its Rho (mitcad#2236). The file's Rho lies
                // in (0, 1) as SolidCraft makes it; one outside is taken at
                // the nearest Rho a conic has, and said.
                CurveKind::Conic { a, b, apex, rho } => {
                    let r = rho.clamp(1e-6, 1.0 - 1e-6);
                    if r != *rho || !rho.is_finite() {
                        t.dropped.push(format!(
                            "{}: its Rho {rho} is outside (0, 1) (taken as {r})",
                            c.id
                        ));
                    }
                    let r = if r.is_finite() { r } else { 0.5 };
                    json!({"id": id, "type": "conic", "start": pid(*a)?, "end": pid(*b)?,
                        "apex": pid(*apex)?, "rho": r})
                }
            };
            if c.centerline {
                e["centerline"] = json!(true);
            } else if c.is_construction() {
                e["construction"] = json!(true);
            }
            if c.fixed || c.link.is_some() {
                e["fixed"] = json!(true);
            }
            t.entities.push(e);
            t.curves.insert(c.id.clone(), id.clone());
            curve_ids_of[i] = Some(id);
        }
        let cid = |i: usize| -> Result<String, String> {
            curve_ids_of.get(i).cloned().flatten().ok_or_else(|| {
                format!("a constraint uses curve {i}, which the sketch does not have")
            })
        };
        let mut next_k = 1usize;
        // The sketch's x axis, made for the first angle from it.
        let mut axis_x: Option<String> = None;
        for c in &s.constraints {
            let k = format!("k{next_k}");
            next_k += 1;
            use ConstraintKind as C;
            let constraint = match &c.kind {
                C::Coincident { p, q } => {
                    Some(json!({"type": "coincident", "point": pid(*p)?, "entity": pid(*q)?}))
                }
                C::PointOnCurve { p, c } => {
                    Some(json!({"type": "coincident", "point": pid(*p)?, "entity": cid(*c)?}))
                }
                // A point at a share of a curve's length (format 51): on the
                // curve where the file places it; the share is left out.
                C::PointAlong { p, c: curve, .. } => {
                    t.dropped.push(format!(
                        "{}: its share along the curve (the point stays on the curve where it is)",
                        c.id
                    ));
                    Some(json!({"type": "coincident", "point": pid(*p)?, "entity": cid(*curve)?}))
                }
                C::Horizontal { l } => Some(json!({"type": "horizontal", "line": cid(*l)?})),
                C::Vertical { l } => Some(json!({"type": "vertical", "line": cid(*l)?})),
                C::HorizontalPoints { p, q } => {
                    Some(json!({"type": "horizontal_points", "a": pid(*p)?, "b": pid(*q)?}))
                }
                C::VerticalPoints { p, q } => {
                    Some(json!({"type": "vertical_points", "a": pid(*p)?, "b": pid(*q)?}))
                }
                C::Parallel { a, b } => {
                    Some(json!({"type": "parallel", "a": cid(*a)?, "b": cid(*b)?}))
                }
                C::Perpendicular { a, b } => {
                    Some(json!({"type": "perpendicular", "a": cid(*a)?, "b": cid(*b)?}))
                }
                C::Collinear { a, b } => {
                    Some(json!({"type": "collinear", "a": cid(*a)?, "b": cid(*b)?}))
                }
                C::Tangent { a, b } => {
                    Some(json!({"type": "tangent", "a": cid(*a)?, "b": cid(*b)?}))
                }
                C::Equal { a, b } => Some(json!({"type": "equal", "a": cid(*a)?, "b": cid(*b)?})),
                C::Concentric { a, b } => {
                    Some(json!({"type": "concentric", "a": cid(*a)?, "b": cid(*b)?}))
                }
                C::Smooth { a, b } => Some(json!({"type": "smooth", "a": cid(*a)?, "b": cid(*b)?})),
                C::Midpoint { p, l } => {
                    Some(json!({"type": "midpoint", "point": pid(*p)?, "curve": cid(*l)?}))
                }
                C::Symmetric { p, q, l } => Some(
                    json!({"type": "symmetric", "a": pid(*p)?, "b": pid(*q)?, "axis": cid(*l)?}),
                ),
                // The lines mirror, their ends may slide (format 76):
                // MitCad's relation of two lines mirrors their ends, so the
                // mirrors of one line's ends lie on the other line.
                C::SymmetricLines { a, b, l } => {
                    let ends = line_ends(s, *a)?;
                    let (from, to) = line_ends(s, *l)?;
                    let at = |i: usize| -> Result<[f64; 2], String> {
                        s.points
                            .get(i)
                            .map(|p| p.pos)
                            .ok_or_else(|| "a line's end is not in the sketch".to_owned())
                    };
                    let (from, to) = (at(from)?, at(to)?);
                    let mut relations = Vec::new();
                    for end in [ends.0, ends.1] {
                        let id = format!("p{next}");
                        next += 1;
                        t.entities.push(
                            json!({"id": id, "type": "point", "at": mirrored(at(end)?, from, to)}),
                        );
                        relations.push(json!({"type": "symmetric", "a": pid(end)?, "b": id,
                            "axis": cid(*l)?}));
                        relations
                            .push(json!({"type": "coincident", "point": id, "entity": cid(*b)?}));
                    }
                    for (i, mut relation) in relations.into_iter().enumerate() {
                        if i > 0 {
                            next_k += 1;
                        }
                        relation["id"] = json!(format!("k{}", next_k - 1));
                        t.constraints.push(relation);
                    }
                    t.constraints_mapped += 1;
                    continue;
                }
                C::Fix { .. } => {
                    // The point is fixed where the file has it.
                    t.constraints_mapped += 1;
                    continue;
                }
                // With its offset (mitcad#3980, `sketch_offsets`).
                C::OffsetDistance { .. } => continue,
                _ => None,
            };
            if let Some(mut con) = constraint {
                con["id"] = json!(k);
                t.constraints.push(con);
                t.constraints_mapped += 1;
                continue;
            }
            // Dimensions.
            let dim = match &c.kind {
                C::Distance { p, q, .. } => {
                    Some(json!({"type": "distance", "a": pid(*p)?, "b": pid(*q)?}))
                }
                C::DistanceX { p, q, .. } => {
                    Some(json!({"type": "horizontal_distance", "a": pid(*p)?, "b": pid(*q)?}))
                }
                C::DistanceY { p, q, .. } => {
                    Some(json!({"type": "vertical_distance", "a": pid(*p)?, "b": pid(*q)?}))
                }
                C::PointLineDistance { p, l, .. } => Some(
                    json!({"type": "point_line_distance", "point": pid(*p)?, "line": cid(*l)?}),
                ),
                C::Length { l, .. } => Some(json!({"type": "length", "line": cid(*l)?})),
                C::Radius { c, .. } => Some(json!({"type": "radius", "curve": cid(*c)?})),
                C::Diameter { c, .. } => Some(json!({"type": "diameter", "curve": cid(*c)?})),
                C::ArcLength { c, .. } => Some(json!({"type": "arc_length", "arc": cid(*c)?})),
                C::LinearDiameter { p, l, .. } => {
                    Some(json!({"type": "linear_diameter", "axis": cid(*l)?, "entity": pid(*p)?}))
                }
                // The distances to a circle's edge as MitCad's tangent
                // dimensions, which take a value above zero. One along an
                // axis, or between circles that cross, has none.
                C::LineCircleDistance {
                    l,
                    c,
                    value,
                    inside,
                    far,
                } if *value > 0.0 => Some(json!({"type": "tangent_distance", "circle": cid(*c)?,
                    "line": cid(*l)?, "side": edge_side(*inside, *far)})),
                C::PointCircleDistance {
                    p,
                    c,
                    value,
                    inside,
                    far,
                    axis: None,
                } if *value > 0.0 => Some(json!({"type": "tangent_point_distance",
                    "circle": cid(*c)?, "point": pid(*p)?, "side": edge_side(*inside, *far)})),
                C::CircleCircleDistance {
                    a,
                    b,
                    value,
                    circles,
                    axis: None,
                } if *value > 0.0 => match circles.as_deref() {
                    None | Some("apart") => Some((a, b, "outside")),
                    Some("nested") => Some((a, b, "inside")),
                    Some("overall") => Some((a, b, "far")),
                    // From the first one's near side to the second's far one.
                    Some("far_b") => Some((a, b, "near_far")),
                    Some("far_a") => Some((b, a, "near_far")),
                    _ => None,
                }
                .map(|(a, b, side)| -> Result<Value, String> {
                    Ok(
                        json!({"type": "tangent_circle_distance", "a": cid(*a)?, "b": cid(*b)?,
                        "side": side}),
                    )
                })
                .transpose()?,
                // A slot's overall length: between its caps' far sides.
                C::SlotOverallLength { a, b, value } if *value > 0.0 => Some(
                    json!({"type": "tangent_circle_distance", "a": cid(*a)?, "b": cid(*b)?,
                        "side": "far"}),
                ),
                // An arc's sweep, signed in the file, more than nothing and
                // less than a turn in MitCad.
                C::ArcSweep { c, value }
                    if (1e-9..std::f64::consts::TAU - 1e-9).contains(&value.abs()) =>
                {
                    let mut d = json!({"type": "arc_angle", "arc": cid(*c)?});
                    if *value < 0.0 {
                        d["negative"] = json!(true);
                    }
                    Some(d)
                }
                C::Angle { a, b, value, flip } => {
                    let mut d = json!({"type": "angle", "a": cid(*a)?, "b": cid(*b)?});
                    if *flip {
                        d["reverse_b"] = json!(true);
                    }
                    if *value < 0.0 {
                        // The sector's angle: the size of the signed one.
                        d["negative"] = json!(true);
                    }
                    Some(d)
                }
                C::LineAngle { l, value } => {
                    // A level or upright line of a fixed value: a relation.
                    let turns = value / std::f64::consts::FRAC_PI_2;
                    let level_or_upright = (turns - turns.round()).abs() < 1e-9;
                    if !c.driven
                        && level_or_upright
                        && c.param.as_deref().is_none_or(|n| {
                            self.design
                                .params
                                .iter()
                                .find(|p| p.name == n)
                                .is_none_or(|p| {
                                    mitcad_solidcraft::expr::literal(
                                        &p.expr,
                                        std::f64::consts::PI / 180.0,
                                    )
                                    .is_some()
                                })
                        })
                    {
                        let kind = if turns.round() as i64 % 2 == 0 {
                            "horizontal"
                        } else {
                            "vertical"
                        };
                        t.constraints
                            .push(json!({"id": k, "type": kind, "line": cid(*l)?}));
                        t.constraints_mapped += 1;
                        continue;
                    }
                    // Any other (mitcad#4447): the angle between the line's
                    // direction and the sketch's x axis, the sector of the
                    // signed angle's size. A line along the axis has no
                    // sector (a formula's level line is left out).
                    let half_turns = value / std::f64::consts::PI;
                    if value.is_finite()
                        && value.abs() <= std::f64::consts::PI + 1e-9
                        && (half_turns - half_turns.round()).abs() > 1e-9
                    {
                        let axis = x_axis(&mut t, &mut next, origin.as_deref(), &mut axis_x);
                        let mut d = json!({"type": "angle", "a": cid(*l)?, "b": axis,
                            "reverse_a": false, "reverse_b": false});
                        if *value < 0.0 {
                            d["negative"] = json!(true);
                        }
                        Some(d)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(mut d) = dim else {
                t.dropped.push(format!("{} ({})", c.id, c.kind.name()));
                continue;
            };
            let negative = d.get("negative").is_some();
            if let Some(o) = d.as_object_mut() {
                o.remove("negative");
            }
            d["id"] = json!(k);
            if c.driven {
                d["driven"] = json!(true);
                if let Some(n) = c.reference() {
                    d["reference"] = json!(self.params.reference(self.doc, n));
                }
            } else {
                let expr = c
                    .param
                    .as_ref()
                    .and_then(|n| self.design.params.iter().find(|p| &p.name == n))
                    .map(|p| p.expr.clone())
                    .unwrap_or_else(|| {
                        let v = c.kind.value().unwrap_or(0.0);
                        if c.kind.is_angle() {
                            format!("{} deg", v.to_degrees())
                        } else {
                            format!("{v}")
                        }
                    });
                let kind = if c.kind.is_angle() {
                    Kind::Angle
                } else {
                    Kind::Length
                };
                let value = if negative {
                    self.params
                        .slot_of(self.doc, c.param.as_deref(), &expr, kind, |n| {
                            format!("abs({n})")
                        })?
                } else {
                    self.params
                        .slot(self.doc, c.param.as_deref(), &expr, kind)?
                };
                d["value"] = json!(value);
            }
            t.dimensions.push(d);
            t.dimensions_mapped += 1;
        }
        // Points placed by parameters: signed distances from the origin.
        for p in &s.points {
            let Some(exprs) = &p.exprs else { continue };
            let (Some(o), Ok(id)) = (origin.clone(), t.points.get(&p.id).cloned().ok_or(())) else {
                continue;
            };
            for (kind, e) in [
                ("horizontal_distance", &exprs.x),
                ("vertical_distance", &exprs.y),
            ] {
                let Some(e) = e else { continue };
                let reads = Reads::Feature(Kind::Length);
                let value = self.params.expression(self.doc, e, &reads)?;
                let k = format!("k{next_k}");
                next_k += 1;
                t.dimensions.push(
                    json!({"id": k, "type": kind, "a": o, "b": id, "signed": true, "value": value}),
                );
            }
            // The point moves with them.
            if let Some(e) = t.entities.iter_mut().find(|e| e["id"] == json!(id))
                && let Some(o) = e.as_object_mut()
            {
                o.remove("fixed");
            }
        }
        // (3D curves come in as a 3D sketch of their own, mitcad#2157.)
        // Counted, each a whole message for one and for several, the count
        // a plural template's (mitcad#3077): no English plural ending.
        let plural_count = s.patterns.len();
        match plural_count {
            0 => {}
            1 => t
                .counted_out
                .push("a sketch pattern is left out of the sketch".to_owned()),
            _ => t.counted_out.push(format!(
                "{plural_count} sketch patterns are left out of the sketch"
            )),
        }
        // Offsets as the sketch's offset records, or left out with the
        // reason (mitcad#3980).
        self.sketch_offsets(
            s,
            &mut t,
            &mut super::sketch_offsets::Numbering {
                next: &mut next,
                next_k: &mut next_k,
                points: &point_ids_of,
                curves: &curve_ids_of,
                fixed_by_constraint: &fixed_by_constraint,
            },
            without_offsets,
        )?;
        // Equation curves keep their formulas (mitcad#2237); one that cannot
        // stays the spline it placed.
        for q in &s.equations {
            if let Err(why) = self.equation_curve(s, q, &mut t) {
                t.dropped.push(format!(
                    "the formula of an equation curve: {why} (it stays the spline it placed)"
                ));
            }
        }
        let wire_links = wire_links(s);
        for l in &s.links {
            // A link that owns only 3D curves: they are the 3D sketch's.
            let id = l.get("id").and_then(Value::as_str).unwrap_or_default();
            if wire_links.iter().any(|w| w == id)
                && !s.points.iter().any(|p| p.link.as_deref() == Some(id))
                && !s.curves.iter().any(|c| c.link.as_deref() == Some(id))
            {
                continue;
            }
            // The link's kind is its `kind` (a text's source is a `text`).
            let what = if is_text_link(l) {
                "a text (its letters' outlines are fixed where they are: a new text or font does not change them)"
            } else {
                // Taken out again for a link that follows its source as a
                // linked projection (`sketch_links`, mitcad#5634).
                super::sketch_links::FIXED_LINK
            };
            t.dropped.push(what.to_owned());
        }
        Ok(t)
    }

    /// Whether a profile of `picked` ([`Importer::profiles`]) has a hole.
    pub(super) fn any_has_holes(&self, sketch: u64, picked: &[Value]) -> bool {
        let Some(output) = self
            .sketches
            .get(&sketch)
            .and_then(|made| self.doc.sketch_output(made.uid))
        else {
            return false;
        };
        output.region_info.iter().any(|r| {
            let key = r.profile.key.to_string();
            !r.holes.is_empty()
                && picked
                    .iter()
                    .any(|p| p.get("region").and_then(Value::as_str) == Some(key.as_str()))
        })
    }

    /// The profile regions a selection means, as Mitcad profile references.
    pub(super) fn profiles(&self, sketch: u64, sel: &ProfileSel) -> Result<Vec<Value>, String> {
        // A list that mixes forms: each entry as its own form, in order.
        if let ProfileSel::Mixed { picks } = sel {
            let mut found: Vec<Value> = Vec::new();
            for pick in picks {
                if matches!(
                    pick,
                    ProfileSel::Mixed { .. }
                        | ProfileSel::DrawnMaterial
                        | ProfileSel::DrawnMaterialFilled
                ) {
                    return Err("the mixed profile selection holds a pick of several".to_owned());
                }
                for reference in self.profiles(sketch, pick)? {
                    if !found.contains(&reference) {
                        found.push(reference);
                    }
                }
            }
            return Ok(found);
        }
        let made = self
            .sketches
            .get(&sketch)
            .ok_or_else(|| format!("sketch {sketch} did not come in"))?;
        let output = self
            .doc
            .sketch_output(made.uid)
            .ok_or_else(|| "the sketch does not evaluate".to_owned())?;
        let reference = |key: String| json!({"sketch": made.uid.to_string(), "region": key});
        let all: Vec<&mitcad_model::sketch::regions::Region> = output.region_info.iter().collect();
        if all.is_empty() {
            return Err("the sketch has no closed profile".to_owned());
        }
        let outer_curves = super::curve_loops::outer_curves;
        let keys = |found: Vec<usize>| -> Vec<String> {
            found
                .into_iter()
                .map(|i| all[i].profile.key.to_string())
                .collect()
        };
        let picked: Vec<String> = match sel {
            // Every profile, a text's letters with their counters as holes:
            // the counters themselves are left out (mitcad#2875).
            ProfileSel::All => {
                let text = text_curves(made);
                let counters = text_counters(&all, &text, &outer_curves);
                all.iter()
                    .zip(counters)
                    .filter(|(_, counter)| !*counter)
                    .map(|(r, _)| r.profile.key.to_string())
                    .collect()
            }
            ProfileSel::Indices { indices } => {
                let mut regions: Vec<&&mitcad_model::sketch::regions::Region> =
                    all.iter().collect();
                // SolidCraft's profile list (`assemble` in its
                // crates/sketch/src/profiles.rs, mitcad#4414): by the first
                // of a profile's outer curves in the file's curve order,
                // then larger first. A curve with no Mitcad counterpart (a
                // link's, a text's) ranks no profile; a profile with no
                // ranked curve goes last, as SolidCraft's `usize::MAX`.
                // Ties keep the sketch's region order (the sort is stable).
                let mut rank: HashMap<&str, usize> = HashMap::new();
                for (i, c) in made.sketch.curves.iter().enumerate() {
                    if let Some(m) = made.curves.get(&c.id) {
                        rank.entry(m.as_str()).or_insert(i);
                    }
                }
                let first = |r: &mitcad_model::sketch::regions::Region| {
                    outer_curves(r)
                        .iter()
                        .filter_map(|c| rank.get(c.as_str()).copied())
                        .min()
                        .unwrap_or(usize::MAX)
                };
                regions.sort_by(|a, b| first(a).cmp(&first(b)).then(b.area.total_cmp(&a.area)));
                indices
                    .iter()
                    .map(|i| {
                        regions
                            .get(*i)
                            .map(|r| r.profile.key.to_string())
                            .ok_or_else(|| format!("the sketch has no profile {i}"))
                    })
                    .collect::<Result<_, _>>()?
            }
            // The profile the loop bounds; when it bounds none exactly (other
            // curves cut its region, or a curve of it is gone), the ones it
            // stands for as SolidCraft picks them (mitcad#4447).
            ProfileSel::Curves { loops, sides } => {
                let mut picked = Vec::new();
                for (k, l) in loops.iter().enumerate() {
                    // The sides saved with the loop tell twins apart, and
                    // name its region when a curve cuts it now (mitcad#7141).
                    let sided = || {
                        let saved = sides.get(k).filter(|s| !s.is_empty())?;
                        super::profile_picks::sided(made, &output.solved, &all, saved, true).ok()
                    };
                    let mapped: Result<Vec<String>, String> =
                        l.iter().map(|c| made.curve(c)).collect();
                    let found: Vec<_> = match &mapped {
                        Ok(want) => {
                            let mut want = want.clone();
                            want.sort();
                            want.dedup();
                            all.iter().filter(|r| outer_curves(r) == want).collect()
                        }
                        Err(_) => Vec::new(),
                    };
                    match found.as_slice() {
                        [r] => picked.push(r.profile.key.to_string()),
                        [] => {
                            let pieces =
                                super::curve_loops::fallback(made, &output.solved, &all, l)
                                    .or_else(sided)
                                    .ok_or_else(|| match &mapped {
                                        Err(e) => e.clone(),
                                        Ok(_) => {
                                            format!("no profile is bounded by the curves {l:?}")
                                        }
                                    })?;
                            picked.extend(keys(pieces));
                        }
                        _ => {
                            picked.extend(keys(sided().ok_or_else(|| {
                                format!("several profiles are bounded by the curves {l:?}")
                            })?));
                        }
                    }
                }
                picked
            }
            ProfileSel::WholeBoundaries { profiles } => profiles
                .iter()
                .map(|p| {
                    let mut want: Vec<String> = p
                        .outer
                        .iter()
                        .map(|c| made.curve(c))
                        .collect::<Result<_, _>>()?;
                    want.sort();
                    want.dedup();
                    all.iter()
                        .find(|r| outer_curves(r) == want)
                        .map(|r| r.profile.key.to_string())
                        .ok_or_else(|| format!("no profile is bounded by the curves {:?}", p.outer))
                })
                .collect::<Result<_, _>>()?,
            ProfileSel::Points { points } => points
                .iter()
                .map(|p| {
                    all.iter()
                        .filter(|r| {
                            inside(&r.outline, *p) && !r.holes.iter().any(|h| inside(h, *p))
                        })
                        .min_by(|a, b| a.area.total_cmp(&b.area))
                        .map(|r| r.profile.key.to_string())
                        .ok_or_else(|| format!("no profile holds the point {p:?}"))
                })
                .collect::<Result<_, _>>()?,
            // The outline of an offset's curves (mitcad#3985): the profile
            // whose outer loop they are (what lies inside it its holes, as
            // the sketch has them): of the profiles bounded by all of them,
            // the one with the smallest outer loop (a larger one has the
            // outline as a hole).
            ProfileSel::OffsetBoundaries { associations } => associations
                .iter()
                .map(|a| {
                    let outputs = super::sketch_offsets::boundary_outputs(&made.sketch, a)
                        .ok_or("an offset outline the sketch does not have")?;
                    let want: Vec<String> = outputs
                        .iter()
                        .map(|c| made.curve(c))
                        .collect::<Result<_, _>>()?;
                    all.iter()
                        .filter(|r| {
                            let have = outer_curves(r);
                            want.iter().all(|c| have.contains(c))
                        })
                        .min_by(|x, y| {
                            polygon_area(&x.outline).total_cmp(&polygon_area(&y.outline))
                        })
                        .map(|r| r.profile.key.to_string())
                        .ok_or_else(|| "no profile is bounded by an offset's outline".to_owned())
                })
                .collect::<Result<_, String>>()?,
            // The whole faces the sketch's projections outline (format 76,
            // mitcad#4893): every profile inside them.
            ProfileSel::LinkedFaces { links } => keys(super::curve_loops::linked_faces(
                made,
                &output.solved,
                &all,
                links,
            )?),
            // The formats after 63 (mitcad#7141, `profile_picks`).
            ProfileSel::DrawnMaterial | ProfileSel::DrawnMaterialFilled => {
                let filled = *sel == ProfileSel::DrawnMaterialFilled;
                keys(super::profile_picks::drawn_material(
                    made,
                    &output.solved,
                    &all,
                    filled,
                ))
            }
            ProfileSel::SidedCurves { loops } => {
                let mut picked = Vec::new();
                for l in loops {
                    picked.extend(keys(super::profile_picks::sided(
                        made,
                        &output.solved,
                        &all,
                        l,
                        false,
                    )?));
                }
                picked
            }
            ProfileSel::TextRegions { links } => {
                keys(super::profile_picks::text_letters(made, &all, links)?)
            }
            // Resolved above, entry by entry.
            ProfileSel::Mixed { .. } => Vec::new(),
        };
        let mut seen = Vec::new();
        Ok(picked
            .into_iter()
            .filter(|k| {
                let new = !seen.contains(k);
                seen.push(k.clone());
                new
            })
            .map(reference)
            .collect())
    }
}

/// The sketch's own x axis as MitCad's sketches have it (mitcad#500), for
/// an angle from it (mitcad#4447): a fixed construction line from a fixed
/// point at the origin (the file's origin, else one made) along x, its far
/// end fixed, both marked as the x axis. Made once; `axis` keeps its id.
fn x_axis(
    t: &mut Translated,
    next: &mut usize,
    origin: Option<&str>,
    axis: &mut Option<String>,
) -> String {
    if let Some(line) = axis {
        return line.clone();
    }
    let fixed_origin = origin.filter(|o| {
        t.entities
            .iter()
            .any(|e| e["id"] == json!(o) && e["fixed"] == json!(true))
    });
    let start = match fixed_origin {
        Some(o) => o.to_owned(),
        None => {
            let id = format!("p{next}");
            *next += 1;
            t.entities
                .push(json!({"id": id, "type": "point", "at": [0.0, 0.0], "fixed": true}));
            id
        }
    };
    let end = format!("p{next}");
    *next += 1;
    let line = format!("c{next}");
    *next += 1;
    let length = mitcad_model::sketch::axes::AXIS_LENGTH;
    t.entities
        .push(json!({"id": end, "type": "point", "at": [length, 0.0],
        "fixed": true, "axis": "x"}));
    t.entities.push(
        json!({"id": line, "type": "line", "start": start, "end": end,
        "construction": true, "fixed": true, "axis": "x"}),
    );
    *axis = Some(line.clone());
    line
}

/// Which side of a circle a distance to its edge measures to, by MitCad's
/// name.
fn edge_side(inside: bool, far: bool) -> &'static str {
    match (far, inside) {
        (true, _) => "far",
        (false, true) => "inside",
        (false, false) => "outside",
    }
}

/// The ends of the line at `i`, as points of the sketch.
fn line_ends(s: &Sketch, i: usize) -> Result<(usize, usize), String> {
    match s.curves.get(i).map(|c| &c.kind) {
        Some(CurveKind::Line { a, b }) => Ok((*a, *b)),
        _ => Err("a symmetry of two lines names a curve that is not a line".to_owned()),
    }
}

/// `p` mirrored about the line through `from` and `to`.
fn mirrored(p: [f64; 2], from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
    let d = [to[0] - from[0], to[1] - from[1]];
    let length2 = d[0] * d[0] + d[1] * d[1];
    if length2 == 0.0 {
        return p;
    }
    let along = ((p[0] - from[0]) * d[0] + (p[1] - from[1]) * d[1]) / length2;
    let foot = [from[0] + along * d[0], from[1] + along * d[1]];
    [2.0 * foot[0] - p[0], 2.0 * foot[1] - p[1]]
}

fn point_ids(c: &CurveKind) -> Vec<usize> {
    match c {
        CurveKind::Line { a, b } => vec![*a, *b],
        CurveKind::Circle { c, .. } => vec![*c],
        CurveKind::Arc { c, a, b } => vec![*c, *a, *b],
        CurveKind::Ellipse { c, m, .. } => vec![*c, *m],
        CurveKind::Spline { pts, .. } => pts.clone(),
        CurveKind::Conic { a, b, apex, .. } => vec![*a, *b, *apex],
    }
}

fn constraint_points(c: &ConstraintKind) -> Vec<usize> {
    use ConstraintKind as C;
    match *c {
        C::PatternPoint { p, q }
        | C::Coincident { p, q }
        | C::HorizontalPoints { p, q }
        | C::VerticalPoints { p, q } => {
            vec![p, q]
        }
        C::Distance { p, q, .. } | C::DistanceX { p, q, .. } | C::DistanceY { p, q, .. } => {
            vec![p, q]
        }
        C::Symmetric { p, q, .. } => vec![p, q],
        C::PointOnCurve { p, .. }
        | C::PointAlong { p, .. }
        | C::Midpoint { p, .. }
        | C::Fix { p }
        | C::PointLineDistance { p, .. }
        | C::PointCircleDistance { p, .. }
        | C::LinearDiameter { p, .. } => vec![p],
        _ => Vec::new(),
    }
}

/// Whether a link of the file's sketch is a text (`kind: "text"`; its
/// source is a `text` too).
pub(super) fn is_text_link(l: &Value) -> bool {
    l.get("kind").and_then(Value::as_str) == Some("text")
        || l.pointer("/source/type").and_then(Value::as_str) == Some("text")
}

/// The MitCad ids of the curves a sketch's texts own: their letters'
/// outlines, which come in as fixed curves.
pub(super) fn text_curves(made: &SketchMade) -> Vec<String> {
    let texts: Vec<&str> = made
        .sketch
        .links
        .iter()
        .filter(|l| is_text_link(l))
        .filter_map(|l| l.get("id").and_then(Value::as_str))
        .collect();
    if texts.is_empty() {
        return Vec::new();
    }
    let mut ids: Vec<String> = made
        .sketch
        .curves
        .iter()
        .filter(|c| c.link.as_deref().is_some_and(|l| texts.contains(&l)))
        .filter_map(|c| made.curves.get(&c.id).cloned())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// For each region, whether it is the counter of a letter (the hole of
/// an o, a B or an 8), as SolidCraft tells it for "all profiles"
/// (mitcad#2875): a region bounded by text outlines alone that lies
/// inside an odd number of larger such regions. The letter's own region
/// has the counter as a hole already; taking the counter too would fill
/// the letter in.
pub(super) fn text_counters(
    regions: &[&mitcad_model::sketch::regions::Region],
    text: &[String],
    outer_curves: &impl Fn(&mitcad_model::sketch::regions::Region) -> Vec<String>,
) -> Vec<bool> {
    if text.is_empty() {
        return vec![false; regions.len()];
    }
    let text_only: Vec<bool> = regions
        .iter()
        .map(|r| {
            let curves = outer_curves(r);
            !curves.is_empty() && curves.iter().all(|c| text.binary_search(c).is_ok())
        })
        .collect();
    let areas: Vec<f64> = regions.iter().map(|r| polygon_area(&r.outline)).collect();
    (0..regions.len())
        .map(|i| {
            let Some(probe) = regions[i].outline.first().copied() else {
                return false;
            };
            if !text_only[i] {
                return false;
            }
            let depth = (0..regions.len())
                .filter(|&j| {
                    j != i
                        && text_only[j]
                        && areas[j] > areas[i]
                        && inside(&regions[j].outline, probe)
                })
                .count();
            depth % 2 == 1
        })
        .collect()
}

/// The area a closed polygon bounds.
pub(super) fn polygon_area(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    twice.abs() / 2.0
}

/// Whether a point lies inside a closed polygon (even-odd).
pub(super) fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}
