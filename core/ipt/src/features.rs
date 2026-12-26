// SPDX-License-Identifier: MIT
//! Features of the definitions segment as the dump IR's feature details
//! (SCHEMA.md §5.3), as far as their records are decoded.
//!
//! A feature record (`914d8790…`): the header, an i32, a u32 (the
//! feature's kind within the file), a reference list (kind 2) of its
//! properties by slot, and a u32. Properties are records of their own:
//! parameters, enumerations (`28be9a72…` operation, `297d6392…` extent:
//! the prefix (`dc`), u16 kind, u16 value), booleans (`284d8790…`: a name, a u32
//! and the value as the last byte), directions (`40df52ce…`: three f64 at
//! the end) and lists of other records.

use std::collections::HashMap;

use mitcad_vec3::{cross, unit_div};
use serde_json::{Value, json};

use crate::dc::{self, Definitions, Reader, type_id};
use crate::params::Parameters;

pub const ENUM_OPERATION: [u8; 16] = type_id("28be9a72d111440900084eba32a3dc09");
pub const ENUM_EXTENT: [u8; 16] = type_id("297d6392d1113cb9000831bd0663dc09");
pub const BOOLEAN: [u8; 16] = type_id("284d8790d011f8d10008cabc0663dc09");
pub const DIRECTION: [u8; 16] = type_id("40df52ced011d0d20008ccbc0663dc09");
pub const BOUNDARY_PATCH: [u8; 16] = type_id("91739422d11107cf000835bd0663dc09");

/// What a feature's translation needs besides its record.
pub struct Context<'a> {
    pub dc: &'a Definitions,
    pub params: &'a Parameters,
    /// Sketch records → their timeline indices and names.
    pub sketches: &'a HashMap<usize, (i64, String)>,
    /// The selected profiles' geometry.
    pub profiles: &'a std::cell::RefCell<crate::profile::Profiles>,
    /// Sketch records → their entity records' ids in the dump.
    pub sketch_ids: &'a HashMap<usize, HashMap<usize, String>>,
    /// Body records → the bodies' producers ([`Producers`]).
    pub bodies: &'a Producers,
}

/// A solid body of the part (`474d8790…`: the header, the prefix and a
/// u32, the body's number *(seen)*); the browser's label names it.
pub const BODY: [u8; 16] = type_id("474d8790d011f8d10008cabc0663dc09");
/// A list of bodies (`ae70680e…`, `83aadad5…`: the prefix and a list of
/// body records) *(seen)*: every feature refers to one (the bodies it
/// made or changed); a combine's target is the other kind.
pub const BODIES: [u8; 16] = type_id("ae70680ed14a1e86d76248b03c2a96e1");
pub const TARGET_BODIES: [u8; 16] = type_id("83aadad54f4375dacd1003b260a8a422");

/// The bodies' producers: body record → the timeline index of the item
/// that made it, its index among that item's bodies, and its name.
#[derive(Clone, Debug, Default)]
pub struct Producers {
    pub of: HashMap<usize, (i64, usize, Option<String>)>,
}

impl Producers {
    /// The body as the dump's body reference: by its producer where it is
    /// known (`_f3d.producer`, `_f3d.body_index`), by its name always.
    pub fn reference(&self, body: usize, name: Option<&str>) -> Value {
        let mut r = json!({"kind": "body", "objectType": "BRepBody"});
        let known = self.of.get(&body);
        if let Some(n) = name.or_else(|| known.and_then(|k| k.2.as_deref())) {
            r["name"] = json!(n);
        }
        if let Some((producer, index, _)) = known {
            r["_f3d"] = json!({"producer": producer, "body_index": index});
        }
        r
    }

    /// Records the bodies the item `index` refers to: those not seen
    /// before are its own (the first item to refer to a body made it).
    pub fn record(&mut self, index: i64, bodies: &[usize], name: impl Fn(usize) -> Option<String>) {
        for &b in bodies {
            if self.of.contains_key(&b) {
                continue;
            }
            let k = self.of.values().filter(|v| v.0 == index).count();
            self.of.insert(b, (index, k, name(b)));
        }
    }
}

/// A feature's detail, and the parameter records it made (its model
/// parameters).
#[derive(Clone, Debug, Default)]
pub struct Translated {
    pub detail: Value,
    /// Decoder data of the item (`_f3d` keys the import reads).
    pub raw: Option<Value>,
    pub parameters: Vec<usize>,
    /// Properties not decoded (the import works them out from the history
    /// or guesses): for the report.
    pub notes: Vec<String>,
}

impl Context<'_> {
    /// The feature's property slots.
    pub fn slots(&self, record: usize) -> Result<Vec<Option<usize>>, String> {
        let mut r = self.dc.body(record);
        (|| -> dc::Result<Vec<Option<usize>>> {
            r.i32()?;
            r.u32()?;
            Ok(r.list()?.1.into_iter().map(dc::reference).collect())
        })()
        .map_err(|e| format!("feature {record}: {e}"))
    }

    /// An enumeration's value.
    pub fn enumeration(&self, record: Option<usize>, t: &[u8; 16]) -> Option<u16> {
        let record = record.filter(|&r| self.dc.is(r, t))?;
        let mut r = self.dc.fields(record);
        r.skip(2).ok()?;
        r.u16().ok()
    }

    /// A boolean's value.
    pub fn boolean(&self, record: Option<usize>) -> Option<bool> {
        let record = record.filter(|&r| self.dc.is(r, &BOOLEAN))?;
        self.dc.bytes(record).last().map(|&b| b != 0)
    }

    /// A direction (unit vector, model coordinates).
    pub fn direction(&self, record: Option<usize>) -> Option<[f64; 3]> {
        let record = record.filter(|&r| self.dc.is(r, &DIRECTION))?;
        let bytes = self.dc.bytes(record);
        let mut r = Reader::at(bytes, bytes.len().checked_sub(24)?);
        let v = [r.f64().ok()?, r.f64().ok()?, r.f64().ok()?];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        ((n - 1.0).abs() < 1e-6).then_some(v)
    }

    /// A parameter property as the dump's parameter reference.
    pub fn parameter(&self, record: Option<usize>, made: &mut Vec<usize>) -> Option<Value> {
        let p = self.params.by_record(record?)?;
        if p.in_table {
            made.push(p.record);
        }
        Some(json!({"kind": "parameter", "name": p.name, "value": p.value}))
    }

    /// The records of a list property (a boundary patch's profiles).
    pub fn list(&self, record: Option<usize>) -> Option<Vec<usize>> {
        let mut r = self.dc.fields(record?);
        r.references().ok()
    }

    /// The body records of a list of bodies (`t`: [`BODIES`] or
    /// [`TARGET_BODIES`]).
    pub fn bodies_in(&self, record: Option<usize>, t: &[u8; 16]) -> Vec<usize> {
        self.list(record.filter(|&r| self.dc.is(r, t)))
            .unwrap_or_default()
            .into_iter()
            .filter(|&b| self.dc.is(b, &BODY))
            .collect()
    }

    /// The bodies a feature refers to: those of its lists of bodies, in
    /// the order of its slots.
    pub fn feature_bodies(&self, record: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for s in self.slots(record).unwrap_or_default() {
            for t in [&TARGET_BODIES, &BODIES] {
                for b in self.bodies_in(s, t) {
                    if !out.contains(&b) {
                        out.push(b);
                    }
                }
            }
        }
        out
    }

    /// Body references for the bodies of a list.
    pub(crate) fn body_references(&self, record: Option<usize>, t: &[u8; 16]) -> Vec<Value> {
        self.bodies_in(record, t)
            .into_iter()
            .map(|b| self.bodies.reference(b, None))
            .collect()
    }
}

/// An extrusion: slots 0 operation, 1 profiles, 2 direction, 3 reversed,
/// 4 distance, 5 taper, 6 extent, 7 symmetric *(verified on the test
/// files' extrusions)*. Operations 1 new body, 2 cut, 3 join, 4
/// intersection, 5 a surface (the profile's walls as a surface body of
/// their own; mitcad#6209, *seen*); extents 1 distance, 2 symmetric, 5 through all, 4 up to
/// the next face (slot 24: the body it reaches), 7 up to a face or work
/// plane (slot 11 a work plane, slot 18 the face's surface; slot 13 not
/// decoded). The extrusion goes along the direction, against it when
/// reversed.
pub fn extrude(
    cx: &Context,
    record: usize,
    sketch: Option<(i64, String)>,
    sketch_record: Option<usize>,
    items: &HashMap<usize, i64>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let operation = match cx.enumeration(slot(0), &ENUM_OPERATION) {
        Some(1) => "NewBodyFeatureOperation",
        Some(2) => "CutFeatureOperation",
        Some(3) => "JoinFeatureOperation",
        Some(4) => "IntersectFeatureOperation",
        Some(5) => "NewBodyFeatureOperation",
        other => return Err(format!("operation {other:?} is not known")),
    };
    let surface = cx.enumeration(slot(0), &ENUM_OPERATION) == Some(5);
    let extent = cx.enumeration(slot(6), &ENUM_EXTENT);
    let distance = cx.parameter(slot(4), &mut t.parameters);
    let taper = cx.parameter(slot(5), &mut t.parameters);
    let mut d = json!({"operation": operation, "isSolid": !surface});
    // A surface through all spans the part from end to end, on both sides
    // of a sketch inside it, slot 7 or not *(seen: a pitch cylinder drawn
    // on a gear blank's middle plane)*; the import finds the part's ends.
    if surface && extent == Some(5) {
        d["_ipt_spans_part"] = json!(true);
    }
    participants(cx, &slots, operation, &mut d);
    // Two sides: slots 27 the second side's distance, 28 its taper and 29
    // its extent (1 a distance) *(seen: both such extrusions of the test
    // files, each with a distance on both sides)*.
    let side_two = cx.enumeration(slot(29), &ENUM_EXTENT);
    match (extent, side_two) {
        (Some(1), Some(1)) => {
            let distance_two = cx.parameter(slot(27), &mut t.parameters);
            d["extentType"] = json!("TwoSidesFeatureExtentType");
            d["hasTwoExtents"] = json!(true);
            d["extentOne"] = json!({"_type": "DistanceExtentDefinition", "distance": distance});
            d["extentTwo"] = json!({"_type": "DistanceExtentDefinition", "distance": distance_two});
            if let Some(taper) = cx.parameter(slot(28), &mut t.parameters) {
                d["taperAngleTwo"] = taper;
            }
        }
        (_, Some(other)) => {
            return Err(format!(
                "extents {extent:?} and {other} on two sides are not known"
            ));
        }
        _ => {}
    }
    match extent {
        _ if side_two.is_some() => {}
        Some(1) => {
            d["extentType"] = json!("OneSideFeatureExtentType");
            d["extentOne"] = json!({"_type": "DistanceExtentDefinition", "distance": distance});
        }
        Some(2) => {
            d["extentType"] = json!("SymmetricFeatureExtentType");
            d["symmetricExtent"] = json!({"_type": "SymmetricExtentDefinition",
                "distance": distance});
        }
        // Through all both ways when slot 7 is set (as it is in every
        // symmetric extent, and in 9 of the 279 through all *(seen)*).
        Some(5) => {
            let both = cx.boolean(slot(7)) == Some(true);
            d["extentType"] = json!(if both {
                "SymmetricFeatureExtentType"
            } else {
                "OneSideFeatureExtentType"
            });
            d["extentOne"] = json!({"_type": "ThroughAllExtentDefinition"});
        }
        // Up to a work plane (slot 11), else up to the surface of the face
        // slot 18 keeps (a plane or a cylinder), which the import looks for.
        Some(7) => {
            d["extentType"] = json!("OneSideFeatureExtentType");
            let mut one = json!({"_type": "ToEntityExtentDefinition"});
            let entity = slot(11)
                .and_then(|p| plane_reference(cx, p, items))
                .or_else(|| slot(18).and_then(|s| extent_surface(cx.dc, s)));
            match entity {
                Some(e) => one["entity"] = e,
                None => t
                    .notes
                    .push("the face or plane it extends to is not decoded".to_owned()),
            }
            d["extentOne"] = one;
        }
        // Extent 4, up to the next face: up to the first face of the body
        // its slot 24 names (a list of bodies `83aadad5…` *(seen)*), else
        // the import looks for the face.
        Some(4) => {
            d["extentType"] = json!("OneSideFeatureExtentType");
            let mut one = json!({"_type": "ToEntityExtentDefinition"});
            match cx.body_references(slot(24), &TARGET_BODIES).first() {
                Some(body) => {
                    one["entity"] = body.clone();
                    one["isMinimumSolution"] = json!(true);
                }
                None => t
                    .notes
                    .push("an extent up to the next face, which is looked for".to_owned()),
            }
            d["extentOne"] = one;
        }
        other => return Err(format!("extent {other:?} is not known")),
    }
    let reversed = cx.boolean(slot(3)) == Some(true);
    if let Some(taper) = taper {
        d["taperAngleOne"] = taper;
    }
    if let Some((index, name)) = sketch {
        d["profile"] = json!(profiles(cx, slot(1), index, &name, sketch_record));
    }
    if let Some(v) = cx.direction(slot(2)) {
        let v = if reversed { v.map(|x| -x) } else { v };
        t.raw = Some(json!({"extrude": {"direction_vector": v}}));
    }
    t.detail = d;
    Ok(t)
}

/// The bodies a join, cut or intersection works on: its list of bodies
/// (the first slot of [`BODIES`]) *(seen)*, as `participantBodies`, in parts
/// of more than one body.
fn participants(cx: &Context, slots: &[Option<usize>], operation: &str, d: &mut Value) {
    // A part of one body: its only body takes part anyway (and the
    // import's tries with and without participants cost time).
    if operation == "NewBodyFeatureOperation" || cx.dc.of_type(&BODY).nth(1).is_none() {
        return;
    }
    let list = slots
        .iter()
        .copied()
        .find(|s| s.is_some_and(|r| cx.dc.is(r, &BODIES)))
        .flatten();
    let bodies = cx.body_references(list, &BODIES);
    if !bodies.is_empty() {
        d["participantBodies"] = json!(bodies);
    }
}

/// The surface of the face an extrusion extends up to (slot 18).
pub const EXTENT_SURFACE: [u8; 16] = type_id("f0801215d4119e8eef90a8ac7f9ac3ff");

/// The surface of the face an extrusion up to a face extends to
/// ([`EXTENT_SURFACE`]): after the prefix zeros, a byte 1 and a u32 kind
/// *(seen: 144 extrusions)*. Kind `0x19` a plane: four bytes, then its
/// origin (cm), x and y axes (f64; both across the extrusion's direction
/// in all 130 such records); kind `0x49` a cone: eight bytes,
/// then the cosine and sine of its half angle, a point on its axis (cm),
/// its two radii (cm), its axis and its reference direction, a cylinder
/// when the sine is 0 and the radii agree. As the dump's face reference
/// with that geometry and no point on it (a plane's origin need not lie on
/// the face, and another face may pass through it).
fn extent_surface(dc: &Definitions, record: usize) -> Option<Value> {
    if !dc.is(record, &EXTENT_SURFACE) {
        return None;
    }
    let bytes = dc.bytes(record);
    let from = dc.header_len();
    let head = |k: u8| [1, k, 0, 0, 0];
    let find = |k: u8| {
        bytes
            .get(from..(from + 48).min(bytes.len()))?
            .windows(5)
            .position(|w| w == head(k))
            .map(|i| from + i)
    };
    let read = |at: usize, n: usize| -> Option<Vec<f64>> {
        let mut r = Reader::at(bytes, at);
        let v: Vec<f64> = (0..n).map(|_| r.f64().ok()).collect::<Option<_>>()?;
        v.iter().all(|x| x.is_finite()).then_some(v)
    };
    let is_unit = |v: &[f64]| ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() - 1.0).abs() < 1e-6;
    if let Some(at) = find(0x19) {
        let v = read(at + 9, 9)?;
        let (origin, x, y) = (&v[0..3], &v[3..6], &v[6..9]);
        if !is_unit(x) || !is_unit(y) {
            return None;
        }
        let normal = unit_div(cross([x[0], x[1], x[2]], [y[0], y[1], y[2]]))?;
        return Some(json!({"kind": "face", "objectType": "BRepFace",
                           "geometry": {"type": "Plane", "origin": origin, "normal": normal}}));
    }
    let at = find(0x49)?;
    let v = read(at + 13, 13)?;
    let (sine, origin, radii, axis) = (v[1], &v[2..5], (v[5], v[6]), &v[7..10]);
    if sine.abs() > 1e-9 || (radii.0 - radii.1).abs() > 1e-9 || radii.0 <= 0.0 || !is_unit(axis) {
        return None;
    }
    Some(json!({"kind": "face", "objectType": "BRepFace",
                "geometry": {"type": "Cylinder", "origin": origin, "axis": axis, "radius": radii.0}}))
}

/// A combine: slots 0 the target (`83aadad5…`, one body), 1 the tools
/// (`ae70680e…`), 2 the operation (2 cut, 3 join, 4 intersection), 3 keep
/// the tools *(verified: every combine of the test files)*.
pub fn combine(cx: &Context, record: usize) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let operation = match cx.enumeration(slot(2), &ENUM_OPERATION) {
        Some(2) => "CutFeatureOperation",
        Some(3) => "JoinFeatureOperation",
        Some(4) => "IntersectFeatureOperation",
        other => return Err(format!("combine operation {other:?} is not known")),
    };
    let target = cx.body_references(slot(0), &TARGET_BODIES);
    let tools = cx.body_references(slot(1), &BODIES);
    let [target] = &target[..] else {
        return Err(format!("{} target bodies", target.len()));
    };
    if tools.is_empty() {
        return Err("no tool bodies".to_owned());
    }
    // Read from the record, not guessed (`_ipt_inputs`).
    let mut d = json!({"operation": operation, "targetBody": target, "toolBodies": tools,
                       "_ipt_inputs": true});
    if let Some(keep) = cx.boolean(slot(3)) {
        d["isKeepToolBodies"] = json!(keep);
    }
    Ok(Translated {
        detail: d,
        ..Translated::default()
    })
}

pub const ENUM_SPLIT: [u8; 16] = type_id("1990e1b8d311467bc000e39545df724f");

/// A split: slots 0 its kind (`1990e1b8…`: 2 split faces, 3 split bodies),
/// 2 the faces to split (topological names, not decoded), 4 the tool's
/// sketch profiles (`91739422…`, as an extrusion's), 5 a work plane as the
/// tool, 7 the bodies (`83aadad5…`) *(seen: every split of the test
/// files, of 78 the kinds 2 and 3)*. The object type it comes in as, and
/// its detail.
pub fn split(
    cx: &Context,
    record: usize,
    sketch: Option<(i64, String)>,
    sketch_record: Option<usize>,
    items: &HashMap<usize, i64>,
) -> Result<(&'static str, Translated), String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let plane = slot(5).and_then(|p| plane_reference(cx, p, items));
    let tool = match (plane, &sketch) {
        (Some(p), _) => json!([p]),
        (None, Some((index, name))) => json!(profiles(cx, slot(4), *index, name, sketch_record)),
        (None, None) => return Err("its tool was not decoded".to_owned()),
    };
    let bodies = cx.body_references(slot(7), &TARGET_BODIES);
    match cx.enumeration(slot(0), &ENUM_SPLIT) {
        Some(2) => {
            t.detail = json!({"splittingTool": tool});
            t.notes
                .push("the faces it splits are found with the history".to_owned());
            if let [body] = &bodies[..] {
                t.detail["body"] = body.clone();
            }
            Ok(("SplitFaceFeature", t))
        }
        Some(3) => {
            let [tool] = tool.as_array().map_or(&[][..], Vec::as_slice) else {
                return Err("a body split by several profiles".to_owned());
            };
            if bodies.is_empty() {
                return Err("no bodies to split".to_owned());
            }
            t.detail = json!({"splitBodies": bodies, "splittingTool": tool});
            Ok(("SplitBodyFeature", t))
        }
        other => Err(format!("split kind {other:?} is not known")),
    }
}

/// A sweep: slots 0 the profiles (as an extrusion's), 1 the path (a
/// profile selection or a path selection `473f20fc…`, whose wire body is
/// the path), 2 the operation, 3 the taper *(seen: every sweep of the test
/// files)*. Its label shows the profile's sketch and the path's: the
/// profile's is the one whose plane holds the selected profile. The path
/// is given as points along it (model coordinates, cm) with the label's
/// sketches and the wire's edges (`_ipt_path`): [`path_curves`] names the
/// curves on it, or the edges where no sketch curve lies on it (a path of
/// a body's edges, mitcad#2826). Slots 4 (an extent `297d6392…`), 7 (a
/// list of one record) and 8–10 (u32 values of three types) are not
/// decoded: one sweep of the test files has them all, a path-following
/// one along its whole path, which does not tell which is the profile's
/// orientation, so the import tries both orientations.
pub fn sweep(
    cx: &Context,
    record: usize,
    sketches: &[(usize, i64, String)],
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let operation = match cx.enumeration(slot(2), &ENUM_OPERATION) {
        Some(1) => "NewBodyFeatureOperation",
        Some(2) => "CutFeatureOperation",
        Some(3) => "JoinFeatureOperation",
        Some(4) => "IntersectFeatureOperation",
        other => return Err(format!("operation {other:?} is not known")),
    };
    let selections = cx
        .list(slot(0).filter(|&r| cx.dc.is(r, &BOUNDARY_PATCH)))
        .unwrap_or_default();
    let first = selections.first().ok_or("no profiles selected")?;
    let loops = cx
        .profiles
        .borrow_mut()
        .loops(cx.dc, *first)
        .ok_or("its profile was not read")?;
    let on_plane = |sketch: usize| {
        crate::sketch::sketch_matrix(cx.dc, sketch).is_ok_and(|m| {
            let n = [m[0][2], m[1][2], m[2][2]];
            let o = [m[0][3], m[1][3], m[2][3]];
            loops.iter().flatten().all(|p| {
                let d = [p[0] / 10.0 - o[0], p[1] / 10.0 - o[1], p[2] / 10.0 - o[2]];
                (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]).abs() < 1e-6
            })
        })
    };
    let (profile_record, index, name) = sketches
        .iter()
        .find(|(s, _, _)| on_plane(*s))
        .ok_or("its profile lies in none of its sketches")?;
    let mut d = json!({"operation": operation, "isSolid": true,
        "profile": profiles(cx, slot(0), *index, name, Some(*profile_record))});
    participants(cx, &slots, operation, &mut d);
    if let Some(taper) = cx.parameter(slot(3), &mut t.parameters) {
        d["taperAngle"] = taper;
    }
    let path = slot(1)
        .and_then(|p| cx.profiles.borrow_mut().loops(cx.dc, p))
        .ok_or("its path was not read")?;
    let points: Vec<[f64; 3]> = path
        .into_iter()
        .flatten()
        .map(|p| p.map(|v| v / 10.0))
        .collect();
    let all: Vec<i64> = sketches.iter().map(|s| s.1).collect();
    // The wire's edges too: a path of a body's edges lies in no sketch.
    let edges: Vec<Value> = slot(1)
        .and_then(|p| cx.profiles.borrow_mut().edges(cx.dc, p))
        .unwrap_or_default()
        .iter()
        .map(path_edge_reference)
        .collect();
    d["_ipt_path"] = json!({"sketches": all, "points": points, "edges": edges});
    t.detail = d;
    Ok(t)
}

/// An edge of a path's wire ([`crate::profile::WireEdge`], mm) as the dump's
/// edge reference (a fingerprint in cm: its ends, middle and length), by
/// which the import finds the body's edge in its own replay.
fn path_edge_reference(e: &crate::profile::WireEdge) -> Value {
    let cm = |p: [f64; 3]| p.map(|v| v / 10.0);
    json!({"kind": "edge", "objectType": "BRepEdge", "start_point": cm(e.start),
           "end_point": cm(e.end), "mid_point": cm(e.mid), "length": e.length / 10.0})
}

/// The list of a loft's sections (`509e2f31…`: the prefix and a list).
pub const LOFT_SECTIONS: [u8; 16] = type_id("509e2f31d1110344000881ba32a3dc09");

/// A loft: slots 0 its sections (a list `509e2f31…` of sections
/// `e850314b…`, `profile::LOFT_SECTION`, whose wire bodies are their
/// boundaries), 1 the operation *(seen: every loft of the test files)*.
/// Each section is the profile of the first of `sketches` whose plane
/// holds its boundary, measured there, else the planar face of the bodies
/// before the loft that its boundary runs round (mitcad#2790,
/// [`section_face`]); rails and conditions are not decoded.
pub fn loft(
    cx: &Context,
    record: usize,
    sketches: &[(usize, i64, String)],
    names: &crate::naming::Resolver,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let operation = match cx.enumeration(slot(1), &ENUM_OPERATION) {
        Some(1) => "NewBodyFeatureOperation",
        Some(2) => "CutFeatureOperation",
        Some(3) => "JoinFeatureOperation",
        Some(4) => "IntersectFeatureOperation",
        other => return Err(format!("operation {other:?} is not known")),
    };
    let sections = cx
        .list(slot(0).filter(|&r| cx.dc.is(r, &LOFT_SECTIONS)))
        .ok_or("its sections were not read")?;
    if sections.len() < 2 {
        return Err(format!("{} sections", sections.len()));
    }
    let mut out = Vec::new();
    for (k, &s) in sections.iter().enumerate() {
        let at = |e: &str| format!("section {}: {e}", k + 1);
        let loops = cx
            .profiles
            .borrow_mut()
            .loops(cx.dc, s)
            .ok_or_else(|| at("its boundary was not read"))?;
        let on_plane = |sketch: usize| {
            crate::sketch::sketch_matrix(cx.dc, sketch).is_ok_and(|m| {
                let n = [m[0][2], m[1][2], m[2][2]];
                let o = [m[0][3], m[1][3], m[2][3]];
                loops.iter().flatten().all(|p| {
                    let d = [p[0] / 10.0 - o[0], p[1] / 10.0 - o[1], p[2] / 10.0 - o[2]];
                    (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]).abs() < 1e-6
                })
            })
        };
        let Some((sketch, index, name)) = sketches.iter().find(|(s, _, _)| on_plane(*s)) else {
            // A face of the bodies (mitcad#2790).
            let face = section_face(names, record, &loops).map_err(|e| at(&e))?;
            out.push(json!({"index": k, "entity": face}));
            continue;
        };
        let m = crate::sketch::sketch_matrix(cx.dc, *sketch)?;
        let measured = cx
            .profiles
            .borrow_mut()
            .measure(cx.dc, s, &m)
            .ok_or_else(|| at("its boundary was not measured"))?;
        cx.profiles
            .borrow_mut()
            .outlines
            .extend(measured.loops.iter().map(|l| (*sketch, s, l.clone())));
        out.push(
            json!({"index": k, "entity": {"kind": "profile", "sketch": name,
            "sketch_timeline_index": index, "area": measured.area,
            "centroid": [measured.centroid[0], measured.centroid[1], 0.0]}}),
        );
    }
    let mut d = json!({"operation": operation, "isSolid": true, "loftSections": out});
    participants(cx, &slots, operation, &mut d);
    t.detail = d;
    Ok(t)
}

/// The planar face of the bodies in the history state before `record`
/// that a loft section's boundary (`loops`: points along them, mm, model
/// coordinates) runs round, as the dump's face reference (mitcad#2790): the
/// face lies in the boundary's plane and every end of its edges lies on the
/// boundary, within the import's geometric tolerance, 0.01 mm (mitcad#224)
/// *(seen: a loft's section on the planar end face of a cylinder, its
/// boundary that face's circle)*.
pub fn section_face(
    names: &crate::naming::Resolver,
    record: usize,
    loops: &[Vec<[f64; 3]>],
) -> Result<Value, String> {
    const TOLERANCE: f64 = 0.001;
    let points: Vec<[f64; 3]> = loops
        .iter()
        .flatten()
        .map(|p| p.map(|v| v / 10.0))
        .collect();
    if points.len() < 3 {
        return Err("its boundary lies in none of its sketches".to_owned());
    }
    let before = names.before(record).ok_or(
        "its boundary lies in none of its sketches, and the bodies before it are not in the file",
    )?;
    let brep = names.brep().ok_or("the part's bodies were not read")?;
    let state = brep
        .state(before)
        .ok_or("the history state before it was not read")?;
    let named = brep
        .named_state(before)
        .ok_or("the history state before it was not read")?;
    let on_boundary = |p: [f64; 3]| {
        loops.iter().any(|l| {
            let pts: Vec<[f64; 3]> = l.iter().map(|q| q.map(|v| v / 10.0)).collect();
            (0..pts.len()).any(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                segment_distance(p, a, b) <= TOLERANCE
            })
        })
    };
    let mut found: Vec<Value> = Vec::new();
    for face in &state.faces {
        let ends_on = !face.edges.is_empty()
            && face.edges.iter().all(|e| {
                state
                    .edges
                    .get(e)
                    .is_some_and(|edge| edge.ends.iter().all(|&p| on_boundary(p)))
            });
        if !ends_on {
            continue;
        }
        let Some(i) = named.faces.iter().position(|f| f.entity == face.entity) else {
            continue;
        };
        let fp = crate::appearance::face_fingerprint(&named, i)?;
        let planar = fp
            .geometry
            .as_ref()
            .is_some_and(|g| g.geometry_type.as_deref() == Some("Plane"));
        let Some((point, normal)) = fp.point_on_face.zip(fp.normal_at_point) else {
            continue;
        };
        let in_plane = points.iter().all(|&p| {
            let d = [0, 1, 2].map(|k| p[k] - point[k]);
            mitcad_vec3::dot(d, normal).abs() <= TOLERANCE
        });
        if planar && in_plane {
            found.push(
                serde_json::to_value(mitcad_dump::Reference::Face(Box::new(fp)))
                    .map_err(|e| e.to_string())?,
            );
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(
            "its boundary lies in none of its sketches and runs round no planar face of the \
                  bodies"
                .to_owned(),
        ),
        _ => Err("its boundary runs round more than one face of the bodies".to_owned()),
    }
}

/// The distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [0, 1, 2].map(|i| b[i] - a[i]);
    let l2 = mitcad_vec3::dot(ab, ab);
    let t = if l2 > 0.0 {
        (mitcad_vec3::dot([0, 1, 2].map(|i| p[i] - a[i]), ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    mitcad_vec3::distance(p, [0, 1, 2].map(|i| a[i] + t * ab[i]))
}

/// The curves of a sweep's sketches that lie on its path (`_ipt_path`,
/// [`sweep`]): those of the sketch with the most of them, in the order
/// along the path, as the dump's path (`PathEntity` items of sketch
/// curves).
pub fn path_curves(items: &mut [Value]) {
    let vec3 = |v: &Value| -> Option<[f64; 3]> { serde_json::from_value(v.clone()).ok() };
    for k in 0..items.len() {
        let Some(path) = items[k]["detail"]
            .as_object_mut()
            .and_then(|d| d.remove("_ipt_path"))
        else {
            continue;
        };
        let points: Vec<[f64; 3]> = path["points"]
            .as_array()
            .map(|a| a.iter().filter_map(vec3).collect())
            .unwrap_or_default();
        let mut best: Option<(i64, Vec<(usize, String)>)> = None;
        for sketch in path["sketches"].as_array().into_iter().flatten() {
            let Some(sketch) = sketch.as_i64() else {
                continue;
            };
            let Some(item) = usize::try_from(sketch).ok().and_then(|i| items.get(i)) else {
                continue;
            };
            let on = curves_on_path(&item["detail"], &points);
            if on.len() > best.as_ref().map_or(0, |b| b.1.len()) {
                best = Some((sketch, on));
            }
        }
        let Some((sketch, on)) = best else {
            // No sketch curve lies on it: the path is a body's edges, given
            // as the wire's edges (their ends, middles and lengths).
            if let Some(edges) = path["edges"].as_array().filter(|e| !e.is_empty()) {
                items[k]["detail"]["path"] =
                    Value::Array(edges.iter().map(|e| json!({"entity": e.clone()})).collect());
            }
            continue;
        };
        items[k]["detail"]["path"] = Value::Array(
            on.into_iter()
                .map(|(_, id)| {
                    json!({"entity": {"kind": "sketch_entity", "objectType": "SketchCurve",
                                      "sketch_timeline_index": sketch, "id": id}})
                })
                .collect(),
        );
    }
}

/// The lines, arcs and circles of a sketch's detail that lie on a polyline (model
/// coordinates, cm), with where along it each lies (its middle's segment),
/// in that order.
pub(crate) fn curves_on_path(detail: &Value, points: &[[f64; 3]]) -> Vec<(usize, String)> {
    let vec3 = |v: &Value| -> Option<[f64; 3]> { serde_json::from_value(v.clone()).ok() };
    let frame = &detail["model_frame"];
    let (Some(o), Some(x), Some(y)) = (
        vec3(&frame["origin"]),
        vec3(&frame["x_axis"]),
        vec3(&frame["y_axis"]),
    ) else {
        return Vec::new();
    };
    let model = |p: [f64; 2]| -> [f64; 3] { [0, 1, 2].map(|i| o[i] + p[0] * x[i] + p[1] * y[i]) };
    // The nearest segment of the path to a point, and how far off it.
    let along = |p: [f64; 3]| -> (usize, f64) {
        let mut best = (0, f64::INFINITY);
        for i in 0..points.len().saturating_sub(1) {
            let (a, b) = (points[i], points[i + 1]);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / l2)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
            let dist =
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
            if dist < best.1 {
                best = (i, dist);
            }
        }
        best
    };
    let xy = |v: &Value| -> Option<[f64; 2]> { Some([v[0].as_f64()?, v[1].as_f64()?]) };
    let mut on: Vec<(usize, String)> = Vec::new();
    for c in detail["curves"].as_array().into_iter().flatten() {
        let g = &c["geometry"];
        let samples: Option<(Vec<[f64; 2]>, f64)> = match g["type"].as_str() {
            Some("Line3D") => xy(&g["startPoint"]).zip(xy(&g["endPoint"])).map(|(a, b)| {
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                (vec![a, mid, b], 1e-5)
            }),
            // A full circle too (a path round it) *(seen)*.
            Some(t @ ("Arc3D" | "Circle3D")) => (|| {
                let center = xy(&g["center"])?;
                let r = g["radius"].as_f64()?;
                let (a0, a1) = if t == "Arc3D" {
                    (g["startAngle"].as_f64()?, g["endAngle"].as_f64()?)
                } else {
                    (0.0, std::f64::consts::TAU)
                };
                let points = (0..=4)
                    .map(|k| {
                        let a = a0 + (a1 - a0) * f64::from(k) / 4.0;
                        [center[0] + r * a.cos(), center[1] + r * a.sin()]
                    })
                    .collect();
                // The path samples an arc with 720 chords.
                Some((
                    points,
                    r * (1.0 - (std::f64::consts::PI / 720.0).cos()) + 1e-5,
                ))
            })(),
            _ => None,
        };
        let (Some((samples, tolerance)), Some(id)) = (samples, c["id"].as_str()) else {
            continue;
        };
        let at: Vec<(usize, f64)> = samples.iter().map(|&p| along(model(p))).collect();
        if at.iter().all(|(_, d)| *d <= tolerance) {
            on.push((at[at.len() / 2].0, id.to_owned()));
        }
    }
    on.sort();
    on
}

pub const ENUM_SHELL: [u8; 16] = type_id("e469a1b3d111382960008cb801f31bb0");
/// A list of faces (`f1b2bc24…`: the prefix and a list of face names
/// `ccb59f50…`, not decoded).
pub const FACES: [u8; 16] = type_id("f1b2bc24d01121dd0008d0bc0663dc09");

/// A shell: slots 0 its direction (`e469a1b3…`: 0 inside), 1 the faces it
/// removes (face items, found by their names in the history state before
/// it; when a name does not lead to a face, the import finds the faces with
/// the history from their number), 3 the thickness, 9 its body *(seen:
/// every shell of the test files, inside, with no face or one, and a tube
/// open at both ends, mitcad#6194)*.
pub fn shell(
    cx: &Context,
    record: usize,
    names: &crate::naming::Resolver,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let thickness = cx
        .parameter(slot(3), &mut t.parameters)
        .ok_or("its thickness was not read")?;
    let side = match cx.enumeration(slot(0), &ENUM_SHELL) {
        Some(0) => "insideThickness",
        other => return Err(format!("shell direction {other:?} is not known")),
    };
    let removed = cx
        .list(slot(1).filter(|&r| cx.dc.is(r, &FACES)))
        .ok_or("its faces were not read")?;
    let bodies = cx.body_references(slot(9), &BODIES);
    let [body] = &bodies[..] else {
        return Err(format!("{} bodies shelled", bodies.len()));
    };
    let mut inputs = vec![body.clone()];
    if !removed.is_empty() {
        match names.face_inputs(&removed, record) {
            Ok(faces) => {
                for fp in faces {
                    inputs.push(
                        serde_json::to_value(mitcad_dump::Reference::Face(Box::new(fp)))
                            .map_err(|e| e.to_string())?,
                    );
                }
            }
            Err(e) => t.notes.push(format!(
                "the faces it removes are found with the history: {e}"
            )),
        }
    }
    t.detail = json!({"inputEntities": inputs, side: thickness, "isTangentChain": false,
                      "shellType": "SharpOffsetShellType", "_ipt_removed_faces": removed.len()});
    Ok(t)
}

pub const ENUM_HOLE: [u8; 16] = type_id("117ccd43d2119658a00021803603c8c9");
pub const ENUM_FILLET: [u8; 16] = type_id("2788f278c54dd7be4313b3986039b52e");
pub const ENUM_CHAMFER: [u8; 16] = type_id("3200aa7dd2112b836000f3a89dccefb0");
pub const FILLET_SETS: [u8; 16] = type_id("dae9481bd211dc2c00083eab1b14dc09");
pub const FILLET_SET: [u8; 16] = type_id("1641d6aad211db2c00083eab1b14dc09");
pub const TRANSFORM: [u8; 16] = crate::sketch::TRANSFORM;
pub const HOLE_POINTS: [u8; 16] = type_id("b1226593d2115359a00021803603c8c9");

/// One profile reference per selected profile, with its sketch, and its
/// area and centroid where they are measured (all or none).
pub(crate) fn profiles(
    cx: &Context,
    patch: Option<usize>,
    index: i64,
    name: &str,
    sketch: Option<usize>,
) -> Vec<Value> {
    let selections = cx
        .list(patch.filter(|&r| cx.dc.is(r, &BOUNDARY_PATCH)))
        .unwrap_or_default();
    let m = sketch.and_then(|s| crate::sketch::sketch_matrix(cx.dc, s).ok());
    let each: Option<Vec<Option<crate::profile::Measured>>> = m.map(|m| {
        selections
            .iter()
            .map(|&s| cx.profiles.borrow_mut().measure(cx.dc, s, &m))
            .collect()
    });
    // The boundaries the file selected, for the sketch's curves on them.
    if let (Some(s), Some(m)) = (sketch, m) {
        cx.profiles
            .borrow_mut()
            .selected
            .extend(selections.iter().map(|&selection| (s, selection, m)));
    }
    if let (Some(s), Some(each), Some(patch)) = (sketch, &each, patch) {
        let mut p = cx.profiles.borrow_mut();
        p.outlines.extend(
            each.iter()
                .flatten()
                .flat_map(|m| m.loops.iter().map(move |l| (s, patch, l.clone()))),
        );
    }
    // A boundary selected more than once (the regions of coincident
    // curves, as a pattern's copies on their original *(seen)*) is one
    // region: the extrusion of the same region again adds nothing.
    let same = |a: &crate::profile::Measured, b: &crate::profile::Measured| {
        let tol = 1e-9 * a.area.abs().max(1e-12);
        (a.area - b.area).abs() <= tol
            && (a.centroid[0] - b.centroid[0]).abs() <= 1e-9
            && (a.centroid[1] - b.centroid[1]).abs() <= 1e-9
    };
    // Selections inside one another make up their regions by the
    // even-odd rule (`profile::even_odd`), where a boundary selected twice
    // is a ring's hole and the next ring's outside *(seen: four loops,
    // the middle one twice, for the ring between the outer and the inner
    // one)*.
    let measured: Option<Vec<crate::profile::Measured>> = each
        .and_then(|each| each.into_iter().collect::<Option<Vec<_>>>())
        .and_then(|all| {
            // A selection within another one and along its boundary adds
            // nothing to it (`profile::subsumed`).
            let all: Vec<crate::profile::Measured> = all
                .iter()
                .filter(|m| !all.iter().any(|o| crate::profile::subsumed(o, m)))
                .cloned()
                .collect();
            let mut distinct: Vec<crate::profile::Measured> = Vec::new();
            for m in &all {
                if !distinct.iter().any(|d| same(d, m)) {
                    distinct.push(m.clone());
                }
            }
            if crate::profile::nested(&distinct) {
                crate::profile::even_odd(&all)
            } else {
                Some(distinct)
            }
        })
        .filter(|v| !v.is_empty());
    let reference = |m: Option<&crate::profile::Measured>| {
        let mut p = json!({"kind": "profile", "sketch": name, "sketch_timeline_index": index});
        if let Some(m) = m {
            p["area"] = json!(m.area);
            p["centroid"] = json!([m.centroid[0], m.centroid[1], 0.0]);
            // The import takes the sketch's regions inside it (mitcad#6194).
            p["_ipt_loops"] = json!(m.loops.iter().map(|l| thinned(l)).collect::<Vec<_>>());
        }
        p
    };
    match &measured {
        Some(v) => v.iter().map(|m| reference(Some(m))).collect(),
        None => (0..selections.len().max(1))
            .map(|_| reference(None))
            .collect(),
    }
}

/// A loop's points without those within 1 µm of the line between the ones
/// kept beside them (cm; a circle is sampled with 720 points).
fn thinned(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    const TOLERANCE: f64 = 1e-4;
    let off = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
    };
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut last = 0;
    for (i, &p) in points.iter().enumerate() {
        let next = points.get(i + 1);
        let keep = i == 0
            || next.is_none_or(|&n| {
                points[last + 1..=i]
                    .iter()
                    .any(|&q| off(q, points[last], n) > TOLERANCE)
            });
        if keep {
            out.push(p);
            last = i;
        }
    }
    out
}

/// A hole: slots 0 form (0 drilled, 1 countersink, 2 counterbore, 3 spot
/// face), 1 diameter, 2 depth, 3 counterbore or countersink diameter, 4
/// counterbore depth, 5 countersink angle, 6 drill point angle, 8 its
/// placement (a transform whose origin is the hole's start point, model
/// coordinates), 9 extent (1 distance, 5 through all, 7 up to a face), 14
/// the face it ends at (a face item, mitcad#2830), 16 its direction (the
/// normal of the plane it starts on, against which it is drilled), 17
/// whether it is drilled the other way, along that normal, 20 the thread
/// depth of a tapped hole, and in a taper pipe tapped one 22 its taper (the
/// cone's full angle) and 23 the bore's diameter where the thread ends
/// *(seen: 788 holes of a reported assembly, mitcad#6193)*.
pub fn hole(
    cx: &Context,
    record: usize,
    sketch: Option<usize>,
    resolver: &crate::naming::Resolver,
    items: &HashMap<usize, i64>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let mut d = json!({});
    let form = cx.enumeration(slot(0), &ENUM_HOLE);
    let size = |key: &str, i: usize, d: &mut Value, made: &mut Vec<usize>| -> Result<(), String> {
        let p = cx
            .parameter(slot(i), made)
            .ok_or_else(|| format!("its {key} was not read"))?;
        d[key] = p;
        Ok(())
    };
    size("holeDiameter", 1, &mut d, &mut t.parameters)?;
    match form {
        Some(0) => d["holeType"] = json!("SimpleHoleType"),
        Some(1) => {
            d["holeType"] = json!("CountersinkHoleType");
            size("countersinkDiameter", 3, &mut d, &mut t.parameters)?;
            size("countersinkAngle", 5, &mut d, &mut t.parameters)?;
        }
        Some(2) | Some(3) => {
            d["holeType"] = json!("CounterboreHoleType");
            size("counterboreDiameter", 3, &mut d, &mut t.parameters)?;
            size("counterboreDepth", 4, &mut d, &mut t.parameters)?;
            if form == Some(3) {
                t.notes
                    .push("a spot face, made as a counterbore".to_owned());
            }
        }
        other => return Err(format!("hole form {other:?} is not known")),
    }
    if let Some(mut tip) = cx.parameter(slot(6), &mut t.parameters) {
        // A drill point angle of 0: a flat bottom (the import's flat tip
        // is a straight angle).
        if tip["value"].as_f64() == Some(0.0) {
            tip = json!({"kind": "parameter", "value": std::f64::consts::PI});
        }
        d["tipAngle"] = tip;
    }
    match cx.enumeration(slot(9), &ENUM_EXTENT) {
        Some(1) => {
            let mut depth = json!({"_type": "DistanceExtentDefinition"});
            size("distance", 2, &mut depth, &mut t.parameters)?;
            d["extentDefinition"] = depth;
        }
        Some(5) => d["extentDefinition"] = json!({"_type": "ThroughAllExtentDefinition"}),
        // Up to a face: slot 14 names it (a face item `ccb59f50…`), found in
        // the history state the hole starts from (mitcad#2830).
        Some(7) => match slot(14).map(|item| resolver.face_input(item, record)) {
            Some(Ok(face)) => {
                // The hole ends on the face, not flat where its axis meets
                // it (mitcad#2834: a hole up to a drafted wall leaves no
                // wedge in the history state after it).
                d["extentDefinition"] = json!({"_type": "ToEntityExtentDefinition",
                    "entity": face, "_ipt_end_on_face": true});
            }
            found => {
                if let Some(Err(why)) = found
                    && std::env::var_os("MITCAD_IMPORT_TRACE").is_some()
                {
                    eprintln!("import: the face hole {record} ends at: {why}");
                }
                d["extentDefinition"] = json!({"_type": "ThroughAllExtentDefinition"});
                t.notes
                    .push("a hole up to a face, made through all".to_owned());
            }
        },
        other => return Err(format!("hole extent {other:?} is not known")),
    }
    // A hole on sketch points: slot 7 lists them (`b1226593…`), in the
    // sketch the feature's label shows under it; else the placement's
    // origin.
    let on_points = sketch.zip(slot(7).filter(|&r| cx.dc.is(r, &HOLE_POINTS)));
    if let Some((sketch, list)) = on_points {
        let m = crate::sketch::sketch_matrix(cx.dc, sketch)?;
        let points: Vec<[f64; 3]> = cx
            .list(Some(list))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| crate::sketch::point(cx.dc, p))
            .map(|[x, y]| {
                let at = |r: usize| m[r][0] * x + m[r][1] * y + m[r][3];
                [at(0), at(1), at(2)]
            })
            .collect();
        if points.is_empty() {
            return Err("its sketch points were not read".to_owned());
        }
        d["position"] = json!(points[0]);
        d["_f3d_positions"] = json!(points);
        // The sketch and its points by their ids: a hole may start on its
        // sketch's plane where no face lies (mitcad#6209: drilled from a
        // shaft's axis plane out through its wall).
        if let (Some((index, _)), Some(ids)) =
            (cx.sketches.get(&sketch), cx.sketch_ids.get(&sketch))
        {
            let named: Option<Vec<&String>> = cx
                .list(Some(list))
                .unwrap_or_default()
                .iter()
                .filter(|&&p| crate::sketch::point(cx.dc, p).is_some())
                .map(|p| ids.get(p))
                .collect();
            if let Some(named) = named {
                d["_ipt_sketch"] = json!({"timeline_index": index, "points": named});
            }
        }
    } else if let Some(m) = slot(8)
        .filter(|&r| cx.dc.is(r, &TRANSFORM))
        .and_then(|r| crate::sketch::matrix(cx.dc, r).ok())
    {
        d["position"] = json!([m[0][3], m[1][3], m[2][3]]);
    }
    // The outward normal of the face the hole starts from, against which
    // it is drilled *(seen: every hole of the test files whose face the
    // history shows)*: the import takes the face through its points that
    // faces this way (mitcad#2830). A reversed hole (slot 17) is drilled
    // along the stored normal (mitcad#6193: holes from a plane tangent to a
    // ring whose normal points into it).
    if let Some(v) = cx.direction(slot(16)) {
        let outward = if cx.boolean(slot(17)) == Some(true) {
            v.map(|x| -x)
        } else {
            v
        };
        d["_ipt_direction"] = json!(outward);
        // The plane it starts on: no face of the body need lie in it (a
        // plane tangent to a shaft, or through its axis).
        if let Some(plane) = slot(8)
            .filter(|&r| cx.dc.is(r, &TRANSFORM))
            .and_then(|r| crate::sketch::matrix(cx.dc, r).ok())
            .and_then(|m| start_plane(cx, &m, items))
        {
            d["_ipt_start_plane"] = plane;
        }
    }
    // A taper pipe tapped hole (slots 22 and 23, mitcad#6193): the bore is
    // the thread's cone down to the thread depth, then the tap drill.
    if let (Some(taper), Some(small)) = (slot(22), slot(23)) {
        match taper_tapped(cx, record, taper, small, slot(20)) {
            Some((info, depth)) => {
                d["holeTapType"] = json!("TappedHoleTapType");
                d["tappedHoleInfo"] = info;
                d["thread"] = json!({"isModeled": false, "isFullLength": false,
                    "threadLength": cx.parameter(Some(depth), &mut t.parameters)});
            }
            None => t
                .notes
                .push("its taper thread was not read: the bore is straight".to_owned()),
        }
    }
    // A thread size whose context is the hole (`1f7e08a4…`, as a thread
    // feature's) is not read into the hole: its diameter parameter is
    // already the tap drill (mitcad#6020: the minor diameter D1 of its
    // size, in the holes of a reported part), and whether it is tapped is
    // not decoded. It is traced with the hole's slots, its decoded
    // position and direction and its sketch's plane, for the bundle
    // check's log.
    trace_slots(cx, "hole", record, &slots);
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
        let thread = thread_record(cx.dc, record)
            .map(|s| format!("{} {} {} {:?}", s.designation, s.kind, s.class, s.numbers));
        let plane = sketch
            .and_then(|s| crate::sketch::sketch_matrix(cx.dc, s).ok())
            .map(|m| {
                let column = |c: usize| [m[0][c], m[1][c], m[2][c]];
                (column(3), column(2))
            });
        eprintln!(
            "import: ipt decoder: hole {record} at {} facing {} on its sketch's plane \
             (origin, normal) {plane:?}, thread size {thread:?}",
            d["_f3d_positions"], d["_ipt_direction"]
        );
    }
    t.detail = d;
    Ok(t)
}

/// The plane a hole starts on, from its placement `m` (its origin on the
/// plane, its z axis the plane's normal): an origin plane, the work plane of
/// the timeline that lies in it (the first), else the plane where it is.
fn start_plane(cx: &Context, m: &[[f64; 4]; 4], items: &HashMap<usize, i64>) -> Option<Value> {
    let column = |c: usize| [m[0][c], m[1][c], m[2][c]];
    let (origin, x) = (column(3), column(0));
    let normal = unit_div(column(2))?;
    let along = |v: [f64; 3]| v[0] * normal[0] + v[1] * normal[1] + v[2] * normal[2];
    if along(origin).abs() < 1e-9
        && let Some((_, name)) = [(2, "XY"), (1, "XZ"), (0, "YZ")]
            .into_iter()
            .find(|&(i, _)| (normal[i].abs() - 1.0).abs() < 1e-9)
    {
        return Some(json!({"kind": "construction_plane", "origin": name, "timeline_index": null}));
    }
    let work_plane = items
        .iter()
        .filter(|&(&record, _)| {
            plane(cx.dc, record).is_some_and(|(o, px, py)| {
                unit_div(cross(px, py)).is_some_and(|n| (along(n).abs() - 1.0).abs() < 1e-9)
                    && along([origin[0] - o[0], origin[1] - o[1], origin[2] - o[2]]).abs() < 1e-7
            })
        })
        .min_by_key(|&(_, &index)| index)
        .and_then(|(&record, _)| plane_reference(cx, record, items));
    Some(work_plane.unwrap_or_else(|| {
        json!({"kind": "construction_plane", "origin": null, "timeline_index": null,
               "geometry": {"type": "Plane", "origin": origin, "normal": normal,
                            "uDirection": x}})
    }))
}

/// A taper pipe tapped hole's thread as the dump's `tappedHoleInfo`, its
/// taper from the hole's own sizes (`taper` its angle, `small` the bore's
/// diameter where the thread ends, `depth` the thread depth), and the record
/// of its depth. None when a size or the thread's record is not read.
fn taper_tapped(
    cx: &Context,
    hole: usize,
    taper: usize,
    small: usize,
    depth: Option<usize>,
) -> Option<(Value, usize)> {
    let value = |r: usize| {
        cx.params
            .by_record(r)
            .map(|p| p.value)
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    let depth = depth?;
    let (angle, small, length) = (value(taper)?, value(small)?, value(depth)?);
    let thread = taper_thread(cx.dc, hole)?;
    Some((
        json!({"threadType": thread.kind, "threadDesignation": thread.designation,
               "_f3d_taper": {"angle": angle, "length": length, "height": thread.height,
                              "smallPitchDiameter": small + thread.height}}),
        depth,
    ))
}

/// A taper pipe thread's size (`efac69b2…`): its context is the hole.
pub const TAPER_THREAD_SIZE: [u8; 16] = type_id("efac69b2d4115f956000c6a4cae1fbb0");

/// A taper pipe thread's type, its designation (`1/8 - 27 NPT`) and its
/// thread height (cm).
struct TaperThread {
    kind: String,
    designation: String,
    height: f64,
}

/// The number, among the texts after a taper thread's designation, of its
/// thread height.
const TAPER_HEIGHT: usize = 13;

/// The taper pipe thread of the hole `feature` (`efac69b2…`, the hole its
/// header's context): after the header a reference, then texts: the size,
/// the pitch, the thread type (`NPT`) and an empty one, a u32, three empty
/// texts, the designation, then its sizes in inches: the pipe's outside
/// diameter, the threads per inch, the pitch diameters and lengths of its
/// gauge planes, and fourteenth the thread height (0.8 pitches) *(seen: the
/// holes of a reported assembly with slots 22 and 23, all NPT)*. Another
/// type is not read: the unit of its sizes is not known.
fn taper_thread(dc: &Definitions, feature: usize) -> Option<TaperThread> {
    let record = dc
        .of_type(&TAPER_THREAD_SIZE)
        .find(|&r| dc.header(r).is_some_and(|h| h.context == Some(feature)))?;
    let mut r = dc.body(record);
    r.u32().ok()?;
    r.text().ok()?;
    r.text().ok()?;
    let kind = r.text().ok()?;
    if kind != "NPT" {
        return None;
    }
    r.text().ok()?;
    r.u32().ok()?;
    for _ in 0..3 {
        r.text().ok()?;
    }
    let designation = r.text().ok().filter(|t| !t.is_empty())?;
    for _ in 0..TAPER_HEIGHT {
        r.text().ok()?;
    }
    // (As the saving machine wrote it: a decimal comma is a decimal point.)
    let height: f64 = r.text().ok()?.trim().replace(',', ".").parse().ok()?;
    (height.is_finite() && height > 0.0).then_some(TaperThread {
        kind,
        designation,
        height: height * 2.54,
    })
}

/// A fillet: slot 0 the edge sets (`dae9481b…`, a list of `1641d6aa…`:
/// the prefix, the edges, the radius, the selection and a boolean), 11 its
/// form (0 edge fillet). The edges are named by the file's topological
/// names ([`name_edges`]). The boolean was taken for the tangent chain
/// option, but it reads false in every fillet of the test files while their
/// history states show whole tangent chains rounded from edges inside them:
/// the sets follow tangent chains (the dump's default).
pub fn fillet(cx: &Context, record: usize) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    match cx.enumeration(slot(11), &ENUM_FILLET) {
        Some(0) => {}
        other => return Err(format!("fillet form {other:?} is not decoded")),
    }
    let sets = cx
        .list(slot(0).filter(|&r| cx.dc.is(r, &FILLET_SETS)))
        .ok_or("its edge sets were not read")?;
    let mut edge_sets = Vec::new();
    for set in sets.into_iter().filter(|&s| cx.dc.is(s, &FILLET_SET)) {
        let mut r = cx.dc.fields(set);
        let refs = (0..4)
            .map(|_| r.reference())
            .collect::<dc::Result<Vec<Option<usize>>>>()
            .map_err(|e| format!("edge set {set}: {e}"))?;
        let radius = cx
            .parameter(refs[1], &mut t.parameters)
            .ok_or("an edge set without its radius")?;
        edge_sets.push(json!({"_type": "ConstantRadiusFilletEdgeSet", "radius": radius}));
    }
    if edge_sets.is_empty() {
        return Err("no edge sets read".to_owned());
    }
    t.detail = json!({"edgeSets": edge_sets});
    Ok(t)
}

/// The records that hold the edges of a fillet's edge sets (each set's
/// first reference) or of a chamfer's one set (its slot 0).
pub(crate) fn edge_roots(cx: &Context, record: usize, round: bool) -> Result<Vec<usize>, String> {
    let slot0 = cx.slots(record)?.first().copied().flatten();
    Ok(if round {
        cx.list(slot0.filter(|&r| cx.dc.is(r, &FILLET_SETS)))
            .unwrap_or_default()
            .into_iter()
            .filter(|&s| cx.dc.is(s, &FILLET_SET))
            .filter_map(|s| cx.dc.fields(s).reference().ok().flatten())
            .collect()
    } else {
        slot0.into_iter().collect()
    })
}

/// Gives the edge sets of a fillet (`round`) or chamfer `t` the edges the
/// file names, found in the history state the feature starts from
/// (mitcad#6194). Nothing when any of them is not found: the import then
/// finds the edges from what the history's next state lost, which it tries
/// after the named ones too.
pub fn name_edges(
    cx: &Context,
    record: usize,
    round: bool,
    names: &crate::naming::Resolver,
    t: &mut Translated,
) {
    let named = edge_roots(cx, record, round).and_then(|roots| {
        roots
            .into_iter()
            .map(|root| {
                names
                    .edge_inputs(root, record)?
                    .into_iter()
                    .map(|fp| {
                        serde_json::to_value(mitcad_dump::Reference::Edge(Box::new(fp)))
                            .map_err(|e| e.to_string())
                    })
                    .collect::<Result<Vec<Value>, String>>()
            })
            .collect::<Result<Vec<Vec<Value>>, String>>()
    });
    match (named, t.detail["edgeSets"].as_array_mut()) {
        (Ok(named), Some(sets)) if named.len() == sets.len() => {
            for (set, edges) in sets.iter_mut().zip(named) {
                set["edges"] = json!(edges);
            }
        }
        (Err(e), _) if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() => {
            eprintln!("import: record {record}: its edges by their names: {e}");
        }
        _ => {}
    }
}

/// A chamfer: slot 0 its edges, 2 the distance, 3 the second distance, 4
/// its form (0 equal distances, 1 distance and angle, 2 two distances), 10
/// the angle *(seen)*.
pub fn chamfer(cx: &Context, record: usize) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let p = |i: usize, made: &mut Vec<usize>| {
        cx.parameter(slot(i), made)
            .ok_or_else(|| format!("slot {i} was not read"))
    };
    let set = match cx.enumeration(slot(4), &ENUM_CHAMFER) {
        Some(0) => {
            json!({"_type": "EqualDistanceChamferEdgeSet", "distance": p(2, &mut t.parameters)?})
        }
        Some(1) => json!({"_type": "DistanceAndAngleChamferEdgeSet",
            "distance": p(2, &mut t.parameters)?, "angle": p(10, &mut t.parameters)?}),
        Some(2) => json!({"_type": "TwoDistancesChamferEdgeSet",
            "distanceOne": p(2, &mut t.parameters)?, "distanceTwo": p(3, &mut t.parameters)?}),
        other => return Err(format!("chamfer form {other:?} is not known")),
    };
    t.detail = json!({"edgeSets": [set]});
    Ok(t)
}

pub const WORK_PLANE: [u8; 16] = type_id("42df52ced011d0d20008ccbc0663dc09");
pub const WORK_AXIS: [u8; 16] = type_id("896cf08ed1113c0460007cb801f31bb0");
pub const PATTERN_DIRECTION: [u8; 16] = type_id("7b4544a2ab4d9e16850c48a21edf9e3a");

/// A work plane's origin and x and y axes (model coordinates, cm): the
/// last nine f64 of its record *(verified on the origin planes)*.
pub fn plane(dc: &Definitions, record: usize) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    if !dc.is(record, &WORK_PLANE) {
        return None;
    }
    let bytes = dc.bytes(record);
    let mut r = Reader::at(bytes, bytes.len().checked_sub(72)?);
    let mut v = [[0.0; 3]; 3];
    for p in &mut v {
        for x in p.iter_mut() {
            *x = r.f64().ok()?;
        }
    }
    v.iter()
        .flatten()
        .all(|x| x.is_finite())
        .then_some((v[0], v[1], v[2]))
}

/// A work plane as the dump's construction plane reference: an origin
/// plane by its name, an imported work plane by its item, else its
/// geometry.
pub fn plane_reference(cx: &Context, record: usize, items: &HashMap<usize, i64>) -> Option<Value> {
    let (origin, x, y) = plane(cx.dc, record)?;
    let normal = unit_div(cross(x, y))?;
    let on_origin = origin.iter().all(|v| v.abs() < 1e-9);
    let axis = |i: usize| (normal[i].abs() - 1.0).abs() < 1e-9;
    if on_origin
        && let Some(name) = [(2, "XY"), (1, "XZ"), (0, "YZ")]
            .into_iter()
            .find(|&(i, _)| axis(i))
            .map(|(_, n)| n)
    {
        return Some(json!({"kind": "construction_plane", "origin": name, "timeline_index": null}));
    }
    let geometry = json!({"type": "Plane", "origin": origin, "normal": normal, "uDirection": x});
    Some(json!({"kind": "construction_plane", "origin": null,
                "timeline_index": items.get(&record), "geometry": geometry}))
}

/// An offset plane's definition (`c0d8280d…`): the header, an i32, the
/// plane, the plane it is offset from and the offset (a parameter)
/// *(seen)*.
pub const PLANE_OFFSET: [u8; 16] = type_id("c0d8280dd211c82b60008db7b035c3b0");

/// The plane a work plane is offset from, and the offset.
pub fn plane_offset(dc: &Definitions, record: usize) -> Option<(usize, usize)> {
    dc.of_type(&PLANE_OFFSET).find_map(|d| {
        let mut r = dc.body(d);
        r.i32().ok()?;
        let plane = r.reference().ok()??;
        let base = r.reference().ok()??;
        let offset = r.reference().ok()??;
        (plane == record && dc.is(base, &WORK_PLANE) && dc.is(offset, &crate::params::PARAMETER))
            .then_some((base, offset))
    })
}

/// A mid plane's definition (`560a6ccb…`: the header, an i32, the plane
/// and the two planes it lies midway between) *(seen)*.
pub const PLANE_MID: [u8; 16] = type_id("560a6ccba54b56ceec60569ccfa621b0");
/// A plane at an angle (`8af4e674…`: the header, an i32, the plane, the
/// work axis it turns about, the plane it is at an angle to, the angle (a
/// parameter), then data not decoded) *(seen)*.
pub const PLANE_ANGLE: [u8; 16] = type_id("8af4e674d2117f3160008db7b035c3b0");

/// A plane through three work points (`8a924209…`: the header, an i32, the
/// plane and the three points) *(seen)*.
pub const PLANE_THREE_POINTS: [u8; 16] = type_id("8a924209d211042860008cb7b035c3b0");
/// A plane through two work axes (`5abeff8a…`: the header, an i32, the
/// plane and the two axes) *(seen)*.
pub const PLANE_TWO_AXES: [u8; 16] = type_id("5abeff8ad211e92b60008db7b035c3b0");
/// A plane of a work point and a work axis (`62b73858…`: the header, an
/// i32, the plane, the point and the axis): through the axis and the point,
/// or through the point normal to the axis (its geometry tells) *(seen)*.
pub const PLANE_POINT_AXIS: [u8; 16] = type_id("62b73858d2116e3160008db7b035c3b0");
/// A work point (`3edf52ce…`): after the header, the prefix and 12 bytes
/// (up to major 18; 16 from major 24) its position (three f64, model
/// coordinates, cm) and two lists, empty *(seen)*.
pub const WORK_POINT: [u8; 16] = type_id("3edf52ced011d0d20008ccbc0663dc09");

/// A work point's position (cm).
pub fn work_point(dc: &Definitions, record: usize) -> Option<[f64; 3]> {
    if !dc.is(record, &WORK_POINT) {
        return None;
    }
    // Its position is followed by two lists, empty in every work point
    // seen (12 bytes before it up to major 18, 16 from 24).
    let bytes = dc.bytes(record);
    let n = bytes.len().checked_sub(40)?;
    let empty = [2, 0, 0, 0x30, 0, 0, 0, 0];
    if bytes[n + 24..n + 32] != empty || bytes[n + 32..] != empty {
        return None;
    }
    let mut r = Reader::at(bytes, n);
    let p = [r.f64().ok()?, r.f64().ok()?, r.f64().ok()?];
    // Within 10 km: other bytes read as a position are not.
    p.iter().all(|x| x.abs() < 1e6).then_some(p)
}

/// A work point as the dump's construction point reference: the origin
/// by its name, else its position (cm).
fn point_entity(dc: &Definitions, record: usize) -> Option<Value> {
    let p = work_point(dc, record)?;
    Some(if p.iter().all(|v| v.abs() < 1e-12) {
        json!({"kind": "construction_point", "origin": "Origin", "timeline_index": null})
    } else {
        json!({"kind": "construction_point", "origin": null, "timeline_index": null,
               "geometry": {"type": "Point3D", "origin": p}})
    })
}

/// The references after the plane in a definition of `record` of type
/// `t` (the header, an i32, the plane, then `n` references).
fn plane_definition(dc: &Definitions, record: usize, t: &[u8; 16], n: usize) -> Option<Vec<usize>> {
    dc.of_type(t).find_map(|d| {
        let mut r = dc.body(d);
        r.i32().ok()?;
        if r.reference().ok()?? != record {
            return None;
        }
        (0..n).map(|_| r.reference().ok().flatten()).collect()
    })
}

/// A work axis as the dump's construction axis reference: an origin axis
/// by its name, else its geometry (cm).
fn axis_entity(dc: &Definitions, record: usize) -> Option<Value> {
    let (p, v) = axis(dc, record)?;
    let along = p[0] * v[0] + p[1] * v[1] + p[2] * v[2];
    let through_origin = (0..3).all(|i| (p[i] - along * v[i]).abs() < 1e-9);
    let origin = [(0, "X"), (1, "Y"), (2, "Z")]
        .into_iter()
        .find(|&(i, _)| (v[i].abs() - 1.0).abs() < 1e-9)
        .map(|(_, n)| n);
    Some(match origin {
        Some(name) if through_origin => {
            json!({"kind": "construction_axis", "origin": name, "timeline_index": null})
        }
        _ => json!({"kind": "construction_axis", "origin": null, "timeline_index": null,
                    "geometry": {"type": "Line3D", "origin": p, "direction": v}}),
    })
}

/// A work plane item: offset from another plane where the file says so
/// (`ConstructionPlaneOffsetDefinition`), midway between two
/// (`ConstructionPlaneMidplaneDefinition`: `planarEntityOne` and `Two`) or
/// at an angle to one about a work axis
/// (`ConstructionPlaneAtAngleDefinition`: `linearEntity`, `planarEntity`,
/// `angle`), else fixed where it is; its geometry either way.
pub fn work_plane(
    cx: &Context,
    record: usize,
    items: &HashMap<usize, i64>,
) -> Result<Translated, String> {
    let (origin, x, y) = plane(cx.dc, record).ok_or("its geometry was not read")?;
    let normal = unit_div(cross(x, y)).ok_or("its axes are parallel")?;
    let mut t = Translated {
        detail: json!({"geometry": {"type": "Plane", "origin": origin, "normal": normal,
                                    "uDirection": x}}),
        ..Translated::default()
    };
    if let Some((base, offset)) = plane_offset(cx.dc, record)
        && let Some(base) = plane_reference(cx, base, items)
        && let Some(offset) = cx.parameter(Some(offset), &mut t.parameters)
    {
        t.detail["definition"] = json!({"_type": "ConstructionPlaneOffsetDefinition",
            "planarEntity": base, "offset": offset});
    } else if let Some(refs) = plane_definition(cx.dc, record, &PLANE_MID, 2)
        && let (Some(a), Some(b)) = (
            plane_reference(cx, refs[0], items),
            plane_reference(cx, refs[1], items),
        )
    {
        t.detail["definition"] = json!({"_type": "ConstructionPlaneMidplaneDefinition",
            "planarEntityOne": a, "planarEntityTwo": b});
    } else if let Some(refs) = plane_definition(cx.dc, record, &PLANE_ANGLE, 3)
        && let Some(line) = axis_entity(cx.dc, refs[0])
        && let Some(base) = plane_reference(cx, refs[1], items)
        && let Some(angle) = cx.parameter(Some(refs[2]), &mut t.parameters)
    {
        t.detail["definition"] = json!({"_type": "ConstructionPlaneAtAngleDefinition",
            "linearEntity": line, "planarEntity": base, "angle": angle});
    } else if let Some(refs) = plane_definition(cx.dc, record, &PLANE_THREE_POINTS, 3)
        && let Some(points) = refs
            .iter()
            .map(|&p| point_entity(cx.dc, p))
            .collect::<Option<Vec<Value>>>()
    {
        t.detail["definition"] = json!({"_type": "ConstructionPlaneThreePointsDefinition",
            "pointEntityOne": points[0], "pointEntityTwo": points[1],
            "pointEntityThree": points[2]});
    } else if let Some(refs) = plane_definition(cx.dc, record, &PLANE_TWO_AXES, 2)
        && let (Some(a), Some(b)) = (axis_entity(cx.dc, refs[0]), axis_entity(cx.dc, refs[1]))
    {
        t.detail["definition"] = json!({"_type": "ConstructionPlaneTwoEdgesDefinition",
            "linearEntityOne": a, "linearEntityTwo": b});
    } else if let Some(refs) = plane_definition(cx.dc, record, &PLANE_POINT_AXIS, 2)
        && let (Some(point), Some(line), Some((_, v))) = (
            point_entity(cx.dc, refs[0]),
            axis_entity(cx.dc, refs[1]),
            axis(cx.dc, refs[1]),
        )
    {
        // Through the axis, or normal to it.
        let along = (normal[0] * v[0] + normal[1] * v[1] + normal[2] * v[2]).abs();
        let kind = if along < 1e-9 {
            "ConstructionPlaneLineAndPointDefinition"
        } else {
            "ConstructionPlaneNormalToLineDefinition"
        };
        t.detail["definition"] = json!({"_type": kind, "linearEntity": line, "pointEntity": point});
    } else if let Some(base) = [PLANE_PARALLEL_POINT, PLANE_PARALLEL_GEOMETRY]
        .iter()
        .filter_map(|ty| plane_definition(cx.dc, record, ty, 2))
        .find_map(|refs| refs.into_iter().find(|&r| cx.dc.is(r, &WORK_PLANE)))
        && let Some((reference, offset)) = parallel_offset(cx, base, items, origin, normal)
    {
        // Parallel to a plane through a point: offset from that plane to
        // where the point puts it (the point fixed where it is, as work
        // points are).
        t.detail["definition"] = json!({"_type": "ConstructionPlaneOffsetDefinition",
            "planarEntity": reference, "offset": {"kind": "parameter", "value": offset}});
    }
    Ok(t)
}

/// A plane parallel to a work plane through a work point (`63b73858…`:
/// the header, an i32, the plane, the point and the plane it is parallel
/// to) *(seen: the plane's origin is the point)*.
pub const PLANE_PARALLEL_POINT: [u8; 16] = type_id("63b73858d2116e3160008db7b035c3b0");
/// A plane parallel to a work plane through a point of the model's
/// geometry (`eea9eab3…`: the header, an i32, the plane, the plane it is
/// parallel to, a reference to the model's geometry `4a068a52…` (an edge
/// with its curve, not decoded), then two f64) *(seen)*.
pub const PLANE_PARALLEL_GEOMETRY: [u8; 16] = type_id("eea9eab3d211dd3260008db7b035c3b0");

/// The base plane's reference and the offset (cm) along its normal (an
/// origin plane's own: +z for XY, +y for XZ, +x for YZ) that puts a plane
/// parallel to it at `origin`; None when the planes are not parallel.
fn parallel_offset(
    cx: &Context,
    base: usize,
    items: &HashMap<usize, i64>,
    origin: [f64; 3],
    normal: [f64; 3],
) -> Option<(Value, f64)> {
    let (o, x, y) = plane(cx.dc, base)?;
    let n = unit_div(cross(x, y))?;
    let c = cross(n, normal);
    if c.iter().map(|v| v * v).sum::<f64>().sqrt() > 1e-9 {
        return None;
    }
    let reference = plane_reference(cx, base, items)?;
    let n = match reference["origin"].as_str() {
        Some("XY") => [0.0, 0.0, 1.0],
        Some("XZ") => [0.0, 1.0, 0.0],
        Some("YZ") => [1.0, 0.0, 0.0],
        _ => n,
    };
    let d: f64 = (0..3).map(|i| (origin[i] - o[i]) * n[i]).sum();
    Some((reference, d))
}

/// The features a pattern or mirror copies and its properties: the record
/// is a feature's (the header, i32, u32, a reference list) followed by a
/// u32, the list of the copied features, and its properties as
/// references at no fixed offsets *(seen)*.
fn copies(cx: &Context, record: usize) -> Result<(Vec<usize>, Vec<usize>), String> {
    let mut r = cx.dc.body(record);
    let inputs = (|| -> dc::Result<Vec<usize>> {
        r.i32()?;
        r.u32()?;
        r.list()?;
        r.u32()?;
        r.references()
    })()
    .map_err(|e| format!("pattern {record}: {e}"))?;
    let bytes = cx.dc.bytes(record);
    let mut props = Vec::new();
    let mut at = r.pos;
    while at + 4 <= bytes.len() {
        let v = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        match dc::reference(v) {
            Some(p) if v & 0x8000_0000 != 0 && p < cx.dc.len() => {
                props.push(p);
                at += 4;
            }
            _ => at += 1,
        }
    }
    Ok((inputs, props))
}

/// Feature references for the copied features that are on the timeline,
/// in the timeline's order (the file lists them in the order they were
/// picked).
fn inputs(items: &HashMap<usize, i64>, records: &[usize]) -> Result<Vec<Value>, String> {
    let mut indices = records
        .iter()
        .map(|r| {
            items
                .get(r)
                .copied()
                .ok_or_else(|| format!("its input (record {r}) is not on the timeline"))
        })
        .collect::<Result<Vec<i64>, String>>()?;
    indices.sort_unstable();
    Ok(indices
        .into_iter()
        .map(|i| json!({"kind": "feature", "timeline_index": i}))
        .collect())
}

/// A rectangular pattern: the copied features; among its properties the
/// counts (integer parameters), the spacings and the two directions
/// (`7b4544a2…`: u32, a flip (boolean), a reference, u32, u16, u32, then
/// a start point, a vector and an end point, f64 each) in that order, then
/// four booleans per direction, the last its symmetric setting
/// ([`symmetric_settings`]).
pub fn rectangular_pattern(
    cx: &Context,
    record: usize,
    items: &HashMap<usize, i64>,
) -> Result<Translated, String> {
    let (copied, props) = copies(cx, record)?;
    let mut t = Translated::default();
    // The compute option is not decoded (a record `5a4a6899…` among the
    // properties holds zeros in both patterns of the test file that has
    // two): the import tries the copies moved, then rebuilt (mitcad#2830).
    let mut d = json!({"inputEntities": inputs(items, &copied)?,
                       "patternEntityType": "FeaturesPatternType",
                       "_ipt_compute": "undecoded"});
    let symmetric = symmetric_settings(cx, &props);
    match &symmetric {
        Some(settings) => {
            for (key, &setting) in ["isSymmetricInDirectionOne", "isSymmetricInDirectionTwo"]
                .into_iter()
                .zip(settings)
            {
                d[key] = json!(cx.boolean(Some(setting)) == Some(true));
            }
        }
        // Booleans in a layout not seen: the import tries the directions
        // reversed and symmetric (mitcad#6020).
        None => {
            d["_ipt_sense"] = json!("undecoded");
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                eprintln!(
                    "import: ipt decoder: pattern {record}: its symmetric settings were not read"
                );
            }
        }
    }
    let symmetric = symmetric.unwrap_or_default();
    let traced: Vec<Option<usize>> = props.iter().copied().map(Some).collect();
    trace_slots(cx, "pattern", record, &traced);
    let counts: Vec<usize> = props
        .iter()
        .copied()
        .filter(|&p| cx.dc.is(p, &crate::params::INTEGER))
        .filter(|&p| {
            cx.params
                .by_record(p)
                .is_some_and(|q| !q.name.starts_with("RDx"))
        })
        .collect();
    let spacings: Vec<usize> = props
        .iter()
        .copied()
        .filter(|&p| cx.dc.is(p, &crate::params::PARAMETER))
        .collect();
    let directions: Vec<usize> = props
        .iter()
        .copied()
        .filter(|&p| cx.dc.is(p, &PATTERN_DIRECTION))
        .collect();
    if directions.is_empty()
        && let Some(read) = other_directions(cx, &props, &counts, &spacings, &symmetric)
    {
        let directions = read.len();
        for (k, v) in read.into_iter().enumerate() {
            let (quantity, distance, vector) = [
                ("quantityOne", "distanceOne", "directionOne"),
                ("quantityTwo", "distanceTwo", "directionTwo"),
            ][k];
            d[quantity] = cx
                .parameter(Some(counts[k]), &mut t.parameters)
                .ok_or("a count")?;
            d[distance] = cx
                .parameter(Some(spacings[k]), &mut t.parameters)
                .ok_or("a spacing")?;
            d[vector] = json!(v);
        }
        let count = |k: usize| {
            cx.params
                .by_record(counts[k])
                .map(|p| p.value.round() as u64)
        };
        let (one, two) = (
            count(0).ok_or("a count")?,
            if directions > 1 {
                count(1).ok_or("a count")?
            } else {
                1
            },
        );
        match props
            .iter()
            .find(|&&p| cx.dc.is(p, &PATTERN_SKIPPED))
            .map(|&p| skipped_elements(cx, p, one, two))
        {
            // (Which element is the original of a symmetric direction, and
            // so how the others are numbered, is not known: none seen.)
            Some(Some(ids))
                if ids.is_empty()
                    || symmetric
                        .iter()
                        .all(|&s| cx.boolean(Some(s)) == Some(false)) =>
            {
                d["suppressedElementsIds"] = json!(ids);
            }
            Some(_) => t
                .notes
                .push("its skipped elements were not read".to_owned()),
            None => {}
        }
        t.detail = d;
        return Ok(t);
    }
    for (k, (quantity, distance, vector)) in [
        ("quantityOne", "distanceOne", "directionOne"),
        ("quantityTwo", "distanceTwo", "directionTwo"),
    ]
    .into_iter()
    .enumerate()
    {
        let (Some(&c), Some(&s), Some(&v)) = (counts.get(k), spacings.get(k), directions.get(k))
        else {
            // A direction of another record (a direction `40df52ce…`
            // whose flip is not decoded, a path `aa7b97a5…`) *(seen)*: the
            // count and spacing, the direction found with the history.
            if k == 0
                && directions.is_empty()
                && let (Some(&c), Some(&s)) = (counts.first(), spacings.first())
            {
                d[quantity] = cx.parameter(Some(c), &mut t.parameters).ok_or("a count")?;
                d[distance] = cx
                    .parameter(Some(s), &mut t.parameters)
                    .ok_or("a spacing")?;
                t.notes
                    .push("its direction is found with the history".to_owned());
                break;
            }
            if k == 0 {
                return Err("its first direction was not read".to_owned());
            }
            break;
        };
        d[quantity] = cx.parameter(Some(c), &mut t.parameters).ok_or("a count")?;
        d[distance] = cx
            .parameter(Some(s), &mut t.parameters)
            .ok_or("a spacing")?;
        d[vector] = json!(pattern_direction(cx, v).ok_or("a direction was not read")?);
    }
    t.detail = d;
    Ok(t)
}

/// The records of a rectangular pattern's symmetric settings, one per
/// direction. After its counts, spacings and directions a pattern has four
/// booleans per direction, each setting's of the first direction and then of
/// the second; the fourth setting is the symmetric one (mitcad#6193: of a
/// reported assembly's 27 patterns set in the six whose copies the history
/// shows on both sides of the original, in one of them for the second
/// direction alone, and in one more; clear in the other 20 and in the 16 of
/// the test files. The first three were clear in all). None when their
/// number is another.
fn symmetric_settings(cx: &Context, props: &[usize]) -> Option<Vec<usize>> {
    let direction = |p: usize| {
        [&PATTERN_DIRECTION, &DIRECTION, &PATTERN_PATH]
            .into_iter()
            .any(|t| cx.dc.is(p, t))
    };
    let directions = props.iter().filter(|&&p| direction(p)).count();
    let last = props.iter().rposition(|&p| direction(p))?;
    let settings: Vec<usize> = props[last + 1..]
        .iter()
        .copied()
        .filter(|&p| cx.dc.is(p, &BOOLEAN))
        .collect();
    (settings.len() == 4 * directions).then(|| settings[3 * directions..].to_vec())
}

/// The elements a rectangular pattern leaves out (`bef06e8d…`, mitcad#288).
pub const PATTERN_SKIPPED: [u8; 16] = type_id("bef06e8d354cc7aad7c88db7ea9b0ffb");

/// The elements a rectangular pattern leaves out (`bef06e8d…`: after the
/// prefix a list of kind 4: u32 0x30000004, the count, 8 bytes when not
/// empty, then per element u32 its place along the second direction and
/// u32 its place along the first, both from 1) as Mitcad's element numbers
/// (`k1 + n1 k2`, from 0) for `one` × `two` elements. None when a place is
/// outside the pattern or names the original.
fn skipped_elements(cx: &Context, record: usize, one: u64, two: u64) -> Option<Vec<u64>> {
    let mut r = cx.dc.body(record);
    r.skip(cx.dc.prefix_len()).ok()?;
    if r.u32().ok()? != 0x3000_0004 {
        return None;
    }
    let n = r.u32().ok()? as usize;
    if n == 0 {
        return Some(Vec::new());
    }
    r.skip(8).ok()?;
    // Each element takes 8 bytes: a count the record has no room for is
    // refused before anything is reserved for it (mitcad#933; a raw u32
    // count could ask for 32 GiB). Such a record ran out of bytes in the
    // loop before, so nothing that read is turned away.
    if n > r.left() / 8 {
        return None;
    }
    let mut ids = Vec::with_capacity(n);
    for _ in 0..n {
        let (second, first) = (u64::from(r.u32().ok()?), u64::from(r.u32().ok()?));
        if !(1..=one).contains(&first) || !(1..=two).contains(&second) || (first, second) == (1, 1)
        {
            return None;
        }
        ids.push(first - 1 + one * (second - 1));
    }
    ids.sort_unstable();
    Some(ids)
}

/// A path a rectangular pattern follows (`aa7b97a5…`, mitcad#288).
pub const PATTERN_PATH: [u8; 16] = type_id("aa7b97a57045795897b51396ffc5d631");

/// The directions of a rectangular pattern stored without a pattern
/// direction record (mitcad#288), in the order of its counts and spacings:
/// directions `40df52ce…` (a unit vector each), or a path `aa7b97a5…`
/// (below). None when any of the pattern's booleans but its `symmetric`
/// settings is set (which of them would reverse a direction is not known:
/// none is set in the patterns seen), when the directions and the counts do
/// not pair up, or when a path's copies leave its first line (those of a
/// symmetric path go both ways from its start).
fn other_directions(
    cx: &Context,
    props: &[usize],
    counts: &[usize],
    spacings: &[usize],
    symmetric: &[usize],
) -> Option<Vec<[f64; 3]>> {
    let set = |p: usize| cx.boolean(Some(p)) != Some(false);
    if props
        .iter()
        .any(|&p| cx.dc.is(p, &BOOLEAN) && !symmetric.contains(&p) && set(p))
    {
        return None;
    }
    let vectors: Vec<[f64; 3]> = props
        .iter()
        .filter(|&&p| cx.dc.is(p, &DIRECTION))
        .map(|&p| cx.direction(Some(p)))
        .collect::<Option<_>>()?;
    let paths: Vec<usize> = props
        .iter()
        .copied()
        .filter(|&p| cx.dc.is(p, &PATTERN_PATH))
        .collect();
    let read = match (vectors.is_empty(), paths.as_slice()) {
        (false, []) => vectors,
        (true, [path]) if !symmetric.iter().any(|&s| set(s)) => {
            let value = |r: usize| cx.params.by_record(r).map(|p| p.value);
            let reach = (value(*counts.first()?)?.round() - 1.0) * value(*spacings.first()?)?;
            vec![path_direction(cx, *path, reach)?]
        }
        _ => return None,
    };
    (!read.is_empty()
        && read.len() <= 2
        && counts.len() >= read.len()
        && spacings.len() >= read.len())
    .then_some(read)
}

/// The direction of a pattern along a path (`aa7b97a5…`: u32 -1, a boolean,
/// the start point, u32 n, then n segments, each u16, u32 23 (a line), its
/// start point and its vector (cm), then the end point, a byte and the
/// selected edge's item) *(seen: one pattern of a major-16 part, a closed
/// loop of four lines; later majors are read after their prefix, not
/// seen)*: the first line's direction from the start, reversed when the
/// boolean is set, where the copies (`reach` cm from the original) stay on
/// that line.
fn path_direction(cx: &Context, record: usize, reach: f64) -> Option<[f64; 3]> {
    let mut r = cx.dc.body(record);
    r.skip(cx.dc.prefix_len()).ok()?;
    if r.u32().ok()? != u32::MAX {
        return None;
    }
    let flip = cx.boolean(r.reference().ok()?)?;
    r.reference().ok()?;
    if r.u32().ok()? == 0 {
        return None;
    }
    r.u16().ok()?;
    if r.u32().ok()? != 23 {
        return None;
    }
    r.skip(24).ok()?;
    let v = [r.f64().ok()?, r.f64().ok()?, r.f64().ok()?];
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !(reach >= 0.0 && reach <= length + 1e-9) {
        return None;
    }
    let v = unit_div(v)?;
    Some(if flip { v.map(|x| -x) } else { v })
}

/// A pattern direction's vector, reversed when flipped.
fn pattern_direction(cx: &Context, record: usize) -> Option<[f64; 3]> {
    let mut r = cx.dc.body(record);
    r.u32().ok()?;
    let flip = cx.boolean(r.reference().ok()?);
    r.reference().ok()?;
    r.skip(4 + 2 + 4 + 24).ok()?;
    let v = [r.f64().ok()?, r.f64().ok()?, r.f64().ok()?];
    let v = unit_div(v)?;
    Some(if flip == Some(true) { v.map(|x| -x) } else { v })
}

/// The enumeration after a circular pattern's axis (`2ee62b8b…`: 2 or 3,
/// not decoded) *(seen)*.
pub const CIRCULAR_SETTING: [u8; 16] = type_id("2ee62b8bd211dcdb6000a6abc8433cb0");

/// Whether a circular pattern turns against its axis: the boolean right
/// after its axis and the enumeration that follows it (mitcad#6193: in this
/// order in the 83 patterns seen, set only in the one whose copy the history
/// shows on the other side). None for another order.
fn against_axis(cx: &Context, props: &[usize]) -> Option<bool> {
    let at = props.iter().position(|&p| cx.dc.is(p, &WORK_AXIS))?;
    let (&setting, &sense) = (props.get(at + 1)?, props.get(at + 2)?);
    if !cx.dc.is(setting, &CIRCULAR_SETTING) {
        return None;
    }
    cx.boolean(Some(sense))
}

/// A circular pattern: the copied features; among its properties the
/// count (an integer parameter), the angle, the axis (a work axis: its
/// last 48 bytes before a byte are a point and a direction) and whether it
/// turns against it *(seen)*. The dump's axis points the way the copies
/// turn.
pub fn circular_pattern(
    cx: &Context,
    record: usize,
    items: &HashMap<usize, i64>,
) -> Result<Translated, String> {
    let (copied, props) = copies(cx, record)?;
    let mut t = Translated::default();
    let count = props
        .iter()
        .copied()
        .find(|&p| {
            cx.dc.is(p, &crate::params::INTEGER)
                && cx
                    .params
                    .by_record(p)
                    .is_some_and(|q| !q.name.starts_with("RDx"))
        })
        .ok_or("its count was not read")?;
    let angle = props
        .iter()
        .copied()
        .find(|&p| cx.dc.is(p, &crate::params::PARAMETER))
        .ok_or("its angle was not read")?;
    let axis = props
        .iter()
        .copied()
        .find(|&p| cx.dc.is(p, &WORK_AXIS))
        .and_then(|a| axis(cx.dc, a));
    // How the angle places the copies is not decoded (mitcad#6011): the
    // angle the copies fill (the first copy to the last, a full turn
    // spacing them evenly) or the angle between one copy and the next.
    // Turned parts of the reported assembly of mitcad#4325 place four
    // copies a quarter turn apart around the whole part with an angle of
    // a quarter turn; the import tries the angle as the whole first, then
    // as the step, and the history tells.
    let mut d = json!({"inputEntities": inputs(items, &copied)?,
        "patternEntityType": "FeaturesPatternType",
        "quantity": cx.parameter(Some(count), &mut t.parameters),
        "totalAngle": cx.parameter(Some(angle), &mut t.parameters),
        "_ipt_placement": "undecoded"});
    match axis {
        Some((p, v)) => {
            let against = against_axis(cx, &props);
            if against.is_none() {
                t.notes.push("its sense was not read".to_owned());
            }
            let v = if against == Some(true) {
                v.map(|x| -x)
            } else {
                v
            };
            d["axis"] = json!({"kind": "construction_axis", "origin": null, "timeline_index": null,
                "geometry": {"type": "InfiniteLine3D", "origin": p, "direction": v}});
        }
        None => t.notes.push("its axis was not read".to_owned()),
    }
    t.detail = d;
    Ok(t)
}

/// A mirror: the copied features and its plane (a work plane among its
/// properties).
pub fn mirror(
    cx: &Context,
    record: usize,
    items: &HashMap<usize, i64>,
) -> Result<Translated, String> {
    let (copied, props) = copies(cx, record)?;
    let plane = props
        .iter()
        .copied()
        .find(|&p| cx.dc.is(p, &WORK_PLANE))
        .and_then(|p| plane_reference(cx, p, items));
    let mut t = Translated::default();
    // The images of fillets among the copied features round only the edges
    // they have by their names (mitcad#3108: a boss rounded where it meets
    // one side wall, mirrored onto the opposite wall, has no rounding
    // there in the file); the import tries that first.
    let mut d = json!({"inputEntities": inputs(items, &copied)?,
                       "patternEntityType": "FeaturesPatternType",
                       "_ipt_edges_by_name": true});
    match plane {
        Some(p) => d["mirrorPlane"] = p,
        None => t.notes.push("its plane was not read".to_owned()),
    }
    t.detail = d;
    Ok(t)
}

/// A thread's ends (`9984474c…`, slot 10 of a thread).
pub const THREAD_ENDS: [u8; 16] = type_id("9984474cf54708717e794c81ae021d41");
/// A thread's size (`1f7e08a4…`): its context is the thread feature.
pub const THREAD_SIZE: [u8; 16] = type_id("1f7e08a4d4115f956000c6a4cae1fbb0");

/// A thread's size from its record (`1f7e08a4…`, the thread feature its
/// header's context): after the header a reference, then texts: the
/// nominal size, the designation (`M3x0.5`), the thread type (`ISO Metric
/// profile`), an empty text, a u32, four empty texts and the class (`6g`,
/// `6H`), then the limits of its diameters and its pitch as texts in the
/// saving machine's number format *(seen)*.
fn thread_size(dc: &Definitions, feature: usize) -> Option<(String, String, String)> {
    thread_record(dc, feature).map(|s| (s.designation, s.kind, s.class))
}

/// A thread size record's texts ([`thread_size`]), with the numbers after
/// its class (its diameters' limits and its pitch, in the thread table's
/// unit: millimetres for metric threads, inches for inch ones).
struct ThreadSize {
    designation: String,
    kind: String,
    class: String,
    numbers: Vec<f64>,
}

/// The texts after a thread size's class that are read at most.
const THREAD_NUMBERS: usize = 16;

fn thread_record(dc: &Definitions, feature: usize) -> Option<ThreadSize> {
    let record = dc
        .of_type(&THREAD_SIZE)
        .find(|&r| dc.header(r).is_some_and(|h| h.context == Some(feature)))?;
    let mut r = dc.body(record);
    r.u32().ok()?;
    r.text().ok()?;
    let designation = r.text().ok()?;
    let kind = r.text().ok()?;
    r.text().ok()?;
    r.u32().ok()?;
    for _ in 0..4 {
        r.text().ok()?;
    }
    let class = r.text().ok()?;
    // The numbers as the saving machine wrote them: a decimal comma is
    // a decimal point.
    let mut numbers = Vec::new();
    for _ in 0..THREAD_NUMBERS {
        let Ok(text) = r.text() else { break };
        if let Ok(v) = text.trim().replace(',', ".").parse::<f64>()
            && v.is_finite()
        {
            numbers.push(v);
        }
    }
    (!designation.is_empty()).then_some(ThreadSize {
        designation,
        kind,
        class,
        numbers,
    })
}

/// A record's slots as one trace line (`MITCAD_IMPORT_TRACE`): each
/// slot's number, the first four bytes of its record's type, and the value
/// of a boolean, an enumeration or a parameter (mitcad#6020: the slots of
/// holes and patterns that are not decoded, for the bundle check's log).
fn trace_slots(cx: &Context, what: &str, record: usize, slots: &[Option<usize>]) {
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
        return;
    }
    let mut line = String::new();
    for (i, s) in slots.iter().enumerate() {
        let Some(s) = *s else { continue };
        let kind = cx
            .dc
            .type_of(s)
            .map(|t| dc::type_text(t)[..8].to_owned())
            .unwrap_or_default();
        let value = if let Some(b) = cx.boolean(Some(s)) {
            format!(" = {b}")
        } else if let Some(p) = cx.params.by_record(s) {
            format!(" = {} {}", p.name, p.value)
        } else if let Some(t) = cx.dc.type_of(s).copied()
            && cx.dc.bytes(s).len() <= 24
            && let Some(e) = cx.enumeration(Some(s), &t)
        {
            format!(" = #{e}")
        } else {
            String::new()
        };
        line.push_str(&format!(" {i}:{kind}{value}"));
    }
    eprintln!("import: ipt decoder: {what} {record}:{line}");
}

/// A thread: slots 0 its faces (named by the file's topological names, not
/// decoded), 1 full length (a boolean), 3 the length and 4 the offset of a
/// thread that is not, 6 modelled (a boolean) and 10 its ends
/// (`9984474c…`: after the prefix two points, cm, on its cylinder's
/// surface or axis, where the thread starts and where it ends) *(seen)*;
/// its size in a record of its own ([`thread_size`]). The face is the
/// cylinder through both points, which the import looks for.
pub fn thread(cx: &Context, record: usize) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let ends = slot(10)
        .filter(|&r| cx.dc.is(r, &THREAD_ENDS))
        .and_then(|r| {
            let mut rd = cx.dc.fields(r);
            let mut p = [[0.0; 3]; 2];
            for q in &mut p {
                for x in q.iter_mut() {
                    *x = rd.f64().ok()?;
                }
            }
            p.iter().flatten().all(|x| x.is_finite()).then_some(p)
        })
        .ok_or("its ends were not read")?;
    let along = [
        ends[1][0] - ends[0][0],
        ends[1][1] - ends[0][1],
        ends[1][2] - ends[0][2],
    ];
    let axis = unit_div(along).ok_or("its ends are one point")?;
    let (designation, kind, class) = thread_size(cx.dc, record).ok_or("its size was not read")?;
    let full = cx.boolean(slot(1)).ok_or("its extent was not read")?;
    let mut d = json!({
        "inputCylindricalFaces": [{"kind": "face", "geometry": {"type": "Cylinder", "axis": axis},
                                   "start_point": ends[0], "end_point": ends[1]}],
        "threadInfo": {"threadType": kind, "threadDesignation": designation,
                       "threadClass": class},
        "isModeled": cx.boolean(slot(6)) == Some(true),
        "isFullLength": full,
        // It starts at its first end: the low end along the face's axis
        // given above.
        "threadLocation": "LowEndThreadLocation",
    });
    if !full {
        d["threadLength"] = cx
            .parameter(slot(3), &mut t.parameters)
            .ok_or("its length was not read")?;
        if let Some(offset) = cx.parameter(slot(4), &mut t.parameters) {
            d["threadOffset"] = offset;
        }
    }
    t.detail = d;
    Ok(t)
}

/// A work axis: its last 48 bytes before a byte are a point and a
/// direction (model coordinates, cm).
pub fn axis(dc: &Definitions, record: usize) -> Option<([f64; 3], [f64; 3])> {
    if !dc.is(record, &WORK_AXIS) {
        return None;
    }
    let bytes = dc.bytes(record);
    let mut r = Reader::at(bytes, bytes.len().checked_sub(49)?);
    let p = [r.f64().ok()?, r.f64().ok()?, r.f64().ok()?];
    let v = unit_div([r.f64().ok()?, r.f64().ok()?, r.f64().ok()?])?;
    p.iter().all(|x| x.is_finite()).then_some((p, v))
}

/// The dump id of a line of a sketch that lies on the axis through `p`
/// along `v` (model coordinates, cm), and the line's direction from its
/// start to its end.
fn sketch_line_on(
    cx: &Context,
    sketch: usize,
    p: [f64; 3],
    v: [f64; 3],
) -> Option<(String, [f64; 3])> {
    let ids = cx.sketch_ids.get(&sketch)?;
    let m = crate::sketch::sketch_matrix(cx.dc, sketch).ok()?;
    let model = |q: [f64; 2]| {
        let at = |r: usize| m[r][0] * q[0] + m[r][1] * q[1] + m[r][3];
        [at(0), at(1), at(2)]
    };
    let off_axis = |q: [f64; 3]| {
        let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let c = cross(d, v);
        (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
    };
    let mut lines: Vec<(&usize, &String)> = ids
        .iter()
        .filter(|(r, _)| cx.dc.is(**r, &crate::sketch::LINE))
        .collect();
    lines.sort();
    lines.into_iter().find_map(|(&r, id)| {
        let mut rd = cx.dc.fields(r);
        rd.skip(8).ok()?;
        let ends = rd.references().ok()?;
        let a = model(crate::sketch::point(cx.dc, *ends.first()?)?);
        let b = model(crate::sketch::point(cx.dc, *ends.get(1)?)?);
        (off_axis(a) < 1e-6 && off_axis(b) < 1e-6)
            .then(|| (id.clone(), [b[0] - a[0], b[1] - a[1], b[2] - a[2]]))
    })
}

/// A revolution: slots 0 operation, 1 profiles, 2 axis (a work axis), 3
/// extent (1 an angle, 3 a full turn *(verified)*), 4 the angle, 5 its
/// direction (an enumeration `c26aa0c7…`, not decoded) *(seen)*. An axis along an origin axis
/// is named so; another is left to the import, which tries the sketch's
/// lines.
pub fn revolve(
    cx: &Context,
    record: usize,
    sketch: Option<(i64, String)>,
    sketch_record: Option<usize>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let operation = match cx.enumeration(slot(0), &ENUM_OPERATION) {
        Some(1) => "NewBodyFeatureOperation",
        Some(2) => "CutFeatureOperation",
        Some(3) => "JoinFeatureOperation",
        Some(4) => "IntersectFeatureOperation",
        other => return Err(format!("operation {other:?} is not known")),
    };
    let mut d = json!({"operation": operation, "isSolid": true});
    participants(cx, &slots, operation, &mut d);
    match cx.enumeration(slot(3), &ENUM_EXTENT) {
        // 1 an angle.
        Some(1) => {
            let angle = cx
                .parameter(slot(4), &mut t.parameters)
                .ok_or("its angle was not read")?;
            d["extentDefinition"] = json!({"_type": "AngleExtentDefinition", "angle": angle});
        }
        // 3 a full turn: the angle parameter keeps a value the extent does
        // not use (0, or the 90° it was made with).
        Some(3) => {
            d["extentDefinition"] = json!({"_type": "AngleExtentDefinition",
                "angle": {"kind": "parameter", "value": std::f64::consts::TAU, "unit": "rad"}});
        }
        other => return Err(format!("revolution extent {other:?} is not known")),
    }
    if let Some((index, name)) = &sketch {
        d["profile"] = json!(profiles(cx, slot(1), *index, name, sketch_record));
    }
    if let Some(a) = slot(2) {
        match axis_reference(cx, a, sketch.as_ref(), sketch_record) {
            Some(a) => d["axis"] = a,
            None => t
                .notes
                .push("its axis is found among the sketch's lines".to_owned()),
        }
    }
    t.detail = d;
    Ok(t)
}

/// A work axis as the dump's reference: a line of the sketch on it, else
/// an origin axis it lies on, else its geometry (cm).
fn axis_reference(
    cx: &Context,
    record: usize,
    sketch: Option<&(i64, String)>,
    sketch_record: Option<usize>,
) -> Option<Value> {
    axis_reference_along(cx, record, sketch, sketch_record).map(|(a, _)| a)
}

/// [`axis_reference`], and whether the reference runs against the work
/// axis' stored direction (a line from its start to its end, an origin
/// axis along +X, +Y or +Z).
fn axis_reference_along(
    cx: &Context,
    record: usize,
    sketch: Option<&(i64, String)>,
    sketch_record: Option<usize>,
) -> Option<(Value, bool)> {
    let (p, v) = axis(cx.dc, record)?;
    let against = |d: [f64; 3]| d[0] * v[0] + d[1] * v[1] + d[2] * v[2] < 0.0;
    let through_origin = {
        // The axis passes through the origin: p minus its part along v
        // is zero.
        let along = p[0] * v[0] + p[1] * v[1] + p[2] * v[2];
        (0..3).all(|i| (p[i] - along * v[i]).abs() < 1e-9)
    };
    let origin = [(0, "X"), (1, "Y"), (2, "Z")]
        .into_iter()
        .find(|&(i, _)| (v[i].abs() - 1.0).abs() < 1e-9);
    let line = sketch.zip(sketch_record).and_then(|((index, _), s)| {
        let (id, d) = sketch_line_on(cx, s, p, v)?;
        Some((
            json!({"kind": "sketch_entity", "objectType": "SketchLine",
                "sketch_timeline_index": index, "id": id}),
            against(d),
        ))
    });
    match (origin, line) {
        (_, Some(line)) => Some(line),
        (Some((i, name)), None) if through_origin => Some((
            json!({"kind": "construction_axis", "origin": name, "timeline_index": null}),
            v[i] < 0.0,
        )),
        // Another work axis (a cylinder's axis, a line of another sketch):
        // by its geometry, fixed where it is as work axes are.
        _ => Some((
            json!({"kind": "construction_axis", "origin": null, "timeline_index": null,
                   "geometry": {"type": "Line3D", "origin": p, "direction": v}}),
            false,
        )),
    }
}

/// A coil's type (`b80cb14f…`: the prefix, two u16, the second the type)
/// *(seen)*.
pub const COIL_TYPE: [u8; 16] = type_id("b80cb14fd21158d6600013a99dccefb0");

/// A coil: slots 0 operation, 1 profiles, 2 axis (a work axis), 3 against
/// the axis (a boolean), 5 its type (0 pitch and turns, 1 turns and
/// height, 2 pitch and height; 3, a spiral, not seen), 6 pitch, 7 height,
/// 8 turns, 9 taper, 10 to 15 its ends, 19 its bodies *(seen)*; the hand
/// is not decoded (the import tries both).
pub fn coil(
    cx: &Context,
    record: usize,
    sketch: Option<(i64, String)>,
    sketch_record: Option<usize>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let operation = match cx.enumeration(slot(0), &ENUM_OPERATION) {
        Some(1) => "NewBodyFeatureOperation",
        Some(2) => "CutFeatureOperation",
        Some(3) => "JoinFeatureOperation",
        Some(4) => "IntersectFeatureOperation",
        other => return Err(format!("operation {other:?} is not known")),
    };
    let kind = slot(5).filter(|&r| cx.dc.is(r, &COIL_TYPE)).and_then(|r| {
        let mut rd = cx.dc.fields(r);
        rd.skip(2).ok()?;
        rd.u16().ok()
    });
    let (kind, used): (&str, [usize; 2]) = match kind {
        Some(0) => ("PitchAndRevolutionCoilType", [6, 8]),
        Some(1) => ("RevolutionAndHeightCoilType", [8, 7]),
        Some(2) => ("PitchAndHeightCoilType", [6, 7]),
        other => return Err(format!("coil type {other:?} is not known")),
    };
    let mut d = json!({"operation": operation, "coilType": kind});
    // Its bodies (slot 19, a list `ae70680e…` *(seen)*), as an
    // extrusion's.
    participants(cx, &slots, operation, &mut d);
    for (key, i) in [
        ("pitch", 6),
        ("height", 7),
        ("revolutions", 8),
        ("angle", 9),
    ] {
        // The sizes its type uses are its parameters; the others keep
        // values the coil does not use.
        let mut scratch = Vec::new();
        let made = if used.contains(&i) || i == 9 {
            &mut t.parameters
        } else {
            &mut scratch
        };
        if let Some(p) = cx.parameter(slot(i), made) {
            d[key] = p;
        }
    }
    // Its ends (mitcad#235): a boolean (flat, else natural) and the
    // transition and flat angles, slots 10 to 12 for the start and 13 to 15
    // for the end *(seen: one coil of the older parts with a flat end; the
    // angles of a natural end keep values the coil does not use)*.
    for (key, at) in [("startEnd", 10), ("endEnd", 13)] {
        if cx.boolean(slot(at)) == Some(true) {
            let transition = cx.parameter(slot(at + 1), &mut t.parameters);
            let flat = cx.parameter(slot(at + 2), &mut t.parameters);
            if let (Some(transition), Some(flat)) = (transition, flat) {
                d[key] = json!({"transition": transition, "flat": flat});
            }
        }
    }
    if let Some((index, name)) = &sketch {
        d["profile"] = json!(profiles(cx, slot(1), *index, name, sketch_record));
    }
    match slot(2).and_then(|a| axis_reference_along(cx, a, sketch.as_ref(), sketch_record)) {
        Some((a, against)) => {
            d["axis"] = a;
            // Slot 3 turns the coil against the work axis' direction
            // *(seen: the coils of the older parts that came in, all
            // right-handed)*: the import tries that direction first.
            if let Some(reversed) = cx.boolean(slot(3)) {
                d["flip"] = json!(reversed != against);
            }
        }
        None => t
            .notes
            .push("its axis is found among the sketch's lines".to_owned()),
    }
    t.detail = d;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A skipped-elements record (`PATTERN_SKIPPED`) with the count
    /// `count`, then `data` (the 8 bytes after the count, then the
    /// elements), and the elements read from it for a 3 × 2 pattern.
    fn skipped(count: u32, data: &[u8]) -> Option<Vec<u64>> {
        let mut w = crate::testdesign::DesignWriter::new(24);
        let mut b = w.header(None);
        b.extend_from_slice(&w.prefix());
        b.extend_from_slice(&0x3000_0004u32.to_le_bytes());
        b.extend_from_slice(&count.to_le_bytes());
        b.extend_from_slice(data);
        let record = w.push(PATTERN_SKIPPED, b);
        let dc = Definitions::from_records(24, &w.records);
        let (params, sketches, sketch_ids) =
            (Parameters::default(), HashMap::new(), HashMap::new());
        let profiles = std::cell::RefCell::new(crate::profile::Profiles::default());
        let bodies = Producers::default();
        let cx = Context {
            dc: &dc,
            params: &params,
            sketches: &sketches,
            profiles: &profiles,
            sketch_ids: &sketch_ids,
            bodies: &bodies,
        };
        skipped_elements(&cx, record, 3, 2)
    }

    /// mitcad#933: a count the record has no room for is refused before
    /// anything is reserved for it; a sound record still reads.
    #[test]
    fn a_skipped_elements_count_beyond_the_record_is_refused() {
        assert_eq!(skipped(0xFFFF_FFFF, &[0; 16]), None);
        assert_eq!(skipped(2, &[0; 16]), None);
        assert_eq!(skipped(0, &[]), Some(Vec::new()));
        let mut one = vec![0; 8];
        one.extend_from_slice(&2u32.to_le_bytes());
        one.extend_from_slice(&3u32.to_le_bytes());
        assert_eq!(skipped(1, &one), Some(vec![5]));
    }
}
