// SPDX-License-Identifier: MIT
//! The `surrounding_bodies` query (mitcad#3114, GitHub mitcad/Mitcad#989;
//! reference/app-and-agents.md, "Surrounding bodies"): the bodies placed in the design
//! whose true shortest distance to one placed body (a body in the
//! occurrence that places it) is at most a distance, 1 mm by default,
//! touching and overlapping ones included. The 3D view's Show Surrounding
//! Bodies shows those of them that are hidden, for a while.
//!
//! Each pair is measured as Minimum Distance measures two picks
//! (`AnalysisOps::pick_separation`: the kernel's exact distance between
//! the shapes where their occurrences place them). The bodies' placed
//! boxes only leave out pairs that cannot be that near: boxes farther
//! apart than the distance hold no nearer points. A box never takes a body
//! in, so a long tilted part whose box reaches round the body is listed
//! only when the part itself comes that near.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::prelude::*;
use mitcad_model::features::OccurrencePath;
use mitcad_model::kernel::Kernel;
use mitcad_model::{BodyUid, Document, InstanceView, MeasurePick, ModelError};

/// How near, mm, a body is to surround another when the query gives no
/// distance (the maintainers, 3.12.2026).
pub(super) const SURROUNDING_DISTANCE: f64 = 1.0;

/// The `surrounding_bodies` query: the placed body (`body`, with the
/// `occurrence` that places it, a path from the root by ids; none or `""`
/// for a body of the root, or for a component placed once) and how near
/// the others are to be (`within`, mm).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SurroundingQuery {
    body: BodyUid,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    within: Option<f64>,
}

/// A box placed in the design: its lowest and highest corner.
type PlacedBox = ([f64; 3], [f64; 3]);

/// The answer to `surrounding_bodies`: `within`, the placed body
/// (`anchor`) and the bodies placed that near it (`bodies`, the nearest
/// first, then by body and occurrence), each with its `body`, `occurrence` (ids,
/// `""` in the root), `name`, `visible` (as the `instances` query says)
/// and `distance`; `measured` counts the pairs the kernel measured.
pub(super) fn surrounding_json<K: Kernel>(
    doc: &Document<K>,
    query: &SurroundingQuery,
) -> Result<Value, ApiError> {
    let within = query.within.unwrap_or(SURROUNDING_DISTANCE);
    if !within.is_finite() || within < 0.0 {
        return Err(ApiError(
            "the distance of surrounding bodies is 0 mm or more".to_owned(),
        ));
    }
    if doc.body_shape(query.body).is_none() {
        return Err(ApiError(format!(
            "body {} does not exist at the timeline marker",
            query.body
        )));
    }
    let instances = doc.instances();
    let anchor = anchor_of(&instances, query)?;
    let anchor_pick = pick_of(anchor);
    let anchor_box = placed_box(doc, anchor);
    let mut bodies = Vec::new();
    let mut measured = 0usize;
    for instance in &instances {
        if instance.body == anchor.body && instance.path == anchor.path {
            continue;
        }
        // Only boxes farther apart than the distance leave a pair out.
        if box_gap(anchor_box, placed_box(doc, instance)) > within {
            continue;
        }
        if doc.monitor().is_some_and(|m| m.is_cancelled()) {
            return Err(ModelError::Cancelled.into());
        }
        let separation = doc.pick_separation(&anchor_pick, &pick_of(instance))?;
        measured += 1;
        let distance = if separation.inside {
            0.0
        } else {
            separation.distance
        };
        if distance <= within {
            bodies.push((distance, instance));
        }
    }
    // The nearest first; at the same distance by body, then occurrence.
    bodies.sort_by(|(da, a), (db, b)| {
        da.total_cmp(db)
            .then_with(|| a.body.to_string().cmp(&b.body.to_string()))
            .then_with(|| path_text(&a.path).cmp(&path_text(&b.path)))
    });
    let bodies: Vec<Value> = bodies
        .into_iter()
        .map(|(distance, instance)| {
            json!({
                "body": instance.body,
                "occurrence": path_text(&instance.path),
                "name": instance.name,
                "visible": instance.visible,
                "distance": distance,
            })
        })
        .collect();
    Ok(json!({
        "within": within,
        "anchor": {
            "body": anchor.body,
            "occurrence": path_text(&anchor.path),
            "name": anchor.name,
        },
        "bodies": bodies,
        "measured": measured,
    }))
}

/// The placed body the query names: the body in its occurrence, or its
/// only placement when none is given.
fn anchor_of<'a>(
    instances: &'a [InstanceView],
    query: &SurroundingQuery,
) -> Result<&'a InstanceView, ApiError> {
    let placements: Vec<&InstanceView> =
        instances.iter().filter(|i| i.body == query.body).collect();
    match &query.occurrence {
        Some(path) => placements
            .into_iter()
            .find(|i| i.path == path.0)
            .ok_or_else(|| {
                ApiError(format!(
                    "occurrence {path} does not place body {}",
                    query.body
                ))
            }),
        None => match placements.as_slice() {
            [only] => Ok(only),
            [] => Err(ApiError(format!(
                "body {} is not placed in the design",
                query.body
            ))),
            _ => Err(ApiError(format!(
                "body {} is placed more than once: give its occurrence",
                query.body
            ))),
        },
    }
}

/// A placed body as Minimum Distance picks it.
fn pick_of(instance: &InstanceView) -> MeasurePick {
    MeasurePick {
        body: Some(instance.body),
        occurrence: (!instance.path.is_empty()).then(|| OccurrencePath(instance.path.clone())),
        ..MeasurePick::default()
    }
}

/// An occurrence path by ids, `O1/O4`; `""` in the root.
fn path_text(path: &[mitcad_model::ids::OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

/// The box of a body placed in the design, when the kernel gives one.
fn placed_box<K: Kernel>(doc: &Document<K>, instance: &InstanceView) -> Option<PlacedBox> {
    let local = doc.body_shape(instance.body)?;
    let found = doc.kernel().enclosing_box(local).ok()??;
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for corner in found.corners() {
        let p = instance.transform.apply_point(corner);
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    Some((low, high))
}

/// How far apart two boxes are (0 when they meet, or without a box): no
/// two points in them are nearer.
fn box_gap(a: Option<PlacedBox>, b: Option<PlacedBox>) -> f64 {
    let (Some((a_low, a_high)), Some((b_low, b_high))) = (a, b) else {
        return 0.0;
    };
    let gap: [f64; 3] =
        std::array::from_fn(|k| (b_low[k] - a_high[k]).max(a_low[k] - b_high[k]).max(0.0));
    mitcad_vec3::norm(gap)
}

#[cfg(test)]
mod tests {
    use super::{box_gap, path_text};

    #[test]
    fn boxes_apart_meeting_and_unknown() {
        let unit = Some(([0.0; 3], [1.0; 3]));
        let beside = Some(([2.5, 0.0, 0.0], [3.0, 1.0, 1.0]));
        assert!((box_gap(unit, beside) - 1.5).abs() < 1e-12);
        assert!((box_gap(beside, unit) - 1.5).abs() < 1e-12);
        let touching = Some(([1.0, 0.5, 0.5], [2.0, 2.0, 2.0]));
        assert_eq!(box_gap(unit, touching), 0.0);
        assert_eq!(box_gap(unit, None), 0.0);
    }

    #[test]
    fn paths_by_ids() {
        assert_eq!(path_text(&[]), "");
        let path = ["O1".parse().unwrap(), "O4".parse().unwrap()];
        assert_eq!(path_text(&path), "O1/O4");
    }
}
