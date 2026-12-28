// SPDX-License-Identifier: MIT
//! The feature kinds of the formats after 63 (mitcad#7141): those a MitCad
//! feature makes the same shape of from the same inputs, and for the others
//! why they are placeholders ([`REASONS`]). Sheet metal's are in
//! [`super::sheet`].
//!
//! - A dogbone is a Dogbone: the relief through the sharp corner on its
//!   bisector or along its longer wall. SolidCraft leaves corners more open
//!   than its largest angle; MitCad has no such limit, so the import looks
//!   at the corners and lists those that are relieved when some are not.
//! - A finger joint without clearance is a Finger Joint: `2 n + 1` equal
//!   parts between its end offsets.
//! - A transformed face is a Move Face: turned about its pivot, then moved.
//! - A vertex chamfer of one distance is a Chamfer's vertex form.
//! - A midsurface is a Midsurface of the same face pairs.
//! - Rebuilt faces are a Rebuild Surface of the same faces, degree, spans
//!   and tolerance.
//! - A wedge is a ruled Loft between its two rectangles.
//! - A Form is a Form of the same control cage: both are the cage's
//!   Catmull-Clark surface.
//! - A parting draft that shrinks the far ends is a two-sided Draft of the
//!   body's walls about the parting plane.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_import_base::geom::{add, distance, dot, scale, sub, unit};
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{BodyUid, ComponentUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::document::Mat;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds as k;
use serde::Deserialize;
use serde_json::{Value, json};

use super::later_formats as later;
use super::positions::Position;
use super::{Importer, MapResult, Mapped, NotMapped};

/// The kinds MitCad has no feature for, and why.
const REASONS: &[(&str, &str)] = &[
    (
        "tab_slot",
        "tabs of one plate through slots of another, spaced along the line they meet on, which MitCad has no feature for (its Finger Joint divides the whole edge)",
    ),
    (
        "living_hinge",
        "rows of thin slots that let a plate bend, which MitCad has no feature for (its Kerf Cuts do not go through)",
    ),
    (
        "shaft_spline",
        "a spline whose teeth are given by free sizes, where MitCad's Shaft Spline takes those of a standard",
    ),
    (
        "dome",
        "a dome raised on a face, which MitCad has no feature for",
    ),
    (
        "mesh_reduce",
        "a mesh reduced to fewer triangles: MitCad's Decimate keeps other triangles than SolidCraft, so it would be another mesh",
    ),
    (
        "solid_sweep",
        "the space a body passes through as it moves, which MitCad has no feature for",
    ),
    (
        "surface_fillet",
        "a round between two surface bodies, which MitCad has no feature for (its Fillet rounds edges, its Blend Surface bridges them)",
    ),
    (
        "surface_chamfer",
        "a bevel between two surface bodies, which MitCad has no feature for",
    ),
    (
        "surface_morph",
        "faces carried from one surface onto another, which MitCad has no feature for",
    ),
    (
        "surface_from_net",
        "a surface drawn by its own control points, which MitCad has no feature for",
    ),
    (
        "surface_inset",
        "a surface trimmed back from its outline by a distance along the face, which MitCad has no feature for",
    ),
    (
        "surface_tspline",
        "a freeform surface with its own control net, attached to other surfaces, which MitCad has no feature for",
    ),
    (
        "edit_face",
        "a face reshaped by pulling its control points, which MitCad has no feature for",
    ),
    (
        "cable_body",
        "a cable's body along a saved route, which MitCad has no feature for",
    ),
    (
        "frame_cope",
        "a member's end cut to the shape of the members it meets, which MitCad has no feature for",
    ),
    (
        "frame_end_plate",
        "a bolted plate on members' ends, which MitCad has no feature for",
    ),
    (
        "frame_gusset",
        "a gusset between frame members, which MitCad has no feature for",
    ),
    (
        "frame_joint_plate",
        "a plate that joins frame members with bolts, which MitCad has no feature for",
    ),
    (
        "frame_plate",
        "a plate with holes placed by a frame member, which MitCad has no feature for",
    ),
    (
        "frame_trim",
        "frame members trimmed by each other, which MitCad has no feature for",
    ),
    (
        "frame_member_turn",
        "a frame member turned about its own line, where the import builds its members in one step",
    ),
];

/// Why a kind of the formats after 63 has no MitCad feature.
pub(super) fn reason(kind: &str) -> Option<&'static str> {
    REASONS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, why)| *why)
}

/// A placeholder with this reason.
fn no(why: &str) -> NotMapped {
    NotMapped::Unmapped(why.to_owned())
}

/// A corner of a body: a straight edge between two flat faces.
struct Corner {
    edge: String,
    start: [f64; 3],
    end: [f64; 3],
    /// The opening between its walls, for an inside corner.
    inside: Option<f64>,
}

impl Corner {
    fn along(&self) -> [f64; 3] {
        unit(sub(self.end, self.start)).unwrap_or([0.0; 3])
    }
}

/// How far a corner's end may lie off a face and still be on it, mm.
const ON_FACE: f64 = 1e-4;

/// The straight edges between flat faces of `body`.
fn corners<K: Kernel>(im: &Importer<'_, '_, K>, body: BodyUid) -> Result<Vec<Corner>, String> {
    let kernel = im.doc.kernel();
    let shape = im.doc.body_shape(body).ok_or("the body is gone")?;
    let mut out = Vec::new();
    for info in kernel.edges(shape).map_err(|e| e.to_string())? {
        let Some(edge) = info.name else { continue };
        let Ok(name) = edge.parse::<EdgeName>() else {
            continue;
        };
        let Ok(CurveGeometry::Line { start, end }) = kernel.edge_geometry(shape, &name) else {
            continue;
        };
        let [a, b] = name.faces();
        let normal = |face: &FaceName| match kernel.face_geometry(shape, face) {
            Ok(SurfaceGeometry::Plane { normal, .. }) => unit(normal),
            _ => None,
        };
        let (Some(na), Some(nb)) = (normal(a), normal(b)) else {
            continue;
        };
        // An inside corner has material behind each wall beside the other.
        let middle = scale(add(start, end), 0.5);
        let beside = add(middle, scale(sub(nb, na), 1e-3));
        let inside = kernel
            .points_inside(shape, &[beside])
            .map_err(|e| e.to_string())?
            == [true];
        out.push(Corner {
            edge,
            start,
            end,
            inside: inside.then(|| PI - dot(na, nb).clamp(-1.0, 1.0).acos()),
        });
    }
    Ok(out)
}

#[derive(Deserialize)]
struct DogboneFile {
    #[serde(default)]
    edges: Vec<[f64; 3]>,
    #[serde(default)]
    faces: Vec<[f64; 3]>,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    side: Option<String>,
    #[serde(default)]
    along: Option<[f64; 3]>,
    #[serde(default)]
    body: Option<String>,
}

pub(super) fn dogbone<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let d: DogboneFile = f.typed()?;
    let kind = match (d.style.as_deref(), d.side.as_deref()) {
        (None | Some("normal"), _) => "diagonal",
        (Some("t_bone"), None | Some("longer")) => "along_side",
        (Some("t_bone"), _) => {
            return Err(no(
                "its reliefs bite the shorter wall of each corner, where MitCad's Dogbone bites the longer one",
            ));
        }
        _ => {
            return Err(no(
                "its reliefs stop short of the sharp corner, where MitCad's Dogbone reaches it",
            ));
        }
    };
    let mut body: Option<BodyUid> = None;
    let mut on_one = |found: BodyUid| -> Result<(), NotMapped> {
        if body.is_some_and(|b| b != found) {
            return Err("its corners are on more than one body".into());
        }
        body = Some(found);
        Ok(())
    };
    let mut picked = Vec::new();
    for (i, p) in d.edges.iter().enumerate() {
        let name = f.edge_names.get(i).map(String::as_str);
        let (b, edge) = im.edge_named(component, d.body.as_deref(), *p, name)?;
        on_one(b)?;
        picked.push(edge);
    }
    let mut faces = Vec::new();
    for (i, p) in d.faces.iter().enumerate() {
        let name = f.face_names.get(i).map(String::as_str);
        let (b, face) = im.face_named(component, d.body.as_deref(), *p, name)?;
        on_one(b)?;
        faces.push(face);
    }
    let body = body.ok_or("it picks no corners")?;
    let largest = match f.def.get("max_angle") {
        Some(v) if !v.is_null() => im.value_at(f, "/max_angle", Kind::Angle)?,
        _ => FRAC_PI_2,
    };
    let mut notes = Vec::new();
    let all = corners(im, body)?;
    // The corners at a picked face: its inside corners square to it.
    let kernel = im.doc.kernel();
    let shape = im.doc.body_shape(body).ok_or("the body is gone")?;
    let mut axes = Vec::new();
    let mut at_faces: Vec<&Corner> = Vec::new();
    for face in &faces {
        let name: FaceName = face
            .parse()
            .map_err(|_| "a face it picks has no name".to_owned())?;
        let Ok(SurfaceGeometry::Plane { normal, .. }) = kernel.face_geometry(shape, &name) else {
            return Err("a face it picks is not flat".into());
        };
        let normal = unit(normal).ok_or("a face it picks has no direction")?;
        let on = |p: [f64; 3]| {
            kernel
                .face_point_normal(shape, &name, p)
                .is_ok_and(|near| distance(near.point, p) <= ON_FACE)
        };
        axes.push(normal);
        at_faces.extend(all.iter().filter(|c| {
            c.inside.is_some()
                && dot(c.along(), normal).abs() > 1.0 - 1e-9
                && (on(c.start) || on(c.end))
        }));
    }
    let along = d.along.and_then(unit);
    let relieved = |c: &Corner| {
        c.inside.is_some_and(|angle| angle <= largest + 1e-7)
            && along.is_none_or(|a| dot(c.along(), a).abs() > 1.0 - 1e-9)
    };
    let one_way = axes.windows(2).all(|w| dot(w[0], w[1]).abs() > 1.0 - 1e-9);
    let mut def = json!({"type": "dogbone", "body": body.to_string(), "dogbone_type": kind});
    if picked.is_empty() && one_way && at_faces.iter().all(|c| relieved(c)) {
        def["faces"] = json!(faces);
        def["axis"] = json!(axes.first());
    } else {
        let mut edges: Vec<String> = Vec::new();
        let named = |edge: &String| all.iter().find(|c| c.edge == *edge);
        for c in picked
            .iter()
            .filter_map(named)
            .chain(at_faces.iter().copied())
        {
            if relieved(c) && !edges.contains(&c.edge) {
                edges.push(c.edge.clone());
            }
        }
        if picked.iter().any(|e| !edges.contains(e)) {
            notes.push("some of the edges it picks are not corners it relieves".to_owned());
        }
        if edges.is_empty() {
            return Err("none of its corners is an inside corner it relieves".into());
        }
        if !faces.is_empty() {
            notes.push("the corners its faces have now are relieved".to_owned());
        }
        def["edges"] = json!(edges);
    }
    def["diameter"] = json!(im.slot(f, "/diameter")?);
    def["extra"] = json!(im.params.unnamed(im.doc, "0 mm"));
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

#[derive(Deserialize)]
struct FingerJointFile {
    bodies: Vec<String>,
    count: u32,
    #[serde(default)]
    inverted: bool,
    #[serde(default)]
    edge_offset: Option<k::Expr>,
}

pub(super) fn finger_joint<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let j: FingerJointFile = f.typed()?;
    if im.value_at(f, "/clearance", Kind::Length)? != 0.0 {
        return Err(no(
            "its cuts are widened by half its clearance on every side, where MitCad's Finger Joint widens the second plate's slots along the joint",
        ));
    }
    let bodies = im.body_ids(&j.bodies)?;
    let boxes = bodies
        .iter()
        .map(|id| {
            let uid: BodyUid = id.parse().map_err(|_| "a plate has no name".to_owned())?;
            let shape = im.doc.body_shape(uid).ok_or("a plate is gone")?;
            im.doc
                .kernel()
                .bounding_box(shape)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "a plate has no size".to_owned())
        })
        .collect::<Result<Vec<_>, String>>()?;
    // The first plate with each of the others that crosses it.
    let Some(first) = boxes.first() else {
        return Err("it names no plates".into());
    };
    let crossing: Vec<usize> = (1..boxes.len())
        .filter(|&i| {
            (0..3).all(|a| {
                first.min[a].max(boxes[i].min[a]) < first.max[a].min(boxes[i].max[a]) - 1e-6
            })
        })
        .collect();
    if crossing.is_empty() {
        return Err("its plates do not cross".into());
    }
    let several = crossing.len() > 1;
    for (n, i) in crossing.into_iter().enumerate() {
        let mut def = json!({"type": "finger_joint", "bodies": [bodies[0], bodies[i]],
            "count": im.params.unnamed(im.doc, &(2 * j.count + 1).to_string()),
            "clearance": im.slot(f, "/clearance")?, "flip": j.inverted});
        if j.edge_offset.is_some() {
            def["end_margin"] = json!(im.slot(f, "/edge_offset")?);
        }
        let name = if several {
            format!("{} ({})", f.name, n + 1)
        } else {
            f.name.clone()
        };
        im.add(&def, Some(&name), component)?;
    }
    Ok(Mapped::parametric())
}

#[derive(Deserialize)]
struct TransformFaceFile {
    face: [f64; 3],
    body: String,
    rotate_axis: [f64; 3],
    #[serde(default)]
    origin: Option<[k::Expr; 3]>,
    #[serde(default)]
    angle: Option<k::Expr>,
}

pub(super) fn transform_face<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let t: TransformFaceFile = f.typed()?;
    let (body, face) = im.face_named(
        component,
        Some(&t.body),
        t.face,
        f.face_names.first().map(String::as_str),
    )?;
    let moved = |transform: Value| {
        json!({"type": "move_face", "body": body.to_string(), "faces": [face],
            "transform": transform})
    };
    let mut still = true;
    for i in 0..3 {
        let pointer = format!("/translate/{i}");
        still &=
            !im.follows_a_parameter(f, &pointer) && im.value_at(f, &pointer, Kind::Length)? == 0.0;
    }
    let mut notes = Vec::new();
    // Turned about its pivot first, the picked point without one.
    if t.angle.is_some() {
        let pivot = match &t.origin {
            Some(at) => im.position(at)?,
            None => {
                notes.push("it turns about the point its face was picked at".to_owned());
                Position::fixed(t.face)
            }
        };
        let axis = im.axis_reference(&pivot, t.rotate_axis, component)?;
        let def = moved(json!({"type": "rotate", "axis": axis, "angle": im.slot(f, "/angle")?}));
        let name = if still {
            f.name.clone()
        } else {
            format!("{} (turn)", f.name)
        };
        im.add(&def, Some(&name), component)?;
    }
    if !still || t.angle.is_none() {
        let def = moved(
            json!({"type": "translate_xyz", "x": im.slot(f, "/translate/0")?,
            "y": im.slot(f, "/translate/1")?, "z": im.slot(f, "/translate/2")?}),
        );
        im.add(&def, Some(&f.name), component)?;
    }
    Ok(Mapped::partial(notes))
}

pub(super) fn vertex_chamfer<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    if later::has(f, "/distance2") || later::has(f, "/distance3") {
        return Err(no(
            "its three distances go to the corner's edges by their directions at each recompute, where MitCad's Chamfer names the edge of each",
        ));
    }
    let named = match later::text(f, "/body") {
        Some(name) => Some(im.body(name)?),
        None => None,
    };
    let mut body = named;
    let mut names = Vec::new();
    for p in later::points(f, "/vertices") {
        let (on, vertex) = match named {
            Some(uid) => (
                uid,
                im.vertex_of(uid, p)
                    .ok_or("a corner it cuts off is not on its body")?,
            ),
            None => im.vertex_at(component, p)?,
        };
        if body.is_some_and(|b| b != on) {
            return Err("its corners are on more than one body".into());
        }
        body = Some(on);
        names.push(vertex);
    }
    let body = body
        .filter(|_| !names.is_empty())
        .ok_or("it picks no corners")?;
    // Each corner has a value of its own, all of the file's one.
    let distance = im.term(f, "/distance")?;
    let vertices: Vec<Value> = names
        .iter()
        .map(|v| json!({"vertex": v, "distance": im.params.unnamed(im.doc, &distance)}))
        .collect();
    let def = json!({"type": "chamfer", "body": body.to_string(), "vertices": vertices});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

/// A number each way over a face.
#[derive(Deserialize)]
struct BothWays {
    u: u32,
    v: u32,
}

#[derive(Deserialize)]
struct RebuildFile {
    body: String,
    #[serde(default)]
    faces: Vec<[f64; 3]>,
    degree: BothWays,
    spans: BothWays,
}

/// Faces fitted again with a degree and a number of spans within a
/// tolerance: a Rebuild Surface. The file keeps the continuity each edge
/// had, up to its curvature, unless only the edges' place is kept.
pub(super) fn rebuild_surface<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let r: RebuildFile = f.typed()?;
    if r.degree.u != r.degree.v {
        return Err(no(
            "its faces have one degree along and another across, where MitCad's Rebuild Surface has one for both",
        ));
    }
    let body = im.body(&r.body)?;
    let mut faces = Vec::new();
    for (i, p) in r.faces.iter().enumerate() {
        let name = f.face_names.get(i).map(String::as_str);
        let (on, face) = im.face_named(component, Some(&r.body), *p, name)?;
        if on != body {
            return Err("its faces are on more than one body".into());
        }
        if !faces.contains(&face) {
            faces.push(face);
        }
    }
    let continuity = match later::text(f, "/continuity") {
        Some("g0") => "g0",
        _ => "g2",
    };
    let mut def = json!({"type": "rebuild_surface", "body": body.to_string(),
        "tolerance": im.slot(f, "/tolerance")?, "degree": r.degree.u,
        "spans_u": r.spans.u, "spans_v": r.spans.v, "continuity": continuity});
    if !faces.is_empty() {
        def["faces"] = json!(faces);
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(vec![
        "its faces are MitCad's own fit within the same tolerance".to_owned(),
    ]))
}

#[derive(Deserialize)]
struct MidsurfaceFile {
    #[serde(default)]
    body: Option<String>,
    faces: Vec<[f64; 3]>,
    #[serde(default = "yes")]
    carry_holes: bool,
    #[serde(default = "yes")]
    stitch: bool,
    #[serde(default)]
    remove_original: bool,
}

fn yes() -> bool {
    true
}

pub(super) fn midsurface<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let m: MidsurfaceFile = f.typed()?;
    if !m.carry_holes || later::has(f, "/suppress_holes_below") {
        return Err(no(
            "it fills holes of the walls, where MitCad's Midsurface keeps them all",
        ));
    }
    if !m.stitch {
        return Err(no(
            "it makes a body of each wall, where MitCad's Midsurface joins them into one",
        ));
    }
    if m.faces.is_empty() || !m.faces.len().is_multiple_of(2) {
        return Err("its faces are not pairs".into());
    }
    let mut body = None;
    let mut names = Vec::new();
    for (i, p) in m.faces.iter().enumerate() {
        let name = f.face_names.get(i).map(String::as_str);
        let (on, face) = im.face_named(component, m.body.as_deref(), *p, name)?;
        if body.is_some_and(|b| b != on) {
            return Err("its faces are on more than one body".into());
        }
        body = Some(on);
        names.push(face);
    }
    let body = body.ok_or("it names no faces")?;
    let pairs: Vec<Value> = names
        .chunks(2)
        .map(|p| json!({"face": p[0], "opposite": p[1]}))
        .collect();
    let def = json!({"type": "midsurface", "body": body.to_string(), "pairs": pairs});
    im.add(&def, Some(&f.name), component)?;
    if m.remove_original {
        let def = json!({"type": "remove_body", "bodies": [body.to_string()]});
        im.add(
            &def,
            Some(&format!("{} (solid removed)", f.name)),
            component,
        )?;
    }
    Ok(Mapped::partial(vec![
        "its walls' sheets run on to each other wherever the walls meet; SolidCraft leaves some of them apart"
            .to_owned(),
    ]))
}

#[derive(Deserialize)]
struct WedgeFile {
    corner: [k::Expr; 3],
    #[serde(default)]
    operation: k::Operation,
    #[serde(default)]
    turn: Option<Mat>,
}

/// The names of the four lines and their corners of a wedge's rectangle (a
/// sketch numbers its points and curves together; `p1` is its origin).
const RECTANGLE: [(&str, &str, &str); 4] = [
    ("c6", "p2", "p3"),
    ("c7", "p3", "p4"),
    ("c8", "p4", "p5"),
    ("c9", "p5", "p2"),
];

/// A side of a wedge's rectangle from its corner: the value as a formula
/// and as it is now.
type Side = (String, f64);

/// A wedge: the box from its corner whose face at the far side of its width
/// has a size and a place of its own: a ruled Loft of the two rectangles.
pub(super) fn wedge<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let w: WedgeFile = f.typed()?;
    let column = |i: usize, plain: [f64; 3]| match &w.turn {
        Some(m) => unit([m[i][0], m[i][1], m[i][2]]).ok_or("its turn is no rotation"),
        None => Ok(plain),
    };
    let x = column(0, [1.0, 0.0, 0.0])?;
    let z = column(2, [0.0, 0.0, 1.0])?;
    let zero: Side = ("0 mm".to_owned(), 0.0);
    let mut side = |pointer: &str| -> Result<Side, String> {
        Ok((im.term(f, pointer)?, im.value_at(f, pointer, Kind::Length)?))
    };
    let base = [zero.clone(), side("/length")?, zero, side("/height")?];
    let top = [
        side("/top_x_min")?,
        side("/top_x_max")?,
        side("/top_z_min")?,
        side("/top_z_max")?,
    ];
    if top[1].1 - top[0].1 < 1e-6 || top[3].1 - top[2].1 < 1e-6 {
        return Err(no(
            "its far face is an edge or a point, where MitCad's Loft runs between two faces",
        ));
    }
    let corner = im.position(&w.corner)?;
    // In the plane of its near face: x, and up as y.
    let near = im.plane_at(&corner, x, z, component)?;
    let near = im.add_helper(
        &json!({"type": "construction_plane", "definition": near}),
        component,
    )?;
    // Its width runs along y, against that plane's normal (x by z).
    let width = im.term(f, "/width")?;
    let distance = im.params.unnamed(im.doc, &format!("-{width}"));
    let far = im.add_helper(
        &json!({"type": "construction_plane", "definition":
            {"type": "offset", "plane": near.to_string(), "distance": distance}}),
        component,
    )?;
    let mut sections = Vec::new();
    let mut sketches = Vec::new();
    for (plane, sides) in [(near, &base), (far, &top)] {
        let outline = rectangle(im, &plane.to_string(), sides);
        let uid = im.add_helper(&outline, component)?;
        let output = im
            .doc
            .sketch_output(uid)
            .ok_or("one of its faces does not evaluate")?;
        let [region] = output.region_info.as_slice() else {
            return Err("one of its faces has no outline".into());
        };
        sections.push(json!({"type": "profile", "sketch": uid.to_string(),
            "region": region.profile.key.to_string()}));
        sketches.push(uid.to_string());
    }
    let matching: Vec<Value> = RECTANGLE
        .iter()
        .map(|(_, corner, _)| {
            json!({"points": [{"sketch": sketches[0], "point": corner},
                {"sketch": sketches[1], "point": corner}]})
        })
        .collect();
    let participants: &[String] = if w.operation == k::Operation::NewBody {
        &[]
    } else {
        &f.participants
    };
    let (operation, participants) = im.operation(w.operation, participants, component)?;
    let def = json!({"type": "loft", "sections": sections, "ruled": true, "matching": matching,
        "operation": operation, "participants": participants});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::parametric())
}

/// The sketch of a rectangle on `plane`: x from `sides[0]` to `sides[1]`,
/// y from `sides[2]` to `sides[3]`, from the plane's origin.
fn rectangle<K: Kernel>(im: &mut Importer<'_, '_, K>, plane: &str, sides: &[Side; 4]) -> Value {
    let [x0, x1, y0, y1] = sides;
    let mut entities = vec![json!({"id": "p1", "type": "point", "at": [0.0, 0.0], "fixed": true})];
    let mut dimensions = Vec::new();
    for (n, (x, y)) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .into_iter()
        .enumerate()
    {
        let id = format!("p{}", n + 2);
        entities.push(json!({"id": id, "type": "point", "at": [x.1, y.1]}));
        for (kind, side) in [("horizontal_distance", x), ("vertical_distance", y)] {
            let value = im.params.unnamed(im.doc, &side.0);
            dimensions.push(
                json!({"id": format!("k{}", dimensions.len() + 1), "type": kind,
                "a": "p1", "b": id, "signed": true, "value": value}),
            );
        }
    }
    for (id, a, b) in RECTANGLE {
        entities.push(json!({"id": id, "type": "line", "start": a, "end": b}));
    }
    json!({"type": "sketch", "plane": plane, "entities": entities, "constraints": [],
        "dimensions": dimensions})
}

#[derive(Deserialize)]
struct EdgeCrease {
    edge: [usize; 2],
    sharpness: f64,
}

#[derive(Deserialize)]
struct VertexCrease {
    vertex: usize,
    sharpness: f64,
}

#[derive(Deserialize)]
struct CageFile {
    points: Vec<[f64; 3]>,
    faces: Vec<Vec<usize>>,
    #[serde(default)]
    edge_creases: Vec<EdgeCrease>,
    #[serde(default)]
    vertex_creases: Vec<VertexCrease>,
}

#[derive(Deserialize)]
struct PlacementFile {
    origin: [f64; 3],
    axes: [[f64; 3]; 3],
}

/// The sharpness from which SolidCraft keeps a crease sharp for good.
const SHARP: f64 = 10.0;

/// MitCad's control cage of a Form's in the file, or why there is none.
fn control_cage(definition: &Value) -> Result<Value, NotMapped> {
    let given = |key: &str| definition.get(key).is_some_and(|v| !v.is_null());
    for (key, why) in [
        (
            "hierarchy",
            "a freeform body refined in places only, where MitCad's Form has one control cage",
        ),
        (
            "profile",
            "a freeform surface filled inside an outline, which MitCad's Form does not follow",
        ),
        (
            "pipe",
            "a freeform pipe that follows its path, which MitCad's Form does not",
        ),
        (
            "matching",
            "a freeform body matched to the edges of others, which MitCad's Form does not follow",
        ),
    ] {
        if given(key) {
            return Err(no(why));
        }
    }
    let cage: CageFile = serde_json::from_value(definition["cage"].clone())
        .map_err(|e| format!("its control cage does not read: {e}"))?;
    let place: Option<PlacementFile> = definition
        .get("placement")
        .filter(|v| !v.is_null())
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|e| format!("its place does not read: {e}"))?;
    let at = |p: [f64; 3]| match &place {
        Some(m) => (0..3).fold(m.origin, |at, i| add(at, scale(m.axes[i], p[i]))),
        None => p,
    };
    let count = cage.points.len();
    if cage.faces.iter().flatten().any(|v| *v >= count) {
        return Err("a face of its control cage names no point".into());
    }
    let mut uses = vec![0usize; count];
    let mut edges = std::collections::BTreeMap::<(usize, usize), usize>::new();
    for face in &cage.faces {
        for (i, &a) in face.iter().enumerate() {
            uses[a] += 1;
            let b = face[(i + 1) % face.len()];
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let closed = edges.values().all(|n| *n == 2);
    if closed && definition.get("result").and_then(Value::as_str) == Some("surface") {
        return Err(no(
            "a closed freeform body kept as a surface, which MitCad's Form makes a solid",
        ));
    }
    if cage
        .vertex_creases
        .iter()
        .any(|c| c.sharpness > 0.0 && c.sharpness < SHARP)
    {
        return Err(no(
            "a freeform body with partly sharp corners, where MitCad's Form has sharp or smooth ones",
        ));
    }
    let corners: Vec<usize> = cage
        .vertex_creases
        .iter()
        .filter(|c| c.sharpness >= SHARP)
        .map(|c| c.vertex + 1)
        .collect();
    // On an open cage MitCad keeps the corners of the border where they
    // are; SolidCraft rounds the border there.
    if uses
        .iter()
        .enumerate()
        .any(|(v, n)| *n == 1 && !corners.contains(&(v + 1)))
    {
        return Err(no(
            "an open freeform surface whose border is rounded at its corners, where MitCad's Form keeps them",
        ));
    }
    let vertices: Vec<Value> = cage
        .points
        .iter()
        .enumerate()
        .filter(|(i, _)| uses[*i] > 0)
        .map(|(i, p)| json!({"id": i + 1, "at": at(*p)}))
        .collect();
    let faces: Vec<Value> = cage
        .faces
        .iter()
        .enumerate()
        .map(|(i, face)| {
            let ids: Vec<usize> = face.iter().map(|v| v + 1).collect();
            json!({"id": i + 1, "vertices": ids})
        })
        .collect();
    let creases: Vec<Value> = cage
        .edge_creases
        .iter()
        .filter(|c| c.sharpness > 0.0)
        .map(|c| {
            let edge = c.edge.map(|v| v + 1);
            if c.sharpness >= SHARP {
                json!({"edge": edge})
            } else {
                json!({"edge": edge, "sharpness": c.sharpness})
            }
        })
        .collect();
    let mut out = json!({"vertices": vertices, "faces": faces});
    if !creases.is_empty() {
        out["creases"] = json!(creases);
    }
    if !corners.is_empty() {
        out["corners"] = json!(corners);
    }
    Ok(out)
}

pub(super) fn form<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let cage = control_cage(&f.def["definition"])?;
    let operation: k::Operation = match f.def.get("operation") {
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| format!("its operation does not read: {e}"))?,
        None => k::Operation::default(),
    };
    let targets: Vec<String> = f
        .def
        .get("targets")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let (operation, participants) = im.operation(operation, &targets, component)?;
    let mut def = json!({"type": "form", "cage": cage, "operation": operation});
    if participants.as_array().is_some_and(|p| !p.is_empty()) {
        def["participants"] = participants;
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(vec![
        "the same control cage: SolidCraft fits its faces to the cage's smooth surface within a tolerance, MitCad with its own patches"
            .to_owned(),
    ]))
}

#[derive(Deserialize)]
struct PartingDraftFile {
    plane: k::PlaneRef,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    split: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    exclude: Vec<[f64; 3]>,
}

pub(super) fn parting_draft<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let d: PartingDraftFile = f.typed()?;
    if d.method.as_deref().is_none_or(|m| m != "shrink") {
        return Err(no(
            "it widens both halves to one outline at the parting plane, the taller one's, which MitCad's Draft does not",
        ));
    }
    if d.split {
        return Err(no(
            "it leaves the two halves as bodies of their own, where MitCad's Draft keeps one body",
        ));
    }
    let body = match &d.body {
        Some(name) => im.body(name)?,
        None => match im.component_bodies(component).as_slice() {
            [one] => *one,
            _ => return Err("it does not say which body it drafts".into()),
        },
    };
    let mut notes = Vec::new();
    let plane = im.feature_plane(f, &d.plane, "/plane", component, &mut notes)?;
    let frame = im.mitcad_frame(&plane)?;
    let pull = frame.normal();
    let mut kept = Vec::new();
    for (i, p) in d.exclude.iter().enumerate() {
        let name = f.face_names.get(i).map(String::as_str);
        kept.push(im.face_named(component, d.body.as_deref(), *p, name)?.1);
    }
    let shape = im.doc.body_shape(body).ok_or("the body is gone")?;
    let kernel = im.doc.kernel();
    let bounds = kernel
        .bounding_box(shape)
        .map_err(|e| e.to_string())?
        .ok_or("the body has no size")?;
    // How far the body's box reaches to each side of the plane.
    let mut reach = [0.0_f64; 2];
    for i in 0..8 {
        let p: [f64; 3] = std::array::from_fn(|a| {
            if (i >> a) & 1 == 0 {
                bounds.min[a]
            } else {
                bounds.max[a]
            }
        });
        let height = dot(sub(p, frame.o), pull);
        reach = [reach[0].min(height), reach[1].max(height)];
    }
    // Its walls: planes along the pull and cylinders round it.
    let mut walls = Vec::new();
    for info in kernel.faces(shape).map_err(|e| e.to_string())? {
        let Some(name) = info.names.first() else {
            continue;
        };
        if info.names.iter().any(|n| kept.contains(n)) {
            continue;
        }
        let parsed: FaceName = name
            .parse()
            .map_err(|_| "a face of the body has no name".to_owned())?;
        match kernel
            .face_geometry(shape, &parsed)
            .map_err(|e| e.to_string())?
        {
            SurfaceGeometry::Plane { normal, .. } => {
                let up = unit(normal).map_or(0.0, |n| dot(n, pull).abs());
                if up < 1e-9 {
                    walls.push(name.clone());
                } else if up < 1.0 - 1e-9 {
                    return Err(no(LEANING));
                }
            }
            SurfaceGeometry::Cylinder { axis, .. } => {
                if unit(axis).is_none_or(|a| dot(a, pull).abs() < 1.0 - 1e-9) {
                    return Err(no(LEANING));
                }
                walls.push(name.clone());
            }
            _ => return Err(no(LEANING)),
        }
    }
    if walls.is_empty() {
        return Err("the body has no walls along the pull".into());
    }
    let mut def = json!({"type": "draft", "body": body.to_string(), "faces": walls,
        "plane": plane.clone(), "angle": im.slot(f, "/angle")?});
    match reach {
        [below, above] if below < -1e-6 && above > 1e-6 => def["symmetric"] = json!(true),
        [_, above] => {
            // The plane on the body's end: one side only. A face's pull runs
            // into the body as it is.
            if above <= 1e-6 && plane.get("face").is_none() {
                def["flip"] = json!(true);
            }
        }
    }
    im.add(&def, Some(&f.name), component)?;
    notes.push("the walls the body has now are drafted".to_owned());
    Ok(Mapped::partial(notes))
}

/// A body a parting draft sorts by rules of its own.
const LEANING: &str = "the body has rounded or leaning faces, which it drafts or leaves by rules of its own, where MitCad's Draft takes the faces it is given";

/// A bead's flank angle from its depth, width and crown width.
pub(super) fn flank_angle(depth: &str, width: &str, crown: &str) -> String {
    format!("atan(2 * {depth} / ({width} - {crown}))")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(extra: Value) -> Value {
        let mut points = Vec::new();
        for z in [0, 10] {
            for (x, y) in [(0, 0), (10, 0), (10, 10), (0, 10)] {
                points.push(json!([x, y, z]));
            }
        }
        let mut cage = json!({"points": points, "faces": [[0, 3, 2, 1], [4, 5, 6, 7],
            [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]});
        for (key, value) in extra.as_object().unwrap() {
            cage[key] = value.clone();
        }
        cage
    }

    #[test]
    fn a_cage_keeps_its_points_faces_and_creases() {
        let cage = cube(json!({"edge_creases": [{"edge": [0, 1], "sharpness": 10.0},
            {"edge": [1, 2], "sharpness": 2.5}], "vertex_creases": [{"vertex": 6, "sharpness": 10.0}]}));
        let made = control_cage(
            &json!({"cage": cage, "placement": {"origin": [1.0, 2.0, 3.0],
            "axes": [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]}}),
        )
        .unwrap_or_else(|_| panic!("not mapped"));
        assert_eq!(
            made["vertices"][1],
            json!({"id": 2, "at": [1.0, 12.0, 3.0]})
        );
        assert_eq!(made["faces"][0], json!({"id": 1, "vertices": [1, 4, 3, 2]}));
        assert_eq!(
            made["creases"],
            json!([{"edge": [1, 2]}, {"edge": [2, 3], "sharpness": 2.5}])
        );
        assert_eq!(made["corners"], json!([7]));
    }

    #[test]
    fn a_cage_mitcad_would_shape_otherwise_is_a_placeholder() {
        let why = |definition: Value| match control_cage(&definition) {
            Err(NotMapped::Unmapped(why)) => why,
            Err(NotMapped::Failed(why)) => panic!("{why}"),
            Ok(made) => panic!("{made}"),
        };
        let open = json!({"points": [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0]],
            "faces": [[0, 1, 2, 3]]});
        assert!(why(json!({"cage": open})).starts_with("an open freeform surface"));
        let soft = cube(json!({"vertex_creases": [{"vertex": 0, "sharpness": 2.0}]}));
        assert!(why(json!({"cage": soft})).starts_with("a freeform body with partly sharp"));
        let refined = json!({"cage": cube(json!({})), "hierarchy": {"depth": 1}});
        assert!(why(refined).starts_with("a freeform body refined"));
    }

    #[test]
    fn every_reason_is_in_words() {
        for (kind, why) in REASONS {
            // (A kind of one word, a dome, may be named by that word.)
            let named = kind.contains('_') && why.contains(kind);
            assert!(!named && !why.contains('`'), "{kind}: {why}");
            assert_eq!(reason(kind), Some(*why));
        }
        assert_eq!(reason("extrude"), None);
    }
}
