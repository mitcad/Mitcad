// SPDX-License-Identifier: MIT
//! A timber offcut after the cut that separates it (mitcad#7302): each
//! stock piece's length less its parts, the kerfs between them and one more
//! kerf from what is left, up to all of it; an exact fit needs no such cut.
//! The stock chosen stays the shortest that holds the cuts, `stock_length`
//! the longest offered. In the model and through `build_cut_list`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::CutListOptions;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::{command, design, first, part, place, query};

/// 48 x 98 timber sold in 2700 to 5400 mm, in 5400 mm only, in 4806 mm only.
const STANDARD: &str = "timber98";
const LONG_ONLY: &str = "timber98-5400";
const EXACT: &str = "timber98-4806";

/// A design with a member of the timber for each length.
fn members(timber: &str, lengths: &[f64]) -> Document<MockKernel> {
    let mut doc = design();
    for (i, length) in lengths.iter().enumerate() {
        place(
            &mut doc,
            json!({"part": part(timber), "at": {"point": [0, 200 * i, 0]}, "length": length}),
        );
    }
    doc
}

/// The design's one stock entry at a kerf, the same in the model and in the
/// query's answer.
fn stock_at(doc: &Document<MockKernel>, kerf: f64) -> Value {
    let list = doc.build_cut_list(CutListOptions { kerf });
    assert_eq!(list.stock.len(), 1, "{:?}", list.stock);
    let answer = query(doc, json!({"query": "build_cut_list", "kerf": kerf}));
    let stock = answer["stock"].as_array().unwrap();
    assert_eq!(stock.len(), 1, "{answer}");
    assert_eq!(stock[0]["offcut"], json!(list.stock[0].offcut));
    assert_eq!(stock[0]["stock_length"], json!(list.stock[0].stock_length));
    assert_eq!(answer["kerf"], json!(kerf));
    stock[0].clone()
}

/// The entry's longest length, lengths used, stock pieces and offcut.
fn assert_stock(entry: &Value, longest: f64, used: &[f64], offcut: f64) {
    assert_eq!(entry["stock_length"], json!(longest), "{entry}");
    if used.is_empty() {
        assert!(entry.get("stock_lengths").is_none(), "{entry}");
    } else {
        assert_eq!(entry["stock_lengths"], json!(used), "{entry}");
    }
    assert_eq!(entry["needed"], json!(used.len()), "{entry}");
    let left = entry["offcut"].as_f64().unwrap();
    assert!((left - offcut).abs() < 1e-6, "{offcut}: {entry}");
    assert!(left >= 0.0, "{entry}");
}

#[test]
fn the_reported_member_leaves_its_board_less_the_length_and_one_kerf() {
    // GitHub #2028: one 48 x 98 member of 1200 mm, a kerf of 6 and of 3 mm.
    let doc = members(STANDARD, &[1200.0]);
    for (kerf, offcut) in [(6.0, 1494.0), (3.0, 1497.0), (0.0, 1500.0)] {
        assert_stock(&stock_at(&doc, kerf), 5400.0, &[2700.0], offcut);
    }
    // The same from 5400 mm alone: the reporter's 5400 - 1200 - 6.
    let doc = members(LONG_ONLY, &[1200.0]);
    for (kerf, offcut) in [(6.0, 4194.0), (3.0, 4197.0), (0.0, 4200.0)] {
        assert_stock(&stock_at(&doc, kerf), 5400.0, &[5400.0], offcut);
    }
}

#[test]
fn an_exact_fit_needs_no_further_cut_and_no_longer_board() {
    let doc = members(STANDARD, &[2700.0]);
    for kerf in [6.0, 3.0, 0.0] {
        assert_stock(&stock_at(&doc, kerf), 5400.0, &[2700.0], 0.0);
    }
    // Two parts and the kerf between them fill the board.
    let doc = members(EXACT, &[2400.0, 2400.0]);
    assert_stock(&stock_at(&doc, 6.0), 4806.0, &[4806.0], 0.0);
}

#[test]
fn a_tail_narrower_than_the_blade_is_cut_away_whole() {
    // 4 mm left: less than a 6 mm blade, 1 mm more than a 3 mm one.
    let doc = members(STANDARD, &[2696.0]);
    for (kerf, offcut) in [(6.0, 0.0), (4.0, 0.0), (3.0, 1.0), (0.0, 4.0)] {
        assert_stock(&stock_at(&doc, kerf), 5400.0, &[2700.0], offcut);
    }
}

#[test]
fn every_cut_of_every_board_takes_its_kerf() {
    // Two parts on one board: 2700 - 2 x 1200 - 2 x 6.
    let doc = members(STANDARD, &[1200.0, 1200.0]);
    assert_stock(&stock_at(&doc, 6.0), 5400.0, &[2700.0], 288.0);
    // Three on one board: 2700 - 3 x 800 - 3 x 6.
    let doc = members(STANDARD, &[800.0, 800.0, 800.0]);
    assert_stock(&stock_at(&doc, 6.0), 5400.0, &[2700.0], 282.0);
    // Five on three boards: twice 3900 - 2 x 1800 - 2 x 6, then
    // 2700 - 1800 - 6.
    let doc = members(STANDARD, &[1800.0; 5]);
    let entry = stock_at(&doc, 6.0);
    assert_stock(
        &entry,
        5400.0,
        &[3900.0, 3900.0, 2700.0],
        288.0 * 2.0 + 894.0,
    );
    assert_eq!(entry["bars"], json!([2, 4, 5]));
    // An exact fit beside a board with a tail: only the tail loses a kerf.
    let doc = members(EXACT, &[2400.0, 2400.0, 2400.0]);
    assert_stock(&stock_at(&doc, 6.0), 4806.0, &[4806.0, 4806.0], 2400.0);
}

#[test]
fn a_part_longer_than_the_stock_takes_no_board_and_no_kerf() {
    let doc = members(STANDARD, &[5500.0]);
    let entry = stock_at(&doc, 6.0);
    assert_stock(&entry, 5400.0, &[], 0.0);
    assert_eq!(entry["too_long"], json!([5500.0]));
    let doc = members(STANDARD, &[5500.0, 1200.0]);
    let entry = stock_at(&doc, 6.0);
    assert_stock(&entry, 5400.0, &[2700.0], 1494.0);
    assert_eq!(entry["too_long"], json!([5500.0]));
}

#[test]
fn a_converted_member_keeps_its_offcut_and_a_profile_beside_it_its_own() {
    let mut doc = design();
    let member = place(
        &mut doc,
        json!({"part": part(STANDARD), "at": {"point": [0, 0, 0]}, "length": 1200}),
    );
    first(&mut doc, "p30", [500.0, 0.0, 0.0], 1000.0);
    let assert_both = |doc: &Document<MockKernel>| {
        let answer = query(doc, json!({"query": "build_cut_list", "kerf": 6}));
        let stock = answer["stock"].as_array().unwrap();
        assert_eq!(stock.len(), 2, "{answer}");
        assert_stock(&stock[0], 5400.0, &[2700.0], 1494.0);
        // The profile, counted as before: 6000 - 1000 - 6, no lengths used.
        assert!(stock[1].get("stock_lengths").is_none(), "{answer}");
        assert_eq!(stock[1]["stock_length"], json!(6000.0));
        assert_eq!(stock[1]["needed"], json!(1));
        assert!((stock[1]["offcut"].as_f64().unwrap() - 4994.0).abs() < 1e-6);
    };
    assert_both(&doc);
    command(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": member["component"]}),
    )
    .unwrap();
    assert_both(&doc);
}
