// SPDX-License-Identifier: MIT
//! Boundary patches (`BoundaryPatchFeature`, mitcad#2790) as MitCad's
//! patch of sketch regions (the dump's `PatchFeature` detail read by
//! `core/import-replay/src/patches.rs`).
//!
//! The record's slots: 0 the regions of a sketch it fills (a list
//! `91739422…` of profile selections, as an extrusion's profiles), or 1
//! its boundary (a list [`BOUNDARIES`] of loops [`BOUNDARY_LOOP`]), 3 a
//! parameter (0) not decoded, 4 the surface body it makes (`474d8790…`)
//! *(seen: the four boundary patches of the test files, three of a region,
//! one of a boundary)*. A loop: after the prefix a list of one list of
//! curves ([`BOUNDARY_CURVES`]: after the prefix eight bytes and a list of
//! curve items [`BOUNDARY_CURVE`]), then a boolean not decoded. A curve
//! item: after the prefix a profile selection whose wire is the curve
//! *(seen: the boundary of the test files, four lines of one sketch closing
//! a rectangle)*.
//!
//! A boundary of sketch curves in one plane is the region of the sketch
//! they close: the planar face MitCad's patch makes of it, measured as an
//! extrusion's profile is. A boundary of body edges, or of curves off the
//! sketch's plane, is not decoded.

use serde_json::json;

use crate::dc::type_id;
use crate::features::{BODY, BOUNDARY_PATCH, Context, Translated};

/// A boundary patch's loops (`968d2b8b…`: the prefix and a list of loops).
pub const BOUNDARIES: [u8; 16] = type_id("968d2b8b0e4e9010a6bbde8faddd9097");
/// A loop of a boundary (`9a2745f1…`: the prefix, a list of one list of
/// curves, a boolean).
pub const BOUNDARY_LOOP: [u8; 16] = type_id("9a2745f1d647c2f80d3a4190ff831c3f");
/// The curves of a loop (`35520ed3…`: the prefix, eight bytes and a list of
/// curve items).
pub const BOUNDARY_CURVES: [u8; 16] = type_id("35520ed3464749451d450688bcb404fb");
/// A curve of a loop (`bf584c32…`: the prefix and a profile selection).
pub const BOUNDARY_CURVE: [u8; 16] = type_id("bf584c32f944000f52aa82aeed0b154c");

/// How far apart the ends of curves that meet may be (mm): the import's
/// geometric tolerance, 0.01 mm (mitcad#224).
const TOLERANCE: f64 = 0.01;

/// A boundary patch: the sketch regions it fills as profile references
/// (`profile`), measured by area and centroid.
pub fn boundary_patch(
    cx: &Context,
    record: usize,
    sketch: Option<(i64, String)>,
    sketch_record: Option<usize>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let mut t = Translated::default();
    let (Some((index, name)), Some(sketch_record)) = (sketch, sketch_record) else {
        return Err("a boundary patch without a sketch: its boundary is not decoded".to_owned());
    };
    let profile = if slot(0).is_some_and(|r| cx.dc.is(r, &BOUNDARY_PATCH)) {
        crate::features::profiles(cx, slot(0), index, &name, Some(sketch_record))
    } else if let Some(boundaries) = slot(1).filter(|&r| cx.dc.is(r, &BOUNDARIES)) {
        let m = crate::sketch::sketch_matrix(cx.dc, sketch_record)?;
        let mut loops = Vec::new();
        for l in cx.list(Some(boundaries)).unwrap_or_default() {
            loops.push(boundary_loop(cx, l)?);
        }
        if loops.is_empty() {
            return Err("its boundary has no loops".to_owned());
        }
        let normal = [m[0][2], m[1][2], m[2][2]];
        let origin = [m[0][3], m[1][3], m[2][3]];
        let off_plane = loops.iter().flatten().any(|p| {
            let d = [0, 1, 2].map(|i| p[i] / 10.0 - origin[i]);
            mitcad_vec3::dot(d, normal).abs() > TOLERANCE / 10.0
        });
        if off_plane {
            return Err(
                "its boundary does not lie in its sketch's plane: such a patch is not decoded"
                    .to_owned(),
            );
        }
        let measured = crate::profile::measure_loops(&loops, &m)
            .ok_or("the region its boundary closes was not measured")?;
        vec![
            json!({"kind": "profile", "sketch": name, "sketch_timeline_index": index,
                    "area": measured.area,
                    "centroid": [measured.centroid[0], measured.centroid[1], 0.0]}),
        ]
    } else {
        return Err("neither its regions nor its boundary were read".to_owned());
    };
    t.detail = json!({"profile": profile, "isSolid": false});
    Ok(t)
}

/// The points of a loop of a boundary (mm, model coordinates), its curves'
/// wires joined end to end.
fn boundary_loop(cx: &Context, record: usize) -> Result<Vec<[f64; 3]>, String> {
    if !cx.dc.is(record, &BOUNDARY_LOOP) {
        return Err("a loop of its boundary was not read".to_owned());
    }
    let curves = cx
        .dc
        .fields(record)
        .references()
        .ok()
        .and_then(|l| l.first().copied())
        .filter(|&r| cx.dc.is(r, &BOUNDARY_CURVES))
        .ok_or("the curves of its boundary were not read")?;
    let mut r = cx.dc.fields(curves);
    let items = r
        .skip(8)
        .and_then(|()| r.references())
        .map_err(|e| format!("the curves of its boundary: {e}"))?;
    let mut wires = Vec::new();
    for item in items {
        let selection = cx
            .dc
            .is(item, &BOUNDARY_CURVE)
            .then(|| cx.dc.fields(item).reference().ok().flatten())
            .flatten()
            .ok_or("a curve of its boundary was not read")?;
        let wire: Vec<[f64; 3]> = cx
            .profiles
            .borrow_mut()
            .loops(cx.dc, selection)
            .ok_or("its boundary is not curves of a sketch: such a patch is not decoded")?
            .into_iter()
            .flatten()
            .collect();
        wires.push(wire);
    }
    join(wires).ok_or_else(|| "the curves of its boundary do not close a loop".to_owned())
}

/// Wires (points along them) joined end to end into one closed loop, each
/// shared point once and the first not repeated at the end; none where
/// they do not close one.
pub fn join(mut wires: Vec<Vec<[f64; 3]>>) -> Option<Vec<[f64; 3]>> {
    let near = |a: [f64; 3], b: [f64; 3]| mitcad_vec3::distance(a, b) <= TOLERANCE;
    wires.retain(|w| !w.is_empty());
    if wires.is_empty() {
        return None;
    }
    let mut out = wires.remove(0);
    while !wires.is_empty() {
        let end = *out.last()?;
        let k = wires
            .iter()
            .position(|w| near(w[0], end) || near(*w.last().unwrap_or(&w[0]), end))?;
        let mut next = wires.remove(k);
        if !near(next[0], end) {
            next.reverse();
        }
        out.extend(next.into_iter().skip(1));
    }
    let (first, last) = (out[0], *out.last()?);
    if out.len() < 3 || !near(first, last) {
        return None;
    }
    out.pop();
    Some(out)
}

/// The surface body a boundary patch makes (slot 4), as the bodies it
/// refers to.
pub fn body(cx: &Context, record: usize) -> Vec<usize> {
    cx.slots(record)
        .unwrap_or_default()
        .get(4)
        .copied()
        .flatten()
        .filter(|&b| cx.dc.is(b, &BODY))
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four lines of a rectangle, in any order and direction, join into
    /// one loop of its four corners; an open set does not.
    #[test]
    fn boundary_curves_join_into_a_loop() {
        let a = [0.0, 0.0, 0.0];
        let b = [31.75, 0.0, 0.0];
        let c = [31.75, 8.7, 0.0];
        let d = [0.0, 8.7, 0.0];
        let joined = join(vec![vec![a, b], vec![c, d], vec![c, b], vec![d, a]]).unwrap();
        assert_eq!(joined, vec![a, b, c, d]);
        assert_eq!(join(vec![vec![a, b], vec![b, c], vec![c, d]]), None);
        // Within the import's tolerance.
        let joined = join(vec![vec![a, b], vec![[31.755, 0.0, 0.0], c], vec![c, a]]).unwrap();
        assert_eq!(joined.len(), 3);
        assert_eq!(join(vec![]), None);
    }

    /// The loop measured in its sketch is the profile the patch fills.
    #[test]
    fn a_joined_loop_is_measured_in_its_sketch() {
        // A sketch on the model's XY plane, 1 cm up.
        let m = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let at = |x: f64, y: f64| [x, y, 10.0];
        let joined = join(vec![
            vec![at(0.0, 0.0), at(20.0, 0.0)],
            vec![at(20.0, 10.0), at(20.0, 0.0)],
            vec![at(20.0, 10.0), at(0.0, 10.0)],
            vec![at(0.0, 10.0), at(0.0, 0.0)],
        ])
        .unwrap();
        let measured = crate::profile::measure_loops(&[joined], &m).unwrap();
        assert!((measured.area - 2.0).abs() < 1e-12, "{}", measured.area);
        assert!((measured.centroid[0] - 1.0).abs() < 1e-12);
        assert!((measured.centroid[1] - 0.5).abs() < 1e-12);
    }
}
