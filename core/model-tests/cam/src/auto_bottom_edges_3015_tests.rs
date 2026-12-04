// SPDX-License-Identifier: MIT
//! Auto Bottom of an Inside or Outside Contour on picked edges only
//! (mitcad#3015): the depth of the opening beside the edges. A 10 mm
//! block with a 4 mm blind pocket, a through-slot and a pocket whose floor
//! steps under its edges (the mock's openings stand for the cuts): the
//! top or the lower edges of the pocket give its floor, those of the slot
//! and of the block's outside the stock's bottom; picks that disagree, or
//! a floor that changes along an edge, are refused in words, as are
//! edges cut on the side away from their opening. On the Line, mixed
//! picks and an explicit Bottom keep their rules, and the panel and
//! Generate give the same value and source.

use serde_json::{Value, json};

use mitcad_model::kernel::{Curve3, Plane};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, EdgeName, FaceName};

use super::{TOP, assert_depths, assert_resolved, auto_bottom, contour, near, rectangle};
use super::{command, query, router};

const POCKET: ([f64; 2], [f64; 2]) = ([5.0, 5.0], [25.0, 20.0]);
const SLOT: ([f64; 2], [f64; 2]) = ([35.0, 5.0], [55.0, 20.0]);
const STEPPED: ([f64; 2], [f64; 2]) = ([5.0, 25.0], [25.0, 35.0]);
const BLOCK: ([f64; 2], [f64; 2]) = ([0.0, 0.0], [60.0, 40.0]);

const NO_SINGLE_DEPTH: &str = "Auto Bottom finds no single depth under the picked edges. Set Bottom explicitly for this selection.";
const OTHER_SIDE: &str = "The opening beside the picked edges is on the other side of the contour. Choose the other side, or set Bottom explicitly for this selection.";

/// The four edges round `(min, max)` at height `z` (model), each between
/// `level` and a wall face of feature `feature`, their lines given to the
/// mock; their names.
fn edges(
    kernel: &MockKernel,
    feature: u32,
    level: &str,
    (min, max): ([f64; 2], [f64; 2]),
    z: f64,
) -> Vec<String> {
    let corners = [
        [min[0], min[1], z],
        [max[0], min[1], z],
        [max[0], max[1], z],
        [min[0], max[1], z],
    ];
    (0..4)
        .map(|i| {
            let level: FaceName = level.parse().unwrap();
            let wall: FaceName = format!("F{feature}:side{i}").parse().unwrap();
            let name = EdgeName::new(level, wall).to_string();
            kernel.named_curves.borrow_mut().insert(
                name.clone(),
                Curve3::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                },
            );
            name
        })
        .collect()
}

/// The picked edges of the block, by what they are.
struct Picks {
    pocket_top: Vec<String>,
    pocket_floor: Vec<String>,
    slot_top: Vec<String>,
    slot_bottom: Vec<String>,
    stepped_top: Vec<String>,
    outside_top: Vec<String>,
}

/// The block (60 x 40 x 10 mm, its top the stock's) with its openings:
/// the pocket's floor 4 mm down, the slot through, and the stepped
/// pocket's floor 4 mm down but 6 mm in a band across it, away from the
/// middles of its edges.
fn block() -> (Document<MockKernel>, Picks) {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.measures_selections.set(true);
    kernel.box_faces.set(true);
    kernel.side_planes.borrow_mut().insert(
        TOP.into(),
        Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(TOP.into(), rectangle(TOP, BLOCK.0, BLOCK.1, 10.0));
    kernel.openings.borrow_mut().extend([
        (POCKET.0, POCKET.1, Some(6.0)),
        (SLOT.0, SLOT.1, None),
        ([16.0, 25.0], [19.0, 35.0], Some(4.0)),
        (STEPPED.0, STEPPED.1, Some(6.0)),
    ]);
    let picks = Picks {
        pocket_top: edges(&kernel, 2, TOP, POCKET, 10.0),
        pocket_floor: edges(&kernel, 2, "F2:bottom", POCKET, 6.0),
        slot_top: edges(&kernel, 3, TOP, SLOT, 10.0),
        slot_bottom: edges(&kernel, 3, "F1:bottom", SLOT, 0.0),
        stepped_top: edges(&kernel, 4, TOP, STEPPED, 10.0),
        outside_top: edges(&kernel, 1, TOP, BLOCK, 10.0),
    };
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 60, "width": 40, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    (doc, picks)
}

fn picked(edges: &[String]) -> Value {
    json!({"kind": "edges", "body": "F1.b0", "edges": edges})
}

fn refused(answer: &Value, words: &str) {
    assert_eq!(answer["error"], words, "{answer}");
    assert!(answer.get("resolved_bottom").is_none(), "{answer}");
}

#[test]
fn edges_beside_an_opening_take_its_floor_or_cut_through() {
    let (doc, picks) = block();
    let inside = |edges: &[String]| contour("Contour", "inside", vec![picked(edges)]);
    // The blind pocket: its top edges and its floor edges.
    assert_resolved(
        &auto_bottom(&doc, inside(&picks.pocket_top), None),
        -4.0,
        "picked_floor",
    );
    assert_resolved(
        &auto_bottom(&doc, inside(&picks.pocket_floor), None),
        -4.0,
        "picked_floor",
    );
    // The through-slot: its top edges and its bottom edges.
    assert_resolved(
        &auto_bottom(&doc, inside(&picks.slot_top), None),
        -10.0,
        "stock_cutout",
    );
    assert_resolved(
        &auto_bottom(&doc, inside(&picks.slot_bottom), None),
        -10.0,
        "stock_cutout",
    );
    // The block's outside top edges: a cut-out.
    let outside = contour("Cut-out", "outside", vec![picked(&picks.outside_top)]);
    assert_resolved(&auto_bottom(&doc, outside, None), -10.0, "stock_cutout");
}

#[test]
fn edges_at_different_depths_or_on_the_wrong_side_are_refused() {
    let (doc, picks) = block();
    // The pocket and the slot together, as one input and as two.
    let both: Vec<String> = picks
        .pocket_top
        .iter()
        .chain(&picks.slot_top)
        .cloned()
        .collect();
    let one = contour("Both", "inside", vec![picked(&both)]);
    refused(&auto_bottom(&doc, one, None), NO_SINGLE_DEPTH);
    let two = contour(
        "Both",
        "inside",
        vec![picked(&picks.pocket_top), picked(&picks.slot_top)],
    );
    refused(&auto_bottom(&doc, two, None), NO_SINGLE_DEPTH);
    // A floor that steps along the edges (not at their middles).
    let stepped = contour("Stepped", "inside", vec![picked(&picks.stepped_top)]);
    refused(&auto_bottom(&doc, stepped, None), NO_SINGLE_DEPTH);
    // The slot's edges cut on the outside: the part's side.
    let wrong = contour("Wrong side", "outside", vec![picked(&picks.slot_top)]);
    refused(&auto_bottom(&doc, wrong, None), OTHER_SIDE);
    // The block's outside cut on the inside.
    let wrong = contour("Wrong side", "inside", vec![picked(&picks.outside_top)]);
    refused(&auto_bottom(&doc, wrong, None), OTHER_SIDE);
}

#[test]
fn on_the_line_mixed_picks_and_an_explicit_bottom_keep_their_rules() {
    let (doc, picks) = block();
    let general = |answer: Value| {
        let error = answer["error"]
            .as_str()
            .unwrap_or_else(|| panic!("{answer}"));
        assert!(
            error.starts_with(
                "Auto Bottom needs level floor faces, edges beside an opening, or an outside contour on a top face."
            ),
            "{error}"
        );
    };
    let on = contour("Engrave", "on", vec![picked(&picks.slot_top)]);
    general(auto_bottom(&doc, on, None));
    let face = json!({"kind": "face", "body": "F1.b0", "face": TOP});
    let mixed = contour("Mixed", "inside", vec![picked(&picks.pocket_top), face]);
    general(auto_bottom(&doc, mixed, None));
    let mut explicit = contour("Slot", "inside", vec![picked(&picks.slot_top)]);
    explicit["depths"] = json!({"bottom": -2});
    assert_resolved(&auto_bottom(&doc, explicit, None), -2.0, "explicit");
}

#[test]
fn the_panel_and_generate_agree_on_the_depth_of_edges() {
    let (mut doc, picks) = block();
    let slot = contour("Slot", "inside", vec![picked(&picks.slot_top)]);
    let values = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": slot.clone()}),
    )["values"]
        .clone();
    assert_eq!(values["bottom"]["source"], "stock_cutout", "{values}");
    near(values["bottom"]["value"].as_f64().unwrap(), -10.0);
    for operation in [
        slot,
        contour("Pocket", "inside", vec![picked(&picks.pocket_floor)]),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    assert_depths(
        &mut doc,
        &[
            ("Slot", -10.0, Some("stock_cutout")),
            ("Pocket", -4.0, Some("picked_floor")),
        ],
    );
}

/// One edge alone is an open outline (GitHub mitcad/Mitcad#1027,
/// mitcad#3351; the contributor's test, GitHub mitcad/Mitcad#1132): cut
/// Outside, the tool runs on its side away from the part, the opening's,
/// and Auto Bottom takes the depth there; cut Inside, it runs on the
/// part's side and is refused as the other side.
#[test]
fn an_open_chain_of_edges_cut_outside_takes_the_depth_of_its_opening() {
    let (doc, picks) = block();
    let one =
        |edge: &String, side: &str| contour("Open", side, vec![picked(std::slice::from_ref(edge))]);
    // One side of the block: the waste round it, through.
    assert_resolved(
        &auto_bottom(&doc, one(&picks.outside_top[1], "outside"), None),
        -10.0,
        "stock_cutout",
    );
    // One wall of the blind pocket: its floor.
    assert_resolved(
        &auto_bottom(&doc, one(&picks.pocket_top[0], "outside"), None),
        -4.0,
        "picked_floor",
    );
    // One wall of the through-slot: through.
    assert_resolved(
        &auto_bottom(&doc, one(&picks.slot_top[2], "outside"), None),
        -10.0,
        "stock_cutout",
    );
    // Two sides of the block as one open chain.
    let chain = contour("Open", "outside", vec![picked(&picks.outside_top[1..3])]);
    assert_resolved(&auto_bottom(&doc, chain, None), -10.0, "stock_cutout");
    // Inside: the part's side, away from the opening.
    refused(
        &auto_bottom(&doc, one(&picks.outside_top[1], "inside"), None),
        OTHER_SIDE,
    );
}

/// An open outline is checked on the side it is cut on (mitcad#3351 with
/// mitcad#3018's Flipped Outlines): Outside flipped to the part's side is
/// refused as the other side; Inside flipped away from the part takes the
/// opening's depth.
#[test]
fn an_open_outline_is_checked_on_its_flipped_side() {
    let (doc, picks) = block();
    let flipped = |side: &str| {
        let mut op = contour(
            "Open",
            side,
            vec![picked(std::slice::from_ref(&picks.outside_top[1]))],
        );
        op["flipped_outlines"] = json!([1]);
        op
    };
    refused(&auto_bottom(&doc, flipped("outside"), None), OTHER_SIDE);
    assert_resolved(
        &auto_bottom(&doc, flipped("inside"), None),
        -10.0,
        "stock_cutout",
    );
}

/// The panel and Generate agree on an open edge's depth (mitcad#3351).
#[test]
fn the_panel_and_generate_agree_on_an_open_edge() {
    let (mut doc, picks) = block();
    let side = contour(
        "Side",
        "outside",
        vec![picked(std::slice::from_ref(&picks.outside_top[1]))],
    );
    let values = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": side.clone()}),
    )["values"]
        .clone();
    assert_eq!(values["bottom"]["source"], "stock_cutout", "{values}");
    near(values["bottom"]["value"].as_f64().unwrap(), -10.0);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": side}),
    );
    assert_depths(&mut doc, &[("Side", -10.0, Some("stock_cutout"))]);
}
