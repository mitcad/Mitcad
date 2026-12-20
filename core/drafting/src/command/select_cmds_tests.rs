// SPDX-License-Identifier: MIT
//! Tests of Quick Select and Select Similar on the command line
//! (mitcad#5216): their steps and options, noun-verb, at another
//! command's selection prompt (whose selection they give), refused at
//! other steps, Esc and Previous, and Back.

use mitcad_geom2d::geometry::P2;

use super::*;
use crate::blocks::{InsertSpec, Originals};
use crate::entity::{Circle, Common, EntityKind, Line};
use crate::handle::Handle;
use crate::layers::LayerEdit;
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn layer(d: &mut Drafting, name: &str, edit: LayerEdit) -> Handle {
    let Drafting { tables, seed, .. } = d;
    let tables = std::sync::Arc::make_mut(tables);
    let h = tables.add_layer(seed, name).unwrap();
    tables.edit_layer(h, &edit).unwrap();
    h
}

fn circle(d: &mut Drafting, layer: Handle, center: P2, radius: f64) -> Handle {
    d.add(
        &MODEL,
        Common::on(layer),
        EntityKind::Circle(Circle { center, radius }),
    )
    .unwrap()
}

/// Three circles on layer Holes, one on layer 0, a line, two references
/// of block Mark and one of block Pin on layer 0, one of Mark on Other.
struct Bench {
    d: Drafting,
    cl: CommandLine,
    holes: [Handle; 3],
    loose: Handle,
    line: Handle,
    marks: [Handle; 2],
    mark_other: Handle,
    pin: Handle,
}

impl Bench {
    fn new() -> Bench {
        let mut d = Drafting::new();
        let l0 = d.tables.layers.by_name("0").unwrap().handle;
        let holes_layer = layer(&mut d, "Holes", LayerEdit::default());
        let other = layer(&mut d, "Other", LayerEdit::default());
        let block = |d: &mut Drafting, name: &str| {
            let c = circle(d, l0, [0.0, 0.0], 2.0);
            d.define_block(&MODEL, name, [0.0, 0.0], &[c], Originals::Delete)
                .unwrap()
                .0
        };
        let mark = block(&mut d, "Mark");
        let pin = block(&mut d, "Pin");
        let holes = [
            circle(&mut d, holes_layer, [5.0, 5.0], 1.0),
            circle(&mut d, holes_layer, [15.0, 5.0], 1.0),
            circle(&mut d, holes_layer, [35.0, 15.0], 1.0),
        ];
        let loose = circle(&mut d, l0, [45.0, 5.0], 1.0);
        let line = d
            .add(
                &MODEL,
                Common::on(l0),
                EntityKind::Line(Line {
                    start: [0.0, 50.0],
                    end: [50.0, 50.0],
                }),
            )
            .unwrap();
        let insert = |d: &mut Drafting, layer: Handle, block: Handle, at: P2| {
            d.insert_block(&MODEL, Common::on(layer), &InsertSpec::at(block, at))
                .unwrap()
        };
        let marks = [
            insert(&mut d, l0, mark, [25.0, 5.0]),
            insert(&mut d, l0, mark, [5.0, 25.0]),
        ];
        let mark_other = insert(&mut d, other, mark, [35.0, 35.0]);
        let pin = insert(&mut d, l0, pin, [15.0, 25.0]);
        Bench {
            d,
            cl: CommandLine::new(Registry::standard()),
            holes,
            loose,
            line,
            marks,
            mark_other,
            pin,
        }
    }

    fn give(&mut self, input: Input) -> Response {
        self.cl.input(&mut self.d, &MODEL, input)
    }

    fn typed(&mut self, t: &str) -> Response {
        self.give(text(t))
    }

    fn enter(&mut self) -> Response {
        self.give(Input::Enter)
    }

    fn selected(&self) -> Vec<Handle> {
        self.cl.selection().handles().to_vec()
    }

    fn has(&self, h: Handle) -> bool {
        self.d.model.get(h).is_some()
    }

    /// Quick Select of the circles on layer Holes, the whole space.
    fn quick_select_holes(&mut self) -> Response {
        self.typed("qselect");
        self.enter(); // Entire Drawing
        self.typed("circle");
        self.typed("layer");
        self.typed("=");
        self.typed("Holes");
        self.enter() // Include
    }
}

#[test]
fn registered_as_transparent_commands() {
    let registry = Registry::standard();
    for (id, name) in [
        ("qselect", "Quick Select"),
        ("selectsimilar", "Select Similar"),
    ] {
        let def = registry.find(id).copied().unwrap();
        assert_eq!(def.name, name);
        assert!(def.transparent, "{id}");
    }
}

#[test]
fn quick_select_asks_its_choices_in_turn() {
    let mut b = Bench::new();
    let r = b.typed("qselect");
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Apply to");
    // Nothing selected: the whole space only.
    let ids: Vec<&str> = prompt.options.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["drawing"]);
    let r = b.enter();
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Object type");
    let names: Vec<&str> = prompt.options.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Multiple", "Line", "Circle", "Block Reference"]);
    let r = b.typed("circle");
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Property");
    assert!(prompt.options.iter().any(|o| o.id == "radius"));
    let r = b.typed("radius");
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Operator");
    let ids: Vec<&str> = prompt.options.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "equals",
            "not_equal",
            "greater_than",
            "less_than",
            "select_all"
        ]
    );
    // An operator that does not compare a length is refused in words.
    let r = b.typed("*");
    assert!(r.message.unwrap().contains("Choose one of"));
    let r = b.typed("greater");
    assert_eq!(r.prompt.unwrap().prompt, "Value");
    // A value that is no length is refused; the step stays.
    let r = b.typed("big");
    assert!(r.message.unwrap().contains("no length"));
    let r = b.typed("0.5");
    assert_eq!(r.prompt.unwrap().prompt, "How to apply");
    let r = b.enter();
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.message.as_deref(), Some("Quick Select found 4 entities."));
    let mut expected = b.holes.to_vec();
    expected.push(b.loose);
    assert_eq!(b.selected(), expected);
    // The drawing is as it was: no undo step.
    assert!(r.before.is_none());
}

#[test]
fn its_result_is_the_next_commands_selection() {
    let mut b = Bench::new();
    let r = b.quick_select_holes();
    assert_eq!(r.message.as_deref(), Some("Quick Select found 3 entities."));
    assert_eq!(b.selected(), b.holes);
    // Noun-verb: Erase takes them.
    let r = b.typed("erase");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(b.holes.iter().all(|h| !b.has(*h)));
    assert!(b.has(b.loose) && b.has(b.line));
}

#[test]
fn select_all_skips_the_value_and_each_way_of_applying() {
    let mut b = Bench::new();
    b.cl.selection_mut().set([b.line, b.holes[0]]);
    // With a selection: Current Selection is offered and the default.
    let r = b.typed("qselect");
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.default.as_deref(), Some("Current Selection"));
    b.enter();
    b.typed("multiple");
    b.typed("layer");
    let r = b.typed("select_all");
    assert_eq!(r.prompt.unwrap().prompt, "How to apply");
    b.typed("include");
    assert_eq!(b.selected(), [b.line, b.holes[0]]);
    // Exclude: of the selection, what is not on layer Holes.
    b.typed("qselect");
    b.enter();
    b.typed("multiple");
    b.typed("layer");
    b.typed("=");
    b.typed("Holes");
    b.typed("exclude");
    assert_eq!(b.selected(), [b.line]);
    // Append: the references of Mark added to the selection.
    b.typed("qselect");
    b.typed("drawing");
    b.typed("insert");
    b.typed("name");
    b.typed("=");
    b.typed("mark");
    let r = b.typed("append");
    assert_eq!(r.message.as_deref(), Some("Quick Select found 3 entities."));
    assert_eq!(b.selected(), [b.line, b.marks[0], b.marks[1], b.mark_other]);
}

#[test]
fn at_another_commands_selection_prompt() {
    let mut b = Bench::new();
    let r = b.typed("erase");
    assert_eq!(r.prompt.unwrap().ask, Ask::Selection);
    // Typed there, it runs during Erase.
    let r = b.typed("qselect");
    assert_eq!(r.command.as_deref(), Some("qselect"));
    assert_eq!(r.outer.as_deref(), Some("erase"));
    b.enter();
    b.typed("circle");
    b.typed("layer");
    b.typed("=");
    b.typed("Holes");
    let r = b.enter();
    // Back at Erase's prompt, with what it found selected.
    assert_eq!(r.command.as_deref(), Some("erase"));
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.ask, Ask::Selection);
    assert_eq!(prompt.selected, 3);
    let r = b.enter();
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(b.holes.iter().all(|h| !b.has(*h)));
    assert!(b.has(b.loose));
}

#[test]
fn refused_at_a_step_that_asks_no_selection() {
    let mut b = Bench::new();
    let r = b.typed("line");
    assert_eq!(r.prompt.as_ref().unwrap().ask, Ask::Point);
    let r = b.typed("'qselect");
    assert_eq!(r.command.as_deref(), Some("line"));
    let message = r.message.unwrap();
    assert!(message.contains("selection prompt"), "{message}");
    let r = b.typed("selectsimilar");
    assert!(r.message.is_some());
}

#[test]
fn esc_clears_and_previous_gives_it_back() {
    let mut b = Bench::new();
    b.quick_select_holes();
    b.give(Input::Cancel);
    assert!(b.selected().is_empty());
    b.typed("erase");
    b.typed("p");
    let r = b.enter();
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(b.holes.iter().all(|h| !b.has(*h)));
}

#[test]
fn back_keeps_the_selection_it_applies_to() {
    let mut b = Bench::new();
    b.cl.selection_mut().set([b.line, b.holes[0], b.loose]);
    b.typed("qselect");
    b.enter(); // Current Selection
    b.typed("circle");
    // Back to the type, then on again: still within the selection.
    let r = b.typed("u");
    assert_eq!(r.prompt.unwrap().prompt, "Object type");
    b.typed("circle");
    b.typed("layer");
    b.typed("=");
    b.typed("0");
    b.enter();
    assert_eq!(b.selected(), [b.loose]);
}

#[test]
fn select_similar_noun_verb_and_by_selection() {
    let mut b = Bench::new();
    // Noun-verb: one reference of Mark selected.
    b.cl.selection_mut().set([b.marks[0]]);
    let r = b.typed("selectsimilar");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(
        r.message.as_deref(),
        Some("Select Similar found 2 entities.")
    );
    assert_eq!(b.selected(), b.marks);
    // Asked for: a circle on Holes, by its selection.
    b.give(Input::Cancel);
    let r = b.typed("selectsimilar");
    assert_eq!(r.prompt.unwrap().ask, Ask::Selection);
    b.give(Input::Selection {
        handles: vec![b.holes[1]],
    });
    assert_eq!(b.selected(), b.holes);
}

#[test]
fn select_similar_settings_choose_what_is_compared() {
    let mut b = Bench::new();
    b.typed("selectsimilar");
    let r = b.typed("settings");
    let prompt = r.prompt.unwrap();
    assert!(prompt.prompt.contains("Layer, Name"), "{}", prompt.prompt);
    // Layer off: the type and the name.
    let r = b.typed("layer");
    assert!(r.prompt.unwrap().prompt.contains("the type, Name"));
    let r = b.enter();
    assert_eq!(r.prompt.unwrap().ask, Ask::Selection);
    b.give(Input::Selection {
        handles: vec![b.marks[1]],
    });
    assert_eq!(b.selected(), [b.marks[0], b.marks[1], b.mark_other]);
    assert!(!b.selected().contains(&b.pin));
}

#[test]
fn select_similar_at_another_commands_selection_prompt() {
    let mut b = Bench::new();
    b.typed("erase");
    b.typed("selectsimilar");
    b.give(Input::Selection {
        handles: vec![b.marks[0]],
    });
    let r = b.enter();
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(!b.has(b.marks[0]) && !b.has(b.marks[1]));
    assert!(b.has(b.mark_other) && b.has(b.pin));
}

/// Select (mitcad#5543): its selection prompt's entities become the
/// selection on Enter; with a selection there, it takes that one at once.
#[test]
fn select_makes_what_is_picked_the_selection() {
    let mut b = Bench::new();
    let def = Registry::standard().find("select").copied().unwrap();
    assert_eq!(def.name, "Select");
    assert!(!def.transparent);
    let r = b.typed("select");
    assert_eq!(r.prompt.unwrap().prompt, "Select entities");
    b.typed("all");
    let r = b.enter();
    assert_eq!(r.ended, Some(Ending::Finished));
    let all = b.selected();
    assert!(all.contains(&b.line) && all.contains(&b.pin), "{all:?}");
    assert_eq!(r.message, Some(format!("{} entities selected.", all.len())));
    // Noun-verb: the selection there is taken at once and stays.
    let r = b.typed("select");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(b.selected(), all);
    // Esc clears the selection: Select asks again, and Enter with
    // nothing picked is refused, the step staying.
    b.give(Input::Cancel);
    assert!(b.selected().is_empty());
    let r = b.typed("select");
    assert_eq!(r.prompt.unwrap().prompt, "Select entities");
    let r = b.enter();
    assert!(r.message.unwrap().contains("Select an entity at least"));
    assert!(r.ended.is_none());
}
