// SPDX-License-Identifier: MIT
//! The wood grain direction of a linked design's bodies (mitcad#7659) with
//! the mock kernel: a design whose boards, all in one wood appearance, have
//! grain directions of their own and are placed turned in it (a component in
//! a component, each a quarter-turn) is linked every way a design can be:
//! whole with its components, by chosen parts, with options, read as its one
//! component with its sketch, and from a library (as its bodies, with
//! options, and with its components, with options and without). Every
//! direction is compared with the source's in the same frame, the holding
//! design's, so that one turned twice, or not at all, or moved, is seen.
//!
//! - A linked board's grain runs as the source has it, where the component
//!   is inserted turned, turned once more, and in the design opened again.
//! - A changed and a cleared direction come when the link is read again; one
//!   set by hand on a linked board stays; a copy keeps its own.
//! - A design saved before its links took the directions takes them once.
//! - A component saved as a design and replaced by a link to it keeps them.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{
    Document, InsertOptions, LibraryChange, LibraryPart, LinkPartsInput, SaveComponentOptions,
    ValueInput,
};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

/// The boards and their grain directions, in their component's coordinates,
/// where each is 40 mm along x and its end 10 mm along y: Crosswise has it
/// along its end, as the reported board.
const BOARDS: [(&str, Option<[f64; 3]>); 3] = [
    ("Crosswise", Some(Y)),
    ("Lengthwise", Some(X)),
    ("Kept", Some(Z)),
];
/// The same once the source has changed.
const CHANGED: [(&str, Option<[f64; 3]>); 3] = [
    ("Crosswise", Some(X)),
    ("Lengthwise", None),
    ("Kept", Some(Y)),
];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

/// A quarter-turn about `axis`, with a move that a direction must not take.
fn quarter(axis: [f64; 3]) -> Transform {
    let mut turn = Transform::rotation([0.0; 3], axis, std::f64::consts::FRAC_PI_2).unwrap();
    turn.translation = [50.0, 7.0, 100.0];
    turn
}

/// A block 40 × 10 × 5 at y = `y` in the active component.
fn block(doc: &mut Document<MockKernel>, name: &str, y: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, y], &num(40.0), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let body = BodyUid::new(feature, 0);
    command(
        doc,
        json!({"cmd": "rename_body", "uid": body, "name": name}),
    );
    body
}

/// The boards in the active component, all in the same wood.
fn boards(doc: &mut Document<MockKernel>, grains: &[(&str, Option<[f64; 3]>)]) {
    for ((name, grain), y) in grains.iter().zip([0.0, 20.0, 40.0]) {
        let body = block(doc, name, y);
        doc.set_body_appearance(body, Some("wood_pine")).unwrap();
        if let Some(along) = grain {
            command(
                doc,
                json!({"cmd": "set_body_grain", "uid": body, "along": along}),
            );
        }
    }
}

/// The designs linked.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    /// The boards in Board, turned in Frame, which is turned in the root
    /// beside a block without a grain direction.
    Nested,
    /// The same with Frame held to a second component by a joint: a library
    /// part of it keeps its components.
    Joined,
    /// The boards in the design's one component, turned in its root, with a
    /// sketch that shows.
    Single,
}

impl Source {
    fn file(self) -> &'static str {
        match self {
            Self::Nested => "nested",
            Self::Joined => "joined",
            Self::Single => "single",
        }
    }

    fn design(self, grains: &[(&str, Option<[f64; 3]>)]) -> Document<MockKernel> {
        if self == Self::Single {
            let mut doc = Document::new_design(MockKernel::default());
            boards(&mut doc, grains);
            let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
            doc.add_rectangle(sketch, [0.0, 80.0], &num(10.0), &num(10.0))
                .unwrap();
            let only = doc
                .assembly()
                .children(ComponentUid::ROOT)
                .next()
                .unwrap()
                .uid;
            doc.set_occurrence_transform(only, quarter(X), false)
                .unwrap();
            return doc;
        }
        let mut doc = Document::new(MockKernel::default());
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
        );
        block(&mut doc, "Plain", 0.0);
        doc.create_component(Some("Frame"), quarter(X), true)
            .unwrap();
        doc.create_component(Some("Board"), quarter(Z), true)
            .unwrap();
        boards(&mut doc, grains);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        if self == Self::Joined {
            doc.create_component(Some("Foot"), Transform::IDENTITY, true)
                .unwrap();
            block(&mut doc, "Foot", 100.0);
            doc.activate_component(ComponentUid::ROOT).unwrap();
            command(
                &mut doc,
                json!({"cmd": "add_as_built_joint", "kind": "rigid", "a": "Frame:1", "b": "Foot:1"}),
            );
        }
        doc
    }
}

/// A library of the designs, by their file names, with the changed boards at
/// v1.1.0.
struct Library;

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (rev, label, grains) = match request.rev.as_str() {
            "v1.1.0" | V2 => (V2, "v1.1.0", &CHANGED),
            _ => (V1, "v1.0.0", &BOARDS),
        };
        let source = match request.component.as_str() {
            "joined" => Source::Joined,
            _ => Source::Nested,
        };
        Ok(LibrarySource {
            text: source.design(grains).to_json(),
            store: MemoryStore::new(),
            rev: rev.to_owned(),
            label: label.to_owned(),
            library: "test-boards".to_owned(),
            url: "https://example.org/boards.git".to_owned(),
            library_name: "Test boards".to_owned(),
            component: request.component.clone(),
            authors: vec!["Board makers".to_owned()],
            path: format!("boards/{}.mitcad", request.component),
            name: "Boards".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A way to link a design.
#[derive(Debug, Clone, Copy)]
struct Way {
    name: &'static str,
    source: Source,
    library: bool,
    options: bool,
    chosen: bool,
}

const fn way(name: &'static str, source: Source) -> Way {
    Way {
        name,
        source,
        library: false,
        options: false,
        chosen: false,
    }
}

fn ways() -> [Way; 8] {
    [
        way("whole", Source::Nested),
        Way {
            chosen: true,
            ..way("chosen", Source::Nested)
        },
        Way {
            options: true,
            ..way("options", Source::Nested)
        },
        way("single", Source::Single),
        Way {
            library: true,
            ..way("library", Source::Nested)
        },
        Way {
            library: true,
            options: true,
            ..way("library-options", Source::Nested)
        },
        Way {
            library: true,
            ..way("library-joined", Source::Joined)
        },
        Way {
            library: true,
            options: true,
            ..way("library-joined-options", Source::Joined)
        },
    ]
}

impl Way {
    fn save_source(&self, dir: &Path, grains: &[(&str, Option<[f64; 3]>)]) {
        let file = dir.join(format!("{}.mitcad", self.source.file()));
        std::fs::write(file, self.source.design(grains).to_json()).unwrap();
    }

    /// Linked into `doc` a quarter-turn about z.
    fn insert(
        &self,
        doc: &mut Document<MockKernel>,
        dir: &Path,
        link: bool,
    ) -> (ComponentUid, OccurrenceUid) {
        let options = InsertOptions {
            link,
            transform: quarter(Z),
            base: (!self.library).then(|| dir.to_path_buf()),
            parameters: self.options.then(|| {
                BTreeMap::from([("Depth".to_owned(), ValueInput::Name("8 mm".to_owned()))])
            }),
            parts: self.chosen.then(|| LinkPartsInput {
                occurrences: vec!["Frame:1/Board:1".to_owned()],
                bodies: Vec::new(),
            }),
            ..InsertOptions::default()
        };
        if self.library {
            let part = LibraryPart {
                library: "test-boards".to_owned(),
                url: "https://example.org/boards.git".to_owned(),
                rev: "v1.0.0".to_owned(),
                component: self.source.file().to_owned(),
                config: None,
                standard: String::new(),
                part: None,
            };
            doc.insert_library_component(&part, &options).unwrap()
        } else {
            doc.insert_component(&format!("{}.mitcad", self.source.file()), &options)
                .unwrap()
        }
    }
}

fn holder() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library)));
    doc
}

/// The bodies under the occurrence `within` (None: every one) that have a
/// grain direction, each with the direction in the design's coordinates,
/// then turned by `turn`, in thousandths; in the order of the directions.
fn grains(
    doc: &Document<MockKernel>,
    within: Option<OccurrenceUid>,
    turn: &Transform,
) -> Vec<([i64; 3], BodyUid)> {
    let mut found: Vec<([i64; 3], BodyUid)> = doc
        .instances()
        .into_iter()
        .filter(|i| within.is_none() || i.path.first().copied() == within)
        .filter_map(|i| {
            let along = i.transform.apply_vector(doc.body_grain(i.body)?);
            let along = turn.apply_vector(along);
            Some((along.map(|c| (c * 1000.0).round() as i64), i.body))
        })
        .collect();
    found.sort();
    found
}

/// The directions of [`grains`] but for the body `but`.
fn directions(found: &[([i64; 3], BodyUid)], but: Option<BodyUid>) -> Vec<[i64; 3]> {
    found
        .iter()
        .filter(|(_, body)| Some(*body) != but)
        .map(|(along, _)| *along)
        .collect()
}

fn named(doc: &Document<MockKernel>, name: &str) -> BodyUid {
    doc.instances()
        .iter()
        .map(|i| i.body)
        .find(|body| doc.body_name(*body) == name)
        .unwrap_or_else(|| panic!("no body {name}"))
}

/// The directions of the source with `boards`, but for the board Kept, and
/// Kept's, as `turn` turns the design.
fn expected(
    way: &Way,
    boards: &[(&str, Option<[f64; 3]>)],
    turn: &Transform,
) -> (Vec<[i64; 3]>, [i64; 3]) {
    let source = way.source.design(boards);
    let kept = named(&source, "Kept");
    let found = grains(&source, None, turn);
    let of_kept = found.iter().find(|(_, body)| *body == kept).unwrap().0;
    (directions(&found, Some(kept)), of_kept)
}

/// A direction set by hand on the linked board Kept, found by the direction
/// `now` it has: along the diagonal of its face, which no board has.
fn set_by_hand(
    doc: &mut Document<MockKernel>,
    occurrence: OccurrenceUid,
    now: [i64; 3],
) -> BodyUid {
    let kept = grains(doc, Some(occurrence), &Transform::IDENTITY)
        .into_iter()
        .find(|(along, _)| *along == now)
        .unwrap_or_else(|| panic!("no board along {now:?}"))
        .1;
    command(
        doc,
        json!({"cmd": "set_body_grain", "uid": kept, "along": [1, 1, 0]}),
    );
    kept
}

fn is_by_hand(doc: &Document<MockKernel>, body: BodyUid) -> bool {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    doc.body_own_grain(body).is_some_and(|grain| {
        grain
            .iter()
            .zip([half, half, 0.0])
            .all(|(a, b)| (a - b).abs() < 1e-12)
    })
}

#[test]
fn a_linked_boards_grain_runs_as_in_its_design_and_follows_it() {
    for way in ways() {
        let name = way.name;
        let dir = mitcad_model::testing::unique_temp_dir(&format!("linked-grain-{name}"));
        way.save_source(&dir, &BOARDS);
        let mut doc = holder();
        let (component, occurrence) = way.insert(&mut doc, &dir, true);
        // A copy beside it, for the one linked whole.
        let copy = (name == "whole").then(|| way.insert(&mut doc, &dir, false).1);

        // As in the source, turned with the component: three boards of one
        // wood, each with a direction of its own.
        let (mut boards, kept) = expected(&way, &BOARDS, &quarter(Z));
        boards.push(kept);
        boards.sort_unstable();
        let shown = |doc: &Document<MockKernel>, within: OccurrenceUid| {
            grains(doc, Some(within), &Transform::IDENTITY)
        };
        assert_eq!(directions(&shown(&doc, occurrence), None), boards, "{name}");

        // Turned once more, saved and opened again.
        let at = doc.assembly().occurrence(occurrence).unwrap().transform;
        doc.set_occurrence_transform(occurrence, quarter(X).after(&at), false)
            .unwrap();
        let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        doc.set_link_resolver(Some(Arc::new(Library)));
        doc.recompute();
        let turned = quarter(X).after(&quarter(Z));
        let (_, kept) = expected(&way, &BOARDS, &turned);
        let by_hand = set_by_hand(&mut doc, occurrence, kept);
        assert_eq!(
            directions(&shown(&doc, occurrence), Some(by_hand)),
            expected(&way, &BOARDS, &turned).0,
            "{name} turned and opened again"
        );

        // The source changed: one direction another, one gone.
        way.save_source(&dir, &CHANGED);
        if way.library {
            doc.update_library_parts(&[LibraryChange {
                component,
                rev: Some("v1.1.0".to_owned()),
                config: None,
            }])
            .unwrap();
        } else {
            doc.update_link(Some(component), Some(&dir)).unwrap();
        }
        assert_eq!(
            directions(&shown(&doc, occurrence), Some(by_hand)),
            expected(&way, &CHANGED, &turned).0,
            "{name} after its source changed"
        );
        assert!(is_by_hand(&doc, by_hand), "{name}: set by hand");
        if let Some(copy) = copy {
            let copied = directions(&shown(&doc, copy), None);
            assert_eq!(copied, boards, "the copy keeps its own");
        }
        mitcad_model::testing::remove_temp(&dir);
    }
}

#[test]
fn a_design_saved_before_its_links_took_grain_directions_takes_them_once() {
    for way in ways() {
        let name = way.name;
        let dir = mitcad_model::testing::unique_temp_dir(&format!("linked-grain-old-{name}"));
        way.save_source(&dir, &BOARDS);
        let mut doc = holder();
        let (_, occurrence) = way.insert(&mut doc, &dir, true);
        let (boards, kept) = expected(&way, &BOARDS, &quarter(Z));
        let by_hand = set_by_hand(&mut doc, occurrence, kept);

        // As an earlier version saved it: no direction but the one set by
        // hand, and none recorded.
        let mut state = doc.state().clone();
        for c in &mut state.assembly.components {
            if let Some(link) = c.link.as_mut() {
                link.grain = false;
                for look in &mut link.given {
                    look.grain = None;
                }
            }
        }
        for f in &mut state.features {
            if let FeatureDef::Base(base) = &mut Arc::make_mut(f).def {
                for body in &mut base.bodies {
                    body.grain = None;
                }
            }
        }
        for (body, attributes) in &mut state.body_attributes {
            if *body != by_hand {
                attributes.grain = None;
            }
        }
        let mut old = Document::from_state(MockKernel::default(), state);
        old.set_link_resolver(Some(Arc::new(Library)));
        old.recompute();
        let shown = |doc: &Document<MockKernel>| {
            let found = grains(doc, Some(occurrence), &Transform::IDENTITY);
            directions(&found, Some(by_hand))
        };
        assert!(shown(&old).is_empty(), "{name}");

        // By Update Link for a file, else as the design opens.
        let messages = if way.library {
            old.update_links(Some(&dir)).unwrap()
        } else {
            old.update_link(None, Some(&dir)).unwrap().messages
        };
        assert_eq!(messages.len(), 1, "{name}: {messages:?}");
        assert!(
            messages[0].contains("takes the grain directions of"),
            "{name}: {messages:?}"
        );
        assert_eq!(shown(&old), boards, "{name}");
        assert!(is_by_hand(&old, by_hand), "{name}: set by hand");
        // Once.
        let messages = old.update_links(Some(&dir)).unwrap();
        assert_eq!(messages, Vec::<String>::new(), "{name}");
        mitcad_model::testing::remove_temp(&dir);
    }
}

#[test]
fn a_component_replaced_by_a_link_to_its_design_keeps_its_grain() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-grain-saved");
    let mut doc = Source::Nested.design(&BOARDS);
    let found = grains(&doc, None, &Transform::IDENTITY);
    let boards = directions(&found, None);
    let crosswise = named(&doc, "Crosswise");
    let gone = found.iter().find(|(_, body)| *body == crosswise).unwrap().0;
    let frame = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Frame")
        .unwrap()
        .uid;
    let file = dir.join("frame.mitcad");
    let options = SaveComponentOptions {
        replace: true,
        base: Some(dir.clone()),
    };
    doc.save_component_as_design(frame, &file, &options)
        .unwrap();
    assert_eq!(
        directions(&grains(&doc, None, &Transform::IDENTITY), None),
        boards
    );

    // It is the linked design's from then on: cleared there, it goes here.
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved = Document::from_json_at(&text, &file, MockKernel::default()).unwrap();
    saved.recompute();
    let crosswise = named(&saved, "Crosswise");
    command(
        &mut saved,
        json!({"cmd": "set_body_grain", "uid": crosswise}),
    );
    std::fs::write(&file, saved.to_json()).unwrap();
    doc.update_links(Some(&dir)).unwrap();
    let left: Vec<[i64; 3]> = boards.into_iter().filter(|along| *along != gone).collect();
    assert_eq!(
        directions(&grains(&doc, None, &Transform::IDENTITY), None),
        left
    );
    mitcad_model::testing::remove_temp(&dir);
}
