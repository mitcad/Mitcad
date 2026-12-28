// SPDX-License-Identifier: MIT
//! How much a recompute of an assembly's joints does (mitcad#7018), with
//! the mock kernel: the tests count work ([`Document::joint_work`]), not
//! time. The assemblies are generated: chains of joined links.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

/// A design of `count` links in the root, each 10 mm along x after the one
/// before it and a little off, so that a joint moves it; the first grounded.
fn links(count: usize) -> (Document<MockKernel>, Vec<OccurrenceUid>) {
    let mut doc = Document::new(MockKernel::default());
    let (link, first) = doc
        .create_component(Some("Link"), Transform::IDENTITY, false)
        .unwrap();
    let placed = doc
        .apply(|state| {
            let mut placed = vec![first];
            for k in 1..count {
                let at = Transform::translation([10.0 * k as f64, 0.5, 0.0]);
                placed.push(state.assembly.place(link, ComponentUid::ROOT, at));
            }
            if let Some(base) = state.assembly.occurrence_mut(first) {
                base.grounded = true;
            }
            Ok(("Place Links".to_owned(), placed))
        })
        .unwrap();
    (doc, placed)
}

/// The joint of `kind` that puts link `a` 10 mm after link `b`.
fn joint(kind: &str, a: OccurrenceUid, b: OccurrenceUid) -> Value {
    json!({"type": "joint", "kind": kind,
           "a": {"occurrence": a.to_string(), "geometry": {"point": [0, 0, 0]}},
           "b": {"occurrence": b.to_string(), "geometry": {"point": [10, 0, 0]}}})
}

/// Adds the joints in one command, so in one recompute.
fn add(doc: &mut Document<MockKernel>, joints: &[Value]) -> Vec<FeatureUid> {
    let added = doc
        .add_features_with("Joints", |batch| {
            joints
                .iter()
                .map(|j| Ok(batch.add(&def(j.clone()), None, ComponentUid::ROOT)?.uid))
                .collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    for uid in &added {
        assert_eq!(doc.status(*uid), Some(&FeatureStatus::Ok));
    }
    added
}

/// What the joints of the recomputes `edit` makes took: the unit lookups,
/// the joints read and the solver's runs.
fn work(doc: &mut Document<MockKernel>, edit: impl FnOnce(&mut Document<MockKernel>)) -> [u64; 3] {
    let before = doc.joint_work();
    edit(doc);
    let after = doc.joint_work();
    std::array::from_fn(|i| after[i] - before[i])
}

/// The recompute of `count` rigid joints that chain the links to the
/// grounded one, in this order or the other way round.
fn rigid_chain(count: usize, reversed: bool) -> [u64; 3] {
    let (mut doc, placed) = links(count + 1);
    let mut joints: Vec<Value> = placed
        .windows(2)
        .map(|pair| joint("rigid", pair[1], pair[0]))
        .collect();
    if reversed {
        joints.reverse();
    }
    let taken = work(&mut doc, |doc| {
        add(doc, &joints);
    });
    for (k, o) in placed.iter().enumerate() {
        let at = doc.placement(*o).unwrap().translation;
        assert!(
            (at[0] - 10.0 * k as f64).abs() < 1e-6 && at[1].abs() < 1e-6,
            "{k}: {at:?}"
        );
    }
    assert_eq!(taken[2], count as u64);
    taken
}

/// Each joint of a chain that hangs on a grounded link moves one link and
/// looks at the joints on it, not at every joint before it.
#[test]
fn a_chain_of_joints_takes_work_by_its_length() {
    let [few, many] = [50, 200].map(|count| rigid_chain(count, false));
    for i in 0..2 {
        assert!(many[i] <= 5 * few[i], "{few:?} {many:?}");
        assert!(many[i] <= 60 * 200, "{many:?}");
    }
}

/// Added from its free end, the whole chain so far hangs on each new joint
/// and is part of its solve: the work of one joint grows with the chain,
/// and no faster.
#[test]
fn a_chain_added_from_its_end_takes_each_solve_its_joints() {
    let [few, many] = [30, 120].map(|count| rigid_chain(count, true));
    for i in 0..2 {
        let each = |taken: [u64; 3], count: u64| taken[i] / count;
        assert!(each(many, 120) <= 5 * each(few, 30), "{few:?} {many:?}");
        // At most 20 for each joint of each solve.
        assert!(many[i] <= 20 * (120 * 121 / 2), "{many:?}");
    }
}

/// Runs a command after which every feature works.
fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = give(doc, &command);
    assert!(result["error"].is_null(), "{command}: {result}");
    result
}

/// Runs a command that is taken; features may fail after it (`error`).
fn give(doc: &mut Document<MockKernel>, command: &Value) -> Value {
    match doc.command(&command.to_string()) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{command}: {e}"),
    }
}

/// An edit solves the joints it reaches and no others: of four chains of
/// five sliders on one grounded link, those of the edited chain from the
/// edited joint on. An edit after the joints, undo and redo solve none.
#[test]
fn an_edit_solves_only_the_joints_it_reaches() {
    let (mut doc, placed) = links(21);
    let mut joints = Vec::new();
    for chain in placed[1..].chunks(5) {
        let mut before = placed[0];
        for link in chain {
            joints.push(joint("slider", *link, before));
            before = *link;
        }
    }
    let mut added = Vec::new();
    let first = work(&mut doc, |doc| added = add(doc, &joints));
    assert_eq!(first[2], 20);

    // The second joint of the third chain.
    let mut edited = joints[11].clone();
    edited["x_offset"] = json!(4);
    let command = json!({"cmd": "edit_feature", "uid": added[11].to_string(), "def": edited});
    let at = doc.placement(placed[15]).unwrap().translation;
    let taken = work(&mut doc, |doc| {
        run(doc, command);
    });
    let now = doc.placement(placed[15]).unwrap().translation;
    assert!(
        ((now[0] - at[0]).abs() - 4.0).abs() < 1e-6,
        "{at:?} {now:?}"
    );
    assert!((1..=4).contains(&taken[2]), "{taken:?}");

    let block = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                       "width": 10, "height": 5, "operation": "new_body"});
    let taken = work(&mut doc, |doc| {
        doc.add_feature(&def(block), None).unwrap();
        doc.undo().unwrap();
        doc.undo().unwrap();
        doc.redo().unwrap();
    });
    assert_eq!(taken[2], 0, "{taken:?}");
}

fn at(x: f64, y: f64) -> Transform {
    Transform::translation([x, y, 0.0])
}

/// A design with one of each thing the joints' solves read: a grounded
/// base; parts on sliders and a turn of it, two of them in a rigid group
/// and two coupled by a motion link; a plate a constraint set holds on a
/// slider; a Frame with an Arm on a turn, placed twice, once Flexible;
/// posts a pattern copies, with a cap on a copy. Not `patterned`, without
/// the pattern: a recompute then goes on from where nothing changed.
fn machine(patterned: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let mut made = Vec::new();
    for (name, x) in [
        ("Base", 0.0),
        ("First", 20.3),
        ("Second", 40.1),
        ("Turn", 80.7),
        ("Rider", 100.9),
        ("Plate", 25.0),
        ("Post", 300.0),
        ("Cap", 0.3),
    ] {
        let placed = doc.create_component(Some(name), at(x, 0.7), false);
        made.push(placed.unwrap().1);
    }
    doc.set_occurrence_grounded(made[0], true).unwrap();
    doc.create_component(Some("Frame"), at(0.1, 200.0), true)
        .unwrap();
    let frame = doc.assembly().active;
    doc.create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    let on =
        |part: &str, point: [f64; 3]| json!({"occurrence": part, "geometry": {"point": point}});
    run(
        &mut doc,
        json!({"cmd": "add_joint", "name": "ArmTurn", "kind": "revolute",
               "a": on("Arm:1", [0.0; 3]), "b": {"geometry": {"point": [3, 0, 0]}}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .apply(|state| {
            let placed = state
                .assembly
                .place(frame, ComponentUid::ROOT, at(0.2, 400.0));
            Ok(("Place Frame".to_owned(), placed))
        })
        .unwrap();
    doc.set_occurrence_flexible(second, true).unwrap();
    if patterned {
        let post = made[6].to_string();
        doc.add_feature(
            &def(json!({"type": "circular_pattern",
                        "objects": {"type": "components", "occurrences": [post]},
                        "axis": "z", "quantity": 4, "angle": std::f64::consts::TAU})),
            None,
        )
        .unwrap();
    }
    let post = if patterned { "Post:2" } else { "Post:1" };
    for (name, kind, part, base, x) in [
        ("Slide1", "slider", "First:1", "Base:1", 20.0),
        ("Slide2", "slider", "Second:1", "First:1", 20.0),
        ("Turn1", "revolute", "Turn:1", "Base:1", 80.0),
        ("CapSlide", "slider", "Cap:1", post, 5.0),
        ("FrameSlide", "slider", "Frame:2", "Second:1", 30.0),
    ] {
        run(
            &mut doc,
            json!({"cmd": "add_joint", "name": name, "kind": kind,
                   "a": on(part, [0.0; 3]), "b": on(base, [x, 0.0, 0.0])}),
        );
    }
    run(
        &mut doc,
        json!({"cmd": "add_rigid_group", "occurrences": ["Second:1", "Rider:1"]}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_motion_link", "name": "Rack",
               "a": {"joint": "Turn1", "motion": "rz"},
               "b": {"joint": "Slide1", "motion": "tz"},
               "coupling": {"type": "rack_pinion", "radius": 2}}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_constraint_set", "rows": [
            {"type": "align", "offset": 6, "flip": true,
             "a": {"occurrence": "Plate:1", "geometry": "xy"},
             "b": {"occurrence": "First:1", "geometry": "xy"}}]}),
    );
    doc
}

/// What the recompute left, as text: every number so that it reads back to
/// the same bits.
fn results(doc: &Document<MockKernel>) -> String {
    let placements: Vec<_> = doc
        .assembly()
        .occurrences
        .iter()
        .map(|o| (o.uid, doc.placement(o.uid)))
        .collect();
    let features: Vec<_> = doc
        .features()
        .map(|f| (f.uid, doc.status(f.uid), doc.warnings(f.uid)))
        .collect();
    let dof: Vec<_> = doc
        .assembly()
        .components
        .iter()
        .map(|c| doc.joint_dof_afresh(c.uid))
        .collect();
    format!(
        "{:#?}\n{placements:#?}\n{features:#?}\n{dof:#?}",
        doc.joints_state()
    )
}

/// The results with the kept solves are those of a recompute that keeps
/// nothing, bit for bit, after every step of an editing session.
#[test]
fn kept_solves_change_no_result() {
    edit_and_compare(machine(true));
}

/// So are those of recomputes that go on from the last place of the
/// timeline nothing changed before, and an edit's preview is what the edit
/// makes.
#[test]
fn going_on_after_joints_changes_no_result() {
    edit_and_compare(machine(false));

    let (mut doc, joints, defs) = sliders(40);
    let at = |doc: &Document<MockKernel>| -> Vec<_> {
        let occurrences = &doc.assembly().occurrences;
        occurrences.iter().map(|o| doc.placement(o.uid)).collect()
    };
    let mut edited = defs[30].clone();
    edited["x_offset"] = json!(4);
    let before = at(&doc);
    let shown = doc.preview_edit(joints[30], &def(edited.clone())).unwrap();
    assert_eq!(shown.status, FeatureStatus::Ok);
    assert!(at(&doc) == before);
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": joints[30].to_string(), "def": edited}),
    );
    let kept = results(&doc);
    doc.try_recompute_all().unwrap();
    assert!(kept == results(&doc));
}

/// A chain of `count` sliders from a grounded link, and their definitions.
fn sliders(count: usize) -> (Document<MockKernel>, Vec<FeatureUid>, Vec<Value>) {
    let (mut doc, placed) = links(count + 1);
    let joints: Vec<Value> = placed
        .windows(2)
        .map(|pair| joint("slider", pair[1], pair[0]))
        .collect();
    let added = add(&mut doc, &joints);
    (doc, added, joints)
}

/// An edit of a design, as one of a list of them.
type Edit<'a> = &'a dyn Fn(&mut Document<MockKernel>);

/// An edit goes through the features from it on, not through the joints
/// before it: a feature after 100 joints, its preview, its undo, and a
/// joint driven once more.
#[test]
fn an_edit_goes_through_the_features_from_it_on() {
    let (mut doc, joints, _) = sliders(100);
    let looked_up = |doc: &mut Document<MockKernel>, edit: Edit<'_>| {
        let before = doc.cache().stats.lookups;
        edit(doc);
        doc.cache().stats.lookups - before
    };
    let block = def(
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                         "width": 10, "height": 5, "operation": "new_body"}),
    );
    let edits: [(&str, Edit<'_>); 5] = [
        ("preview", &|doc| {
            doc.preview_add(&block, None).unwrap();
        }),
        ("add", &|doc| {
            doc.add_feature(&block, None).unwrap();
        }),
        ("undo", &|doc| {
            doc.undo().unwrap();
        }),
        ("drive", &|doc| {
            let drive = json!({"cmd": "drive_joint", "joint": joints[99].to_string(),
                               "values": {"tz": 3}});
            run(doc, drive);
        }),
        ("drive again", &|doc| {
            let drive = json!({"cmd": "drive_joint", "joint": joints[99].to_string(),
                               "values": {"tz": 7}});
            run(doc, drive);
        }),
    ];
    for (name, edit) in edits {
        let taken = looked_up(&mut doc, edit);
        // (The first drive goes on from the last place kept at intervals.)
        let most = if name == "drive" { 40 } else { 8 };
        assert!(taken <= most, "{name}: {taken}");
    }
    let kept = results(&doc);
    doc.try_recompute_all().unwrap();
    assert!(kept == results(&doc));
}

/// Goes through an editing session of a [`machine`] and compares the
/// results after each step with those of a recompute that keeps nothing,
/// also where a step leaves a joint or a motion link that fails.
fn edit_and_compare(mut doc: Document<MockKernel>) {
    let count = doc.features().count();
    let uid = |doc: &Document<MockKernel>, name: &str| {
        let found = doc.features().find(|f| f.name == name);
        found.unwrap_or_else(|| panic!("{name}")).uid.to_string()
    };
    let link = uid(&doc, "Rack");
    let slide = uid(&doc, "Slide1");
    let undo = json!({"cmd": "undo"});
    let redo = json!({"cmd": "redo"});
    let ground = json!({"cmd": "ground_occurrence", "occurrence": "Second:1", "grounded": true});
    let suppress = json!({"cmd": "suppress_feature", "uid": slide});
    let mut seen = Vec::new();
    for command in [
        Value::Null,
        json!({"cmd": "drive_joint", "joint": "Slide1", "values": {"tz": 5.3}}),
        json!({"cmd": "drive_joint", "joint": "ArmTurn", "values": {"rz": "30 deg"}}),
        json!({"cmd": "drive_joint", "joint": "ArmTurn", "occurrence": "Frame:2",
               "values": {"rz": "-20 deg"}}),
        undo.clone(),
        undo.clone(),
        redo.clone(),
        json!({"cmd": "set_occurrence_transform", "occurrence": "Frame:1",
               "transform": {"translation": [81, 202, 3]}}),
        json!({"cmd": "set_marker", "position": count - 2}),
        json!({"cmd": "set_marker", "position": count}),
        json!({"cmd": "suppress_feature", "uid": link}),
        undo.clone(),
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1", "grounded": false}),
        undo.clone(),
        ground.clone(),
        undo.clone(),
        suppress.clone(),
        undo.clone(),
        redo.clone(),
    ] {
        if !command.is_null() {
            give(&mut doc, &command);
        }
        // Grounded, Second stands where it was placed, 0.1 mm off what
        // Slide2 asks, and First is held by Slide1; without Slide1 the
        // motion link has nothing to couple.
        let failing: &[&str] = if command == ground {
            &["Slide2"]
        } else if command == suppress || (command == redo && seen.len() == 18) {
            &["Rack"]
        } else {
            &[]
        };
        let failed: Vec<&str> = doc
            .features()
            .filter(|f| matches!(doc.status(f.uid), Some(FeatureStatus::Failed(_))))
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(failed, failing, "{command}");
        let mut afresh = doc.fork().expect("the mock kernel forks");
        let kept = results(&doc);
        afresh.try_recompute_all().unwrap();
        assert!(kept == results(&afresh), "{command}");
        seen.push(kept);
    }
    // Undone is as before, to the last bit (the drives of the Frame's arm).
    assert_eq!(seen[4], seen[2]);
    assert_eq!(seen[5], seen[1]);
    assert_eq!(seen[6], seen[2]);
    assert_ne!(seen[1], seen[0]);
}
