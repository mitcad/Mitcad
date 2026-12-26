// SPDX-License-Identifier: MIT
//! Tests of Quick Select and Select Similar (mitcad#5216): each operator
//! and way of applying, types and properties, entities on layers off,
//! frozen or locked left out, Select Similar with each property compared,
//! and the chunks' summaries against a walk of every entity.

use super::similar::{Compare, select_similar};
use super::*;
use crate::blocks::{InsertSpec, Originals};
use crate::entity::{Circle, Common, Line, PlotStyleRef, Text};
use crate::header::Measurement;
use crate::layers::LayerEdit;
use crate::select::Selection;
use crate::store::Store;

const MODEL: SpaceId = SpaceId::Model;

fn layer(d: &mut Drafting, name: &str, edit: LayerEdit) -> Handle {
    let Drafting { tables, seed, .. } = d;
    let tables = std::sync::Arc::make_mut(tables);
    let h = tables.add_layer(seed, name).unwrap();
    tables.edit_layer(h, &edit).unwrap();
    h
}

fn layer0(d: &Drafting) -> Handle {
    d.tables.layers.by_name("0").unwrap().handle
}

fn circle_with(d: &mut Drafting, common: Common, center: P2, radius: f64) -> Handle {
    d.add(
        &MODEL,
        common,
        EntityKind::Circle(Circle { center, radius }),
    )
    .unwrap()
}

fn circle(d: &mut Drafting, layer: Handle, center: P2, radius: f64) -> Handle {
    circle_with(d, Common::on(layer), center, radius)
}

fn line_with(d: &mut Drafting, common: Common, a: P2, b: P2) -> Handle {
    d.add(&MODEL, common, EntityKind::Line(Line { start: a, end: b }))
        .unwrap()
}

fn text(d: &mut Drafting, layer: Handle, style: Handle, at: P2, height: f64, s: &str) -> Handle {
    d.add(
        &MODEL,
        Common::on(layer),
        EntityKind::Text(Text {
            at,
            align_at: None,
            height,
            text: s.to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style,
            halign: 0,
            valign: 0,
            flags: 0,
        }),
    )
    .unwrap()
}

/// A block of one circle at `at`, its original removed.
fn block(d: &mut Drafting, name: &str, at: P2) -> Handle {
    let l0 = layer0(d);
    let c = circle(d, l0, at, 1.0);
    let (h, _) = d
        .define_block(&MODEL, name, at, &[c], Originals::Delete)
        .unwrap();
    h
}

fn insert(d: &mut Drafting, layer: Handle, block: Handle, at: P2) -> Handle {
    d.insert_block(&MODEL, Common::on(layer), &InsertSpec::at(block, at))
        .unwrap()
}

fn filter(kind: Option<&str>, property: &str, operator: Operator, value: &str) -> Filter {
    Filter {
        kind: kind.map(str::to_string),
        property: Some(property.to_string()),
        operator,
        value: value.to_string(),
        ..Filter::default()
    }
}

fn find(d: &Drafting, f: &Filter) -> Vec<Handle> {
    quick_select(d, &MODEL, f, &[]).unwrap()
}

/// Circles of radius 1, 2 and 3 on layer Holes, a circle of radius 2 and
/// a line on layer 0.
struct Plan {
    d: Drafting,
    r1: Handle,
    r2: Handle,
    r3: Handle,
    other_r2: Handle,
    line: Handle,
}

fn plan() -> Plan {
    let mut d = Drafting::new();
    let holes = layer(&mut d, "Holes", LayerEdit::default());
    let l0 = layer0(&d);
    let r1 = circle(&mut d, holes, [0.0, 0.0], 1.0);
    let r2 = circle(&mut d, holes, [10.0, 0.0], 2.0);
    let r3 = circle(&mut d, holes, [20.0, 0.0], 3.0);
    let other_r2 = circle(&mut d, l0, [30.0, 0.0], 2.0);
    let line = line_with(&mut d, Common::on(l0), [0.0, 10.0], [30.0, 10.0]);
    Plan {
        d,
        r1,
        r2,
        r3,
        other_r2,
        line,
    }
}

#[test]
fn each_operator_compares_a_number() {
    let p = plan();
    let radius = |op, v| find(&p.d, &filter(Some("CIRCLE"), "radius", op, v));
    assert_eq!(radius(Operator::Equals, "2"), vec![p.r2, p.other_r2]);
    assert_eq!(radius(Operator::NotEqual, "2"), vec![p.r1, p.r3]);
    assert_eq!(
        radius(Operator::GreaterThan, "1"),
        vec![p.r2, p.r3, p.other_r2]
    );
    assert_eq!(radius(Operator::LessThan, "2"), vec![p.r1]);
    assert_eq!(
        radius(Operator::SelectAll, ""),
        vec![p.r1, p.r2, p.r3, p.other_r2]
    );
    // A value equal within a millionth of its size is equal.
    assert_eq!(
        radius(Operator::Equals, "2.0000000001"),
        vec![p.r2, p.other_r2]
    );
    // Greater Than leaves out what equals the value.
    assert_eq!(radius(Operator::GreaterThan, "3"), Vec::<Handle>::new());
    // A diameter is the type's own value too.
    let diameter = find(
        &p.d,
        &filter(Some("circle"), "diameter", Operator::Equals, "6"),
    );
    assert_eq!(diameter, vec![p.r3]);
}

#[test]
fn wildcard_matches_names_in_any_case() {
    let mut p = plan();
    let walls = layer(&mut p.d, "Walls-Outer", LayerEdit::default());
    let w = circle(&mut p.d, walls, [40.0, 0.0], 1.0);
    let by = |op, v| find(&p.d, &filter(None, "layer", op, v));
    assert_eq!(by(Operator::Wildcard, "wall*"), vec![w]);
    assert_eq!(by(Operator::Wildcard, "h?les"), vec![p.r1, p.r2, p.r3]);
    // Several patterns, separated by commas.
    assert_eq!(
        by(Operator::Wildcard, "holes, walls-*"),
        vec![p.r1, p.r2, p.r3, w]
    );
    assert_eq!(by(Operator::Equals, "HOLES"), vec![p.r1, p.r2, p.r3]);
    assert_eq!(by(Operator::NotEqual, "holes"), vec![p.other_r2, p.line, w]);
    // A name compares by equality and patterns only.
    let refused = quick_select(
        &p.d,
        &MODEL,
        &filter(None, "layer", Operator::GreaterThan, "a"),
        &[],
    )
    .unwrap_err();
    assert!(refused.contains("Greater Than"), "{refused}");
}

#[test]
fn every_type_or_one() {
    let p = plan();
    // No type: every entity meets the layer condition.
    let on0 = find(&p.d, &filter(None, "layer", Operator::Equals, "0"));
    assert_eq!(on0, vec![p.other_r2, p.line]);
    let lines = find(&p.d, &filter(Some("LINE"), "layer", Operator::Equals, "0"));
    assert_eq!(lines, vec![p.line]);
    // `multiple` is every type, as no type.
    let multiple = find(
        &p.d,
        &filter(Some("multiple"), "layer", Operator::Equals, "0"),
    );
    assert_eq!(multiple, on0);
    // No property: every entity of the type.
    let all_circles = Filter {
        kind: Some("CIRCLE".to_string()),
        ..Filter::default()
    };
    assert_eq!(find(&p.d, &all_circles).len(), 4);
    assert_eq!(types_present(&p.d, &MODEL, None), vec!["LINE", "CIRCLE"]);
    assert_eq!(types_present(&p.d, &MODEL, Some(&[p.line])), vec!["LINE"]);
    assert_eq!(type_name("INSERT"), "Block Reference");
    // A type's own properties follow the common ones.
    let props = properties(&p.d, &MODEL, Some("CIRCLE"));
    assert_eq!(props[0], ("layer".to_string(), "Layer".to_string()));
    assert!(props.iter().any(|(id, _)| id == "radius"));
    assert_eq!(
        properties(&p.d, &MODEL, None).len(),
        COMMON_PROPERTIES.len()
    );
    // A property the type has not is refused in words.
    let refused = quick_select(
        &p.d,
        &MODEL,
        &filter(Some("LINE"), "radius", Operator::Equals, "1"),
        &[],
    )
    .unwrap_err();
    assert!(refused.contains("Line"), "{refused}");
}

#[test]
fn each_way_of_applying() {
    let p = plan();
    let mut f = filter(Some("CIRCLE"), "layer", Operator::Equals, "Holes");
    assert_eq!(find(&p.d, &f), vec![p.r1, p.r2, p.r3]);
    // Exclude: what of the type does not meet it (the line is no circle).
    f.apply = Apply::Exclude;
    assert_eq!(find(&p.d, &f), vec![p.other_r2]);
    // Append: what meets it, added to the selection by the caller.
    f.apply = Apply::Append;
    let found = find(&p.d, &f);
    let mut selection = Selection::default();
    selection.set([p.line]);
    selection.found(found, f.apply == Apply::Append);
    assert_eq!(selection.handles(), &[p.line, p.r1, p.r2, p.r3]);
    // Include takes the selection's place; Previous gives it back.
    selection.found(vec![p.r1], false);
    assert_eq!(selection.handles(), &[p.r1]);
    assert_eq!(selection.previous(), &[p.r1]);
}

#[test]
fn applied_to_the_current_selection() {
    let p = plan();
    let f = Filter {
        scope: Scope::Selection,
        ..filter(Some("CIRCLE"), "radius", Operator::Equals, "2")
    };
    let current = [p.line, p.other_r2, p.r1];
    assert_eq!(
        quick_select(&p.d, &MODEL, &f, &current).unwrap(),
        vec![p.other_r2]
    );
    // Exclude within the selection: its circles that do not meet it.
    let excluded = Filter {
        apply: Apply::Exclude,
        ..f.clone()
    };
    assert_eq!(
        quick_select(&p.d, &MODEL, &excluded, &current).unwrap(),
        vec![p.r1]
    );
    assert!(quick_select(&p.d, &MODEL, &f, &[]).unwrap().is_empty());
}

#[test]
fn the_common_properties() {
    let mut d = Drafting::new();
    let l0 = layer0(&d);
    let dashed = {
        let Drafting { tables, seed, .. } = &mut d;
        std::sync::Arc::make_mut(tables)
            .load_linetype(seed, "DASHED", Measurement::Metric)
            .unwrap()
    };
    let plain = line_with(&mut d, Common::on(l0), [0.0, 0.0], [1.0, 0.0]);
    let red = line_with(
        &mut d,
        Common {
            color: Color::Index(1),
            ..Common::on(l0)
        },
        [0.0, 1.0],
        [1.0, 1.0],
    );
    let rgb = line_with(
        &mut d,
        Common {
            color: Color::Rgb([255, 128, 0]),
            ..Common::on(l0)
        },
        [0.0, 2.0],
        [1.0, 2.0],
    );
    let dashes = line_with(
        &mut d,
        Common {
            linetype: LinetypeRef::Handle(dashed),
            linetype_scale: 2.0,
            ..Common::on(l0)
        },
        [0.0, 3.0],
        [1.0, 3.0],
    );
    let heavy = line_with(
        &mut d,
        Common {
            lineweight: Lineweight::Hundredths(50),
            transparency: Transparency::Alpha(127),
            ..Common::on(l0)
        },
        [0.0, 4.0],
        [1.0, 4.0],
    );
    let by = |property: &str, op, value: &str| find(&d, &filter(None, property, op, value));
    assert_eq!(by("color", Operator::Equals, "red"), vec![red]);
    assert_eq!(by("color", Operator::Equals, "1"), vec![red]);
    assert_eq!(by("color", Operator::Equals, "#ff8000"), vec![rgb]);
    assert_eq!(by("color", Operator::Equals, "255,128,0"), vec![rgb]);
    assert_eq!(
        by("color", Operator::Equals, "ByLayer"),
        vec![plain, dashes, heavy]
    );
    assert_eq!(by("color", Operator::NotEqual, "bylayer"), vec![red, rgb]);
    assert_eq!(by("linetype", Operator::Equals, "dashed"), vec![dashes]);
    assert_eq!(by("linetype", Operator::Wildcard, "by*").len(), 4);
    assert_eq!(
        by("linetype_scale", Operator::GreaterThan, "1"),
        vec![dashes]
    );
    assert_eq!(by("lineweight", Operator::Equals, "0.5 mm"), vec![heavy]);
    assert_eq!(by("lineweight", Operator::GreaterThan, "0.25"), vec![heavy]);
    assert_eq!(by("lineweight", Operator::Equals, "ByLayer").len(), 4);
    assert_eq!(by("transparency", Operator::Equals, "50"), vec![heavy]);
    assert_eq!(
        by("transparency", Operator::GreaterThan, "10%"),
        vec![heavy]
    );
    assert_eq!(by("transparency", Operator::Equals, "bylayer").len(), 4);
    for (property, value) in [
        ("color", "no color"),
        ("lineweight", "0.33"),
        ("transparency", "95"),
        ("linetype_scale", "big"),
    ] {
        let f = filter(None, property, Operator::Equals, value);
        assert!(
            quick_select(&d, &MODEL, &f, &[]).is_err(),
            "{property} {value}"
        );
    }
    let empty = filter(None, "color", Operator::Equals, " ");
    assert!(check(&d, &MODEL, &empty).is_err());
}

#[test]
fn names_styles_and_texts() {
    let mut d = Drafting::new();
    let l0 = layer0(&d);
    let mark = block(&mut d, "Mark", [0.0, 0.0]);
    let pin = block(&mut d, "Pin", [5.0, 0.0]);
    let m1 = insert(&mut d, l0, mark, [10.0, 0.0]);
    let p1 = insert(&mut d, l0, pin, [20.0, 0.0]);
    let m2 = insert(&mut d, l0, mark, [30.0, 0.0]);
    let standard = d.tables.current_text_style;
    let notes = {
        let Drafting { tables, seed, .. } = &mut d;
        std::sync::Arc::make_mut(tables)
            .add_text_style(seed, "Notes")
            .unwrap()
    };
    let t1 = text(&mut d, l0, standard, [0.0, 10.0], 2.5, "Room 101");
    let t2 = text(&mut d, l0, notes, [0.0, 20.0], 5.0, "Kitchen");
    let refs = |op, v| find(&d, &filter(Some("INSERT"), "name", op, v));
    assert_eq!(refs(Operator::Equals, "mark"), vec![m1, m2]);
    assert_eq!(refs(Operator::NotEqual, "Mark"), vec![p1]);
    assert_eq!(refs(Operator::Wildcard, "p*"), vec![p1]);
    let texts = |property, op, v| find(&d, &filter(Some("TEXT"), property, op, v));
    assert_eq!(texts("style", Operator::Equals, "Notes"), vec![t2]);
    assert_eq!(texts("height", Operator::GreaterThan, "3"), vec![t2]);
    assert_eq!(texts("text", Operator::Wildcard, "room*"), vec![t1]);
    assert_eq!(texts("at", Operator::Equals, "0,10"), vec![t1]);
    // A name asked of every type: only what has a name meets it.
    assert_eq!(
        find(&d, &filter(None, "name", Operator::Equals, "Pin")),
        vec![p1]
    );
    let props = properties(&d, &MODEL, Some("INSERT"));
    assert!(
        props
            .iter()
            .any(|(id, label)| id == "name" && label == "Name")
    );
    let props = properties(&d, &MODEL, Some("TEXT"));
    assert!(props.iter().any(|(id, _)| id == "style"));
    assert!(props.iter().any(|(id, _)| id == "height"));
}

#[test]
fn layers_off_frozen_or_locked_are_left_out() {
    let mut d = Drafting::new();
    let plain = layer(&mut d, "Plain", LayerEdit::default());
    let edits = [
        LayerEdit {
            on: Some(false),
            ..LayerEdit::default()
        },
        LayerEdit {
            frozen: Some(true),
            ..LayerEdit::default()
        },
        LayerEdit {
            locked: Some(true),
            ..LayerEdit::default()
        },
    ];
    let mut hidden = Vec::new();
    for (i, edit) in edits.into_iter().enumerate() {
        let l = layer(&mut d, &format!("Hidden{i}"), edit);
        hidden.push(circle(&mut d, l, [i as f64 * 10.0, 0.0], 1.0));
    }
    let shown = circle(&mut d, plain, [50.0, 0.0], 1.0);
    let invisible = circle_with(
        &mut d,
        Common {
            visible: false,
            ..Common::on(plain)
        },
        [60.0, 0.0],
        1.0,
    );
    let every = Filter {
        kind: Some("CIRCLE".to_string()),
        ..Filter::default()
    };
    assert_eq!(find(&d, &every), vec![shown]);
    let named = filter(Some("CIRCLE"), "layer", Operator::Wildcard, "hidden*");
    assert!(find(&d, &named).is_empty());
    // Excluded or within the selection, they stay out too.
    let excluded = Filter {
        apply: Apply::Exclude,
        ..filter(Some("CIRCLE"), "radius", Operator::Equals, "5")
    };
    assert_eq!(find(&d, &excluded), vec![shown]);
    let mut current = hidden.clone();
    current.push(invisible);
    let within = Filter {
        scope: Scope::Selection,
        ..every.clone()
    };
    assert!(
        quick_select(&d, &MODEL, &within, &current)
            .unwrap()
            .is_empty()
    );
    // Select Similar leaves them out as well.
    let similar = select_similar(&d, &MODEL, &[shown], &[]).unwrap();
    assert_eq!(similar, vec![shown]);
}

#[test]
fn select_similar_compares_each_property() {
    let mut d = Drafting::new();
    let l0 = layer0(&d);
    let other = layer(&mut d, "Other", LayerEdit::default());
    let mark = block(&mut d, "Mark", [0.0, 0.0]);
    let pin = block(&mut d, "Pin", [5.0, 0.0]);
    let m1 = insert(&mut d, l0, mark, [10.0, 0.0]);
    let m2 = insert(&mut d, l0, mark, [20.0, 0.0]);
    let m_other = insert(&mut d, other, mark, [30.0, 0.0]);
    let p1 = insert(&mut d, l0, pin, [40.0, 0.0]);
    let c1 = circle(&mut d, l0, [50.0, 0.0], 1.0);
    // By default: the type, the layer and the name.
    let found = select_similar(&d, &MODEL, &[m1], &Compare::DEFAULT).unwrap();
    assert_eq!(found, vec![m1, m2]);
    // Only the type and the name: the other layer's too.
    let found = select_similar(&d, &MODEL, &[m1], &[Compare::Name]).unwrap();
    assert_eq!(found, vec![m1, m2, m_other]);
    // Only the type and the layer: every block reference on layer 0.
    let found = select_similar(&d, &MODEL, &[m1], &[Compare::Layer]).unwrap();
    assert_eq!(found, vec![m1, m2, p1]);
    // Like one of several.
    let found = select_similar(&d, &MODEL, &[m1, c1], &Compare::DEFAULT).unwrap();
    assert_eq!(found, vec![m1, m2, c1]);

    let dashed = {
        let Drafting { tables, seed, .. } = &mut d;
        std::sync::Arc::make_mut(tables)
            .load_linetype(seed, "DASHED", Measurement::Metric)
            .unwrap()
    };
    let base = Common::on(l0);
    let at = |i: f64| ([i, 10.0], [i + 1.0, 10.0]);
    let mut lines = Vec::new();
    for (i, common) in [
        base.clone(),
        Common {
            color: Color::Index(1),
            ..base.clone()
        },
        Common {
            linetype: LinetypeRef::Handle(dashed),
            ..base.clone()
        },
        Common {
            linetype_scale: 3.0,
            ..base.clone()
        },
        Common {
            lineweight: Lineweight::Hundredths(35),
            ..base.clone()
        },
        Common {
            plot_style: PlotStyleRef::Default,
            ..base.clone()
        },
    ]
    .into_iter()
    .enumerate()
    {
        let (a, b) = at(i as f64 * 2.0);
        lines.push(line_with(&mut d, common, a, b));
    }
    let plain = lines[0];
    for (i, compare) in [
        Compare::Color,
        Compare::Linetype,
        Compare::LinetypeScale,
        Compare::Lineweight,
        Compare::PlotStyle,
    ]
    .into_iter()
    .enumerate()
    {
        // Compared, the line that differs in it is left out; the others
        // are like the plain one.
        let found = select_similar(&d, &MODEL, &[plain], &[compare]).unwrap();
        let expected: Vec<Handle> = lines
            .iter()
            .copied()
            .enumerate()
            .filter(|(j, _)| *j != i + 1)
            .map(|(_, h)| h)
            .collect();
        assert_eq!(found, expected, "{compare:?}");
        // The one that differs is like itself alone.
        let found = select_similar(&d, &MODEL, &[lines[i + 1]], &[compare]).unwrap();
        assert_eq!(found, vec![lines[i + 1]], "{compare:?}");
    }
    // Nothing compared but the type: every line.
    assert_eq!(select_similar(&d, &MODEL, &[plain], &[]).unwrap(), lines);

    // Object Style: texts of one text style.
    let standard = d.tables.current_text_style;
    let notes = {
        let Drafting { tables, seed, .. } = &mut d;
        std::sync::Arc::make_mut(tables)
            .add_text_style(seed, "Notes")
            .unwrap()
    };
    let t1 = text(&mut d, l0, standard, [0.0, 20.0], 2.5, "A");
    let t2 = text(&mut d, l0, notes, [0.0, 30.0], 2.5, "B");
    let t3 = text(&mut d, l0, standard, [0.0, 40.0], 5.0, "C");
    let found = select_similar(&d, &MODEL, &[t1], &[Compare::ObjectStyle]).unwrap();
    assert_eq!(found, vec![t1, t3]);
    let found = select_similar(&d, &MODEL, &[t2], &[Compare::ObjectStyle]).unwrap();
    assert_eq!(found, vec![t2]);
    assert!(select_similar(&d, &MODEL, &[], &Compare::DEFAULT).is_err());
    assert!(
        Compare::ALL
            .iter()
            .all(|c| Compare::of_id(c.id()) == Some(*c))
    );
}

#[test]
fn a_sheets_paper_space() {
    let mut d = Drafting::new();
    let l0 = layer0(&d);
    d.papers.insert("S1".to_string(), Store::new());
    let sheet = SpaceId::Paper("S1".to_string());
    let a = d
        .add(
            &sheet,
            Common::on(l0),
            EntityKind::Circle(Circle {
                center: [10.0, 10.0],
                radius: 5.0,
            }),
        )
        .unwrap();
    circle(&mut d, l0, [0.0, 0.0], 5.0);
    let f = filter(Some("CIRCLE"), "radius", Operator::Equals, "5");
    assert_eq!(quick_select(&d, &sheet, &f, &[]).unwrap(), vec![a]);
    assert_eq!(
        select_similar(&d, &sheet, &[a], &Compare::DEFAULT).unwrap(),
        vec![a]
    );
    let missing = SpaceId::Paper("none".to_string());
    assert!(quick_select(&d, &missing, &f, &[]).is_err());
}

#[test]
fn chunks_passed_over_find_what_a_walk_finds() {
    // Many chunks: lines on many layers, a few circles among them, layers
    // off and locked; each condition's result is a walk's.
    let mut d = Drafting::new();
    let mut layers = Vec::new();
    for i in 0..8 {
        let edit = LayerEdit {
            on: Some(i != 3),
            locked: Some(i == 5),
            ..LayerEdit::default()
        };
        layers.push(layer(&mut d, &format!("L{i}"), edit));
    }
    for i in 0..20_000usize {
        // Long runs on one layer, so that chunks hold few layers.
        let on = layers[(i / 3000) % layers.len()];
        let x = (i % 200) as f64;
        let y = (i / 200) as f64;
        if i % 997 == 0 {
            circle(&mut d, on, [x, y], 0.25 + (i % 3) as f64);
        } else {
            line_with(&mut d, Common::on(on), [x, y], [x + 0.5, y]);
        }
    }
    assert!(d.model.chunks().len() > 10);
    let blocked = blocked_layers(&d.tables);
    let walk = |kind: Option<&str>, keep: &dyn Fn(&Entity) -> bool| -> Vec<Handle> {
        d.model
            .iter()
            .map(|e| &**e)
            .filter(|&e| {
                selectable_on(e, &blocked, None)
                    && kind.is_none_or(|k| e.kind.dxf_name() == k)
                    && keep(e)
            })
            .map(|e| e.handle)
            .collect()
    };
    let l2 = layers[2];
    let found = find(&d, &filter(None, "layer", Operator::Equals, "L2"));
    assert_eq!(found, walk(None, &|e| e.common.layer == l2));
    let found = find(
        &d,
        &filter(Some("CIRCLE"), "radius", Operator::GreaterThan, "1"),
    );
    assert_eq!(
        found,
        walk(
            Some("CIRCLE"),
            &|e| matches!(&e.kind, EntityKind::Circle(c) if c.radius > 1.0)
        )
    );
    let excluded = Filter {
        apply: Apply::Exclude,
        ..filter(Some("CIRCLE"), "layer", Operator::Equals, "L0")
    };
    let l0 = layers[0];
    assert_eq!(
        find(&d, &excluded),
        walk(Some("CIRCLE"), &|e| e.common.layer != l0)
    );
    let source = find(&d, &filter(Some("CIRCLE"), "layer", Operator::Equals, "L1"))[0];
    let l1 = layers[1];
    assert_eq!(
        select_similar(&d, &MODEL, &[source], &Compare::DEFAULT).unwrap(),
        walk(Some("CIRCLE"), &|e| e.common.layer == l1)
    );
    // An edit gives its chunk a new token: the summary follows it.
    let h = find(&d, &filter(Some("CIRCLE"), "layer", Operator::Equals, "L1"))[0];
    let edited = {
        let mut e = (**d.model.get(h).unwrap()).clone();
        e.common.layer = l2;
        e
    };
    d.model.replace(edited);
    let found = find(&d, &filter(Some("CIRCLE"), "layer", Operator::Equals, "L2"));
    assert!(found.contains(&h));
}

#[test]
fn the_ui_tests_hundred_thousand_lines_on_five_layers() {
    // The drawing of the UI test drafting-quick-select-large (mitcad#5315):
    // 100 000 lines in 250 rows of 400, row r on Grid<r mod 5 + 1>. Quick
    // Select by layer and Select Similar from one line each find the
    // 20 000 lines of one layer, in draw order.
    let mut d = Drafting::new();
    let grids: Vec<Handle> = (1..=5)
        .map(|i| layer(&mut d, &format!("Grid{i}"), LayerEdit::default()))
        .collect();
    let mut first = Vec::new();
    for r in 0..250usize {
        for c in 0..400usize {
            let (x, y) = ((c * 10) as f64, (r * 10) as f64);
            let h = line_with(&mut d, Common::on(grids[r % 5]), [x, y], [x + 8.0, y]);
            if r == 0 && c == 0 {
                first.push(h);
            }
        }
    }
    assert_eq!(d.model.iter().count(), 100_000);
    let in_order = |layer: Handle| -> Vec<Handle> {
        d.model
            .iter()
            .filter(|e| e.common.layer == layer)
            .map(|e| e.handle)
            .collect()
    };
    let found = find(
        &d,
        &filter(Some("LINE"), "layer", Operator::Equals, "Grid3"),
    );
    assert_eq!(found.len(), 20_000);
    assert_eq!(found, in_order(grids[2]));
    let similar = select_similar(&d, &MODEL, &first, &Compare::DEFAULT).unwrap();
    assert_eq!(similar.len(), 20_000);
    assert_eq!(similar, in_order(grids[0]));
    // As the command line applies them: the selection holds each once.
    let mut selection = Selection::default();
    selection.found(found, false);
    assert_eq!(selection.len(), 20_000);
    selection.found(similar, true);
    assert_eq!(selection.len(), 40_000);
}
