// SPDX-License-Identifier: MIT
//! Edit in Place of a component that a linked design links in turn
//! (mitcad#7205, GitHub mitcad/Mitcad#1998), with the mock kernel.
//!
//! `parts/part.mitcad` has one block; `sub.mitcad` in the folder above it
//! holds a component of its own (Bracket) and links the part; `top.mitcad`
//! holds Plate and links the subassembly. Edit in Place of the part from the
//! top edits the part's own file, not the subassembly with a component that
//! refuses every edit, and the top shows the edit at once. Also with a
//! subassembly between that and the top, which holds components of its own
//! or nothing but the link.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FaceName, FileFormat, InsertOptions, VertexName};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place, in_place_target};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// The file at `path` as it was saved, its links not read again.
fn as_saved(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// A design file opened as the application opens it.
fn open(path: &Path) -> Document<MockKernel> {
    let mut doc = as_saved(path);
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// Saves at `file` a design that links `inner` at `at`, beside a component
/// `own` with a block unless that is None. Returns the linked component and
/// its occurrence.
fn linking(
    file: &Path,
    own: Option<&str>,
    inner: &Path,
    at: [f64; 3],
) -> (ComponentUid, OccurrenceUid) {
    let mut doc = Document::new(MockKernel::default());
    if let Some(own) = own {
        doc.create_component(Some(own), Transform::IDENTITY, true)
            .unwrap();
        block(&mut doc, 0.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    let options = InsertOptions {
        base: file.parent().map(Path::to_path_buf),
        transform: Transform::translation(at),
        ..InsertOptions::default()
    };
    let linked = doc
        .insert_component(inner.to_str().unwrap(), &options)
        .unwrap();
    doc.save_file(file, FileFormat::Single).unwrap();
    linked
}

/// The reporter's designs.
struct Nested {
    dir: PathBuf,
    part: PathBuf,
    sub: PathBuf,
    top: PathBuf,
    /// The part's link in the subassembly.
    link: (ComponentUid, OccurrenceUid),
}

/// The part at x = 50 in the subassembly, that at y = 100 in the top, each
/// in a folder of its own: a link is followed from its design's folder.
fn nested(name: &str) -> Nested {
    nested_in(name, "subs/sub.mitcad", "subs/parts/part.mitcad")
}

/// The same with the subassembly and the part at these places.
fn nested_in(name: &str, sub: &str, part: &str) -> Nested {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let part = dir.join(part);
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    let mut design = Document::new(MockKernel::default());
    block(&mut design, 0.0);
    design.save_file(&part, FileFormat::Single).unwrap();
    let sub = dir.join(sub);
    let link = linking(&sub, Some("Bracket"), &part, [50.0, 0.0, 0.0]);
    let top = dir.join("top.mitcad");
    linking(&top, Some("Plate"), &sub, [0.0, 100.0, 0.0]);
    Nested {
        dir,
        part,
        sub,
        top,
        link,
    }
}

/// The one component of a design with this name.
fn named(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    let found: Vec<ComponentUid> = doc
        .assembly()
        .components
        .iter()
        .filter(|c| c.name == name)
        .map(|c| c.uid)
        .collect();
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found[0]
}

fn count(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    doc.instances()
        .into_iter()
        .filter(|i| i.component == component)
        .count()
}

/// Which design's file a component is edited in (`open`: opened from).
fn target(
    holder: &Document<MockKernel>,
    component: ComponentUid,
    open: bool,
) -> Result<Value, String> {
    let request = json!({"component": component, "open": open});
    in_place_target(holder, &request.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn is_file(answer: &Value, wanted: &Path) -> bool {
    let found = PathBuf::from(answer.as_str().unwrap());
    found.canonicalize().unwrap() == wanted.canonicalize().unwrap()
}

fn begin(
    linked: &mut Document<MockKernel>,
    holder: &Document<MockKernel>,
    file: &Path,
    component: ComponentUid,
) -> Value {
    let request = json!({"component": component, "holder": "top.mitcad", "path": file});
    let answer = begin_edit_in_place(linked, holder, &request.to_string())
        .unwrap_or_else(|e| panic!("begin: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn finish(
    holder: &mut Document<MockKernel>,
    linked: &mut Document<MockKernel>,
    file: &Path,
    component: ComponentUid,
) -> Value {
    let request = json!({"component": component, "base": file.parent().unwrap()});
    let answer = finish_edit_in_place(holder, linked, &request.to_string())
        .unwrap_or_else(|e| panic!("finish: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Whether the `links` query says that the file of the linked component
/// `name` changed.
fn link_changed(doc: &Document<MockKernel>, name: &str) -> bool {
    let links = query(doc, json!({"query": "links"}));
    let link = links["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == json!(name))
        .unwrap_or_else(|| panic!("{name}: {links}"));
    link["changed"].as_bool().unwrap()
}

/// What the `links` query says of the component `name` inside a linked
/// design that this one links from a file of its own (mitcad#8096): whether
/// that file changed; None when it says nothing.
fn nested_changed(doc: &Document<MockKernel>, name: &str) -> Option<bool> {
    let links = query(doc, json!({"query": "links"}));
    let link = links["nested"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == json!(name))?;
    link["changed"].as_bool()
}

/// Where the design edited in place shows the bodies of the assembly around
/// it, which the holder has at its origin or in the subassembly: how each is
/// moved, in the order of the mode's bodies.
fn places(holder: &Document<MockKernel>, component: ComponentUid) -> Vec<[f64; 3]> {
    let context = holder.in_place_context(component).unwrap();
    let moved = context.sources.iter().map(|s| s.transform.translation);
    moved.collect()
}

fn near(found: [f64; 3], wanted: [f64; 3]) -> bool {
    found.iter().zip(&wanted).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// The reported case: the part's file is edited, a sketch in it accepted,
/// with the top's other bodies around it; the top shows the edit at once,
/// and the subassembly's file, not written, has its link changed.
#[test]
fn a_part_of_a_linked_subassembly_is_edited_in_its_own_file() {
    let files = nested("7205-two");
    let mut top = open(&files.top);
    let part = named(&top, "part");
    let sub = named(&top, "sub");
    assert_eq!(count(&top, part), 1);
    assert_eq!(top.instances().len(), 3, "Plate, Bracket and the part");

    let found = target(&top, part, false).unwrap();
    assert_eq!(found["component"], json!(part), "{found}");
    assert!(is_file(&found["file"], &files.part), "{found}");
    let through = found["through"].as_array().unwrap();
    assert_eq!(through.len(), 1, "{found}");
    assert!(is_file(&through[0], &files.sub), "{found}");
    // Open Linked Design takes the same file.
    let opened = target(&top, part, true).unwrap();
    assert_eq!(opened["file"], found["file"]);

    let mut design = open(&files.part);
    let begun = begin(&mut design, &top, &files.top, part);
    assert_eq!(begun["name"], json!("part"), "{begun}");
    assert_eq!(begun["active"], json!(ComponentUid::ROOT), "{begun}");
    // Plate and Bracket around it, in the part's coordinates: the part is
    // at (50, 100, 0) in the top. Its own body is not shown twice.
    let bodies = begun["bodies"].as_array().unwrap();
    assert_eq!(bodies.len(), 2, "{begun}");
    let places = places(&top, part);
    assert_eq!(places.len(), 2, "{places:?}");
    for wanted in [[-50.0, -100.0, 0.0], [-50.0, 0.0, 0.0]] {
        assert!(places.iter().any(|p| near(*p, wanted)), "{places:?}");
    }

    // The refused edit of the report.
    command(&mut design, json!({"cmd": "sketch.create"}));
    block(&mut design, 30.0);
    design.save_file(&files.part, FileFormat::Single).unwrap();
    design.mark_saved();
    let sub_file = std::fs::read_to_string(&files.sub).unwrap();
    let done = finish(&mut top, &mut design, &files.top, part);
    assert_eq!(done["changed"], json!(true), "{done}");
    assert_eq!(done["updated"], json!([sub]), "{done}");
    assert_eq!(done["label"], json!("Edit in Place part"), "{done}");
    assert_eq!(
        done["messages"],
        json!([
            "part takes the edits made in place",
            "sub.mitcad takes the change when it is next opened or updated"
        ]),
        "{done}"
    );
    assert!(design.in_place_mode().is_none());

    // The top shows the part's second block, in one undo step.
    assert_eq!(named(&top, "part"), part, "the same component");
    assert_eq!(count(&top, part), 2);
    assert_eq!(top.instances().len(), 4);
    assert_eq!(top.undo_depth(), 1);
    // The part here is its file's, though the subassembly's file has not
    // taken it (mitcad#8096).
    assert_eq!(nested_changed(&top, "part"), Some(false));
    top.undo();
    assert_eq!(count(&top, part), 1);
    assert_eq!(nested_changed(&top, "part"), Some(true));
    top.redo();
    assert_eq!(count(&top, part), 2);
    assert!(!link_changed(&top, "sub"));
    // Nor has Update All Links anything to take (mitcad#8165).
    let again = top.update_link(None, files.top.parent()).unwrap();
    assert_eq!(again.messages, ["Every linked design is up to date"]);

    // The subassembly's file is as it was, its link to the part changed.
    assert_eq!(std::fs::read_to_string(&files.sub).unwrap(), sub_file);
    assert!(link_changed(&as_saved(&files.sub), "part"));

    // The top saved and opened again keeps the edit.
    top.save_file(&files.top, FileFormat::Single).unwrap();
    let mut top = open(&files.top);
    assert_eq!(count(&top, part), 2);
    // The subassembly opened takes it; saved, the top takes that as before.
    let sub_design = open(&files.sub);
    assert_eq!(count(&sub_design, files.link.0), 2);
    sub_design
        .save_file(&files.sub, FileFormat::Single)
        .unwrap();
    assert!(!link_changed(&as_saved(&files.sub), "part"));
    assert!(link_changed(&top, "sub"));
    top.update_link(Some(sub), files.top.parent()).unwrap();
    assert_eq!(count(&top, part), 2);
    assert_eq!(top.instances().len(), 4);
    let _ = std::fs::remove_dir_all(&files.dir);
}

/// A part linked inside a linked subassembly and changed there is out of
/// date in the top (mitcad#8096), although the subassembly's file is as it
/// was, until the subassembly has the change and the top takes that. A top
/// saved before links recorded this takes the record when it is opened.
#[test]
fn a_changed_part_of_a_linked_subassembly_is_out_of_date_in_the_top() {
    let files = nested("8096-nested");
    let top = open(&files.top);
    let sub = named(&top, "sub");
    assert_eq!(nested_changed(&top, "part"), Some(false));
    assert_eq!(nested_changed(&top, "Bracket"), None, "the sub's own");
    let before = query(&top, json!({"query": "links"}));
    let link = &before["nested"][0];
    assert!(is_file(&link["file"], &files.part), "{before}");
    assert_eq!(link["linked_in"], json!(sub), "{before}");

    let mut part = open(&files.part);
    block(&mut part, 30.0);
    part.save_file(&files.part, FileFormat::Single).unwrap();
    assert_eq!(nested_changed(&top, "part"), Some(true));
    assert!(link_changed(&top, "sub"), "by what it links (mitcad#8206)");
    // The links themselves are as they were: no file is read again.
    let since = json!({"query": "links", "since": before["revision"]});
    assert_eq!(query(&top, since.clone())["same"], json!(true));

    // Saved by a MitCad without the record.
    let text = std::fs::read_to_string(&files.top).unwrap();
    let mut old: Value = serde_json::from_str(&text).unwrap();
    let record = old.as_object_mut().unwrap().remove("linked_nested_files");
    assert!(record.is_some());
    let old_top = files.dir.join("old.mitcad");
    std::fs::write(&old_top, old.to_string()).unwrap();
    assert_eq!(nested_changed(&as_saved(&old_top), "part"), None);
    // Opened, it takes the part too (mitcad#8206).
    assert_eq!(nested_changed(&open(&old_top), "part"), Some(false));

    // The subassembly takes the part when it is opened; saved, the top
    // takes the subassembly.
    let taken = open(&files.sub);
    taken.save_file(&files.sub, FileFormat::Single).unwrap();
    let mut top = top;
    assert!(link_changed(&top, "sub"));
    assert_eq!(nested_changed(&top, "part"), Some(true));
    top.update_link(Some(sub), files.top.parent()).unwrap();
    assert_eq!(count(&top, named(&top, "part")), 2);
    assert_eq!(nested_changed(&top, "part"), Some(false));
    assert!(!link_changed(&top, "sub"));
    assert!(query(&top, since)["links"].is_array(), "another revision");
    let _ = std::fs::remove_dir_all(&files.dir);
}

/// Three levels: the design between the subassembly and the top has a
/// component of its own, or nothing but the link. What a level owns is
/// edited in its file.
#[test]
fn a_part_three_links_deep_is_edited_in_its_own_file() {
    for own in [Some("Frame"), None] {
        let files = nested("7205-three");
        let outer = files.dir.join("outer.mitcad");
        linking(&outer, own, &files.sub, [0.0, 0.0, 20.0]);
        let holder = files.dir.join("holder.mitcad");
        linking(&holder, Some("Base"), &outer, [7.0, 0.0, 0.0]);
        let mut top = open(&holder);
        let part = named(&top, "part");
        let shown = top.instances().len();
        assert_eq!(shown, if own.is_some() { 4 } else { 3 }, "{own:?}");

        let found = target(&top, part, false).unwrap();
        assert!(is_file(&found["file"], &files.part), "{own:?}: {found}");
        let through = found["through"].as_array().unwrap();
        assert_eq!(through.len(), 2, "{own:?}: {found}");
        assert!(is_file(&through[0], &outer), "{own:?}: {found}");
        assert!(is_file(&through[1], &files.sub), "{own:?}: {found}");

        // Bracket is the subassembly's own: its file, with Bracket active.
        let bracket = named(&top, "Bracket");
        let found = target(&top, bracket, false).unwrap();
        assert!(is_file(&found["file"], &files.sub), "{own:?}: {found}");
        let mut design = open(&files.sub);
        let begun = begin(&mut design, &top, &holder, bracket);
        let active = named(&design, "Bracket");
        assert_eq!(begun["active"], json!(active), "{own:?}: {begun}");
        assert_eq!(
            begun["bodies"].as_array().unwrap().len(),
            shown - 2,
            "{own:?}: all but the subassembly's: {begun}"
        );

        let mut design = open(&files.part);
        let begun = begin(&mut design, &top, &holder, part);
        let bodies = begun["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), shown - 1, "{own:?}: {begun}");
        // Base's block from the part, which is at (57, 0, 20) in the top.
        let places = places(&top, part);
        assert!(
            places.iter().any(|p| near(*p, [-57.0, 0.0, -20.0])),
            "{own:?}: {places:?}"
        );
        block(&mut design, 30.0);
        design.save_file(&files.part, FileFormat::Single).unwrap();
        design.mark_saved();
        let done = finish(&mut top, &mut design, &holder, part);
        assert_eq!(done["label"], json!("Edit in Place part"), "{done}");
        assert_eq!(
            done["messages"],
            json!([
                "part takes the edits made in place",
                "sub.mitcad takes the change when it is next opened or updated",
                "outer.mitcad takes the change when it is next opened or updated"
            ]),
            "{own:?}: {done}"
        );
        assert_eq!(count(&top, part), 2, "{own:?}");
        assert_eq!(top.instances().len(), shown + 1, "{own:?}");
        let again = top.update_link(None, holder.parent()).unwrap();
        assert_eq!(again.messages, ["Every linked design is up to date"]);
        assert_eq!(top.undo_depth(), 1, "{own:?}");
        assert!(link_changed(&as_saved(&files.sub), "part"), "{own:?}");
        let _ = std::fs::remove_dir_all(&files.dir);
    }
}

/// A component that the linked design owns is edited in that design's file,
/// also after a design it links changed.
#[test]
fn a_component_the_linked_design_owns_is_edited_there() {
    let files = nested("7205-own");
    let mut top = open(&files.top);
    let (sub, bracket) = (named(&top, "sub"), named(&top, "Bracket"));
    for component in [sub, bracket] {
        let found = target(&top, component, false).unwrap();
        assert!(is_file(&found["file"], &files.sub), "{found}");
        assert_eq!(found["component"], json!(sub), "{found}");
        assert_eq!(found["through"], json!([]), "{found}");
    }
    let mut design = open(&files.sub);
    let begun = begin(&mut design, &top, &files.top, bracket);
    assert_eq!(begun["active"], json!(named(&design, "Bracket")), "{begun}");
    assert_eq!(begun["bodies"].as_array().unwrap().len(), 1, "{begun}");
    block(&mut design, 30.0);
    design.save_file(&files.sub, FileFormat::Single).unwrap();
    design.mark_saved();
    let done = finish(&mut top, &mut design, &files.top, bracket);
    assert_eq!(done["label"], json!("Edit in Place sub"), "{done}");
    assert_eq!(
        done["messages"],
        json!(["sub takes the edits made in place"]),
        "{done}"
    );
    assert_eq!(count(&top, bracket), 2);
    let _ = std::fs::remove_dir_all(&files.dir);
}

/// A level that is not edited in place is refused with its file and the
/// reason; Open Linked Design goes on through what only editing refuses.
#[test]
fn a_level_that_cannot_be_followed_is_named_with_the_reason() {
    let files = nested("7205-refused");
    // The subassembly shows the part by its envelope.
    let mut sub = open(&files.sub);
    let base = files.sub.parent().unwrap();
    command(
        &mut sub,
        json!({"cmd": "set_link_envelope", "occurrence": files.link.1,
               "detail": 4, "base": base}),
    );
    sub.save_file(&files.sub, FileFormat::Single).unwrap();
    let top = open(&files.top);
    let part = named(&top, "part");
    let refused = target(&top, part, false).unwrap_err();
    assert_eq!(
        refused,
        "in sub.mitcad, part is shown by its envelope; show it in full first"
    );
    // And at the start of the mode, which nothing then has begun.
    let mut design = open(&files.part);
    let request = json!({"component": part, "path": files.top});
    let again = begin_edit_in_place(&mut design, &top, &request.to_string())
        .unwrap_err()
        .to_string();
    assert_eq!(again, refused);
    assert!(design.in_place_mode().is_none());
    let opened = target(&top, part, true).unwrap();
    assert!(is_file(&opened["file"], &files.part), "{opened}");

    // The subassembly's file is not there.
    std::fs::rename(&files.sub, files.dir.join("subs/moved.mitcad")).unwrap();
    let refused = target(&top, part, false).unwrap_err();
    assert!(
        refused.starts_with("sub: cannot read subs/sub.mitcad"),
        "{refused}"
    );
    let _ = std::fs::remove_dir_all(&files.dir);
}

/// A projection linked to the top from the part edited in it follows the
/// top's plate, as from a part the top links itself (mitcad#3496).
#[test]
fn a_projection_linked_to_the_top_follows_an_update() {
    // In one folder: without a project a design follows no link out of its
    // own.
    let files = nested_in("7205-projection", "sub.mitcad", "part.mitcad");
    let mut top = open(&files.top);
    let part = named(&top, "part");
    let plate = named(&top, "Plate");
    let mut design = open(&files.part);
    let begun = begin(&mut design, &top, &files.top, part);
    // Plate's body in the top, and as the part shows it, at (-50, -100, 0).
    let theirs = top.component_bodies(plate)[0];
    let context = top.in_place_context(part).unwrap();
    let k = context
        .sources
        .iter()
        .position(|s| s.body == theirs)
        .unwrap();
    let ours = begun["bodies"][k].clone();
    let faces = |doc: &Document<MockKernel>, body| -> Vec<FaceName> {
        let shape = doc.body_shape(body).unwrap();
        let listed = doc.kernel().faces(shape).unwrap();
        listed.iter().map(|f| f.names[0].parse().unwrap()).collect()
    };
    let top_faces = faces(&top, theirs);
    let shown_faces = faces(&design, ours.as_str().unwrap().parse().unwrap());
    let corner = |faces: &[FaceName]| {
        VertexName::new(faces[..3].iter().cloned())
            .unwrap()
            .to_string()
    };
    {
        // Each of the three faces at the corner has a line of its own, the
        // part's moved by (-50, -100, 0).
        let mut curves = design.kernel().named_curves.borrow_mut();
        let lines = [
            ([0.0, 0.0, 5.0], [10.0, 0.0, 5.0]),
            ([0.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, 5.0]),
        ];
        let moved = |p: [f64; 3]| [p[0] - 50.0, p[1] - 100.0, p[2]];
        for (i, (start, end)) in lines.into_iter().enumerate() {
            curves.insert(top_faces[i].to_string(), Curve3::Line { start, end });
            let (start, end) = (moved(start), moved(end));
            curves.insert(shown_faces[i].to_string(), Curve3::Line { start, end });
        }
        curves.insert(corner(&top_faces), Curve3::Point([3.0, 3.0, 5.0]));
        curves.insert(corner(&shown_faces), Curve3::Point([-47.0, -97.0, 5.0]));
    }
    let sketch = command(&mut design, json!({"cmd": "sketch.create"}))["uid"].clone();
    let projected = command(
        &mut design,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": corner(&shown_faces),
               "body": ours, "linked": true, "assembly_link": true,
               "occurrence": begun["occurrence"]}),
    );
    assert_eq!(projected["assembly_projections"], json!(1), "{projected}");
    design.save_file(&files.part, FileFormat::Single).unwrap();
    design.mark_saved();
    finish(&mut top, &mut design, &files.top, part);

    // The plate's corner moves 3 mm along x.
    let mut design = open(&files.part);
    let top = open(&files.top);
    top.kernel()
        .named_curves
        .borrow_mut()
        .insert(corner(&top_faces), Curve3::Point([6.0, 3.0, 5.0]));
    let lists = query(
        &design,
        json!({"query": "assembly_projections", "design": files.part}),
    );
    let list = &lists["assemblies"][0];
    let sources = query(
        &top,
        json!({"query": "assembly_projection_sources", "requests": list["requests"]}),
    );
    assert_eq!(sources["sources"][0]["problem"], Value::Null, "{sources}");
    let updated = command(
        &mut design,
        json!({"cmd": "update_assembly_projections", "assembly": list["assembly"],
               "file": files.top, "sources": sources["sources"]}),
    );
    assert_eq!(updated["updated"], json!([sketch]), "{updated}");
    let _ = std::fs::remove_dir_all(&files.dir);
}
