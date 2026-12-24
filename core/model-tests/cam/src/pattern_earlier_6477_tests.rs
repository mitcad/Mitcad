// SPDX-License-Identifier: MIT
//! A drilling in a pattern that follows operations outside it
//! (mitcad#6477): those cut copy 1 alone. Its Auto Top keeps the stock's
//! top unless the pattern's own operations cut it down, and a tap is
//! refused unless the pattern itself drills its holes.

use super::*;

/// The ids of the setup's operations cut with `tools`, in order.
fn cut_with(doc: &Document<MockKernel>, tools: &[u64]) -> Vec<u64> {
    operations(doc)
        .iter()
        .filter(|o| tools.contains(&o["tool"].as_u64().unwrap()))
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

/// The setup's pattern: `operations` at three places, 50 mm apart.
fn pattern(doc: &mut Document<MockKernel>, operations: &[u64]) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Plates", "operations": operations, "kind": {"type": "linear", "count": 3}}]}}),
    );
}

fn posted(doc: &Document<MockKernel>) -> Result<String, String> {
    doc.query(&json!({"query": "cam_post", "setup": 1}).to_string())
        .map(|v| {
            let v: Value = serde_json::from_str(&v).unwrap();
            v["text"].as_str().unwrap().to_owned()
        })
        .map_err(|e| e.to_string())
}

/// The program from the drilling on.
fn drilling(doc: &Document<MockKernel>) -> String {
    let text = posted(doc).unwrap();
    let at = text.find("(Drill 1").unwrap_or_else(|| panic!("{text}"));
    text[at..].to_owned()
}

/// Generate's entry of the operation cut with `tool`.
fn made(doc: &mut Document<MockKernel>, tool: u64) -> Value {
    let id = cut_with(doc, &[tool]).pop().unwrap();
    command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == json!(id))
        .unwrap()
        .clone()
}

/// The block on LinuxCNC: a pocket 6 deep over x 10 to 22, y 10 to 20, and
/// a hole in the middle of its floor.
fn hole_in_a_pocket() -> (Document<MockKernel>, u64, u64) {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc"}}),
    );
    let ids = cut_with(&doc, &[1, 2]);
    let (facing, pocket, contour, drill) = (ids[0], ids[1], ids[2], ids[3]);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_operation_delete", "operation": facing},
            {"cmd": "cam_operation_delete", "operation": contour},
            {"cmd": "cam_operation_edit", "operation": pocket, "changes": {"depths": {"bottom": -6}}},
            {"cmd": "cam_operation_edit", "operation": drill,
             "changes": {"inputs": [{"kind": "point", "at": {"point": [16, 15, 10]}}]}},
        ]),
    );
    (doc, pocket, drill)
}

/// The wrong line was `G0 Z-4` at copies 2 and 3, 4 mm into stock that no
/// pocket had cut there.
#[test]
fn a_drilling_s_copies_never_start_in_a_pocket_only_copy_1_has() {
    // No pattern: in the pocket, 2 mm above its floor.
    let (mut doc, pocket, drill) = hole_in_a_pocket();
    let one = made(&mut doc, 2);
    assert!(one["notes"].to_string().contains("Starts at Z-6,"), "{one}");
    let text = drilling(&doc);
    // Down to it, and back up to it.
    assert_eq!(text.matches("G0 Z-4\n").count(), 2, "{text}");

    // The drilling alone in a pattern: from the stock's top, everywhere.
    pattern(&mut doc, &[drill]);
    let one = made(&mut doc, 2);
    assert_eq!(one["state"], json!("up_to_date"), "{one}");
    assert!(!one["notes"].to_string().contains("Starts at"), "{one}");
    let text = drilling(&doc);
    assert!(!text.contains("G0 Z-4\n"), "{text}");
    assert!(text.contains("G0 X66"), "{text}");
    let sim = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}),
    );
    assert_eq!(sim["rapid_cuts"], json!([]), "{sim}");

    // With its pocket in the pattern: in the pocket at every copy.
    pattern(&mut doc, &[pocket, drill]);
    let one = made(&mut doc, 2);
    assert!(one["notes"].to_string().contains("Starts at Z-6,"), "{one}");
    let text = drilling(&doc);
    assert_eq!(text.matches("G0 Z-4\n").count(), 6, "{text}");
}

/// The wrong lines were `G0 X70 Y15` and `G33.1 Z-8 K1` where nothing had
/// drilled a hole.
#[test]
fn a_tap_s_copies_need_holes_drilled_in_the_pattern() {
    let mut doc = machined();
    let mut machine = router();
    machine["machine"]["controller"] = json!("linuxcnc");
    machine["machine"]["spindle"]["min_rpm"] = json!(100);
    machine["tools"]["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!(
        {"number": 3, "shape": {"kind": "tap", "pitch": 1}, "diameter": 6,
         "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 300, "feed": 300, "plunge_feed": 300}}));
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": machine},
            {"cmd": "cam_operation_add", "setup": 1, "operation":
             {"kind": {"type": "drill"}, "tool": 3,
              "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
              "depths": {"bottom": -8}}},
        ]),
    );
    let ids = cut_with(&doc, &[2, 3]);
    let (drill, tap) = (ids[0], ids[1]);
    let taps =
        |doc: &Document<MockKernel>| posted(doc).map(|t| t.matches("G33.1 Z-8 K1\n").count());
    assert_eq!(taps(&doc), Ok(1));

    pattern(&mut doc, &[tap]);
    let one = made(&mut doc, 3);
    assert_eq!(one["state"], json!("failed"), "{one}");
    let words = "Its holes are drilled outside the pattern Plates: the pattern's other copies would cut into undrilled material.";
    assert!(one["error"].as_str().unwrap().starts_with(words), "{one}");
    let refused = taps(&doc).unwrap_err();
    assert!(refused.contains(words), "{refused}");

    // Drilled in the pattern, or said to be drilled elsewhere.
    pattern(&mut doc, &[drill, tap]);
    assert_eq!(taps(&doc), Ok(3));
    pattern(&mut doc, &[tap]);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": tap, "changes":
               {"kind": {"type": "drill", "already_drilled": true}}}),
    );
    assert_eq!(taps(&doc), Ok(3));
}
