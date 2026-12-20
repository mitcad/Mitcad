// SPDX-License-Identifier: MIT
//! Tests of the command line's Line Type, Match Properties, Units,
//! Variable, U, Undo and Redo and its history (mitcad#5228), driven as a
//! person types them.

use super::{CommandLine, Ending, Input, Registry, Response, UndoRequest};
use crate::entity::{Color, Common, EntityKind, LinetypeRef, Polyline, Vertex};
use crate::handle::Handle;
use crate::header::{HeaderVar, Measurement};
use crate::raw::RawGroup;
use crate::space::{Drafting, SpaceId};
use crate::units::unit_name;

struct Bench {
    d: Drafting,
    cl: CommandLine,
}

impl Bench {
    fn new() -> Bench {
        Bench {
            d: Drafting::new(),
            cl: CommandLine::new(Registry::standard()),
        }
    }

    fn give(&mut self, input: Input) -> Response {
        self.cl.input(&mut self.d, &SpaceId::Model, input)
    }

    fn typed(&mut self, text: &str) -> Response {
        self.give(Input::Text {
            text: text.to_string(),
            cursor: None,
        })
    }

    /// Each text typed in turn; the last response.
    fn typed_all(&mut self, texts: &[&str]) -> Response {
        let mut last = None;
        for text in texts {
            last = Some(self.typed(text));
        }
        last.expect("something typed")
    }

    fn add_layer(&mut self, name: &str) -> Handle {
        let mut seed = self.d.seed;
        let layer = self.d.tables_mut().add_layer(&mut seed, name).unwrap();
        self.d.seed = seed;
        layer
    }

    fn polyline(&mut self, common: Common, width: f64) -> Handle {
        let kind = EntityKind::Polyline(Polyline {
            vertices: vec![Vertex::at([0.0, 0.0]), Vertex::at([10.0, 0.0])],
            closed: false,
            width,
            linetype_gen: false,
            curve: None,
        });
        self.d.add(&SpaceId::Model, common, kind).unwrap()
    }

    fn entity(&self, h: Handle) -> crate::entity::Entity {
        (**self.d.space(&SpaceId::Model).unwrap().get(h).unwrap()).clone()
    }

    /// The handles of the model space, in draw order.
    fn handles(&self) -> Vec<Handle> {
        self.d.space(&SpaceId::Model).unwrap().handles()
    }
}

fn width_of(e: &crate::entity::Entity) -> f64 {
    match &e.kind {
        EntityKind::Polyline(p) => p.width,
        _ => panic!("not a polyline"),
    }
}

// --- Line Type -------------------------------------------------------------------

#[test]
fn line_type_lists_loads_and_sets_the_current_one() {
    let mut b = Bench::new();
    let r = b.typed("lt");
    assert_eq!(r.command.as_deref(), Some("linetype"));
    let ids: Vec<&str> = r
        .prompt
        .as_ref()
        .unwrap()
        .options
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(ids, ["list", "load", "set"]);

    // ? with its default * lists the drawing's line types.
    b.typed("?");
    let r = b.typed("");
    let report = r.report.expect("the line types listed");
    let names: Vec<&str> = report.rows.iter().map(|row| row.name.as_str()).collect();
    assert!(
        names.contains(&"Continuous") && names.contains(&"DASHED"),
        "{names:?}"
    );
    assert!(!names.contains(&"HIDDEN"));
    // A pattern lists those it matches.
    b.typed("?");
    let r = b.typed("DASH*");
    let report = r.report.expect("the matching line types");
    assert!(report.rows.iter().all(|row| row.name.starts_with("DASH")));

    // Load takes a library line type; one the library has not is refused
    // in words and the step stays.
    assert!(b.d.tables.linetype_named("HIDDEN").is_none());
    b.typed("load");
    let r = b.typed("NOSUCHTYPE");
    assert!(
        r.message.as_deref().unwrap_or("").contains("no line type"),
        "{r:?}"
    );
    let r = b.typed("HIDDEN");
    assert!(
        r.message
            .as_deref()
            .unwrap_or("")
            .starts_with("Loaded: HIDDEN"),
        "{r:?}"
    );
    let hidden = b.d.tables.linetype_named("HIDDEN").expect("HIDDEN loaded");

    // Set makes it current; Enter ends the command.
    b.typed("set");
    b.typed("HIDDEN");
    assert_eq!(crate::variables::current_linetype(&b.d), "HIDDEN");
    let r = b.typed("");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.command.is_none());

    // A new entity takes the current line type.
    let before = b.handles().len();
    b.typed_all(&["c", "0,0", "5"]);
    let handles = b.handles();
    assert_eq!(handles.len(), before + 1);
    let circle = b.entity(*handles.last().unwrap());
    assert_eq!(circle.common.linetype, LinetypeRef::Handle(hidden));

    // ByLayer again: new entities by layer.
    b.typed_all(&["lt", "set", "bylayer", ""]);
    assert_eq!(crate::variables::current_linetype(&b.d), "ByLayer");
    assert_eq!(b.d.new_common().linetype, LinetypeRef::ByLayer);
}

// --- Match Properties ------------------------------------------------------------

#[test]
fn match_properties_copies_what_its_settings_leave_on() {
    let mut b = Bench::new();
    let walls = b.add_layer("Walls");
    let zero = b.d.tables.current_layer;
    let mut red = Common::on(walls);
    red.color = Color::Index(1);
    let source = b.polyline(red, 2.0);
    let first = b.polyline(Common::on(zero), 0.0);
    let second = b.polyline(Common::on(zero), 0.0);
    let untouched = b.polyline(Common::on(zero), 0.0);

    let r = b.typed("ma");
    assert_eq!(r.command.as_deref(), Some("match_properties"));
    let r = b.give(Input::Pick {
        handle: source,
        at: [5.0, 0.0],
    });
    let prompt = r.prompt.expect("the destination prompt");
    assert_eq!(prompt.prompt, "Destination objects");
    assert!(prompt.options.iter().any(|o| o.id == "settings"));

    // Settings: color and polyline width turned off.
    b.typed("settings");
    let r = b.typed("color");
    assert_eq!(r.message.as_deref(), Some("Color is not copied."));
    let r = b.typed("polyline");
    assert_eq!(r.message.as_deref(), Some("Polyline is not copied."));
    let r = b.typed("");
    assert_eq!(r.prompt.unwrap().prompt, "Destination objects");

    let r = b.give(Input::Selection {
        handles: vec![first],
    });
    assert_eq!(
        r.message.as_deref(),
        Some("The properties were copied onto 1 object.")
    );
    let e = b.entity(first);
    assert_eq!(e.common.layer, walls);
    assert_eq!(e.common.color, Color::ByLayer);
    assert_eq!(width_of(&e), 0.0);

    // The polyline's width on again: the next destination takes it.
    b.typed_all(&["settings", "polyline", ""]);
    b.give(Input::Selection {
        handles: vec![second],
    });
    let e = b.entity(second);
    assert_eq!(e.common.layer, walls);
    assert_eq!(e.common.color, Color::ByLayer);
    assert_eq!(width_of(&e), 2.0);

    // Esc ends it; what it did stays, and nothing else changed.
    let r = b.give(Input::Cancel);
    assert!(r.ended.is_some());
    assert_eq!(b.entity(second).common.layer, walls);
    assert_eq!(b.entity(untouched).common.layer, zero);
    assert_eq!(b.entity(source).common.color, Color::Index(1));
}

// --- Units -----------------------------------------------------------------------

#[test]
fn units_takes_each_format_with_the_drawings_own_as_default() {
    let mut b = Bench::new();
    let r = b.typed("un");
    assert_eq!(r.command.as_deref(), Some("units"));
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Length format");
    assert_eq!(prompt.default.as_deref(), Some("Decimal"));
    b.typed("decimal");
    // A precision out of range is refused in words and asked again.
    let r = b.typed("12");
    assert_eq!(
        r.message.as_deref(),
        Some("A precision is 0 to 8 decimal places.")
    );
    assert_eq!(
        r.prompt.unwrap().prompt,
        "Length precision (decimal places)"
    );
    b.typed("3");
    // The angle format and precision as they are.
    b.typed_all(&["", ""]);
    b.typed("90");
    b.typed("clockwise");
    let r = b.typed("inches");
    assert_eq!(r.ended, Some(Ending::Finished));
    let units = *b.d.units();
    assert_eq!(units.length_precision, 3);
    assert!((units.angle_base - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert!(units.angle_clockwise);
    assert_eq!(unit_name(units.unit), "inches");
    assert_eq!(b.d.header.measurement, Measurement::Imperial);

    // A unit it does not know is refused in words.
    b.typed_all(&["units", "", "", "", "", "", ""]);
    let r = b.typed("furlongs");
    assert!(
        r.message.as_deref().unwrap_or("").contains("is no unit"),
        "{r:?}"
    );
    assert!(r.ended.is_none());
}

// --- Variable --------------------------------------------------------------------

#[test]
fn a_variable_is_shown_and_set_by_name_and_by_set() {
    let mut b = Bench::new();
    let walls = b.add_layer("Walls");

    // Set, its name, a value.
    let r = b.typed_all(&["set", "ltscale"]);
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "New value for LTSCALE");
    assert_eq!(prompt.default.as_deref(), Some("1"));
    let r = b.typed("2");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(b.d.header.ltscale, 2.0);

    // The name typed alone: its value is the default; a value its command
    // would refuse is refused in words and asked again.
    let r = b.typed("LTSCALE");
    assert_eq!(r.command.as_deref(), Some("setvar"));
    assert_eq!(r.prompt.unwrap().default.as_deref(), Some("2"));
    let r = b.typed("0");
    assert_eq!(
        r.message.as_deref(),
        Some("LTSCALE is a number greater than zero.")
    );
    assert!(r.ended.is_none());
    b.typed("3");
    assert_eq!(b.d.header.ltscale, 3.0);
    // Enter keeps the value.
    let r = b.typed_all(&["ltscale", ""]);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(b.d.header.ltscale, 3.0);

    // A switch, a name and an angle.
    b.typed_all(&["psltscale", "0"]);
    assert!(!b.d.header.psltscale);
    let r = b.typed_all(&["psltscale", "2"]);
    assert_eq!(r.message.as_deref(), Some("PSLTSCALE is 0 or 1."));
    b.give(Input::Cancel);
    b.typed_all(&["clayer", "Walls"]);
    assert_eq!(b.d.tables.current_layer, walls);
    let r = b.typed_all(&["clayer", "Nowhere"]);
    assert!(r.message.as_deref().unwrap_or("").contains("no layer"));
    b.give(Input::Cancel);
    b.typed_all(&["set", "angbase", "45"]);
    assert!((b.d.units().angle_base - std::f64::consts::FRAC_PI_4).abs() < 1e-9);

    // An unknown name is refused in words.
    let r = b.typed_all(&["set", "NOSUCHVAR"]);
    assert_eq!(
        r.message.as_deref(),
        Some("“NOSUCHVAR” is no variable the drawing keeps.")
    );
    b.give(Input::Cancel);

    // A variable the file brought and MitCad does not use: shown only.
    b.d.header_mut().others.push(HeaderVar {
        name: "$SURFU".to_string(),
        groups: vec![RawGroup::new(70, "6")],
    });
    let r = b.typed_all(&["set", "surfu"]);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(
        r.message.as_deref().unwrap_or("").contains("shown only"),
        "{r:?}"
    );

    // ? lists them with wildcards, the shown-only ones marked.
    let r = b.typed_all(&["set", "?", "LT*,SURF*"]);
    let report = r.report.expect("the variables listed");
    let names: Vec<&str> = report.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["LTSCALE", "SURFU"]);
    assert_eq!(report.rows[0].shown, "3");
    assert_eq!(report.rows[1].shown, "6 (shown only)");
}

// --- U, Undo and Redo ------------------------------------------------------------

#[test]
fn u_undo_and_redo_ask_the_undo_stack() {
    let mut b = Bench::new();
    b.cl.set_undo_state(3, false);
    let r = b.typed("u");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.undo_request, Some(UndoRequest::Undo { steps: 1 }));
    assert!(r.command.is_none());

    // Undo with a number, at most the steps there are.
    let r = b.typed_all(&["undo", "2"]);
    assert_eq!(r.undo_request, Some(UndoRequest::Undo { steps: 2 }));
    let r = b.typed_all(&["undo", "5"]);
    assert_eq!(r.undo_request, Some(UndoRequest::Undo { steps: 3 }));
    let r = b.typed_all(&["undo", "0"]);
    assert_eq!(
        r.message.as_deref(),
        Some("Type a whole number of 1 or more.")
    );
    b.give(Input::Cancel);

    // Nothing to undo or redo: said, nothing asked.
    b.cl.set_undo_state(0, false);
    let r = b.typed("u");
    assert_eq!(r.undo_request, None);
    assert_eq!(r.message.as_deref(), Some("Nothing to undo."));
    let r = b.typed("redo");
    assert_eq!(r.undo_request, None);
    assert_eq!(r.message.as_deref(), Some("Nothing to redo."));
    b.cl.set_undo_state(0, true);
    let r = b.typed("redo");
    assert_eq!(r.undo_request, Some(UndoRequest::Redo));

    // Mark, then Back to it; Back without a mark asks first.
    b.cl.set_undo_state(2, false);
    let r = b.typed_all(&["undo", "mark"]);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.undo_request, None);
    b.cl.set_undo_state(5, false);
    let r = b.typed_all(&["undo", "back"]);
    assert_eq!(r.undo_request, Some(UndoRequest::Undo { steps: 3 }));
    b.cl.set_undo_state(2, false);
    let r = b.typed_all(&["undo", "back"]);
    assert!(r.ended.is_none());
    assert_eq!(r.prompt.unwrap().prompt, "No mark is set: undo everything?");
    let r = b.typed("");
    assert_eq!(r.undo_request, Some(UndoRequest::Undo { steps: 2 }));

    // A mark deeper than the stack is now goes.
    b.cl.set_undo_state(4, false);
    b.typed_all(&["undo", "mark"]);
    b.cl.set_undo_state(1, false);
    let r = b.typed_all(&["undo", "back"]);
    assert_eq!(r.prompt.unwrap().prompt, "No mark is set: undo everything?");
    b.typed("no");
}

#[test]
fn undo_request_has_its_json_form() {
    let json = serde_json::to_value(UndoRequest::Undo { steps: 2 }).unwrap();
    assert_eq!(json, serde_json::json!({"action": "undo", "steps": 2}));
    let json = serde_json::to_value(UndoRequest::Redo).unwrap();
    assert_eq!(json, serde_json::json!({"action": "redo"}));
}

// --- The command history -----------------------------------------------------------

#[test]
fn the_history_keeps_prompts_and_answers() {
    let mut b = Bench::new();
    let r = b.typed("c");
    assert_eq!(r.history, ["Command: c"]);
    let r = b.typed("0,0");
    assert_eq!(r.history, ["Center point [3P/2P/Ttr]: 0,0"]);
    let r = b.typed("5");
    assert_eq!(r.history.len(), 1);
    assert!(r.history[0].starts_with("Radius"), "{:?}", r.history);
    assert!(r.history[0].ends_with(": 5"), "{:?}", r.history);
    // A refusal follows its input.
    let r = b.typed("nosuchcommand");
    assert_eq!(r.history.len(), 2);
    assert_eq!(r.history[0], "Command: nosuchcommand");
    assert_eq!(Some(&r.history[1]), r.message.as_ref());
    // A report's rows follow too.
    let r = b.typed_all(&["set", "?", "LTSCALE"]);
    assert_eq!(r.history, ["Variables to list <*>: LTSCALE", "LTSCALE: 1"]);
    let all: Vec<&str> = b.cl.history().collect();
    assert_eq!(all[0], "Command: c");
    assert_eq!(*all.last().unwrap(), "LTSCALE: 1");
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["history"][1], "LTSCALE: 1");
}

#[test]
fn the_history_keeps_its_last_thousand_lines() {
    let mut b = Bench::new();
    // Each unknown command gives two lines: 1 200 in all.
    for i in 0..600 {
        b.typed(&format!("nosuch{i}"));
    }
    let all: Vec<String> = b.cl.history().map(str::to_string).collect();
    assert_eq!(all.len(), 1000);
    assert_eq!(all[0], "Command: nosuch100");
    // One more input: the oldest lines go.
    let r = b.typed("nosuchmore");
    let all: Vec<String> = b.cl.history().map(str::to_string).collect();
    assert_eq!(all.len(), 1000);
    assert_eq!(all[0], "Command: nosuch101");
    assert_eq!(all[all.len() - 2], r.history[0]);
}
