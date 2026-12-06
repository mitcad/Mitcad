// SPDX-License-Identifier: MIT
//! Panel joints (mitcad#2604, step 2) with the mock kernel: a sheet
//! standing on a joist's side, its top edge under a sheet lying on the
//! joists' tops, set into that sheet by `build_panel_joint`: the other
//! sheet's dado or groove kept in its cuts, the standing sheet's height
//! grown by the depth with its bottom edge where it was, a tongue's
//! shoulders, one undo step, and refusals that change nothing.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::internal::build::{cross, moved_box, part_values};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::{
    all_ok, command, component, derived, design, occurrence, part, place, placed, query,
};

/// A member's mount frame reference.
fn mount(doc: &Document<MockKernel>, answer: &Value, frame: &str) -> Value {
    json!({"mount": format!("{}:mount({frame})", derived(doc, component(answer)))})
}

/// Three joists along Y on edge at x 0, 1000 and 2000 (48 x 148, their
/// tops at z 74), an 18 mm sheet on their tops (x -24 to 2024, y 0 to
/// 2000, z 74 to 92) and an 18 mm sheet on the middle joist's side (y 0 to
/// 2000, z -74 to 74), whose top edge lies under the first sheet.
fn shelf() -> (Document<MockKernel>, Value, Value) {
    let mut doc = design();
    let joist = |doc: &mut Document<MockKernel>, x: f64| {
        place(
            doc,
            json!({"part": part("beam148"), "at": {"point": [x, 0.0, 0.0]},
                   "to": {"point": [x, 2000.0, 0.0]}, "lie": "edge"}),
        )
    };
    let j1 = joist(&mut doc, 0.0);
    let j2 = joist(&mut doc, 1000.0);
    joist(&mut doc, 2000.0);
    let top = mount(&doc, &j1, "face_xp");
    let lying = command(
        &mut doc,
        json!({"cmd": "build_panel", "part": part("plywood"),
               "at": {"occurrence": j1["occurrence"], "geometry": top}, "thickness": 18}),
    )
    .unwrap();
    let side = mount(&doc, &j2, "face_yp");
    let standing = command(
        &mut doc,
        json!({"cmd": "build_panel", "part": part("plywood"),
               "at": {"occurrence": j2["occurrence"], "geometry": side}, "thickness": 18}),
    )
    .unwrap();
    all_ok(&doc);
    (doc, lying, standing)
}

/// The box of a BUILD part's bodies in the design.
fn world_box(doc: &Document<MockKernel>, part: &Value) -> BoundingBox {
    let local = doc.part_bounds(component(part)).unwrap();
    moved_box(&local, &placed(doc, occurrence(part)))
}

/// A part's cuts as boxes in the design, with their kinds.
fn cuts(doc: &Document<MockKernel>, part: &Value) -> Vec<(String, BoundingBox)> {
    let Some(FeatureDef::DerivedPart(d)) =
        doc.feature(derived(doc, component(part))).map(|e| &e.def)
    else {
        panic!("no derived part");
    };
    let at = placed(doc, occurrence(part));
    let value = |id| doc.parameters().value(id).unwrap();
    d.cuts
        .iter()
        .map(|c| {
            let origin = c.origin.map(value);
            let size = c.size.map(value);
            let z = cross(c.x, c.y);
            let mut corners = Vec::new();
            for i in 0..8 {
                let k = [i & 1, (i >> 1) & 1, (i >> 2) & 1].map(|b| b as f64);
                corners.push(at.apply_point(std::array::from_fn(|j| {
                    origin[j]
                        + k[0] * size[0] * c.x[j]
                        + k[1] * size[1] * c.y[j]
                        + k[2] * size[2] * z[j]
                })));
            }
            let min =
                std::array::from_fn(|j| corners.iter().map(|p| p[j]).fold(f64::INFINITY, f64::min));
            let max = std::array::from_fn(|j| {
                corners
                    .iter()
                    .map(|p| p[j])
                    .fold(f64::NEG_INFINITY, f64::max)
            });
            (c.kind.clone(), BoundingBox { min, max })
        })
        .collect()
}

/// A part's size values.
fn values(doc: &Document<MockKernel>, part: &Value) -> std::collections::BTreeMap<String, f64> {
    let info = doc.part_info(component(part)).unwrap();
    part_values(info.def.as_ref().unwrap(), doc.parameters())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Whether a box is `min` to `max` within a micrometre.
fn spans(b: &BoundingBox, min: [f64; 3], max: [f64; 3]) -> bool {
    (0..3).all(|i| near(b.min[i], min[i]) && near(b.max[i], max[i]))
}

#[test]
fn a_standing_panel_in_a_dado_grows_by_its_depth_and_the_other_panel_is_cut() {
    let (mut doc, lying, standing) = shelf();
    let before = world_box(&doc, &standing);
    assert!(
        near(before.min[2], -74.0) && near(before.max[2], 74.0),
        "{before:?}"
    );
    assert!(near(values(&doc, &standing)["H"], 148.0));
    let answer = command(
        &mut doc,
        json!({"cmd": "build_panel_joint", "panel": standing["component"],
               "into": lying["component"], "kind": "dado", "depth": 6}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(answer["kind"], "dado");
    assert_eq!(answer["parameter"], "H", "{answer}");
    assert_eq!(answer["size"], 154.0);
    // The size is part of the panel: 6 mm more, its bottom edge where it
    // was, its top 6 mm up into the other sheet.
    assert!(near(values(&doc, &standing)["H"], 154.0));
    let after = world_box(&doc, &standing);
    assert!(
        spans(
            &after,
            [before.min[0], before.min[1], -74.0],
            [before.max[0], before.max[1], 80.0]
        ),
        "{after:?}"
    );
    // The lying sheet's dado: the standing sheet's edge grown by 0.1 mm on
    // each side and at the bottom, open past the sheet's ends along Y, from
    // 1 mm below its face.
    assert_eq!(answer["cut"]["kind"], "dado");
    assert_eq!(
        answer["cut"]["size"],
        json!([2002.0, 18.2, 7.1]),
        "{answer}"
    );
    let lying_cuts = cuts(&doc, &lying);
    assert_eq!(lying_cuts.len(), 1);
    assert_eq!(lying_cuts[0].0, "dado");
    assert!(
        spans(
            &lying_cuts[0].1,
            [before.min[0] - 0.1, -1.0, 73.0],
            [before.max[0] + 0.1, 2001.0, 80.1]
        ),
        "{:?}",
        lying_cuts[0].1
    );
    assert!(cuts(&doc, &standing).is_empty());
    // One undo step takes it all back.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    assert!(near(values(&doc, &standing)["H"], 148.0));
    assert!(cuts(&doc, &lying).is_empty());
    let undone = world_box(&doc, &standing);
    assert!(spans(&undone, before.min, before.max), "{undone:?}");
}

#[test]
fn a_tongue_grows_out_of_the_panel_into_a_groove() {
    let (mut doc, lying, standing) = shelf();
    let before = world_box(&doc, &standing);
    let answer = command(
        &mut doc,
        json!({"cmd": "build_panel_joint", "panel": standing["component"],
               "into": lying["component"], "kind": "tongue_and_groove", "depth": 8,
               "thickness": 6, "clearance": 0.2}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(answer["size"], 156.0);
    // The groove: the tongue 6 thick in the panel's middle, 0.2 mm larger
    // on each side and at the bottom.
    assert_eq!(answer["cut"]["kind"], "groove");
    assert_eq!(answer["cut"]["size"], json!([2002.0, 6.4, 9.2]), "{answer}");
    let middle = (before.min[0] + before.max[0]) / 2.0;
    let groove = &cuts(&doc, &lying)[0].1;
    assert!(
        spans(
            groove,
            [middle - 3.2, -1.0, 73.0],
            [middle + 3.2, 2001.0, 82.2]
        ),
        "{groove:?}"
    );
    // The panel grew 8 mm up and lost the shoulders beside the tongue: 6
    // mm on each side, from its old top edge. Its design's box (a rectangle
    // W x H from its corner, t thick) where it is placed now: the mock
    // kernel's box of a body with cuts takes in the cutting boxes too.
    assert!(near(values(&doc, &standing)["H"], 156.0));
    let design = BoundingBox {
        min: [0.0; 3],
        max: [2000.0, 156.0, 18.0],
    };
    let after = moved_box(&design, &placed(&doc, occurrence(&standing)));
    assert!(
        near(after.min[2], -74.0) && near(after.max[2], 82.0),
        "{after:?}"
    );
    let shoulders = cuts(&doc, &standing);
    assert_eq!(shoulders.len(), 2);
    assert_eq!(answer["shoulders"].as_array().unwrap().len(), 2);
    for (kind, b) in &shoulders {
        assert_eq!(kind, "tongue");
        assert!(near(b.min[2], 74.0) && near(b.max[2], 83.0), "{b:?}");
        assert!(near(b.min[1], -1.0) && near(b.max[1], 2001.0), "{b:?}");
        assert!(near(b.max[0] - b.min[0], 7.0), "{b:?}");
    }
    let mut xs: Vec<f64> = shoulders.iter().map(|(_, b)| b.min[0]).collect();
    xs.sort_by(f64::total_cmp);
    assert!(
        near(xs[0], before.min[0] - 1.0) && near(xs[1], middle + 3.0),
        "{xs:?}"
    );
}

#[test]
fn a_panel_flush_with_the_other_sheets_edge_goes_into_a_rabbet() {
    // Joists on edge along Y at x 0, 1000 and 1018 (the last one's top from
    // x 994 to 1042); a sheet on the tops of the first and the last only
    // (`faces`): x -24 to 1042. A sheet on the middle joist's side stands
    // from x 1024 to 1042: its outer face flush with the lying sheet's edge.
    let mut doc = design();
    let joist = |doc: &mut Document<MockKernel>, x: f64| {
        place(
            doc,
            json!({"part": part("beam148"), "at": {"point": [x, 0.0, 0.0]},
                   "to": {"point": [x, 2000.0, 0.0]}, "lie": "edge"}),
        )
    };
    let j1 = joist(&mut doc, 0.0);
    let j2 = joist(&mut doc, 1000.0);
    let j3 = joist(&mut doc, 1018.0);
    let top = mount(&doc, &j1, "face_xp");
    let other_top = mount(&doc, &j3, "face_xp");
    let lying = command(
        &mut doc,
        json!({"cmd": "build_panel", "part": part("plywood"),
               "at": {"occurrence": j1["occurrence"], "geometry": top},
               "faces": [{"occurrence": j3["occurrence"], "geometry": other_top}],
               "thickness": 18}),
    )
    .unwrap();
    let side = mount(&doc, &j2, "face_yp");
    let standing = command(
        &mut doc,
        json!({"cmd": "build_panel", "part": part("plywood"),
               "at": {"occurrence": j2["occurrence"], "geometry": side}, "thickness": 18}),
    )
    .unwrap();
    all_ok(&doc);
    let sheet = world_box(&doc, &lying);
    assert!(
        near(sheet.min[0], -24.0) && near(sheet.max[0], 1042.0),
        "{sheet:?}"
    );
    let before = world_box(&doc, &standing);
    assert!(
        near(before.min[0], 1024.0) && near(before.max[0], 1042.0),
        "{before:?}"
    );
    let answer = command(
        &mut doc,
        json!({"cmd": "build_panel_joint", "panel": standing["component"],
               "into": lying["component"], "kind": "rabbet", "depth": 6}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(answer["kind"], "rabbet");
    assert_eq!(answer["size"], 154.0);
    // The standing sheet 6 mm higher, its bottom edge where it was.
    let after = world_box(&doc, &standing);
    assert!(
        near(after.min[2], -74.0) && near(after.max[2], 80.0),
        "{after:?}"
    );
    // The lying sheet's rabbet: from the clearance inside the standing
    // sheet's inner face out past the lying sheet's edge (open there), the
    // joint depth and the clearance deep from 1 mm below its face.
    let lying_cuts = cuts(&doc, &lying);
    assert_eq!(lying_cuts.len(), 1);
    assert_eq!(lying_cuts[0].0, "rabbet");
    let rabbet = &lying_cuts[0].1;
    assert!(near(rabbet.min[0], 1023.9), "{rabbet:?}");
    assert!(rabbet.max[0] > 1042.0 + 0.5, "{rabbet:?}");
    assert!(
        near(rabbet.min[2], 73.0) && near(rabbet.max[2], 80.1),
        "{rabbet:?}"
    );
    assert!(cuts(&doc, &standing).is_empty());
}

#[test]
fn panel_joints_are_refused_in_words_and_change_nothing() {
    let (mut doc, lying, standing) = shelf();
    let revision = doc.revision();
    let refused = |doc: &mut Document<MockKernel>, fields: Value| {
        let mut fields = fields;
        fields["cmd"] = json!("build_panel_joint");
        command(doc, fields).unwrap_err()
    };
    let (s, l) = (standing["component"].clone(), lying["component"].clone());
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": s, "kind": "dado", "depth": 6}),
    );
    assert!(e.contains("two different parts"), "{e}");
    // The lying sheet's edges meet nothing of the standing one.
    let e = refused(
        &mut doc,
        json!({"panel": l, "into": s, "kind": "dado", "depth": 6}),
    );
    assert!(e.contains("does not meet the other part"), "{e}");
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "dado", "depth": 18}),
    );
    assert!(e.contains("goes through the other part"), "{e}");
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "dado", "depth": 0}),
    );
    assert!(e.contains("greater than zero"), "{e}");
    // The standing sheet stands in the middle of the lying one, away from
    // its edges.
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "rabbet", "depth": 6}),
    );
    assert!(e.contains("flush with that edge"), "{e}");
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "tongue_and_groove", "depth": 6}),
    );
    assert!(e.contains("needs a thickness"), "{e}");
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "tongue_and_groove", "depth": 6, "thickness": 18}),
    );
    assert!(e.contains("thinner than the panel"), "{e}");
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "tongue_and_groove", "depth": 6,
               "thickness": 6, "offset_thickness": 7}),
    );
    assert!(e.contains("past the panel's face"), "{e}");
    let e = refused(
        &mut doc,
        json!({"panel": s, "into": l, "kind": "dado", "depth": 6, "thickness": 6}),
    );
    assert!(e.contains("does not use the field thickness"), "{e}");
    assert_eq!(doc.revision(), revision);
    assert!(cuts(&doc, &lying).is_empty());
}

/// The cut list's sheet row of a part.
fn sheet_of(list: &Value, part: &Value) -> Value {
    list["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| {
            s["components"]
                .as_array()
                .unwrap()
                .contains(&part["component"])
        })
        .cloned()
        .unwrap_or_else(|| panic!("no sheet row of {}: {list}", part["component"]))
}

#[test]
fn the_cut_list_lists_the_panels_as_cut_with_their_grain() {
    let (mut doc, lying, standing) = shelf();
    command(
        &mut doc,
        json!({"cmd": "build_panel_joint", "panel": standing["component"],
               "into": lying["component"], "kind": "dado", "depth": 6}),
    )
    .unwrap();
    let list = query(&doc, json!({"query": "build_cut_list"}));
    assert_eq!(list["sheets"].as_array().unwrap().len(), 2, "{list}");
    // The standing panel as cut: its height with the part in the dado, the
    // grain along its longer side, its volume, board feet and mass.
    let s = sheet_of(&list, &standing);
    assert!(near(s["width"].as_f64().unwrap(), 2000.0), "{s}");
    assert!(near(s["height"].as_f64().unwrap(), 154.0), "{s}");
    assert!(near(s["thickness"].as_f64().unwrap(), 18.0), "{s}");
    assert_eq!(s["grain"], "width");
    assert_eq!(s["grain_set"], false);
    assert_eq!(s["material"]["product"], "plywood");
    assert!(near(s["area"].as_f64().unwrap(), 0.308), "{s}");
    assert!(near(s["volume"].as_f64().unwrap(), 0.005544), "{s}");
    assert!(
        (s["board_feet"].as_f64().unwrap() - 0.005544 * 423.776).abs() < 1e-3,
        "{s}"
    );
    assert!(near(s["mass"].as_f64().unwrap(), 3.3264), "{s}");
    assert!(s["machining"].as_array().unwrap().is_empty(), "{s}");
    // The lying one: its dado among its machining, the grain along its
    // height (2048 across the joists).
    let l = sheet_of(&list, &lying);
    assert_eq!(l["grain"], "height");
    assert_eq!(l["machining"][0]["kind"], "dado", "{l}");
    assert_eq!(l["machining"][0]["with"], standing["component"]);
    // Not among the other parts.
    assert!(
        !list["other"].as_array().unwrap().iter().any(
            |r| r["component"] == lying["component"] || r["component"] == standing["component"]
        )
    );
    // The grain turned on the lying panel, then back to its longer side.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": "width"}),
    )
    .unwrap();
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let l = sheet_of(&list, &lying);
    assert_eq!(
        (l["grain"].clone(), l["grain_set"].clone()),
        (json!("width"), json!(true))
    );
    let parts = query(&doc, json!({"query": "build_parts"}));
    let p = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == lying["component"])
        .unwrap()
        .clone();
    assert_eq!(p["grain"], json!({"along": "width", "set": true}));
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": null}),
    )
    .unwrap();
    let list = query(&doc, json!({"query": "build_cut_list"}));
    assert_eq!(sheet_of(&list, &lying)["grain"], "height");
    // Refused in words: another direction, a part that is no panel.
    let e = command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": "sideways"}),
    )
    .unwrap_err();
    assert!(e.contains("width or height"), "{e}");
    let joist = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "timber")
        .unwrap()["component"]
        .clone();
    let e = command(
        &mut doc,
        json!({"cmd": "build_edit", "component": joist, "grain": "width"}),
    )
    .unwrap_err();
    assert!(e.contains("only a panel"), "{e}");
}
