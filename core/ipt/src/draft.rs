// SPDX-License-Identifier: MIT
//! Face drafts (`DraftFeature`, mitcad#2789) as the dump IR's draft detail
//! (`core/import-replay/src/drafts.rs`).
//!
//! The record's slots: 0 the pull direction (`40df52ce…`, a unit vector),
//! 1 the drafted faces (a list `f1b2bc24…` of face items `ccb59f50…`,
//! named by the file's topological naming), 2 the fixed edges (a list
//! `514d8790…` of edge items `82695c37…`, one per drafted face, in the
//! faces' order), 3 the angle, 4 the body (`83aadad5…`), 5 a list
//! `71f23ed8…` of one record `b1377779…` (points and the angle parameter,
//! not decoded), 6 the draft's kind (`b0e57031…`: after the prefix a u16 3
//! and a u16: 0 about fixed edges, 1 about a fixed plane), 10 the fixed
//! plane as a face item (none about fixed edges), the others booleans and
//! enumerations not decoded *(seen: the face drafts of the test files
//! about fixed edges, each on its drafted face; one about a fixed plane,
//! without fixed edges, mitcad#6375)*.
//!
//! A drafted face's name can be that of several faces: the reference lists
//! the face's edges too, and they tell which of them is drafted
//! (`Naming::faces_with_edges`, mitcad#6375).
//!
//! About a fixed plane, the draft is MitCad's draft about that face, which
//! must be planar and square to the pull direction.
//!
//! The faces and edges are resolved in the history state the draft starts
//! from (`naming`). Where the fixed edges lie at several heights along the
//! pull direction, or run across it *(seen: six faces about edges at two
//! heights; one face about an edge leaning 3 degrees out of the plane
//! square to the pull)*, each face turns about its own fixed edge
//! (mitcad#2834): MitCad's draft with `fixed_edges`, the edge of each
//! drafted face (`_ipt_fixed_edges`, edge references in the faces' order)
//! and a plane square to the pull direction for that direction. Where they
//! lie in one plane square to it, the draft is MitCad's draft about the first face
//! beside them that is planar and in that plane, else about the plane
//! itself (the faces beside them drafted before at another angle *(seen)*):
//! an origin plane where it is one, else a plane fixed where it is. The
//! pull direction and the
//! angle are the file's: a positive angle removes material on the pull
//! side, as MitCad's does *(verified: the first draft of the test files,
//! pulled along +y at -2.5 degrees about its top face, narrows its side
//! faces towards the bottom in its history state)*. MitCad pulls from a
//! face into its material, so the draft is flipped where the face's
//! outward normal is the pull direction (`_ipt_flip`).

use mitcad_dump::Reference;
use mitcad_vec3::{cross, dot, norm};
use serde_json::{Value, json};

use crate::dc::type_id;
use crate::features::{Context, FACES, Translated};
use crate::naming::{BrepState, Resolver, StateEdge, edge_reference};

/// A face draft's list of fixed edges (`514d8790…`: the prefix and a list
/// of edge items).
pub const FIXED_EDGES: [u8; 16] = type_id("514d8790d011f8d10008cabc0663dc09");
/// A face draft's kind (`b0e57031…`: after the prefix a u16 3 and the
/// kind, a u16).
pub const DRAFT_KIND: [u8; 16] = type_id("b0e57031c44d11b78752d3b1418a889c");

/// The u16 before a face draft's kind *(seen: in every one)*.
const KIND_MARK: u16 = 3;
/// A face draft about fixed edges, one per drafted face.
const FIXED_EDGE_KIND: u16 = 0;
/// A face draft about a fixed plane (mitcad#6375).
const FIXED_PLANE_KIND: u16 = 1;

/// How far the fixed edges' ends may lie from one plane square to the pull
/// direction (cm): the import's geometric tolerance, 0.01 mm (mitcad#224).
const TOLERANCE: f64 = 0.001;

/// The draft kind's value ([`kind_value`]).
fn draft_kind(cx: &Context, record: Option<usize>) -> Option<u16> {
    let record = record.filter(|&r| cx.dc.is(r, &DRAFT_KIND))?;
    kind_value(cx.dc.bytes(record))
}

/// The kind of a kind record's bytes: the u16 after [`KIND_MARK`], before
/// four zero bytes at the record's end *(seen)*.
fn kind_value(b: &[u8]) -> Option<u16> {
    let at = b.len().checked_sub(8)?;
    let u16_at = |at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?));
    (u16_at(at)? == KIND_MARK).then(|| u16_at(at + 2)).flatten()
}

/// A face draft: its faces and neutral face as face inputs found in the
/// history state before it, its angle and the flip of MitCad's pull
/// direction.
pub fn face_draft(cx: &Context, record: usize, names: &Resolver) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let about_plane = match draft_kind(cx, slot(6)) {
        Some(FIXED_EDGE_KIND) => false,
        Some(FIXED_PLANE_KIND) => true,
        Some(_) => return Err("a face draft of a kind that is not decoded".to_owned()),
        None => return Err("its kind was not read".to_owned()),
    };
    let pull = cx
        .direction(slot(0))
        .ok_or("its pull direction was not read")?;
    let angle = cx
        .parameter(slot(3), &mut t.parameters)
        .ok_or("its angle was not read")?;
    let face_items = cx
        .list(slot(1).filter(|&r| cx.dc.is(r, &FACES)))
        .ok_or("its faces were not read")?;
    let edge_items = if about_plane {
        Vec::new()
    } else {
        cx.list(slot(2).filter(|&r| cx.dc.is(r, &FIXED_EDGES)))
            .ok_or("its fixed edges were not read")?
    };
    if face_items.is_empty() || (edge_items.is_empty() && !about_plane) {
        return Err("a face draft without faces or fixed edges".to_owned());
    }
    let before = names
        .before(record)
        .ok_or("the history state it starts from is not in the file")?;
    let brep = names.brep().ok_or("the part's bodies were not read")?;
    let state = brep
        .state(before)
        .ok_or("the history state it starts from was not read")?;
    let named = brep
        .named_state(before)
        .ok_or("the history state it starts from was not read")?;
    // The drafted faces: every face of the state with a drafted face's name,
    // or the one of them that has the edges listed for it.
    let mut drafted: Vec<usize> = Vec::new();
    for &item in &face_items {
        let (entry, edges) = names
            .naming
            .face_item_names(item)
            .ok_or("the name of a drafted face was not read")?;
        for f in names.naming.faces_with_edges(entry, &edges, &state)? {
            if !drafted.contains(&f) {
                drafted.push(f);
            }
        }
    }
    let fingerprint = |face: usize| {
        let entity = state.faces[face].entity;
        let i = named
            .faces
            .iter()
            .position(|f| f.entity == entity)
            .ok_or("a face of the draft was not found in the history state")?;
        crate::appearance::face_fingerprint(&named, i)
    };
    if about_plane {
        // The fixed plane: a face of the body (mitcad#6375).
        let (entry, edges) = slot(10)
            .and_then(|item| names.naming.face_item_names(item))
            .ok_or("its fixed plane is not a face of the part (not decoded)")?;
        let mut neutral: Option<(Value, bool)> = None;
        for face in names.naming.faces_with_edges(entry, &edges, &state)? {
            let fp = fingerprint(face)?;
            if let Some(flip) = plane_flip(&fp, pull, None) {
                neutral = Some((face_value(fp), flip));
                break;
            }
        }
        let (plane, flip) =
            neutral.ok_or("its fixed plane is not square to its pull direction (not decoded)")?;
        let faces = drafted
            .iter()
            .map(|&f| fingerprint(f).map(face_value))
            .collect::<Result<Vec<Value>, String>>()?;
        t.detail = json!({
            "inputFaces": faces,
            "plane": plane,
            "draftDefinition": {"_type": "AngleExtentDefinition", "angle": angle},
            "_ipt_pull_direction": pull,
            "_ipt_flip": flip,
        });
        return Ok(t);
    }
    // The fixed edges: their heights along the pull direction and the faces
    // beside them that are not drafted.
    let mut heights: Vec<f64> = Vec::new();
    let mut beside_faces: Vec<usize> = Vec::new();
    let mut beside_error: Option<String> = None;
    let mut fixed: Vec<usize> = Vec::new();
    for &item in &edge_items {
        let entry = names
            .naming
            .item_entry(item)
            .ok_or("the name of a fixed edge was not read")?;
        let e = names.naming.resolve_edge(entry, &state)?;
        let edge = state
            .edges
            .get(&e)
            .ok_or("a fixed edge was not found in the history state")?;
        heights.extend(edge.ends.iter().map(|&p| dot(p, pull)));
        fixed.push(e);
        let beside: Vec<usize> = (0..state.faces.len())
            .filter(|&i| !drafted.contains(&i) && state.faces[i].edges.contains(&e))
            .collect();
        match beside.as_slice() {
            &[face] => {
                if !beside_faces.contains(&face) {
                    beside_faces.push(face);
                }
            }
            _ => {
                beside_error = Some(format!(
                    "a fixed edge lies beside {} faces that are not drafted, not one",
                    beside.len()
                ));
            }
        }
    }
    let Some(height) = one_height(&heights) else {
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            eprintln!(
                "import: draft {record}: pull {pull:?}, {} faces, fixed edge \
                 heights {heights:?}, beside faces {beside_faces:?}",
                drafted.len()
            );
        }
        // The fixed edges at several heights, or across the pull direction:
        // each face turns about its own fixed edge (mitcad#2834), the
        // plane giving the pull direction.
        let edges = fixed_edge_of_each(&state, &drafted, &fixed)?;
        let (plane, flip) = edge_plane(pull, heights[0]);
        let faces = drafted
            .iter()
            .map(|&f| fingerprint(f).map(face_value))
            .collect::<Result<Vec<Value>, String>>()?;
        t.detail = json!({
            "inputFaces": faces,
            "plane": plane,
            "draftDefinition": {"_type": "AngleExtentDefinition", "angle": angle},
            "_ipt_pull_direction": pull,
            "_ipt_flip": flip,
            "_ipt_fixed_edges": edges,
        });
        return Ok(t);
    };
    if let Some(e) = beside_error {
        return Err(e);
    }
    // The first face beside the fixed edges that is planar, square to the
    // pull direction and in their plane, with MitCad's flip for it.
    let mut neutral: Option<(Value, bool)> = None;
    for &face in &beside_faces {
        let fp = fingerprint(face)?;
        if let Some(flip) = plane_flip(&fp, pull, Some(height)) {
            neutral = Some((face_value(fp), flip));
            break;
        }
    }
    let (plane, flip) = match neutral {
        Some(face_and_flip) => face_and_flip,
        // No such face (the faces beside the edges drafted before, at
        // another angle): the plane the fixed edges lie in, along whose
        // normal MitCad pulls.
        None => edge_plane(pull, height),
    };
    let faces = drafted
        .iter()
        .map(|&f| fingerprint(f).map(face_value))
        .collect::<Result<Vec<Value>, String>>()?;
    t.detail = json!({
        "inputFaces": faces,
        "plane": plane,
        "draftDefinition": {"_type": "AngleExtentDefinition", "angle": angle},
        "_ipt_pull_direction": pull,
        "_ipt_flip": flip,
    });
    Ok(t)
}

/// The height along the pull direction (cm) of fixed edges whose ends,
/// `heights`, lie in one plane square to it within the import's tolerance:
/// the middle of their range; `None` where they lie at several heights or
/// across the pull direction, so that each face turns about its own fixed
/// edge (mitcad#2834) *(seen: the eight side faces of an extrusion about
/// edges at two heights 11.43 mm apart, mitcad#2890)*.
fn one_height(heights: &[f64]) -> Option<f64> {
    let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (high - low <= TOLERANCE).then_some((low + high) / 2.0)
}

/// MitCad's flip for the face `fp` as the draft's neutral face at the
/// fixed edges' `height` along the pull direction, or at the face's own
/// (about a fixed plane); `None` where it cannot be one ([`neutral_flip`]).
fn plane_flip(fp: &mitcad_dump::Fingerprint, pull: [f64; 3], height: Option<f64>) -> Option<bool> {
    let planar = fp
        .geometry
        .as_ref()
        .is_some_and(|g| g.geometry_type.as_deref() == Some("Plane"));
    let (point, normal) = fp.point_on_face.zip(fp.normal_at_point)?;
    neutral_flip(
        planar,
        point,
        normal,
        pull,
        height.unwrap_or_else(|| dot(point, pull)),
    )
}

/// MitCad's flip for a face beside the fixed edges as the draft's neutral
/// face, `None` where it cannot be one: it must be planar, square to the
/// pull direction `pull` and at the fixed edges' `height` along it (cm),
/// `point` a point on it and `normal` its outward normal there. MitCad
/// pulls from the face into its material, so the draft is flipped where
/// the face's outward normal is the pull direction *(seen: a draft about an
/// extrusion's start face, whose outward normal is the pull direction,
/// flipped, mitcad#2890)*.
fn neutral_flip(
    planar: bool,
    point: [f64; 3],
    normal: [f64; 3],
    pull: [f64; 3],
    height: f64,
) -> Option<bool> {
    (planar && norm(cross(normal, pull)) <= 1e-6 && (dot(point, pull) - height).abs() <= TOLERANCE)
        .then(|| dot(normal, pull) > 0.0)
}

/// The plane square to the pull direction `pull` at `height` along it (cm)
/// as the dump's plane reference, and MitCad's flip for it (MitCad pulls
/// along the plane's normal): an origin plane where it is one (their
/// normals in MitCad: XY +z, XZ +y, YZ +x), else a plane fixed where it is.
fn edge_plane(pull: [f64; 3], height: f64) -> (Value, bool) {
    if height.abs() <= TOLERANCE {
        for (name, axis) in [("XY", 2), ("XZ", 1), ("YZ", 0)] {
            if (pull[axis].abs() - 1.0).abs() <= 1e-9 {
                return (
                    json!({"kind": "construction_plane", "name": name, "origin": name}),
                    pull[axis] < 0.0,
                );
            }
        }
    }
    let origin = pull.map(|x| x * height);
    (
        json!({"kind": "construction_plane", "geometry": {"origin": origin, "normal": pull}}),
        false,
    )
}

/// Each drafted face's fixed edge (mitcad#2834), in the faces' order, as
/// the dump's edge reference: the first fixed edge of the face that is
/// straight (a planar face turns about a line). A face may have several
/// fixed edges *(seen: a top face with a straight edge and the closed edge
/// of a hole through it, drafted about the straight one)*.
fn fixed_edge_of_each(
    state: &BrepState,
    drafted: &[usize],
    fixed: &[usize],
) -> Result<Vec<Value>, String> {
    drafted
        .iter()
        .map(|&f| {
            let on_face: Vec<&StateEdge> = fixed
                .iter()
                .filter(|e| state.faces[f].edges.contains(e))
                .filter_map(|e| state.edges.get(e))
                .collect();
            if on_face.is_empty() {
                return Err("a drafted face has no fixed edge on it".to_owned());
            }
            let edge = on_face
                .into_iter()
                .find(|edge| edge.straight)
                .ok_or("no fixed edge of a drafted face is straight: a face turns about a line")?;
            Ok(edge_reference(edge))
        })
        .collect()
}

/// A face fingerprint as the dump's face reference.
fn face_value(fp: mitcad_dump::Fingerprint) -> Value {
    serde_json::to_value(Reference::Face(Box::new(fp))).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::naming::StateFace;

    /// The kind of a face draft (mitcad#6375): the u16 after a u16 3, as two
    /// drafts of one part store it, about a fixed plane and about fixed
    /// edges; another number before it, or too few bytes, is not read.
    #[test]
    fn the_kind_is_the_number_after_its_mark() {
        let prefix = [0xff, 0xff, 0xff, 0xff, 0xbd, 0x0b, 0, 0];
        let record = |kind: [u8; 8]| [prefix, kind].concat();
        assert_eq!(
            kind_value(&record([3, 0, 1, 0, 0, 0, 0, 0])),
            Some(FIXED_PLANE_KIND)
        );
        assert_eq!(
            kind_value(&record([3, 0, 0, 0, 0, 0, 0, 0])),
            Some(FIXED_EDGE_KIND)
        );
        assert_eq!(kind_value(&record([3, 0, 2, 0, 0, 0, 0, 0])), Some(2));
        assert_eq!(kind_value(&record([4, 0, 1, 0, 0, 0, 0, 0])), None);
        assert_eq!(kind_value(&[3, 0, 1, 0]), None);
    }

    /// A fixed plane (mitcad#6375): a planar face square to the pull
    /// direction at any height, flipped where it faces along the pull; one
    /// that leans, or a round face, is none.
    #[test]
    fn a_fixed_plane_is_a_planar_face_square_to_the_pull() {
        let face = |kind: &str, normal: [f64; 3]| mitcad_dump::Fingerprint {
            geometry: Some(mitcad_dump::Geometry {
                geometry_type: Some(kind.to_owned()),
                ..Default::default()
            }),
            point_on_face: Some([3.0, 1.0, 0.4]),
            normal_at_point: Some(normal),
            ..Default::default()
        };
        let up = [0.0, 0.0, 1.0];
        assert_eq!(plane_flip(&face("Plane", up), up, None), Some(true));
        assert_eq!(
            plane_flip(&face("Plane", [0.0, 0.0, -1.0]), up, None),
            Some(false)
        );
        assert_eq!(plane_flip(&face("Plane", up), up, Some(0.4)), Some(true));
        assert_eq!(plane_flip(&face("Plane", up), up, Some(0.7)), None);
        assert_eq!(plane_flip(&face("Plane", [0.6, 0.0, 0.8]), up, None), None);
        assert_eq!(plane_flip(&face("Cylinder", up), up, None), None);
    }

    /// The plane of fixed edges at the origin is the origin plane square to
    /// the pull, flipped where the pull runs against its normal in MitCad;
    /// elsewhere a plane fixed where the edges are, along the pull.
    #[test]
    fn fixed_edges_without_a_face_give_their_plane() {
        let (plane, flip) = edge_plane([0.0, 1.0, 0.0], 0.0);
        assert_eq!(plane["origin"], "XZ");
        assert!(!flip);
        let (plane, flip) = edge_plane([0.0, -1.0, 0.0], 0.0004);
        assert_eq!(plane["origin"], "XZ");
        assert!(flip);
        let (plane, flip) = edge_plane([0.0, 0.0, -1.0], 0.0);
        assert_eq!(plane["origin"], "XY");
        assert!(flip);
        let (plane, flip) = edge_plane([1.0, 0.0, 0.0], 0.0);
        assert_eq!(plane["origin"], "YZ");
        assert!(!flip);
        let (plane, flip) = edge_plane([0.0, -1.0, 0.0], 2.5);
        assert!(plane.get("origin").is_none(), "{plane}");
        assert_eq!(plane["geometry"]["origin"], json!([0.0, -2.5, 0.0]));
        assert_eq!(plane["geometry"]["normal"], json!([0.0, -1.0, 0.0]));
        assert!(!flip);
        // As the dump's reference.
        assert!(matches!(
            serde_json::from_value::<Reference>(plane).unwrap(),
            Reference::ConstructionPlane(_)
        ));
    }

    /// Fixed edges at two heights along the pull direction take the route
    /// of each face about its own edge (mitcad#2890: an extrusion's eight
    /// side faces, their edges' ends at -115.57 and -104.14 mm along +y, the
    /// pull's plane through the first edge, not flipped); ends within the
    /// import's tolerance of one plane (0.01 mm) lie in it, at the middle.
    #[test]
    fn fixed_edges_at_two_heights_turn_each_face_about_its_own() {
        let (a, b) = (-11.557, -10.414);
        let heights = [a, a, a, a, b, b, a, a, b, b, a, a, b, b, b, b];
        assert_eq!(one_height(&heights), None);
        let (plane, flip) = edge_plane([0.0, 1.0, 0.0], heights[0]);
        assert!(plane.get("origin").is_none(), "{plane}");
        assert_eq!(plane["geometry"]["origin"], json!([0.0, a, 0.0]));
        assert_eq!(plane["geometry"]["normal"], json!([0.0, 1.0, 0.0]));
        assert!(!flip);
        // In one plane: 0.008 mm apart.
        let h = one_height(&[a, a + 0.0008]).expect("one plane");
        assert!((h - (a + 0.0004)).abs() < 1e-12, "{h}");
        // 0.02 mm apart: two heights.
        assert_eq!(one_height(&[a, a + 0.002]), None);
    }

    /// A draft about an extrusion's start face (mitcad#2890): the face, planar,
    /// square to the pull direction and at the fixed edges' height, is the
    /// neutral face, flipped where its outward normal is the pull
    /// direction (MitCad pulls from the face into its material); a face
    /// that is not planar, leans, or lies at another height is not.
    #[test]
    fn the_start_face_beside_the_fixed_edges_is_the_neutral_face() {
        let pull = [0.0, 1.0, 0.0];
        let height = -11.557;
        let point = [3.0, height, -2.0];
        assert_eq!(
            neutral_flip(true, point, [0.0, 1.0, 0.0], pull, height),
            Some(true)
        );
        assert_eq!(
            neutral_flip(true, point, [0.0, -1.0, 0.0], pull, height),
            Some(false)
        );
        assert_eq!(
            neutral_flip(false, point, [0.0, 1.0, 0.0], pull, height),
            None
        );
        let leaning = [0.0, 3f64.to_radians().cos(), 3f64.to_radians().sin()];
        assert_eq!(neutral_flip(true, point, leaning, pull, height), None);
        let above = [3.0, -10.414, -2.0];
        assert_eq!(
            neutral_flip(true, above, [0.0, 1.0, 0.0], pull, height),
            None
        );
    }

    /// Each drafted face turns about the straight fixed edge on it
    /// (mitcad#2834): a top face whose fixed edges are a straight edge and
    /// the closed edge of a hole through it turns about the straight one;
    /// a face with no fixed edge on it, or only a curved one, is refused.
    #[test]
    fn each_face_takes_its_straight_fixed_edge() {
        let edge = |ends: [[f64; 3]; 2], straight: bool| StateEdge {
            ends,
            straight,
            tags: Vec::new(),
        };
        let face = |edges: Vec<usize>| StateFace {
            entity: 0,
            tags: Vec::new(),
            edges,
        };
        let state = BrepState {
            // 0: the top face with the hole's edge (10) and a straight
            // edge (11); 1: a side face with a straight edge (12) at another
            // height; 2: a face with only the hole's edge.
            faces: vec![face(vec![10, 11]), face(vec![11, 12]), face(vec![10])],
            edges: [
                (10, edge([[6.2, 0.2, 0.4], [6.2, 0.2, 0.4]], false)),
                (11, edge([[5.8, -0.1, 0.4], [6.9, -0.1, 0.4]], true)),
                (12, edge([[5.8, -0.1, 0.0], [6.9, -0.1, 0.0]], true)),
            ]
            .into_iter()
            .collect(),
        };
        let edges = fixed_edge_of_each(&state, &[0, 1], &[10, 11, 12]).unwrap();
        assert_eq!(edges[0]["start_point"], json!([5.8, -0.1, 0.4]));
        // The side face's first straight fixed edge on it.
        assert_eq!(edges[1]["start_point"], json!([5.8, -0.1, 0.4]));
        let edges = fixed_edge_of_each(&state, &[1], &[12]).unwrap();
        assert_eq!(edges[0]["end_point"], json!([6.9, -0.1, 0.0]));
        let error = fixed_edge_of_each(&state, &[2], &[10]).unwrap_err();
        assert!(error.contains("straight"), "{error}");
        let error = fixed_edge_of_each(&state, &[2], &[11]).unwrap_err();
        assert!(error.contains("no fixed edge on it"), "{error}");
    }
}
