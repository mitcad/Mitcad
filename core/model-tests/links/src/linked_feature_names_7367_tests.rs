// SPDX-License-Identifier: MIT
//! The names of a linked design's relationships follow the design
//! (mitcad#7367), with the mock kernel: a design with a relationship of
//! each kind (sliders joined by a motion link, a rigid joint, an as-built
//! joint, a rigid group and a constraint set) linked whole into two
//! parents, renamed there and read again by Update Link, by Update All
//! Links and by opening the parent. A name given in the parent stays, and
//! a link saved before the names were recorded takes the design's once,
//! which leaves the parent modified until it is saved (mitcad#7823).
//! A library part's: `library_joints_tests` and
//! `library_joint_options_tests`; a definition split by chosen parts:
//! `link_tree_tests`; through the application: `tools/ui-linked-flexible-test.sh`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

/// The relationships' names in the design as first linked, in the order of
/// its timeline: two sliders, their motion link, a rigid joint, an as-built
/// joint, a rigid group and a constraint set.
const FIRST: [&str; 7] = [
    "Key slide",
    "Drive slide",
    "Belt",
    "Lid mount",
    "Pin mount",
    "Cap group",
    "Clip seat",
];

/// The sliders' names swapped, one name for two joints, and a spelling to
/// keep as it is.
const SECOND: [&str; 7] = [
    "Drive slide",
    "Key slide",
    "Timing belt",
    "Mount",
    "Mount",
    "  Cap  group (2) ",
    "Clip – Ø6 seat",
];

const THIRD: [&str; 7] = ["J1", "J2", "J3", "J4", "J5", "J6", "J7"];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn part(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3]) -> OccurrenceUid {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    occurrence
}

/// The design to link, its relationships called `names` and its Drive
/// sliding within ±`limit` mm; the Key goes twice as far as the Drive.
fn mechanism(limit: f64, names: &[&str; 7]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let base = part(&mut doc, "Base", [0.0; 3]);
    doc.set_occurrence_grounded(base, true).unwrap();
    part(&mut doc, "Key", [0.0, 0.0, 10.0]);
    part(&mut doc, "Drive", [0.0, 20.0, 10.0]);
    part(&mut doc, "Lid", [0.0, 40.0, 10.0]);
    part(&mut doc, "Pin", [0.0, 60.0, 10.0]);
    part(&mut doc, "Cap", [0.0, 60.0, 20.0]);
    part(&mut doc, "Clip", [0.0, 80.0, 10.0]);
    let steps = [
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Key:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}},
               "limits": {"tx": {"min": -100, "max": 100}}}),
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Drive:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 20, 10]}},
               "limits": {"tx": {"min": -limit, "max": limit}}}),
        json!({"cmd": "add_motion_link", "a": {"joint": "Joint2", "motion": "tx"},
               "b": {"joint": "Joint1", "motion": "tx"},
               "coupling": {"type": "ratio", "ratio": 2}}),
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 40, 10]}}}),
        json!({"cmd": "add_as_built_joint", "kind": "rigid", "a": "Pin:1", "b": "Base:1"}),
        json!({"cmd": "add_rigid_group", "occurrences": ["Cap:1", "Pin:1"]}),
        json!({"cmd": "add_constraint_set", "rows": [{"type": "align",
               "a": {"occurrence": "Clip:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 80, 10]}}}]}),
    ];
    let made: Vec<FeatureUid> = steps
        .into_iter()
        .map(|step| {
            let reply = run(&mut doc, step);
            assert_eq!(reply["error"], Value::Null, "{reply}");
            reply["uid"].as_str().unwrap().parse().unwrap()
        })
        .collect();
    for (uid, name) in made.into_iter().zip(names) {
        doc.rename_feature(uid, name).unwrap();
    }
    doc
}

fn write(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join("mechanism.mitcad"), doc.to_json()).unwrap();
}

/// A parent of the design, which it links whole.
struct Parent {
    doc: Document<MockKernel>,
    dir: PathBuf,
    linked: ComponentUid,
    occurrence: OccurrenceUid,
    /// What was made for the design's relationships, in their order.
    made: Vec<FeatureUid>,
}

impl Parent {
    /// The design linked, its occurrence flexible with the Drive at 10 mm,
    /// and a joint of the parent's own on its Lid, called as one of the
    /// design's.
    fn new(dir: &Path) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let reply = run(
            &mut doc,
            json!({"cmd": "insert_component", "path": "mechanism.mitcad",
                   "base": dir.to_string_lossy(), "name": "Mechanism"}),
        );
        let linked = reply["component"].as_str().unwrap().parse().unwrap();
        let occurrence: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
        doc.set_occurrence_grounded(occurrence, true).unwrap();
        doc.set_occurrence_flexible(occurrence, true).unwrap();
        let link = doc.assembly().component(linked).unwrap().link.clone();
        let tree = link.unwrap().tree.expect("linked with its components");
        let made: Vec<FeatureUid> = tree.features.iter().map(|f| f.feature).collect();
        assert_eq!(made.len(), FIRST.len(), "{tree:?}");
        part(&mut doc, "Locator", [0.0, 40.0, 10.0]);
        let own = run(
            &mut doc,
            json!({"cmd": "add_joint", "kind": "rigid", "name": FIRST[0],
                   "a": {"occurrence": "Locator:1", "geometry": {"point": [0, 0, 0]}},
                   "b": {"occurrence": "Mechanism:1/Lid:1", "geometry": {"point": [0, 0, 0]}}}),
        );
        assert_eq!(own["solved"], true, "{own}");
        let mut parent = Self {
            doc,
            dir: dir.to_owned(),
            linked,
            occurrence,
            made,
        };
        parent.drive(10.0);
        parent
    }

    /// The parent saved as `text`, opened: its links read again and the
    /// parent marked as its file's, then computed, as the application does
    /// (links that are as their files leave the computing to it).
    fn opened(&self, text: &str) -> (Self, Value) {
        let mut parent = Self {
            doc: Document::from_json(text, MockKernel::default()).unwrap(),
            dir: self.dir.clone(),
            linked: self.linked,
            occurrence: self.occurrence,
            made: self.made.clone(),
        };
        let reply = parent.read("update_links", None);
        let replaced = !reply["names_replaced"].as_array().unwrap().is_empty();
        run(
            &mut parent.doc,
            json!({"cmd": "mark_saved", "names_replaced": replaced}),
        );
        parent.doc.recompute();
        (parent, reply)
    }

    fn read(&mut self, cmd: &str, component: Option<&str>) -> Value {
        let mut request = json!({"cmd": cmd, "base": self.dir.to_string_lossy()});
        if let Some(component) = component {
            request["component"] = json!(component);
        }
        run(&mut self.doc, request)
    }

    fn update(&mut self) -> Value {
        self.read("update_link", Some("Mechanism"))
    }

    /// The Drive driven in the flexible occurrence alone.
    fn drive(&mut self, tx: f64) {
        run(
            &mut self.doc,
            json!({"cmd": "drive_joint", "joint": self.made[1].to_string(),
                   "occurrence": self.occurrence.to_string(), "values": {"tx": tx}}),
        );
    }

    /// The names the timeline gives what was made for the relationships.
    fn names(&self) -> Vec<String> {
        let timeline = query(&self.doc, json!({"query": "timeline"}));
        let features = timeline["features"].as_array().unwrap();
        self.made
            .iter()
            .map(|uid| {
                let uid = uid.to_string();
                let feature = features.iter().find(|f| f["uid"] == uid.as_str());
                let feature = feature.unwrap_or_else(|| panic!("{uid} is gone"));
                feature["name"].as_str().unwrap().to_owned()
            })
            .collect()
    }

    /// The same relationships under `names`, all of them and the parent's
    /// own joint holding, and the Key where the Drive at `drive` puts it
    /// through the motion link.
    fn check(&self, names: &[&str; 7], drive: f64, when: &str) {
        assert_eq!(self.names(), names, "{when}");
        let report = query(&self.doc, json!({"query": "joints"}));
        let joints = report["joints"].as_array().unwrap();
        for (uid, name) in [0, 1, 3].map(|i| (self.made[i].to_string(), names[i])) {
            let joint = joints.iter().find(|j| j["uid"] == uid.as_str());
            assert_eq!(joint.unwrap()["name"], name, "{when}: the Browser's joints");
        }
        assert!(
            joints.iter().all(|j| j["solved"] == true),
            "{when}: {report}"
        );
        let own = self
            .doc
            .features()
            .filter(|f| f.component.is_root() && matches!(f.def, FeatureDef::Joint(_)));
        assert_eq!(
            own.map(|f| f.name.as_str()).collect::<Vec<_>>(),
            [FIRST[0]],
            "{when}: the parent's own joint"
        );
        let key = self.doc.assembly().find_path("Mechanism:1/Key:1").unwrap();
        let x = self.doc.path_transform(&key).apply_point([0.0; 3])[0];
        assert!(
            (x - 2.0 * drive).abs() < 1e-6,
            "{when}: the Key at {x}, the Drive at {drive}"
        );
    }
}

#[test]
fn renamed_relationships_reach_every_parent_however_it_reads_the_design_again() {
    let dir = mitcad_model::testing::unique_temp_dir("7367-parents");
    write(&dir, &mechanism(40.0, &FIRST));
    let mut updated = Parent::new(&dir);
    let other = Parent::new(&dir);
    updated.check(&FIRST, 10.0, "inserted");
    let saved = other.doc.to_json();

    // Renamed and nothing else: Update Link in one parent, the other opened.
    write(&dir, &mechanism(40.0, &SECOND));
    let reply = updated.update();
    assert_eq!(reply["updated"], json!([updated.linked]), "{reply}");
    assert_eq!(reply["messages"].as_array().unwrap().len(), 1, "{reply}");
    updated.check(&SECOND, 10.0, "Update Link");
    let (opened, reply) = other.opened(&saved);
    assert_eq!(reply["updated"], json!([opened.linked]), "{reply}");
    opened.check(&SECOND, 10.0, "opened");
    // Read again unchanged, also after a save: nothing to do.
    let depth = updated.doc.undo_depth();
    assert_eq!(updated.update()["updated"], json!([]));
    assert_eq!(updated.doc.undo_depth(), depth);
    let saved = opened.doc.to_json();
    let (again, reply) = opened.opened(&saved);
    assert_eq!(reply["updated"], json!([]), "{reply}");
    assert_eq!(reply["messages"], json!([]), "{reply}");
    again.check(&SECOND, 10.0, "saved and opened");

    // Renamed with a narrower limit by Update All Links: the names and the
    // definitions are one step.
    write(&dir, &mechanism(5.0, &THIRD));
    updated.read("update_link", None);
    updated.check(&THIRD, 5.0, "Update All Links");
    updated.doc.undo().unwrap();
    updated.check(&SECOND, 10.0, "undone");
    updated.doc.redo().unwrap();
    updated.check(&THIRD, 5.0, "redone");

    // A reading that is cancelled, and one of a file that is no design,
    // leave the names and the definitions.
    let before = updated.doc.to_json();
    write(&dir, &mechanism(40.0, &FIRST));
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    updated.doc.set_monitor(Some(monitor));
    let request = json!({"cmd": "update_link", "base": dir.to_string_lossy()});
    command(&mut updated.doc, request).unwrap_err();
    updated.doc.set_monitor(None);
    assert_eq!(updated.doc.to_json(), before, "cancelled");
    std::fs::write(dir.join("mechanism.mitcad"), "{}").unwrap();
    assert_eq!(updated.update()["updated"], json!([]));
    assert_eq!(updated.doc.to_json(), before, "no design");

    // What is said of a joint that went has the name it had there.
    let mut source = mechanism(40.0, &THIRD);
    let drive = source.features().find(|f| f.name == THIRD[1]).unwrap().uid;
    source.delete_feature(drive, true).unwrap();
    write(&dir, &source);
    let messages = updated.update()["messages"].to_string();
    assert!(messages.contains("its own value of J2"), "{messages}");
    mitcad_model::testing::remove_temp(&dir);
}

/// The parent as one saved before the names were recorded, its features
/// `stale` still under the names they had.
fn saved_before(parent: &Parent, stale: &[(FeatureUid, &str)]) -> String {
    let mut file: Value = serde_json::from_str(&parent.doc.to_json()).unwrap();
    let recorded = file.as_object_mut().unwrap().remove("linked_feature_names");
    assert!(recorded.is_some(), "no names were recorded");
    for feature in file["features"].as_array_mut().unwrap() {
        let uid = feature["uid"].as_str().unwrap().to_owned();
        if let Some((_, name)) = stale.iter().find(|(f, _)| f.to_string() == uid) {
            feature["name"] = json!(name);
        }
    }
    file.to_string()
}

#[test]
fn a_link_saved_before_takes_the_names_once_and_a_name_given_here_stays() {
    let dir = mitcad_model::testing::unique_temp_dir("7367-before");
    write(&dir, &mechanism(40.0, &SECOND));
    let parent = Parent::new(&dir);
    let rigid = parent.made[3];
    let text = saved_before(&parent, &[(rigid, FIRST[3])]);

    // Opened with the file unchanged: the design's name, with one line, as
    // the name that went may have been this design's own; then no more.
    let (mut opened, reply) = parent.opened(&text);
    assert_eq!(reply["updated"], json!([opened.linked]), "{reply}");
    let messages = reply["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1, "{reply}");
    assert!(
        messages[0].as_str().unwrap().contains(FIRST[3]),
        "{messages:?}"
    );
    opened.check(&SECOND, 10.0, "taken once");
    let reply = opened.read("update_links", None);
    assert_eq!(reply["messages"], json!([]), "{reply}");
    // By Update Link, where the opening did not read it: one step.
    let mut kept = Document::from_json(&text, MockKernel::default()).unwrap();
    run(
        &mut kept,
        json!({"cmd": "update_link", "base": dir.to_string_lossy()}),
    );
    assert_eq!(kept.feature(rigid).unwrap().name, SECOND[3]);
    kept.undo().unwrap();
    assert_eq!(kept.feature(rigid).unwrap().name, FIRST[3]);

    // Renamed here before that reading: its own name, not a stale one.
    let mut own = Document::from_json(&text, MockKernel::default()).unwrap();
    own.rename_feature(rigid, "My lid").unwrap();
    let (own, reply) = parent.opened(&own.to_json());
    assert_eq!(reply["messages"], json!([]), "{reply}");
    assert_eq!(own.names()[3], "My lid");

    // Renamed here, it stays through the design's renames, saved and
    // opened; the others follow.
    opened.doc.rename_feature(rigid, "My lid").unwrap();
    write(&dir, &mechanism(40.0, &THIRD));
    opened.update();
    let mut wanted = THIRD;
    wanted[3] = "My lid";
    opened.check(&wanted, 10.0, "renamed here");
    write(&dir, &mechanism(40.0, &FIRST));
    let (mut opened, _) = opened.opened(&opened.doc.to_json());
    let mut wanted = FIRST;
    wanted[3] = "My lid";
    opened.check(&wanted, 10.0, "renamed here, opened");
    // Under the design's name again it follows again.
    opened.doc.rename_feature(rigid, FIRST[3]).unwrap();
    write(&dir, &mechanism(40.0, &SECOND));
    opened.update();
    opened.check(&SECOND, 10.0, "following again");
    mitcad_model::testing::remove_temp(&dir);
}

/// Whether the parent has unsaved changes, and whether its opening alone
/// made them.
fn unsaved(doc: &Document<MockKernel>) -> (bool, bool) {
    let document = query(doc, json!({"query": "document"}));
    (
        document["modified"].as_bool().unwrap(),
        document["names_replaced"] == true,
    )
}

#[test]
fn a_parent_whose_opening_replaced_names_is_modified_until_it_is_saved() {
    let dir = mitcad_model::testing::unique_temp_dir("7823-modified");
    write(&dir, &mechanism(40.0, &SECOND));
    let parent = Parent::new(&dir);
    // One name of each kind of relationship left behind.
    let stale: Vec<(FeatureUid, &str)> = parent.made.iter().copied().zip(FIRST).collect();
    let text = saved_before(&parent, &stale);

    let (mut opened, reply) = parent.opened(&text);
    assert_eq!(reply["names_replaced"], json!([opened.linked]), "{reply}");
    assert_eq!(reply["messages"].as_array().unwrap().len(), FIRST.len());
    opened.check(&SECOND, 10.0, "opened");
    assert_eq!(unsaved(&opened.doc), (true, true));
    // Update All Links finds nothing to do, and the change stays.
    assert_eq!(opened.read("update_link", None)["updated"], json!([]));
    assert_eq!(unsaved(&opened.doc), (true, true));
    // An edit is one more change, its undo leaves the opening's.
    opened.doc.rename_feature(opened.made[3], "My lid").unwrap();
    assert_eq!(unsaved(&opened.doc), (true, false));
    assert_eq!(
        query(&opened.doc, json!({"query": "changes_since_saved"})),
        json!({"known": true, "steps": ["Rename Mount to My lid"]})
    );
    opened.doc.undo().unwrap();
    assert_eq!(unsaved(&opened.doc), (true, true));
    // Saved without another edit, it opens as its file is.
    let saved = opened.doc.to_json();
    run(&mut opened.doc, json!({"cmd": "mark_saved"}));
    assert_eq!(unsaved(&opened.doc), (false, false));
    let (again, reply) = parent.opened(&saved);
    assert_eq!(reply["names_replaced"], json!([]), "{reply}");
    assert_eq!(reply["messages"], json!([]), "{reply}");
    again.check(&SECOND, 10.0, "saved and opened");
    assert_eq!(unsaved(&again.doc), (false, false));

    // Names that match are only recorded.
    let (matching, reply) = parent.opened(&saved_before(&parent, &[]));
    assert_eq!(reply["names_replaced"], json!([]), "{reply}");
    assert_eq!(unsaved(&matching.doc), (false, false));

    // The design changed as well: the names come with its definitions.
    write(&dir, &mechanism(5.0, &THIRD));
    let (changed, reply) = parent.opened(&text);
    assert_eq!(reply["names_replaced"], json!([changed.linked]), "{reply}");
    changed.check(&THIRD, 5.0, "changed");
    assert_eq!(unsaved(&changed.doc), (true, true));
    // A recorded name that follows the design, and one given here, are an
    // ordinary reading of the link.
    let mut own = Document::from_json(&saved, MockKernel::default()).unwrap();
    own.rename_feature(parent.made[3], "My lid").unwrap();
    let (own, reply) = parent.opened(&own.to_json());
    assert_eq!(reply["updated"], json!([own.linked]), "{reply}");
    assert_eq!(reply["names_replaced"], json!([]), "{reply}");
    assert_eq!(own.names()[3], "My lid");
    assert_eq!(unsaved(&own.doc), (false, false));
    mitcad_model::testing::remove_temp(&dir);
}
