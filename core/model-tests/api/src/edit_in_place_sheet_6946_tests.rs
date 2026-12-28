// SPDX-License-Identifier: MIT
//! Edit in Place of a linked sheet metal design (mitcad#6946, GitHub
//! mitcad/Mitcad#1970) with the mock kernel. `bracket.mitcad` holds a
//! Contour Flange of one panel; the assembly links it.
//!
//! - The reported steps: in the mode a sketch on the flange's face gets a
//!   line with a constraint, is moved to the XY origin plane and changed
//!   again; the design saved and Edit in Place finished, the assembly shows
//!   the flange's body with its id, and so after a second edit in place,
//!   after Update Link and opened again. Also without the change of plane,
//!   with a sketch on an origin plane from the start, with a design that
//!   showed a sketch before, with the design in the one component of a new
//!   design (the sketch in it, or in the root), and with the bracket as a
//!   component of a design linked with
//!   its components (mitcad#3657).
//! - The file saved in the mode and the one a standalone save without a
//!   change writes give the assembly the same bodies, by Finish Edit in
//!   Place and by Update Link.
//! - A body the design shows that cannot be built is named with its feature
//!   and the reason, by Finish Edit in Place, Update Link and Update All
//!   Links; when nothing could be built the assembly keeps the bodies it
//!   has, and takes the design once it builds. A hidden body, and one whose
//!   feature is suppressed, are not named.
//! - Edits made before the mode and saved in it reach the assembly.
//!
//! The bent flange is checked with the real kernel by
//! `tools/ui-edit-in-place-sheet-test.sh`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::Plane;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place};

pub(crate) const FILE: &str = "bracket.mitcad";

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

pub(crate) fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A line of `sketch` from `a` to `b` (a point's id or coordinates): its
/// curve id.
fn line(doc: &mut Document<MockKernel>, sketch: FeatureUid, a: Value, b: Value) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": a, "end": b}),
    );
    made["made"][0].as_str().unwrap().to_owned()
}

fn contour(rules: FeatureUid, sketch: FeatureUid, curves: &[&str]) -> Value {
    json!({"type": "sheet_contour", "rules": rules, "sketch": sketch, "curves": curves,
           "width": 50})
}

/// The Contour Flange of a design: its rules, its sketch and itself.
#[derive(Clone, Copy)]
pub(crate) struct Flange {
    rules: FeatureUid,
    sketch: FeatureUid,
    pub(crate) feature: FeatureUid,
}

impl Flange {
    /// A flange of one panel, 40 × 2 × 50, in the active component; its
    /// sketch has a second line, joined to the first's end.
    pub(crate) fn add(doc: &mut Document<MockKernel>) -> Self {
        let rules = uid_of(&command(
            doc,
            json!({"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 2,
                   "bend_radius": 3, "allowance": {"type": "k_factor", "k": 0.3},
                   "reference_side": "front",
                   "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                   "corner_relief": {"type": "round", "width": 2, "depth": 3}}}),
        ));
        let sketch = uid_of(&command(doc, json!({"cmd": "sketch.create"})));
        assert_eq!(line(doc, sketch, json!([0, 0]), json!([40, 0])), "c1");
        assert_eq!(line(doc, sketch, json!("p3"), json!([40, 30])), "c4");
        let feature = uid_of(&command(
            doc,
            json!({"cmd": "add_feature", "def": contour(rules, sketch, &["c1"])}),
        ));
        let flange = Self {
            rules,
            sketch,
            feature,
        };
        assert!(doc.body_shape(flange.body()).is_some());
        flange
    }

    pub(crate) fn body(self) -> BodyUid {
        BodyUid::new(self.feature, 0)
    }

    /// Its curves picked in an order that does not join them end to end:
    /// it fails.
    pub(crate) fn fail(self, doc: &mut Document<MockKernel>) {
        command(
            doc,
            json!({"cmd": "edit_feature", "uid": self.feature,
                   "def": contour(self.rules, self.sketch, &["c4", "c1"])}),
        );
        assert!(
            doc.status(self.feature).is_some_and(|s| !s.is_ok()),
            "{:?}",
            doc.status(self.feature)
        );
        assert!(doc.body_shape(self.body()).is_none());
    }

    pub(crate) fn repair(self, doc: &mut Document<MockKernel>) {
        command(
            doc,
            json!({"cmd": "edit_feature", "uid": self.feature,
                   "def": contour(self.rules, self.sketch, &["c1"])}),
        );
        assert!(doc.body_shape(self.body()).is_some());
    }

    /// Builds again, 60 wide.
    pub(crate) fn widen(self, doc: &mut Document<MockKernel>) {
        let mut def = contour(self.rules, self.sketch, &["c1"]);
        def["width"] = json!(60);
        command(
            doc,
            json!({"cmd": "edit_feature", "uid": self.feature, "def": def}),
        );
        assert!(doc.body_shape(self.body()).is_some());
    }

    /// The front face of its panel.
    fn face(self) -> String {
        format!("{}:sheet_front(0)", self.feature)
    }

    /// A mock kernel that knows the plane of that face (y = 0).
    pub(crate) fn kernel(self) -> MockKernel {
        let kernel = MockKernel::default();
        let (origin, normal) = ([20.0, 0.0, 25.0], [0.0, 1.0, 0.0]);
        kernel.measures_selections.set(true);
        kernel
            .side_planes
            .borrow_mut()
            .insert(self.face(), Plane { origin, normal });
        kernel
            .surfaces
            .borrow_mut()
            .insert(self.face(), SurfaceGeometry::Plane { origin, normal });
        kernel
    }

    /// A design file opened as the application opens it.
    pub(crate) fn open(self, path: &Path) -> Document<MockKernel> {
        let text = std::fs::read_to_string(path).unwrap();
        let mut doc = Document::from_json_at(&text, path, self.kernel()).unwrap();
        doc.update_links(path.parent()).unwrap();
        doc.recompute();
        doc.mark_saved();
        doc
    }
}

pub(crate) fn block(doc: &mut Document<MockKernel>) -> FeatureUid {
    uid_of(&command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [100, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    ))
}

pub(crate) fn save(doc: &mut Document<MockKernel>, path: &Path) {
    doc.save_file(path, FileFormat::Single).unwrap();
    doc.mark_saved();
}

/// The assembly and the linked design's file in one folder.
struct Linked {
    dir: PathBuf,
    flange: Flange,
    holder: Document<MockKernel>,
    component: ComponentUid,
}

impl Linked {
    /// `design` (whose flange is `flange`) saved and linked at x = 100.
    fn new(name: &str, mut design: Document<MockKernel>, flange: Flange) -> Self {
        let dir = unique_temp_dir(name);
        save(&mut design, &dir.join(FILE));
        let mut holder = Document::new(flange.kernel());
        let options = InsertOptions {
            base: Some(dir.clone()),
            transform: Transform::translation([100.0, 0.0, 0.0]),
            ..InsertOptions::default()
        };
        let (component, _) = holder.insert_component(FILE, &options).unwrap();
        save(&mut holder, &dir.join("holder.mitcad"));
        Self {
            dir,
            flange,
            holder,
            component,
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    fn design(&self) -> Document<MockKernel> {
        self.flange.open(&self.file())
    }

    fn begin(&self, design: &mut Document<MockKernel>, component: ComponentUid) {
        let request = json!({"component": component.to_string(), "holder": "holder.mitcad"});
        begin_edit_in_place(design, &self.holder, &request.to_string())
            .unwrap_or_else(|e| panic!("begin: {e}"));
    }

    fn finish(&mut self, design: &mut Document<MockKernel>, component: ComponentUid) -> Value {
        let request = json!({"component": component.to_string(),
                             "base": self.dir.to_string_lossy()});
        let answer = finish_edit_in_place(&mut self.holder, design, &request.to_string())
            .unwrap_or_else(|e| panic!("finish: {e}"));
        serde_json::from_str(&answer).unwrap()
    }

    /// Update Link of the linked component, or Update All Links.
    fn update(&mut self, all: bool) -> Value {
        let mut update = json!({"cmd": "update_link", "base": self.dir.to_string_lossy()});
        if !all {
            update["component"] = json!(self.component.to_string());
        }
        command(&mut self.holder, update)
    }

    /// The names of the bodies the assembly shows, in their order.
    fn shown(&self) -> Vec<String> {
        shown(&self.holder)
    }

    fn drop_files(self) {
        remove_temp(&self.dir);
    }
}

fn shown(doc: &Document<MockKernel>) -> Vec<String> {
    doc.instances()
        .into_iter()
        .filter(|i| i.visible && doc.body_shape(i.body).is_some())
        .map(|i| i.name)
        .collect()
}

pub(crate) fn lines(answer: &Value) -> Vec<&str> {
    answer["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect()
}

/// What the sketch made in the mode lies on.
#[derive(Clone, Copy, PartialEq)]
enum On {
    /// The flange's face, then moved to the XY origin plane.
    FaceThenXy,
    Face,
    Xy,
}

/// The reported steps on the design edited in place.
fn sketch_steps(design: &mut Document<MockKernel>, flange: Flange, on: On) {
    let plane = if on == On::Xy {
        json!("xy")
    } else {
        json!({"face": flange.face(), "body": flange.body().to_string()})
    };
    let sketch = uid_of(&command(
        design,
        json!({"cmd": "sketch.create", "plane": plane}),
    ));
    let curve = line(design, sketch, json!([5, 5]), json!([20, 8]));
    command(
        design,
        json!({"cmd": "sketch.add_constraint", "sketch": sketch,
               "constraint": {"type": "horizontal", "line": curve}}),
    );
    if on == On::FaceThenXy {
        command(
            design,
            json!({"cmd": "sketch.redefine_plane", "sketch": sketch, "plane": "xy"}),
        );
    }
    // Opened again and finished with one more line.
    line(design, sketch, json!([5, 20]), json!([20, 20]));
    assert!(design.status(sketch).is_some_and(|s| s.is_ok()));
    assert!(design.body_shape(flange.body()).is_some());
}

/// The bracket: a flange in the design's root, or in the one component of a
/// new design; with `sketched`, a sketch no feature uses, which it shows.
fn bracket(one_component: bool, sketched: bool) -> (Document<MockKernel>, Flange) {
    let mut doc = if one_component {
        Document::new_design(MockKernel::default())
    } else {
        Document::new(MockKernel::default())
    };
    let flange = Flange::add(&mut doc);
    if sketched {
        let sketch = uid_of(&command(&mut doc, json!({"cmd": "sketch.create"})));
        line(&mut doc, sketch, json!([0, 60]), json!([40, 60]));
    }
    (doc, flange)
}

fn body_stays(name: &str, one_component: bool, sketched: bool, on: On) {
    let (design, flange) = bracket(one_component, sketched);
    let mut linked = Linked::new(name, design, flange);
    let component = linked.component;
    let before = linked.holder.component_bodies(component);
    let names = linked.shown();
    assert_eq!((before.len(), names.len()), (1, 1));

    for round in 1..=2 {
        let mut design = linked.design();
        linked.begin(&mut design, component);
        sketch_steps(&mut design, flange, on);
        save(&mut design, &linked.file());
        let depth = linked.holder.undo_depth();
        let done = linked.finish(&mut design, component);
        let case = format!("{name}, edit {round}: {done}");
        assert_eq!(done["changed"], json!(true), "{case}");
        assert_eq!(done["label"], json!("Edit in Place bracket"), "{case}");
        assert_eq!(
            lines(&done),
            ["bracket takes the edits made in place"],
            "{case}"
        );
        assert_eq!(linked.holder.undo_depth(), depth + 1, "{case}");
        // The same body, shown, as the saved design shows it.
        assert_eq!(linked.holder.component_bodies(component), before, "{case}");
        assert_eq!(linked.shown(), names, "{case}");
        assert_eq!(shown(&linked.design()).len(), 1, "{case}");
        // Nothing is left for Update Link.
        assert_eq!(linked.update(false)["updated"], json!([]), "{case}");
    }

    // Saved and opened again: the same.
    let path = linked.dir.join("holder.mitcad");
    save(&mut linked.holder, &path);
    let reopened = flange.open(&path);
    assert_eq!(reopened.component_bodies(component), before);
    assert_eq!(shown(&reopened), names);
    linked.drop_files();
}

#[test]
fn the_flange_stays_after_a_sketch_moved_to_an_origin_plane() {
    body_stays("6946-moved", false, false, On::FaceThenXy);
}

#[test]
fn the_flange_of_a_one_component_design_stays_after_the_reported_steps() {
    body_stays("6946-one", true, false, On::FaceThenXy);
}

#[test]
fn the_flange_stays_with_a_sketch_on_its_face() {
    body_stays("6946-face", false, false, On::Face);
    body_stays("6946-face-one", true, false, On::Face);
}

#[test]
fn the_flange_stays_with_a_sketch_on_an_origin_plane() {
    body_stays("6946-origin", false, false, On::Xy);
    body_stays("6946-origin-one", true, false, On::Xy);
}

#[test]
fn the_flange_stays_when_the_design_showed_a_sketch_before() {
    body_stays("6946-shown", false, true, On::FaceThenXy);
    body_stays("6946-shown-one", true, true, On::FaceThenXy);
}

/// A new design's one component holds the flange, and the sketch is made in
/// the root: the design no longer has the shape it was linked in
/// (mitcad#2429), and the assembly still shows the flange's body.
#[test]
fn the_flange_stays_when_the_sketch_goes_into_the_designs_root() {
    let (design, flange) = bracket(true, false);
    let mut linked = Linked::new("6946-root", design, flange);
    let component = linked.component;
    assert_eq!(linked.shown().len(), 1);
    for round in 1..=2 {
        let mut design = linked.design();
        linked.begin(&mut design, component);
        design.activate_component(ComponentUid::ROOT).unwrap();
        sketch_steps(&mut design, flange, On::Xy);
        save(&mut design, &linked.file());
        let done = linked.finish(&mut design, component);
        assert_eq!(done["changed"], json!(true), "edit {round}: {done}");
        assert_eq!(done["updated"], json!([component]), "edit {round}: {done}");
        assert_eq!(linked.shown().len(), 1, "edit {round}: {done}");
        assert!(
            lines(&done).iter().all(|l| !l.contains("could not be")),
            "edit {round}: {done}"
        );
    }
    linked.drop_files();
}

/// The file the mode saved and the one a standalone save without a change
/// writes: each taken by Finish Edit in Place's read and by Update Link.
#[test]
fn the_file_saved_in_place_gives_what_a_standalone_save_gives() {
    for one_component in [false, true] {
        let (design, flange) = bracket(one_component, false);
        let mut linked = Linked::new("6946-files", design, flange);
        let component = linked.component;
        let names = linked.shown();
        let assembly = linked.dir.join("holder.mitcad");

        let mut design = linked.design();
        linked.begin(&mut design, component);
        sketch_steps(&mut design, flange, On::FaceThenXy);
        save(&mut design, &linked.file());
        let in_place = std::fs::read_to_string(linked.file()).unwrap();
        design.end_in_place().unwrap();
        // Opened on its own and saved as it is.
        let mut alone = linked.design();
        assert_eq!(shown(&alone), shown(&design));
        alone.save_file(&linked.file(), FileFormat::Single).unwrap();
        let standalone = std::fs::read_to_string(linked.file()).unwrap();

        for (which, text) in [("in place", &in_place), ("standalone", &standalone)] {
            std::fs::write(linked.file(), text).unwrap();
            for update in [false, true] {
                // The assembly as it was, without reading its links.
                let saved = std::fs::read_to_string(&assembly).unwrap();
                linked.holder = Document::from_json_at(&saved, &assembly, flange.kernel()).unwrap();
                linked.holder.recompute();
                let case = format!("{which}, one component {one_component}, update {update}");
                if update {
                    let done = linked.update(false);
                    assert_eq!(done["updated"], json!([component]), "{case}: {done}");
                    assert_eq!(lines(&done).len(), 1, "{case}: {done}");
                } else {
                    let base = linked.dir.clone();
                    let taken = linked
                        .holder
                        .take_in_place_edit(component, Some(&base))
                        .unwrap();
                    assert_eq!(taken.updated, [component], "{case}: {taken:?}");
                    assert_eq!(taken.messages.len(), 1, "{case}: {taken:?}");
                }
                assert_eq!(linked.shown(), names, "{case}");
            }
        }
        linked.drop_files();
    }
}

/// The bracket a component of a design linked with its components, edited in
/// place from the outer assembly (mitcad#3657).
#[test]
fn the_flange_of_a_component_inside_a_linked_design_stays() {
    let mut design = Document::new(MockKernel::default());
    design
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut design);
    design.activate_component(ComponentUid::ROOT).unwrap();
    let (inner, _) = design
        .create_component(Some("Holder"), Transform::IDENTITY, true)
        .unwrap();
    let flange = Flange::add(&mut design);
    design.activate_component(ComponentUid::ROOT).unwrap();
    let mut linked = Linked::new("6946-inside", design, flange);
    let names = linked.shown();
    assert_eq!(names.len(), 2, "{names:?}");
    let inside = linked
        .holder
        .assembly()
        .component(linked.component)
        .and_then(|c| c.link.as_ref())
        .and_then(|l| l.tree.as_ref())
        .expect("linked with its components")
        .components
        .iter()
        .find(|c| c.source == inner)
        .map(|c| c.component)
        .unwrap();
    let before = linked.holder.component_bodies(inside);
    assert_eq!(before.len(), 1);

    let mut design = linked.design();
    linked.begin(&mut design, inside);
    assert_eq!(design.active_component(), inner);
    sketch_steps(&mut design, flange, On::FaceThenXy);
    save(&mut design, &linked.file());
    let done = linked.finish(&mut design, inside);
    assert_eq!(done["changed"], json!(true), "{done}");
    assert_eq!(linked.holder.component_bodies(inside), before, "{done}");
    assert_eq!(linked.shown(), names, "{done}");

    // One that cannot be built is named, the other body as it was.
    let mut design = linked.design();
    flange.fail(&mut design);
    save(&mut design, &linked.file());
    let done = linked.update(true);
    assert_eq!(linked.shown().len(), 1, "{done}");
    let named = lines(&done)
        .into_iter()
        .filter(|l| l.contains(" of its design could not be read, as "))
        .count();
    assert_eq!(named, 1, "{done}");
    linked.drop_files();
}

/// The line that names the flange's body, up to the reason.
pub(crate) fn could_not_be_read(design: &Document<MockKernel>, flange: Flange) -> String {
    let feature = design.feature(flange.feature).unwrap();
    format!(
        "bracket: the body {} of its design could not be read, as {} could not be built: ",
        design.body_name(flange.body()),
        feature.name
    )
}

/// The flange, the design's only body, fails: the assembly keeps the body
/// it has and says why, whichever way it reads the design. Once the flange
/// builds again it takes the design, unless the file is again the one its
/// bodies were read from.
#[test]
fn a_design_whose_only_body_fails_keeps_it_in_the_assembly_with_the_reason() {
    // A design that shows no sketch, one that gains one with the edit, and
    // one whose sketch came in with it.
    for (sketched, gains) in [(false, false), (false, true), (true, false)] {
        let (design, flange) = bracket(false, sketched);
        let mut linked = Linked::new("6946-lost", design, flange);
        let component = linked.component;
        let names = linked.shown();
        let mut design = linked.design();
        linked.begin(&mut design, component);
        if gains {
            sketch_steps(&mut design, flange, On::Xy);
        }
        flange.fail(&mut design);
        save(&mut design, &linked.file());
        let why = could_not_be_read(&design, flange);
        let depth = linked.holder.undo_depth();

        let finished = linked.finish(&mut design, component);
        let updated = linked.update(false);
        let all = linked.update(true);
        for (what, done) in [("finish", finished), ("update", updated), ("all", all)] {
            let case = format!("{what}, sketched {sketched}, gains {gains}: {done}");
            assert_eq!(done["updated"], json!([]), "{case}");
            let said = lines(&done);
            assert_eq!(said.len(), 2, "{case}");
            assert!(
                said[0].starts_with("bracket: ")
                    && said[0].ends_with(
                        " has no bodies to show; it keeps the bodies saved with the project"
                    ),
                "{case}"
            );
            // With the reason after it.
            assert!(
                said[1].starts_with(&why) && said[1].len() > why.len(),
                "{case}"
            );
        }
        assert_eq!(linked.shown(), names);
        assert_eq!(linked.holder.undo_depth(), depth);

        // Repaired without another change, the file is the one the kept
        // bodies were read from: nothing to take. With the sketch made in
        // the mode it is a new one.
        flange.repair(&mut design);
        save(&mut design, &linked.file());
        let done = linked.update(false);
        let case = format!("repaired, sketched {sketched}, gains {gains}: {done}");
        let (updated, line) = if gains {
            (json!([component]), "bracket is updated from bracket.mitcad")
        } else {
            (json!([]), "bracket is up to date with bracket.mitcad")
        };
        assert_eq!(done["updated"], updated, "{case}");
        assert_eq!(lines(&done), [line], "{case}");
        assert_eq!(linked.shown(), names, "{case}");
        let depth = depth + usize::from(gains);
        assert_eq!(linked.holder.undo_depth(), depth, "{case}");

        // Failed once more, then built with a change: taken.
        flange.fail(&mut design);
        save(&mut design, &linked.file());
        assert_eq!(linked.update(false)["updated"], json!([]), "{case}");
        flange.widen(&mut design);
        save(&mut design, &linked.file());
        let done = linked.update(false);
        let case = format!("widened, sketched {sketched}, gains {gains}: {done}");
        assert_eq!(done["updated"], json!([component]), "{case}");
        assert_eq!(
            lines(&done),
            ["bracket is updated from bracket.mitcad"],
            "{case}"
        );
        assert_eq!(linked.shown(), names, "{case}");
        assert_eq!(linked.holder.undo_depth(), depth + 1, "{case}");
        linked.drop_files();
    }
}

/// The flange fails beside a block that builds: the assembly takes the
/// block and names the flange's body.
#[test]
fn a_body_that_cannot_be_built_is_named_when_the_others_come_in() {
    for sketched in [false, true] {
        let (mut design, flange) = bracket(false, sketched);
        block(&mut design);
        let mut linked = Linked::new("6946-partly", design, flange);
        let component = linked.component;
        assert_eq!(linked.shown().len(), 2);
        let mut design = linked.design();
        linked.begin(&mut design, component);
        flange.fail(&mut design);
        save(&mut design, &linked.file());
        let why = could_not_be_read(&design, flange);
        let done = linked.finish(&mut design, component);
        assert_eq!(done["updated"], json!([component]), "{done}");
        assert_eq!(linked.shown().len(), 1, "{done}");
        let said = lines(&done);
        assert_eq!(said.len(), 2, "{done}");
        assert_eq!(said[0], "bracket takes the edits made in place");
        assert!(said[1].starts_with(&why), "{done}");

        // Hidden in the design, it is not missed.
        flange.repair(&mut design);
        design.set_body_visible(flange.body(), false).unwrap();
        flange.fail(&mut design);
        save(&mut design, &linked.file());
        let done = linked.update(false);
        assert_eq!(lines(&done).len(), 1, "{done}");
        // Nor when its feature is suppressed.
        flange.repair(&mut design);
        design.set_body_visible(flange.body(), true).unwrap();
        command(
            &mut design,
            json!({"cmd": "suppress_feature", "uid": flange.feature, "suppressed": true}),
        );
        save(&mut design, &linked.file());
        let done = linked.update(false);
        assert_eq!(lines(&done).len(), 1, "{done}");
        linked.drop_files();
    }
}

/// Edits the design had before the mode (a tab's) and saved in it: the
/// assembly takes them, though nothing else changed in the mode. Taken back
/// to where the mode began, nothing is taken.
#[test]
fn edits_made_before_the_mode_and_saved_in_it_reach_the_assembly() {
    let (design, flange) = bracket(false, false);
    let mut linked = Linked::new("6946-pending", design, flange);
    let component = linked.component;
    let mut design = linked.design();
    block(&mut design);
    assert!(design.is_modified());

    linked.begin(&mut design, component);
    let request = json!({"component": component.to_string(), "discard": true,
                         "base": linked.dir.to_string_lossy()});
    let discarded: Value = serde_json::from_str(
        &finish_edit_in_place(&mut linked.holder, &mut design, &request.to_string()).unwrap(),
    )
    .unwrap();
    assert_eq!(discarded["changed"], json!(false), "{discarded}");
    assert!(design.is_modified());
    assert_eq!(linked.shown().len(), 1);

    linked.begin(&mut design, component);
    save(&mut design, &linked.file());
    let done = linked.finish(&mut design, component);
    assert_eq!(done["changed"], json!(true), "{done}");
    assert_eq!(done["saved"], json!(true), "{done}");
    assert_eq!(linked.shown().len(), 2, "{done}");
    assert_eq!(linked.update(false)["updated"], json!([]));

    // Nothing pending and nothing changed: nothing taken.
    let depth = linked.holder.undo_depth();
    linked.begin(&mut design, component);
    let done = linked.finish(&mut design, component);
    assert_eq!(done["changed"], json!(false), "{done}");
    assert_eq!(linked.holder.undo_depth(), depth);
    linked.drop_files();
}
