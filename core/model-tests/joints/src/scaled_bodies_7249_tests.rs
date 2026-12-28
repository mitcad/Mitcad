// SPDX-License-Identifier: MIT
//! Parts placed in threaded holes of components whose bodies were scaled
//! after the thread (mitcad#7249): the hole asks for the thread it has in the
//! scaled body, both when a size is chosen by it and when a threaded end
//! stands in it.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid};

use super::holes_6920::{Hole, Shop, Walls, query, run, shop};

/// Scales the body of `block`, whose hole's wall is then `now` in a block
/// `height` high.
fn scale(shop: &mut Shop, block: &Walls, factor: f64, height: f64, now: &Hole) {
    let geometry = &block.picks[0]["geometry"];
    let body: BodyUid = geometry["body"].as_str().unwrap().parse().unwrap();
    let component = shop.doc.body_component(body).unwrap();
    shop.doc.activate_component(component).unwrap();
    run(
        &mut shop.doc,
        json!({"cmd": "add_feature", "def": {"type": "scale", "bodies": [body.to_string()],
               "point": {"type": "fixed", "point": [0, 0, 0]},
               "scale": {"type": "uniform", "factor": factor}}}),
    );
    shop.doc.activate_component(ComponentUid::ROOT).unwrap();
    let face = geometry["face"].as_str().unwrap();
    shop.tell(face, Shop::wall(height, now));
}

/// An M4 hole in a block scaled by 2 takes an M8 screw, an M6 one in a block
/// made smaller by 0.2 % the M6.
#[test]
fn a_screw_takes_the_size_the_thread_has_in_the_scaled_body() {
    for (thread, bore, factor, size) in [("M4", 3.3, 2.0, "M8"), ("M6", 5.0, 0.998, "M6")] {
        let mut s = shop();
        let block = s.block("Block", 0.0, 20.0, &[Hole(bore, 0.0, 20.0, Some(thread))]);
        let height = 20.0 * factor;
        let now = Hole(bore * factor, 0.0, height, None);
        scale(&mut s, &block, factor, height, &now);
        let shown = s.preview("screw", "M5x20", &block.picks[0], Some("by_hole"));
        assert_eq!(shown["size"]["by"], "thread", "{shown}");
        assert_eq!(shown["size"]["options"], json!({"Size": size}), "{shown}");
    }
}

/// A G 1/2 hole in a block scaled by 1.6 is a G 1: a plug of that size goes
/// into it, one of G 1 1/4 does not.
#[test]
fn a_threaded_end_goes_into_the_thread_of_the_scaled_body() {
    let mut s = shop();
    let hole = Hole(18.9375, 0.0, 20.0, Some("G 1/2"));
    let block = s.block("Block", 0.0, 20.0, &[hole]);
    scale(&mut s, &block, 1.6, 32.0, &Hole(30.3, 0.0, 32.0, None));
    let plug = s.place("plug", "1", &block.picks[0], None).unwrap();
    let notes = |s: &Shop| -> Vec<Value> {
        let joints = query(&s.doc, json!({"query": "joints"}));
        let joint = &joints["joints"][0];
        assert_eq!(joint["solved"], true, "{joint}");
        let notes = joint["threads"]["notes"].as_array();
        notes
            .unwrap_or_else(|| panic!("no threads: {joint}"))
            .clone()
    };
    assert!(notes(&s).is_empty(), "{:?}", notes(&s));
    run(
        &mut s.doc,
        json!({"cmd": "update_library_parts", "changes": [
            {"component": plug["component"], "config": "1 1/4"}]}),
    );
    let other = notes(&s);
    assert_eq!(other.len(), 1, "{other:?}");
    assert_eq!(other[0]["note"], "size", "{other:?}");
}

/// A screw whose shank was threaded before it was joined to its head takes
/// the thread of the hole too (mitcad#7252).
#[test]
fn a_screw_whose_shank_was_joined_to_its_head_takes_the_holes_size() {
    let mut s = shop();
    let block = s.block("Block", 0.0, 20.0, &[Hole(6.8, 0.0, 20.0, Some("M8"))]);
    for screw in ["screw", "joined_screw"] {
        let shown = s.preview(screw, "M5x20", &block.picks[0], Some("by_hole"));
        assert_eq!(shown["size"]["by"], "thread", "{screw}: {shown}");
        assert_eq!(
            shown["size"]["options"],
            json!({"Size": "M8"}),
            "{screw}: {shown}"
        );
    }
}
