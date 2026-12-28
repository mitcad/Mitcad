// SPDX-License-Identifier: MIT
//! The `check_geometry` query (mitcad#3113, see `reference/construction-measure.md`, "Check
//! geometry"): what is wrong with bodies' B-rep before Stitch, Shell or a
//! boolean meets them, for Inspect › Check Geometry. Each body is checked
//! on the exact geometry (`Kernel::check_geometry`): its openings (free
//! edges; expected of a surface body, invalid in a solid), gaps between
//! free edges, non-manifold edges and vertices, collapsed and small edges
//! and faces, self-intersecting and crossing faces, faces turned against
//! their neighbours, solids inside out and what else the kernel's checker
//! finds. Each finding names the faces, edges and vertices it is about and
//! where it is: its points and box in design coordinates (an occurrence's
//! body as that occurrence places it), its `places` as a notice's, which
//! the application paints and frames. With several bodies, the gaps
//! between free edges of different bodies too, each body where the design
//! places it (`Kernel::check_gaps_between`, mitcad#3307): the gaps a
//! Stitch of them meets. Nothing in the design changes. In a model job (a
//! monitor on the document) its Cancel stops the kernel's step that runs and
//! starts no other, and the query answers that it was cancelled, never with
//! the findings so far (mitcad#7139).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::analysis::{PlacedBody, SelectionArg};
use super::prelude::*;
use mitcad_model::exchange::BodyKind;
use mitcad_model::kernel::{
    BodyGap, BoundingBox, GapSide, GeometryCheckSpec, GeometryFinding, Kernel, KernelError,
    OpeningName,
};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};

/// The limits when the query gives none (mm): free edges this far apart
/// are a candidate gap; edges shorter and faces narrower are small.
pub(crate) const DEFAULT_GAP: f64 = 1.0;
pub(crate) const DEFAULT_SMALL: f64 = 0.01;
/// The severities, in the order they are counted.
const SEVERITIES: [&str; 3] = ["invalid", "opening", "warning"];
/// The kinds whose findings have a measure (`value`).
const MEASURED: [&str; 6] = [
    "opening",
    "gap",
    "collapsed_edge",
    "small_edge",
    "collapsed_face",
    "small_face",
];

/// The `check_geometry` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckGeometryQuery {
    /// The bodies to check: each a uid or name, or `{"body", "occurrence"}`
    /// for one placement of it.
    bodies: Vec<SelectionArg>,
    #[serde(default = "default_gap")]
    gap: f64,
    #[serde(default = "default_small")]
    small: f64,
    #[serde(default = "default_intersections")]
    intersections: bool,
}

fn default_gap() -> f64 {
    DEFAULT_GAP
}

fn default_small() -> f64 {
    DEFAULT_SMALL
}

fn default_intersections() -> bool {
    true
}

/// The query's limits as the kernel takes them, or why they cannot be
/// used.
pub(crate) fn spec_of(
    gap: f64,
    small: f64,
    intersections: bool,
) -> Result<GeometryCheckSpec, ApiError> {
    if !(gap.is_finite() && gap >= 0.0) {
        return Err(ApiError(format!("gap: 0 mm or more, got {gap}")));
    }
    if !(small.is_finite() && small >= 0.0) {
        return Err(ApiError(format!("small: 0 mm or more, got {small}")));
    }
    Ok(GeometryCheckSpec {
        gap,
        small,
        intersections,
    })
}

/// An opening as a definition names it (Patch's `opening`):
/// `{"faces": [...], "index": k}`, the index left out when it is 0.
fn opening_json(name: &OpeningName) -> Value {
    let mut opening = json!({"faces": name.faces});
    if name.index > 0 {
        opening["index"] = json!(name.index);
    }
    opening
}

/// A finding's places, as a notice's (body coordinates, as the body is
/// placed): its faces, edges and vertices by name; an opening's loop by
/// the opening (`{"faces", "index"}`) and other free edges each as the
/// view names a single free edge (`{"at", "opening"}`, its middle rounded
/// to 1e-6 mm), the edge names the application resolves to free edges
/// (app/framework/Selection.hpp, `freeEdgeItem`); a gap's line between its
/// closest points; a point where it is when something it is about has no
/// name.
fn places(
    finding: &GeometryFinding,
    openings: &[OpeningName],
    body: &str,
    occurrence: Option<&str>,
) -> Vec<Value> {
    let mut named: Vec<(&str, String)> = Vec::new();
    for (kind, names) in [
        ("face", &finding.faces),
        ("edge", &finding.edges),
        ("vertex", &finding.vertices),
    ] {
        named.extend(names.iter().map(|name| (kind, name.clone())));
    }
    if let Some(name) = finding.opening.and_then(|i| openings.get(i)) {
        named.push(("edge", opening_json(name).to_string()));
    }
    for free in &finding.free_edges {
        if let Some(name) = openings.get(free.opening) {
            let at = free.at.map(|v| (v * 1.0e6).round() / 1.0e6 + 0.0);
            named.push((
                "edge",
                json!({"at": at, "opening": opening_json(name)}).to_string(),
            ));
        }
    }
    let mut out = Vec::new();
    for (kind, name) in named {
        let mut place = json!({"kind": kind, "body": body, "name": name});
        if let Some(path) = occurrence {
            place["occurrence"] = json!(path);
        }
        out.push(place);
    }
    if finding.kind == "gap" {
        out.push(json!({"kind": "segment", "body": body, "from": finding.from, "to": finding.to}));
    } else if finding.unnamed > 0 {
        out.push(json!({"kind": "point", "body": body, "at": finding.at}));
    }
    out
}

/// Fails as cancelled once the model job the query runs in was cancelled.
fn check_cancelled<K: Kernel>(doc: &Document<K>) -> Result<(), ApiError> {
    if doc.monitor().is_some_and(|m| m.is_cancelled()) {
        return Err(ModelError::Cancelled.into());
    }
    Ok(())
}

/// One kernel step of the check (a body's, or the gaps between them). In a
/// model job the job's Cancel stops it inside (`Kernel::interruptible`,
/// mitcad#7139): cancelled before it, it is not started; cancelled while it
/// ran, what it returned is dropped, whether it failed or finished.
fn step<K: Kernel, T>(
    doc: &Document<K>,
    check: impl FnOnce() -> Result<T, KernelError>,
) -> Result<T, ApiError> {
    check_cancelled(doc)?;
    let found = match doc.monitor() {
        Some(monitor) => doc.kernel().interruptible(monitor, check),
        None => check(),
    };
    check_cancelled(doc)?;
    found.map_err(|e| ApiError(e.to_string()))
}

/// Answers the query.
pub(crate) fn query<K: Kernel>(
    doc: &Document<K>,
    query: &CheckGeometryQuery,
) -> Result<Value, ApiError> {
    let spec = spec_of(query.gap, query.small, query.intersections)?;
    if query.bodies.is_empty() {
        return Err(ApiError(
            "bodies names the bodies to check; it is empty".to_owned(),
        ));
    }
    let mut bodies = Vec::new();
    let mut findings = Vec::new();
    let mut severities: BTreeMap<String, usize> =
        SEVERITIES.iter().map(|s| ((*s).to_owned(), 0)).collect();
    let mut unlisted = 0;
    // The bodies placed, each placement once, for the gaps between them.
    let mut between: Vec<(PlacedBody<K::Shape>, Option<String>)> = Vec::new();
    for (index, arg) in query.bodies.iter().enumerate() {
        check_cancelled(doc)?;
        let what = format!("bodies[{index}]");
        let placed = doc.placed_body(arg, &what)?;
        if matches!(doc.kernel().body_kind(&placed.shape), Ok(BodyKind::Mesh)) {
            return Err(ApiError(format!(
                "bodies[{index}] is a mesh body: it has no exact faces to check"
            )));
        }
        let report = step(doc, || doc.kernel().check_geometry(&placed.shape, &spec))?;
        let uid = placed.uid.to_string();
        let occurrence = placed.occurrence.as_ref().map(ToString::to_string);
        let at = |p: [f64; 3]| placed.placed.apply_point(p);
        let mut counts = Map::new();
        for (kind, count) in &report.counts {
            counts.insert(kind.clone(), json!(count));
        }
        let total: usize = report.counts.iter().map(|(_, count)| count).sum();
        unlisted += total.saturating_sub(report.findings.len());
        let mut body = json!({
            "body": uid,
            "name": placed.name,
            "kind": if report.solid { "solid" } else { "surface" },
            "valid": report.valid,
            "faces": report.faces,
            "edges": report.edges,
            "vertices": report.vertices,
            "counts": counts,
            "listed": report.findings.len(),
        });
        if report.intersections_failed {
            body["intersections_failed"] = json!(true);
        }
        if let Some(path) = &occurrence {
            body["occurrence"] = json!(path);
        }
        bodies.push(body);
        for finding in &report.findings {
            *severities.entry(finding.severity.clone()).or_default() += 1;
            // The box where the design places it: around its corners placed.
            let bounds = BoundingBox {
                min: finding.min,
                max: finding.max,
            };
            let corners: Vec<[f64; 3]> = bounds.corners().map(at).collect();
            let min: [f64; 3] =
                std::array::from_fn(|k| corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min));
            let max: [f64; 3] = std::array::from_fn(|k| {
                corners
                    .iter()
                    .map(|c| c[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            });
            let mut value = json!({
                "body": uid,
                "name": placed.name,
                "kind": finding.kind,
                "severity": finding.severity,
                "faces": finding.faces,
                "edges": finding.edges,
                "vertices": finding.vertices,
                "at": at(finding.at),
                "min": min,
                "max": max,
                "places": places(finding, &report.openings, &uid, occurrence.as_deref()),
            });
            if let Some(name) = finding.opening.and_then(|i| report.openings.get(i)) {
                value["opening"] = opening_json(name);
            }
            if !finding.part.is_empty() {
                value["part"] = json!(finding.part);
            }
            if MEASURED.contains(&finding.kind.as_str()) {
                value["value"] = json!(finding.value);
            }
            if finding.kind == "gap" {
                value["largest"] = json!(finding.largest);
                value["from"] = json!(at(finding.from));
                value["to"] = json!(at(finding.to));
            }
            if finding.kind == "opening" {
                value["closed"] = json!(finding.closed);
            }
            if !finding.detail.is_empty() {
                value["detail"] = json!(finding.detail);
            }
            if finding.unnamed > 0 {
                value["unnamed"] = json!(finding.unnamed);
            }
            if let Some(path) = &occurrence {
                value["occurrence"] = json!(path);
            }
            findings.push(value);
        }
        let seen = between
            .iter()
            .any(|(other, path)| other.uid == placed.uid && *path == occurrence);
        if !seen {
            between.push((placed, occurrence));
        }
    }
    let mut gaps_between = 0;
    if between.len() > 1 {
        let placed: Vec<(&K::Shape, &Transform)> = between
            .iter()
            .map(|(body, _)| (&body.shape, &body.placed))
            .collect();
        let report = step(doc, || doc.kernel().check_gaps_between(&placed, &spec))?;
        gaps_between = report.found;
        unlisted += report.found.saturating_sub(report.gaps.len());
        for gap in &report.gaps {
            *severities.entry("warning".to_owned()).or_default() += 1;
            findings.push(gap_between_json(gap, &between, &report.openings));
        }
    }
    Ok(json!({
        "gap": spec.gap,
        "small": spec.small,
        "intersections": spec.intersections,
        "bodies": bodies,
        "findings": findings,
        "counts": severities,
        "unlisted": unlisted,
        "gaps_between": gaps_between,
    }))
}

/// A gap between two bodies' free edges (mitcad#3307) as a finding: of the
/// first body (`body`, `name`, `occurrence`), the other in `other` with
/// its edges; its points and box where the design places the bodies; its
/// places the line between its closest points (first, in the first body's
/// coordinates, so that the view places the line with that body) and each
/// body's edge by name or by its opening.
fn gap_between_json<S>(
    gap: &BodyGap,
    bodies: &[(PlacedBody<S>, Option<String>)],
    openings: &[Vec<OpeningName>],
) -> Value {
    let [first, second] = &gap.sides;
    let body_of = |side: &GapSide| &bodies[side.body];
    let (a, a_path) = body_of(first);
    let (b, b_path) = body_of(second);
    let a_uid = a.uid.to_string();
    let b_uid = b.uid.to_string();
    let mut out_places = vec![json!({
        "kind": "segment", "body": a_uid, "from": gap.from_in_first, "to": gap.to_in_first,
    })];
    for (side, uid, path) in [(first, &a_uid, a_path), (second, &b_uid, b_path)] {
        let named = GeometryFinding {
            kind: "edge".to_owned(),
            edges: side.edges.clone(),
            free_edges: side.free_edges.clone(),
            ..GeometryFinding::default()
        };
        let own = openings.get(side.body).map_or(&[][..], Vec::as_slice);
        out_places.extend(places(&named, own, uid, path.as_deref()));
    }
    let at: [f64; 3] = std::array::from_fn(|k| (gap.from[k] + gap.to[k]) / 2.0);
    let mut other = json!({"body": b_uid, "name": b.name, "edges": second.edges});
    if let Some(path) = b_path {
        other["occurrence"] = json!(path);
    }
    let mut value = json!({
        "body": a_uid,
        "name": a.name,
        "other": other,
        "kind": "gap",
        "severity": "warning",
        "faces": [],
        "edges": first.edges,
        "vertices": [],
        "at": at,
        "min": gap.min,
        "max": gap.max,
        "places": out_places,
        "value": gap.value,
        "largest": gap.largest,
        "from": gap.from,
        "to": gap.to,
    });
    let unnamed = first.unnamed + second.unnamed;
    if unnamed > 0 {
        value["unnamed"] = json!(unnamed);
    }
    if let Some(path) = a_path {
        value["occurrence"] = json!(path);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::kernel::FreeEdgeName;

    #[test]
    fn limits_are_checked() {
        let spec = spec_of(DEFAULT_GAP, DEFAULT_SMALL, true).unwrap();
        assert!((spec.gap - 1.0).abs() < 1e-12);
        assert!((spec.small - 0.01).abs() < 1e-12);
        assert!(spec.intersections);
        assert!(spec_of(0.0, 0.0, false).is_ok());
        assert!(spec_of(-0.1, 0.01, true).is_err());
        assert!(spec_of(f64::NAN, 0.01, true).is_err());
        assert!(spec_of(1.0, -1.0, true).is_err());
        assert!(spec_of(1.0, f64::INFINITY, true).is_err());
    }

    #[test]
    fn places_name_what_a_finding_is_about() {
        let gap = GeometryFinding {
            kind: "gap".to_owned(),
            severity: "warning".to_owned(),
            edges: vec!["E{a|b}".to_owned(), "E{c|d}".to_owned()],
            from: [10.0, 5.0, 0.0],
            to: [10.05, 5.0, 0.0],
            ..GeometryFinding::default()
        };
        let found = places(&gap, &[], "F2.b0", Some("O1"));
        assert_eq!(found.len(), 3);
        assert_eq!(
            found[0],
            json!({"kind": "edge", "body": "F2.b0", "name": "E{a|b}", "occurrence": "O1"})
        );
        assert_eq!(
            found[2],
            json!({"kind": "segment", "body": "F2.b0", "from": [10.0, 5.0, 0.0], "to": [10.05, 5.0, 0.0]})
        );
        let unnamed = GeometryFinding {
            kind: "non_manifold_vertex".to_owned(),
            unnamed: 1,
            at: [1.0, 2.0, 3.0],
            ..GeometryFinding::default()
        };
        assert_eq!(
            places(&unnamed, &[], "F2.b0", None),
            vec![json!({"kind": "point", "body": "F2.b0", "at": [1.0, 2.0, 3.0]})]
        );
    }

    #[test]
    fn free_edges_are_named_by_their_openings() {
        let openings = [
            OpeningName {
                faces: vec!["F1:side(a)".to_owned(), "F1:side(b)".to_owned()],
                index: 0,
            },
            OpeningName {
                faces: vec!["F1:side(a)".to_owned(), "F1:side(b)".to_owned()],
                index: 1,
            },
        ];
        let opening = GeometryFinding {
            kind: "opening".to_owned(),
            opening: Some(1),
            ..GeometryFinding::default()
        };
        let found = places(&opening, &openings, "F1.b0", None);
        assert_eq!(found.len(), 1);
        let name = found[0]["name"].as_str().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(name).unwrap(),
            json!({"faces": ["F1:side(a)", "F1:side(b)"], "index": 1})
        );
        assert_eq!(
            opening_json(&openings[0]),
            json!({"faces": ["F1:side(a)", "F1:side(b)"]})
        );
        let gap = GeometryFinding {
            kind: "gap".to_owned(),
            free_edges: vec![FreeEdgeName {
                opening: 0,
                at: [10.000_000_04, 0.0, -0.000_000_01],
            }],
            ..GeometryFinding::default()
        };
        let found = places(&gap, &openings, "F1.b0", None);
        assert_eq!(found.len(), 2);
        let name = found[0]["name"].as_str().unwrap();
        // As the view names a single free edge: its point first.
        assert!(name.starts_with("{\"at\":"), "{name}");
        assert_eq!(
            serde_json::from_str::<Value>(name).unwrap(),
            json!({"at": [10.0, 0.0, 0.0], "opening": {"faces": ["F1:side(a)", "F1:side(b)"]}})
        );
        assert_eq!(found[1]["kind"], "segment");
    }
}
