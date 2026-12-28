// SPDX-License-Identifier: MIT
//! The `sheet_folding` query (mitcad#6759): a sheet part between its flat
//! pattern and its finished shape, for the Folding panel and for agents.
//! A stage is asked for by a percentage of the way or by a fold's number
//! and its angle; the answer has the folds with their numbers and angles,
//! the stage's volume and box, on request its triangles and the first
//! stage at which the sheet runs into itself. See
//! `reference/sheet-metal.md`, "Folding". The stages are worked out in
//! `mitcad_model::sheet::folding`; nothing in the design changes.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::ids::BodyUid;
use mitcad_model::internal::base64;
use mitcad_model::kernel::Kernel;
use mitcad_model::sheet::SheetDomainRef;
use mitcad_model::sheet::folding::{Collision, FoldingPlan, Progress};
use mitcad_model::{Document, ModelError};

/// How much of the stage's drawing the answer has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StageDrawing {
    #[default]
    None,
    /// Points, normals, triangles and lines as lists.
    Full,
    /// The same as base64 of little-endian 32-bit numbers.
    Packed,
    /// Only the points and normals so: the triangles are those of every
    /// stage.
    Moved,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FoldingQuery {
    body: BodyUid,
    /// 0 (the flat pattern) to 100 (the finished part, the default).
    #[serde(default)]
    percent: Option<f64>,
    /// A fold by its number in the Bend Order, turned by `degrees` (its
    /// whole angle when left out), the folds before it done.
    #[serde(default)]
    fold: Option<usize>,
    #[serde(default)]
    degrees: Option<f64>,
    /// Every fold at once instead of one after the other.
    #[serde(default)]
    together: bool,
    #[serde(default)]
    mesh: StageDrawing,
    /// Search the way from the flat pattern to the stage for the first
    /// place where the sheet runs into itself.
    #[serde(default)]
    collision: bool,
}

/// The document's method of the folding, as an extension trait
/// (mitcad#777).
pub(super) trait SheetFoldingOps<K: Kernel> {
    fn sheet_folding_json(&self, query: &FoldingQuery) -> Result<Value, ApiError>;
}

fn floats(points: &[[f64; 3]]) -> String {
    let bytes: Vec<u8> = points
        .iter()
        .flatten()
        .flat_map(|v| (*v as f32).to_le_bytes())
        .collect();
    base64::encode(&bytes)
}

fn numbers<'a>(values: impl Iterator<Item = &'a u32>) -> String {
    let bytes: Vec<u8> = values.flat_map(|v| v.to_le_bytes()).collect();
    base64::encode(&bytes)
}

/// Where the query asks the folding to be.
fn asked(plan: &FoldingPlan, query: &FoldingQuery) -> Result<Progress, String> {
    if let Some(number) = query.fold {
        if query.percent.is_some() || query.together {
            return Err(
                "give a percentage, or a fold with its angle: a fold's angle is asked for one \
                 fold after the other"
                    .into(),
            );
        }
        let last = plan
            .folds
            .iter()
            .filter_map(|f| f.number)
            .max()
            .unwrap_or(0);
        let (Some(step), Some(fold)) = (
            plan.step_of(number),
            plan.folds.iter().find(|f| f.number == Some(number)),
        ) else {
            return Err(format!(
                "there is no such fold to turn: the folds of this sheet are numbered 1 to {last}"
            ));
        };
        let whole = fold.angle.abs().to_degrees();
        let degrees = query.degrees.unwrap_or(whole);
        if !(degrees >= 0.0 && degrees <= whole + 1e-9) {
            return Err(format!(
                "this fold turns from 0 to {} degrees",
                short(whole)
            ));
        }
        let share = if whole > 0.0 { degrees / whole } else { 1.0 };
        return Ok(plan.progress_in(step, share.min(1.0)));
    }
    if query.degrees.is_some() {
        return Err("an angle needs the number of the fold it is of".into());
    }
    let percent = query.percent.unwrap_or(100.0);
    if !(0.0..=100.0).contains(&percent) {
        return Err(
            "the percentage is from 0 (the flat pattern) to 100 (the finished part)".into(),
        );
    }
    Ok(Progress {
        share: percent / 100.0,
        together: query.together,
    })
}

/// At most two decimals.
fn short(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The fold under way at a progress: its number and its angle now, with
/// the walls that turn.
fn under_way(plan: &FoldingPlan, at: Option<(usize, f64)>) -> Value {
    let Some((step, share)) = at else {
        return Value::Null;
    };
    let folds: Vec<_> = plan.steps[step]
        .folds
        .iter()
        .map(|f| &plan.folds[*f])
        .collect();
    let whole = folds.first().map_or(0.0, |f| f.angle.to_degrees());
    json!({
        "step": step + 1,
        "numbers": folds.iter().filter_map(|f| f.number).collect::<Vec<_>>(),
        // None for a rolled or formed face.
        "degrees": folds.first().and_then(|f| f.bend).map(|_| whole * share),
        "of": folds.first().and_then(|f| f.bend).map(|_| whole),
        "walls": plan.turning(step),
    })
}

impl<K: Kernel> SheetFoldingOps<K> for Document<K> {
    fn sheet_folding_json(&self, query: &FoldingQuery) -> Result<Value, ApiError> {
        let plan = self.folding(query.body)?;
        let progress = asked(&plan, query).map_err(ApiError)?;
        let stage = plan.stage(progress);
        let drawn = stage.drawn();
        let mesh = plan.mesh();
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in mesh.triangles.iter().flatten() {
            let p = drawn.points[*i as usize];
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let steps = plan.steps.len() as f64;
        let folds: Vec<Value> = plan
            .folds
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let step = plan.steps.iter().position(|s| s.folds.contains(&i));
                let share = |at: usize| 100.0 * at as f64 / steps;
                json!({
                    "number": f.number,
                    "bend": f.bend,
                    "degrees": f.angle.to_degrees(),
                    "turned": f.angle.to_degrees() * stage.shares[i],
                    "open": f.open,
                    "from": step.map(share),
                    "to": step.map(|s| share(s + 1)),
                })
            })
            .collect();
        let mut value = json!({
            "body": query.body,
            "percent": 100.0 * progress.share,
            "together": progress.together,
            "steps": plan.steps.len(),
            "folds": folds,
            "fold": under_way(&plan, plan.step_at(progress)),
            "volume": stage.volume(),
            "bounds": {"min": min, "max": max},
            "notes": plan.notes,
        });
        let wall = |domain: &SheetDomainRef| json!({"domain": domain, "name": self.sheet_wall_name(*domain)});
        let walls = || plan.walls().iter().map(wall).collect::<Vec<_>>();
        match query.mesh {
            StageDrawing::None => {}
            StageDrawing::Full => {
                value["mesh"] = json!({
                    "points": drawn.points,
                    "normals": drawn.normals,
                    "triangles": mesh.triangles,
                    "owners": mesh.owners,
                    "lines": mesh.lines,
                    "walls": walls(),
                });
            }
            StageDrawing::Packed => {
                value["mesh"] = json!({
                    "points": floats(&drawn.points),
                    "normals": floats(&drawn.normals),
                    "triangles": numbers(mesh.triangles.iter().flatten()),
                    "owners": numbers(mesh.owners.iter()),
                    "lines": numbers(mesh.lines.iter().flatten()),
                    "walls": walls(),
                });
            }
            StageDrawing::Moved => {
                value["mesh"] = json!({
                    "points": floats(&drawn.points),
                    "normals": floats(&drawn.normals),
                });
            }
        }
        if query.collision {
            let monitor = self.monitor().cloned();
            let cancelled = move || monitor.as_ref().is_some_and(|m| m.is_cancelled());
            let found = plan
                .first_collision(progress, &cancelled)
                .map_err(|_| ApiError::from(ModelError::Cancelled))?;
            value["collision"] = found.map_or(Value::Null, |c| {
                self::collision(&plan, &c, &|d| self.sheet_wall_name(d))
            });
            value["collision_notes"] = json!(plan.collision_notes());
        }
        Ok(value)
    }
}

fn collision(plan: &FoldingPlan, c: &Collision, name: &dyn Fn(SheetDomainRef) -> String) -> Value {
    json!({
        "percent": 100.0 * c.progress.share,
        "fold": under_way(plan, c.step),
        "at": c.at,
        "walls": c.places.map(|p| json!({
            "owner": p.owner,
            "domain": p.domain,
            "name": name(p.domain),
        })),
    })
}
