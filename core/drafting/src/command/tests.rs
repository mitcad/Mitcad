// SPDX-License-Identifier: MIT
//! Tests of the command state machine (mitcad#4735): a test polyline
//! command and a probe that asks for every kind of value, driven through
//! every input form, Back, Cancel, Repeat and refusals.

use std::cell::RefCell;

use mitcad_geom2d::geometry::P2;

use super::*;
use crate::entity::{Common, EntityKind, Polyline, Vertex};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

fn close(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

// --- The test commands ---------------------------------------------------------

/// A polyline: its first point, then next points until Enter or Close.
#[derive(Default)]
struct TestPolyline {
    points: Vec<P2>,
    entity: Option<Handle>,
}

impl Command for TestPolyline {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.points.last() {
            None => Request::new(Ask::Point, "First point"),
            Some(last) => Request::new(Ask::Point, "Next point")
                .option("close", "Close")
                .base(Some(*last)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Point(p) => {
                self.points.push(p);
                match (self.points.len(), self.entity) {
                    (1, _) => {}
                    (2, None) => {
                        let layer = cx.drafting.tables.current_layer;
                        let polyline = Polyline {
                            vertices: self.points.iter().map(|p| Vertex::at(*p)).collect(),
                            closed: false,
                            width: 0.0,
                            linetype_gen: false,
                            curve: None,
                        };
                        self.entity = cx.drafting.add(
                            cx.space,
                            Common::on(layer),
                            EntityKind::Polyline(polyline),
                        );
                    }
                    (_, Some(h)) => {
                        let space = cx.drafting.space_mut(cx.space).ok_or("no space")?;
                        space.modify(h, |e| {
                            if let EntityKind::Polyline(pl) = &mut e.kind {
                                pl.vertices.push(Vertex::at(p));
                            }
                        });
                    }
                    _ => return Err("lost the polyline".to_string()),
                }
                Ok(Step::Next)
            }
            Value::Option(id) if id == "close" => {
                let Some(h) = self.entity.filter(|_| self.points.len() >= 3) else {
                    return Err("A closed polyline needs three points.".to_string());
                };
                let space = cx.drafting.space_mut(cx.space).ok_or("no space")?;
                space.modify(h, |e| {
                    if let EntityKind::Polyline(pl) = &mut e.kind {
                        pl.closed = true;
                    }
                });
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            other => Err(format!("unexpected {other:?}")),
        }
    }
}

thread_local! {
    static PROBED: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

fn probed() -> Vec<Value> {
    PROBED.with(|p| p.borrow().clone())
}

/// Asks for a point, a second point, a distance, an angle, a number (3 by
/// default), a text, a choice and a selection, and keeps what it is given.
#[derive(Default)]
struct Probe {
    step: usize,
    first: Option<P2>,
}

impl Command for Probe {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            0 => Request::new(Ask::Point, "A"),
            1 => Request::new(Ask::Point, "B").base(self.first),
            2 => Request::new(Ask::Distance, "Length").base(self.first),
            3 => Request::new(Ask::Angle, "Angle").base(self.first),
            4 => Request::new(Ask::Number, "Count").default(Value::Number(3.0)),
            5 => Request::new(Ask::Text, "Name").option("list", "List"),
            6 => Request::new(Ask::Choice, "Side")
                .option("left", "Left")
                .option("light", "Light")
                .option("right", "Right"),
            _ => Request::new(Ask::Selection, "Entities").option("all", "All"),
        }
    }

    fn take(&mut self, value: Value, _cx: &mut Context<'_>) -> Result<Step, String> {
        if let (0, Value::Point(p)) = (self.step, &value) {
            self.first = Some(*p);
        }
        PROBED.with(|p| p.borrow_mut().push(value));
        self.step += 1;
        Ok(if self.step == 8 {
            Step::Done
        } else {
            Step::Next
        })
    }
}

fn make_polyline() -> Box<dyn Command> {
    Box::<TestPolyline>::default()
}

fn make_probe() -> Box<dyn Command> {
    Box::<Probe>::default()
}

/// A transparent setting: asks for a line type scale and sets it.
#[derive(Default)]
struct TestScale {
    done: bool,
}

impl Command for TestScale {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Number, "Line type scale").default(Value::Number(drafting.header.ltscale))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Number(n) if n > 0.0 && !self.done => {
                cx.drafting.header_mut().ltscale = n;
                self.done = true;
                Ok(Step::Done)
            }
            _ => Err("A scale is a positive number.".to_string()),
        }
    }
}

fn make_scale() -> Box<dyn Command> {
    Box::<TestScale>::default()
}

fn registry() -> Registry {
    let mut registry = Registry::new([
        CommandDef {
            id: "test_polyline",
            name: "Test Polyline",
            make: make_polyline,
            transparent: false,
        },
        CommandDef {
            id: "probe",
            name: "Probe",
            make: make_probe,
            transparent: false,
        },
        CommandDef {
            id: "test_scale",
            name: "Test Scale",
            make: make_scale,
            transparent: true,
        },
    ]);
    registry.add_alias("tp", "test_polyline").unwrap();
    registry
}

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn polyline_of(drafting: &Drafting) -> Polyline {
    let entity = drafting.model.iter().next().expect("a polyline");
    match &entity.kind {
        EntityKind::Polyline(p) => p.clone(),
        other => panic!("not a polyline: {other:?}"),
    }
}

fn points_of(drafting: &Drafting) -> Vec<P2> {
    polyline_of(drafting)
        .vertices
        .iter()
        .map(|v| v.at)
        .collect()
}

// --- Typed input ----------------------------------------------------------------

#[test]
fn typed_coordinates_are_read_in_every_form() {
    assert_eq!(parse_coord("10,5"), Some(Coord::Absolute([10.0, 5.0])));
    assert_eq!(
        parse_coord(" -2.5 , 1e1 "),
        Some(Coord::Absolute([-2.5, 10.0]))
    );
    assert_eq!(parse_coord("@3,-4"), Some(Coord::Relative([3.0, -4.0])));
    assert_eq!(parse_coord("@"), Some(Coord::Relative([0.0, 0.0])));
    assert_eq!(parse_coord("7"), Some(Coord::Bare(7.0)));
    match parse_coord("@10<90") {
        Some(Coord::Relative(p)) => assert!(close(p, [0.0, 10.0])),
        other => panic!("{other:?}"),
    }
    match parse_coord("2<180°") {
        Some(Coord::Absolute(p)) => assert!(close(p, [-2.0, 0.0])),
        other => panic!("{other:?}"),
    }
    for bad in [
        "", "x", "1,", ",2", "1,2,3", "@a,b", "1<", "inf", "nan", "1..2", "@1<x",
    ] {
        assert_eq!(parse_coord(bad), None, "{bad:?}");
    }
    assert_eq!(parse_number("-.5"), Some(-0.5));
    assert_eq!(parse_number("1e400"), None);
    assert_eq!(show_number(2.50001), "2.5");
    assert_eq!(show_number(-0.00001), "0");
    assert_eq!(show_number(10.0), "10");
}

#[test]
fn typed_points_follow_the_last_point_and_the_pointer() {
    let point = Request::new(Ask::Point, "Next point").base(Some([1.0, 1.0]));
    let last = Some([2.0, 3.0]);
    let read = |t: &str, cursor: Option<P2>| read_typed(t, &point, last, cursor);
    assert_eq!(read("10,5", None), Ok(Value::Point([10.0, 5.0])));
    assert_eq!(read("@1,1", None), Ok(Value::Point([3.0, 4.0])));
    assert_eq!(read("@", None), Ok(Value::Point([2.0, 3.0])));
    match read("@2<0", None) {
        Ok(Value::Point(p)) => assert!(close(p, [4.0, 3.0])),
        other => panic!("{other:?}"),
    }
    // Direct distance: from the base towards the pointer.
    match read("5", Some([1.0, 11.0])) {
        Ok(Value::Point(p)) => assert!(close(p, [1.0, 6.0])),
        other => panic!("{other:?}"),
    }
    assert!(read("5", None).is_err(), "no pointer, no direction");
    assert!(
        read("5", Some([1.0, 1.0])).is_err(),
        "the pointer on the base"
    );
    let no_base = Request::new(Ask::Point, "First point");
    assert!(read_typed("5", &no_base, None, Some([3.0, 3.0])).is_err());
    // Relative coordinates before any point start at the origin.
    assert_eq!(
        read_typed("@4,0", &no_base, None, None),
        Ok(Value::Point([4.0, 0.0]))
    );
    assert!(read("hello", None).is_err());
}

#[test]
fn options_are_typed_by_name_or_a_beginning_only_they_have() {
    let options = vec![
        CommandOption::new("left", "Left"),
        CommandOption::new("light", "Light"),
        CommandOption::new("right", "Right"),
    ];
    let id = |t: &str| match_option(t, &options).map(|o| o.map(|o| o.id.clone()));
    assert_eq!(id("right"), Ok(Some("right".to_string())));
    assert_eq!(id("RI"), Ok(Some("right".to_string())));
    assert_eq!(id("lig"), Ok(Some("light".to_string())));
    assert_eq!(id("Left"), Ok(Some("left".to_string())));
    assert_eq!(id("x"), Ok(None));
    assert_eq!(id(""), Ok(None));
    let ambiguous = id("l").unwrap_err();
    assert!(
        ambiguous.contains("Left") && ambiguous.contains("Light"),
        "{ambiguous}"
    );
}

// --- The command line -----------------------------------------------------------

#[test]
fn a_command_takes_every_kind_of_value_in_every_input_form() {
    PROBED.with(|p| p.borrow_mut().clear());
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());

    let r = line.input(&mut drafting, &model, text("probe"));
    assert_eq!(r.command.as_deref(), Some("probe"));
    assert_eq!(r.prompt.as_ref().unwrap().prompt, "A");
    assert_eq!(r.prompt.as_ref().unwrap().ask, Ask::Point);

    // A click.
    let r = line.input(&mut drafting, &model, Input::Point { at: [1.0, 1.0] });
    assert_eq!(r.prompt.as_ref().unwrap().base, Some([1.0, 1.0]));
    assert_eq!(line.last_point(), Some([1.0, 1.0]));
    // Direct distance towards the pointer.
    line.input(
        &mut drafting,
        &model,
        Input::Text {
            text: "4".to_string(),
            cursor: Some([1.0, 9.0]),
        },
    );
    // A distance typed as a point: measured from the base.
    line.input(&mut drafting, &model, text("@3,4"));
    // An angle by a click from the base.
    line.input(&mut drafting, &model, Input::Point { at: [1.0, 5.0] });
    // Enter takes the default.
    let r = line.input(&mut drafting, &model, Input::Enter);
    assert_eq!(r.prompt.as_ref().unwrap().prompt, "Name");
    // A text, then an option clicked in the prompt.
    line.input(&mut drafting, &model, text("Detail A"));
    let r = line.input(&mut drafting, &model, text("l"));
    assert!(
        r.message.unwrap().contains("Light"),
        "an ambiguous option is refused"
    );
    assert_eq!(r.prompt.unwrap().prompt, "Side", "the step stays");
    let r = line.input(
        &mut drafting,
        &model,
        Input::Option {
            id: "nope".to_string(),
        },
    );
    assert!(r.message.is_some());
    line.input(
        &mut drafting,
        &model,
        Input::Option {
            id: "right".to_string(),
        },
    );
    // A click where a selection is asked is refused; a selection is taken.
    let r = line.input(&mut drafting, &model, Input::Point { at: [0.0, 0.0] });
    assert!(r.message.is_some());
    let r = line.input(
        &mut drafting,
        &model,
        Input::Selection {
            handles: vec![Handle(0x2A)],
        },
    );
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.command, None);
    assert!(r.before.is_none(), "the probe drew nothing: no undo step");

    let got = probed();
    assert_eq!(got.len(), 8);
    assert_eq!(got[0], Value::Point([1.0, 1.0]));
    match &got[1] {
        Value::Point(p) => assert!(close(*p, [1.0, 5.0])),
        other => panic!("{other:?}"),
    }
    match &got[2] {
        // @3,4 from the last point (1,5) is (4,9), 8.544 from the base (1,1).
        Value::Distance(d) => assert!((d - 73f64.sqrt()).abs() < 1e-9, "{d}"),
        other => panic!("{other:?}"),
    }
    match &got[3] {
        Value::Angle(a) => assert!((a - std::f64::consts::FRAC_PI_2).abs() < 1e-12),
        other => panic!("{other:?}"),
    }
    assert_eq!(got[4], Value::Number(3.0));
    assert_eq!(got[5], Value::Text("Detail A".to_string()));
    assert_eq!(got[6], Value::Option("right".to_string()));
    assert_eq!(got[7], Value::Selection(vec![Handle(0x2A)]));
}

#[test]
fn typed_angles_numbers_and_options_answer_their_steps() {
    PROBED.with(|p| p.borrow_mut().clear());
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    for input in [
        "Probe", "0,0", "@10<0", "2.5", "30", "x", "7", "list", "ri", "all",
    ] {
        let r = line.input(&mut drafting, &model, text(input));
        // A number step refuses text and stays.
        assert_eq!(r.message.is_some(), input == "x", "{input}");
    }
    let got = probed();
    assert_eq!(got[2], Value::Distance(2.5));
    match &got[3] {
        Value::Angle(a) => assert!((a - 30f64.to_radians()).abs() < 1e-12),
        other => panic!("{other:?}"),
    }
    assert_eq!(got.len(), 8);
    assert_eq!(got[1], Value::Point([10.0, 0.0]));
    assert_eq!(got[4], Value::Number(7.0));
    assert_eq!(got[5], Value::Option("list".to_string()));
    assert_eq!(got[6], Value::Option("right".to_string()));
    assert_eq!(got[7], Value::Option("all".to_string()));
}

#[test]
fn back_takes_back_one_segment_and_the_command_ends_as_one_step() {
    let mut drafting = Drafting::new();
    let empty = drafting.clone();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());

    let r = line.input(&mut drafting, &model, text("TP"));
    assert_eq!(
        r.command.as_deref(),
        Some("test_polyline"),
        "an alias, in any case"
    );
    for p in ["0,0", "@10,0", "@0,10", "@-10,0"] {
        let r = line.input(&mut drafting, &model, text(p));
        assert_eq!(r.message, None, "{p}");
    }
    assert_eq!(points_of(&drafting).len(), 4);
    let handle = drafting.model.iter().next().unwrap().handle;

    // Back: one segment less, the same entity, the last point back.
    let r = line.input(&mut drafting, &model, Input::Back);
    assert_eq!(r.message, None);
    assert_eq!(
        points_of(&drafting),
        vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]
    );
    assert_eq!(drafting.model.iter().next().unwrap().handle, handle);
    assert_eq!(line.last_point(), Some([10.0, 10.0]));
    assert_eq!(r.prompt.unwrap().base, Some([10.0, 10.0]));

    // Back to the first point: no polyline left, the command still runs.
    line.input(&mut drafting, &model, Input::Back);
    line.input(&mut drafting, &model, Input::Back);
    assert_eq!(drafting.model.len(), 0);
    let r = line.input(&mut drafting, &model, Input::Back);
    assert_eq!(r.prompt.unwrap().prompt, "First point");
    assert_eq!(line.last_point(), None);
    // Back at the first step changes nothing.
    let r = line.input(&mut drafting, &model, Input::Back);
    assert_eq!(r.command.as_deref(), Some("test_polyline"));
    assert_eq!(drafting, empty);

    // Drawn again; Close too early is refused and changes nothing.
    line.input(&mut drafting, &model, text("0,0"));
    line.input(&mut drafting, &model, text("@5,0"));
    let r = line.input(&mut drafting, &model, text("c"));
    assert!(r.message.is_some());
    assert_eq!(points_of(&drafting).len(), 2);
    assert!(!polyline_of(&drafting).closed);
    line.input(&mut drafting, &model, text("@0,5"));
    let r = line.input(
        &mut drafting,
        &model,
        Input::Option {
            id: "close".to_string(),
        },
    );
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(polyline_of(&drafting).closed);
    // One undo step: the drawing as it was before the command.
    assert_eq!(r.before.as_ref(), Some(&empty));
    assert_eq!(drafting.model.len(), 1);
}

#[test]
fn esc_keeps_what_was_drawn_and_enter_repeats_the_last_command() {
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());

    // Nothing runs: Enter, Cancel, Back and Repeat do nothing.
    for input in [
        text(""),
        Input::Enter,
        Input::Cancel,
        Input::Back,
        Input::Repeat,
    ] {
        let r = line.input(&mut drafting, &model, input);
        assert_eq!(r.command, None);
        assert_eq!(r.ended, None);
    }
    let r = line.input(&mut drafting, &model, text("nothing"));
    assert!(r.message.is_some(), "an unknown command is refused");

    // Esc ends the command and keeps what it has drawn: one undo step.
    let empty = drafting.clone();
    line.input(&mut drafting, &model, text("test polyline"));
    line.input(&mut drafting, &model, text("1,1"));
    line.input(&mut drafting, &model, text("2,2"));
    line.input(&mut drafting, &model, text("3,1"));
    assert_eq!(drafting.model.len(), 1);
    let r = line.input(&mut drafting, &model, Input::Cancel);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    assert_eq!(r.command, None);
    assert_eq!(r.before.as_ref(), Some(&empty));
    assert_eq!(points_of(&drafting).len(), 3);
    assert_eq!(line.last_point(), Some([3.0, 1.0]));
    // Esc before anything was drawn: no undo step.
    line.input(&mut drafting, &model, text("tp"));
    let r = line.input(&mut drafting, &model, Input::Cancel);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    assert!(r.before.is_none());
    drafting = empty.clone();

    // Repeat starts it again; Enter ends it with what it drew.
    let r = line.input(&mut drafting, &model, Input::Repeat);
    assert_eq!(r.command.as_deref(), Some("test_polyline"));
    line.input(&mut drafting, &model, text("0,0"));
    line.input(&mut drafting, &model, text("@1,0"));
    let r = line.input(&mut drafting, &model, text(""));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some());
    assert_eq!(drafting.model.len(), 1);
    assert_eq!(line.last_command(), Some("test_polyline"));

    // Enter, or Space (empty text), at an empty prompt repeats it too.
    for again in [Input::Enter, text("")] {
        let r = line.input(&mut drafting, &model, again);
        assert_eq!(r.command.as_deref(), Some("test_polyline"));
        line.input(&mut drafting, &model, Input::Cancel);
    }

    // A command started while another runs ends that one, keeping what
    // it drew as its undo step.
    line.input(&mut drafting, &model, Input::Repeat);
    line.input(&mut drafting, &model, text("5,5"));
    line.input(&mut drafting, &model, text("6,6"));
    assert_eq!(drafting.model.len(), 2);
    let before = drafting.clone();
    let r = line.start("probe", &mut drafting, &model);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    assert_eq!(r.command.as_deref(), Some("probe"));
    assert!(r.before.is_some());
    assert_eq!(drafting.model.len(), 2);
    assert_eq!(drafting, before);

    // A paper space the drawing does not have is refused.
    let r = line.start("tp", &mut drafting, &SpaceId::Paper("S9".to_string()));
    assert!(r.message.is_some());
    assert_eq!(r.command, None);
}

// --- The registry and the JSON forms ---------------------------------------------

#[test]
fn commands_are_found_by_id_name_and_alias() {
    let mut registry = registry();
    assert_eq!(registry.find("PROBE").map(|d| d.id), Some("probe"));
    assert_eq!(
        registry.find("test polyline").map(|d| d.id),
        Some("test_polyline")
    );
    assert_eq!(registry.find(" tp ").map(|d| d.id), Some("test_polyline"));
    assert!(registry.find("").is_none());
    assert_eq!(registry.aliases_of("test_polyline"), vec!["tp"]);
    let ids: Vec<&str> = registry.complete("test_p").iter().map(|d| d.id).collect();
    assert_eq!(ids, vec!["test_polyline"]);
    assert_eq!(registry.complete("").len(), 3);
    assert!(
        registry.add_alias("probe", "test_polyline").is_err(),
        "another's id"
    );
    assert!(
        registry.add_alias("tp", "probe").is_err(),
        "another's alias"
    );
    assert!(registry.add_alias("p r", "probe").is_err());
    assert!(registry.add_alias("pr", "nothing").is_err());
    assert!(registry.add_alias("pr", "probe").is_ok());
    assert_eq!(registry.find("PR").map(|d| d.id), Some("probe"));
}

#[test]
fn the_standard_commands_and_aliases_are_consistent() {
    let mut ids: Vec<&str> = COMMANDS.iter().map(|d| d.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), COMMANDS.len(), "a command id twice");
    // The classic aliases: short (but for a classic command's whole
    // name, `ucsicon`, the constraint commands' classic four- and
    // six-letter ones, mitcad#4753, and Plot's `print`, mitcad#4756), one
    // word each, once each, none a command's id or name; each taken by the
    // standard registry.
    let mut aliases: Vec<&str> = ALIASES.iter().map(|(alias, _)| *alias).collect();
    aliases.sort_unstable();
    aliases.dedup();
    assert_eq!(aliases.len(), ALIASES.len(), "an alias twice");
    let long = [
        "ucsicon",
        "gcon",
        "dcon",
        "delcon",
        "cbar",
        "dcdisplay",
        "print",
    ];
    let mut registry = Registry::new(COMMANDS.iter().copied());
    for (alias, id) in ALIASES {
        assert!(alias.len() <= 3 || long.contains(alias), "{alias}");
        assert_eq!(*alias, alias.to_lowercase());
        registry.set_alias(alias, id).unwrap();
    }
    let standard = Registry::standard();
    assert_eq!(standard.defs().len(), COMMANDS.len());
    for (alias, id) in ALIASES {
        assert_eq!(standard.aliases_of(id), registry.aliases_of(id));
        // An alias starts its command once the command is there.
        if let Some(def) = COMMANDS.iter().find(|d| d.id == *id) {
            assert_eq!(standard.find(alias).map(|d| d.id), Some(def.id));
        } else {
            assert!(standard.find(alias).is_none(), "{alias}");
        }
    }
    // The ticket's examples are there.
    for (alias, id) in [
        ("l", "line"),
        ("pl", "polyline"),
        ("c", "circle"),
        ("a", "arc"),
        ("m", "move"),
        ("co", "copy"),
        ("ro", "rotate"),
        ("tr", "trim"),
        ("ex", "extend"),
        ("o", "offset"),
        ("f", "fillet"),
    ] {
        assert!(ALIASES.contains(&(alias, id)), "{alias}");
    }
}

#[test]
fn the_users_alias_file_adds_and_changes_aliases() {
    let mut registry = registry();
    let problems = registry.read_alias_file(
        "; my aliases\n\
         \n\
         PP, probe\n\
         tp, probe\n\
         # replaced: tp now starts the probe\n\
         line without comma\n\
         probe, test_polyline\n\
         two words, probe\n\
         ln, line\n",
    );
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].starts_with("Line 6 "), "{problems:?}");
    assert!(problems[1].starts_with("Line 7"), "a command's own name");
    assert!(problems[2].starts_with("Line 8"), "two words");
    assert_eq!(registry.find("pp").map(|d| d.id), Some("probe"));
    assert_eq!(registry.find("TP").map(|d| d.id), Some("probe"));
    assert_eq!(registry.aliases_of("test_polyline"), Vec::<&str>::new());
    // An alias of a command not there yet waits for it.
    assert!(registry.find("ln").is_none());
    // Written out and read again: the same aliases.
    let file = registry.alias_file();
    assert!(file.starts_with(';'));
    assert!(file.contains("pp, probe\n"), "{file}");
    let mut again = Registry::new(registry.defs().iter().copied());
    assert!(again.read_alias_file(&file).is_empty());
    assert_eq!(again.alias_file(), file);
}

#[test]
fn inputs_and_responses_have_their_json_forms() {
    let input: Input =
        serde_json::from_str(r#"{"input": "text", "text": "@10<45", "cursor": [1.0, 2.0]}"#)
            .unwrap();
    assert_eq!(
        input,
        Input::Text {
            text: "@10<45".to_string(),
            cursor: Some([1.0, 2.0])
        }
    );
    for (json, want) in [
        (r#"{"input": "enter"}"#, Input::Enter),
        (r#"{"input": "cancel"}"#, Input::Cancel),
        (r#"{"input": "back"}"#, Input::Back),
        (r#"{"input": "repeat"}"#, Input::Repeat),
        (
            r#"{"input": "point", "at": [1.0, 2.0]}"#,
            Input::Point { at: [1.0, 2.0] },
        ),
        (
            r#"{"input": "option", "id": "close"}"#,
            Input::Option {
                id: "close".to_string(),
            },
        ),
        (
            r#"{"input": "selection", "handles": ["2A"]}"#,
            Input::Selection {
                handles: vec![Handle(0x2A)],
            },
        ),
    ] {
        assert_eq!(serde_json::from_str::<Input>(json).unwrap(), want, "{json}");
    }

    let mut drafting = Drafting::new();
    let mut line = CommandLine::new(registry());
    let model = SpaceId::Model;
    line.input(&mut drafting, &model, text("probe"));
    line.input(&mut drafting, &model, text("0,0"));
    line.input(&mut drafting, &model, text("1,0"));
    line.input(&mut drafting, &model, text("1"));
    line.input(&mut drafting, &model, text("90"));
    let r = line.state(&drafting);
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "command": "probe",
            "prompt": {"ask": "number", "prompt": "Count", "default": "3"}
        })
    );
    line.input(&mut drafting, &model, Input::Enter);
    let json = serde_json::to_value(line.state(&drafting)).unwrap();
    assert_eq!(
        json["prompt"]["options"],
        serde_json::json!([{"id": "list", "name": "List"}])
    );
    let value = serde_json::to_value(Value::Point([1.0, 2.0])).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"kind": "point", "value": [1.0, 2.0]})
    );
}

#[test]
fn a_command_on_a_big_space_copies_no_entities() {
    // A hundred thousand lines: starting, Back and Cancel clone the drawing
    // by its chunks, and the finished command's undo step shares them.
    let mut drafting = Drafting::new();
    let layer = drafting.tables.current_layer;
    for i in 0..100_000 {
        let y = f64::from(i);
        drafting.add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Line(crate::entity::Line {
                start: [0.0, y],
                end: [10.0, y],
            }),
        );
    }
    let tokens = drafting.model.chunk_tokens();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    line.input(&mut drafting, &model, text("tp"));
    line.input(&mut drafting, &model, text("0,0"));
    line.input(&mut drafting, &model, text("5,5"));
    line.input(&mut drafting, &model, text("9,0"));
    line.input(&mut drafting, &model, Input::Back);
    let r = line.input(&mut drafting, &model, Input::Enter);
    let before = r.before.expect("an undo step");
    assert_eq!(before.model.chunk_tokens(), tokens);
    let after = drafting.model.chunk_tokens();
    // Only the last chunk, which took the polyline, differs.
    assert_eq!(after.len(), tokens.len());
    let changed = after.iter().zip(&tokens).filter(|(a, b)| a != b).count();
    assert_eq!(changed, 1);
}

// --- Esc, U, transparent commands, snap overrides, prefixes ------------------------

#[test]
fn u_takes_back_the_last_value_and_the_command_stays_one_undo_step() {
    let mut drafting = Drafting::new();
    let empty = drafting.clone();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    line.input(&mut drafting, &model, text("tp"));
    for p in ["0,0", "@10,0", "@0,10"] {
        line.input(&mut drafting, &model, text(p));
    }
    let r = line.input(&mut drafting, &model, text("U"));
    assert_eq!(r.message, None);
    assert_eq!(points_of(&drafting), vec![[0.0, 0.0], [10.0, 0.0]]);
    let r = line.input(&mut drafting, &model, text("undo"));
    assert_eq!(r.prompt.unwrap().prompt, "Next point");
    assert_eq!(drafting.model.len(), 0);
    line.input(&mut drafting, &model, text("@5,5"));
    let r = line.input(&mut drafting, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.before.as_ref(), Some(&empty), "one undo step");
    assert_eq!(points_of(&drafting), vec![[0.0, 0.0], [5.0, 5.0]]);

    // Where a text is asked, U is the text.
    PROBED.with(|p| p.borrow_mut().clear());
    line.input(&mut drafting, &model, text("probe"));
    for input in ["0,0", "1,0", "1", "0", "3", "u"] {
        line.input(&mut drafting, &model, text(input));
    }
    assert_eq!(probed().last(), Some(&Value::Text("u".to_string())));
}

#[test]
fn coordinates_are_typed_absolute_world_and_in_the_drawings_units() {
    let mut drafting = Drafting::new_in(
        crate::units::DrawingUnits {
            length_format: crate::units::LengthFormat::Architectural,
            ..crate::units::DrawingUnits::of(crate::units::Units::Inches)
        },
        Handle(1),
    );
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    // A user coordinate system moved to (100, 0) and turned a quarter.
    line.set_ucs(Ucs {
        origin: [100.0, 0.0],
        angle: std::f64::consts::FRAC_PI_2,
    });
    assert_eq!(line.ucs().origin, [100.0, 0.0]);
    line.input(&mut drafting, &model, text("tp"));
    // `#`: absolute in the user's system; `1'` is 12 inches.
    line.input(&mut drafting, &model, text("#1',0"));
    // `*`: the world's.
    line.input(&mut drafting, &model, text("*0,0"));
    // `@*`: relative, the world's axes.
    line.input(&mut drafting, &model, text("@*6\",0"));
    // `@`: relative, the user's axes (its x is the world's y).
    line.input(&mut drafting, &model, text("@2 1/2,0"));
    let points = points_of(&drafting);
    assert_eq!(points.len(), 4);
    assert!(close(points[0], [100.0, 12.0]), "{points:?}");
    assert!(close(points[1], [0.0, 0.0]));
    assert!(close(points[2], [6.0, 0.0]));
    assert!(close(points[3], [6.0, 2.5]));
    line.input(&mut drafting, &model, Input::Cancel);
    line.set_ucs(Ucs::WORLD);

    // Typed lengths of the drawing's: feet and inches.
    let units = *drafting.units();
    let tc = parse_coord_in("@1'6\"<90", &units).unwrap();
    assert!(!tc.world);
    match tc.coord {
        Coord::Relative(p) => assert!(close(p, [0.0, 18.0]), "{p:?}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        parse_coord_in("#*3,4", &units).map(|t| (t.coord, t.world)),
        Some((Coord::Absolute([3.0, 4.0]), true))
    );
    for bad in ["#@1,2", "##1,2", "**1,2", "#5", "*", "#"] {
        assert_eq!(parse_coord_in(bad, &units), None, "{bad:?}");
    }

    // A point step has no default; a distance typed in feet is in the
    // drawing's inches.
    let r = line.input(&mut drafting, &model, text("probe"));
    assert_eq!(r.prompt.unwrap().default, None);
    PROBED.with(|p| p.borrow_mut().clear());
    for input in ["0,0", "10,0", "2'", "45"] {
        line.input(&mut drafting, &model, text(input));
    }
    assert_eq!(probed()[2], Value::Distance(24.0));
}

#[test]
fn defaults_are_shown_in_the_drawings_formats() {
    let units = crate::units::DrawingUnits {
        length_format: crate::units::LengthFormat::Architectural,
        length_precision: 1,
        ..crate::units::DrawingUnits::of(crate::units::Units::Inches)
    };
    let mut drafting = Drafting::new_in(units, Handle(1));
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    drafting.header_mut().ltscale = 2.0;
    // A transparent command started alone shows its default.
    let r = line.input(&mut drafting, &model, text("test scale"));
    assert_eq!(r.prompt.as_ref().unwrap().default.as_deref(), Some("2"));
    assert_eq!(r.command.as_deref(), Some("test_scale"));
    line.input(&mut drafting, &model, Input::Cancel);
    // A length: Fillet's radius, typed once and offered again.
    let mut line = CommandLine::new(Registry::standard());
    for input in ["f", "r", "1'-6 1/2\""] {
        let r = line.input(&mut drafting, &model, text(input));
        assert!(r.message.is_none(), "{input:?} refused: {:?}", r.message);
    }
    let r = line.input(&mut drafting, &model, text("r"));
    let prompt = r.prompt.expect("the radius asked");
    assert_eq!(prompt.prompt, "Fillet radius");
    assert_eq!(prompt.default.as_deref(), Some("1'-6 1/2\""));
}

#[test]
fn a_transparent_command_runs_during_another_which_goes_on() {
    let mut drafting = Drafting::new();
    let empty = drafting.clone();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    line.input(&mut drafting, &model, text("tp"));
    line.input(&mut drafting, &model, text("0,0"));
    line.input(&mut drafting, &model, text("10,0"));

    // `'name` or the name of a transparent command.
    let r = line.input(&mut drafting, &model, text("'test_scale"));
    assert_eq!(r.command.as_deref(), Some("test_scale"));
    assert_eq!(r.outer.as_deref(), Some("test_polyline"));
    assert_eq!(r.prompt.unwrap().prompt, "Line type scale");
    let r = line.input(&mut drafting, &model, text("5"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.command.as_deref(), Some("test_polyline"), "it goes on");
    assert_eq!(r.outer, None);
    assert!(r.before.is_none(), "no undo step of its own");
    assert_eq!(r.prompt.unwrap().base, Some([10.0, 0.0]));
    assert_eq!(drafting.header.ltscale, 5.0);

    // Again by its name, then Esc ends it alone.
    line.input(&mut drafting, &model, text("Test Scale"));
    let r = line.input(&mut drafting, &model, Input::Cancel);
    assert_eq!(r.command.as_deref(), Some("test_polyline"));
    // A command that is not transparent cannot run during another.
    let r = line.input(&mut drafting, &model, text("'probe"));
    assert!(r.message.unwrap().contains("Probe"));
    assert_eq!(r.command.as_deref(), Some("test_polyline"));

    // U takes back the polyline's last point; the scale stays.
    line.input(&mut drafting, &model, text("@0,10"));
    line.input(&mut drafting, &model, text("u"));
    assert_eq!(points_of(&drafting), vec![[0.0, 0.0], [10.0, 0.0]]);
    assert_eq!(drafting.header.ltscale, 5.0);
    let r = line.input(&mut drafting, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    // One undo step for the polyline and the scale set during it.
    assert_eq!(r.before.as_ref(), Some(&empty));
    assert_eq!(line.last_command(), Some("test_polyline"));
}

#[test]
fn snap_overrides_and_point_modifiers_at_a_point_prompt() {
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    line.input(&mut drafting, &model, text("tp"));
    line.input(&mut drafting, &model, text("0,0"));

    // END for the next point only: the prompt carries it for the view.
    let r = line.input(&mut drafting, &model, text("end"));
    assert_eq!(r.message, None);
    assert_eq!(r.prompt.unwrap().snap, Some(SnapOverride::Endpoint));
    let r = line.input(&mut drafting, &model, Input::Point { at: [4.0, 0.0] });
    assert_eq!(r.prompt.unwrap().snap, None, "the next point only");

    // FROM: a base point, then an offset from it.
    let r = line.input(&mut drafting, &model, text("from"));
    assert_eq!(r.prompt.unwrap().prompt, "Base point of the offset");
    let r = line.input(&mut drafting, &model, Input::Point { at: [10.0, 10.0] });
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Offset from the base point");
    assert_eq!(prompt.base, Some([10.0, 10.0]));
    line.input(&mut drafting, &model, text("@2,3"));

    // M2P: the middle of two points; a snap for its first point.
    line.input(&mut drafting, &model, text("M2P"));
    let r = line.input(&mut drafting, &model, text("CEN"));
    assert_eq!(r.prompt.unwrap().snap, Some(SnapOverride::Center));
    line.input(&mut drafting, &model, text("0,20"));
    let r = line.input(&mut drafting, &model, text("u"));
    assert_eq!(r.prompt.unwrap().prompt, "First point of the middle");
    line.input(&mut drafting, &model, text("0,20"));
    line.input(&mut drafting, &model, text("20,20"));
    assert_eq!(
        points_of(&drafting),
        vec![[0.0, 0.0], [4.0, 0.0], [12.0, 13.0], [10.0, 20.0]]
    );
    // An option of the step comes before a snap of its name: `c` closes.
    let r = line.input(&mut drafting, &model, text("c"));
    assert_eq!(r.ended, Some(Ending::Finished));

    assert_eq!(
        SnapOverride::typed("Endpoint"),
        Some(SnapOverride::Endpoint)
    );
    assert_eq!(SnapOverride::typed("tt"), Some(SnapOverride::Tracking));
    assert_eq!(SnapOverride::typed("xyz"), None);
    assert_eq!(SnapOverride::Perpendicular.short_name(), "PER");
    assert_eq!(SnapOverride::all().count(), 16);
    // The origin (mitcad#5932).
    assert_eq!(SnapOverride::typed("ORI"), Some(SnapOverride::Origin));
    assert_eq!(SnapOverride::typed("origin"), Some(SnapOverride::Origin));
    assert_eq!(SnapOverride::Origin.short_name(), "ORI");
    assert_eq!(PointModifier::typed("mtp"), Some(PointModifier::MidBetween));
}

/// `TT` at a point prompt (mitcad#4738): each point given after it is a
/// temporary tracking point the prompt carries for the view, not the
/// command's; the command's next point drops them, and so do `U` and Esc.
#[test]
fn temporary_tracking_points_wait_for_the_next_point() {
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(registry());
    line.input(&mut drafting, &model, text("tp"));
    line.input(&mut drafting, &model, text("0,0"));

    let r = line.input(&mut drafting, &model, text("tt"));
    assert_eq!(r.prompt.unwrap().snap, Some(SnapOverride::Tracking));
    let r = line.input(&mut drafting, &model, Input::Point { at: [5.0, 5.0] });
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.tracking, vec![[5.0, 5.0]]);
    assert_eq!(prompt.snap, None);
    // A second one, typed.
    line.input(&mut drafting, &model, text("TT"));
    let r = line.input(&mut drafting, &model, text("8,1"));
    assert_eq!(r.prompt.unwrap().tracking, vec![[5.0, 5.0], [8.0, 1.0]]);
    assert!(drafting.model.is_empty(), "not the command's points");
    // The next point is the command's and drops them.
    let r = line.input(&mut drafting, &model, Input::Point { at: [5.0, 1.0] });
    assert!(r.prompt.unwrap().tracking.is_empty());
    assert_eq!(points_of(&drafting), vec![[0.0, 0.0], [5.0, 1.0]]);

    // `U` drops them too, and so does Esc.
    line.input(&mut drafting, &model, text("tt"));
    line.input(&mut drafting, &model, text("1,1"));
    let r = line.input(&mut drafting, &model, text("u"));
    assert!(r.prompt.unwrap().tracking.is_empty());
    line.input(&mut drafting, &model, text("tt"));
    line.input(&mut drafting, &model, text("1,1"));
    let r = line.input(&mut drafting, &model, Input::Cancel);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    line.input(&mut drafting, &model, text("tp"));
    let r = line.input(&mut drafting, &model, text("0,0"));
    assert!(r.prompt.unwrap().tracking.is_empty());
}
