// SPDX-License-Identifier: MIT
//! Ribs (`RibFeature`, mitcad#2790) as MitCad's rib (the dump's detail
//! read by `core/import-replay/src/ribs.rs`).
//!
//! The record's slots: 0 a profile selection (`91739422…` of one
//! `3b2477a4…`) whose wire is the rib's curves closed by a box on the side
//! it grows to, 1 a profile selection whose wire runs along its curves, 3
//! the thickness, 4 where the thickness lies (an extent `297d6392…` as an
//! extrusion's: 2 symmetric about the sketch plane), 6 the depth, 7 the
//! sketch's normal (a direction `40df52ce…`), 8 the bodies it joins (a
//! list `83aadad5…`), 11 an angle (0), 13 to 15 an angle and two lengths
//! not decoded, booleans 2, 5, 10 (set) and 12 not decoded *(seen: the one
//! rib of the test files, grown up to the next faces in its sketch plane,
//! its thickness symmetric about the plane, as its history state shows:
//! the wall 25.4 mm thick about the sketch plane, filling the corner
//! between the curves and the bodies)*.
//!
//! Up to the next faces where the depth has the flag of an unused
//! parameter ([`crate::params::UNUSED`]), else that depth *(not seen)*.
//! The curves are the sketch's curves that are not construction geometry
//! on the wire of slot 1 ([`rib_curves`], after the sketches are in the
//! dump), in their order along it; MitCad's rib grows to the left of its
//! chain with the sketch normal up, so it is flipped where slot 0's region
//! lies to the chain's right.

use serde_json::{Value, json};

use crate::features::{BOUNDARY_PATCH, Context, ENUM_EXTENT, TARGET_BODIES, Translated};

/// A rib: its curves (by the points of the wire along them, for
/// [`rib_curves`]), its thickness and extent, the point inside the region
/// on the side it grows to (sketch coordinates, cm) and the bodies it
/// joins.
pub fn rib(
    cx: &Context,
    record: usize,
    sketch: Option<(i64, String)>,
    sketch_record: Option<usize>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let (Some((index, _)), Some(sketch_record)) = (sketch, sketch_record) else {
        return Err("its sketch was not read".to_owned());
    };
    let m = crate::sketch::sketch_matrix(cx.dc, sketch_record)?;
    match cx.enumeration(slot(4), &ENUM_EXTENT) {
        Some(2) => {}
        Some(_) => {
            return Err(
                "a rib whose thickness lies on one side of its sketch plane: the side is not decoded"
                    .to_owned(),
            );
        }
        None => return Err("where its thickness lies was not read".to_owned()),
    }
    // Slot 7 is the sketch's normal in the rib seen; any other direction
    // is not decoded.
    let normal = [m[0][2], m[1][2], m[2][2]];
    let along = cx.direction(slot(7)).ok_or("its direction was not read")?;
    let d = mitcad_vec3::dot(along, normal);
    if (d.abs() - 1.0).abs() > 1e-6 {
        return Err("a rib whose direction is not its sketch's normal is not decoded".to_owned());
    }
    let thickness = cx
        .parameter(slot(3), &mut t.parameters)
        .ok_or("its thickness was not read")?;
    let depth_record = slot(6).ok_or("its depth was not read")?;
    let depth = cx
        .params
        .by_record(depth_record)
        .ok_or("its depth was not read")?;
    let extent = if depth.flags & crate::params::UNUSED != 0 {
        json!({"type": "to_next"})
    } else {
        let depth = cx
            .parameter(Some(depth_record), &mut t.parameters)
            .ok_or("its depth was not read")?;
        t.notes
            .push("a rib of a depth: its extent read as that depth".to_owned());
        json!({"type": "depth", "depth": depth})
    };
    // An angle that is not zero (a draft, by its place) is not decoded.
    if let Some(angle) = slot(11).and_then(|r| cx.params.by_record(r))
        && angle.value != 0.0
    {
        return Err("a rib with a draft angle is not decoded".to_owned());
    }
    // The wire along its curves (model coordinates, cm).
    let along = cx
        .list(slot(1).filter(|&r| cx.dc.is(r, &BOUNDARY_PATCH)))
        .and_then(|s| s.first().copied())
        .and_then(|s| cx.profiles.borrow_mut().loops(cx.dc, s))
        .ok_or("its curves were not read")?;
    let points: Vec<[f64; 3]> = along
        .into_iter()
        .flatten()
        .map(|p| p.map(|v| v / 10.0))
        .collect();
    // The region on the side it grows to.
    let side = cx
        .list(slot(0).filter(|&r| cx.dc.is(r, &BOUNDARY_PATCH)))
        .and_then(|s| s.first().copied())
        .and_then(|s| cx.profiles.borrow_mut().measure(cx.dc, s, &m))
        .ok_or("the side it grows to was not read")?;
    let mut detail = json!({
        "operation": "JoinFeatureOperation",
        "thickness": thickness,
        "thicknessLocation": "symmetric",
        "extent": extent,
        "_ipt_rib": {"sketch": index, "points": points, "side": side.centroid},
    });
    let bodies = cx.body_references(slot(8), &TARGET_BODIES);
    if !bodies.is_empty() {
        detail["participantBodies"] = json!(bodies);
    }
    t.detail = detail;
    Ok(t)
}

/// The ends of a sketch curve of the dump (sketch coordinates, cm): a
/// line's or an arc's; none for other curves.
fn ends(curve: &Value) -> Option<[[f64; 2]; 2]> {
    let g = &curve["geometry"];
    let xy = |v: &Value| -> Option<[f64; 2]> { Some([v[0].as_f64()?, v[1].as_f64()?]) };
    match g["type"].as_str()? {
        "Line3D" => Some([xy(&g["startPoint"])?, xy(&g["endPoint"])?]),
        "Arc3D" => {
            let c = xy(&g["center"])?;
            let r = g["radius"].as_f64()?;
            let at = |a: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
            Some([at(g["startAngle"].as_f64()?), at(g["endAngle"].as_f64()?)])
        }
        _ => None,
    }
}

/// The start and the end of a chain of curves listed in order along it
/// (sketch coordinates, cm), as MitCad's path runs it: from the end of the
/// first curve that the second one does not touch (a single curve from
/// its start).
pub fn chain_ends(curves: &[[[f64; 2]; 2]]) -> Option<([f64; 2], [f64; 2])> {
    let gap = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let near = |p: [f64; 2], c: &[[f64; 2]; 2]| gap(p, c[0]).min(gap(p, c[1]));
    match curves {
        [] => None,
        [one] => Some((one[0], one[1])),
        [first, second, ..] => {
            let last = curves[curves.len() - 1];
            let before = curves[curves.len() - 2];
            let start = if near(first[0], second) >= near(first[1], second) {
                first[0]
            } else {
                first[1]
            };
            let end = if near(last[0], &before) >= near(last[1], &before) {
                last[0]
            } else {
                last[1]
            };
            Some((start, end))
        }
    }
}

/// Whether MitCad's rib on the chain from `start` to `end` is flipped so
/// that it grows towards `side` (sketch coordinates): it grows to the
/// chain's left with the sketch normal up. None where `side` lies on the
/// chord's line.
pub fn flip_towards(start: [f64; 2], end: [f64; 2], side: [f64; 2]) -> Option<bool> {
    let chord = [end[0] - start[0], end[1] - start[1]];
    let to = [side[0] - start[0], side[1] - start[1]];
    let cross = chord[0] * to[1] - chord[1] * to[0];
    let scale = chord[0].hypot(chord[1]) * to[0].hypot(to[1]);
    (cross.abs() > 1e-9 * scale.max(1e-12)).then_some(cross < 0.0)
}

/// The curves of the ribs' sketches (`_ipt_rib` of their detail, [`rib`]):
/// those of the sketch that are not construction geometry on the wire
/// along them, in order along it, as the dump's `ribCurves` (`PathEntity`
/// items of sketch curves), with the flip that grows the rib towards its
/// side (`_ipt_flip`); what fails is `_ipt_rib_error`, which the replay
/// reports.
pub fn rib_curves(items: &mut [Value]) {
    for k in 0..items.len() {
        let Some(rib) = items[k]["detail"]
            .as_object_mut()
            .and_then(|d| d.remove("_ipt_rib"))
        else {
            continue;
        };
        let found = (|| -> Result<(Vec<Value>, bool), String> {
            let sketch = rib["sketch"].as_i64().ok_or("its sketch was not read")?;
            let detail = usize::try_from(sketch)
                .ok()
                .and_then(|i| items.get(i))
                .map(|i| &i["detail"])
                .ok_or("its sketch was not read")?;
            let points: Vec<[f64; 3]> =
                serde_json::from_value(rib["points"].clone()).map_err(|e| e.to_string())?;
            let side: [f64; 2] =
                serde_json::from_value(rib["side"].clone()).map_err(|e| e.to_string())?;
            let curves = detail["curves"].as_array().cloned().unwrap_or_default();
            let by_id = |id: &str| curves.iter().find(|c| c["id"] == id);
            let on: Vec<&Value> = crate::features::curves_on_path(detail, &points)
                .into_iter()
                .filter_map(|(_, id)| by_id(&id))
                .filter(|c| c["isConstruction"] != true)
                .collect();
            if on.is_empty() {
                return Err("none of its sketch's curves lies along it".to_owned());
            }
            let chain: Vec<[[f64; 2]; 2]> = on
                .iter()
                .map(|c| ends(c))
                .collect::<Option<_>>()
                .ok_or("a curve of it is not a line or an arc")?;
            let (start, end) = chain_ends(&chain).ok_or("it has no curves")?;
            let flip = flip_towards(start, end, side)
                .ok_or("the side it grows to lies on the line of its curves' ends")?;
            let path = on
                .iter()
                .map(|c| {
                    json!({"entity": {"kind": "sketch_entity", "objectType": "SketchCurve",
                                      "sketch_timeline_index": sketch, "id": c["id"]}})
                })
                .collect();
            Ok((path, flip))
        })();
        let d = &mut items[k]["detail"];
        match found {
            Ok((path, flip)) => {
                d["ribCurves"] = Value::Array(path);
                d["_ipt_flip"] = json!(flip);
            }
            Err(e) => d["_ipt_rib_error"] = json!(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain of two lines runs from the end of the first that the second
    /// does not touch; one curve from its start.
    #[test]
    fn chains_run_from_the_free_end_of_their_first_curve() {
        let a = [[9.779, 3.175], [4.699, 13.335]];
        let b = [[4.699, 13.335], [3.175, 13.335]];
        assert_eq!(chain_ends(&[a, b]), Some(([9.779, 3.175], [3.175, 13.335])));
        // The first curve drawn the other way.
        let a2 = [a[1], a[0]];
        assert_eq!(
            chain_ends(&[a2, b]),
            Some(([9.779, 3.175], [3.175, 13.335]))
        );
        assert_eq!(chain_ends(&[a]), Some((a[0], a[1])));
        assert_eq!(chain_ends(&[]), None);
    }

    /// The rib of the test files: its chain from the end of the base to
    /// the wall, its region in the corner between them, to the chain's
    /// left: not flipped; a region on the other side is.
    #[test]
    fn a_rib_is_flipped_where_its_side_is_to_the_right() {
        let (start, end) = ([9.779, 3.175], [3.175, 13.335]);
        assert_eq!(flip_towards(start, end, [3.9, 2.8]), Some(false));
        assert_eq!(flip_towards(start, end, [9.0, 12.0]), Some(true));
        assert_eq!(flip_towards(start, end, [6.477, 8.255]), None);
    }

    /// The curves of the dump along the wire, construction lines left out,
    /// in order along it; the flip from the side.
    #[test]
    fn rib_curves_are_the_sketch_curves_along_the_wire() {
        let line = |id: &str, a: [f64; 2], b: [f64; 2], construction: bool| {
            json!({"id": id, "type": "SketchLine", "isConstruction": construction,
                   "geometry": {"type": "Line3D", "startPoint": [a[0], a[1], 0.0],
                                "endPoint": [b[0], b[1], 0.0]}})
        };
        // The sketch on the model's YZ plane: sketch x along model y,
        // sketch y along model z.
        let sketch = json!({"index": 0, "objectType": "Sketch", "detail": {
        "model_frame": {"origin": [0.0, 0.0, 0.0], "x_axis": [0.0, 1.0, 0.0],
                        "y_axis": [0.0, 0.0, 1.0]},
        "curves": [
            line("c0", [9.779, 3.175], [9.779, 0.0], true),
            line("c1", [9.779, 3.175], [4.699, 13.335], false),
            line("c2", [4.699, 13.335], [3.175, 13.335], false),
            line("c3", [3.175, 20.955], [3.175, 3.175], true),
        ]}});
        // The wire runs down the construction line too, as the file's does.
        let rib = json!({"index": 1, "objectType": "RibFeature", "detail": {
            "_ipt_rib": {"sketch": 0, "side": [3.9, 2.8], "points": [
                [0.0, 9.779, 0.0], [0.0, 9.779, 3.175], [0.0, 4.699, 13.335],
                [0.0, 3.175, 13.335]]}}});
        let mut items = vec![sketch, rib];
        rib_curves(&mut items);
        let d = &items[1]["detail"];
        assert!(
            d.get("_ipt_rib").is_none() && d.get("_ipt_rib_error").is_none(),
            "{d}"
        );
        let ids: Vec<&str> = d["ribCurves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["entity"]["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["c1", "c2"]);
        assert_eq!(d["_ipt_flip"], false);
    }
}
