// SPDX-License-Identifier: MIT
//! The teeth of a generated spur gear (`SpurGearFeature`, mitcad#6220) as
//! MitCad's cut of one gap between two teeth and its circular pattern
//! (`core/import-replay/src/gears.rs`).
//!
//! The feature (its label's class [`SPUR_GEAR`]) has 58 slots, the same in
//! both gears seen (majors 20 and 25, one with a standard tooth height and
//! one without): 14 the cylinder of the blank ([`GEOMETRY`]), 15 and 17 the
//! work plane the teeth start on, its normal out of the blank and its y
//! axis through the middle of a tooth, 18 the width, 19 the helix angle, 21
//! the tip diameter, 22 the root diameter, 24 to 26 one of left-hand,
//! right-hand and straight teeth set to 1, 27 the number of teeth, 31 the
//! body cut. The others are the gear's other numbers (16 centre distance,
//! 20 pitch diameter, 23 rolling diameter, 28 the mating gear's teeth), the
//! numbers of the three patterns inside it (1 to 13, one pattern per way
//! the teeth can run) and flags *(seen)*.
//!
//! The file keeps no outline of the gap: its flanks are single arcs whose
//! radius and centres are stored nowhere but in the bodies. They follow
//! from the numbers above by one rule, which the replay's module states
//! *(verified on both gears: radii and centres within 1e-12 mm of the
//! stored faces')*.

use mitcad_vec3::{add, cross, distance, dot, scale, sub, unit};
use serde_json::{Value, json};

use crate::dc::{Definitions, type_id};
use crate::features::{Context, TARGET_BODIES, Translated};

/// The class of a generated spur gear's label.
pub const SPUR_GEAR: &str = "5925d7739e56324583b9648f8cfd4b8a";
/// A reference to the model's geometry with a copy of it.
pub const GEOMETRY: [u8; 16] = type_id("4a068a52d211f6f86000fdb2d1c1fbb0");

const BLANK: usize = 14;
const START: usize = 15;
const WIDTH: usize = 18;
const HELIX: usize = 19;
const TIP: usize = 21;
const ROOT: usize = 22;
const LEFT: usize = 24;
const RIGHT: usize = 25;
const STRAIGHT: usize = 26;
const TEETH: usize = 27;
const BODY: usize = 31;

/// The axis (a point, cm, and a unit direction) of a [`GEOMETRY`] reference
/// to a cylinder: after the prefix zeros (12 bytes in major 20, 16 in
/// 25), a u32 1 and a u32 0, then as an extrusion's end surface the cosine
/// and sine of the half angle, a point on the axis, two radii, the axis and
/// a reference direction *(seen)*. None for other geometry (an edge's
/// record starts alike and is not decoded).
fn cylinder_axis(dc: &Definitions, record: usize) -> Option<([f64; 3], [f64; 3])> {
    if !dc.is(record, &GEOMETRY) {
        return None;
    }
    let mut r = dc.fields(record);
    let mut zeros = 0;
    loop {
        match r.u32().ok()? {
            0 if zeros < 4 => zeros += 1,
            1 => break,
            _ => return None,
        }
    }
    if r.u32().ok()? != 0 {
        return None;
    }
    let mut v = [0.0; 13];
    for x in &mut v {
        *x = r.f64().ok().filter(|x| x.is_finite())?;
    }
    let is_unit = |a: [f64; 3]| (dot(a, a) - 1.0).abs() < 1e-9;
    let (axis, across) = ([v[7], v[8], v[9]], [v[10], v[11], v[12]]);
    let cylinder = (v[0] - 1.0).abs() < 1e-9
        && v[1].abs() < 1e-9
        && v[5] > 0.0
        && (v[5] - v[6]).abs() < 1e-9
        && is_unit(axis)
        && is_unit(across)
        && dot(axis, across).abs() < 1e-9;
    cylinder.then_some(([v[2], v[3], v[4]], axis))
}

/// An axis as the dump's reference: the origin axis it lies on, else its
/// line where it is.
fn axis_reference(point: [f64; 3], direction: [f64; 3]) -> Value {
    let off = sub(point, scale(direction, dot(point, direction)));
    let origin = [(0, "X"), (1, "Y"), (2, "Z")]
        .into_iter()
        .find(|&(i, _)| (direction[i].abs() - 1.0).abs() < 1e-9)
        .filter(|_| dot(off, off).sqrt() < 1e-9);
    match origin {
        Some((_, name)) => {
            json!({"kind": "construction_axis", "origin": name, "timeline_index": null})
        }
        None => json!({"kind": "construction_axis", "origin": null, "timeline_index": null,
            "geometry": {"type": "InfiniteLine3D", "origin": point, "direction": direction}}),
    }
}

/// The teeth's inputs as the dump's detail; what could not be read is said
/// in it (`_ipt_gear_error`) and in the notes.
pub fn spur_gear(
    cx: &Context,
    record: usize,
    items: &std::collections::HashMap<usize, i64>,
) -> Translated {
    read(cx, record, items).unwrap_or_else(|e| Translated {
        detail: json!({"_ipt_gear_error": e}),
        notes: vec![e],
        ..Translated::default()
    })
}

fn read(
    cx: &Context,
    record: usize,
    items: &std::collections::HashMap<usize, i64>,
) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    let number = |i: usize| {
        slot(i)
            .and_then(|r| cx.params.by_record(r))
            .map(|p| p.value)
            .filter(|v| v.is_finite())
    };
    let is = |i: usize, v: f64| number(i).is_some_and(|x| (x - v).abs() < 1e-9);
    if !(is(HELIX, 0.0) && is(STRAIGHT, 1.0) && is(LEFT, 0.0) && is(RIGHT, 0.0)) {
        return Err("only straight teeth are read".to_owned());
    }
    let (Some(teeth), Some(tip), Some(root), Some(width)) =
        (number(TEETH), number(TIP), number(ROOT), number(WIDTH))
    else {
        return Err("a size of them was not read".to_owned());
    };
    if teeth < 3.0 || (teeth - teeth.round()).abs() > 1e-9 {
        return Err("their number is not a whole number of at least three".to_owned());
    }
    if root <= 0.0 || tip <= root || width <= 0.0 {
        return Err("their diameters or width leave no teeth".to_owned());
    }
    let (point, along) = slot(BLANK)
        .and_then(|r| cylinder_axis(cx.dc, r))
        .ok_or("the cylinder they are cut in was not read")?;
    let start = slot(START).ok_or("the plane they start on was not read")?;
    let (on, x, y) = crate::features::plane(cx.dc, start)
        .and_then(|(o, x, y)| Some((o, unit(x)?, unit(y)?)))
        .filter(|(_, x, y)| dot(*x, *y).abs() < 1e-9)
        .ok_or("the plane they start on was not read")?;
    let normal = cross(x, y);
    let facing = dot(normal, along);
    if distance(scale(along, facing.signum()), normal) > 1e-9 {
        return Err("the plane they start on is not square to the gear's axis".to_owned());
    }
    // Where the axis meets the plane: the middle of the gap's sketch.
    let middle = add(point, scale(along, dot(sub(on, point), normal) / facing));
    let mut t = Translated::default();
    // (A length without a unit is in centimetres; a count says it has none.)
    let mut count = cx.parameter(slot(TEETH), &mut t.parameters);
    if let Some(p) = &mut count {
        p["unit"] = json!("");
    }
    let mut length = |i: usize| cx.parameter(slot(i), &mut t.parameters);
    let mut detail = json!({
        "operation": "CutFeatureOperation",
        "numberOfTeeth": count,
        "tipDiameter": length(TIP),
        "rootDiameter": length(ROOT),
        "width": length(WIDTH),
        "startPlane": crate::features::plane_reference(cx, start, items),
        "frame": {"origin": middle, "x_axis": x, "y_axis": y},
        "axis": axis_reference(point, along),
    });
    // (As an extrusion's participants: in a part of one body its only body
    // takes part anyway.)
    if cx.dc.of_type(&crate::features::BODY).nth(1).is_some() {
        let bodies = cx.body_references(slot(BODY), &TARGET_BODIES);
        if !bodies.is_empty() {
            detail["participantBodies"] = json!(bodies);
        }
    }
    t.detail = detail;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::DisplayUnit;
    use crate::testdesign::{GearTeeth, spur_gear_design};

    fn detail(major: u8, teeth: GearTeeth) -> (Value, Vec<String>) {
        let dc = Definitions::from_records(major, &spur_gear_design(major, teeth));
        let d = crate::design::design(&dc, DisplayUnit::Mm, "gear.ipt", None);
        let json = serde_json::to_value(&d.dump).unwrap();
        let items = json["timeline"]["items"].as_array().unwrap();
        let item = items.last().unwrap();
        assert_eq!(item["objectType"], "SpurGearFeature", "{item}");
        assert_eq!(d.items.last().unwrap().state, Some(5));
        (item["detail"].clone(), d.notes)
    }

    /// The teeth's numbers by the parameters' names, the plane they start
    /// on and the gear's axis, in every release's layout, whatever language
    /// the feature's name is in.
    #[test]
    fn reads_a_generated_spur_gears_teeth() {
        for major in [20, 24, 25, 28] {
            let (d, notes) = detail(major, GearTeeth::Straight);
            assert!(d.get("_ipt_gear_error").is_none(), "major {major}: {d}");
            for (key, name, value) in [
                ("numberOfTeeth", "da_z", 32.0),
                ("tipDiameter", "da_da", 3.4),
                ("rootDiameter", "da_df", 2.95),
                ("width", "da_b", 0.6),
            ] {
                assert_eq!(d[key]["name"], name, "major {major}: {d}");
                assert_eq!(d[key]["value"], value, "major {major}: {d}");
            }
            assert_eq!(d["numberOfTeeth"]["unit"], "", "{d}");
            assert_eq!(d["startPlane"]["origin"], "XY", "{d}");
            assert_eq!(d["axis"]["origin"], "Z", "{d}");
            assert_eq!(d["frame"]["x_axis"], json!([-1.0, 0.0, 0.0]), "{d}");
            assert_eq!(d["frame"]["y_axis"], json!([0.0, 1.0, 0.0]), "{d}");
            assert!(d.get("participantBodies").is_none(), "{d}");
            assert!(notes.is_empty(), "{notes:?}");
        }
    }

    /// Helical teeth are cut otherwise and are not read: said, not guessed.
    #[test]
    fn helical_teeth_are_not_read() {
        let (d, notes) = detail(25, GearTeeth::LeftHand);
        assert_eq!(d["_ipt_gear_error"], "only straight teeth are read", "{d}");
        assert!(d.get("numberOfTeeth").is_none(), "{d}");
        assert_eq!(notes.len(), 1, "{notes:?}");
    }

    #[test]
    fn an_axis_off_the_origin_keeps_its_line() {
        let z = [0.0, 0.0, 1.0];
        assert_eq!(axis_reference([0.0, 0.0, 3.0], z)["origin"], "Z");
        let off = axis_reference([1.0, 0.0, 3.0], z);
        assert!(off["origin"].is_null(), "{off}");
        assert_eq!(off["geometry"]["origin"], json!([1.0, 0.0, 3.0]), "{off}");
    }
}
