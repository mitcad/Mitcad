// SPDX-License-Identifier: MIT
//! Meshing a study's body for the solver (mitcad#1335 section 7.1,
//! mitcad#2630): the boundary between the model and the analysis mesher
//! (`core/tetmesh`).
//!
//! In the job, with a kernel of its own (mitcad#6426), [`analysis_body`]
//! asks for the body's surface ([`mitcad_tetmesh::SurfaceMesh`]: its
//! triangulation at analysis tolerances from the study's sizes, each
//! triangle's face, the faces' exact surfaces, a finer triangulation for
//! the free-form faces and the body's volume) and the names of its faces
//! and edges. This is the one place that knows the kernel: the model's own
//! kernel (mitcad#1767) will make the same surface, and nothing after it
//! changes. On any thread, [`mesh_analysis_body`] meshes it (FieldCraft's
//! volume mesher, tet10 nodes on the true geometry) and names what the
//! mesh's tags stand for, as the study's supports and loads name them.

use std::collections::{BTreeMap, HashMap};

use mitcad_tetmesh::{
    FaceSurface, LocalRegion, LocalSize as TetLocalSize, MeshControl, MeshInfo, MeshSizes,
    SurfaceMesh, Triangulation,
};
use mitcad_vec3::{self as v3, Vec3};

use super::problem::BodyMesh;
use super::{LocalSize, MeshSettings};
use crate::datum::SurfaceGeometry;
use crate::exchange::MeshTolerance;
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName, VertexName};

/// A body ready to be meshed on any thread: its surface and the names of
/// its faces and edges.
#[derive(Clone, Debug, Default)]
pub struct AnalysisBody {
    pub surface: SurfaceMesh,
    /// The names of each face (by the surface's face index); empty for an
    /// unnamed face.
    pub faces: Vec<Vec<FaceName>>,
    /// The body's named edges with their middles.
    pub edges: Vec<(EdgeName, Option<Vec3>)>,
    /// The mesh sizes, local ones resolved on this body.
    pub sizes: MeshSizes,
}

/// The study's sizes as the mesher takes them, without local ones.
fn base_sizes(settings: &MeshSettings) -> MeshSizes {
    MeshSizes {
        max_size: settings.max_size,
        min_size: settings.min_size,
        curvature: settings.curvature,
        growth: settings.growth,
        local: settings
            .local
            .iter()
            .map(|l| TetLocalSize {
                region: LocalRegion::Points(Vec::new()),
                size: l.size,
            })
            .collect(),
        ..MeshSizes::default()
    }
}

fn face_surface(geometry: &SurfaceGeometry) -> FaceSurface {
    match *geometry {
        SurfaceGeometry::Plane { origin, normal } => FaceSurface::Plane {
            point: origin,
            normal,
        },
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } => FaceSurface::Cylinder {
            origin,
            axis,
            radius,
        },
        SurfaceGeometry::Cone {
            origin,
            axis,
            radius,
            half_angle,
        } => FaceSurface::Cone {
            origin,
            axis,
            radius,
            half_angle,
        },
        SurfaceGeometry::Sphere { center, radius } => FaceSurface::Sphere { center, radius },
        SurfaceGeometry::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
        } => FaceSurface::Torus {
            center,
            axis,
            major: major_radius,
            minor: minor_radius,
        },
        SurfaceGeometry::Other { .. } => FaceSurface::Other,
    }
}

pub(crate) fn triangulation<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    deviation: f64,
    angle: f64,
) -> Result<Triangulation, String> {
    let tolerance = MeshTolerance {
        deviation,
        angle,
        face_triangles: 0,
        max_edge: 0.0,
    };
    let faced = kernel
        .triangle_mesh_faces(shape, &tolerance)
        .map_err(|e| format!("its faces could not be triangulated: {e}"))?;
    Ok(Triangulation {
        points: faced.mesh.vertices,
        triangles: faced.mesh.triangles,
        faces: faced.faces,
    })
}

/// The segments of the triangulation between faces `a` and `b`.
fn segments_between(t: &Triangulation, a: u32, b: u32) -> Vec<[Vec3; 2]> {
    let mut sides: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (i, triangle) in t.triangles.iter().enumerate() {
        for k in 0..3 {
            let (p, q) = (triangle[k], triangle[(k + 1) % 3]);
            sides
                .entry((p.min(q), p.max(q)))
                .or_default()
                .push(t.faces[i]);
        }
    }
    let mut out: Vec<[Vec3; 2]> = sides
        .into_iter()
        .filter(|(_, faces)| {
            faces.len() == 2 && faces.contains(&a) && faces.contains(&b) && (a != b)
        })
        .map(|((p, q), _)| [t.points[p as usize], t.points[q as usize]])
        .collect();
    out.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The faces (by index) a face name finds.
pub(super) fn face_indices(faces: &[Vec<FaceName>], name: &FaceName) -> Vec<u32> {
    let text = name.to_string();
    (0..faces.len() as u32)
        .filter(|&i| faces[i as usize].iter().any(|f| f.to_string() == text))
        .collect()
}

/// A local size's region on this body.
fn local_regions<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    local: &LocalSize,
    faces: &[Vec<FaceName>],
    t: &Triangulation,
) -> Vec<TetLocalSize> {
    let mut out = Vec::new();
    let mut picked: Vec<u32> = local
        .at
        .faces
        .iter()
        .flat_map(|f| face_indices(faces, f))
        .collect();
    picked.sort_unstable();
    picked.dedup();
    if !picked.is_empty() {
        out.push(TetLocalSize {
            region: LocalRegion::Faces(picked),
            size: local.size,
        });
    }
    let mut segments = Vec::new();
    for edge in &local.at.edges {
        let [a, b] = edge.faces();
        for &i in &face_indices(faces, a) {
            for &j in &face_indices(faces, b) {
                segments.extend(segments_between(t, i, j));
            }
        }
    }
    if !segments.is_empty() {
        out.push(TetLocalSize {
            region: LocalRegion::Segments(segments),
            size: local.size,
        });
    }
    let points: Vec<Vec3> = local
        .at
        .vertices
        .iter()
        .filter_map(|v| kernel.vertex_point(shape, v).ok())
        .collect();
    if !points.is_empty() {
        out.push(TetLocalSize {
            region: LocalRegion::Points(points),
            size: local.size,
        });
    }
    out
}

/// A body's surface and names for meshing, from the kernel, with the
/// study's mesh settings; refused in words when the kernel cannot give it.
pub fn analysis_body<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    settings: &MeshSettings,
) -> Result<AnalysisBody, String> {
    let bounds = kernel
        .bounding_box(shape)
        .map_err(|e| format!("its size could not be measured: {e}"))?
        .ok_or_else(|| "it is empty".to_owned())?;
    let diagonal = v3::distance(bounds.min, bounds.max);
    if !(diagonal > 0.0 && diagonal.is_finite()) {
        return Err("it has no extent to mesh".to_owned());
    }
    let mut sizes = base_sizes(settings);
    let tolerance = sizes.surface_tolerance(diagonal);
    let faces: Vec<Vec<FaceName>> = kernel
        .faces(shape)
        .map_err(|e| format!("its faces could not be listed: {e}"))?
        .into_iter()
        .map(|f| f.names.iter().filter_map(|n| n.parse().ok()).collect())
        .collect();
    let t = triangulation(kernel, shape, tolerance.deviation, tolerance.angle)?;
    // The faces' exact surfaces, in the same order; a kernel that cannot
    // tell them leaves every face free-form.
    let surfaces: Vec<FaceSurface> = match kernel.face_geometries(shape) {
        Ok(list) if list.len() == faces.len() => {
            list.iter().map(|(_, g)| face_surface(g)).collect()
        }
        _ => vec![FaceSurface::Other; faces.len()],
    };
    let reference = if surfaces.iter().any(|s| !s.is_analytic()) {
        let fine = sizes.reference_tolerance(diagonal);
        Some(triangulation(kernel, shape, fine.deviation, fine.angle)?)
    } else {
        None
    };
    let volume = kernel.mass_properties(shape).ok().map(|m| m.volume.abs());
    let middles: HashMap<String, Vec3> = kernel
        .edge_middles(shape)
        .map(|list| list.into_iter().map(|m| (m.name, m.point)).collect())
        .unwrap_or_default();
    let edges: Vec<(EdgeName, Option<Vec3>)> = kernel
        .edges(shape)
        .map_err(|e| format!("its edges could not be listed: {e}"))?
        .into_iter()
        .filter_map(|e| e.name)
        .filter_map(|name| {
            let parsed: EdgeName = name.parse().ok()?;
            Some((parsed, middles.get(&name).copied()))
        })
        .collect();
    sizes.local = settings
        .local
        .iter()
        .flat_map(|l| local_regions(kernel, shape, l, &faces, &t))
        .collect();
    Ok(AnalysisBody {
        surface: SurfaceMesh {
            triangulation: t,
            surfaces,
            reference,
            volume,
        },
        faces,
        edges,
        sizes,
    })
}

/// The distance from `p` to the nearest node of the segments.
fn distance_to_chain(p: Vec3, segments: &[[usize; 3]], nodes: &[Vec3]) -> f64 {
    segments
        .iter()
        .flatten()
        .map(|&n| v3::distance(p, nodes[n]))
        .fold(f64::INFINITY, f64::min)
}

/// Meshes a body (any thread) and names its mesh's faces, edges and
/// vertices: a face by its names (an unnamed face's triangles are left
/// untagged), an edge chain by the body's edge between the same faces (of
/// several, the one whose middle is nearest), a corner by the faces that
/// meet there.
pub fn mesh_analysis_body(
    body: &AnalysisBody,
    control: &MeshControl,
) -> Result<(BodyMesh, MeshInfo), mitcad_tetmesh::MeshError> {
    let meshed = mitcad_tetmesh::mesh_body(&body.surface, &body.sizes, control)?;
    let mut mesh = meshed.mesh;
    // Faces: tag t for the t-th named face.
    let mut tags: Vec<Option<u32>> = Vec::with_capacity(body.faces.len());
    let mut faces = Vec::new();
    let mut face_aliases = Vec::new();
    for names in &body.faces {
        match names.split_first() {
            Some((first, rest)) => {
                let tag = faces.len() as u32;
                faces.push(first.clone());
                face_aliases.extend(rest.iter().map(|n| (tag, n.clone())));
                tags.push(Some(tag));
            }
            None => tags.push(None),
        }
    }
    mesh.faces = mesh
        .faces
        .iter()
        .filter_map(|f| {
            let tag = tags.get(f.face as usize).copied().flatten()?;
            Some(mitcad_fea::BoundaryFace { face: tag, ..*f })
        })
        .collect();
    // Edges: the body's edges by the texts of their faces.
    let index_of: HashMap<String, u32> = body
        .faces
        .iter()
        .enumerate()
        .flat_map(|(i, names)| names.iter().map(move |n| (n.to_string(), i as u32)))
        .collect();
    let mut by_pair: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (k, (edge, _)) in body.edges.iter().enumerate() {
        let [a, b] = edge.faces();
        if let (Some(&i), Some(&j)) = (index_of.get(&a.to_string()), index_of.get(&b.to_string()))
            && i != j
        {
            by_pair.entry((i.min(j), i.max(j))).or_default().push(k);
        }
    }
    let mut edges: Vec<EdgeName> = Vec::new();
    let mut edge_tag: HashMap<usize, u32> = HashMap::new();
    for chain in &meshed.chains {
        let Some(candidates) = by_pair.get(&(chain.faces[0], chain.faces[1])) else {
            continue;
        };
        let chosen = if candidates.len() == 1 {
            Some(candidates[0])
        } else {
            candidates
                .iter()
                .filter_map(|&k| {
                    let middle = body.edges[k].1?;
                    Some((distance_to_chain(middle, &chain.segments, &mesh.nodes), k))
                })
                .min_by(|x, y| x.0.total_cmp(&y.0))
                .map(|(_, k)| k)
        };
        let Some(k) = chosen else {
            continue;
        };
        let tag = *edge_tag.entry(k).or_insert_with(|| {
            edges.push(body.edges[k].0.clone());
            (edges.len() - 1) as u32
        });
        for segment in &chain.segments {
            mesh.edges.push(mitcad_fea::BoundaryEdge {
                nodes: *segment,
                edge: tag,
            });
        }
    }
    // Vertices: a corner named by its faces, when no other corner has the
    // same faces.
    let mut named: BTreeMap<String, (VertexName, Vec<usize>)> = BTreeMap::new();
    for corner in &meshed.corners {
        let names: Option<Vec<FaceName>> = corner
            .faces
            .iter()
            .map(|&f| body.faces.get(f as usize).and_then(|n| n.first()).cloned())
            .collect();
        if let Some(vertex) = names.and_then(VertexName::new) {
            named
                .entry(vertex.to_string())
                .or_insert_with(|| (vertex, Vec::new()))
                .1
                .push(corner.node);
        }
    }
    let mut vertices = Vec::new();
    for (vertex, nodes) in named.into_values() {
        if let [node] = nodes[..] {
            mesh.vertices.push(mitcad_fea::TaggedVertex {
                node,
                vertex: vertices.len() as u32,
            });
            vertices.push(vertex);
        }
    }
    Ok((
        BodyMesh {
            mesh,
            faces,
            face_aliases,
            edges,
            vertices,
        },
        meshed.info,
    ))
}

/// One body meshed on this thread for its checks alone (mitcad#3881: the
/// mesher compared with the stored reference meshes of mitcad#1335 section
/// 16): the checks as [`super::mesh_info_json`] gives a body's, with the
/// body's `faces` (how many), or why it could not be meshed, in words.
pub fn body_mesh_checks<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    name: &str,
    settings: &MeshSettings,
) -> Result<serde_json::Value, String> {
    body_mesh(kernel, shape, name, settings).map(|(checks, _)| checks)
}

/// [`body_mesh_checks`] with the mesh itself (mitcad#5180: the finite
/// element results on it held to the reference mesh's). The checks'
/// `seconds` are the body's surface from the kernel and its volume mesh
/// together, what the speed comparison with the reference mesher times
/// (criterion 3).
pub fn body_mesh<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    name: &str,
    settings: &MeshSettings,
) -> Result<(serde_json::Value, mitcad_fea::Mesh), String> {
    let started = std::time::Instant::now();
    let body = analysis_body(kernel, shape, settings)?;
    let faces = body.surface.surfaces.len();
    let (meshed, mut info) = mesh_analysis_body(&body, &mitcad_tetmesh::MeshControl::new())
        .map_err(|e| format!("it could not be meshed: {e}"))?;
    info.seconds = started.elapsed().as_secs_f64();
    // The mesher's notes (a stage that stopped early, the remeshed surface
    // left out), for the reference comparison's lines (mitcad#5951).
    let notes = info.notes.clone();
    // The worst elements and where they lie: which operation of the
    // mesher's improvement could still reach them (mitcad#5949).
    let weakest: Vec<serde_json::Value> = info
        .weakest
        .iter()
        .map(|w| {
            serde_json::json!({
                "radius_ratio": w.radius_ratio,
                "min_dihedral": w.min_dihedral,
                "max_dihedral": w.max_dihedral,
                "shortest_edge": w.shortest_edge,
                "longest_edge": w.longest_edge,
                "corners": w.corners,
                "at": w.at,
                "off": w.off,
                "edges_inside": w.edges_inside,
                "edges_on_face": w.edges_on_face,
                "edges_between_faces": w.edges_between_faces,
                "edges_kept_straight": w.edges_kept_straight,
            })
        })
        .collect();
    let poor: Vec<serde_json::Value> = info
        .poor
        .iter()
        .map(|p| {
            serde_json::json!({
                "corners": p.corners,
                "elements": p.elements,
                "needles": p.needles,
            })
        })
        .collect();
    let mut checks = super::mesh_info_json(&[(name.to_owned(), info)])["bodies"][0].take();
    checks["faces"] = serde_json::json!(faces);
    checks["notes"] = serde_json::json!(notes);
    checks["worst_elements"] = serde_json::json!(weakest);
    checks["poor_elements"] = serde_json::json!(poor);
    Ok((checks, meshed.mesh))
}

/// About how many elements one body's mesh will have, as a study's estimate
/// counts them without meshing (mitcad#7092), for the comparison with the
/// finished mesh; or why its sizes could not be read, in words.
pub fn body_expected_elements<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    settings: &MeshSettings,
) -> Result<f64, String> {
    let body = analysis_body(kernel, shape, settings)?;
    mitcad_tetmesh::diagnosis::size_report(&body.surface, &body.sizes)
        .map(|report| report.expected.elements)
        .map_err(|e| e.to_string())
}

/// One body's mesher diagnosis (mitcad#5585): what the size field asks of
/// it without meshing (`mitcad_tetmesh::diagnosis::size_report`) and, when
/// `seconds` is not zero, what a meshing run stopped after that long did,
/// stage by stage (`run_report`), as JSON for the reference tools
/// (`tools/mesher-reference/diagnose.py`). Faces are named by their index
/// in the surface and their first name. Refused in words only where the
/// body's surface cannot be had or read; a mesher's refusal is the run's
/// `outcome`.
pub fn body_mesh_diagnosis<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    name: &str,
    settings: &MeshSettings,
    seconds: Option<f64>,
    with_surface: bool,
) -> Result<serde_json::Value, String> {
    use mitcad_tetmesh::diagnosis::{self as d, Estimate};
    use serde_json::json;
    let started = std::time::Instant::now();
    let body = analysis_body(kernel, shape, settings)?;
    let surface_seconds = started.elapsed().as_secs_f64();
    let face_name = |face: u32| {
        body.faces
            .get(face as usize)
            .and_then(|names| names.first())
            .map(|n| n.to_string())
    };
    let estimate = |e: &Estimate| json!({"elements": e.elements.round(), "at_least": e.capped});
    let sizing = |s: &mitcad_tetmesh::surface_sizing::SurfaceSizing| {
        json!({
            "given_points": s.given_points,
            "given_triangles": s.given_triangles,
            "points": s.points,
            "triangles": s.triangles,
            "splits": s.splits,
            "flips": s.flips,
            "rounds": s.rounds,
            "passes": s.passes,
            "stopped": s.stopped,
            "given_needles": s.given_needles,
            "needles": s.needles,
            "collapses": s.collapses,
            "moves": s.moves,
            "unrelaxed": s.unrelaxed,
            "lifted": s.lifted,
            "snapped": s.snapped,
        })
    };
    let size = d::size_report(&body.surface, &body.sizes)
        .map_err(|e| format!("its size field could not be read: {e}"))?;
    let mut answer = json!({
        "body": name,
        "surface_seconds": surface_seconds,
        "size_field": {
            "largest": size.largest,
            "floor": size.floor,
            "grading": size.grading,
            "arc_degrees": size.arc.to_degrees(),
            "elements_across_walls": size.walls,
            "surface": {
                "points": size.points,
                "triangles": size.triangles,
                "faces": size.faces,
                "free_form_faces": size.free_form_faces,
                "sizing": sizing(&size.sizing),
            },
            "constrained": {
                "points": size.constrained_points,
                "tets": size.constrained_tets,
                "volume": size.volume,
                "refused": size.refused.as_ref().map(|r| json!({
                    "reason": r.reason,
                    "face": r.face,
                    "name": r.face.and_then(face_name),
                    "kind": r.kind,
                    "radius": r.radius,
                    "triangles": r.triangles,
                    "needles": r.needles,
                })),
            },
            "uniform": estimate(&size.uniform),
            "field": estimate(&size.field),
            "expected": estimate(&size.expected),
            "sources": size.sources.iter().map(|s| json!({
                "source": s.name,
                "samples": s.samples,
                "smallest": s.smallest,
                "estimate": estimate(&s.estimate),
            })).collect::<Vec<_>>(),
            "driving_faces": size.driving.iter().map(|f| json!({
                "face": f.face,
                "name": face_name(f.face),
                "kind": f.kind,
                "radius": f.radius,
                "area": f.area,
                "samples": f.samples,
                "smallest": f.smallest,
                "source": f.source,
                "adds": estimate(&f.adds),
            })).collect::<Vec<_>>(),
            "seconds": size.seconds,
        },
    });
    if with_surface {
        answer["surface"] = surface_json(&body);
    }
    if seconds.is_none_or(|s| s > 0.0) {
        let run = d::run_report(&body.surface, &body.sizes, seconds);
        let counts = run.counts.as_ref().map(|c| {
            json!({
                "collapsed": c.collapsed,
                "rounds": c.rounds.iter().map(|r| json!({
                    "interior": r.interior,
                    "boundary": r.boundary,
                    "skipped": r.skipped,
                    "stopped": r.stopped,
                })).collect::<Vec<_>>(),
                "odt_moves": c.odt_moves,
                "improvement_passes": c.improvement_passes,
                "improvement_inserted": c.improvement_inserted,
                "notes": c.notes,
                "elements": c.elements,
                "size_ratio_bins": d::RATIO_BINS,
                "size_ratios": c.ratios.all,
                "boundary_size_ratios": c.ratios.boundary,
                "fine_faces": c.fine_faces.iter().map(|f| json!({
                    "face": f.face,
                    "name": face_name(f.face),
                    "triangles": f.triangles,
                    "below_half": f.below_half,
                    "smallest": f.smallest,
                })).collect::<Vec<_>>(),
                "worst_elements": c.worst.iter().map(|w| json!({
                    "radius_ratio": w.radius_ratio,
                    "quality": w.quality,
                    "min_dihedral": w.min_dihedral,
                    "max_dihedral": w.max_dihedral,
                    "edge_ratio": w.edge_ratio,
                    "size_ratio": w.size_ratio,
                    "boundary_faces": w.boundary_faces,
                    "boundary_corners": w.boundary_corners,
                    "faces": w.faces.iter().map(|(f, kind)| json!({
                        "face": f,
                        "name": face_name(*f),
                        "kind": kind,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        });
        let steiner = run.steiner.as_ref().map(|s| {
            json!({
                "total": s.total,
                "inside": s.inside,
                "between": s.between,
                "faces": s.faces.iter().map(|f| json!({
                    "face": f.face,
                    "name": face_name(f.face),
                    "kind": f.kind,
                    "radius": f.radius,
                    "inside": f.inside,
                    "border": f.border,
                })).collect::<Vec<_>>(),
            })
        });
        let quality = run.quality.as_ref().map(|q| {
            json!({
                "constrained": q.constrained,
                "constrained_radius_ratio": q.constrained_radius_ratio,
                "improvement": q.improvement,
                "meshed": q.meshed,
                "meshed_radius_ratio": q.meshed_radius_ratio,
            })
        });
        answer["run"] = json!({
            "outcome": run.outcome,
            "refused": run.refused,
            "meshed": run.meshed,
            "seconds": run.seconds,
            "limit": seconds,
            "phases": run.phases.iter().map(|p| json!({"stage": p.stage, "seconds": p.seconds})).collect::<Vec<_>>(),
            "sizing": run.sizing.as_ref().map(sizing),
            "sizing_seconds": run.sizing_seconds.map(|s| json!({
                "field": s.field,
                "split": s.split,
                "relax": s.relax,
                "check": s.check,
            })),
            "constrained_points": run.constrained_points,
            "constrained_tets": run.constrained_tets,
            "mesh": counts,
            "steiner": steiner,
            "quality": quality,
        });
    }
    Ok(answer)
}

/// The body's surface and sizes as the volume mesher takes them
/// (mitcad#5558): the kernel's triangulation (`points`, `triangles`,
/// `faces`), each face's exact `surfaces`, the `reference` triangulation of
/// the free-form faces, the body's `volume` and the `sizes` without local
/// ones, so that the mesher can be run on it again without the kernel
/// (`core/tetmesh/examples/mesh_surface.rs`).
fn surface_json(body: &AnalysisBody) -> serde_json::Value {
    use serde_json::json;
    let triangulation = |t: &mitcad_tetmesh::Triangulation| json!({"points": t.points, "triangles": t.triangles, "faces": t.faces});
    let s = &body.surface;
    let surfaces: Vec<serde_json::Value> = s
        .surfaces
        .iter()
        .map(|f| match *f {
            FaceSurface::Plane { point, normal } => {
                json!({"plane": {"point": point, "normal": normal}})
            }
            FaceSurface::Cylinder {
                origin,
                axis,
                radius,
            } => {
                json!({"cylinder": {"origin": origin, "axis": axis, "radius": radius}})
            }
            FaceSurface::Cone {
                origin,
                axis,
                radius,
                half_angle,
            } => json!({"cone": {
                "origin": origin, "axis": axis, "radius": radius, "half_angle": half_angle}}),
            FaceSurface::Sphere { center, radius } => {
                json!({"sphere": {"center": center, "radius": radius}})
            }
            FaceSurface::Torus {
                center,
                axis,
                major,
                minor,
            } => json!({"torus": {
                "center": center, "axis": axis, "major": major, "minor": minor}}),
            FaceSurface::Other => json!("other"),
        })
        .collect();
    let sizes = &body.sizes;
    json!({
        "triangulation": triangulation(&s.triangulation),
        "surfaces": surfaces,
        "reference": s.reference.as_ref().map(triangulation),
        "volume": s.volume,
        "sizes": {
            "max_size": sizes.max_size,
            "min_size": sizes.min_size,
            "curvature": sizes.curvature,
            "growth": sizes.growth,
        },
    })
}
