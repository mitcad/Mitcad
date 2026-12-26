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
use mitcad_model_api::DocumentApi;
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
    // Without a nest each says so with an empty `nested` (mitcad#2604). A
    // panel laid out by Nest Parts is `cli.build_panel_nest`'s, on the
    // geometry kernel.
    assert_eq!(s["nested"], json!([]), "{s}");
    assert_eq!(l["nested"], json!([]), "{l}");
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

#[test]
fn the_cut_list_gives_rough_sizes_and_costs_when_asked() {
    // mitcad#2604, step 5: the shelf's two sheets and its joists, with an
    // allowance of 50 along the grain, 10 across it and 2 to the
    // thickness, and prices of 10 a square metre and 3 a running metre.
    let (doc, lying, standing) = shelf();
    let plain = query(&doc, json!({"query": "build_cut_list"}));
    assert!(plain.get("cost").is_none(), "{plain}");
    assert!(sheet_of(&plain, &standing).get("rough").is_none());
    let list = query(
        &doc,
        json!({"query": "build_cut_list",
               "allowance": {"length": 50, "width": 10, "thickness": 2},
               "prices": [{"per": "m2", "price": 10}, {"per": "m", "price": 3}]}),
    );
    // The standing sheet's grain runs along its width (2000 x 148), the
    // lying one's along its height (2000 x 2048).
    // Within a micrometre: the sheets' sizes come from the placed boxes.
    let rough = |sheet: &Value, expected: [f64; 3]| {
        for (key, value) in ["width", "height", "thickness"].into_iter().zip(expected) {
            assert!(
                near(sheet["rough"][key].as_f64().unwrap(), value),
                "{key}: {sheet}"
            );
        }
    };
    let s = sheet_of(&list, &standing);
    rough(&s, [2050.0, 158.0, 20.0]);
    assert!(near(s["cost"].as_f64().unwrap(), 2.96), "{s}");
    let l = sheet_of(&list, &lying);
    rough(&l, [2010.0, 2098.0, 20.0]);
    assert!(near(l["cost"].as_f64().unwrap(), 40.96), "{l}");
    // The joists: rough by their length and section; no square metres, so
    // the running metres' price.
    let rows = list["rows"].as_array().unwrap();
    assert!(!rows.is_empty(), "{list}");
    let mut total = 2.96 + 40.96;
    for row in rows {
        let length = row["length"].as_f64().unwrap();
        let quantity = row["quantity"].as_f64().unwrap();
        assert!(
            near(row["rough"]["length"].as_f64().unwrap(), length + 50.0),
            "{row}"
        );
        assert!(
            near(row["rough"]["width"].as_f64().unwrap(), 158.0),
            "{row}"
        );
        assert!(
            near(row["rough"]["thickness"].as_f64().unwrap(), 50.0),
            "{row}"
        );
        let cost = row["cost"].as_f64().unwrap();
        assert!(near(cost, length * quantity / 1000.0 * 3.0), "{row}");
        total += cost;
    }
    assert!(near(list["cost"].as_f64().unwrap(), total), "{list}");
    // Allowances and prices below zero are refused.
    for bad in [
        json!({"query": "build_cut_list", "allowance": {"length": -1}}),
        json!({"query": "build_cut_list", "prices": [{"per": "m3", "price": -5}]}),
    ] {
        assert!(doc.query(&bad.to_string()).is_err(), "{bad}");
    }
}

/// Edge banding (mitcad#2604, step 5): `build_edit`'s `edge_banding` on
/// the standing panel (2000 wide, 148 high, 18 thick), its edges kept in
/// their order; the cut list gives the size to cut before banding (each
/// band's thickness off across the edges it is on), the bands' length and
/// its total; `build_parts` the banding; refusals in words change nothing;
/// null takes it off.
#[test]
fn edge_banding_gives_the_size_to_cut_and_the_bands_length() {
    let (mut doc, _lying, standing) = shelf();
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": standing["component"],
               "edge_banding": {"edges": ["height_2", "width_2", "height_1"], "thickness": 2}}),
    )
    .unwrap();
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let s = sheet_of(&list, &standing);
    assert_eq!(
        s["edge_banding"],
        json!({"edges": ["width_2", "height_1", "height_2"], "thickness": 2.0}),
        "{s}"
    );
    assert!(near(s["width"].as_f64().unwrap(), 2000.0), "{s}");
    assert!(near(s["cut_width"].as_f64().unwrap(), 1996.0), "{s}");
    assert!(near(s["cut_height"].as_f64().unwrap(), 146.0), "{s}");
    assert!(near(s["banding_length"].as_f64().unwrap(), 2296.0), "{s}");
    assert!(
        near(
            list["sheet_totals"]["banding_length"].as_f64().unwrap(),
            2296.0
        ),
        "{list}"
    );
    // The rough size from the size to cut.
    let rough = query(
        &doc,
        json!({"query": "build_cut_list", "allowance": {"length": 10, "width": 4}}),
    );
    let r = &sheet_of(&rough, &standing)["rough"];
    assert!(near(r["width"].as_f64().unwrap(), 2006.0), "{r}");
    assert!(near(r["height"].as_f64().unwrap(), 150.0), "{r}");
    let parts = query(&doc, json!({"query": "build_parts"}));
    let p = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == standing["component"])
        .unwrap()
        .clone();
    assert_eq!(p["edge_banding"]["thickness"], json!(2.0), "{p}");
    // The thickness 1 mm when left out.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": standing["component"],
               "edge_banding": {"edges": ["width_1"]}}),
    )
    .unwrap();
    let s = sheet_of(&query(&doc, json!({"query": "build_cut_list"})), &standing);
    assert!(near(s["cut_height"].as_f64().unwrap(), 147.0), "{s}");
    assert!(near(s["cut_width"].as_f64().unwrap(), 2000.0), "{s}");
    assert!(near(s["banding_length"].as_f64().unwrap(), 2000.0), "{s}");
    // Refused in words, nothing changed.
    let joist = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "timber")
        .unwrap()["component"]
        .clone();
    for (edit, words) in [
        (
            json!({"cmd": "build_edit", "component": standing["component"],
                   "edge_banding": {"edges": ["front"]}}),
            "along its width or its height",
        ),
        (
            json!({"cmd": "build_edit", "component": standing["component"],
                   "edge_banding": {"edges": ["width_1"], "thickness": 0}}),
            "at most 10 mm",
        ),
        (
            json!({"cmd": "build_edit", "component": standing["component"],
                   "edge_banding": {"edges": ["width_1"], "thickness": 12}}),
            "at most 10 mm",
        ),
        (
            json!({"cmd": "build_edit", "component": joist, "edge_banding": {"edges": ["width_1"]}}),
            "only a panel",
        ),
    ] {
        let e = command(&mut doc, edit.clone()).unwrap_err();
        assert!(e.contains(words), "{edit}: {e}");
    }
    let s = sheet_of(&query(&doc, json!({"query": "build_cut_list"})), &standing);
    assert_eq!(s["edge_banding"]["edges"], json!(["width_1"]), "{s}");
    // Null, or no edges, takes it off.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": standing["component"], "edge_banding": null}),
    )
    .unwrap();
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let s = sheet_of(&list, &standing);
    assert_eq!(s["edge_banding"], Value::Null, "{s}");
    assert!(near(s["cut_height"].as_f64().unwrap(), 148.0), "{s}");
    assert!(near(s["banding_length"].as_f64().unwrap(), 0.0), "{s}");
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": standing["component"],
               "edge_banding": {"edges": ["width_1"]}}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": standing["component"],
               "edge_banding": {"edges": []}}),
    )
    .unwrap();
    let s = sheet_of(&query(&doc, json!({"query": "build_cut_list"})), &standing);
    assert_eq!(s["edge_banding"], Value::Null, "{s}");
}

/// Panels nested on sheets (mitcad#2604, step 5; Nest Parts, mitcad#3362):
/// without a nest every panel row says so with an empty `nested`. A panel
/// laid out by Nest Parts is `cli.build_panel_nest`'s, on the geometry
/// kernel: the mock kernel's faces of a panel (a derived part's, renamed)
/// are no planes to it, so Nest Parts finds no face to lay one by.
#[test]
fn the_cut_list_names_where_a_panel_lies_on_a_nest() {
    let (doc, lying, standing) = shelf();
    let list = query(&doc, json!({"query": "build_cut_list"}));
    for part in [&lying, &standing] {
        let s = sheet_of(&list, part);
        assert_eq!(s["nested"], json!([]), "{s}");
    }
}

/// The `grain` the `bodies` query gives a body of a panel.
fn body_grain(doc: &Document<MockKernel>, part: &Value) -> Vec<Value> {
    let bodies = query(doc, json!({"query": "bodies"}));
    let of_part: Vec<Value> = bodies
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["component"] == part["component"])
        .map(|b| b.get("grain").cloned().unwrap_or(Value::Null))
        .collect();
    assert!(!of_part.is_empty(), "no body of {part}: {bodies}");
    of_part
}

/// A panel's own grain in the view (mitcad#2604, step 4): the `bodies`
/// query gives its bodies the way the grain runs, as a direction in their
/// coordinates (its design's x for `width`, y for `height`), which the
/// views lay their wood textures along; none while it runs along the
/// longer side, and none for a joist. One undo takes it back.
#[test]
fn the_bodies_query_gives_a_panels_own_grain_for_the_view() {
    let (mut doc, lying, standing) = shelf();
    assert_eq!(body_grain(&doc, &lying), vec![Value::Null]);
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": "height"}),
    )
    .unwrap();
    assert_eq!(body_grain(&doc, &lying), vec![json!([0.0, 1.0, 0.0])]);
    // The other panel keeps its own rule.
    assert_eq!(body_grain(&doc, &standing), vec![Value::Null]);
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": "width"}),
    )
    .unwrap();
    assert_eq!(body_grain(&doc, &lying), vec![json!([1.0, 0.0, 0.0])]);
    // As the model reads it for the USDZ export.
    let body = doc
        .bodies()
        .into_iter()
        .find(|b| {
            doc.body_component(b.uid)
                .is_some_and(|c| json!(c) == lying["component"])
        })
        .unwrap()
        .uid;
    assert_eq!(doc.body_grain(body), Some([1.0, 0.0, 0.0]));
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(body_grain(&doc, &lying), vec![json!([0.0, 1.0, 0.0])]);
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": null}),
    )
    .unwrap();
    assert_eq!(body_grain(&doc, &lying), vec![Value::Null]);
    // A joist is no panel: its grain runs along its length by its faces.
    let parts = query(&doc, json!({"query": "build_parts"}));
    let joist = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "timber")
        .unwrap()
        .clone();
    assert!(
        body_grain(&doc, &joist).iter().all(Value::is_null),
        "{joist}"
    );
}

/// A board 800 x 300 x 18 on XY: F2.b0, Body1, no Build part.
fn board() -> Document<MockKernel> {
    let mut doc = design();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 800, "height": 300},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
              "extent": {"type": "distance", "distance": 18}, "operation": "new_body"}},
        ]),
    )
    .unwrap();
    all_ok(&doc);
    doc
}

/// The first body's entry of the `bodies` query.
fn first_body(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "bodies"}))[0].clone()
}

/// A body's own grain direction (mitcad#4366): `set_body_grain` keeps a
/// direction in the body's own coordinates as a unit vector, as an undo
/// step that recomputes nothing; the same again is no step, no `along`
/// clears it, undo brings it back, and the design file keeps it. The
/// `bodies` query gives it as `grain` with `grain_own`, which the views lay
/// their wood textures along; a body without one has neither.
#[test]
fn set_body_grain_sets_clears_saves_and_undoes() {
    let mut doc = board();
    let body = first_body(&doc);
    assert_eq!(body.get("grain"), None, "{body}");
    assert_eq!(body.get("grain_own"), None, "{body}");
    assert_eq!(body.get("build_panel"), None, "{body}");
    let uid = doc.bodies()[0].uid;
    assert_eq!(doc.body_grain(uid), None);

    // Along its 300 mm edge (the sketch's y), any length.
    let result = command(
        &mut doc,
        json!({"cmd": "set_body_grain", "uid": "F2.b0", "along": [0, -300, 0]}),
    )
    .unwrap();
    assert_eq!(result["grain"], json!([0.0, -1.0, 0.0]), "{result}");
    assert_eq!(result["recomputed"], 0, "no geometry changes: {result}");
    let document = query(&doc, json!({"query": "document"}));
    assert_eq!(document["undo"], "Set Grain Direction of Body1");
    let body = first_body(&doc);
    assert_eq!(body["grain"], json!([0.0, -1.0, 0.0]), "{body}");
    assert_eq!(body["grain_own"], json!(true), "{body}");
    assert_eq!(doc.body_grain(uid), Some([0.0, -1.0, 0.0]));
    assert_eq!(doc.body_own_grain(uid), Some([0.0, -1.0, 0.0]));
    // The same again is no undo step.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "set_body_grain", "uid": "F2.b0", "along": [0, -1, 0]}),
    )
    .unwrap();
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );

    // Kept in the design file, read back the same; a direction without a
    // length is not read.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["bodies"][0]["grain"], json!([0.0, -1.0, 0.0]));
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(loaded.body_own_grain(uid), Some([0.0, -1.0, 0.0]));
    let mut zero = file.clone();
    zero["bodies"][0]["grain"] = json!([0.0, 0.0, 0.0]);
    let Err(error) = Document::from_json(&zero.to_string(), MockKernel::default()) else {
        panic!("a grain without a length was read");
    };
    assert!(error.to_string().contains("length"), "{error}");

    // Refused in words, nothing changed.
    for (set, says) in [
        (
            json!({"cmd": "set_body_grain", "uid": "F2.b0", "along": [0, 0, 0]}),
            "must have a length",
        ),
        (
            json!({"cmd": "set_body_grain", "uid": "F9.b0", "along": [1, 0, 0]}),
            "F9.b0",
        ),
    ] {
        let error = command(&mut doc, set.clone()).unwrap_err();
        assert!(error.contains(says), "{set}: {error}");
    }
    assert_eq!(doc.body_own_grain(uid), Some([0.0, -1.0, 0.0]));

    // No `along` clears it, back to the longest sides; one undo restores
    // it.
    let result = command(&mut doc, json!({"cmd": "set_body_grain", "uid": "F2.b0"})).unwrap();
    assert_eq!(result["grain"], Value::Null, "{result}");
    let document = query(&doc, json!({"query": "document"}));
    assert_eq!(document["undo"], "Clear Grain Direction of Body1");
    let body = first_body(&doc);
    assert_eq!(body.get("grain"), None, "{body}");
    assert_eq!(body.get("grain_own"), None, "{body}");
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file["bodies"][0].get("grain"), None, "{file}");
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(first_body(&doc)["grain"], json!([0.0, -1.0, 0.0]));
    // Clearing a body without one is no undo step.
    command(&mut doc, json!({"cmd": "set_body_grain", "uid": "F2.b0"})).unwrap();
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(&mut doc, json!({"cmd": "set_body_grain", "uid": "F2.b0"})).unwrap();
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
}

/// `body_grain`'s order (mitcad#4366): a body's own grain direction comes
/// before its Build panel's Grain; cleared, the panel's rules again. The
/// `bodies` query says a panel's body is a Build panel's, whose Grain the
/// panel sets (the Appearance tool leaves it out).
#[test]
fn a_bodys_own_grain_comes_before_its_panels() {
    let (mut doc, lying, _standing) = shelf();
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": lying["component"], "grain": "height"}),
    )
    .unwrap();
    let body = doc
        .bodies()
        .into_iter()
        .find(|b| {
            doc.body_component(b.uid)
                .is_some_and(|c| json!(c) == lying["component"])
        })
        .unwrap()
        .uid;
    let entry = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "bodies"}))
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["uid"] == json!(body))
            .unwrap()
            .clone()
    };
    let shown = entry(&doc);
    assert_eq!(shown["build_panel"], json!(true), "{shown}");
    assert_eq!(shown.get("grain_own"), None, "{shown}");
    assert_eq!(doc.body_grain(body), Some([0.0, 1.0, 0.0]));

    command(
        &mut doc,
        json!({"cmd": "set_body_grain", "uid": body, "along": [0, 0, 2]}),
    )
    .unwrap();
    assert_eq!(doc.body_grain(body), Some([0.0, 0.0, 1.0]));
    let shown = entry(&doc);
    assert_eq!(shown["grain"], json!([0.0, 0.0, 1.0]), "{shown}");
    assert_eq!(shown["grain_own"], json!(true), "{shown}");
    assert_eq!(body_grain(&doc, &lying), vec![json!([0.0, 0.0, 1.0])]);
    // The panel's own Grain stays as it was, for its cut list.
    let parts = query(&doc, json!({"query": "build_parts"}));
    let part = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == lying["component"])
        .unwrap()
        .clone();
    assert_eq!(part["grain"]["along"], "height", "{part}");

    command(&mut doc, json!({"cmd": "set_body_grain", "uid": body})).unwrap();
    assert_eq!(doc.body_grain(body), Some([0.0, 1.0, 0.0]));
    assert_eq!(body_grain(&doc, &lying), vec![json!([0.0, 1.0, 0.0])]);
}
