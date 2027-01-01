// SPDX-License-Identifier: MIT
//! Choosing a piping component (`piping_choice.rs`).

use mitcad_model::pipe_fit::{Misfit, PipeEnd};
use mitcad_model::piping_parts::{PipeShape, PipingPart};
use mitcad_model::{MountSpec, MountThreadSide};
use mitcad_model_build::piping_choice::{
    ChoiceField, Chosen, NoneLeft, PanelJoint, PipingChoice, Target, Tile, choose, choose_for_edit,
};
use serde_json::{Value, json};

fn socket(name: &str, joint: &str, size: &str, diameter: f64) -> Value {
    json!({"name": name, "kind": "hole",
           "port": {"joint": joint, "side": "inside", "size": size, "diameter": diameter,
                    "depth": 20}})
}

fn plain(name: &str, joint: &str, size: &str, diameter: f64) -> Value {
    json!({"name": name, "kind": "shaft",
           "port": {"joint": joint, "side": "outside", "size": size, "diameter": diameter}})
}

fn thread(name: &str, side: &str) -> Value {
    let (kind, designation) = if side == "outside" {
        ("shaft", "R 1/2")
    } else {
        ("hole", "Rp 1/2")
    };
    json!({"name": name, "kind": kind,
           "thread": {"side": side, "designation": designation, "length": 13},
           "port": {"joint": "thread", "side": side, "size": "1/2"}})
}

/// A component whose sizes are given by their ends.
fn part(id: &str, shape: &str, material: &str, sizes: Vec<Vec<Value>>) -> Value {
    let sizes: Vec<Value> = sizes
        .into_iter()
        .map(|ends| json!({"shape": shape, "material": material, "ends": ends}))
        .collect();
    json!({"library": "pipes", "library_name": "Pipes", "url": "", "rev": "", "access": "",
           "component": id, "name": id, "length": null, "sizes": sizes})
}

fn library() -> Vec<PipingPart> {
    let press = |f: fn(&str, &str, &str, f64) -> Value, name: &str| {
        [("22", 22.0), ("28", 28.0)].map(|(size, d)| f(name, "press", size, d))
    };
    let both = |a: [Value; 2], b: [Value; 2]| -> Vec<Vec<Value>> {
        a.into_iter().zip(b).map(|(a, b)| vec![a, b]).collect()
    };
    let mut couplings = [
        part(
            "coupling-a",
            "coupling",
            "Stainless steel",
            both(press(socket, "a"), press(socket, "b")),
        ),
        part(
            "coupling-b",
            "coupling",
            "Stainless steel",
            both(press(socket, "a"), press(socket, "b")),
        ),
    ];
    for (at, coupling) in couplings.iter_mut().enumerate() {
        let supplier = ["Supplier A", "Supplier B"][at];
        let standard = ["Standard 1", "Standard 2"][at];
        for size in coupling["sizes"].as_array_mut().unwrap() {
            size["suppliers"] = json!([supplier]);
            size["standards"] = json!([standard]);
        }
    }
    let mut list = vec![
        part(
            "pipe",
            "pipe",
            "Stainless steel",
            both(press(plain, "a"), press(plain, "b")),
        ),
        part(
            "elbow",
            "elbow_90",
            "Stainless steel",
            both(press(socket, "a"), press(socket, "b")),
        ),
        part(
            "street-elbow",
            "elbow_90",
            "Stainless steel",
            both(press(socket, "a"), press(plain, "b")),
        ),
        part(
            "adapter",
            "nipple",
            "Stainless steel",
            vec![vec![
                socket("a", "press", "22", 22.0),
                thread("b", "outside"),
            ]],
        ),
        part(
            "steel-pipe",
            "pipe",
            "Steel",
            vec![vec![thread("a", "outside"), thread("b", "outside")]],
        ),
        part(
            "copper-elbow",
            "elbow_90",
            "Copper",
            vec![vec![
                socket("a", "solder", "22", 22.0),
                socket("b", "solder", "22", 22.0),
            ]],
        ),
    ];
    list.extend(couplings);
    // A gasket is placed with a flange and is no choice.
    let bolts = json!({"count": 4, "circle": 125, "size": "M16"});
    let flange = |name: &str| {
        json!({"name": name, "kind": "face",
               "port": {"joint": "flange", "size": "DN 50", "gap": 2, "bolts": bolts}})
    };
    list.push(part(
        "gasket",
        "gasket",
        "Fibre",
        vec![vec![flange("a"), flange("b")]],
    ));
    list.into_iter()
        .map(|part| serde_json::from_value(part).unwrap())
        .collect()
}

fn chosen(choice: Value, target: Option<&Target>) -> Chosen {
    let library = library();
    let parts: Vec<&PipingPart> = library.iter().collect();
    let choice: PipingChoice = serde_json::from_value(choice).unwrap();
    choose(&parts, &choice, target)
}

fn end(spec: Value, material: &str) -> Target {
    let spec: MountSpec = serde_json::from_value(spec).unwrap();
    Target::End {
        end: Box::new(PipeEnd::of(&spec).unwrap()),
        material: Some(material.to_owned()),
    }
}

fn possible<T: Copy>(tiles: &[Tile<T>]) -> Vec<T> {
    tiles
        .iter()
        .filter(|tile| tile.possible)
        .map(|tile| tile.value)
        .collect()
}

fn component(chosen: &Chosen) -> &str {
    chosen.picked.as_ref().map_or("", |p| p.component.as_str())
}

#[test]
fn the_choices_narrow_in_the_panels_order() {
    let first = chosen(json!({}), None);
    // The materials in their order, without the gasket's.
    assert_eq!(first.materials, ["Stainless steel", "Steel", "Copper"]);
    // Four tiles are always there; Soldered comes with a component.
    let shown: Vec<PanelJoint> = first.joints.iter().map(|t| t.value).collect();
    assert_eq!(
        shown,
        [
            PanelJoint::Threaded,
            PanelJoint::Press,
            PanelJoint::Welded,
            PanelJoint::Flanged,
            PanelJoint::Soldered
        ]
    );
    assert_eq!(
        possible(&first.joints),
        [PanelJoint::Threaded, PanelJoint::Press]
    );
    let press = chosen(json!({"joint": "press", "shape": "elbow_90"}), None);
    assert_eq!(
        possible(&press.shapes),
        [
            PipeShape::Pipe,
            PipeShape::Elbow90,
            PipeShape::Coupling,
            PipeShape::Nipple
        ]
    );
    assert_eq!(press.sizes, ["22", "28"]);
    assert_eq!(component(&press), "elbow");
    assert!(press.moved.is_empty() && press.problem.is_none());
}

#[test]
fn a_choice_that_is_no_longer_possible_goes_to_the_nearest() {
    let steel = chosen(
        json!({"material": "Steel", "joint": "press", "shape": "elbow_90", "size": "28"}),
        None,
    );
    assert_eq!(steel.choice.joint, Some(PanelJoint::Threaded));
    assert_eq!(steel.choice.shape, Some(PipeShape::Pipe));
    assert_eq!(steel.choice.size.as_deref(), Some("1/2"));
    assert_eq!(
        steel.moved,
        [ChoiceField::Joint, ChoiceField::Shape, ChoiceField::Size]
    );
    assert_eq!(component(&steel), "steel-pipe");
}

#[test]
fn the_other_end_is_asked_where_both_are_there() {
    let elbow = chosen(json!({"joint": "press", "shape": "elbow_90"}), None);
    assert_eq!(elbow.other_ends.len(), 2);
    let outside = chosen(
        json!({"joint": "press", "shape": "elbow_90", "other_end": "outside"}),
        None,
    );
    assert_eq!(component(&outside), "street-elbow");
    let coupling = chosen(json!({"joint": "press", "shape": "coupling"}), None);
    assert!(coupling.other_ends.is_empty() && coupling.choice.other_end.is_none());
    // At a pipe's end the side there is never asked.
    let pipe = end(plain("b", "press", "22", 22.0), "Stainless steel");
    let on_pipe = chosen(json!({"shape": "elbow_90"}), Some(&pipe));
    assert_eq!(on_pipe.other_ends.len(), 2);
    assert_eq!(on_pipe.connected_ends, ["a", "b"]);
}

#[test]
fn a_reducing_nipple_is_among_the_nipples_too() {
    let ends = |side| vec![vec![thread("a", side), thread("b", side)]];
    let library: Vec<PipingPart> = [
        part("reducing-nipple", "reducer", "Iron", ends("outside")),
        part("reducing-socket", "reducer", "Iron", ends("inside")),
        part("nipple", "nipple", "Iron", ends("outside")),
    ]
    .into_iter()
    .map(|part| serde_json::from_value(part).unwrap())
    .collect();
    let parts: Vec<&PipingPart> = library.iter().collect();
    let of = |shape: &str| {
        let choice = json!({"material": "Iron", "joint": "threaded", "shape": shape,
                            "other_end": "outside"});
        let choice: PipingChoice = serde_json::from_value(choice).unwrap();
        let chosen = choose(&parts, &choice, None);
        let ids = chosen.components.iter();
        ids.map(|(key, _)| key.component.clone())
            .collect::<Vec<String>>()
    };
    // The plain one first; it stays among the reducers as well.
    assert_eq!(of("nipple"), ["nipple", "reducing-nipple"]);
    assert_eq!(of("coupling"), ["reducing-socket"]);
    assert_eq!(of("reducer"), ["reducing-nipple"]);
}

#[test]
fn the_component_and_its_filters_are_asked_where_several_fit() {
    let choice = json!({"joint": "press", "shape": "coupling"});
    let both = chosen(choice.clone(), None);
    let ids: Vec<&str> = both
        .components
        .iter()
        .map(|(key, _)| key.component.as_str())
        .collect();
    assert_eq!(ids, ["coupling-a", "coupling-b"]);
    assert_eq!(both.suppliers, ["Supplier A", "Supplier B"]);
    assert_eq!(both.standards, ["Standard 1", "Standard 2"]);
    let mut second = choice.clone();
    second["supplier"] = json!("supplier b");
    let second = chosen(second, None);
    assert_eq!(component(&second), "coupling-b");
    assert_eq!(second.components.len(), 1);
    // A filter that leaves nothing is let go.
    let mut none = choice;
    none["standard"] = json!("Standard 3");
    let none = chosen(none, None);
    assert_eq!(none.choice.standard, None);
    assert_eq!(component(&none), "coupling-a");
}

#[test]
fn an_end_gives_the_material_the_joint_and_the_size_unless_they_are_by_hand() {
    let pipe = end(plain("b", "press", "28", 28.0), "Stainless steel");
    let last = json!({"material": "Steel", "joint": "threaded", "shape": "elbow_90",
                      "size": "22"});
    let taken = chosen(last.clone(), Some(&pipe));
    assert_eq!(taken.choice.material.as_deref(), Some("Stainless steel"));
    assert_eq!(taken.choice.joint, Some(PanelJoint::Press));
    assert_eq!(taken.choice.size.as_deref(), Some("28"));
    assert_eq!(component(&taken), "elbow");
    let mut by_hand = last;
    by_hand["by_hand"] = json!(["material"]);
    let kept = chosen(by_hand, Some(&pipe));
    assert_eq!(kept.choice.material.as_deref(), Some("Steel"));
    assert_eq!(kept.problem, Some(NoneLeft::End(Misfit::Joint)));
    // A size by hand that does not fit is told and stays.
    let size = chosen(
        json!({"shape": "elbow_90", "size": "22", "by_hand": ["size"]}),
        Some(&pipe),
    );
    assert_eq!(size.choice.size.as_deref(), Some("22"));
    assert_eq!(size.problem, Some(NoneLeft::Size));
    // A solder fitting takes the same plain pipe.
    let copper = chosen(
        json!({"material": "Copper", "shape": "elbow_90", "by_hand": ["material"]}),
        Some(&end(plain("b", "press", "22", 22.0), "Stainless steel")),
    );
    assert_eq!(component(&copper), "copper-elbow");
}

#[test]
fn a_components_connected_end_is_one_that_fits() {
    let adapter = json!({"shape": "nipple", "joint": "press"});
    let on_pipe = chosen(
        adapter,
        Some(&end(plain("b", "press", "22", 22.0), "Stainless steel")),
    );
    assert_eq!(on_pipe.connected_ends, ["a"]);
    let on_socket = chosen(
        json!({"shape": "nipple"}),
        Some(&end(thread("a", "inside"), "Stainless steel")),
    );
    assert_eq!(on_socket.connected_ends, ["b"]);
    assert_eq!(on_socket.choice.joint, Some(PanelJoint::Threaded));
    // The other one of an elbow, when it is asked for.
    let second = chosen(
        json!({"shape": "elbow_90", "connected_end": "b"}),
        Some(&end(plain("b", "press", "22", 22.0), "Stainless steel")),
    );
    let picked = second.picked.unwrap();
    assert_eq!(
        (picked.component.as_str(), picked.end_name()),
        ("elbow", "b")
    );
}

#[test]
fn a_connected_end_stays_with_its_component() {
    // Only the street elbow's plain end goes into a socket.
    let socket_end = end(socket("b", "press", "22", 22.0), "Stainless steel");
    let street = chosen(json!({"shape": "elbow_90"}), Some(&socket_end));
    assert_eq!(component(&street), "street-elbow");
    assert_eq!(street.choice.connected_end.as_deref(), Some("b"));
    // A pipe there begins at its own first end, not at that name.
    let mut pipe = street.choice.clone();
    pipe.shape = Some(PipeShape::Pipe);
    let pipe = chosen(serde_json::to_value(&pipe).unwrap(), Some(&socket_end));
    assert_eq!(pipe.connected_ends, ["a", "b"]);
    assert_eq!(pipe.choice.connected_end.as_deref(), Some("a"));
    // The pipe's other end, asked for, stays in another size of it.
    let mut other = pipe.choice.clone();
    other.connected_end = Some("b".to_owned());
    other.size = Some("28".to_owned());
    let other = chosen(serde_json::to_value(&other).unwrap(), None);
    assert_eq!(component(&other), "pipe");
    assert_eq!(other.choice.size.as_deref(), Some("28"));
    assert_eq!(other.choice.connected_end.as_deref(), Some("b"));
}

#[test]
fn a_round_end_or_a_hole_asks_for_the_nearest_size() {
    // A bar of 28: a socket of 28 goes on it, and no pipe.
    let bar = Target::Round {
        side: MountThreadSide::Outside,
        diameter: Some(28.0),
        thread: None,
    };
    let on_bar = chosen(json!({"joint": "press", "shape": "elbow_90"}), Some(&bar));
    assert_eq!(on_bar.choice.size.as_deref(), Some("28"));
    // The pipe that was asked for gives way, and why is known.
    let pipe = chosen(json!({"joint": "press", "shape": "pipe"}), Some(&bar));
    assert_eq!(pipe.choice.shape, Some(PipeShape::Elbow90));
    assert_eq!(pipe.moved, [ChoiceField::Shape]);
    assert_eq!(pipe.unfit, Some(Misfit::BothOutside));
    assert_eq!(pipe.problem, None);
    // A hole of 25 takes the pipe of 22.
    let hole = Target::Round {
        side: MountThreadSide::Inside,
        diameter: Some(25.0),
        thread: None,
    };
    let into = chosen(json!({"joint": "press", "shape": "pipe"}), Some(&hole));
    assert_eq!(into.choice.size.as_deref(), Some("22"));
}

#[test]
fn a_threaded_end_offers_the_ways_on_from_it() {
    // An adapter from the thread to press: Joint offers both, the shapes
    // only what goes there.
    let tee = end(thread("a", "inside"), "Stainless steel");
    let first = chosen(json!({"shape": "elbow_90"}), Some(&tee));
    assert_eq!(
        possible(&first.joints),
        [PanelJoint::Threaded, PanelJoint::Press]
    );
    let press = chosen(
        json!({"joint": "press", "shape": "elbow_90", "by_hand": ["joint"]}),
        Some(&tee),
    );
    assert_eq!(press.choice.joint, Some(PanelJoint::Press));
    assert_eq!(possible(&press.shapes), [PipeShape::Nipple]);
    assert_eq!(press.choice.shape, Some(PipeShape::Nipple));
    assert_eq!(press.connected_ends, ["b"]);
    assert_eq!(press.unfit, Some(Misfit::Joint));
    // While a component is edited, what it is stays.
    let library = library();
    let parts: Vec<&PipingPart> = library.iter().collect();
    let choice = serde_json::from_value(
        json!({"joint": "press", "shape": "elbow_90", "by_hand": ["joint"]}),
    );
    let edited = choose_for_edit(&parts, &choice.unwrap(), Some(&tee));
    assert_eq!(edited.choice.shape, Some(PipeShape::Elbow90));
    assert_eq!(edited.problem, Some(NoneLeft::End(Misfit::Joint)));
}

#[test]
fn an_adapter_at_an_end_takes_the_pipe_of_the_ends_bore() {
    // R 1/2 with the pipes 12, 18 (DN 15 as the thread) and 22.
    let sizes: Vec<Value> = [("12", 12.0, 10), ("18", 18.0, 15), ("22", 22.0, 20)]
        .into_iter()
        .map(|(pipe, diameter, dn)| {
            let mut taper = thread("a", "outside");
            taper["port"]["size"] = json!("DN 15 (1/2\")");
            let press = socket("b", "press", &format!("{pipe} (DN {dn})"), diameter);
            json!({"shape": "nipple", "material": "Copper", "options": {"Size": pipe},
                   "ends": [taper, press]})
        })
        .collect();
    let part: PipingPart = serde_json::from_value(
        json!({"library": "pipes", "library_name": "Pipes", "url": "", "rev": "",
               "access": "", "component": "adapter", "name": "adapter", "length": null,
               "sizes": sizes}),
    )
    .unwrap();
    let tee = end(thread("a", "inside"), "Copper");
    let size = |choice: Value| {
        let choice: PipingChoice = serde_json::from_value(choice).unwrap();
        let chosen = choose(&[&part], &choice, Some(&tee));
        chosen.picked.unwrap().size.options["Size"].clone()
    };
    assert_eq!(size(json!({})), "18");
    // The last one's pipe gives way, one chosen by hand stays.
    assert_eq!(size(json!({"options": {"Size": "22"}})), "18");
    assert_eq!(
        size(json!({"options": {"Size": "22"}, "by_hand": ["options"]})),
        "22"
    );
}

#[test]
fn a_reducer_has_its_sizes_both_ways_and_turns_for_them() {
    let sizes: Vec<Value> = [(22, 15), (22, 18), (28, 22), (35, 22), (35, 28)]
        .into_iter()
        .map(|(large, small)| {
            let end = |name: &str, d: i32| socket(name, "press", &d.to_string(), d.into());
            json!({"shape": "reducer", "material": "Copper",
                   "options": {"Size": large.to_string(), "Small": small.to_string()},
                   "ends": [end("large", large), end("small", small)]})
        })
        .collect();
    let part: PipingPart = serde_json::from_value(
        json!({"library": "pipes", "library_name": "Pipes", "url": "", "rev": "",
               "access": "", "component": "reducer", "name": "reducer", "length": null,
               "order": ["Size", "Small"], "sizes": sizes}),
    )
    .unwrap();
    let pipe = end(plain("b", "press", "22", 22.0), "Copper");
    let on_pipe = |choice: Value| {
        let choice: PipingChoice = serde_json::from_value(choice).unwrap();
        choose(&[&part], &choice, Some(&pipe))
    };
    let stands = |chosen: &Chosen| {
        let picked = chosen.picked.as_ref().unwrap();
        let size = |name: &str| picked.size.options[name].clone();
        assert_eq!(
            chosen.choice.connected_end.as_deref(),
            Some(picked.end_name())
        );
        (picked.end_name().to_owned(), size("Size"), size("Small"))
    };
    let is =
        |end: &str, large: &str, small: &str| (end.to_owned(), large.to_owned(), small.to_owned());
    let first = on_pipe(json!({}));
    assert_eq!(first.options[0].values, ["22", "28", "35"]);
    assert_eq!(stands(&first), is("large", "22", "15"));
    // A larger one is there by its small end, and back.
    let up = json!({"options": {"Size": "28", "Small": "15"}, "by_hand": ["options"],
                    "component": {"library": "pipes", "component": "reducer"},
                    "connected_end": "large"});
    assert_eq!(stands(&on_pipe(up)), is("small", "28", "22"));
    let down = json!({"options": {"Size": "22", "Small": "22"}, "by_hand": ["options"],
                      "component": {"library": "pipes", "component": "reducer"},
                      "connected_end": "small"});
    assert_eq!(stands(&on_pipe(down)), is("large", "22", "15"));
    // The end chosen: the sizes it has.
    let turned = json!({"options": {"Size": "22", "Small": "15"},
                        "by_hand": ["connected_end"],
                        "component": {"library": "pipes", "component": "reducer"},
                        "connected_end": "small"});
    assert_eq!(stands(&on_pipe(turned)), is("small", "28", "22"));
}

#[test]
fn without_components_the_panel_says_so() {
    let none = choose(&[], &PipingChoice::default(), None);
    assert_eq!(none.problem, Some(NoneLeft::Libraries));
    assert!(none.materials.is_empty() && none.picked.is_none());
}
