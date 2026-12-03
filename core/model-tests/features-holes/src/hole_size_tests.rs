// SPDX-License-Identifier: MIT
//! Clearance holes and the head recesses by screw size (mitcad#903): the
//! `hole_sizes` query's table (ISO 273, DIN 974-1 for ISO 4762 heads,
//! ISO 10642 and ISO 15065 countersinks) and holes that name their size,
//! with the mock kernel. The volumes of a clearance hole with a counterbore
//! and with a countersink on a block are in tools/cli/tests/f1_hole.json.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn size(doc: &Document<MockKernel>, size: &str) -> Value {
    let answer = query(doc, json!({"query": "hole_sizes", "size": size}));
    assert_eq!(answer["sizes"].as_array().unwrap().len(), 1, "{answer}");
    answer["sizes"][0].clone()
}

#[test]
fn the_table_gives_clearance_holes_and_head_recesses() {
    let b = block();
    let all = query(&b.doc, json!({"query": "hole_sizes"}));
    let names: Vec<&str> = all["sizes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["size"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "M1.6", "M2", "M2.5", "M3", "M4", "M5", "M6", "M8", "M10", "M12", "M14", "M16", "M20",
            "M24"
        ]
    );
    assert_eq!(
        all["fits"],
        json!([{"fit": "fine", "title": "Fine"}, {"fit": "normal", "title": "Normal"},
               {"fit": "coarse", "title": "Coarse"}])
    );
    assert_eq!(all["default_fit"], "normal");
    assert_eq!(all["default_size"], "M6");
    assert!(
        all["standards"]["clearance"]
            .as_str()
            .unwrap()
            .contains("ISO 273"),
        "{all}"
    );
    assert!(
        all["standards"]["counterbore"]
            .as_str()
            .unwrap()
            .contains("DIN 974-1"),
        "{all}"
    );
    assert!(all.get("tapped_countersink").is_none());

    // M2: ISO 273 2.2 / 2.4 / 2.6; the counterbore for its ISO 4762 head
    // 4.4, 2.2 deep; ISO 10642 has no M2, so the countersink is ISO 15065's.
    let m2 = size(&b.doc, "M2");
    assert_eq!(
        m2["clearance"],
        json!({"fine": 2.2, "normal": 2.4, "coarse": 2.6})
    );
    assert_eq!(m2["counterbore"], json!({"diameter": 4.4, "depth": 2.2}));
    assert_eq!(
        m2["counterdrill"],
        json!({"diameter": 4.4, "depth": 2.2, "angle": 90.0})
    );
    assert_eq!(m2["countersink"], json!({"diameter": 4.4, "angle": 90.0}));
    assert!(m2.get("iso_10642_head").is_none());

    // M6: 6.4 / 6.6 / 7.0; the counterbore 11, 6.4 deep; the countersink
    // the larger of ISO 10642's head (13.44) and ISO 15065's (12.6).
    let m6 = size(&b.doc, "m6");
    assert_eq!(m6["size"], "M6");
    assert_eq!(
        m6["clearance"],
        json!({"fine": 6.4, "normal": 6.6, "coarse": 7.0})
    );
    assert_eq!(m6["counterbore"], json!({"diameter": 11.0, "depth": 6.4}));
    assert_eq!(m6["countersink"], json!({"diameter": 13.44, "angle": 90.0}));
    assert_eq!(m6["iso_10642_head"], json!(13.44));
    assert_eq!(m6["iso_15065"], json!(12.6));

    // M24: 25 / 26 / 28; the counterbore 40, 24.8 deep; no countersink
    // (neither ISO 10642 nor ISO 15065 has M24).
    let m24 = size(&b.doc, "M24");
    assert_eq!(
        m24["clearance"],
        json!({"fine": 25.0, "normal": 26.0, "coarse": 28.0})
    );
    assert_eq!(m24["counterbore"], json!({"diameter": 40.0, "depth": 24.8}));
    assert!(m24.get("countersink").is_none(), "{m24}");

    // A tapped hole's countersink: just over the thread's major diameter.
    let tapped = query(
        &b.doc,
        json!({"query": "hole_sizes", "size": "M6", "major": 6}),
    );
    assert_eq!(
        tapped["tapped_countersink"],
        json!({"diameter": 6.6, "angle": 90.0})
    );

    // A tapped hole's thread (mitcad#980): its countersink from the size's
    // major diameter, the screw size of its nominal diameter (M6: DIN
    // 974-1's counterbore 11, 6.4 deep) and its bore D1. ISO 261's 5.5 has
    // no screw size, nor has a Unified size the inch table lacks (#12,
    // mitcad#3034: 1/4 has, a_unified_thread_takes_the_inch_screw).
    let m6x1 = query(
        &b.doc,
        json!({"query": "hole_sizes", "size": "M6",
               "thread": {"standard": "iso_metric", "size": "6", "designation": "M6x1"}}),
    );
    assert_eq!(
        m6x1["tapped_countersink"],
        json!({"diameter": 6.6, "angle": 90.0})
    );
    assert_eq!(m6x1["thread_size"]["size"], "M6");
    assert_eq!(
        m6x1["thread_size"]["counterbore"],
        json!({"diameter": 11.0, "depth": 6.4})
    );
    let bore = m6x1["thread_bore"].as_f64().unwrap();
    assert!((bore - 4.917468).abs() < 1e-4, "{m6x1}");
    for (standard, size) in [("iso_metric", "5.5"), ("unified", "#12")] {
        let other = query(
            &b.doc,
            json!({"query": "hole_sizes", "size": "M6",
                   "thread": {"standard": standard, "size": size}}),
        );
        assert!(other.get("thread_size").is_none(), "{other}");
        assert!(other.get("tapped_countersink").is_some(), "{other}");
    }

    let error = b
        .doc
        .query(&json!({"query": "hole_sizes", "size": "M7"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("no clearance hole for the screw size M7")
            && error.contains("the inch sizes are #0"),
        "{error}"
    );
    let error = b
        .doc
        .query(&json!({"query": "hole_sizes", "major": 0}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("greater than zero"), "{error}");
}

#[test]
fn a_clearance_hole_keeps_its_size_and_its_plain_values() {
    let mut b = block();
    let on_top = json!({"type": "face", "body": "F2.b0", "face": TOP, "points": [[30, 20, 20]]});
    // M6 Normal with the counterbore for its head: the values the panel
    // fills in, stored as plain values, the size and fit beside them.
    let hole = json!({"type": "hole", "placement": on_top, "diameter": 6.6,
        "kind": {"type": "counterbore", "diameter": 11, "depth": 6.4},
        "extent": {"type": "through_all"},
        "clearance": {"size": "M6", "fit": "normal"}});
    let uid = b.doc.add_feature(&def(hole.clone()), None).unwrap().uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = b.doc.kernel().specs.borrow().last().cloned().unwrap();
    assert!(
        spec.contains("diameter 6.600000 Counterbore { diameter: 11.0, depth: 6.4 }"),
        "{spec}"
    );
    let stored = query(&b.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(
        stored["clearance"],
        json!({"size": "M6", "fit": "normal"}),
        "{stored}"
    );
    // A value typed instead of the table's is the hole's (12 for 11).
    let mut typed = hole.clone();
    typed["kind"]["diameter"] = json!(12);
    b.doc
        .edit_feature(uid, &def(typed))
        .expect("a typed counterbore");
    let spec = b.doc.kernel().specs.borrow().last().cloned().unwrap();
    assert!(
        spec.contains("Counterbore { diameter: 12.0, depth: 6.4 }"),
        "{spec}"
    );
    b.doc.undo();
    b.doc.undo();

    // Refused: a size the table lacks, and a clearance hole with a thread.
    for (clearance, thread, expected) in [
        (
            json!({"size": "M7"}),
            Value::Null,
            "no clearance hole for the screw size M7",
        ),
        (
            json!({"size": "M6"}),
            json!({"designation": "M6x1"}),
            "a clearance hole has no thread",
        ),
    ] {
        let mut wrong = hole.clone();
        wrong["clearance"] = clearance;
        if !thread.is_null() {
            wrong["thread"] = thread;
        }
        let error = b
            .doc
            .add_feature(&def(wrong), None)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "'{expected}' not in '{error}'");
    }
}

#[test]
fn inch_screws_have_their_clearance_holes_and_head_recesses() {
    // mitcad#3034: `family` `inch` lists #0 to 1 1/2 in mm, their fits Close,
    // Normal and Loose; `all` both standards, metric first; every answer
    // names the standards with their fits and first sizes.
    let b = block();
    let inch = query(&b.doc, json!({"query": "hole_sizes", "family": "inch"}));
    let names: Vec<&str> = inch["sizes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["size"].as_str().unwrap())
        .collect();
    assert_eq!(names.first(), Some(&"#0"));
    assert_eq!(names.last(), Some(&"1 1/2"));
    assert!(
        names.contains(&"1/4") && names.contains(&"#10"),
        "{names:?}"
    );
    assert_eq!(inch["family"], "inch");
    assert_eq!(inch["default_size"], "1/4");
    assert_eq!(
        inch["fits"],
        json!([{"fit": "fine", "title": "Close"}, {"fit": "normal", "title": "Normal"},
               {"fit": "coarse", "title": "Loose"}])
    );
    assert!(
        inch["standards"]["inch"]["clearance"]
            .as_str()
            .unwrap()
            .contains("ASME B18.2.8"),
        "{inch}"
    );
    let all = query(&b.doc, json!({"query": "hole_sizes", "family": "all"}));
    let sizes = all["sizes"].as_array().unwrap();
    assert_eq!(sizes.len(), 14 + names.len());
    assert_eq!(sizes[0]["family"], "metric");
    assert_eq!(sizes[14]["family"], "inch");
    assert_eq!(all["default_size"], "M6");
    assert_eq!(all["families"][0]["family"], "metric");
    assert_eq!(all["families"][0]["fits"][0]["title"], "Fine");
    assert_eq!(all["families"][1]["title"], "Inch");
    assert_eq!(all["families"][1]["default_size"], "1/4");
    assert_eq!(all["families"][1]["fits"][2]["title"], "Loose");

    // 1/4-20: ASME B18.2.8's 0.266 / 0.281 / 0.297 in; the socket head's
    // counterbore 7/16 in, 1/4 in deep; the flat head's countersink 0.531
    // in at 82 degrees.
    let quarter = size(&b.doc, "1/4-20");
    assert_eq!(quarter["size"], "1/4");
    assert_eq!(quarter["family"], "inch");
    assert_eq!(quarter["diameter"], json!(6.35));
    assert_eq!(
        quarter["clearance"],
        json!({"fine": 6.7564, "normal": 7.1374, "coarse": 7.5438})
    );
    assert_eq!(
        quarter["counterbore"],
        json!({"diameter": 11.1125, "depth": 6.35})
    );
    assert_eq!(
        quarter["counterdrill"],
        json!({"diameter": 11.1125, "depth": 6.35, "angle": 90.0})
    );
    assert_eq!(
        quarter["countersink"],
        json!({"diameter": 13.4874, "angle": 82.0})
    );
    assert!(quarter.get("nut").is_none(), "{quarter}");
    // A size's own standard gives the answer's fits.
    let one = query(&b.doc, json!({"query": "hole_sizes", "size": "#10"}));
    assert_eq!(one["family"], "inch");
    assert_eq!(one["fits"][0]["title"], "Close");
}

#[test]
fn a_unified_thread_takes_the_inch_screw() {
    // mitcad#3034: a tapped 1/4-20 hole's counterbore and counterdrill are
    // the 1/4 socket head's; its countersink stays just over the thread at
    // 90 degrees.
    let b = block();
    let tapped = query(
        &b.doc,
        json!({"query": "hole_sizes", "size": "M6",
               "thread": {"standard": "unified", "size": "1/4", "designation": "1/4-20 UNC"}}),
    );
    assert_eq!(tapped["thread_size"]["size"], "1/4");
    assert_eq!(
        tapped["thread_size"]["counterbore"],
        json!({"diameter": 11.1125, "depth": 6.35})
    );
    assert_eq!(tapped["tapped_countersink"]["angle"], json!(90.0));
}

#[test]
fn an_inch_clearance_hole_keeps_its_size_through_save_and_overrides() {
    // mitcad#3034: 1/4 Normal with the socket head's counterbore, and with
    // the flat head's 82-degree countersink: the values the panel fills
    // in, stored as plain values, the size and fit beside them.
    let mut b = block();
    let on_top = json!({"type": "face", "body": "F2.b0", "face": TOP, "points": [[30, 20, 20]]});
    let bored = json!({"type": "hole", "placement": on_top, "diameter": 7.1374,
        "kind": {"type": "counterbore", "diameter": 11.1125, "depth": 6.35},
        "extent": {"type": "through_all"},
        "clearance": {"size": "1/4", "fit": "normal"}});
    let uid = b.doc.add_feature(&def(bored.clone()), None).unwrap().uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = b.doc.kernel().specs.borrow().last().cloned().unwrap();
    assert!(
        spec.contains("diameter 7.137400 Counterbore { diameter: 11.1125, depth: 6.35 }"),
        "{spec}"
    );
    let sunk = json!({"type": "hole", "placement": on_top, "diameter": 7.5438,
        "kind": {"type": "countersink", "diameter": 13.4874, "angle": "82 deg"},
        "extent": {"type": "through_all"},
        "clearance": {"size": "1/4", "fit": "loose"}});
    let sunk_uid = b.doc.add_feature(&def(sunk), None).unwrap().uid;
    assert_eq!(b.doc.status(sunk_uid), Some(&FeatureStatus::Ok));
    let spec = b.doc.kernel().specs.borrow().last().cloned().unwrap();
    assert!(
        spec.contains("Countersink { diameter: 13.4874, angle: 1.4311"),
        "{spec}"
    );
    // Loose is stored as the metric Coarse: one set of fits.
    let stored = query(&b.doc, json!({"query": "feature", "uid": sunk_uid}))["def"].clone();
    assert_eq!(
        stored["clearance"],
        json!({"size": "1/4", "fit": "coarse"}),
        "{stored}"
    );

    // Saved and reopened: the size, the fit and the values stay.
    let mut reopened = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    for (hole, clearance) in [
        (uid, json!({"size": "1/4", "fit": "normal"})),
        (sunk_uid, json!({"size": "1/4", "fit": "coarse"})),
    ] {
        assert_eq!(reopened.status(hole), Some(&FeatureStatus::Ok));
        let def = query(&reopened, json!({"query": "feature", "uid": hole}))["def"].clone();
        assert_eq!(def["clearance"], clearance, "{def}");
    }

    // A typed counterbore is the hole's (1/2 in for 7/16), the fit
    // changed to Close keeps it.
    let mut typed = bored.clone();
    typed["kind"]["diameter"] = json!(12.7);
    typed["diameter"] = json!(6.7564);
    typed["clearance"] = json!({"size": "1/4", "fit": "close"});
    b.doc
        .edit_feature(uid, &def(typed))
        .expect("a typed counterbore");
    // (The countersunk hole after it is cut again last: the edited hole's
    // spec is among those of the recompute.)
    let specs = b.doc.kernel().specs.borrow().clone();
    assert!(
        specs
            .iter()
            .any(|spec| spec
                .contains("diameter 6.756400 Counterbore { diameter: 12.7, depth: 6.35 }")),
        "{specs:?}"
    );
    let stored = query(&b.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(stored["clearance"], json!({"size": "1/4", "fit": "fine"}));

    // An inch size the table lacks is refused.
    let mut wrong = bored.clone();
    wrong["clearance"] = json!({"size": "#12"});
    let error = b
        .doc
        .add_feature(&def(wrong), None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("no clearance hole for the screw size #12"),
        "{error}"
    );
}

#[test]
fn inch_sizes_over_one_inch_have_their_holes_and_recesses() {
    // mitcad#3078: over 1 in to ASME B18.2.8's end, 1 1/2, named as the
    // thread table names them; 1 1/4's holes 1.281 / 1.344 / 1.438 in, the
    // socket head's counterbore 2 in, 1 1/4 in deep, the flat head's
    // countersink 2.438 in at 82 degrees.
    let b = block();
    let inch = query(&b.doc, json!({"query": "hole_sizes", "family": "inch"}));
    let names: Vec<&str> = inch["sizes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["size"].as_str().unwrap())
        .collect();
    assert_eq!(
        names[names.len() - 5..],
        ["1", "1 1/8", "1 1/4", "1 3/8", "1 1/2"]
    );
    let one_quarter = size(&b.doc, "1-1/4-7");
    assert_eq!(one_quarter["size"], "1 1/4");
    assert_eq!(one_quarter["diameter"], json!(31.75));
    assert_eq!(
        one_quarter["clearance"],
        json!({"fine": 32.5374, "normal": 34.1376, "coarse": 36.5252})
    );
    assert_eq!(
        one_quarter["counterbore"],
        json!({"diameter": 50.8, "depth": 31.75})
    );
    assert_eq!(
        one_quarter["countersink"],
        json!({"diameter": 61.9252, "angle": 82.0})
    );
    // 1 1/8: B18.3's socket head counterbores lack it, its flat head not.
    let one_eighth = size(&b.doc, "1 1/8");
    assert_eq!(
        one_eighth["clearance"],
        json!({"fine": 29.3624, "normal": 30.9626, "coarse": 33.3248})
    );
    assert!(one_eighth.get("counterbore").is_none(), "{one_eighth}");
    assert!(one_eighth.get("counterdrill").is_none(), "{one_eighth}");
    assert_eq!(
        one_eighth["countersink"],
        json!({"diameter": 55.5752, "angle": 82.0})
    );
    // 1 1/2, the last: 1.562 / 1.625 / 1.734 in, the counterbore 2 3/8 in.
    let one_half = size(&b.doc, "1 1/2\"");
    assert_eq!(
        one_half["clearance"],
        json!({"fine": 39.6748, "normal": 41.275, "coarse": 44.0436})
    );
    assert_eq!(
        one_half["counterbore"],
        json!({"diameter": 60.325, "depth": 38.1})
    );
    // Past it the socket heads (1 3/4, 2) are a tapped hole's only: no
    // clearance size, but a tapped 1 3/4-5 UNC hole's counterbore 2 3/4 in.
    let error = b
        .doc
        .query(&json!({"query": "hole_sizes", "size": "1 3/4"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("no clearance hole for the screw size 1 3/4"),
        "{error}"
    );
    let tapped = query(
        &b.doc,
        json!({"query": "hole_sizes",
               "thread": {"standard": "unified", "size": "1 3/4", "designation": "1 3/4-5 UNC"}}),
    );
    assert_eq!(tapped["thread_size"]["size"], "1 3/4");
    assert!(tapped["thread_size"].get("clearance").is_none(), "{tapped}");
    assert_eq!(
        tapped["thread_size"]["counterbore"],
        json!({"diameter": 69.85, "depth": 44.45})
    );
    let tapped = query(
        &b.doc,
        json!({"query": "hole_sizes",
               "thread": {"standard": "unified", "size": "1 1/4", "designation": "1 1/4-7 UNC"}}),
    );
    assert_eq!(
        tapped["thread_size"]["counterdrill"],
        json!({"diameter": 50.8, "depth": 31.75, "angle": 90.0})
    );

    // A clearance hole of 1 1/4 Normal with its counterbore: the values cut.
    let mut b = block();
    let on_top = json!({"type": "face", "body": "F2.b0", "face": TOP, "points": [[30, 20, 20]]});
    let bored = json!({"type": "hole", "placement": on_top, "diameter": 34.1376,
        "kind": {"type": "counterbore", "diameter": 50.8, "depth": 31.75},
        "extent": {"type": "through_all"},
        "clearance": {"size": "1 1/4", "fit": "normal"}});
    let uid = b.doc.add_feature(&def(bored), None).unwrap().uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = b.doc.kernel().specs.borrow().last().cloned().unwrap();
    assert!(
        spec.contains("diameter 34.137600 Counterbore { diameter: 50.8, depth: 31.75 }"),
        "{spec}"
    );
}

#[test]
fn a_size_written_with_its_pitch_is_kept() {
    // mitcad#3078: a clearance hole names `1/4-20`, the size and its
    // pitch: the model takes it as 1/4 and keeps the definition's value
    // through save and reopen (the Hole panel shows it as Inch, 1/4).
    let mut b = block();
    let on_top = json!({"type": "face", "body": "F2.b0", "face": TOP, "points": [[30, 20, 20]]});
    let uid = b
        .doc
        .add_feature(
            &def(
                json!({"type": "hole", "placement": on_top, "diameter": 7.1374,
                "extent": {"type": "through_all"},
                "clearance": {"size": "1/4-20", "fit": "normal"}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let mut reopened = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.status(uid), Some(&FeatureStatus::Ok));
    let def = query(&reopened, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(
        def["clearance"],
        json!({"size": "1/4-20", "fit": "normal"}),
        "{def}"
    );
    // The size's own entry, which the panel reads its standard from.
    let quarter = query(&reopened, json!({"query": "hole_sizes", "size": "1/4-20"}));
    assert_eq!(quarter["family"], "inch");
    assert_eq!(quarter["sizes"][0]["size"], "1/4");
    assert_eq!(quarter["sizes"][0]["clearance"]["normal"], json!(7.1374));
    // So for a size over 1 in written with its pitch.
    let big = query(
        &reopened,
        json!({"query": "hole_sizes", "size": "1-3/8-6 UNC"}),
    );
    assert_eq!(big["sizes"][0]["size"], "1 3/8");
}
