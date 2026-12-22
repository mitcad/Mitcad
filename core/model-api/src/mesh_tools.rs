// SPDX-License-Identifier: MIT
//! Mesh tools for reverse engineering (mitcad#1871, see `reference/import-export.md`,
//! "Mesh tools for reverse engineering"): the `mesh_section` command (a
//! mesh body's sections into sketches, one or a parallel series) and the
//! `mesh_stats` query (a mesh body's counts: triangles, open and
//! non-manifold edges, holes) and the `mesh_triangles` query (triangles by
//! their numbers or the one a click hit, mitcad#3366). The mesh edits
//! themselves are features
//! (`mesh_decimate`, `mesh_repair`, `mesh_remove`, `mesh_segment`,
//! `mesh_fit_surface`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::exchange::{BodyKind, MeshTolerance};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{MeshSectionRequest, SectionTarget};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum MeshCommand {
        "mesh_section" => MeshSection {
            body: BodyUid,
            /// Into this sketch; or `plane`, a new sketch on it.
            #[serde(default)]
            sketch: Option<FeatureUid>,
            #[serde(default)]
            plane: Option<SketchPlane>,
            /// mm, 0.05 when left out.
            #[serde(default)]
            tolerance: Option<f64>,
            /// Sections in all, 1 when left out.
            #[serde(default)]
            count: Option<usize>,
            /// mm between neighbouring sections along the sketch's normal.
            #[serde(default)]
            spacing: Option<f64>,
            /// `"mesh"`: Whole Mesh (mitcad#5968), `count` sections spread
            /// over the mesh's extent along the plane's normal; `"plane"` or
            /// left out: From Plane, the first section on the plane.
            #[serde(default)]
            extent: Option<SectionExtent>,
        },
    }
}

/// Where `mesh_section`'s sections go (mitcad#5968).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SectionExtent {
    /// From Plane: the first on the plane, the rest `spacing` apart.
    Plane,
    /// Whole Mesh: from the mesh's bottom to its top along the normal.
    Mesh,
}

/// The tolerance of a section's curves when the command gives none (mm).
pub(crate) const DEFAULT_SECTION_TOLERANCE: f64 = 0.05;

/// Whole Mesh's number of sections when the command gives none.
pub(crate) const DEFAULT_WHOLE_MESH_SECTIONS: usize = 10;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MeshStatsQuery {
    body: BodyUid,
}

/// A mesh body's triangles by their numbers after its corners are joined
/// (`mesh_remove`'s `triangles`), or the one nearest a point (mitcad#3366:
/// Remove Region's triangles clicked one by one).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MeshTrianglesQuery {
    body: BodyUid,
    /// In the body's component's coordinates (where a click hit the mesh).
    #[serde(default)]
    point: Option<[f64; 3]>,
    #[serde(default)]
    triangles: Option<Vec<u32>>,
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777).
pub(crate) trait MeshToolsOps<K: Kernel> {
    fn run_mesh_command(&mut self, command: MeshCommand) -> Result<Value, ApiError>;
    fn mesh_stats_json(&self, query: &MeshStatsQuery) -> Result<Value, ApiError>;
    fn mesh_triangles_json(&self, query: &MeshTrianglesQuery) -> Result<Value, ApiError>;
}

/// A mesh body's triangles with their shared corners joined, as the mesh
/// edits number them; refused with the query's own message for a body of
/// another kind.
fn joined_mesh<K: Kernel>(
    doc: &Document<K>,
    body: BodyUid,
    not_a_mesh: impl FnOnce() -> String,
) -> Result<mitcad_model::mesh_tools::TriangleMesh, ApiError> {
    let shape = doc.require_body(body)?;
    if !matches!(doc.kernel().body_kind(shape), Ok(BodyKind::Mesh)) {
        return Err(ApiError(not_a_mesh()));
    }
    let mesh = doc
        .kernel()
        .triangle_mesh(
            shape,
            &MeshTolerance {
                deviation: 0.01,
                angle: 0.1,
                face_triangles: 0,
                max_edge: 0.0,
            },
        )
        .map_err(|e| ApiError(format!("the mesh's triangles: {e}")))?;
    // Corners stored apart (an STL file's) joined first.
    Ok(mitcad_model::mesh_tools::joined(&mesh))
}

impl<K: Kernel> MeshToolsOps<K> for Document<K> {
    fn run_mesh_command(&mut self, command: MeshCommand) -> Result<Value, ApiError> {
        match command {
            MeshCommand::MeshSection {
                body,
                sketch,
                plane,
                tolerance,
                count,
                spacing,
                extent,
            } => {
                let whole_mesh = extent == Some(SectionExtent::Mesh);
                if whole_mesh {
                    if sketch.is_some() {
                        return Err(ApiError(
                            "mesh_section with \"extent\": \"mesh\" makes new sketches along a \
                             \"plane\"'s normal; it takes a plane, not a sketch"
                                .to_owned(),
                        ));
                    }
                    if spacing.is_some() {
                        return Err(ApiError(
                            "mesh_section with \"extent\": \"mesh\" spreads the sections over \
                             the mesh's height; leave \"spacing\" out and give \"count\""
                                .to_owned(),
                        ));
                    }
                }
                let target = match (sketch, plane) {
                    (None, Some(plane)) if whole_mesh => SectionTarget::WholeMesh(plane),
                    (Some(sketch), None) => SectionTarget::Sketch(sketch),
                    (None, Some(plane)) => SectionTarget::Plane(plane),
                    _ => {
                        return Err(ApiError(
                            "mesh_section takes a \"sketch\" to put the section into or a \
                             \"plane\" for a new sketch, not both"
                                .to_owned(),
                        ));
                    }
                };
                let default_count = if whole_mesh {
                    DEFAULT_WHOLE_MESH_SECTIONS
                } else {
                    1
                };
                let made = self.mesh_sections(&MeshSectionRequest {
                    target,
                    body,
                    tolerance: tolerance.unwrap_or(DEFAULT_SECTION_TOLERANCE),
                    count: count.unwrap_or(default_count),
                    spacing: spacing.unwrap_or(0.0),
                })?;
                let names: Vec<String> = made
                    .sketches
                    .iter()
                    .map(|uid| {
                        self.feature(*uid)
                            .map_or_else(|| uid.to_string(), |f| f.name.clone())
                    })
                    .collect();
                Ok(json!({
                    "sketches": made.sketches.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    "names": names,
                    "curves": made.lines + made.arcs + made.circles,
                    "lines": made.lines,
                    "arcs": made.arcs,
                    "circles": made.circles,
                    "missed": made.missed,
                }))
            }
        }
    }

    fn mesh_stats_json(&self, query: &MeshStatsQuery) -> Result<Value, ApiError> {
        let joined = joined_mesh(self, query.body, || {
            format!(
                "body {} is not a mesh body; mesh_stats counts a mesh body's triangles",
                query.body
            )
        })?;
        let stats = mitcad_model::mesh_tools::mesh_stats(&joined);
        let closed = stats.open_edges == 0 && stats.non_manifold_edges == 0;
        let mut result = json!({
            "body": query.body.to_string(),
            "vertices": stats.vertices,
            "triangles": stats.triangles,
            "open_edges": stats.open_edges,
            "non_manifold_edges": stats.non_manifold_edges,
            "holes": stats.holes,
            "area": stats.area,
            "closed": closed,
        });
        // The enclosed volume of a closed mesh (mitcad#2515).
        if closed {
            result["volume"] = json!(mitcad_model::mesh_tools::volume(&joined));
        }
        Ok(result)
    }

    fn mesh_triangles_json(&self, query: &MeshTrianglesQuery) -> Result<Value, ApiError> {
        let mesh = joined_mesh(self, query.body, || {
            format!(
                "body {} is not a mesh body; mesh_triangles gives a mesh body's triangles",
                query.body
            )
        })?;
        let corners = |t: u32| -> Value {
            let tri = mesh.triangles[t as usize];
            json!(tri.map(|v| mesh.vertices[v as usize]))
        };
        let triangles: Vec<Value> = match (query.point, &query.triangles) {
            (Some(point), None) => mitcad_model::mesh_tools::region::triangle_at(&mesh, point)
                .map(|(t, distance)| {
                    json!({"triangle": t, "corners": corners(t), "distance": distance})
                })
                .into_iter()
                .collect(),
            (None, Some(numbers)) => numbers
                .iter()
                .filter(|&&t| (t as usize) < mesh.triangles.len())
                .map(|&t| json!({"triangle": t, "corners": corners(t)}))
                .collect(),
            _ => {
                return Err(ApiError(
                    "mesh_triangles takes a \"point\" (the triangle nearest it) or \
                     \"triangles\" (their numbers), not both"
                        .to_owned(),
                ));
            }
        };
        Ok(json!({
            "body": query.body.to_string(),
            "count": mesh.triangles.len(),
            "triangles": triangles,
        }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::DocumentApi;
    use mitcad_model::Document;
    use mitcad_model::exchange::{BaseInput, ImportBody};
    use mitcad_model::testing::{MockKernel, MockShape};

    fn run(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
        doc.command(&command.to_string())
            .map(|text| serde_json::from_str(&text).unwrap())
            .map_err(|e| e.to_string())
    }

    /// A mesh body (F1.b0; the mock kernel's mesh of it is a 10 mm box).
    fn mesh_document() -> Document<MockKernel> {
        let mut doc = Document::new(MockKernel::default());
        doc.add_base_feature(BaseInput::new(vec![ImportBody {
            name: Some("Scan".to_owned()),
            color: None,
            shape: MockShape::imported("mesh", 1),
            face_colors: Vec::new(),
        }]))
        .unwrap();
        doc
    }

    #[test]
    fn mesh_stats_counts_the_mesh() {
        let doc = mesh_document();
        let text = doc
            .query(&json!({"query": "mesh_stats", "body": "F1.b0"}).to_string())
            .unwrap();
        let stats: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(stats["triangles"], 12);
        assert_eq!(stats["vertices"], 8);
        assert_eq!(stats["holes"], 0);
        assert_eq!(stats["closed"], true);
        // The mock kernel's 10 mm box (mitcad#2515).
        assert!((stats["volume"].as_f64().unwrap() - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn mesh_triangles_by_a_point_and_by_numbers() {
        // mitcad#3366. The mock kernel's 10 mm box: triangle 0 the bottom's
        // half where y > x, triangle 2 the top's half where x > y.
        let doc = mesh_document();
        let ask = |query: Value| -> Result<Value, String> {
            doc.query(&query.to_string())
                .map(|text| serde_json::from_str(&text).unwrap())
                .map_err(|e| e.to_string())
        };
        let hit = ask(json!({"query": "mesh_triangles", "body": "F1.b0",
                             "point": [8.0, 2.0, 10.0]}))
        .unwrap();
        assert_eq!(hit["count"], 12);
        assert_eq!(hit["triangles"].as_array().unwrap().len(), 1);
        assert_eq!(hit["triangles"][0]["triangle"], 2);
        assert!(hit["triangles"][0]["distance"].as_f64().unwrap() < 1e-9);
        assert_eq!(
            hit["triangles"][0]["corners"],
            json!([[0.0, 0.0, 10.0], [10.0, 0.0, 10.0], [10.0, 10.0, 10.0]])
        );
        // Off the mesh: the nearest, and how far.
        let near = ask(json!({"query": "mesh_triangles", "body": "F1.b0",
                              "point": [2.0, 8.0, -3.0]}))
        .unwrap();
        assert_eq!(near["triangles"][0]["triangle"], 0);
        assert!((near["triangles"][0]["distance"].as_f64().unwrap() - 3.0).abs() < 1e-9);
        // By numbers, a number past the mesh's left out.
        let listed = ask(json!({"query": "mesh_triangles", "body": "F1.b0",
                                "triangles": [2, 0, 40]}))
        .unwrap();
        let numbers: Vec<&Value> = listed["triangles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| &t["triangle"])
            .collect();
        assert_eq!(numbers, [&json!(2), &json!(0)]);
        assert!(listed["triangles"][0].get("distance").is_none());
        let error = ask(json!({"query": "mesh_triangles", "body": "F1.b0",
                               "point": [0, 0, 0], "triangles": [1]}))
        .unwrap_err();
        assert!(error.contains("not both"), "{error}");
        let error = ask(json!({"query": "mesh_triangles", "body": "F1.b0"})).unwrap_err();
        assert!(error.contains("\"point\""), "{error}");
    }

    #[test]
    fn mesh_section_on_a_plane_and_its_refusals() {
        let mut doc = mesh_document();
        run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": 5}}}),
        )
        .unwrap();
        let made = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "F2", "count": 2,
                   "spacing": 2}),
        )
        .unwrap();
        assert_eq!(made["sketches"], json!(["F3", "F4"]));
        assert_eq!(made["names"], json!(["Sketch1", "Sketch2"]));
        assert_eq!(made["lines"], 8);
        assert_eq!(made["curves"], 8);
        let error = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "F2", "sketch": "F3"}),
        )
        .unwrap_err();
        assert!(error.contains("not both"), "{error}");
        let error = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "sketch": "F3", "tolerance": 0}),
        )
        .unwrap_err();
        assert!(
            error.contains("the tolerance must be more than 0"),
            "{error}"
        );
    }

    /// `"extent": "mesh"` (mitcad#5968): a plane 5 below the mock kernel's
    /// box (z 0 to 10), which From Plane refuses, gives `count` sketches
    /// spread over the box, ten when `count` is left out; a sketch or a
    /// spacing with it is refused.
    #[test]
    fn mesh_section_over_the_whole_mesh() {
        let mut doc = mesh_document();
        run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": -5}}}),
        )
        .unwrap();
        let error = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "F2"}),
        )
        .unwrap_err();
        assert!(error.contains("does not cut the mesh"), "{error}");
        let error = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "F2", "extent": "plane"}),
        )
        .unwrap_err();
        assert!(error.contains("does not cut the mesh"), "{error}");
        let made = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "F2", "extent": "mesh",
                   "count": 5}),
        )
        .unwrap();
        assert_eq!(made["sketches"], json!(["F3", "F4", "F5", "F6", "F7"]));
        assert_eq!(made["lines"], 20);
        assert_eq!(made["missed"], 0);
        let first = run(&mut doc, json!({"cmd": "undo"}));
        assert!(first.is_ok(), "{first:?}");
        let made = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "xy", "extent": "mesh"}),
        )
        .unwrap();
        assert_eq!(made["sketches"].as_array().unwrap().len(), 10);
        assert_eq!(made["lines"], 40);
        let error = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "sketch": "F3", "extent": "mesh"}),
        )
        .unwrap_err();
        assert!(error.contains("takes a plane, not a sketch"), "{error}");
        let error = run(
            &mut doc,
            json!({"cmd": "mesh_section", "body": "F1.b0", "plane": "xy", "extent": "mesh",
                   "count": 3, "spacing": 2}),
        )
        .unwrap_err();
        assert!(error.contains("spreads the sections over"), "{error}");
    }
}
