// SPDX-License-Identifier: MIT
//! Update All Links through linked designs whose files were not saved with
//! what they link (mitcad#8165, cloud report #2822), with the mock kernel, as
//! the reported project: `Common.mitcad`, a skeleton with two angles;
//! `parts/Foot.mitcad` and `parts/Top.mitcad`, which link it and tilt a plane
//! and turn a revolve by them; `subs/Roof.mitcad`, which links the top; and
//! `Main.mitcad`, which links the skeleton, the foot and the roof, joined to a
//! base by joints that follow the angles.
//!
//! - Only the skeleton is saved: one Update All Links gives what updating and
//!   saving each design by hand gives, as one undo step, writes no file, and
//!   has nothing more to do after it.
//! - A design inside that is gone, links round or is outside its project is
//!   named; what came through it before stays, and the others are taken.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions, RecomputeMonitor};

use super::skeleton_parameters_6566_tests::{add, all_built, command, set};

const COMMON: &str = "Common.mitcad";
const FOOT: &str = "parts/Foot.mitcad";
const TOP: &str = "parts/Top.mitcad";
const ROOF: &str = "subs/Roof.mitcad";
const MAIN: &str = "Main.mitcad";
const CURRENT: &str = "Every linked design is up to date";

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    // A linked body is as large as in its design.
    kernel.data_holds_bounds.set(true);
    kernel
}

/// The project's folder.
struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

/// Makes `folder` a project.
fn make_project(folder: &Path) {
    std::fs::create_dir_all(folder.join(".mitcad")).unwrap();
    std::fs::write(
        folder.join(".mitcad/project.json"),
        r#"{"format":"mitcad-project","version":1}"#,
    )
    .unwrap();
}

impl Project {
    fn empty(name: &str) -> Self {
        let dir = mitcad_model::testing::unique_temp_dir(name);
        for folder in ["parts", "subs"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        make_project(&dir);
        Self(dir)
    }

    /// The reported designs, all at 16° and 74°.
    fn new(name: &str) -> Self {
        let project = Self::empty(name);
        let mut common = Document::new(kernel());
        add(&mut common, "Vinkel_Foden", "16 deg");
        add(&mut common, "Vinkel_Ryggen", "74 deg");
        command(
            &mut common,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
        );
        project.save(&common, COMMON);
        project.fitting(FOOT, "Vinkel_Foden", "90 deg - Vinkel_Foden");
        project.fitting(TOP, "Vinkel_Foden + 90 deg", "-Vinkel_Foden");

        let mut roof = Document::new(kernel());
        project.insert(&mut roof, ROOF, TOP, [0.0, 50.0, 0.0]);
        project.save(&roof, ROOF);

        let mut main = Document::new(kernel());
        project.insert(&mut main, MAIN, COMMON, [0.0; 3]);
        main.create_component(Some("Base"), Transform::IDENTITY, true)
            .unwrap();
        block(&mut main, SketchPlane::Xy);
        main.activate_component(ComponentUid::ROOT).unwrap();
        command(
            &mut main,
            json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}),
        );
        for (linked, name, angle) in [
            (FOOT, "Foot:1", "Vinkel_Foden"),
            (ROOF, "Roof:1", "Vinkel_Ryggen"),
        ] {
            project.insert(&mut main, MAIN, linked, [100.0, 0.0, 0.0]);
            command(
                &mut main,
                json!({"cmd": "add_joint", "kind": "rigid", "angle": angle,
                       "a": {"occurrence": name, "geometry": {"point": [1, 2, 3]}},
                       "b": {"occurrence": "Base:1", "geometry": {"point": [40, 0, 5]}}}),
            );
        }
        all_built(&main);
        project.save(&main, MAIN);
        project
    }

    /// A part that links the skeleton: a block on a plane at `plane` to XY
    /// and a ring turned by `turn`.
    fn fitting(&self, file: &str, plane: &str, turn: &str) {
        let mut doc = Document::new(kernel());
        self.insert(&mut doc, file, COMMON, [0.0; 3]);
        let tilted = command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "angle", "line": "x", "angle": plane, "plane": "xy"}}}),
        )["uid"]
            .clone();
        for (on, corner, more) in [
            (
                tilted,
                [0.0, 0.0],
                json!({"type": "extrude", "extent": {"type": "distance", "distance": 5}}),
            ),
            (
                json!("xy"),
                [60.0, 0.0],
                json!({"type": "revolve", "axis": "y", "extent": {"type": "angle", "angle": turn}}),
            ),
        ] {
            let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": on}))["uid"]
                .as_str()
                .unwrap()
                .to_owned();
            let region = doc
                .add_rectangle(sketch.parse().unwrap(), corner, &num(40.0), &num(20.0))
                .unwrap()
                .region;
            let mut def = more;
            def["profiles"] = json!([{"sketch": sketch, "region": region}]);
            def["operation"] = json!("new_body");
            command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        }
        all_built(&doc);
        self.save(&doc, file);
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn save(&self, doc: &Document<MockKernel>, name: &str) {
        doc.save_file(&self.file(name), FileFormat::Single).unwrap();
    }

    /// Links the design `linked` into the design `into`.
    fn insert(
        &self,
        doc: &mut Document<MockKernel>,
        into: &str,
        linked: &str,
        at: [f64; 3],
    ) -> ComponentUid {
        let options = InsertOptions {
            base: self.file(into).parent().map(Path::to_path_buf),
            transform: Transform::translation(at),
            ..InsertOptions::default()
        };
        doc.insert_component(self.file(linked).to_str().unwrap(), &options)
            .unwrap()
            .0
    }

    /// The design `name` opened as the application opens it.
    fn open(&self, name: &str) -> Document<MockKernel> {
        let path = self.file(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let mut doc = Document::from_json_at(&text, &path, kernel()).unwrap();
        doc.update_links(path.parent()).unwrap();
        doc.recompute();
        doc
    }

    /// The skeleton saved with other angles, and nothing else.
    fn save_angles(&self, foot: &str, ridge: &str) {
        let mut common = self.open(COMMON);
        set(&mut common, "Vinkel_Foden", foot);
        set(&mut common, "Vinkel_Ryggen", ridge);
        self.save(&common, COMMON);
    }

    fn texts(&self) -> Vec<String> {
        [COMMON, FOOT, TOP, ROOF, MAIN]
            .iter()
            .map(|name| std::fs::read_to_string(self.file(name)).unwrap())
            .collect()
    }

    /// Update All Links of a design in the project's folder: the components
    /// that took their designs, and the lines. The preview says the same.
    fn update_all(&self, doc: &mut Document<MockKernel>) -> (Vec<ComponentUid>, Vec<String>) {
        let before = doc.to_json();
        let preview = doc.link_update_preview(None, Some(&self.0)).unwrap();
        assert_eq!(doc.to_json(), before, "the preview changes nothing");
        let done = doc.update_link(None, Some(&self.0)).unwrap();
        assert_eq!(done, preview);
        (done.updated, done.messages)
    }
}

/// A block of 40 × 20 × 5 in the active component.
fn block(doc: &mut Document<MockKernel>, plane: SketchPlane) {
    let sketch = doc.add_sketch(plane).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "operation": "new_body",
               "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 5}}}),
    );
}

/// One body as the design shows it.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    place: String,
    transform: Transform,
    history: String,
    /// The box of the body in its component: its lowest and highest corner.
    corners: [[f64; 3]; 2],
}

fn shown(doc: &Document<MockKernel>) -> Vec<Shown> {
    all_built(doc);
    doc.instances()
        .into_iter()
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let bounds = shape.bounds.unwrap();
            Shown {
                place: i.path_name,
                transform: i.transform,
                history: shape.history.clone(),
                corners: [bounds.min, bounds.max],
            }
        })
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The component at `place` has a block on a plane at `plane` degrees and a
/// ring turned by `turn` degrees (its size; which way, the design by hand
/// tells).
fn is_at(shown: &[Shown], place: &str, plane: f64, turn: f64) {
    let here: Vec<&Shown> = shown.iter().filter(|s| s.place == place).collect();
    assert_eq!(here.len(), 2, "{place}: {shown:?}");
    let find = |what: &str| {
        *here
            .iter()
            .find(|s| s.history.contains(what))
            .unwrap_or_else(|| panic!("{place}: no {what} in {here:?}"))
    };
    // 20 up the plane and 5 along its normal, about X either way round.
    let tilted = find("prism(").corners;
    let fits = |angle: f64| {
        let (sin, cos) = angle.to_radians().sin_cos();
        let corners = [[0.0, 0.0], [20.0, 0.0], [0.0, 5.0], [20.0, 5.0]]
            .map(|[up, out]| [up * cos - out * sin, up * sin + out * cos]);
        (0..2).all(|k| {
            let low = corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min);
            let high = corners.iter().map(|c| c[k]).fold(f64::MIN, f64::max);
            near(tilted[0][k + 1], low) && near(tilted[1][k + 1], high)
        })
    };
    assert!(fits(plane) || fits(-plane), "{place}: {tilted:?}");
    let ring = &find("revolve(").history;
    let angle = ring.split_once("revolve(").unwrap().1;
    let angle = &angle[angle.find(':').unwrap() + 1..angle.find(')').unwrap()];
    let angle = angle.parse::<f64>().unwrap().to_degrees();
    assert!(near(angle, turn), "{place}: {ring}");
}

fn has(lines: &[String], texts: &[&str]) -> bool {
    lines.iter().any(|l| texts.iter().all(|t| l.contains(t)))
}

/// The component linked as `name`.
fn named(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    let mut found = doc.assembly().components.iter().filter(|c| c.name == name);
    let uid = found.next().unwrap_or_else(|| panic!("no {name}")).uid;
    assert!(found.next().is_none(), "{name}");
    uid
}

/// Main with the skeleton's new angles, each design opened, which takes what
/// it links, and saved, and then each link of Main updated.
fn by_hand(name: &str, foot: &str, ridge: &str) -> Vec<Shown> {
    let project = Project::new(name);
    let mut main = project.open(MAIN);
    project.save_angles(foot, ridge);
    for design in [FOOT, TOP, ROOF] {
        let doc = project.open(design);
        project.save(&doc, design);
    }
    let base = project.0.clone();
    for c in ["Foot", "Roof"] {
        let uid = named(&main, c);
        main.update_link(Some(uid), Some(&base)).unwrap();
    }
    // Two components are called after the skeleton: Main's own link is first.
    let common = main
        .assembly()
        .components
        .iter()
        .find(|c| c.link.as_ref().is_some_and(|l| l.path == COMMON))
        .unwrap()
        .uid;
    main.update_link(Some(common), Some(&base)).unwrap();
    shown(&main)
}

#[test]
fn one_update_all_links_takes_a_skeleton_through_parts_and_subassemblies() {
    let project = Project::new("8165-chain");
    let mut main = project.open(MAIN);
    let before = shown(&main);
    is_at(&before, "Foot:1", 16.0, 74.0);
    is_at(&before, "Roof:1/Top:1", 106.0, 16.0);
    assert_eq!(
        project.update_all(&mut main),
        (vec![], vec![CURRENT.into()])
    );

    project.save_angles("17 deg", "73 deg");
    let files = project.texts();
    let steps = main.undo_depth();

    // Update Link of one takes the skeleton through that one alone
    // (mitcad#8206).
    let foot = named(&main, "Foot");
    let one = main.update_link(Some(foot), Some(&project.0)).unwrap();
    assert_eq!(one.updated, [foot], "{one:?}");
    let now = shown(&main);
    is_at(&now, "Foot:1", 17.0, 73.0);
    is_at(&now, "Roof:1/Top:1", 106.0, 16.0);
    main.undo();
    assert_eq!(shown(&main), before);
    let state = main.to_json();

    // Cancelled while it works.
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    main.set_monitor(Some(monitor));
    main.update_link(None, Some(&project.0)).unwrap_err();
    main.set_monitor(None);
    assert_eq!(main.to_json(), state, "cancelled");

    let (updated, lines) = project.update_all(&mut main);
    assert_eq!(updated.len(), 3, "{lines:?}");
    for file in ["Foot.mitcad", "Top.mitcad", "Roof.mitcad"] {
        let line = format!("{file} takes the change when it is next opened or updated");
        assert_eq!(lines.iter().filter(|l| **l == line).count(), 1, "{lines:?}");
    }
    let after = shown(&main);
    is_at(&after, "Foot:1", 17.0, 73.0);
    is_at(&after, "Roof:1/Top:1", 107.0, 17.0);
    assert_eq!(after, by_hand("8165-by-hand", "17 deg", "73 deg"));
    assert_eq!(main.undo_depth(), steps + 1);
    assert_eq!(project.texts(), files, "no file is written");

    main.undo();
    assert_eq!(shown(&main), before);
    main.redo();
    assert_eq!(shown(&main), after);

    // Nothing more to do, in the design saved and opened again too.
    assert_eq!(
        project.update_all(&mut main),
        (vec![], vec![CURRENT.into()])
    );
    assert_eq!(main.undo_depth(), steps + 1);
    project.save(&main, MAIN);
    let mut main = project.open(MAIN);
    assert_eq!(shown(&main), after);
    assert_eq!(
        project.update_all(&mut main),
        (vec![], vec![CURRENT.into()])
    );

    // The files saved one by one after it bring the same.
    for design in [FOOT, TOP, ROOF] {
        project.save(&project.open(design), design);
    }
    project.update_all(&mut main);
    assert_eq!(shown(&main), after);
}

#[test]
fn a_linked_design_that_cannot_be_read_inside_another_blocks_only_itself() {
    let project = Project::new("8165-unread");
    // Beside them, a design of a project of its own that links the skeleton
    // outside it, and two designs that link each other.
    std::fs::create_dir_all(project.file("other")).unwrap();
    make_project(&project.file("other"));
    project.fitting("other/Far.mitcad", "Vinkel_Foden", "Vinkel_Foden");
    let mut ring = Document::new(kernel());
    block(&mut ring, SketchPlane::Xy);
    project.save(&ring, "RingA.mitcad");
    let mut other = Document::new(kernel());
    project.insert(&mut other, "RingB.mitcad", "RingA.mitcad", [0.0; 3]);
    project.save(&other, "RingB.mitcad");
    project.insert(&mut ring, "RingA.mitcad", "RingB.mitcad", [0.0, 0.0, 9.0]);
    project.save(&ring, "RingA.mitcad");

    let mut main = project.open(MAIN);
    for linked in ["other/Far.mitcad", "RingB.mitcad"] {
        project.insert(&mut main, MAIN, linked, [0.0, 300.0, 0.0]);
    }
    let start = shown(&main);
    let steps = main.undo_depth();
    let part = |shown: &[Shown], place: &str| -> Vec<Shown> {
        let here = shown.iter().filter(|s| s.place.starts_with(place));
        here.cloned().collect()
    };

    // The top is gone: the roof keeps it, the foot is taken.
    project.save_angles("17 deg", "73 deg");
    let away = project.file("parts/Away.mitcad");
    std::fs::rename(project.file(TOP), &away).unwrap();
    let (updated, lines) = project.update_all(&mut main);
    assert_eq!(updated.len(), 2, "{lines:?}");
    let gone = ["in Roof.mitcad, Top: cannot read ../parts/Top.mitcad"];
    assert!(has(&lines, &gone), "{lines:?}");
    let outside = ["in Far.mitcad, Common: the file is outside the project"];
    assert!(has(&lines, &outside), "{lines:?}");
    let round = ["in RingB.mitcad, RingA: ", "links RingB.mitcad in turn"];
    assert!(has(&lines, &round), "{lines:?}");
    let now = shown(&main);
    is_at(&now, "Foot:1", 17.0, 73.0);
    is_at(&now, "Roof:1/Top:1", 106.0, 16.0);
    for place in ["Far:1", "RingB:1"] {
        assert_eq!(part(&now, place), part(&start, place));
    }
    assert_eq!(main.undo_depth(), steps + 1);
    let unread = main.link_update_preview(None, Some(&project.0)).unwrap();
    let named = unread.unread_files.iter().find(|f| f.path.ends_with(TOP));
    let named = named.unwrap_or_else(|| panic!("{:?}", unread.unread_files));
    assert!(unread.messages.contains(&named.message));

    // Back, it is taken.
    std::fs::rename(&away, project.file(TOP)).unwrap();
    project.update_all(&mut main);
    let now = shown(&main);
    is_at(&now, "Roof:1/Top:1", 107.0, 17.0);

    // The skeleton is gone: the files of the foot and the roof do not have
    // what came through them, so both keep it.
    std::fs::remove_file(project.file(COMMON)).unwrap();
    let steps = main.undo_depth();
    let (updated, lines) = project.update_all(&mut main);
    assert!(updated.is_empty(), "{lines:?}");
    for file in ["Foot.mitcad", "Top.mitcad"] {
        let line = format!("in {file}, Common: ");
        assert!(has(&lines, &[line.as_str()]), "{lines:?}");
    }
    for kept in ["Foot: ", "Roof: "] {
        assert!(has(&lines, &[kept, "it keeps the bodies"]), "{lines:?}");
    }
    assert_eq!(shown(&main), now);
    assert_eq!(main.undo_depth(), steps);
}
