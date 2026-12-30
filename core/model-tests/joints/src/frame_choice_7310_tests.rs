// SPDX-License-Identifier: MIT
//! A placement that leaves the mount frame to MitCad takes the end that fits
//! the place (mitcad#7310): a threaded end the thread there, an end without
//! one the diameter, also when the outside of a collar with a hole is
//! picked. A frame named stays, and so does a size set by hand.
//!
//! The target is a collar standing on the plane z = 0: a tube whose round
//! faces, edges and end face the mock kernel is told. Its first body feature
//! is `F3`, as the shop's design begins with two planes.

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat};

use super::holes_6920::{
    EPS, Hole, Shop, add, kernel, parameters, query, round, run, shop_with, table,
};

const TOP: f64 = 20.0;

/// A design with a box, the frames given in their order and a table.
fn part(
    values: &[(&str, &str)],
    frames: &[Value],
    options: &[&str],
    others: &[&str],
    rows: &[Value],
) -> String {
    let mut doc = Document::new(kernel());
    parameters(&mut doc, values);
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40, "width": 40,
               "height": 30, "operation": "new_body"}),
    );
    for frame in frames {
        add(&mut doc, frame.clone());
    }
    if !rows.is_empty() {
        table(&mut doc, options, others, rows);
    }
    doc.to_json()
}

/// A bore's frame at the upper end: a press end.
fn bore(name: &str, diameter: &str) -> Value {
    json!({"type": "joint_origin", "geometry": "xy", "offset": 30,
           "mount": {"name": name, "kind": "hole", "diameter": diameter}})
}

/// An outside threaded end below, 10 mm long: its shoulder at z = 0.
fn outside(name: &str, thread: &str) -> Value {
    json!({"type": "joint_origin", "geometry": "xy", "offset": -10, "flip": true,
           "mount": {"name": name, "kind": "shaft",
                     "thread": {"side": "outside", "designation": thread, "length": 10,
                                "shoulder": -10}}})
}

/// An inside threaded end above, 10 mm deep, its rim at z = 30.
fn inside(name: &str, thread: &str) -> Value {
    json!({"type": "joint_origin", "geometry": "xy", "offset": 20,
           "mount": {"name": name, "kind": "hole",
                     "thread": {"side": "inside", "designation": thread, "length": 10,
                                "rim": 10}}})
}

const PIPES: [(&str, &str); 4] = [("22", "3/4"), ("22", "1"), ("28", "1"), ("15", "3/4")];

/// A press end and a threaded end, the press end first or last, for the
/// pipes 15, 22 and 28 with the threads G 3/4 and G 1 (none for 15 with G 1).
fn adapter(press_first: bool) -> String {
    let mut frames = [bore("press", "Pipe_D"), outside("thread", "Thread_Name")];
    if !press_first {
        frames.reverse();
    }
    let rows: Vec<Value> = PIPES
        .iter()
        .map(|(pipe, thread)| {
            json!({"name": format!("{pipe} x {thread}"),
                   "values": {"Pipe": format!("'{pipe}'"), "Thread": format!("'{thread}'"),
                              "Pipe_D": format!("{pipe} mm"),
                              "Thread_Name": format!("'G {thread}'")}})
        })
        .collect();
    part(
        &[
            ("Pipe", "'22'"),
            ("Thread", "'3/4'"),
            ("Pipe_D", "22 mm"),
            ("Thread_Name", "'G 3/4'"),
        ],
        &frames,
        &["Pipe", "Thread"],
        &["Pipe_D", "Thread_Name"],
        &rows,
    )
}

/// The same with one option for both ends, 28 x 1 before 22 x 1.
fn adapter_by_one_size() -> String {
    let rows: Vec<Value> = [("22", "3/4"), ("28", "1"), ("22", "1")]
        .iter()
        .map(|(pipe, thread)| {
            json!({"name": format!("{pipe} x {thread}"),
                   "values": {"Size": format!("'{pipe} x {thread}'"),
                              "Pipe_D": format!("{pipe} mm"),
                              "Thread_Name": format!("'G {thread}'")}})
        })
        .collect();
    part(
        &[
            ("Size", "'22 x 3/4'"),
            ("Pipe_D", "22 mm"),
            ("Thread_Name", "'G 3/4'"),
        ],
        &[bore("press", "Pipe_D"), outside("thread", "Thread_Name")],
        &["Size"],
        &["Pipe_D", "Thread_Name"],
        &rows,
    )
}

/// An adapter whose ends name their nominal bores: a pipe's size, its bore
/// and the thread with its own.
fn adapter_with_bores() -> String {
    let rows: Vec<Value> = [
        ("22 (DN 20)", 22, "3/4", 20, "Copper"),
        ("22 (DN 20)", 22, "1", 25, "Copper"),
        ("28 (DN 25)", 28, "1", 25, "Copper"),
        ("22 (DN 20)", 22, "3/4", 20, "Chrome"),
        ("22 (DN 20)", 22, "1", 25, "Chrome"),
    ]
    .iter()
    .map(|(pipe, diameter, thread, dn, material)| {
        json!({"name": format!("{diameter} x {thread}, {material}"),
               "values": {"Pipe": format!("'{pipe}'"), "Thread": format!("'{thread}'"),
                          "Material": format!("'{material}'"),
                          "Pipe_D": format!("{diameter} mm"),
                          "Thread_Name": format!("'R {thread}'"),
                          "Thread_Size": format!("'DN {dn}'")}})
    })
    .collect();
    let mut press = bore("press", "Pipe_D");
    press["mount"]["port"] = json!({"joint": "press", "side": "inside",
        "size": {"param": "Pipe"}, "diameter": "Pipe_D", "depth": 10});
    let mut thread = outside("thread", "Thread_Name");
    thread["mount"]["port"] =
        json!({"joint": "thread", "side": "outside", "size": {"param": "Thread_Size"}});
    part(
        &[
            ("Pipe", "'22 (DN 20)'"),
            ("Thread", "'3/4'"),
            ("Material", "'Copper'"),
            ("Pipe_D", "22 mm"),
            ("Thread_Name", "'R 3/4'"),
            ("Thread_Size", "'DN 20'"),
        ],
        &[press, thread],
        &["Pipe", "Thread", "Material"],
        &["Pipe_D", "Thread_Name", "Thread_Size"],
        &rows,
    )
}

/// A design without sizes.
fn plain(frames: &[Value]) -> String {
    part(&[], frames, &[], &[], &[])
}

/// A collar as a design of its own, its tube `F3` as in the shop's: 42 mm
/// outside, G 1 in its bore of 30.3 mm.
fn collar_design() -> Shop {
    let mut shop = Shop::bare();
    tube(&mut shop, 42.0, 30.3, Some(("side1", false)));
    shop
}

fn shop() -> Shop {
    let one = |name| outside(name, "G 1");
    shop_with(vec![
        ("adapter", adapter(true)),
        ("adapter-turned", adapter(false)),
        ("adapter-one", adapter_by_one_size()),
        ("adapter-bores", adapter_with_bores()),
        (
            "reducer",
            plain(&[outside("small", "G 3/4"), outside("large", "G 1")]),
        ),
        (
            "elbow",
            plain(&[inside("socket", "G 1"), outside("spigot", "G 1")]),
        ),
        ("nipple-even", plain(&[one("end_a"), one("end_b")])),
        (
            "cover",
            plain(&[
                bore("press", "22 mm"),
                json!({"type": "joint_origin", "geometry": "xy", "flip": true,
                       "mount": {"name": "back", "kind": "face"}}),
            ]),
        ),
        ("collar", collar_design().doc.to_json()),
    ])
}

fn edge(a: &str, b: &str) -> String {
    format!("E{{{a}|{b}}}")
        .parse::<EdgeName>()
        .unwrap()
        .to_string()
}

/// Tells the kernel a collar's round faces, their edges at its upper end and
/// the ring there, by the names of the outside, the bore and the ring.
fn tell_collar(shop: &Shop, [out, bore, ring]: [&str; 3], outer: f64, inner: f64) {
    shop.tell(out, round(outer, TOP, 0.0, false));
    shop.tell(bore, round(inner, TOP, 0.0, true));
    let center = [0.0, 0.0, TOP];
    let kernel = shop.doc.kernel();
    kernel.surfaces.borrow_mut().insert(
        ring.to_owned(),
        SurfaceGeometry::Plane {
            origin: center,
            normal: [0.0, 0.0, 1.0],
        },
    );
    let mut boundary = Vec::new();
    for (face, diameter) in [(out, outer), (bore, inner)] {
        let radius = diameter / 2.0;
        let name = edge(face, ring);
        let start = [radius, 0.0, TOP];
        kernel.edge_curves.borrow_mut().insert(
            name.clone(),
            CurveGeometry::Circle {
                center,
                normal: [0.0, 0.0, 1.0],
                radius,
                start,
                end: start,
            },
        );
        let circle = Curve3::Conic {
            center,
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        boundary.push((name.parse::<EdgeName>().unwrap(), circle));
    }
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(ring.to_owned(), boundary);
}

/// Tells the kernel the crests a modeled G 1 left of a bore, by their face's
/// name: the cut is wider than the bore, so its own face is gone.
fn tell_crests(shop: &Shop, face: &str) {
    shop.tell(face, round(30.291, TOP, 0.0, true));
}

/// A collar's tube in the active component, with a thread on a face of it
/// (`side0` its outside, `side1` its bore), modeled (in the bore) or not; its
/// name.
fn tube(shop: &mut Shop, outer: f64, inner: f64, thread: Option<(&str, bool)>) -> String {
    let name = add(
        &mut shop.doc,
        json!({"type": "tube", "plane": "xy", "center": [0, 0], "diameter": outer,
               "inner_diameter": inner, "height": TOP, "operation": "new_body"}),
    );
    let [out, bore, ring] = ["side0", "side1", "top"].map(|face| format!("{name}:{face}"));
    tell_collar(shop, [&out, &bore, &ring], outer, inner);
    if let Some((face, modeled)) = thread {
        let cut = add(
            &mut shop.doc,
            json!({"type": "thread", "faces": [{"body": format!("{name}.b0"),
                                                "face": format!("{name}:{face}")}],
                   "thread": {"standard": "whitworth", "designation": "G 1"},
                   "modeled": modeled}),
        );
        if modeled {
            tell_crests(shop, &format!("{cut}:thread({name}:{face})"));
        }
    }
    name
}

/// A collar in its own component, and what can be picked at its upper end.
struct Collar {
    occurrence: OccurrenceUid,
    tube: String,
}

impl Collar {
    fn at(&self, geometry: Value) -> Value {
        json!({"occurrence": self.occurrence.to_string(), "geometry": geometry,
               "toward": [0, 0, 1]})
    }

    fn face(&self, face: &str) -> Value {
        let tube = &self.tube;
        self.at(json!({"body": format!("{tube}.b0"), "face": format!("{tube}:{face}")}))
    }

    fn edge(&self, face: &str) -> Value {
        let tube = &self.tube;
        let edge = edge(&format!("{tube}:{face}"), &format!("{tube}:top"));
        self.at(json!({"body": format!("{tube}.b0"), "edge": edge}))
    }

    /// Its hole's wall and rim, its outer edge and outer round face.
    fn picks(&self) -> [Value; 4] {
        [
            self.face("side1"),
            self.edge("side1"),
            self.edge("side0"),
            self.face("side0"),
        ]
    }
}

fn collar(shop: &mut Shop, outer: f64, inner: f64, thread: Option<(&str, bool)>) -> Collar {
    let (_, occurrence) = shop
        .doc
        .create_component(None, Transform::IDENTITY, true)
        .unwrap();
    let tube = tube(shop, outer, inner, thread);
    shop.doc.activate_component(ComponentUid::ROOT).unwrap();
    Collar { occurrence, tube }
}

fn fit(at: &Value) -> Value {
    json!({"at": at, "frame_choice": "fit", "size": "by_hole"})
}

fn shown(shop: &Shop, component: &str, config: &str, mount: &Value) -> Value {
    let fields = Shop::asked(component, config, mount, ("query", "mount_preview"));
    let shown = query(&shop.doc, fields);
    assert_eq!(shown["problems"], json!([]), "{component} {mount}: {shown}");
    shown
}

/// Why a frame was taken, without its place.
fn why(shown: &Value) -> Value {
    let mut why = shown["frame_choice"].clone();
    why.as_object_mut().unwrap().remove("place");
    why
}

/// The frame a component takes at a pick, why, and its row there.
fn taken(shop: &Shop, component: &str, config: &str, at: &Value) -> (String, Value, Value) {
    let shown = shown(shop, component, config, &fit(at));
    (
        shown["frame"].as_str().unwrap().to_owned(),
        why(&shown),
        shown["size"]["config"].clone(),
    )
}

fn assert_origin(shown: &Value, z: f64) {
    let at: [f64; 3] = std::array::from_fn(|i| shown["at"]["origin"][i].as_f64().unwrap());
    assert!(
        at[0].abs() < EPS && at[1].abs() < EPS && (at[2] - z).abs() < EPS,
        "{at:?}: {shown}"
    );
}

#[test]
fn a_threaded_end_goes_into_the_thread_wherever_its_collar_is_picked() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let mut placements = Vec::new();
    for component in ["adapter", "adapter-turned"] {
        for (i, pick) in target
            .picks()
            .iter()
            .chain([&target.face("top")])
            .enumerate()
        {
            let shown = shown(&s, component, "22 x 3/4", &fit(pick));
            assert_eq!(shown["frame"], "thread", "{component} {pick}: {shown}");
            assert_eq!(shown["frame_choice"]["by"], "thread", "{shown}");
            assert_eq!(shown["frame_choice"]["thread"], "G 1", "{shown}");
            // The pipe's size stays.
            assert_eq!(shown["size"]["config"], "22 x 1", "{shown}");
            assert_origin(&shown, TOP);
            // (Its wall's own frame is turned about the axis.)
            if i > 0 {
                placements.push(shown["placement"].clone());
            }
        }
    }
    // As when the hole's rim is picked, for all.
    assert!(
        placements.iter().all(|at| *at == placements[0]),
        "{placements:?}"
    );
    // On the hole's rim, not on the outer edge that was picked.
    let outer = shown(&s, "adapter", "22 x 3/4", &fit(&target.edge("side0")));
    assert_eq!(
        outer["target"]["geometry"],
        target.edge("side1")["geometry"],
        "{outer}"
    );
    assert_eq!(
        outer["frame_choice"]["place"],
        target.edge("side1")["geometry"],
        "{outer}"
    );
    let own = shown(&s, "adapter", "22 x 3/4", &fit(&target.edge("side1")));
    assert_eq!(own["frame_choice"]["place"], Value::Null, "{own}");
}

#[test]
fn an_outer_edge_seen_from_behind_still_opens_its_own_way() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let mut pick = target.edge("side0");
    let front = shown(&s, "adapter", "22 x 1", &fit(&pick));
    pick["toward"] = json!([0.6, 0, -0.8]);
    let behind = shown(&s, "adapter", "22 x 1", &fit(&pick));
    assert_eq!(behind["frame"], "thread", "{behind}");
    assert_eq!(behind["placement"], front["placement"], "{behind}");
}

#[test]
fn the_press_end_goes_onto_a_pipe() {
    let mut s = shop();
    let pipe = collar(&mut s, 22.0, 20.0, None);
    for component in ["adapter", "adapter-turned"] {
        for pick in &pipe.picks() {
            let shown = shown(&s, component, "15 x 3/4", &fit(pick));
            assert_eq!(shown["frame"], "press", "{component} {pick}: {shown}");
            assert_eq!(
                why(&shown),
                json!({"by": "diameter", "diameter": 22.0}),
                "{shown}"
            );
            // The thread it has stays.
            assert_eq!(shown["size"]["config"], "22 x 3/4", "{shown}");
            assert_origin(&shown, TOP);
        }
    }
}

#[test]
fn an_adapter_of_one_nominal_bore_stays_so_in_another_size() {
    // A taper thread into the parallel G 1 of a collar.
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let pick = &target.picks()[0];
    let row = |config: &str| taken(&s, "adapter-bores", config, pick).2;
    assert_eq!(row("22 x 3/4, Copper"), "28 x 1, Copper");
    // The size that fits already stays; and so does the material, which has
    // no such row.
    assert_eq!(row("22 x 1, Copper"), "22 x 1, Copper");
    assert_eq!(row("22 x 3/4, Chrome"), "22 x 1, Chrome");
    // The pipe chosen by hand stays.
    let mut by_hand = fit(pick);
    by_hand["size_kept"] = json!(["press"]);
    let kept = shown(&s, "adapter-bores", "22 x 3/4, Copper", &by_hand);
    assert_eq!(kept["size"]["config"], "22 x 1, Copper", "{kept}");
}

#[test]
fn a_mount_frame_picked_offers_itself_alone() {
    let mut s = shop();
    let target = collar(&mut s, 22.0, 18.0, None);
    let of = s
        .doc
        .assembly()
        .occurrence(target.occurrence)
        .unwrap()
        .component;
    s.doc.activate_component(of).unwrap();
    let frame = add(
        &mut s.doc,
        json!({"type": "joint_origin", "geometry": "xy", "offset": TOP,
               "mount": {"name": "end", "kind": "hole",
                         "thread": {"side": "inside", "designation": "G 1", "length": 10,
                                    "rim": 0}}}),
    );
    s.doc.activate_component(ComponentUid::ROOT).unwrap();
    let by_name = json!({"occurrence": target.occurrence.to_string(), "frame": "end"});
    for component in ["adapter", "adapter-turned"] {
        for pick in [&target.at(json!(frame)), &by_name] {
            let (end, by, row) = taken(&s, component, "22 x 3/4", pick);
            assert_eq!(end, "thread");
            assert_eq!(by, json!({"by": "thread", "thread": "G 1"}));
            assert_eq!(row, "22 x 1");
        }
    }
}

#[test]
fn the_other_side_is_the_components_frame_where_no_face_tells_it() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, None);
    // A thread cut into its only wall.
    let wall = format!("{}:side1", target.tube);
    let kernel = s.doc.kernel();
    kernel.surfaces.borrow_mut().remove(&wall);
    kernel.face_cylinders.borrow_mut().remove(&wall);
    kernel.hole_radii.borrow_mut().remove(&wall);
    let of = s
        .doc
        .assembly()
        .occurrence(target.occurrence)
        .unwrap()
        .component;
    s.doc.activate_component(of).unwrap();
    let frame = add(
        &mut s.doc,
        json!({"type": "joint_origin", "geometry": "xy", "offset": TOP - 10.0,
               "mount": {"name": "end", "kind": "hole",
                         "thread": {"side": "inside", "designation": "G 1", "length": 10,
                                    "rim": 10}}}),
    );
    s.doc.activate_component(ComponentUid::ROOT).unwrap();
    let shown = shown(&s, "adapter", "22 x 3/4", &fit(&target.edge("side0")));
    assert_eq!(shown["frame"], "thread", "{shown}");
    assert_eq!(shown["target"]["geometry"], json!(frame), "{shown}");
    assert_eq!(shown["target"]["frame"], "end", "{shown}");
}

#[test]
fn the_end_with_the_threads_size_and_side_goes_there() {
    let mut s = shop();
    let tapped = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let threaded = collar(&mut s, 33.249, 27.0, Some(("side0", false)));
    for pick in &tapped.picks() {
        assert_eq!(taken(&s, "reducer", "", pick).0, "large");
        assert_eq!(taken(&s, "elbow", "", pick).0, "spigot");
        // Two equal ends: the first.
        assert_eq!(taken(&s, "nipple-even", "", pick).0, "end_a");
    }
    // Onto the outside thread, also by the pipe's bore.
    for pick in &threaded.picks() {
        let (end, by, _) = taken(&s, "elbow", "", pick);
        assert_eq!(end, "socket", "{pick}");
        assert_eq!(by["by"], "thread", "{by}");
    }
}

#[test]
fn a_hole_without_a_thread_takes_an_end_by_its_diameter() {
    let mut s = shop();
    let bored = collar(&mut s, 42.0, 30.3, None);
    for pick in &bored.picks() {
        let (end, by, row) = taken(&s, "adapter", "22 x 3/4", pick);
        assert_eq!(end, "thread", "{pick}");
        assert_eq!(by, json!({"by": "diameter", "diameter": 30.3}));
        assert_eq!(row, "22 x 1");
    }
    // Both sides fit: the one picked.
    let both = collar(&mut s, 28.0, 24.2, None);
    let by = |pick: &Value| taken(&s, "adapter", "28 x 1", pick).0;
    assert_eq!(by(&both.edge("side0")), "press");
    let config = "22 x 3/4";
    let by = |pick: &Value| taken(&s, "adapter", config, pick).0;
    assert_eq!(by(&both.edge("side1")), "thread");
    assert_eq!(by(&both.face("side1")), "thread");
}

#[test]
fn a_size_set_by_hand_stays_and_the_kind_of_thread_chooses_the_end() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let pick = target.edge("side0");
    let kept = json!({"at": pick, "frame_choice": "fit", "size": "by_hole",
                      "size_kept": ["thread"]});
    let words = "adapter in this size does not fit the hole's thread G 1";
    let options_say = json!({"at": pick, "frame_choice": "fit"});
    for mount in [&kept, &options_say] {
        let shown = shown(&s, "adapter", "22 x 3/4", mount);
        assert_eq!(shown["frame"], "thread", "{shown}");
        assert_eq!(why(&shown), json!({"by": "kind"}), "{shown}");
        assert_eq!(shown["size"], Value::Null, "{shown}");
        assert_eq!(shown["size_problem"], words, "{shown}");
    }
    // The size that fits, set by hand.
    let fits = shown(&s, "adapter", "22 x 1", &kept);
    assert_eq!(fits["frame_choice"]["by"], "thread", "{fits}");
    assert_eq!(fits["size_problem"], Value::Null, "{fits}");
    // A size that is there, but not for the pipe chosen.
    let other = shown(&s, "adapter", "15 x 3/4", &fit(&pick));
    assert_eq!(other["frame"], "thread", "{other}");
    let why = other["size_problem"].as_str().unwrap();
    assert!(why.contains("not with the other options chosen"), "{why}");
}

#[test]
fn a_size_with_one_option_for_both_ends_keeps_the_other_end() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let (end, _, row) = taken(&s, "adapter-one", "22 x 3/4", &target.edge("side0"));
    assert_eq!((end.as_str(), row), ("thread", json!("22 x 1")));
}

#[test]
fn a_frame_named_stays_and_nothing_is_chosen_unasked() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let pick = target.edge("side0");
    let named = json!({"at": pick, "frame": "press", "frame_choice": "fit"});
    let unasked = json!({"at": pick});
    for mount in [&named, &unasked] {
        let shown = shown(&s, "adapter", "22 x 3/4", mount);
        assert_eq!(shown["frame"], "press", "{shown}");
        assert_eq!(shown["frame_choice"], Value::Null, "{shown}");
        assert_eq!(
            shown["target"]["geometry"], pick["geometry"],
            "on what was picked: {shown}"
        );
    }
}

#[test]
fn a_flat_face_takes_the_first_frame_that_lies_on_one() {
    let mut s = shop();
    let block = s.block("Block", 0.0, 20.0, &[Hole(50.0, 0.0, 20.0, None)]);
    let body = &block.picks[0]["geometry"]["body"];
    let name = body.as_str().unwrap().trim_end_matches(".b0");
    let face = format!("{name}:top");
    s.doc.kernel().surfaces.borrow_mut().insert(
        face.clone(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let pick = json!({"occurrence": block.occurrence.to_string(),
                      "geometry": {"body": body, "face": face}, "toward": [0, 0, 1]});
    let (end, by, _) = taken(&s, "cover", "", &pick);
    assert_eq!((end.as_str(), by), ("back", json!({"by": "kind"})));
    // None goes there: refused as before.
    let fields = Shop::asked("elbow", "", &fit(&pick), ("query", "mount_preview"));
    let refused = query(&s.doc, fields);
    let why = refused["problems"][0].as_str().unwrap();
    assert!(
        why.contains("goes into a hole or onto a shaft: pick its round face or its rim"),
        "{why}"
    );
}

#[test]
fn it_is_placed_by_the_end_shown_in_one_step() {
    let mut s = shop();
    let target = collar(&mut s, 42.0, 30.3, Some(("side1", false)));
    let mount = fit(&target.edge("side0"));
    let shown = shown(&s, "adapter", "22 x 3/4", &mount);
    let depth = s.doc.undo_depth();
    let made = run(
        &mut s.doc,
        Shop::asked("adapter", "22 x 3/4", &mount, ("cmd", "insert_component")),
    );
    assert_eq!(s.doc.undo_depth(), depth + 1);
    for field in ["frame", "frame_choice", "placement", "target", "size"] {
        assert_eq!(made["mount"][field], shown[field], "{field}: {made}");
    }
    let joints = query(&s.doc, json!({"query": "joints"}));
    let joint = &joints["joints"][0];
    assert_eq!(joint["solved"], true, "{joint}");
    assert_eq!(
        joint["b"]["geometry"],
        target.edge("side1")["geometry"],
        "{joint}"
    );
    // The file has the frame, not the wish.
    assert!(!s.doc.to_json().contains("frame_choice"));
}

#[test]
fn the_thread_there_counts_cosmetic_and_modeled() {
    for modeled in [false, true] {
        let mut s = shop();
        let target = collar(&mut s, 42.0, 30.3, Some(("side1", modeled)));
        let (end, by, _) = taken(&s, "adapter", "22 x 3/4", &target.edge("side0"));
        assert_eq!((end.as_str(), &by["by"]), ("thread", &json!("thread")));
    }
}

/// The threaded end goes into the thread of the one inserted collar, whose
/// outer round face is picked: by the body's name and the face's.
fn assert_goes_into_the_inserted(shop: &Shop, body: BodyUid, face: &str) {
    let instances = shop.doc.instances();
    let on = instances.iter().find(|instance| instance.body == body);
    let path: Vec<String> = on
        .expect("the inserted body's instance")
        .path
        .iter()
        .map(ToString::to_string)
        .collect();
    let pick = json!({"occurrence": path.join("/"),
                      "geometry": {"body": body, "face": face}, "toward": [0, 0, 1]});
    let (end, by, row) = taken(shop, "adapter", "22 x 3/4", &pick);
    assert_eq!((end.as_str(), &by["by"]), ("thread", &json!("thread")));
    assert_eq!(by["thread"], "G 1", "{by}");
    assert_eq!(row, "22 x 1");
}

const COLLAR_FACES: [&str; 3] = ["F3:side0", "F3:side1", "F3:top"];

/// The collar inserted as its bodies (a design file linked, or a library
/// component with no values of its own), and its faces: they have numbers
/// there, by the link's record of the source's.
fn linked_collar(shop: &Shop) -> (BodyUid, [String; 3]) {
    shop.doc
        .features()
        .find_map(|entry| {
            let FeatureDef::Base(base) = &entry.def else {
                return None;
            };
            let body = base.bodies.first()?;
            let names = &body.source.as_ref()?.faces;
            let first = body.first_face.unwrap_or(0) as usize;
            let numbered = |face: &str| {
                let place = names
                    .iter()
                    .position(|names| names.iter().any(|name| name == face))?;
                Some(format!("{}:import({})", entry.uid, first + place))
            };
            let [out, bore, ring] = COLLAR_FACES.map(numbered);
            Some((
                BodyUid::new(entry.uid, body.number.unwrap_or(0)),
                [out?, bore?, ring?],
            ))
        })
        .expect("the linked body")
}

/// The collar inserted as a derived part (a library component with values
/// or modeled threads), and its faces: they are named after the design's.
fn derived_collar(shop: &Shop) -> (BodyUid, [String; 3]) {
    let part = shop
        .doc
        .features()
        .find(|entry| matches!(entry.def, FeatureDef::DerivedPart(_)))
        .expect("the library's part")
        .uid;
    let faces = COLLAR_FACES.map(|face| format!("{part}:part({face})"));
    (BodyUid::new(part, 0), faces)
}

#[test]
fn the_thread_of_a_linked_component_counts() {
    let dir = mitcad_model::testing::unique_temp_dir("7310-linked-thread");
    collar_design()
        .doc
        .save_file(&dir.join("collar.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut s = shop();
    tell_collar(&s, COLLAR_FACES, 42.0, 30.3);
    run(
        &mut s.doc,
        json!({"cmd": "insert_component", "path": "collar.mitcad", "name": "Collar",
               "base": dir.to_string_lossy()}),
    );
    let (body, faces) = linked_collar(&s);
    tell_collar(&s, faces.each_ref().map(String::as_str), 42.0, 30.3);
    assert_goes_into_the_inserted(&s, body, &faces[0]);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn the_thread_of_a_library_component_counts_also_with_modeled_threads() {
    // As it is, with values of its own (none given) and with its threads
    // modeled: the first is linked as its bodies, the others are derived.
    for (values, modeled) in [(false, false), (true, false), (false, true)] {
        let mut s = shop();
        tell_collar(&s, COLLAR_FACES, 42.0, 30.3);
        let mut insert = Shop::asked("collar", "", &Value::Null, ("cmd", "insert_component"));
        insert.as_object_mut().unwrap().remove("mount");
        insert["modeled_threads"] = json!(modeled);
        if values {
            insert["parameters"] = json!({});
        }
        run(&mut s.doc, insert);
        let (body, faces) = if values || modeled {
            derived_collar(&s)
        } else {
            linked_collar(&s)
        };
        tell_collar(&s, faces.each_ref().map(String::as_str), 42.0, 30.3);
        if modeled {
            // (The design's thread is the feature after its tube.)
            let crests = format!("{}:part(F4:thread(F3:side1))", body.feature);
            tell_crests(&s, &crests);
        }
        let history = &s.doc.body_shape(body).expect("its body").history;
        assert_eq!(history.contains("thread("), modeled, "{history}");
        assert_goes_into_the_inserted(&s, body, &faces[0]);
    }
}
