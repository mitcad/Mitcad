// SPDX-License-Identifier: MIT
//! The bodies of a chosen occurrence keep their numbers by the bodies of
//! the design they come from when others of the occurrence go or come back
//! (mitcad#7203), with the mock kernel. The design places a bracket twice,
//! a Contour Flange (which can fail) and a block after it.
//!
//! - The flange fails, then is hidden: the block keeps its id, its name,
//!   its material and the Combine that cuts with it; the flange has its old
//!   id when it is back, also after a save and reopening, and undo gives
//!   back what the link held.
//! - Both occurrences chosen, a block added while the flanges are away: no
//!   body takes a number that a missing one or the other occurrence holds.
//! - A link saved without the sources goes by order, and records them on
//!   that reading, also of the unchanged file when the design is opened.
//! - The flange back while the link is shown by its envelope: in full, both
//!   have their old ids.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::ExternalLink;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const FILE: &str = "assembly.mitcad";

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// The design with the bracket: a flange, then a block.
struct Design {
    doc: Document<MockKernel>,
    bracket: ComponentUid,
    /// Bracket:1 at the origin and Bracket:2 at (300, 0, 0).
    placed: [OccurrenceUid; 2],
    rules: FeatureUid,
    sketch: FeatureUid,
    flange: BodyUid,
    block: BodyUid,
}

impl Design {
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        let (bracket, first) = doc
            .create_component(Some("Bracket"), Transform::IDENTITY, true)
            .unwrap();
        let rules = uid_of(&run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 2,
                   "bend_radius": 3, "allowance": {"type": "k_factor", "k": 0.3},
                   "reference_side": "front",
                   "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                   "corner_relief": {"type": "round", "width": 2, "depth": 3}}}),
        ));
        let sketch = uid_of(&run(&mut doc, json!({"cmd": "sketch.create"})));
        for (start, end, curve) in [
            (json!([0, 0]), json!([40, 0]), "c1"),
            (json!("p3"), json!([40, 30]), "c4"),
        ] {
            let made = run(
                &mut doc,
                json!({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end}),
            );
            assert_eq!(made["made"][0], json!(curve), "{made}");
        }
        let flange = uid_of(&run(
            &mut doc,
            json!({"cmd": "add_feature", "def": contour(rules, sketch, &["c1"])}),
        ));
        let block = block(&mut doc, 100.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let second = doc
            .copy_occurrence(first, Some(Transform::translation([300.0, 0.0, 0.0])))
            .unwrap();
        Self {
            doc,
            bracket,
            placed: [first, second],
            rules,
            sketch,
            flange: BodyUid::new(flange, 0),
            block,
        }
    }

    /// The flange fails (its curves in an order that does not join them),
    /// or builds again.
    fn flange_builds(&mut self, builds: bool) {
        let curves: &[&str] = if builds { &["c1"] } else { &["c4", "c1"] };
        run(
            &mut self.doc,
            json!({"cmd": "edit_feature", "uid": self.flange.feature,
                   "def": contour(self.rules, self.sketch, curves)}),
        );
        assert_eq!(self.doc.body_shape(self.flange).is_some(), builds);
    }

    /// One more block in the bracket.
    fn add_block(&mut self) -> BodyUid {
        self.doc.activate_component(self.bracket).unwrap();
        let added = block(&mut self.doc, 200.0);
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        added
    }

    /// `body` as Bracket:1 (0) or Bracket:2 (1) places it, as a link
    /// records it.
    fn key(&self, occurrence: usize, body: BodyUid) -> String {
        format!("{}/{body}", self.placed[occurrence])
    }
}

fn contour(rules: FeatureUid, sketch: FeatureUid, curves: &[&str]) -> Value {
    json!({"type": "sheet_contour", "rules": rules, "sketch": sketch, "curves": curves,
           "width": 50})
}

/// A design that links chosen occurrences of the design in its folder.
struct Holder {
    dir: PathBuf,
    doc: Document<MockKernel>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
}

impl Holder {
    /// The first `count` brackets of `design` linked.
    fn new(name: &str, design: &Design, count: usize) -> Self {
        let dir = unique_temp_dir(name);
        std::fs::write(dir.join(FILE), design.doc.to_json()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let chosen: Vec<String> = design.placed[..count]
            .iter()
            .map(ToString::to_string)
            .collect();
        let reply = run(
            &mut doc,
            json!({"cmd": "insert_component", "path": FILE, "base": dir.to_string_lossy(),
                   "parts": {"occurrences": chosen}}),
        );
        Self {
            component: reply["component"].as_str().unwrap().parse().unwrap(),
            occurrence: reply["occurrence"].as_str().unwrap().parse().unwrap(),
            doc,
            dir,
        }
    }

    /// The design saved, and Update Link.
    fn take(&mut self, design: &Design) {
        std::fs::write(self.dir.join(FILE), design.doc.to_json()).unwrap();
        self.update();
    }

    fn update(&mut self) {
        run(
            &mut self.doc,
            json!({"cmd": "update_link", "component": self.component.to_string(),
                   "base": self.dir.to_string_lossy()}),
        );
    }

    /// The linked files read as the application reads them when it opens
    /// the design.
    fn read_on_opening(&mut self) {
        run(
            &mut self.doc,
            json!({"cmd": "update_links", "base": self.dir.to_string_lossy()}),
        );
    }

    /// The design file `text` opened in its place.
    fn open(&mut self, text: &str) {
        let path = self.dir.join("holder.mitcad");
        std::fs::write(&path, text).unwrap();
        self.doc = Document::from_json_at(text, &path, MockKernel::default()).unwrap();
        self.doc.recompute();
    }

    fn reopen(&mut self) {
        self.open(&self.doc.to_json());
    }

    fn link(&self) -> ExternalLink {
        self.doc
            .assembly()
            .component(self.component)
            .and_then(|c| c.link.clone())
            .unwrap()
    }

    fn body(&self, number: u32) -> BodyUid {
        BodyUid::new(self.link().feature, number)
    }

    /// The linked bodies: each number with the body of the design it is.
    fn numbers(&self) -> Vec<(u32, String)> {
        let FeatureDef::Base(base) = &self.doc.feature(self.link().feature).unwrap().def else {
            panic!("a linked component's bodies are a base feature");
        };
        let numbers: Vec<(u32, String)> = base
            .bodies
            .iter()
            .zip(0u32..)
            .map(|(b, i)| {
                let source = b.source.as_ref().map(|s| s.body.clone());
                (b.number.unwrap_or(i), source.unwrap_or_default())
            })
            .collect();
        let mut shown = self.doc.component_bodies(self.component);
        shown.sort();
        let ids: Vec<BodyUid> = numbers.iter().map(|(n, _)| self.body(*n)).collect();
        assert_eq!(shown, ids);
        numbers
    }

    /// What the link records of its bodies, also of those away.
    fn recorded(&self) -> Vec<(u32, String)> {
        let mut all: Vec<(u32, String)> = self
            .link()
            .parts
            .unwrap()
            .into_iter()
            .flat_map(|part| part.sources)
            .map(|s| (s.number, s.body))
            .collect();
        all.sort();
        all
    }

    /// The design file as it was saved before links recorded where their
    /// bodies come from.
    fn text_without_sources(&self) -> String {
        fn strip(value: &mut Value, stripped: &mut usize) {
            match value {
                Value::Array(items) => items.iter_mut().for_each(|v| strip(v, stripped)),
                Value::Object(fields) => {
                    let gone = [("brep", "source"), ("occurrence", "sources")]
                        .into_iter()
                        .filter(|(beside, key)| {
                            fields.contains_key(*beside) && fields.remove(*key).is_some()
                        })
                        .count();
                    *stripped += gone;
                    fields.values_mut().for_each(|v| strip(v, stripped));
                }
                _ => {}
            }
        }
        let mut saved: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        let mut stripped = 0;
        strip(&mut saved, &mut stripped);
        // The two bodies' and the part's.
        assert_eq!(stripped, 3, "{saved}");
        saved.to_string()
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        remove_temp(&self.dir);
    }
}

#[test]
fn a_body_keeps_its_id_when_an_earlier_one_of_its_occurrence_fails_or_is_hidden() {
    let mut design = Design::new();
    let mut holder = Holder::new("7203-goes", &design, 1);
    let (flange, block_key) = (design.key(0, design.flange), design.key(0, design.block));
    let both: Vec<(u32, String)> = vec![(0, flange), (1, block_key.clone())];
    let alone: Vec<(u32, String)> = vec![(1, block_key)];
    assert_eq!(holder.numbers(), both);

    // Set here: a name on each, a material on the block, and a Combine
    // that cuts with it.
    let (first, second) = (holder.body(0), holder.body(1));
    holder.doc.rename_body(first, "Own flange").unwrap();
    holder.doc.rename_body(second, "Own block").unwrap();
    holder
        .doc
        .set_body_material(second, Some("aluminum"))
        .unwrap();
    let target = block(&mut holder.doc, 100.0);
    let occurrence = holder.occurrence.to_string();
    let combine = uid_of(&run(
        &mut holder.doc,
        json!({"cmd": "add_feature", "def": {"type": "combine", "target": target,
               "tools": [{"body": second, "occurrence": occurrence}],
               "operation": "cut", "keep_tools": true}}),
    ));
    let kept = |holder: &Holder, case: &str| {
        let doc = &holder.doc;
        assert_eq!(doc.body_name(second), "Own block", "{case}");
        assert_eq!(doc.body_material(second, None).0.id, "aluminum", "{case}");
        assert!(doc.status(combine).is_some_and(|s| s.is_ok()), "{case}");
    };
    kept(&holder, "set");

    design.flange_builds(false);
    holder.take(&design);
    assert_eq!(holder.numbers(), alone);
    assert_eq!(holder.recorded(), both);
    kept(&holder, "failed");

    design.flange_builds(true);
    design.doc.set_body_visible(design.flange, false).unwrap();
    holder.take(&design);
    assert_eq!(holder.numbers(), alone);
    kept(&holder, "hidden");

    // Back after a save and reopening: the flange has its old id and name.
    holder.reopen();
    assert_eq!(holder.numbers(), alone);
    design.doc.set_body_visible(design.flange, true).unwrap();
    holder.take(&design);
    assert_eq!(holder.numbers(), both);
    assert_eq!(holder.doc.body_name(first), "Own flange");
    kept(&holder, "back");

    // Undone, it is away again, and comes back as itself.
    holder.doc.undo().unwrap();
    assert_eq!(holder.numbers(), alone);
    assert_eq!(holder.recorded(), both);
    holder.update();
    assert_eq!(holder.numbers(), both);
    kept(&holder, "undone and updated");
}

#[test]
fn a_new_body_takes_no_number_of_a_missing_one_or_of_the_other_occurrence() {
    let mut design = Design::new();
    let mut holder = Holder::new("7203-gained", &design, 2);
    let start: Vec<(u32, String)> = vec![
        (0, design.key(0, design.flange)),
        (1, design.key(0, design.block)),
        (2, design.key(1, design.flange)),
        (3, design.key(1, design.block)),
    ];
    assert_eq!(holder.numbers(), start);

    design.flange_builds(false);
    holder.take(&design);
    assert_eq!(holder.numbers(), [start[1].clone(), start[3].clone()]);

    let added = design.add_block();
    let gained: [(u32, String); 2] = [(4, design.key(0, added)), (5, design.key(1, added))];
    holder.take(&design);
    assert_eq!(
        holder.numbers(),
        [
            start[1].clone(),
            start[3].clone(),
            gained[0].clone(),
            gained[1].clone()
        ]
    );

    design.flange_builds(true);
    holder.take(&design);
    let all: Vec<(u32, String)> = start.into_iter().chain(gained).collect();
    assert_eq!(holder.numbers(), all);
    assert_eq!(holder.recorded(), all);
}

#[test]
fn a_link_saved_without_sources_goes_by_order_and_records_them() {
    let mut design = Design::new();
    let mut holder = Holder::new("7203-before", &design, 1);
    let (flange, block) = (design.key(0, design.flange), design.key(0, design.block));
    let old = holder.text_without_sources();

    // The design's opening reads the unchanged file for them (Update Link
    // leaves an unchanged file to it): the block then keeps its id.
    holder.open(&old);
    assert!(holder.recorded().is_empty());
    holder.read_on_opening();
    let both: [(u32, String); 2] = [(0, flange.clone()), (1, block.clone())];
    assert_eq!(holder.numbers(), both);
    assert_eq!(holder.recorded(), both);
    design.flange_builds(false);
    holder.take(&design);
    assert_eq!(holder.numbers(), [(1, block.clone())]);

    // First read when the flange is away already: by order, as before, and
    // recorded; the flange then takes a number of its own.
    holder.open(&old);
    holder.update();
    assert_eq!(holder.numbers(), [(0, block.clone())]);
    assert_eq!(holder.recorded(), [(0, block.clone())]);
    design.flange_builds(true);
    holder.take(&design);
    assert_eq!(holder.numbers(), [(0, block), (1, flange)]);
}

#[test]
fn a_body_back_while_the_envelope_is_shown_has_its_old_id_in_full() {
    let mut design = Design::new();
    let mut holder = Holder::new("7203-envelope", &design, 1);
    let both = holder.numbers();
    let occurrence = holder.occurrence.to_string();
    let base = holder.dir.to_string_lossy().into_owned();
    let show = |holder: &mut Holder, envelope: bool| {
        let mut cmd = json!({"cmd": "set_link_envelope", "occurrence": occurrence,
                             "envelope": envelope, "base": base});
        if envelope {
            cmd["detail"] = json!(4);
        }
        run(&mut holder.doc, cmd);
    };
    design.flange_builds(false);
    holder.take(&design);
    assert_eq!(holder.numbers(), both[1..]);
    show(&mut holder, true);
    design.flange_builds(true);
    std::fs::write(holder.dir.join(FILE), design.doc.to_json()).unwrap();
    show(&mut holder, false);
    assert_eq!(holder.numbers(), both);
    assert_eq!(holder.recorded(), both);
}
