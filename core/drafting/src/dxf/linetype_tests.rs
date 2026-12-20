// SPDX-License-Identifier: MIT
//! Tests of complex line types (mitcad#4903): their shapes and texts read
//! from a DXF file's `LTYPE`, kept through a save and a load (and a saved
//! line type without them still read), and drawn along a line.

use std::collections::HashSet;
use std::f64::consts::FRAC_PI_2;

use super::read;
use super::tests::dxf;
use crate::handle::Handle;
use crate::rect::Rect;
use crate::render::{ViewSpec, ViewTiles, render_view};
use crate::save::{load, save_inline};
use crate::shx::BUILTIN_FILE;
use crate::space::{Drafting, SpaceId};
use crate::tables::{Linetype, LinetypeElement, LinetypeMark};

/// A drawing with the complex line type `GAS`: a dash of 10, a gap of 10
/// with the text "GAS" (its style `LT`, 2.5 high, 1 along and 1.3 below
/// the line), and a gap of 10 with shape 65 of MitCad's own font (3 big,
/// 5 along, turned 90° from the X axis); and a line 300 long drawn with
/// it.
pub(super) fn gas_file() -> Vec<u8> {
    dxf(&format!(
        "0|SECTION|2|TABLES|0|TABLE|2|STYLE
        0|STYLE|5|11|2|LTSHAPES|70|1|40|0|41|1|50|0|71|0|42|2.5|3|{BUILTIN_FILE}|4|
        0|STYLE|5|12|2|LT|70|0|40|0|41|1|50|0|71|0|42|2.5|3|txt|4|
        0|ENDTAB|0|TABLE|2|LTYPE
        0|LTYPE|5|14|2|GAS|70|0|3|Gas line ---- GAS ----|72|65|73|3|40|30
        49|10|74|0
        49|-10|74|2|75|0|340|12|46|2.5|50|0|44|1|45|-1.3|9|GAS
        49|-10|74|5|75|65|340|11|46|3|50|90|44|5|45|0
        0|ENDTAB|0|ENDSEC
        0|SECTION|2|ENTITIES
        0|LINE|5|30|8|0|6|GAS|10|0|20|0|11|300|21|0
        0|ENDSEC|0|EOF"
    ))
}

fn gas(d: &Drafting) -> &Linetype {
    d.tables.linetypes.by_name("GAS").unwrap()
}

#[test]
fn a_complex_line_types_shapes_and_texts_are_read() {
    let read = read(&gas_file()).unwrap();
    let lt = gas(&read.drafting);
    assert_eq!(lt.pattern, [10.0, -10.0, -10.0]);
    assert_eq!(
        lt.elements,
        [
            LinetypeElement {
                dash: 1,
                mark: LinetypeMark::Text {
                    text: "GAS".to_string(),
                },
                style: Handle(0x12),
                font: "txt".to_string(),
                scale: 2.5,
                rotation: 0.0,
                absolute: false,
                offset: [1.0, -1.3],
            },
            LinetypeElement {
                dash: 2,
                mark: LinetypeMark::Shape { code: 65 },
                style: Handle(0x11),
                font: BUILTIN_FILE.to_string(),
                scale: 3.0,
                rotation: FRAC_PI_2,
                absolute: true,
                offset: [5.0, 0.0],
            },
        ]
    );
    assert_eq!(lt.elements[0].dxf_flags(), 2);
    assert_eq!(lt.elements[1].dxf_flags(), 5);
    // The shape file's entry is kept as the file has it; the text style
    // is a text style.
    assert!(
        read.drafting
            .objects
            .iter()
            .any(|o| o.kind == "STYLE" && o.handle == Handle(0x11))
    );
    assert!(read.drafting.tables.text_styles.get(Handle(0x12)).is_some());
}

#[test]
fn a_complex_line_type_is_kept_through_a_save() {
    let read = read(&gas_file()).unwrap();
    let d = &read.drafting;
    let saved = save_inline(d);
    let json = serde_json::to_string(&saved).unwrap();
    let back = load(&serde_json::from_str(&json).unwrap(), None, None).unwrap();
    assert_eq!(&back, d);
    assert_eq!(gas(&back).elements, gas(d).elements);
    // A line type saved before its elements were: none.
    let mut value = serde_json::to_value(gas(d)).unwrap();
    value.as_object_mut().unwrap().remove("elements");
    let old: Linetype = serde_json::from_value(value).unwrap();
    assert!(old.elements.is_empty());
    assert_eq!(old.pattern, gas(d).pattern);
}

fn spec() -> ViewSpec {
    ViewSpec {
        window: Rect::new([-10.0, -10.0], [310.0, 10.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    }
}

fn render(d: &Drafting) -> ViewTiles {
    render_view(d, &SpaceId::Model, &spec(), &HashSet::new(), &|_| false).unwrap()
}

/// The lines drawn, as point lists.
fn lines(v: &ViewTiles) -> Vec<Vec<[f64; 2]>> {
    v.tiles
        .iter()
        .flat_map(|t| t.groups.iter())
        .flat_map(|g| g.lines.iter())
        .map(|l| l.chunks(2).map(|c| [c[0], c[1]]).collect())
        .collect()
}

fn on_the_line(line: &[[f64; 2]]) -> bool {
    line.iter().all(|p| p[1].abs() < 1e-9)
}

#[test]
fn a_complex_line_types_shapes_and_texts_are_drawn_along_the_line() {
    let read = read(&gas_file()).unwrap();
    let d = read.drafting;
    let drawn = lines(&render(&d));
    // The dashes: one a period of 30, ten along the line.
    let dashes: Vec<_> = drawn.iter().filter(|l| on_the_line(l)).collect();
    assert_eq!(dashes.len(), 10, "{dashes:?}");
    let marks: Vec<_> = drawn.iter().filter(|l| !on_the_line(l)).collect();
    assert!(!marks.is_empty());
    // Each period draws the same strokes, each set in its gaps: the
    // text from 1 past the first gap's start, its baseline 1.3 below the
    // line; the shape 5 past the second gap's start, turned to stand up
    // from the line, its letter's width to the left (along -x).
    assert_eq!(marks.len() % 10, 0, "{}", marks.len());
    for i in 0..10 {
        let start = 30.0 * f64::from(i);
        let text: Vec<_> = marks
            .iter()
            .flat_map(|l| l.iter())
            .filter(|p| p[0] >= start + 10.0 && p[0] < start + 20.0)
            .collect();
        assert!(!text.is_empty(), "the text of period {i}");
        assert!(text.iter().all(|p| p[0] >= start + 11.0 - 1e-6));
        assert!(text.iter().all(|p| p[1] >= -1.3 - 1e-6 && p[1] <= 1.6));
        let shape: Vec<_> = marks
            .iter()
            .flat_map(|l| l.iter())
            .filter(|p| p[0] >= start + 20.0 && p[0] < start + 30.0)
            .collect();
        assert!(!shape.is_empty(), "the shape of period {i}");
        assert!(
            shape
                .iter()
                .all(|p| p[0] >= start + 22.0 - 1e-6 && p[0] <= start + 25.0 + 1e-6),
            "{shape:?}"
        );
        assert!(shape.iter().all(|p| p[1] >= -1e-6 && p[1] <= 3.0));
        // Taller than wide: standing up from the line.
        let top = shape.iter().map(|p| p[1]).fold(0.0, f64::max);
        assert!(top > 1.0, "{top}");
    }

    // The same line type without its elements draws its dashes only.
    let mut plain = d.clone();
    let h = gas(&plain).handle;
    let mut lt = plain.tables.linetypes.get(h).unwrap().clone();
    lt.elements.clear();
    plain.tables_mut().linetypes.insert(lt);
    let drawn = lines(&render(&plain));
    assert_eq!(drawn.len(), 10);
    assert!(drawn.iter().all(|l| on_the_line(l)));
}

#[test]
fn a_shape_file_that_is_not_found_draws_no_shape() {
    let text = String::from_utf8(gas_file())
        .unwrap()
        .replace(BUILTIN_FILE, "nowhere-shapes.shx");
    let read = read(text.as_bytes()).unwrap();
    let drawn = lines(&render(&read.drafting));
    // Only the dashes and the texts: nothing in the shapes' gaps.
    let marks: Vec<_> = drawn
        .iter()
        .filter(|l| !on_the_line(l))
        .flat_map(|l| l.iter())
        .collect();
    assert!(!marks.is_empty());
    assert!(
        marks.iter().all(|p| p[0].rem_euclid(30.0) < 20.0),
        "{marks:?}"
    );
}
