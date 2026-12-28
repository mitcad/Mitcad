// SPDX-License-Identifier: MIT
//! The assembly's relations and exploded views (mitcad#7141).
//!
//! A relation ties only some directions or points of two parts, where a
//! joint ties their frames. SolidCraft keeps both as joints (`JointKind` in
//! its `crates/doc/src/joints.rs`); MitCad keeps a relation as a row of a
//! constraint set:
//!
//! | relation | row |
//! |---|---|
//! | parallel, perpendicular, angle | `angle` between the two normals or axes |
//! | point on plane | `align` of the point (side b) and the plane (side a), at the offset |
//! | line on plane | `align` of the axis (side b) and the plane (side a), at the offset |
//! | point on line | `align` of the point (side b) and the axis (side a) |
//!
//! Two sides that mate face each other, so their normals are half a turn
//! apart where the relation says parallel. The values of the directions a
//! relation leaves free are where the file places the parts. As for a joint,
//! the row must hold there; otherwise the relation is listed with the
//! reason.
//!
//! An exploded view is an explode view of the root, one step per moved
//! occurrence, along the world direction the file gives.

use std::f64::consts::{PI, TAU};

use mitcad_model::explode::{ExplodeAxis, ExplodeStep, ExplodeView};
use mitcad_model::{ComponentUid, Kernel};
use mitcad_solidcraft::inputs::Kind;
use serde_json::{Value, json};

use super::Importer;
use super::assembly::{moved, occurrence_path, origin, placements, side};
use super::origins::{Needs, vec3};
use super::params::Reads;
use super::report::{JointReport, Outcome};

/// Whether the file's joint kind is a relation.
pub(super) fn is_relation(kind: &str) -> bool {
    matches!(
        kind,
        "parallel"
            | "perpendicular"
            | "angle"
            | "point_on_plane"
            | "point_on_line"
            | "line_on_plane"
    )
}

/// Whether the two sides of a joint face each other: as the file's `flip`
/// says, except that two planes or axes of the assembly itself lie the same
/// way unless flipped (`flip_of`).
pub(super) fn facing(j: &Value) -> bool {
    let datum = |side: &Value| matches!(side["snap"]["type"].as_str(), Some("plane" | "axis"));
    (datum(&j["a"]) && datum(&j["b"])) == j["flip"].as_bool().unwrap_or(false)
}

/// Adds a relation as a constraint set of one row.
pub(super) fn relation<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    j: &Value,
    mut report: JointReport,
) -> JointReport {
    let name = report.name.clone();
    let row = match row(im, j, &report.kind, &mut report.notes) {
        Ok(row) => row,
        Err(why) => return left_out(im, report, &why),
    };
    let before = placements(im);
    let def = json!({"type": "constraint_set", "rows": [row]});
    match im.add(&def, Some(&name), ComponentUid::ROOT) {
        Ok(_) if moved(im, &before) => {
            im.doc.undo();
            left_out(
                im,
                report,
                "it does not hold where the file places the parts",
            )
        }
        Ok(uid) => {
            if j["suppressed"].as_bool().unwrap_or(false) {
                let _ = im.doc.set_suppressed(uid, true);
            }
            report.feature = Some(uid.to_string());
            report.outcome = if report.notes.is_empty() {
                Outcome::Parametric
            } else {
                Outcome::Partial
            };
            report
        }
        Err(why) => left_out(im, report, &why),
    }
}

fn left_out<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    mut report: JointReport,
    why: &str,
) -> JointReport {
    im.params.forget_pending();
    im.report.notes.push(format!(
        "joint {}: the relation is left out: {why}",
        report.name
    ));
    report.outcome = Outcome::Unmapped;
    report
        .notes
        .push(format!("the relation is left out: {why}"));
    report
}

/// The constraint row of a relation.
fn row<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    j: &Value,
    kind: &str,
    notes: &mut Vec<String>,
) -> Result<Value, String> {
    // (The turn of the frames about z does not matter to a relation.)
    let found = |im: &mut Importer<'_, '_, K>, o: &Value, needs: Needs| {
        let (_, component) = side(im, o)?;
        let at = origin(im, o, &mut Vec::new())?;
        im.relation_geometry(&at, needs, component)
    };
    let row = match kind {
        "parallel" | "perpendicular" | "angle" => {
            let (a, a_back) = found(im, &j["a"], Needs::Direction)?;
            let (b, b_back) = found(im, &j["b"], Needs::Direction)?;
            // Half a turn less the angle where the normals point at each
            // other.
            let opposite = facing(j) ^ a_back ^ b_back;
            let angle = match kind {
                "parallel" => (if opposite { "180 deg" } else { "0 deg" }).to_owned(),
                "perpendicular" => "90 deg".to_owned(),
                _ => {
                    let e = angle_between(im, j, notes)?;
                    if opposite {
                        format!("180 deg - ({e})")
                    } else {
                        e
                    }
                }
            };
            json!({"type": "angle", "a": a, "b": b, "angle": angle})
        }
        "point_on_plane" | "line_on_plane" => {
            let needs = if kind == "point_on_plane" {
                Needs::Point
            } else {
                Needs::Line
            };
            let (plane, back) = found(im, &j["a"], Needs::Plane)?;
            let (on, _) = found(im, &j["b"], needs)?;
            let mut row = json!({"type": "align", "a": on, "b": plane});
            let offset = match j["exprs"]["offset"].as_str() {
                Some(e) => {
                    let reads = Reads::Assembly(Kind::Length);
                    Some(im.params.expression(im.doc, e, &reads)?)
                }
                None => j["offset"]
                    .as_f64()
                    .filter(|v| *v != 0.0)
                    .map(|v| format!("{v} mm")),
            };
            if let Some(e) = offset {
                row["offset"] = json!(if back { format!("-({e})") } else { e });
            }
            row
        }
        "point_on_line" => {
            let (line, _) = found(im, &j["a"], Needs::Line)?;
            let (point, _) = found(im, &j["b"], Needs::Point)?;
            json!({"type": "align", "a": point, "b": line})
        }
        _ => return Err("MitCad has no such relation".to_owned()),
    };
    if j["limits"]
        .as_array()
        .is_some_and(|l| l.iter().any(|l| !l.is_null()))
    {
        notes.push("the limits of the directions a relation leaves free are left out".to_owned());
    }
    Ok(row)
}

/// An angle relation's angle, between 0 and 180°, following its expression.
fn angle_between<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    j: &Value,
    notes: &mut Vec<String>,
) -> Result<String, String> {
    let number = |v: f64| {
        let turn = v.rem_euclid(TAU);
        format!(
            "{} deg",
            (if turn > PI { TAU - turn } else { turn }).to_degrees()
        )
    };
    let Some(e) = j["exprs"]["angle"].as_str() else {
        return Ok(number(j["angle"].as_f64().unwrap_or(0.0)));
    };
    let v = im.eval(e, Kind::Angle)?;
    let e = im
        .params
        .expression(im.doc, e, &Reads::Assembly(Kind::Angle))?;
    Ok(if (0.0..=PI).contains(&v) {
        e
    } else if (-PI..0.0).contains(&v) {
        format!("-({e})")
    } else {
        notes.push("its angle is fixed (it is more than half a turn)".to_owned());
        number(v)
    })
}

/// The file's exploded views as explode views of the root.
pub(super) fn exploded_views<K: Kernel>(im: &mut Importer<'_, '_, K>) {
    let views: Vec<Value> = im.design.exploded_views().to_vec();
    for v in &views {
        let base = v["name"].as_str().unwrap_or("").trim().to_owned();
        let label = if base.is_empty() {
            "an exploded view".to_owned()
        } else {
            format!("exploded view {base}")
        };
        // A later move of an occurrence takes the place of an earlier one.
        let mut moves: Vec<(u64, [f64; 3])> = Vec::new();
        for m in v["moves"].as_array().into_iter().flatten() {
            let (Some(id), Some(by)) = (m[0].as_u64(), vec3(&m[1])) else {
                continue;
            };
            moves.retain(|(other, _)| *other != id);
            moves.push((id, by));
        }
        let mut steps = Vec::new();
        for (id, by) in moves {
            let far = by.iter().map(|c| c * c).sum::<f64>().sqrt();
            if !far.is_finite() || far < 1e-9 {
                continue;
            }
            let path = occurrence_path(im, id).and_then(|(path, _)| {
                serde_json::from_value(json!(path)).map_err(|e| e.to_string())
            });
            match path {
                Ok(path) => steps.push(ExplodeStep {
                    occurrences: vec![path],
                    distance: Some(format!("{far} mm")),
                    direction: Some(ExplodeAxis::along(by)),
                    ..ExplodeStep::empty()
                }),
                Err(why) => im
                    .report
                    .notes
                    .push(format!("{label}: a moved part is left out: {why}")),
            }
        }
        let mut unique = base.clone();
        let mut n = 2;
        while !unique.is_empty() && im.doc.explode_views().iter().any(|v| v.name == unique) {
            unique = format!("{base} ({n})");
            n += 1;
        }
        let mut view = ExplodeView::new(unique, ComponentUid::ROOT);
        view.steps = steps;
        if let Err(e) = im.doc.add_explode_view(view) {
            im.report
                .notes
                .push(format!("{label} did not come in: {e}"));
        }
    }
}
