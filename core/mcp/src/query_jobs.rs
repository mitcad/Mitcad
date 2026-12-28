// SPDX-License-Identifier: MIT
//! The live queries that run as model jobs (mitcad#2540). A live
//! `model_query` reads the window's document on its UI thread; the
//! analysis queries that check exact geometry across many bodies or many
//! positions can run for minutes (whole-design interference, an assembly
//! path of a body flush against its neighbours). The application runs
//! these on the model's worker as a job instead, as its own analyses do:
//! the window stays responsive, shows the progress with its Cancel, the
//! client's `notifications/cancelled` ends them, and other model requests
//! to the design are answered busy meanwhile. Their result is the same as
//! read inline. Quick reads stay inline: a job stops the background
//! evaluation while it runs.

use serde_json::Value;

/// The queries (their `query`) that run as model jobs.
pub const JOB_QUERIES: &[&str] = &[
    // Every pair of bodies, by exact booleans.
    "interference",
    // Clearances and overlaps at each position of a path (mitcad#1737).
    "assembly_path",
    // The overlaps of the joints' contact pairs.
    "contact_check",
    // The print and shape analyses of whole meshes (mitcad#620,
    // mitcad#1519, mitcad#2166, mitcad#2240, mitcad#2518), which the
    // application's own panels already run as jobs.
    "print_overhangs",
    "print_thickness",
    "print_min_gap",
    "draft_analysis",
    "point_cloud_deviation",
    "min_radius_analysis",
    // Accessibility Analysis' rays and balls through the design (mitcad#2638).
    "accessibility_analysis",
    // Thickness Analysis: every wall's ray (mitcad#2639).
    "thickness_analysis",
    // Check Geometry: the checker and every pair of faces (mitcad#3113).
    "check_geometry",
    // Terrain Volume: every point of a survey scan read from disk
    // (mitcad#3363).
    "terrain_volume",
    // Symmetry Check: every face's mirror image against its body
    // (mitcad#3867).
    "symmetry_check",
    // Surface Type Analysis: every face's surface recognised and the
    // bodies meshed (mitcad#5960).
    "surface_type_analysis",
];

/// The query that runs as a model job only when it searches the folding for
/// a collision (mitcad#6759): a stage alone is a quick read.
const FOLDING: &str = "sheet_folding";

/// The query that is a model job but when it only lists the components
/// (`"check": false`, mitcad#7292).
const MANUFACTURING: &str = "manufacturing_check";

/// The name of a query that runs as a model job, None for one read inline
/// (and for a request that is not a query object).
pub fn job_query(request: &Value) -> Option<&str> {
    let name = request.get("query")?.as_str()?;
    let searches =
        name == FOLDING && request.get("collision").and_then(Value::as_bool) == Some(true);
    let checks =
        name == MANUFACTURING && request.get("check").and_then(Value::as_bool) != Some(false);
    (searches || checks || JOB_QUERIES.contains(&name)).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn long_analyses_run_as_jobs() {
        assert_eq!(
            job_query(&json!({"query": "interference", "min_volume": 1})),
            Some("interference")
        );
        assert_eq!(
            job_query(
                &json!({"query": "assembly_path", "body": "F2.b0", "against": ["F3.b0"],
                              "slide": {"direction": [0, 0, 1], "distance": 0.01}, "steps": 1})
            ),
            Some("assembly_path")
        );
        // A folding is searched as a job; a stage of it is read inline.
        assert_eq!(
            job_query(&json!({"query": "sheet_folding", "body": "F3.b0", "collision": true})),
            Some("sheet_folding")
        );
        assert_eq!(
            job_query(&json!({"query": "sheet_folding", "body": "F3.b0", "percent": 40})),
            None
        );
        assert_eq!(
            job_query(&json!({"query": "contact_check"})),
            Some("contact_check")
        );
        // A manufacturing check runs as a job; its list is read inline.
        assert_eq!(
            job_query(&json!({"query": "manufacturing_check", "bodies": ["F3.b0"]})),
            Some("manufacturing_check")
        );
        assert_eq!(
            job_query(&json!({"query": "manufacturing_check", "check": false})),
            None
        );
    }

    #[test]
    fn quick_reads_stay_inline() {
        for name in ["bodies", "timeline", "measure", "document", "properties"] {
            assert_eq!(job_query(&json!({"query": name})), None, "{name}");
        }
        assert_eq!(job_query(&json!({"query": 3})), None);
        assert_eq!(job_query(&json!(["interference"])), None);
        assert_eq!(job_query(&json!({})), None);
    }

    #[test]
    fn every_job_query_is_a_query_of_the_api() {
        for name in JOB_QUERIES {
            assert!(
                mitcad_model_api::classes::query_class(name).is_some(),
                "{name} is not a query"
            );
        }
    }
}
