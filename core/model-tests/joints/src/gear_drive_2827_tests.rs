// SPDX-License-Identifier: MIT
//! Gear Drive's housing, lists, edit in place and worm drive (mitcad#2827)
//! with the mock kernel: the housing's inside clear of every member's
//! body by its clearance and a bore at each shaft, for every type; the
//! members and the housing listed in the Bill of Materials and the Cut
//! List with the drive's component; an edit keeping the ids of the
//! members, joints and links, a feature built on a member following it;
//! a worm drive's wheel following its worm by the ratio of the wheel's
//! teeth to the worm's starts.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::joints::Motion;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

pub(crate) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

pub(crate) fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.0e-6
}

pub(crate) fn point(value: &Value) -> [f64; 3] {
    let list = value
        .as_array()
        .unwrap_or_else(|| panic!("a point: {value}"));
    std::array::from_fn(|i| list[i].as_f64().unwrap())
}

/// What the drive made by name, in a list of the result (`members`,
/// `joints`, `links`): name to uid (a member's feature).
pub(crate) fn uids(added: &Value, list: &str) -> Vec<(String, String)> {
    added[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let uid = if list == "members" {
                &item["feature"]
            } else {
                &item["uid"]
            };
            (
                item["name"].as_str().unwrap().to_owned(),
                uid.as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

pub(crate) fn joint(added: &Value, name: &str) -> FeatureUid {
    uids(added, "joints")
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no joint {name}: {added}"))
        .1
        .parse()
        .unwrap()
}

pub(crate) fn member(added: &Value, name: &str) -> Value {
    added["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no member {name}: {added}"))
}

/// The least and greatest corner of a member's bodies, in the drive's
/// coordinates (the members are placed where they are made).
pub(crate) fn body_bounds(
    doc: &Document<MockKernel>,
    component: ComponentUid,
) -> ([f64; 3], [f64; 3]) {
    let bodies: Vec<BodyUid> = doc.component_bodies(component);
    assert!(!bodies.is_empty(), "{component} has no body");
    let boxes: Vec<([f64; 3], [f64; 3])> = bodies
        .into_iter()
        .map(|body| {
            let shape = doc.body_shape(body).expect("the body");
            let b = shape.bounds.expect("bounds");
            (b.min, b.max)
        })
        .collect();
    let low = std::array::from_fn(|i| boxes.iter().map(|b| b.0[i]).fold(f64::INFINITY, f64::min));
    let high = std::array::from_fn(|i| {
        boxes
            .iter()
            .map(|b| b.1[i])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    (low, high)
}

/// Every member's body inside the housing by at least its clearance, the
/// housing a component of the drive held by a rigid joint, its wall
/// round its inside.
pub(crate) fn check_housing(doc: &Document<MockKernel>, added: &Value, clearance: f64, wall: f64) {
    let housing = &added["housing"];
    assert!(housing.is_object(), "no housing: {added}");
    let inside = (
        point(&housing["inside"]["min"]),
        point(&housing["inside"]["max"]),
    );
    let outside = (
        point(&housing["outside"]["min"]),
        point(&housing["outside"]["max"]),
    );
    assert!(
        (0..3)
            .all(|i| near(outside.0[i], inside.0[i] - wall)
                && near(outside.1[i], inside.1[i] + wall)),
        "{housing}"
    );
    for m in added["members"].as_array().unwrap() {
        let component: ComponentUid = m["component"].as_str().unwrap().parse().unwrap();
        let (low, high) = body_bounds(doc, component);
        assert!(
            (0..3).all(|i| low[i] >= inside.0[i] + clearance - 1.0e-6
                && high[i] <= inside.1[i] - clearance + 1.0e-6),
            "{} touches the housing: {low:?} {high:?} in {housing}",
            m["name"]
        );
    }
    let frame: ComponentUid = added["component"].as_str().unwrap().parse().unwrap();
    let component: ComponentUid = housing["component"].as_str().unwrap().parse().unwrap();
    assert!(
        doc.assembly()
            .children(frame)
            .any(|o| o.component == component),
        "the housing is not placed in the drive"
    );
    // `Housing`, or `Housing (2)` … in a design of several drives.
    let name = housing["name"].as_str().unwrap_or_default();
    assert!(
        name == "Housing" || name.starts_with("Housing ("),
        "{housing}"
    );
    let joints = query(doc, json!({"query": "joints"}));
    let held = joints["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == json!(joint(added, "Housing Joint").to_string()))
        .cloned()
        .unwrap_or_else(|| panic!("no housing joint: {joints}"));
    assert_eq!(held["status"], "ok", "{held}");
    // Its own features made.
    for feature in ["Housing", "Housing Inside", "Housing Bore 1"] {
        let uid = doc
            .features()
            .filter(|f| f.name == feature)
            .map(|f| f.uid)
            .last()
            .unwrap_or_else(|| panic!("no {feature}"));
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{feature}");
    }
}

/// A housing's bores: each a point and an axis (up to its sense) and
/// whether it goes through both walls.
pub(crate) fn bores(added: &Value) -> Vec<([f64; 3], [f64; 3], bool)> {
    added["housing"]["bores"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                point(&b["point"]),
                point(&b["axis"]),
                b["through"].as_bool().unwrap(),
            )
        })
        .collect()
}

/// A bore on the line through `on` along `axis` (either way).
pub(crate) fn has_bore(added: &Value, on: [f64; 3], axis: [f64; 3]) -> bool {
    bores(added).iter().any(|(p, a, _)| {
        let along = (0..3).map(|i| a[i] * axis[i]).sum::<f64>();
        let d: Vec<f64> = (0..3).map(|i| on[i] - p[i]).collect();
        let t = (0..3).map(|i| d[i] * a[i]).sum::<f64>();
        let off = (0..3)
            .map(|i| (d[i] - t * a[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        near(along.abs(), 1.0) && off < 1.0e-6
    })
}

/// From where to where along x the box of the drive's `Housing Inside`
/// goes, read from the mock's history of the housing's body
/// (`box(<feature>:LxWxH@x,y,z)`, the low corner after the @).
fn hollow_along_x(doc: &Document<MockKernel>, added: &Value) -> (f64, f64) {
    let component: ComponentUid = added["housing"]["component"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let body = doc.component_bodies(component)[0];
    let history = &doc.body_shape(body).unwrap().history;
    let inside = doc
        .features()
        .find(|f| f.component == component && f.name.starts_with("Housing Inside"))
        .unwrap()
        .uid;
    let (_, cut) = history
        .split_once(&format!("box({inside}:"))
        .unwrap_or_else(|| panic!("no box of {inside}: {history}"));
    let (size, rest) = cut.split_once('@').unwrap();
    let length: f64 = size.split('x').next().unwrap().parse().unwrap();
    let from: f64 = rest.split(',').next().unwrap().parse().unwrap();
    (from, from + length)
}

#[test]
fn a_housing_holds_every_shaft_clear_of_every_member() {
    let mut doc = Document::new(MockKernel::default());
    // A planetary set, module 1: one bore on its axis, for the sun's and
    // the carrier's shafts; the default wall 3 mm, clearance 1 mm. (No
    // gear here has a bore: the mock kernel's bounds of a bored gear take
    // in the bore's cut tool, which reaches past the gear's faces.)
    let planetary = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "planetary", "module": 1,
               "face_width": 8, "sun_teeth": 18, "planet_teeth": 30, "planets": 3,
               "housing": true}}),
    );
    check_housing(&doc, &planetary, 1.0, 3.0);
    assert_eq!(bores(&planetary).len(), 1, "{planetary}");
    assert!(has_bore(&planetary, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
    // The ring's outside (39 + 1.25 + 3) and the clearance inside it.
    let inside = point(&planetary["housing"]["inside"]["max"]);
    assert!(inside[0] >= 43.25 + 1.0 - 1.0e-6, "{inside:?}");
    assert_eq!(
        planetary["values"]["housing"],
        json!({"wall": 3.0, "clearance": 1.0})
    );

    // A simple train of 20, 40 and 30 teeth, module 2, a wall of 5 mm and
    // 2 mm of clearance: a bore at each of its three shafts, 60 and 130 mm
    // along x.
    let train = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "gear_train", "module": 2,
               "face_width": 10, "teeth": [20, 40, 30], "housing": true,
               "housing_wall": 5, "housing_clearance": 2}}),
    );
    check_housing(&doc, &train, 2.0, 5.0);
    assert_eq!(bores(&train).len(), 3, "{train}");
    for x in [0.0, 60.0, 130.0] {
        assert!(
            has_bore(&train, [x, 0.0, 0.0], [0.0, 0.0, 1.0]),
            "{x}: {train}"
        );
    }

    // A rack and pinion: the pinion's shaft; the housing open at both
    // ends of the rack's travel.
    let rack = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "rack_pinion", "module": 2,
               "face_width": 10, "pinion_teeth": 20, "rack_teeth": 30, "housing": true}}),
    );
    check_housing(&doc, &rack, 2.0, 4.0);
    assert!(has_bore(&rack, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]), "{rack}");
    // The box that hollows it goes a wall's thickness past both ends.
    let (from, to) = hollow_along_x(&doc, &rack);
    let outside = &rack["housing"]["outside"];
    assert!(near(from, point(&outside["min"])[0] - 4.0), "{from} {rack}");
    assert!(near(to, point(&outside["max"])[0] + 4.0), "{to} {rack}");

    // A bevel pair at right angles: each shaft out through its gear's
    // back only.
    let bevel = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "bevel_pair", "module": 2,
               "face_width": 8, "teeth": [20, 30], "housing": true}}),
    );
    check_housing(&doc, &bevel, 2.0, 4.0);
    let bevel_bores = bores(&bevel);
    assert_eq!(bevel_bores.len(), 2, "{bevel}");
    assert!(bevel_bores.iter().all(|(_, _, through)| !through));
    assert!(near(bevel_bores[0].1[2], -1.0), "{bevel}");

    // A worm drive: the wheel's shaft along z, the worm's along x through
    // its middle, 40 mm below the wheel's axis and 5 mm up.
    let worm = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "worm_drive", "module": 2,
               "face_width": 10, "wheel_teeth": 30, "housing": true}}),
    );
    check_housing(&doc, &worm, 2.0, 4.0);
    assert!(has_bore(&worm, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]), "{worm}");
    assert!(
        has_bore(&worm, [0.0, -40.0, 5.0], [1.0, 0.0, 0.0]),
        "{worm}"
    );
}

#[test]
fn the_lists_name_the_drive_of_its_members_and_housing() {
    let mut doc = Document::new(MockKernel::default());
    let added = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "planetary", "module": 1,
               "face_width": 8, "sun_teeth": 18, "planet_teeth": 30, "planets": 3,
               "housing": true}}),
    );
    let frame = added["component"].clone();
    let expected = [
        "Sun", "Planet 1", "Planet 2", "Planet 3", "Carrier", "Ring", "Housing",
    ];
    let in_drive = |rows: &Value, list: &str| {
        let rows = rows.as_array().unwrap_or_else(|| panic!("{list}: {rows}"));
        for name in expected {
            let row = rows
                .iter()
                .find(|r| r["name"] == name)
                .unwrap_or_else(|| panic!("{list}: no row {name}: {rows:?}"));
            assert_eq!(
                row["gear_drive"],
                json!({"component": frame, "name": "Planetary Drive"}),
                "{list}: {row}"
            );
        }
        // The drive itself is in no drive.
        if let Some(row) = rows.iter().find(|r| r["name"] == "Planetary Drive") {
            assert!(row.get("gear_drive").is_none(), "{list}: {row}");
        }
    };
    let list = query(&doc, json!({"query": "parts_list"}));
    in_drive(&list["rows"], "the Bill of Materials");
    let structured = query(&doc, json!({"query": "parts_list", "view": "structured"}));
    in_drive(&structured["rows"], "the structured Bill of Materials");
    let rows = structured["rows"].as_array().unwrap();
    let level = |name: &str| {
        rows.iter()
            .find(|r| r["name"] == name)
            .and_then(|r| r["level"].as_u64())
            .unwrap_or_default()
    };
    assert_eq!(level("Planetary Drive"), 1, "{structured}");
    assert_eq!(level("Sun"), 2, "{structured}");
    assert_eq!(level("Housing"), 2, "{structured}");
    let cut = query(&doc, json!({"query": "build_cut_list"}));
    in_drive(&cut["other"], "the Cut List's other components");
}

#[test]
fn an_edit_keeps_the_ids_and_a_feature_on_a_member_follows_it() {
    let mut doc = Document::new(MockKernel::default());
    let drive = |sun: u32| {
        json!({"type": "planetary", "module": 1, "face_width": 8, "sun_teeth": sun,
               "planet_teeth": 30, "planets": 3, "housing": true})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": drive(18), "name": "Hub Drive"}),
    );
    // A hole in the sun, a feature of the sun's component on its body.
    let sun = member(&added, "Sun");
    let sun_feature = sun["feature"].as_str().unwrap().to_owned();
    let hole = command(
        &mut doc,
        json!({"cmd": "add_feature", "component": sun["component"],
               "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 4,
                       "height": 8, "operation": "cut",
                       "participants": [format!("{sun_feature}.b0")]}}),
    );
    let hole: FeatureUid = hole["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(hole), Some(&FeatureStatus::Ok));

    // 24 sun teeth: the ring's 84, the ratio 1 + 84/24 = 4.5.
    let depth = doc.undo_depth();
    let features = doc.features().count();
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Hub Drive", "drive": drive(24)}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Edit Gear Drive"));
    // Every member, joint and link, and the housing, kept their ids; no
    // feature was added or deleted.
    for list in ["members", "joints", "links"] {
        assert_eq!(uids(&edited, list), uids(&added, list), "{list}");
    }
    assert_eq!(edited["housing"]["feature"], added["housing"]["feature"]);
    assert_eq!(edited["made"], added["made"]);
    assert_eq!(doc.features().count(), features);
    // The sun has its new teeth, the hole in it follows.
    let sun_uid: FeatureUid = sun_feature.parse().unwrap();
    let values = query(&doc, json!({"query": "gear_values", "uid": sun_uid}));
    assert!(
        near(values["pitch_diameter"].as_f64().unwrap(), 24.0),
        "{values}"
    );
    assert_eq!(doc.status(hole), Some(&FeatureStatus::Ok));
    let found = query(
        &doc,
        json!({"query": "gear_drive", "component": "Hub Drive"}),
    );
    assert_eq!(found["values"]["ring_teeth"], 84.0, "{found}");
    // The links follow: the carrier at 1 / 4.5 of the sun.
    let sun_joint = joint(&edited, "Sun Joint");
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": sun_joint.to_string(), "values": {"rz": 0.9}}),
    );
    let carrier = doc.joint_value(joint(&edited, "Carrier Joint"), Motion::Rz);
    assert!(near(carrier, 0.2), "{carrier}");
    check_housing(&doc, &edited, 1.0, 3.0);

    // Four planets: the three kept, the fourth (its gear, joint and mesh)
    // added; back to three deletes them again.
    let mut four = drive(18);
    four["planets"] = json!(4);
    let more = command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Sun", "drive": four}),
    );
    let kept = |name: &str| {
        uids(&more, "members")
            .into_iter()
            .chain(uids(&more, "joints"))
            .find(|(n, _)| n == name)
            .map(|(_, uid)| uid)
    };
    for (name, uid) in uids(&added, "members")
        .into_iter()
        .chain(uids(&added, "joints"))
    {
        assert_eq!(kept(&name), Some(uid), "{name}");
    }
    assert!(kept("Planet 4").is_some() && kept("Planet 4 Joint").is_some());
    command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Hub Drive", "drive": drive(18)}),
    );
    assert!(doc.features().all(|f| f.name != "Planet 4"));
    assert_eq!(doc.status(hole), Some(&FeatureStatus::Ok));

    // Undone: the sun's 24 teeth again.
    doc.undo();
    doc.undo();
    let values = query(&doc, json!({"query": "gear_values", "uid": sun_uid}));
    assert!(
        near(values["pitch_diameter"].as_f64().unwrap(), 24.0),
        "{values}"
    );
}

#[test]
fn a_worm_drive_turns_its_wheel_by_the_ratio_of_its_teeth_to_the_starts() {
    let mut doc = Document::new(MockKernel::default());
    let added = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "worm_drive", "module": 2,
               "face_width": 10, "wheel_teeth": 30}}),
    );
    assert_eq!(doc.undo_label(), Some("Add Gear Drive"));
    assert_eq!(added["name"], "Worm Drive");
    let names = |list: &str| -> Vec<String> {
        uids(&added, list)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(names("members"), ["Wheel", "Worm"]);
    assert_eq!(names("joints"), ["Wheel Joint", "Worm Joint"]);
    assert_eq!(names("links"), ["Worm Mesh"]);
    let worm = joint(&added, "Worm Joint");
    assert_eq!(added["input"], worm.to_string());
    // The worm 40 mm from the wheel's axis (towards -y), its length's
    // middle across the wheel's centre along x.
    let worm_component: ComponentUid = member(&added, "Worm")["component"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let (low, high) = body_bounds(&doc, worm_component);
    assert!(
        near(low[0] + high[0], 0.0) && high[1] < -27.0 && low[1] > -53.0,
        "{low:?} {high:?}"
    );

    // Driven from the worm: 0.6 radians turn the wheel 0.6 / 30 back.
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": worm.to_string(), "values": {"rz": 0.6}}),
    );
    let wheel = doc.joint_value(joint(&added, "Wheel Joint"), Motion::Rz);
    assert!(near(doc.joint_value(worm, Motion::Rz), 0.6));
    assert!(near(wheel, -0.02), "{wheel}");

    // Two starts, left-handed: the wheel turns the same way, twice as far.
    let left = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "worm_drive", "module": 2,
               "face_width": 10, "starts": 2, "wheel_teeth": 30, "left_handed": true},
               "transform": {"translation": [200, 0, 0]}}),
    );
    assert_eq!(left["name"], "Worm Drive (2)");
    assert_eq!(left["values"]["ratio"], 15.0);
    let worm = joint(&left, "Worm Joint");
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": worm.to_string(), "values": {"rz": 0.6}}),
    );
    let wheel = doc.joint_value(joint(&left, "Wheel Joint"), Motion::Rz);
    assert!(near(wheel, 0.04), "{wheel}");
}
