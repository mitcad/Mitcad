// SPDX-License-Identifier: MIT
//! Tests of the Properties palette's rows of every kind (mitcad#5217): a
//! text's, a hatch's, a dimension's and a block reference's own rows read
//! and set, a selection of one kind merged (none where its entities
//! differ), a mixed one without kind rows, transparencies typed, and a
//! hundred thousand entities merged without keeping their rows. A block
//! reference's dynamic properties are tested with the dynamic block of
//! `dynamic/values_tests.rs`. A spline's fit tolerance, a leader's, a
//! multileader's, a table's, an image's, a wipeout's and a viewport's
//! rows read and set (mitcad#5316); each set through
//! `drafting_set_properties` as one undo step is tested in
//! `drafting_properties_5316_tests.rs` of the api tests.

use std::collections::BTreeMap;

use super::*;
use crate::blocks::{InsertSpec, Originals};
use crate::dimension::make;
use crate::entity::{Circle, Common, Hatch, Leader, Line, Spline, Text, Wipeout};
use crate::handle::Handle;
use crate::kinds::{AttDef, Image, MLeader, MLeaderContent, TableCell, TableEntity, Viewport};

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

fn circle(r: f64) -> EntityKind {
    EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: r,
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
fn a_block_reference_s_name_and_attribute_values_are_read_and_set() {
    let mut d = Drafting::new();
    let units = DrawingUnits::default();
    let l = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    );
    let EntityKind::Text(mut text) = text_kind(&d, [0.0, 2.0], 2.0) else {
        unreachable!()
    };
    text.text = "A-1".to_string();
    let a = add(
        &mut d,
        EntityKind::AttDef(Box::new(AttDef {
            text,
            tag: "NUMBER".to_string(),
            prompt: "Number".to_string(),
            modes: 0,
            field_length: 0,
            lock_position: false,
        })),
    );
    let (block, _) = d
        .define_block(&MODEL, "Tag", [0.0, 0.0], &[l, a], Originals::Delete)
        .unwrap();
    let mut spec = InsertSpec::at(block, [50.0, 50.0]);
    spec.values = BTreeMap::from([("NUMBER".to_string(), "B-7".to_string())]);
    let common = d.new_common();
    let r = d.insert_block(&MODEL, common, &spec).unwrap();
    let mut e = entity(&d, r);
    let got = rows(&d, &e, &units, true);
    assert_eq!(shown(&got, "name"), "Tag");
    assert!(!find(&got, "name").editable);
    let attribute = find(&got, "attribute:NUMBER");
    assert_eq!(attribute.label, "NUMBER");
    assert_eq!(attribute.shown, "B-7");

    set_row(&d, &MODEL, &mut e, "attribute:number", "C-9", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "rotation", "90", &units).unwrap();
    let EntityKind::Insert(i) = &e.kind else {
        panic!("no reference")
    };
    assert_eq!(i.attributes[0].text, "C-9");
    assert!(near(i.rotation, std::f64::consts::FRAC_PI_2));
    assert!(set_row(&d, &MODEL, &mut e, "attribute:NOPE", "1", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "name", "Other", &units).is_err());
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
fn a_selection_of_one_kind_shares_its_rows_and_a_mixed_one_none() {
    let mut d = Drafting::new();
    let units = DrawingUnits::default();
    let a = add(&mut d, circle(5.0));
    let b = add(&mut d, circle(7.0));
    let l = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [1.0, 0.0],
        }),
    );
    let (ea, eb, el) = (entity(&d, a), entity(&d, b), entity(&d, l));
    let got = selection_rows(&d, [&ea, &eb], &units, false);
    let radius = find(&got, "radius");
    assert_eq!(radius.value, None, "the circles differ in their radius");
    assert_eq!(radius.shown, "");
    assert!(radius.editable);
    let origin = format!("{0},{0}", units.show_length(0.0));
    assert_eq!(shown(&got, "center"), origin);
    assert!(selection_rows(&d, [&ea, &el], &units, false).is_empty());
}

#[test]
fn transparencies_are_shown_and_typed_as_percents() {
    assert_eq!(transparency_shown(Transparency::ByLayer), "ByLayer");
    assert_eq!(transparency_shown(Transparency::Alpha(255)), "0");
    assert_eq!(
        parse_transparency("byblock").unwrap(),
        Transparency::ByBlock
    );
    let t = parse_transparency("40").unwrap();
    assert_eq!(transparency_shown(t), "40");
    assert!(parse_transparency("95").is_err());
    assert!(parse_transparency("half").is_err());
    assert_eq!(parse_color("red").unwrap(), Color::Index(1));
    assert_eq!(parse_color("Color 30").unwrap(), Color::Index(30));
    assert_eq!(parse_color("#ff8000").unwrap(), Color::Rgb([255, 128, 0]));
    assert_eq!(column_letters(0), "A");
    assert_eq!(column_letters(27), "AB");
}

#[test]
fn a_hundred_thousand_entities_merge_without_their_rows() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let layer = layer0(&d);
    let entities: Vec<Entity> = (0..100_000u32)
        .map(|i| {
            Entity::new(
                Handle(0x1000 + u64::from(i)),
                Common::on(layer),
                circle(if i % 2 == 0 { 1.0 } else { 2.0 }),
            )
        })
        .collect();
    let got = selection_rows(&d, entities.iter(), &units, false);
    assert_eq!(find(&got, "radius").value, None);
    let origin = format!("{0},{0}", units.show_length(0.0));
    assert_eq!(shown(&got, "center"), origin);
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

/// A spline through four fit points, its control points fitted to them.
/// A spline through 21 points of a wave: a tolerance lets it take fewer
/// control points (as `spline_edit`'s tolerance test has it; four points
/// keep every control point at any tolerance).
fn fitted_spline() -> Spline {
    let fit = (0..=20)
        .map(|i| {
            let x = f64::from(i);
            [x, (x / 3.0).sin() * 4.0 + 0.05 * (x * 7.0).sin()]
        })
        .collect();
    let mut s = Spline {
        fit,
        ..Default::default()
    };
    crate::spline_edit::refit(&mut s).unwrap();
    s
}

#[test]
fn a_spline_s_fit_tolerance_is_read_and_set_refitting_it() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let spline = fitted_spline();
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        EntityKind::Spline(spline.clone()),
    );
    let got = rows(&d, &e, &units, false);
    let row = find(&got, "fit_tolerance");
    assert_eq!(row.label, "Fit Tolerance");
    assert!(row.editable);
    assert_eq!(row.shown, units.show_length(0.0));
    assert_eq!(number(&got, "fit_points"), 21.0);
    assert!(!find(&got, "degree").editable);

    set_row(&d, &MODEL, &mut e, "fit_tolerance", "0.2", &units).unwrap();
    let EntityKind::Spline(s) = &e.kind else {
        panic!("no spline")
    };
    assert!(near(s.fit_tolerance, 0.2));
    let refitted =
        crate::spline_edit::apply(&spline, &crate::spline_edit::SplineEdit::Tolerance(0.2))
            .unwrap();
    assert_eq!(*s, refitted, "refitted as Edit Spline's Tolerance does");
    assert_ne!(s.control, spline.control, "it passes off its fit points");
    assert_eq!(s.fit, spline.fit);
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "fit_tolerance"), units.show_length(0.2));
    assert!(set_row(&d, &MODEL, &mut e, "fit_tolerance", "-1", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "fit_tolerance", "much", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "degree", "2", &units).is_err());

    // A spline of control points alone has no fit tolerance.
    let mut bare = spline;
    bare.fit.clear();
    let mut e = Entity::new(
        Handle(0x201),
        Common::on(layer0(&d)),
        EntityKind::Spline(bare),
    );
    let got = rows(&d, &e, &units, false);
    assert!(got.iter().all(|r| r.key != "fit_tolerance"));
    assert!(set_row(&d, &MODEL, &mut e, "fit_tolerance", "0.2", &units).is_err());
}

#[test]
fn a_leader_s_style_arrow_and_path_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let style = d.tables.current_dim_style;
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        EntityKind::Leader(Leader {
            vertices: vec![[0.0, 0.0], [5.0, 5.0], [10.0, 5.0]],
            arrow: true,
            spline: false,
            style,
            annotation: None,
            hookline: false,
            extra: Vec::new(),
        }),
    );
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    let name = d.tables.dim_styles.get(style).unwrap().name().to_string();
    assert_eq!(shown(&got, "dim_style"), name);
    assert!(find(&got, "dim_style").choices.contains(&name));
    assert_eq!(shown(&got, "arrow"), "Yes");
    assert_eq!(shown(&got, "path"), "Straight");
    assert_eq!(find(&got, "path").choices, ["Straight", "Spline"]);
    assert_eq!(shown(&got, "hookline"), "No");
    assert_eq!(number(&got, "vertices"), 3.0);

    set_row(&d, &MODEL, &mut e, "arrow", "No", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "path", "spline", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "dim_style", &name, &units).unwrap();
    let EntityKind::Leader(l) = &e.kind else {
        panic!("no leader")
    };
    assert!(!l.arrow && l.spline);
    assert_eq!(l.style, style);
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "arrow"), "No");
    assert_eq!(shown(&got, "path"), "Spline");
    assert!(set_row(&d, &MODEL, &mut e, "path", "Curly", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "dim_style", "Nowhere", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "hookline", "Yes", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "vertices", "4", &units).is_err());
}

#[test]
fn a_multileader_s_type_arrowhead_landing_and_scale_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        EntityKind::MLeader(Box::new(MLeader {
            style: Handle(0x47),
            leader_type: 1,
            landing: true,
            dogleg: true,
            arrow: None,
            arrow_size: 2.5,
            landing_gap: 1.0,
            scale: 1.0,
            content: MLeaderContent::Nothing,
            leaders: Vec::new(),
            extra: Vec::new(),
        })),
    );
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    assert_eq!(shown(&got, "leader_type"), "Straight");
    assert_eq!(find(&got, "leader_type").choices, LEADER_TYPE);
    assert_eq!(shown(&got, "arrowhead"), CLOSED_FILLED);
    assert_eq!(find(&got, "arrowhead").choices[0], CLOSED_FILLED);
    assert_eq!(shown(&got, "arrow_size"), units.show_length(2.5));
    assert_eq!(shown(&got, "landing"), "Yes");
    assert_eq!(shown(&got, "dogleg"), "Yes");
    assert_eq!(shown(&got, "landing_gap"), units.show_length(1.0));
    assert_eq!(number(&got, "mleader_scale"), 1.0);

    set_row(&d, &MODEL, &mut e, "leader_type", "Spline", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "arrow_size", "4", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "landing", "No", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "dogleg", "No", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "landing_gap", "0", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "mleader_scale", "2", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "arrowhead", "closed filled", &units).unwrap();
    let EntityKind::MLeader(m) = &e.kind else {
        panic!("no multileader")
    };
    assert_eq!(m.leader_type, 2);
    assert!(near(m.arrow_size, 4.0) && near(m.landing_gap, 0.0) && near(m.scale, 2.0));
    assert!(!m.landing && !m.dogleg);
    assert_eq!(m.arrow, None);
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "leader_type"), "Spline");
    assert_eq!(number(&got, "mleader_scale"), 2.0);
    assert!(set_row(&d, &MODEL, &mut e, "leader_type", "Wavy", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "arrow_size", "0", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "landing_gap", "-1", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "mleader_scale", "0", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "arrowhead", "_Nowhere", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "mleader_style", "Nowhere", &units).is_err());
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

fn image(clip: Vec<P2>) -> EntityKind {
    EntityKind::Image(Box::new(Image {
        at: [0.0, 0.0],
        u: [0.1, 0.0],
        v: [0.0, 0.1],
        size: [640.0, 480.0],
        definition: Handle(0x44),
        reactor: Handle(0x45),
        display: 7,
        clipping: !clip.is_empty(),
        brightness: 50,
        contrast: 50,
        fade: 0,
        clip_type: 1,
        clip,
        clip_inverted: false,
    }))
}

#[test]
fn an_image_s_place_size_adjustments_and_clip_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        image(vec![[-0.5, -0.5], [319.5, 239.5]]),
    );
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    assert!(near(number(&got, "width"), 64.0));
    assert!(near(number(&got, "height"), 48.0));
    assert!(!find(&got, "height").editable);
    assert!(near(number(&got, "rotation"), 0.0));
    assert_eq!(number(&got, "fade"), 0.0);
    assert_eq!(number(&got, "brightness"), 50.0);
    assert_eq!(shown(&got, "clipped"), "Yes");
    assert!(find(&got, "clipped").editable);
    assert_eq!(find(&got, "clipped").choices, ["Yes", "No"]);

    set_row(&d, &MODEL, &mut e, "width", "128", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "rotation", "90", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "at", "5,6", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "fade", "30", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "brightness", "70", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "contrast", "40", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "clipped", "No", &units).unwrap();
    let EntityKind::Image(x) = &e.kind else {
        panic!("no image")
    };
    assert!(near_point(x.u, [0.0, 0.2]), "{:?}", x.u);
    assert!(x.v[0] < 0.0 && near(x.v[0], -0.2));
    assert_eq!(x.at, [5.0, 6.0]);
    assert_eq!((x.fade, x.brightness, x.contrast), (30, 70, 40));
    assert!(!x.clipping);
    let got = rows(&d, &e, &units, false);
    assert!(near(number(&got, "width"), 128.0));
    assert!(near(number(&got, "height"), 96.0));
    assert!(near(number(&got, "rotation"), std::f64::consts::FRAC_PI_2));
    assert!(set_row(&d, &MODEL, &mut e, "fade", "120", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "width", "0", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "height", "20", &units).is_err());

    // Without a clip boundary, Show Clipped is shown only.
    let mut e = Entity::new(Handle(0x201), Common::on(layer0(&d)), image(Vec::new()));
    let got = rows(&d, &e, &units, false);
    assert!(!find(&got, "clipped").editable);
    let refused = set_row(&d, &MODEL, &mut e, "clipped", "Yes", &units).unwrap_err();
    assert!(refused.contains("clip"), "{refused}");
}

fn wipeout() -> Entity {
    Entity::new(
        Handle(0x200),
        Common::on(layer0(&Drafting::new())),
        EntityKind::Wipeout(Wipeout::new(vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 5.0],
            [0.0, 5.0],
        ])),
    )
}

fn wipeout_of(e: &Entity) -> &Wipeout {
    match &e.kind {
        EntityKind::Wipeout(w) => w,
        other => panic!("no wipeout: {other:?}"),
    }
}

#[test]
fn a_wipeout_s_place_turn_scale_and_clip_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let mut e = wipeout();
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    assert!(near_point(point(&got, "at"), [0.0, 0.0]));
    assert_eq!(find(&got, "at").label, "Position");
    assert!(near(number(&got, "rotation"), 0.0));
    assert!(near(number(&got, "scale"), 10.0));
    assert_eq!(shown(&got, "clipped"), "Yes");
    assert_eq!(find(&got, "clipped").choices, ["Yes", "No"]);
    assert_eq!(number(&got, "vertices"), 4.0);
    assert!(
        ["at", "rotation", "scale", "clipped"]
            .iter()
            .all(|k| find(&got, k).editable)
    );

    // Turned a quarter about its corner: the boundary with it, the frame
    // kept turned.
    set_row(&d, &MODEL, &mut e, "rotation", "90", &units).unwrap();
    let w = wipeout_of(&e);
    let expected = [[0.0, 0.0], [0.0, 10.0], [-5.0, 10.0], [-5.0, 0.0]];
    for (p, q) in w.boundary.iter().zip(expected) {
        assert!(
            (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9,
            "{p:?}"
        );
    }
    assert!(w.frame.is_some(), "a turned frame is kept");
    let got = rows(&d, &e, &units, false);
    assert!(near(number(&got, "rotation"), std::f64::consts::FRAC_PI_2));
    assert!(near(number(&got, "scale"), 10.0));

    // Scaled about its corner, then moved.
    set_row(&d, &MODEL, &mut e, "scale", "20", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "at", "5,5", &units).unwrap();
    let w = wipeout_of(&e);
    let expected = [[5.0, 5.0], [5.0, 25.0], [-5.0, 25.0], [-5.0, 5.0]];
    for (p, q) in w.boundary.iter().zip(expected) {
        assert!(
            (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9,
            "{p:?}"
        );
    }
    let got = rows(&d, &e, &units, false);
    assert!(near_point(point(&got, "at"), [5.0, 5.0]));
    assert!(near(number(&got, "scale"), 20.0));

    // Turned back, its frame is its boundary's box again.
    set_row(&d, &MODEL, &mut e, "rotation", "0", &units).unwrap();
    let w = wipeout_of(&e);
    assert_eq!(w.frame, None, "{w:?}");
    let got = rows(&d, &e, &units, false);
    assert!(near_point(point(&got, "at"), [5.0, 5.0]));
    assert!(near(number(&got, "rotation"), 0.0));

    // Clip off: it hides its whole frame.
    set_row(&d, &MODEL, &mut e, "clipped", "No", &units).unwrap();
    let w = wipeout_of(&e);
    assert!(!w.clipping);
    assert_eq!(w.hidden(), w.frame().corners().to_vec());
    assert_eq!(shown(&rows(&d, &e, &units, false), "clipped"), "No");
    assert!(set_row(&d, &MODEL, &mut e, "scale", "0", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "rotation", "much", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "clipped", "Maybe", &units).is_err());
    assert!(set_row(&d, &MODEL, &mut e, "vertices", "5", &units).is_err());
}

#[test]
fn a_wipeout_s_turned_frame_and_clip_are_written_to_dxf_and_read_back() {
    let mut d = Drafting::new();
    let units = DrawingUnits::default();
    let mut e = wipeout();
    set_row(&d, &MODEL, &mut e, "rotation", "30", &units).unwrap();
    set_row(&d, &MODEL, &mut e, "clipped", "No", &units).unwrap();
    let was = wipeout_of(&e).clone();
    let common = d.new_common();
    let h = d.add(&MODEL, common, e.kind.clone()).unwrap();
    let bytes = crate::dxf::write_bytes(&d, &crate::dxf::WriteOptions::default());
    let back = crate::dxf::read(&bytes).unwrap();
    let read = back.drafting.model.get(h).unwrap();
    let w = wipeout_of(read);
    assert!(!w.clipping, "its clip flag is kept");
    let (a, b) = (w.frame(), was.frame());
    assert!(near_point(a.at, b.at) && near_point(a.u, b.u) && near_point(a.v, b.v));
    assert_eq!(w.boundary.len(), was.boundary.len());
    for (p, q) in w.boundary.iter().zip(&was.boundary) {
        assert!(
            (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9,
            "{p:?}"
        );
    }
    let got = rows(&back.drafting, read, &units, false);
    assert!(near(number(&got, "rotation"), 30f64.to_radians()));
    assert_eq!(shown(&got, "clipped"), "No");

    // One of its box, clipped, is read back as it was.
    let mut d = Drafting::new();
    let plain = wipeout().kind;
    let common = d.new_common();
    let h = d.add(&MODEL, common, plain.clone()).unwrap();
    let bytes = crate::dxf::write_bytes(&d, &crate::dxf::WriteOptions::default());
    let back = crate::dxf::read(&bytes).unwrap();
    let w = wipeout_of(back.drafting.model.get(h).unwrap());
    assert!(w.clipping);
    assert_eq!(w.frame, None);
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

#[test]
fn a_viewport_s_size_scale_and_lock_are_read_and_set() {
    let d = Drafting::new();
    let units = DrawingUnits::default();
    let paper = SpaceId::Paper("Sheet 1".to_string());
    let mut e = Entity::new(
        Handle(0x200),
        Common::on(layer0(&d)),
        EntityKind::Viewport(Box::new(Viewport {
            center: [148.5, 105.0],
            width: 250.0,
            height: 180.0,
            id: 2,
            status: 1,
            view_center: [50.0, 40.0],
            view_height: 360.0,
            twist: 0.0,
            view_direction: [0.0, 0.0, 1.0],
            view_target: [0.0, 0.0, 0.0],
            flags: 0,
            frozen_layers: vec![Handle(0x4A)],
            clip: None,
            extra: Vec::new(),
        })),
    );
    let mut got = rows(&d, &e, &units, false);
    add_choices(&d, &mut got);
    assert!(near_point(point(&got, "center"), [148.5, 105.0]));
    assert!(near(number(&got, "width"), 250.0));
    assert!(near(number(&got, "height"), 180.0));
    assert!(near(number(&got, "custom_scale"), 0.5));
    assert_eq!(shown(&got, "display_locked"), "No");
    assert_eq!(find(&got, "display_locked").choices, ["Yes", "No"]);
    assert_eq!(number(&got, "frozen_layers"), 1.0);
    assert!(!find(&got, "frozen_layers").editable);

    set_row(&d, &paper, &mut e, "custom_scale", "1", &units).unwrap();
    set_row(&d, &paper, &mut e, "center", "150,100", &units).unwrap();
    set_row(&d, &paper, &mut e, "width", "200", &units).unwrap();
    // Its height set, its scale kept.
    set_row(&d, &paper, &mut e, "height", "90", &units).unwrap();
    let EntityKind::Viewport(v) = &e.kind else {
        panic!("no viewport")
    };
    assert_eq!(v.center, [150.0, 100.0]);
    assert!(near(v.width, 200.0) && near(v.height, 90.0) && near(v.view_height, 90.0));
    set_row(&d, &paper, &mut e, "display_locked", "Yes", &units).unwrap();
    let got = rows(&d, &e, &units, false);
    assert_eq!(shown(&got, "display_locked"), "Yes");
    assert!(near(number(&got, "custom_scale"), 1.0));
    let refused = set_row(&d, &paper, &mut e, "custom_scale", "2", &units).unwrap_err();
    assert!(refused.contains("locked"), "{refused}");
    set_row(&d, &paper, &mut e, "display_locked", "No", &units).unwrap();
    set_row(&d, &paper, &mut e, "custom_scale", "2", &units).unwrap();
    let EntityKind::Viewport(v) = &e.kind else {
        panic!("no viewport")
    };
    assert!(near(v.view_height, 45.0));
    assert_eq!(v.flags & VIEWPORT_LOCKED, 0);
    assert!(set_row(&d, &paper, &mut e, "frozen_layers", "0", &units).is_err());
    assert!(set_row(&d, &paper, &mut e, "width", "-3", &units).is_err());
}
