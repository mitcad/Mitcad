// SPDX-License-Identifier: MIT
//! Tests of the Symbol Library's drafting side (mitcad#6225): a symbol
//! made of a selection and placed in millimeter and inch drawings and on
//! sheets, its size on paper, updates on request, the library file, the
//! search and the MitCad set.

use std::collections::{BTreeMap, BTreeSet};

use super::search::{Shown, ranked};
use super::*;
use crate::entity::{Line, Text};
use crate::units::{DrawingUnits, Units};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn line(d: &mut Drafting, space: &SpaceId, start: P2, end: P2) -> Handle {
    let common = d.new_common();
    d.add(space, common, EntityKind::Line(Line { start, end }))
        .unwrap()
}

fn inches() -> Drafting {
    Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1))
}

fn label(name: &str, size: SymbolSize) -> SymbolLabel {
    SymbolLabel {
        name: name.to_string(),
        size,
        ..SymbolLabel::default()
    }
}

/// A 10 mm line as a symbol, its base point at its start.
fn ten_mm(size: SymbolSize) -> Symbol {
    let mut d = Drafting::new();
    let h = line(&mut d, &SpaceId::Model, [5.0, 5.0], [15.0, 5.0]);
    let mut s = from_drafting(
        &d,
        &SpaceId::Model,
        &[h],
        Some([5.0, 5.0]),
        &label("Ten", size),
    )
    .unwrap();
    s.id = "s1".to_string();
    s
}

fn insert(d: &Drafting, space: &SpaceId, h: Handle) -> crate::entity::Insert {
    match &d.space(space).unwrap().get(h).unwrap().kind {
        EntityKind::Insert(i) => i.clone(),
        other => panic!("not a reference: {}", other.dxf_type()),
    }
}

/// How wide a reference is drawn in a view of an annotation factor, in its
/// space's unit.
fn width(d: &Drafting, space: &SpaceId, h: Handle, factor: f64) -> f64 {
    let e = d.space(space).unwrap().get(h).unwrap();
    let EntityKind::Insert(i) = &shown(e, factor).kind else {
        panic!("not a reference");
    };
    i.extent.unwrap().width()
}

fn paper(d: &mut Drafting) -> SpaceId {
    d.papers.insert("sheet".to_string(), Store::new());
    SpaceId::Paper("sheet".to_string())
}

fn place(d: &mut Drafting, space: &SpaceId, s: &Symbol, at: P2, places: &SymbolPlaces) -> Handle {
    let spec = PlaceSpec {
        at,
        ..PlaceSpec::default()
    };
    d.place_symbol(space, SymbolLibrary::My, s, &spec, places)
        .unwrap()
        .handle
}

#[test]
fn a_true_size_symbol_keeps_its_size_in_every_unit_and_follows_the_view_beside_it() {
    let s = ten_mm(SymbolSize::True);
    let none = SymbolPlaces::default();
    let mut mm = Drafting::new();
    let h = place(&mut mm, &SpaceId::Model, &s, [100.0, 0.0], &none);
    assert!(near(width(&mm, &SpaceId::Model, h, 1.0), 10.0));
    let i = insert(&mm, &SpaceId::Model, h);
    // The base point is where it was clicked.
    assert_eq!(i.at, [100.0, 0.0]);
    assert!(near(i.extent.unwrap().min[0], 100.0));

    let mut inch = inches();
    let h = place(&mut inch, &SpaceId::Model, &s, [1.0, 1.0], &none);
    assert!(near(width(&inch, &SpaceId::Model, h, 1.0), 10.0 / 25.4));

    // On a sheet: at the scale of the view it is in, else of the nearest.
    let sheet = paper(&mut inch);
    let places = SymbolPlaces {
        views: BTreeMap::from([(
            "sheet".to_string(),
            vec![
                SymbolView {
                    rect: Rect::new([0.0, 0.0], [100.0, 100.0]),
                    scale: 0.1,
                },
                SymbolView {
                    rect: Rect::new([200.0, 0.0], [300.0, 100.0]),
                    scale: 1.0,
                },
            ],
        )]),
        factors: Vec::new(),
    };
    for (at, expected) in [
        ([50.0, 50.0], 1.0),
        ([110.0, 50.0], 1.0),
        ([190.0, 50.0], 10.0),
        ([250.0, 50.0], 10.0),
    ] {
        let h = place(&mut inch, &sheet, &s, at, &places);
        assert!(near(width(&inch, &sheet, h, 1.0), expected), "at {at:?}");
    }
    // A sheet without views: its own size.
    let h = place(&mut inch, &sheet, &s, [0.0, 0.0], &none);
    assert!(near(width(&inch, &sheet, h, 1.0), 10.0));
    // The drawing has the symbol's block once.
    let blocks = inch
        .tables
        .blocks
        .iter()
        .filter(|b| b.name == "Ten")
        .count();
    assert_eq!((blocks, inch.papers.len()), (1, 1));
}

#[test]
fn a_paper_size_symbol_measures_the_same_on_paper_at_every_scale() {
    let s = ten_mm(SymbolSize::Paper);
    for mut d in [Drafting::new(), inches()] {
        let unit = d.mm_per_unit(&SpaceId::Model);
        d.set_annotation_scale("1:50").unwrap();
        let places = SymbolPlaces {
            views: BTreeMap::new(),
            // A 1:10, a 1:1 and a 1:25 view, the last not in the list.
            factors: vec![10.0, 1.0, 25.0],
        };
        let h = place(&mut d, &SpaceId::Model, &s, [3.0, 4.0], &places);
        for factor in [50.0, 10.0, 1.0, 25.0] {
            let on_paper = width(&d, &SpaceId::Model, h, factor) * unit / factor;
            assert!(near(on_paper, 10.0), "1:{factor}: {on_paper}");
        }
        assert!(d.find_scale("1:25").is_some());
        // A view made afterwards at another scale.
        assert!(!d.add_symbol_scales(&[10.0, 1.0]));
        assert!(d.add_symbol_scales(&[10.0, 2.0, 2.0]));
        let on_paper = width(&d, &SpaceId::Model, h, 2.0) * unit / 2.0;
        assert!(near(on_paper, 10.0));
        assert!(!d.add_symbol_scales(&[2.0]));
        // On a sheet it is drawn as it is, whatever views there are.
        let sheet = paper(&mut d);
        let beside = SymbolPlaces {
            views: BTreeMap::from([(
                "sheet".to_string(),
                vec![SymbolView {
                    rect: Rect::new([0.0, 0.0], [10.0, 10.0]),
                    scale: 0.1,
                }],
            )]),
            factors: Vec::new(),
        };
        let h = place(&mut d, &sheet, &s, [5.0, 5.0], &beside);
        assert!(near(width(&d, &sheet, h, 1.0), 10.0));
    }
}

#[test]
fn a_selection_made_at_an_annotation_scale_is_a_paper_size_symbol_of_its_size_on_paper() {
    // 100 mm drawn at 1:10 is 10 mm on paper.
    let mut d = Drafting::new();
    d.set_annotation_scale("1:10").unwrap();
    let h = line(&mut d, &SpaceId::Model, [0.0, 0.0], [100.0, 0.0]);
    let s = from_drafting(
        &d,
        &SpaceId::Model,
        &[h],
        None,
        &label("A", SymbolSize::Paper),
    )
    .unwrap();
    assert!(near(s.clip.mm_per_unit.unwrap(), 0.1));
    // Without a base point clicked: the middle of the selection.
    assert_eq!(s.root().unwrap().block.base, [50.0, 0.0]);
    // What was drawn stays, and the drawing has no new block.
    assert_eq!(d.model.len(), 1);
    assert!(d.tables.blocks.is_empty());
}

#[test]
fn one_reference_alone_gives_its_block_with_what_it_holds() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let inner = line(&mut d, &model, [0.0, 0.0], [1.0, 0.0]);
    d.define_block(
        &model,
        "Inner",
        [0.0, 0.0],
        &[inner],
        crate::blocks::Originals::Convert,
    )
    .unwrap();
    let held = d.model.last().unwrap().handle;
    let style = d.tables.current_text_style;
    let common = d.new_common();
    let tag = d
        .add(
            &model,
            common,
            EntityKind::AttDef(Box::new(crate::kinds::AttDef {
                text: Text {
                    at: [0.0, 2.0],
                    align_at: None,
                    height: 2.0,
                    text: "K1".to_string(),
                    rotation: 0.0,
                    width_factor: 1.0,
                    oblique: 0.0,
                    style,
                    halign: 0,
                    valign: 0,
                    flags: 0,
                },
                tag: "TAG".to_string(),
                prompt: "Tag".to_string(),
                modes: 0,
                field_length: 0,
                lock_position: false,
            })),
        )
        .unwrap();
    let (outer, _) = d
        .define_block(
            &model,
            "Outer",
            [0.0, 0.0],
            &[held, tag],
            crate::blocks::Originals::Convert,
        )
        .unwrap();
    let common = d.new_common();
    let mut spec = InsertSpec::at(outer, [100.0, 50.0]);
    spec.scale = [2.0, 2.0];
    spec.rotation = std::f64::consts::FRAC_PI_2;
    let reference = d.insert_block(&model, common, &spec).unwrap();
    let made = from_drafting(
        &d,
        &model,
        &[reference],
        Some([100.0, 52.0]),
        &label("Relay 5/2", SymbolSize::True),
    )
    .unwrap();
    let root = made.root().unwrap();
    // The block itself, not a block holding the reference; the clicked
    // base point in its own coordinates: 2 above the insertion of a
    // reference twice as large and turned a quarter is 1 along its x.
    assert_eq!(root.block.name, "Relay 5-2");
    assert!(near(root.block.base[0], 1.0) && near(root.block.base[1], 0.0));
    assert_eq!(made.clip.blocks.len(), 2);
    assert_eq!(
        made.attributes(),
        vec![("TAG".to_string(), "Tag".to_string(), "K1".to_string())]
    );
    // Placed beside blocks of the same names: under names of its own.
    let mut s = made.clone();
    s.id = "r".to_string();
    let mut spec = PlaceSpec::default();
    spec.values.insert("tag".to_string(), "K7".to_string());
    let placed = d
        .place_symbol(
            &model,
            SymbolLibrary::Design,
            &s,
            &spec,
            &SymbolPlaces::default(),
        )
        .unwrap();
    assert_eq!(insert(&d, &model, placed.handle).attributes[0].text, "K7");
    assert!(d.tables.blocks.by_name("Inner (2)").is_some());
    let mark = SymbolMark::of(&d.tables.blocks.get(placed.block).unwrap().attached).unwrap();
    assert_eq!(
        (mark.library, mark.id.as_str()),
        (SymbolLibrary::Design, "r")
    );
}

#[test]
fn a_replaced_symbol_changes_a_drawing_only_on_request() {
    let first = ten_mm(SymbolSize::True);
    let none = SymbolPlaces::default();
    let mut d = Drafting::new();
    let sheet = paper(&mut d);
    let a = place(&mut d, &SpaceId::Model, &first, [0.0, 0.0], &none);
    let b = place(&mut d, &sheet, &first, [7.0, 0.0], &none);
    let block = insert(&d, &SpaceId::Model, a).block;

    // Replaced with a 1 inch line drawn in inches, as version 2.
    let mut from = inches();
    let h = line(&mut from, &SpaceId::Model, [0.0, 0.0], [1.0, 0.0]);
    let mut second = from_drafting(
        &from,
        &SpaceId::Model,
        &[h],
        Some([0.0, 0.0]),
        &label("Ten", SymbolSize::True),
    )
    .unwrap();
    second.id = first.id.clone();
    second.version = 2;
    assert!(near(width(&d, &SpaceId::Model, a, 1.0), 10.0));
    // A new one placed is the new form, beside the old one.
    let c = place(&mut d, &SpaceId::Model, &second, [0.0, 50.0], &none);
    assert!(near(width(&d, &SpaceId::Model, c, 1.0), 25.4));
    assert!(near(width(&d, &SpaceId::Model, a, 1.0), 10.0));

    let before = d.clone();
    assert!(
        d.update_symbol(block, SymbolLibrary::My, &second, &none)
            .unwrap()
    );
    for (space, h, at) in [(&SpaceId::Model, a, 0.0), (&sheet, b, 7.0)] {
        assert!(near(width(&d, space, h, 1.0), 25.4));
        assert!(near(insert(&d, space, h).at[0], at));
    }
    assert_eq!(d.tables.blocks.get(block).unwrap().name, "Ten");
    assert_ne!(d, before);
    // Up to date now.
    assert!(
        !d.update_symbol(block, SymbolLibrary::My, &second, &none)
            .unwrap()
    );
    // To a Paper Size form: the same size in the model at 1:1, and on
    // paper at 1:10.
    let mut third = ten_mm(SymbolSize::Paper);
    third.version = 3;
    let tenth = SymbolPlaces {
        views: BTreeMap::new(),
        factors: vec![10.0],
    };
    d.update_symbol(block, SymbolLibrary::My, &third, &tenth)
        .unwrap();
    assert!(near(width(&d, &SpaceId::Model, a, 1.0), 10.0));
    assert!(near(width(&d, &SpaceId::Model, a, 10.0), 100.0));
    // A block of the drawing's own is refused in words.
    let h = line(&mut d, &SpaceId::Model, [0.0, 0.0], [1.0, 0.0]);
    let (own, _) = d
        .define_block(
            &SpaceId::Model,
            "Own",
            [0.0, 0.0],
            &[h],
            crate::blocks::Originals::Keep,
        )
        .unwrap();
    assert!(
        d.update_symbol(own, SymbolLibrary::My, &third, &none)
            .is_err()
    );
}

#[test]
fn a_copy_in_another_drawing_is_still_that_symbol() {
    let mut d = Drafting::new();
    let s = ten_mm(SymbolSize::Paper);
    let h = place(
        &mut d,
        &SpaceId::Model,
        &s,
        [0.0, 0.0],
        &SymbolPlaces::default(),
    );
    let clip = clipboard::copy(&d, &SpaceId::Model, &[h], [0.0, 0.0]).unwrap();
    let mut other = Drafting::new();
    clipboard::paste(&mut other, &SpaceId::Model, &clip, [0.0, 0.0]).unwrap();
    assert!(other.symbol_block(SymbolLibrary::My, &s).is_some());
    let block = other.tables.blocks.by_name("Ten").unwrap();
    assert_eq!(
        crate::annotation::annotative_flag(&block.attached),
        Some(true)
    );
}

#[test]
fn a_library_file_is_read_whole_or_refused_in_words() {
    let s = ten_mm(SymbolSize::Paper);
    let text = library_text("My Library", std::slice::from_ref(&s)).unwrap();
    assert_eq!(read_library(&text).unwrap(), vec![s]);
    assert!(read_library("{}").unwrap_err().contains("no MitCad symbol"));
    let newer = text.replacen("\"schema\":1", "\"schema\":99", 1);
    assert_eq!(read_library(&newer).unwrap_err(), NEWER);
    for bad in ["", "  ", "two\nlines"] {
        assert!(label(bad, SymbolSize::True).checked().is_err());
    }
    assert_eq!(
        tidy_group(" Electrical / Contacts/ "),
        "Electrical/Contacts"
    );
}

#[test]
fn the_search_finds_by_name_words_and_group_best_match_first() {
    let set = standard::symbols();
    let find = |text: &str, shown: &Shown| -> Vec<String> {
        ranked(set.iter().map(|s| s.as_ref()), text, shown, |_| None)
            .into_iter()
            .map(|i| set[i].name.clone())
            .collect()
    };
    let none = Shown::new();
    assert_eq!(find("lamp", &none)[0], "Lamp");
    assert_eq!(find("5/2", &none)[0], "5/2 Valve");
    assert_eq!(find("mcb", &none), ["Circuit Breaker"]);
    assert_eq!(find("break contact", &none)[0], "Break Contact");
    assert!(find("pneumatic cyl", &none).len() >= 3);
    assert!(find("no such symbol", &none).is_empty());
    assert_eq!(find("", &none).len(), set.len());
    // By the name the UI shows, and still by the English one.
    let shown = Shown::from([("Lamp".to_string(), "Leuchte".to_string())]);
    assert_eq!(find("leuch", &shown), ["Lamp"]);
    assert_eq!(find("lamp", &shown)[0], "Lamp");
    // Equal matches: the last used first.
    let twice = [set[0].as_ref(), set[0].as_ref()];
    let used = |i: usize| (i == 1).then_some(0);
    assert_eq!(ranked(twice.into_iter(), "", &none, used), [1, 0]);
}

/// Every symbol of the MitCad set (mitcad#6225's Done when): it is read,
/// has its name, group and search words, its connections are on the grid
/// and on its lines, and it draws at its size on paper.
#[test]
fn every_mitcad_symbol_is_whole_on_the_grid_and_at_its_size() {
    let all = standard::read_all();
    assert_eq!(all.len(), 64);
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut groups = BTreeSet::new();
    let on_grid = |v: f64| near((v / standard::GRID).round() * standard::GRID, v);
    for read in &all {
        let one = read.as_ref().unwrap_or_else(|why| panic!("{why}"));
        let s = &one.symbol;
        assert!(ids.insert(s.id.clone()), "{} twice", s.id);
        assert!(names.insert(s.name.to_lowercase()), "{} twice", s.name);
        assert!(!s.words.is_empty(), "{}: no search words", s.name);
        assert!(s.group.contains('/'), "{}: no subgroup", s.name);
        groups.insert(s.group.split('/').next().unwrap().to_string());
        assert_eq!(s.size, SymbolSize::Paper, "{}", s.name);
        assert_eq!(s.clip.mm_per_unit, Some(1.0), "{}", s.name);
        assert!(!one.connections.is_empty(), "{}: no connection", s.name);
        let root = s.root().unwrap();
        for c in &one.connections {
            assert!(
                on_grid(c[0]) && on_grid(c[1]),
                "{}: {c:?} off the grid",
                s.name
            );
            let touched = root
                .entities
                .iter()
                .filter(|e| !matches!(e.kind, EntityKind::AttDef(_) | EntityKind::Text(_)))
                .any(|e| e.outline().distance(*c) < 1e-6);
            assert!(touched, "{}: nothing drawn at {c:?}", s.name);
        }
        // Placed in a model drawn at 1:20 it takes its paper size times 20.
        let pic = picture(s, 100.0).unwrap();
        assert!(!pic.draw.lines.is_empty(), "{}: nothing drawn", s.name);
        let size = pic.rect.size();
        assert!((1.0..=45.0).contains(&size), "{}: {size} mm", s.name);
        let mut d = Drafting::new();
        d.set_annotation_scale("1:20").unwrap();
        let h = place(
            &mut d,
            &SpaceId::Model,
            s,
            [0.0, 0.0],
            &SymbolPlaces::default(),
        );
        let wide = insert(&d, &SpaceId::Model, h).extent.unwrap();
        assert!(near(wide.size() / 20.0, size), "{}", s.name);
    }
    assert_eq!(
        groups.into_iter().collect::<Vec<_>>(),
        ["Electrical", "Pneumatic"]
    );
    // Small in the package.
    assert!(standard::stored_size() < 32 * 1024);
}
