// SPDX-License-Identifier: MIT
//! A sketch whose own curves leave its plane (mitcad#4223): the file draws
//! lines from the corners of a square in the plane up to an apex above
//! it, and a line between two points on them, in one sketch. A planar
//! sketch keeps only the points' x and y, which flattens those lines into
//! the plane; the plane through two of them, and the panel extruded from
//! the loop they close, then come out wrong.
//!
//! Such a sketch comes in as the planar sketch first (its translation,
//! its levels of inactive constraints and its check against the file's x
//! and y, as every sketch), then becomes a 3D sketch in place
//! (`Document::convert_sketch_to_spatial`, the user's 3D Sketch check
//! box), which keeps every id, its profile regions and every relation
//! (in-plane relations on the x and y of their points). Then:
//!
//! - its own points off the plane ([`lifted_points`]: not of a reference
//!   curve, more than [`OFF_PLANE`] from the plane in the file) leave the
//!   On Sketch Plane relation and go to the file's heights;
//! - the in-plane relations that name them and have a form in space that
//!   the file's geometry keeps become that form ([`spatial_relations`]):
//!   a point on a line (the file's coincidence of a point and a curve) on
//!   the line in space, a midpoint the middle of the line in space, equal
//!   lines equal in true length. The others stay in-plane relations, which
//!   hold the x and y of the points as the file's in-plane relations do;
//! - the sketch is solved, and kept only where every point is where the
//!   file has it, x, y and height. Otherwise the planar sketch stays, and
//!   the item says so.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_dump::SketchDetail;
use mitcad_model::EntityUid;
use mitcad_model::FeatureUid;
use mitcad_model::sketch::spatial::{
    SpatialConstraintKind, SpatialDimensionKind, SpatialSketchDef,
};
use mitcad_model::sketch::spatial_edit::{SpatialEdit, SpatialPointInput};
use mitcad_model::sketch::{ConstraintKind, ConstraintUid, DimensionKind, Ref};
use mitcad_vec3::{add_scaled, distance, dot, scale, sub};

use serde_json::Value;

use crate::geom::mm;
use crate::{ImportKernel, Importer};

/// How far off the sketch's plane a point of the file lies, mm, before it
/// is off it: the 3D sketch's own tolerance for lying in its plane.
pub(crate) const OFF_PLANE: f64 = 1e-6;

/// How far a point of the 3D sketch may be from the file's after the
/// solve, mm (as a planar sketch's points are checked).
const KEPT: f64 = 1e-4;

/// The sketch's own points off its plane, by their MitCad ids, with their
/// heights along the sketch's normal (mm): every point more than
/// [`OFF_PLANE`] from the plane that is no reference point and defines no
/// reference curve, when one of them defines one of the sketch's own
/// curves. Empty for a sketch whose own curves lie in its plane (points of
/// reference curves off it are linked geometry, which the planar sketch
/// takes as it does), and for one whose own points all lie at one height
/// (within the import's geometric tolerance, `refs::geometric_tolerance`):
/// its own geometry lies in one plane parallel to the sketch's, a planar
/// sketch that the file keeps off its plane (a lid's sketch 16 mm under
/// its construction plane, with lines on projections of a circuit board's
/// edges). Nothing of it leans out of the plane: the planar sketch takes
/// it, moved along its normal, as before mitcad#4223. A 3D sketch of it
/// would instead attach its projections to their source edges in space
/// and pull points on them off the file's places (up to 1.6 mm in that
/// design).
pub(crate) fn lifted_points(
    detail: &SketchDetail,
    ids: &HashMap<String, String>,
) -> BTreeMap<EntityUid, f64> {
    let curves = detail.curves.as_deref().unwrap_or(&[]);
    let defining = |c: &mitcad_dump::SketchCurve| -> Vec<String> {
        [
            c.start_sketch_point.clone(),
            c.end_sketch_point.clone(),
            c.center_sketch_point.clone(),
            c.apex_sketch_point.clone(),
        ]
        .into_iter()
        .flatten()
        .flatten()
        .chain(c.fit_points.iter().flatten().cloned())
        .chain(c.control_points.iter().flatten().cloned())
        .collect()
    };
    let mut of_reference: BTreeSet<String> = BTreeSet::new();
    let mut of_own: BTreeSet<String> = BTreeSet::new();
    for c in curves {
        let set = if c.is_reference == Some(true) {
            &mut of_reference
        } else {
            &mut of_own
        };
        set.extend(defining(c));
    }
    let mut out = BTreeMap::new();
    // The lowest and highest of the own points, in the plane or off it.
    let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in detail.points.as_deref().unwrap_or(&[]) {
        let (Some(id), Some(at)) = (p.id.as_deref(), p.xyz) else {
            continue;
        };
        let height = mm(at[2]);
        if p.is_reference == Some(true) || of_reference.contains(id) {
            continue;
        }
        let Some(uid) = ids.get(id).and_then(|name| point_uid(name)) else {
            continue;
        };
        if of_own.contains(id) {
            lowest = lowest.min(height);
            highest = highest.max(height);
        }
        if height.abs() > OFF_PLANE {
            out.insert(uid, height);
        }
    }
    // One height within the import's geometric tolerance (mitcad#224,
    // mitcad#4382): other saves of that lid keep one end of an own line
    // 0.03 mm long 2.8e-5 mm higher than every other own point, which is
    // the file's rounding, not a line that leans out of the plane.
    let one_height = crate::refs::geometric_tolerance().max(OFF_PLANE);
    if highest - lowest <= one_height || highest.abs().max(lowest.abs()) <= OFF_PLANE {
        return BTreeMap::new();
    }
    // A reference point coincident in space with a lifted point belongs
    // at its height too (the centre of the lamp's two included circles).
    let points: HashMap<_, _> = detail
        .points
        .iter()
        .flatten()
        .filter_map(|p| Some((p.id.as_deref()?, p.xyz?)))
        .collect();
    for c in detail.constraints.iter().flatten() {
        if c.constraint_type.as_deref() != Some("CoincidentConstraint") {
            continue;
        }
        let refs = super::refs(c.refs.as_ref(), &["point", "entity"]);
        let [super::RefOf::Local(a), super::RefOf::Local(b)] = refs.as_slice() else {
            continue;
        };
        let point = |name: &str| Some((point_uid(ids.get(name)?)?, *points.get(name)?));
        if let (Some((a, x)), Some((b, y))) = (point(a), point(b))
            && (out.contains_key(&a) || out.contains_key(&b))
            && mm(distance(x, y)) <= OFF_PLANE
        {
            out.insert(a, mm(x[2]));
            out.insert(b, mm(y[2]));
        }
    }
    out
}

/// A MitCad point id (`p12`) as its uid.
fn point_uid(name: &str) -> Option<EntityUid> {
    name.strip_prefix('p')?.parse().ok().map(EntityUid)
}

/// A distance before the planar translation projected it.
#[derive(Debug)]
pub struct FileLength {
    pub id: ConstraintUid,
    pub height: f64,
    pub value: Option<mitcad_model::ValueInput>,
}

/// Restore an aligned distance which the planar sketch held by its
/// projection. A length in the 3D sketch may use the existing line
/// between the points or a construction line solely for the dimension.
fn restore_lengths(edit: &mut SpatialEdit<'_>, lengths: &[FileLength]) -> Result<(), String> {
    for FileLength { id, height, value } in lengths {
        let Some(index) = edit.def.dimensions.iter().position(|d| d.id == *id) else {
            continue;
        };
        let dimension = &edit.def.dimensions[index];
        let driven = dimension.is_driven();
        let SpatialDimensionKind::InPlane { dimension, .. } = &dimension.kind else {
            continue;
        };
        let (a, b, line) = match *dimension {
            DimensionKind::Length { line } => {
                let Some([a, b]) = edit.def.curve(line).and_then(|c| c.as_line()) else {
                    continue;
                };
                (a, b, Some(line))
            }
            DimensionKind::Distance {
                a: Ref::Point(a),
                b: Ref::Point(b),
            } => {
                let line = edit.def.curves.iter().find(|c| {
                    c.as_line()
                        .is_some_and(|ends| ends == [a, b] || ends == [b, a])
                });
                (a, b, line.map(|c| c.id))
            }
            _ => continue,
        };
        if ((edit.position(a)?[2] - edit.position(b)?[2]).abs() - height).abs() > OFF_PLANE {
            continue;
        }
        let line = match line {
            Some(line) => line,
            None => edit.add_line(
                SpatialPointInput::Existing(a),
                SpatialPointInput::Existing(b),
                true,
            )?,
        };
        edit.def.dimensions[index].kind = SpatialDimensionKind::Length { line };
        if !driven && let Some(value) = value {
            edit.set_dimension_value(*id, value)?;
        }
    }
    Ok(())
}

/// The in-plane relations of the converted sketch `def` that name a point
/// of `heights` (directly or as an end of a curve) and have a form in
/// space that the points at those heights keep: each with that form, to
/// take its place (see the module documentation).
pub(crate) fn spatial_relations(
    def: &SpatialSketchDef,
    heights: &BTreeMap<EntityUid, f64>,
) -> Vec<(ConstraintUid, SpatialConstraintKind)> {
    // Where each point is with its height.
    let at = |id: EntityUid| -> Option<[f64; 3]> {
        let mut p = def.position(id)?;
        if let Some(h) = heights.get(&id) {
            p[2] = *h;
        }
        Some(p)
    };
    let line = |id: EntityUid| def.curve(id).and_then(|c| c.as_line());
    let lifted_curve = |id: EntityUid| {
        def.curve(id)
            .is_some_and(|c| c.points().iter().any(|p| heights.contains_key(p)))
    };
    let names_lifted = |refs: &[Ref]| {
        refs.iter().any(|r| match r {
            Ref::Point(p) => heights.contains_key(p),
            Ref::Curve(c) | Ref::Mid(c) => lifted_curve(*c),
            Ref::Tip(h) => lifted_curve(h.curve),
        })
    };
    let mut out = Vec::new();
    for c in &def.constraints {
        let SpatialConstraintKind::InPlane { relation, .. } = &c.kind else {
            continue;
        };
        if !names_lifted(&relation.refs()) {
            continue;
        }
        let spatial = match relation {
            ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Curve(curve),
            } => line(*curve)
                .and_then(|[s, e]| Some((at(*point)?, at(s)?, at(e)?)))
                .filter(|(p, s, e)| on_line(*p, *s, *e))
                .map(|_| SpatialConstraintKind::PointOn {
                    point: *point,
                    curve: *curve,
                }),
            ConstraintKind::Midpoint { point, curve } => line(*curve)
                .and_then(|[s, e]| Some((at(*point)?, at(s)?, at(e)?)))
                .filter(|(p, s, e)| distance(*p, scale(add_scaled(*s, *e, 1.0), 0.5)) <= KEPT)
                .map(|_| SpatialConstraintKind::Midpoint {
                    point: *point,
                    curve: *curve,
                }),
            ConstraintKind::Equal { a, b } => line(*a)
                .zip(line(*b))
                .and_then(|([a0, a1], [b0, b1])| {
                    Some((distance(at(a0)?, at(a1)?), distance(at(b0)?, at(b1)?)))
                })
                .filter(|(la, lb)| (la - lb).abs() <= KEPT)
                .map(|_| SpatialConstraintKind::Equal { a: *a, b: *b }),
            _ => None,
        };
        if let Some(kind) = spatial {
            out.push((c.id, kind));
        }
    }
    out
}

/// Whether `p` lies on the line from `s` to `e` in space, within [`KEPT`].
fn on_line(p: [f64; 3], s: [f64; 3], e: [f64; 3]) -> bool {
    let d = sub(e, s);
    let length2 = dot(d, d);
    if length2 <= 0.0 {
        return false;
    }
    let t = dot(sub(p, s), d) / length2;
    distance(p, add_scaled(s, d, t)) <= KEPT
}

impl<K: ImportKernel> Importer<'_, K> {
    /// Turns the planar sketch `uid` just made of the file's sketch into a
    /// 3D sketch whose points off the plane are where the file has them
    /// (see the module documentation). `heights` from [`lifted_points`];
    /// `parts` holds the translated positions and dimensions. Ok when it became
    /// one; Err, the planar sketch as it was, with why not.
    pub(crate) fn lift_sketch(
        &mut self,
        uid: FeatureUid,
        heights: &BTreeMap<EntityUid, f64>,
        parts: &super::SketchParts,
    ) -> Result<(), String> {
        let depth = self.doc.undo_depth();
        let lifted = self.try_lift(uid, heights, parts);
        if lifted.is_err() {
            self.undo_to(depth);
        }
        lifted
    }

    fn try_lift(
        &mut self,
        uid: FeatureUid,
        heights: &BTreeMap<EntityUid, f64>,
        parts: &super::SketchParts,
    ) -> Result<(), String> {
        self.doc
            .convert_sketch_to_spatial(uid)
            .map_err(|e| e.to_string())?;
        let def = self
            .doc
            .spatial_sketch_def(uid)
            .ok_or("it did not become a 3D sketch")?;
        let mut remade: BTreeMap<_, _> = spatial_relations(def, heights).into_iter().collect();
        let points: Vec<EntityUid> = heights.keys().copied().collect();
        self.doc
            .edit_spatial_sketch(uid, "Lift Points", |e| {
                e.def.planar.project_reference_profiles = true;
                // (None of them kept on the plane is no error: an
                // attachment or a curve holds their elevation.)
                let _ = e.release_from_plane(&points);
                for (id, height) in heights {
                    let p = e.position(*id)?;
                    e.move_point(*id, [p[0], p[1], *height])?;
                }
                // Keep the relation's id and the inactive record that may
                // refer to it when changing from its planar form.
                for relation in &mut e.def.constraints {
                    if let Some(kind) = remade.remove(&relation.id) {
                        relation.kind = kind;
                    }
                }
                restore_lengths(e, &parts.spatial_lengths)
            })
            .map_err(|e| e.to_string())?;
        // Every point where the file has it.
        let output = self
            .doc
            .spatial_sketch(uid)
            .ok_or("the 3D sketch was not evaluated")?;
        if let Some(failure) = &output.failure {
            return Err(failure.message.clone());
        }
        let solved = output
            .solved
            .as_ref()
            .ok_or("the 3D sketch did not solve")?;
        let mut worst = 0.0_f64;
        for (n, [x, y]) in &parts.positions {
            let id = EntityUid(*n);
            let Some(p) = solved.points.get(&id) else {
                continue;
            };
            let z = heights.get(&id).copied().unwrap_or(0.0);
            worst = worst.max(distance(*p, [*x, *y, z]));
        }
        if worst > KEPT {
            return Err(format!(
                "its solve moved a point {worst:.1e} mm from the file's"
            ));
        }
        Ok(())
    }

    /// The profile of an extrusion whose decoded loops (`loops`, the
    /// `_f3d_profile_loops` of its detail) are curves of the 3D sketch of
    /// the item `sketch` that leave its sketch plane (mitcad#4223): their
    /// curves as a profile of curves (`profile_curves`, which lies in the
    /// loops' own plane). One alternative for each way the curves cut at
    /// their joins may close ([`loop_portions`]), each an entry list for
    /// `profile_curves`. None when the sketch is not a 3D sketch, a curve
    /// of the loops is not in it, or they lie in its sketch plane (its
    /// regions take them).
    pub(crate) fn off_plane_profiles(&self, loops: &Value, sketch: i64) -> Option<Vec<Vec<Value>>> {
        let info = self.sketches.get(&sketch)?;
        let def = self.doc.spatial_sketch_def(info.uid)?;
        let solved = self.doc.spatial_sketch(info.uid)?.solved.as_ref()?;
        let frame = self.doc.sketch_output(info.uid)?.frame;
        let mut curves: Vec<EntityUid> = Vec::new();
        for profile in loops.as_array()? {
            for l in profile["loops"].as_array()? {
                for c in l["curves"].as_array()? {
                    let name = info.ids.get(c["id"].as_str()?)?;
                    let uid = EntityUid(name.strip_prefix('c')?.parse().ok()?);
                    def.curve(uid)?;
                    if !curves.contains(&uid) {
                        curves.push(uid);
                    }
                }
            }
        }
        let at = |p: EntityUid| solved.points.get(&p).copied();
        let off = curves.iter().any(|c| {
            def.curve(*c).is_some_and(|curve| {
                curve
                    .points()
                    .iter()
                    .any(|p| at(*p).is_some_and(|q| q[2].abs() > OFF_PLANE))
            })
        });
        if curves.is_empty() || !off {
            return None;
        }
        // The lines' ends in local coordinates (the portions are found
        // where they meet; curves of other kinds keep no portion).
        let lines: Vec<(EntityUid, [f64; 3], [f64; 3])> = curves
            .iter()
            .filter_map(|c| {
                let [s, e] = def.curve(*c)?.as_line()?;
                Some((*c, at(s)?, at(e)?))
            })
            .collect();
        let normal = frame.normal();
        let in_component = |p: [f64; 3]| add_scaled(frame.point([p[0], p[1]]), normal, p[2]);
        let names: Vec<Value> = curves
            .iter()
            .map(|c| Value::String(format!("c{}", c.0)))
            .collect();
        let alternatives = loop_portions(&lines)
            .into_iter()
            .map(|portions| {
                let mut entry = serde_json::json!({"sketch": info.uid.to_string(), "curves": names});
                if !portions.is_empty() {
                    entry["portions"] = portions
                        .iter()
                        .map(|(c, p)| {
                            serde_json::json!({"curve": format!("c{}", c.0), "at": in_component(*p)})
                        })
                        .collect();
                }
                vec![entry]
            })
            .collect();
        Some(alternatives)
    }
}

/// The most ways of closing a profile of curves that are tried
/// ([`loop_portions`]).
const MOST_PORTIONS: usize = 16;

/// The portions the lines of a loop (each with its ends) may keep where
/// the ends of the others cut them (mitcad#4223: the lines up to an apex,
/// cut where the line between them ends, close with the base below the
/// cut or with each other above it): for each way, the middle of each cut
/// line's kept portion, in local coordinates. Every combination of the
/// portions, at most [`MOST_PORTIONS`]; one way with none when no line is
/// cut.
pub(crate) fn loop_portions(
    lines: &[(EntityUid, [f64; 3], [f64; 3])],
) -> Vec<Vec<(EntityUid, [f64; 3])>> {
    let mut ways: Vec<Vec<(EntityUid, [f64; 3])>> = vec![Vec::new()];
    for (i, (id, s, e)) in lines.iter().enumerate() {
        let d = sub(*e, *s);
        let length2 = dot(d, d);
        if length2 <= 0.0 {
            continue;
        }
        let mut cuts: Vec<f64> = vec![0.0, 1.0];
        for (j, (_, a, b)) in lines.iter().enumerate() {
            if i == j {
                continue;
            }
            for q in [a, b] {
                let t = dot(sub(*q, *s), d) / length2;
                if t > 1e-9 && t < 1.0 - 1e-9 && distance(*q, add_scaled(*s, d, t)) <= KEPT {
                    cuts.push(t);
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
        if cuts.len() <= 2 {
            continue;
        }
        let middles: Vec<[f64; 3]> = cuts
            .windows(2)
            .map(|w| add_scaled(*s, d, (w[0] + w[1]) / 2.0))
            .collect();
        let mut next = Vec::new();
        for way in &ways {
            for m in &middles {
                let mut way = way.clone();
                way.push((*id, *m));
                next.push(way);
            }
        }
        next.truncate(MOST_PORTIONS);
        ways = next;
    }
    ways
}

#[cfg(test)]
#[path = "lift_tests.rs"]
mod tests;
