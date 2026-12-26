// SPDX-License-Identifier: MIT
//! The size of a component follows the hole it is placed in (mitcad#6920):
//! a pipe's end, a pin and a screw take theirs from the hole's thread, else
//! from its diameter; a screw's from the thread its way goes to. A hole no
//! size fits leaves the size and says why.

use serde_json::{Value, json};

use mitcad_model::FileFormat;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::BodyUid;

use super::holes_6920::{Hole, Shop, query, run, shop};

/// The size `by_hole` chooses: the option Size, or the problem's words.
fn sized(shop: &Shop, component: &str, config: &str, at: &Value) -> Result<Value, String> {
    let shown = shop.preview(component, config, at, Some("by_hole"));
    // The placement works either way.
    assert_eq!(shown["problems"], json!([]), "{shown}");
    match shown["size_problem"].as_str() {
        Some(problem) => {
            assert_eq!(shown["size"], Value::Null, "{shown}");
            Err(problem.to_owned())
        }
        None => Ok(shown["size"].clone()),
    }
}

#[test]
fn a_pipes_end_takes_the_size_of_the_holes_thread_or_diameter() {
    let mut s = shop();
    let tapped = s.block("Tapped", 0.0, 12.0, &[Hole(30.3, 0.0, 12.0, Some("G 1"))]);
    let bored = s.block("Bored", 200.0, 12.0, &[Hole(30.3, 0.0, 12.0, None)]);
    let wide = s.block("Wide", 400.0, 12.0, &[Hole(33.25, 0.0, 12.0, None)]);
    let other = s.block("Other", 600.0, 12.0, &[Hole(28.0, 0.0, 12.0, None)]);
    let small = s.block("Small", 800.0, 12.0, &[Hole(5.0, 0.0, 12.0, Some("M6"))]);
    // By the frame's diameter and the design's thread, and by the frame's
    // own thread.
    for part in ["nipple", "plug"] {
        let start = "1 1/4";
        let by_thread = sized(&s, part, start, &tapped.picks[0]).unwrap();
        assert_eq!(by_thread["by"], "thread", "{by_thread}");
        assert_eq!(by_thread["thread"], "G 1", "{by_thread}");
        assert_eq!(by_thread["options"], json!({"Size": "1"}), "{by_thread}");
        assert_eq!(by_thread["from"]["occurrence"], "Tapped:1", "{by_thread}");
        for (hole, diameter) in [(&bored, 30.3), (&wide, 33.25)] {
            let by_diameter = sized(&s, part, start, &hole.picks[0]).unwrap();
            assert_eq!(by_diameter["by"], "diameter", "{by_diameter}");
            assert_eq!(by_diameter["hole"], diameter, "{by_diameter}");
            assert_eq!(by_diameter["config"], "1", "{by_diameter}");
        }
        let none = sized(&s, part, start, &other.picks[0]).unwrap_err();
        assert_eq!(
            none,
            format!("no size of {part} fits the hole, which is 28 mm in diameter")
        );
        let none = sized(&s, part, start, &small.picks[0]).unwrap_err();
        assert_eq!(
            none,
            format!("no size of {part} fits the hole's thread M6x1")
        );
    }
}

#[test]
fn a_socket_takes_its_size_from_the_pipes_end() {
    let mut s = shop();
    let threaded = s.stub(33.249, 25.0, Some("G 1"));
    let size = sized(&s, "socket", "1 1/4", &threaded.picks[0]).unwrap();
    assert_eq!(
        (&size["by"], &size["config"]),
        (&json!("thread"), &json!("1"))
    );
    // A steel pipe before its thread is cut is a little over the thread.
    let mut s = shop();
    let plain = s.stub(33.7, 25.0, None);
    let size = sized(&s, "socket", "1 1/4", &plain.picks[0]).unwrap();
    assert_eq!(
        (&size["by"], &size["config"]),
        (&json!("diameter"), &json!("1"))
    );
}

#[test]
fn a_pin_goes_by_the_bore_and_by_no_thread() {
    let mut s = shop();
    // A click on the counterbore's wall uses the bore after it.
    let block = s.block(
        "Block",
        0.0,
        20.0,
        &[
            Hole(15.0, 0.0, 5.0, None),
            Hole(8.3, 5.0, 20.0, Some("M10x1.5")),
        ],
    );
    let size = sized(&s, "pin", "6", &block.picks[0]).unwrap();
    assert_eq!(size["by"], "diameter", "{size}");
    assert_eq!(size["config"], "8", "{size}");
    assert_eq!(size["hole"], 8.3, "{size}");
}

#[test]
fn a_screw_takes_the_thread_of_a_tapped_hole_with_its_pitch() {
    let mut s = shop();
    let coarse = s.block("Coarse", 0.0, 20.0, &[Hole(6.8, 0.0, 20.0, Some("M8"))]);
    let fine = s.block("Fine", 200.0, 20.0, &[Hole(7.0, 0.0, 20.0, Some("M8x1"))]);
    let none = s.block(
        "None",
        400.0,
        20.0,
        &[Hole(5.3, 0.0, 20.0, Some("M6x0.75"))],
    );
    let size = |hole: &Value| sized(&s, "screw", "M5x20", hole);
    // The length stays.
    assert_eq!(size(&coarse.picks[0]).unwrap()["config"], "M8x20");
    let chosen = size(&fine.picks[0]).unwrap();
    assert_eq!(chosen["config"], "M8x1x20", "{chosen}");
    assert_eq!(chosen["options"], json!({"Size": "M8x1"}), "{chosen}");
    assert_eq!(chosen["thread"], "M8x1", "{chosen}");
    // M6, but not with that pitch.
    assert_eq!(
        size(&none.picks[0]).unwrap_err(),
        "no size of screw fits the hole's thread M6x0.75"
    );
}

/// The size a screw M5 takes in a plate 10 mm thick with a plain hole of
/// 9 mm and `behind` it a block with the hole given, `gap` mm further on.
fn behind(gap: f64, hole: Option<Hole>) -> Value {
    let mut s = shop();
    let plate = s.block("Plate", 0.0, 10.0, &[Hole(9.0, 0.0, 10.0, None)]);
    if let Some(hole) = hole {
        s.block("Behind", -10.0 - gap, 12.0, &[hole]);
    }
    sized(&s, "screw", "M5x30", &plate.picks[0]).unwrap()
}

#[test]
fn a_screw_in_a_plain_hole_goes_to_the_thread_behind_or_fills_the_hole() {
    let alone = behind(0.0, None);
    assert_eq!(alone["by"], "diameter", "{alone}");
    assert_eq!(alone["config"], "M8x30", "{alone}");
    // A tapped block, or a nut (shorter), against the plate.
    for (depth, designation) in [(12.0, "M6"), (5.0, "M6x1")] {
        let found = behind(0.0, Some(Hole(5.0, 0.0, depth, Some(designation))));
        assert_eq!(found["by"], "thread", "{found}");
        assert_eq!(found["config"], "M6x30", "{found}");
        assert_eq!(found["from"]["occurrence"], "Behind:1", "{found}");
    }
    // A thread larger than the hole is one more hole: its bore is 8.5.
    let large = behind(0.0, Some(Hole(8.5, 0.0, 12.0, Some("M10"))));
    assert_eq!(large["by"], "diameter", "{large}");
    assert_eq!(large["config"], "M8x30", "{large}");
    // A gasket's gap away it is behind; across a large one it is not.
    let near = behind(2.0, Some(Hole(5.0, 0.0, 12.0, Some("M6"))));
    assert_eq!(near["config"], "M6x30", "{near}");
    let far = behind(60.0, Some(Hole(5.0, 0.0, 12.0, Some("M6"))));
    assert_eq!(far["config"], "M8x30", "{far}");
    assert_eq!(far["by"], "diameter", "{far}");
}

#[test]
fn a_screw_goes_through_a_counterbore_by_the_hole_under_it() {
    let mut s = shop();
    let block = s.block(
        "Block",
        0.0,
        20.0,
        &[Hole(15.0, 0.0, 9.0, None), Hole(9.0, 9.0, 20.0, None)],
    );
    for pick in &block.picks {
        let size = sized(&s, "screw", "M5x30", pick).unwrap();
        assert_eq!(size["config"], "M8x30", "{size}");
        assert_eq!(size["hole"], 9.0, "{size}");
    }
}

#[test]
fn a_thread_of_a_linked_component_counts() {
    let hole = || Hole(6.8, 0.0, 20.0, Some("M8x1"));
    let mut source = Shop::bare();
    let made = source.block("Tapped", 20.0, 20.0, &[hole()]);
    let wall = format!("{}:hole0.wall", made.features[0]);
    let dir = mitcad_model::testing::unique_temp_dir("6920-linked-thread");
    source
        .doc
        .save_file(&dir.join("tapped.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut s = shop();
    s.tell(&wall, Shop::wall(20.0, &hole()));
    run(
        &mut s.doc,
        json!({"cmd": "insert_component", "path": "tapped.mitcad", "name": "Tapped",
               "base": dir.to_string_lossy()}),
    );
    // Its wall by the number the link gives the face, told to the kernel.
    let (body, face) = s
        .doc
        .features()
        .find_map(|entry| {
            let FeatureDef::Base(base) = &entry.def else {
                return None;
            };
            let body = base.bodies.first()?;
            let names = &body.source.as_ref()?.faces;
            let place = names.iter().position(|names| names.contains(&wall))?;
            let number = body.first_face.unwrap_or(0) as usize + place;
            Some((
                BodyUid::new(entry.uid, body.number.unwrap_or(0)),
                format!("{}:import({number})", entry.uid),
            ))
        })
        .expect("the linked body");
    s.tell(&face, Shop::wall(20.0, &hole()));
    let path: Vec<String> = s
        .doc
        .instances()
        .into_iter()
        .find(|instance| instance.body == body)
        .expect("the linked body's instance")
        .path
        .iter()
        .map(ToString::to_string)
        .collect();
    let path = path.join("/");
    let pick = json!({"occurrence": path, "geometry": {"body": body, "face": face},
                      "toward": [0, 0, 1]});
    let size = sized(&s, "screw", "M5x20", &pick).unwrap();
    assert_eq!(size["by"], "thread", "{size}");
    assert_eq!(size["config"], "M8x1x20", "{size}");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_size_is_chosen_only_when_asked_and_by_hand_it_is_refused() {
    let mut s = shop();
    let hole = s.block("Block", 0.0, 20.0, &[Hole(4.0, 0.0, 20.0, None)]);
    let pick = hole.picks[0].clone();
    let plain = s.preview("screw", "M5x20", &pick, None);
    assert_eq!(plain["size"], Value::Null, "{plain}");
    assert_eq!(plain["size_problem"], Value::Null, "{plain}");
    let words = "no size of screw fits the hole, which is 4 mm in diameter";
    let error = s
        .place("screw", "M5x20", &pick, Some("by_diameter"))
        .unwrap_err();
    assert!(error.contains(words), "{error}");
    // Following the hole it is placed as it is, and says why.
    let placed = s.place("screw", "M5x20", &pick, Some("by_hole")).unwrap();
    assert_eq!(placed["mount"]["size_problem"], words, "{placed}");
    let row = query(
        &s.doc,
        json!({"query": "mount_preview", "library": {"id": "test-parts", "component": "screw",
               "url": "https://example.org/parts.git", "rev": "1111111111111111111111111111111111111111",
               "config": "M5x20"}, "sizes": true}),
    );
    assert_eq!(
        row["sizes"],
        json!({"seat": {"by": "thread", "options": ["Size"]}}),
        "{row}"
    );
    // The other options are kept: there is no M10 of 20 mm.
    let wide = s.block("Wide", 200.0, 20.0, &[Hole(10.5, 0.0, 20.0, None)]);
    let why = sized(&s, "screw", "M5x20", &wide.picks[0]).unwrap_err();
    assert!(why.contains("not with the other options chosen"), "{why}");
    let long = sized(&s, "screw", "M5x30", &wide.picks[0]).unwrap();
    assert_eq!(long["config"], "M10x30", "{long}");
}
