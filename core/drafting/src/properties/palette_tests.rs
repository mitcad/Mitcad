// SPDX-License-Identifier: MIT
//! Tests of the Properties palette's rows of single kinds (mitcad#5217): a
//! text's, a hatch's, a dimension's, an attribute definition's, a table's
//! (mitcad#5316) and the plot styles' rows read and set, and a wipeout's
//! frame. A block reference's dynamic properties are tested with the
//! dynamic block of `dynamic/values_tests.rs`; selections, and the rows of
//! the other kinds, in `drafting_properties_5217_tests.rs` and
//! `drafting_properties_5316_tests.rs` of the api tests.

use super::*;
use crate::dimension::make;
use crate::entity::{Common, Hatch, Text, Wipeout};
use crate::handle::Handle;
use crate::kinds::{AttDef, TableCell, TableEntity};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn layer0(d: &Drafting) -> Handle {
    d.tables.layers.by_name("0").unwrap().handle
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = Common::on(layer0(d));
    d.add(&MODEL, common, kind).unwrap()
}

fn entity(d: &Drafting, h: Handle) -> Entity {
    (**d.model.get(h).unwrap()).clone()
}

fn find<'a>(rows: &'a [PaletteRow], key: &str) -> &'a PaletteRow {
    rows.iter().find(|r| r.key == key).expect(key)
}

fn shown(rows: &[PaletteRow], key: &str) -> String {
    find(rows, key).shown.clone()
}

fn text_kind(d: &Drafting, at: [f64; 2], height: f64) -> EntityKind {
    EntityKind::Text(Text {
        at,
        align_at: None,
        height,
        text: "Note".to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: d.tables.current_text_style,
        halign: 0,
        valign: 0,
        flags: 0,
    })
}

#[test]
fn a_text_s_style_justification_and_factors_are_read_and_set() {
    let mut d = Drafting::new();
    let units = DrawingUnits::default();
    let kind = text_kind(&d, [10.0, 5.0], 2.5);
    let h = add(&mut d, kind);
    let mut e = entity(&d, h);
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    assert_eq!(shown(&got, "justify"), "Left");
    assert_eq!(shown(&got, "width_factor"), "1");
    assert_eq!(shown(&got, "annotative"), "No");
    assert_eq!(find(&got, "justify").choices.len(), JUSTIFY.len());
    let style = shown(&got, "text_style");
    assert!(find(&got, "text_style").choices.contains(&style));

    set_row(&d, &MODEL, &mut e, "justify", "middle center", &units).unwrap();
    let EntityKind::Text(t) = &e.kind else {
        panic!("no text")
    };
    assert_eq!((t.halign, t.valign), (1, 2));
    assert_eq!(t.align_at, Some([10.0, 5.0]));
    set_row(&d, &MODEL, &mut e, "width_factor", "0.8", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "height", "4", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "annotative", "Yes", &units).unwrap();
    let EntityKind::Text(t) = &e.kind else {
        panic!("no text")
    };
    assert!(near(t.width_factor, 0.8) && near(t.height, 4.0));
    assert!(e.common.annotative.is_some());
    let refused = set_row(&d, &MODEL, &mut e, "text_style", "Nowhere", &units).unwrap_err();
    assert!(refused.contains("text style"), "{refused}");
    assert!(set_row(&d, &MODEL, &mut e, "width_factor", "0", &units).is_err());
    let refused = set_row(&d, &MODEL, &mut e, "pattern", "ANSI31", &units).unwrap_err();
    assert!(refused.contains("TEXT"), "{refused}");
}

#[test]
fn a_hatch_s_pattern_scale_angle_and_islands_are_read_and_set() {
    let mut d = Drafting::new();
    let units = DrawingUnits::default();
    let names = library::names();
    // The first named pattern of the library after SOLID and _USER.
    let pattern = names[2].clone();
    let mm = d.mm_per_unit(&MODEL);
    let lines = library::pattern_lines(&pattern, 0.0, 1.0, mm).unwrap();
    let h = add(
        &mut d,
        EntityKind::Hatch(Hatch {
            pattern: pattern.clone(),
            solid: false,
            associative: true,
            style: 0,
            pattern_type: 1,
            angle: 0.0,
            scale: 1.0,
            double: false,
            loops: Vec::new(),
            pattern_lines: lines,
            seeds: Vec::new(),
            gradient: None,
        }),
    );
    let mut e = entity(&d, h);
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    assert_eq!(shown(&got, "pattern"), pattern);
    assert!(find(&got, "pattern").choices.contains(&pattern));
    assert_eq!(shown(&got, "pattern_scale"), "1");
    assert_eq!(shown(&got, "islands"), "Normal");
    assert_eq!(shown(&got, "associative"), "Yes");
    assert!(got.iter().all(|r| r.key != "spacing"));

    set_row(&d, &MODEL, &mut e, "pattern_scale", "2", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "islands", "Outer", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "associative", "No", &units).unwrap();
    let EntityKind::Hatch(x) = &e.kind else {
        panic!("no hatch")
    };
    assert!(near(x.scale, 2.0));
    assert_eq!(x.style, 1);
    assert!(!x.associative);
    assert_eq!(
        x.pattern_lines,
        library::pattern_lines(&pattern, 0.0, 2.0, mm).unwrap(),
        "its lines are worked out again"
    );
    assert!(set_row(&d, &MODEL, &mut e, "associative", "Yes", &units).is_err());

    // A user-defined pattern: its spacing and double.
    set_row(&d, &MODEL, &mut e, "pattern", "_USER", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "spacing", "4", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "double", "Yes", &units).unwrap();
    let EntityKind::Hatch(x) = &e.kind else {
        panic!("no hatch")
    };
    assert_eq!(x.pattern_lines, library::user_lines(0.0, 4.0, true));
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "spacing"), units.show_length(4.0));
    assert_eq!(shown(&got, "double"), "Yes");
    assert!(got.iter().all(|r| r.key != "pattern_scale"));
}

#[test]
fn a_dimension_s_style_text_and_overrides_are_read_and_set() {
    let mut d = Drafting::new();
    let units = DrawingUnits::default();
    let style = d.tables.current_dim_style;
    let dim = make::linear([0.0, 0.0], [30.0, 40.0], [-10.0, 10.0], None, style);
    let h = add(&mut d, EntityKind::Dimension(Box::new(dim)));
    let mut e = entity(&d, h);
    let got = rows(&d, &e, &units, false);
    let measured = find(&got, "measurement");
    assert!(!measured.editable);
    match measured.value {
        Some(GeometryValue::Number(v)) => assert!(near(v, 50.0), "{v}"),
        _ => panic!("no measurement"),
    }
    assert_eq!(shown(&got, "text_override"), "");
    assert!(find(&got, "dim_text_height").editable);

    set_row(&d, &MODEL, &mut e, "dim_text_height", "5", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "dim_arrow_size", "3", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "dim_precision", "2", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "text_override", "<> typ.", &units).unwrap();
    let vars = DimVars::of_entity(&d, &e).unwrap();
    assert!(near(vars.text_height, 5.0) && near(vars.arrow_size, 3.0));
    assert_eq!(vars.decimals, 2);
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "text_override"), "<> typ.");
    assert_eq!(shown(&got, "dim_text_height"), units.show_length(5.0));
    assert!(set_row(&d, &MODEL, &mut e, "dim_precision", "12", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "dim_style", "Nowhere", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "measurement", "3", &units).is_err());
}

#[test]
fn an_attribute_definition_s_tag_prompt_and_default_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let EntityKind::Text(text) = text_kind(&d, [0.0, 0.0], 2.0) else {
        unreachable!()
    };
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        EntityKind::AttDef(Box::new(AttDef {
            text,
            tag: "TAG".to_string(),
            prompt: "Tag".to_string(),
            modes: 1,
            field_length: 0,
            lock_position: false,
        })),
    );
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "tag"), "TAG");
    assert_eq!(shown(&got, "invisible"), "Yes");
    set_row(&d, &MODEL, &mut e, "prompt", "Your tag", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "default", "X", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "invisible", "No", &units).unwrap();
    assert!(set_row(&d, &MODEL, &mut e, "tag", "TWO WORDS", &units).is_err());
    let EntityKind::AttDef(a) = &e.kind else {
        panic!("no definition")
    };
    assert_eq!(
        (a.prompt.as_str(), a.text.text.as_str(), a.modes),
        ("Your tag", "X", 0)
    );
}

#[test]
fn named_plot_styles_are_shown_offered_and_typed() {
    let names = HashMap::from([
        (Handle(0x30), "Thick".to_string()),
        (Handle(0x31), "Normal".to_string()),
    ]);
    assert_eq!(
        plot_style_choices(&names),
        ["ByLayer", "ByBlock", "Normal", "Thick"]
    );
    assert_eq!(
        plot_style_shown(&names, PlotStyleRef::Handle(Handle(0x30))),
        "Thick"
    );
    assert_eq!(plot_style_shown(&names, PlotStyleRef::ByBlock), "ByBlock");
    assert_eq!(
        parse_plot_style(&names, "thick").unwrap(),
        PlotStyleRef::Handle(Handle(0x30))
    );
    assert_eq!(
        parse_plot_style(&names, "ByLayer").unwrap(),
        PlotStyleRef::ByLayer
    );
    // Without a name of its own, Normal is the table's default.
    let none = HashMap::new();
    assert_eq!(plot_style_choices(&none), ["ByLayer", "ByBlock", "Normal"]);
    assert_eq!(
        parse_plot_style(&none, "Normal").unwrap(),
        PlotStyleRef::Default
    );
    assert!(parse_plot_style(&names, "Missing").is_err());
}

/// A row's number.
fn number(rows: &[PaletteRow], key: &str) -> f64 {
    match find(rows, key).value {
        Some(GeometryValue::Number(v)) => v,
        ref other => panic!("{key}: {other:?}"),
    }
}

/// A row's point.
fn point(rows: &[PaletteRow], key: &str) -> P2 {
    match find(rows, key).value {
        Some(GeometryValue::Point(p)) => p,
        ref other => panic!("{key}: {other:?}"),
    }
}

fn near_point(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn cell(text: &str) -> TableCell {
    TableCell {
        kind: 1,
        text: text.to_string(),
        span: [1, 1],
        merged: false,
        block: None,
        rotation: 0.0,
    }
}

#[test]
fn a_table_s_place_and_cell_texts_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        EntityKind::Table(Box::new(TableEntity {
            block: Some(Handle(0x48)),
            at: [0.0, 100.0],
            direction: [1.0, 0.0],
            style: Handle(0x49),
            row_heights: vec![9.0, 6.0, 6.0],
            column_widths: vec![30.0, 20.0],
            cells: ["Part", "Count", "Bolt", "4", "Nut", "8"]
                .into_iter()
                .map(cell)
                .collect(),
            extra: Vec::new(),
        })),
    );
    let got = rows(&d, &e, &units, false);
    assert_eq!(number(&got, "rows"), 3.0);
    assert_eq!(number(&got, "columns"), 2.0);
    assert!(!find(&got, "rows").editable && !find(&got, "columns").editable);
    assert!(near_point(point(&got, "at"), [0.0, 100.0]));
    let b3 = find(&got, "cell:5");
    assert_eq!(b3.label, "Cell B3");
    assert_eq!(b3.shown, "8");
    assert!(b3.editable);
    assert_eq!(find(&got, "cell:0").label, "Cell A1");

    set_row(&d, &MODEL, &mut e, "cell:5", "12", &units).unwrap();
    let EntityKind::Table(t) = &e.kind else {
        panic!("no table")
    };
    assert_eq!(t.cells[5].text, "12");
    assert_eq!(t.block, None, "drawn from its cells again");
    set_row(&d, &MODEL, &mut e, "at", "10,90", &units).unwrap();
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "cell:5"), "12");
    assert!(near_point(point(&got, "at"), [10.0, 90.0]));
    assert!(set_row(&d, &MODEL, &mut e, "cell:6", "x", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "rows", "4", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "table_style", "Nowhere", &units).is_err());
}

#[test]
fn a_wipeout_s_frame_follows_a_turn_a_stretch_and_a_grip() {
    let mut w = Wipeout::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]]);
    // A turn keeps the frame turned.
    let (s, c) = 0.5f64.sin_cos();
    w.map(&|p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c]);
    let frame = w.frame.expect("turned");
    assert!(near(frame.rotation(), 0.5));
    // A move keeps it as it was, moved.
    w.map(&|p| [p[0] + 3.0, p[1]]);
    let moved = w.frame.unwrap();
    assert!(near_point(moved.at, [frame.at[0] + 3.0, frame.at[1]]));
    // One corner moved out along the frame's side: the frame grows along
    // its own sides.
    let far = w.boundary[1];
    w.boundary[1] = [far[0] + 2.0 * c, far[1] + 2.0 * s];
    w.refit_frame();
    let grown = w.frame.unwrap();
    assert!(near(grown.rotation(), 0.5));
    assert!(near(grown.width(), 12.0));
    assert!(near_point(grown.at, moved.at));
}
