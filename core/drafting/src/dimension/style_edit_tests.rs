// SPDX-License-Identifier: MIT
//! Tests of a dimension style's own variables (mitcad#5031): a variable
//! set on a style redraws its dimensions but one with an override of it,
//! a file's block dropped where the variable is not overridden, values
//! refused in words; the tolerance and limit texts (± for equal
//! deviations, a stacked deviation for unequal ones, the limits instead
//! of the value, DIMTDEC's decimals); the style written to DXF and read
//! back with its new values.

use super::*;
use crate::dimension::layout::{input, value_of};
use crate::dimension::make;
use crate::dimension::style::{set_override, variable_code};
use crate::dimension::value::{DimValue, value_text};
use crate::entity::{Common, EntityKind};
use crate::space::SpaceId;
use crate::tables::DimStyle;

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn code(name: &str) -> u16 {
    variable_code(name).expect("a dimension variable")
}

/// A linear dimension of 10 in the drawing's current style, with a file's
/// block (`block`) and an override of DIMTXT (`own_height`) or not.
fn dimension(d: &mut Drafting, block: bool, own_height: Option<f64>) -> Handle {
    let style = d.tables.current_dim_style;
    let mut dim = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 5.0], Some(0.0), style);
    if block {
        dim.block = Some(Handle(0x7777));
    }
    let mut common = Common::on(d.tables.current_layer);
    if let Some(h) = own_height {
        set_override(
            &mut common.attached,
            code("DIMTXT"),
            Some(&DxfValue::Real(h)),
        );
    }
    d.add(&MODEL, common, EntityKind::Dimension(Box::new(dim)))
        .expect("the model space")
}

fn entity(d: &Drafting, h: Handle) -> &Entity {
    d.model.get(h).expect("in the model space")
}

fn block_of(d: &Drafting, h: Handle) -> Option<Handle> {
    dimension_of(&entity(d, h).kind).and_then(|x| x.block)
}

/// The letters' height a dimension is laid out with, in the drawing's
/// unit.
fn height(d: &Drafting, h: Handle) -> f64 {
    let i = input(d, &MODEL, entity(d, h), None).expect("laid out");
    i.text_height / d.mm_per_unit(&MODEL)
}

/// DIMTXT set on the style: its dimensions are drawn with it, one with an
/// override of it keeps its own; a file's block is dropped only where the
/// variable is not overridden; the same value again changes nothing.
#[test]
fn a_style_s_variable_redraws_its_dimensions() {
    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    let plain = dimension(&mut d, false, None);
    let own = dimension(&mut d, false, Some(5.0));
    let filed = dimension(&mut d, true, None);
    let filed_own = dimension(&mut d, true, Some(5.0));
    let before = d.tables.dim_styles.get(style).unwrap().text_height;
    assert!(near(height(&d, plain), before));

    let redrawn = set_variable(&mut d, style, code("DIMTXT"), &DxfValue::Real(3.5)).unwrap();
    assert_eq!(redrawn, 1, "only the file's dimension without an override");
    assert!(near(
        d.tables.dim_styles.get(style).unwrap().text_height,
        3.5
    ));
    assert!(near(height(&d, plain), 3.5));
    assert!(near(height(&d, own), 5.0));
    assert!(near(height(&d, filed), 3.5));
    assert!(near(height(&d, filed_own), 5.0));
    assert_eq!(block_of(&d, filed), None, "drawn by the layout now");
    assert_eq!(block_of(&d, filed_own), Some(Handle(0x7777)));
    // Measured again with its block dropped.
    let m = dimension_of(&entity(&d, filed).kind).unwrap().measurement;
    assert!(m.is_some_and(|m| near(m, 10.0)), "{m:?}");

    // The same value again: nothing changes.
    let tables = d.tables.clone();
    assert_eq!(
        set_variable(&mut d, style, code("DIMTXT"), &DxfValue::Real(3.5)),
        Ok(0)
    );
    assert!(std::sync::Arc::ptr_eq(&tables, &d.tables));
}

/// A variable without a field of the style goes into its `extra`, and
/// its dimensions write their value by it; DIMDSEP takes its character.
#[test]
fn variables_without_a_field_go_into_extra() {
    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    let h = dimension(&mut d, false, None);
    for (name, value) in [
        ("DIMTOL", DxfValue::Int(1)),
        ("DIMTP", DxfValue::Real(0.1)),
        ("DIMTM", DxfValue::Real(0.1)),
        ("DIMDEC", DxfValue::Int(1)),
        ("DIMTDEC", DxfValue::Int(2)),
    ] {
        set_variable(&mut d, style, code(name), &value).unwrap();
    }
    let s = d.tables.dim_styles.get(style).unwrap();
    assert_eq!(s.extra.get(&71), Some(&DxfValue::Int(1)));
    assert_eq!(s.extra.get(&272), Some(&DxfValue::Int(2)));
    assert_eq!(s.decimals, 1);
    let vars = DimVars::of_entity(&d, entity(&d, h)).unwrap();
    assert!(vars.tolerance);
    assert_eq!(vars.tolerance_decimals, 2);
    assert_eq!(value_of(entity(&d, h), &vars).unwrap().text(), "10 ±0.10");
    assert_eq!(shown_value(&vars, code("DIMTDEC")), Some(DxfValue::Int(2)));

    let sep = code("DIMDSEP");
    let comma = crate::dimension::style::variable_value(sep, ",").unwrap();
    set_variable(&mut d, style, sep, &comma).unwrap();
    assert_eq!(
        d.tables.dim_styles.get(style).unwrap().decimal_separator,
        ','
    );
    let vars = DimVars::of_entity(&d, entity(&d, h)).unwrap();
    assert_eq!(shown_value(&vars, sep), Some(DxfValue::Text(",".into())));
}

/// Values a variable cannot take are refused in words, the style left as
/// it was.
#[test]
fn values_out_of_range_are_refused() {
    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    let tables = d.tables.clone();
    for (name, value) in [
        ("DIMTXT", DxfValue::Real(0.0)),
        ("DIMSCALE", DxfValue::Real(-1.0)),
        ("DIMLFAC", DxfValue::Real(0.0)),
        ("DIMDEC", DxfValue::Text("many".into())),
    ] {
        let refused = set_variable(&mut d, style, code(name), &value);
        assert!(refused.is_err(), "{name}");
    }
    assert!(set_variable(&mut d, style, 999, &DxfValue::Int(1)).is_err());
    assert!(
        set_variable(
            &mut d,
            Handle(0xABCDE),
            code("DIMTXT"),
            &DxfValue::Real(1.0)
        )
        .is_err()
    );
    assert!(std::sync::Arc::ptr_eq(&tables, &d.tables));
    assert_eq!(style_named(&d, "standard"), Some(style));
    assert_eq!(style_named(&d, &style.to_string()), Some(style));
    assert_eq!(style_named(&d, "Nothing"), None);
}

/// The variables of a new style with a tolerance or limits.
fn vars_with(f: impl FnOnce(&mut DimVars)) -> DimVars {
    let mut vars = DimVars::of_style(&DimStyle::iso(Handle(1), "Standard", Handle::NONE));
    f(&mut vars);
    vars
}

fn stacked(main: &str, upper: &str, lower: &str) -> DimValue {
    DimValue {
        main: main.to_string(),
        upper: Some(upper.to_string()),
        lower: Some(lower.to_string()),
        after: String::new(),
    }
}

/// DIMTOL with equal deviations writes ± after the value; unequal ones a
/// stacked deviation, each with its sign; DIMLIM the limits instead of
/// the value; DIMTDEC the deviations' decimals and DIMTZIN their zeros.
#[test]
fn tolerances_and_limits_are_written() {
    // ± for equal deviations.
    let equal = vars_with(|v| {
        v.tolerance = true;
        v.plus = 0.1;
        v.minus = 0.1;
    });
    let t = value_text(40.0, false, "", "", &equal);
    assert_eq!(t.main, "40 ±0.10");
    assert_eq!((t.upper, t.lower), (None, None));
    assert_eq!(value_text(20.0, false, "Ø", "", &equal).main, "Ø20 ±0.10");

    // Stacked for unequal ones: the upper over the lower.
    let unequal = vars_with(|v| {
        v.tolerance = true;
        v.plus = 0.2;
        v.minus = 0.1;
    });
    let t = value_text(40.0, false, "", "", &unequal);
    assert_eq!(t, stacked("40", "+0.20", "-0.10"));
    assert_eq!(t.text(), "40 +0.20/-0.10");
    // A negative DIMTM lies above the value too.
    let above = vars_with(|v| {
        v.tolerance = true;
        v.plus = 0.2;
        v.minus = -0.1;
    });
    assert_eq!(
        value_text(40.0, false, "", "", &above),
        stacked("40", "+0.20", "+0.10")
    );
    // The dimension's own text keeps the stack after the value.
    let own = value_text(40.0, false, "", "<> TYP", &unequal);
    assert_eq!(own.main, "40");
    assert_eq!(own.after, "TYP");
    assert_eq!(own.upper.as_deref(), Some("+0.20"));

    // DIMTDEC 3: three decimals in the deviations, the value's DIMDEC
    // unchanged; DIMTZIN 8 leaves their trailing zeros out.
    let three = vars_with(|v| {
        v.tolerance = true;
        v.plus = 0.1;
        v.minus = 0.05;
        v.tolerance_decimals = 3;
    });
    assert_eq!(
        value_text(40.0, false, "", "", &three),
        stacked("40", "+0.100", "-0.050")
    );
    let trimmed = vars_with(|v| {
        v.tolerance = true;
        v.plus = 0.1;
        v.minus = 0.05;
        v.tolerance_decimals = 3;
        v.tolerance_zeros = 8;
    });
    assert_eq!(
        value_text(40.0, false, "", "", &trimmed),
        stacked("40", "+0.1", "-0.05")
    );
    // No deviation: the value alone.
    let none = vars_with(|v| v.tolerance = true);
    assert_eq!(value_text(40.0, false, "", "", &none).text(), "40");

    // Limits: the upper limit over the lower one, instead of the value.
    let limits = vars_with(|v| {
        v.limits = true;
        v.plus = 0.2;
        v.minus = 0.1;
    });
    let t = value_text(40.0, false, "", "", &limits);
    assert_eq!(t, stacked("", "40.2", "39.9"));
    assert_eq!(t.text(), "40.2/39.9");
    // A diameter's sign before them.
    assert_eq!(
        value_text(20.0, false, "Ø", "", &limits),
        stacked("Ø", "20.2", "19.9")
    );
}

/// The style's new values written as DXF and read back.
#[test]
fn the_style_is_written_to_dxf_with_its_new_values() {
    use crate::dxf::{WriteOptions, read, write_bytes};

    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    for (name, value) in [
        ("DIMTXT", DxfValue::Real(3.5)),
        ("DIMASZ", DxfValue::Real(3.0)),
        ("DIMDEC", DxfValue::Int(3)),
        ("DIMTOL", DxfValue::Int(1)),
        ("DIMTP", DxfValue::Real(0.05)),
        ("DIMTM", DxfValue::Real(0.02)),
        ("DIMTDEC", DxfValue::Int(4)),
    ] {
        set_variable(&mut d, style, code(name), &value).unwrap();
    }
    let name = d.tables.dim_styles.get(style).unwrap().name.clone();
    let bytes = write_bytes(&d, &WriteOptions::default());
    let back = read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
        .drafting;
    let s = back.tables.dim_styles.by_name(&name).expect("the style");
    assert!(near(s.text_height, 3.5));
    assert!(near(s.arrow_size, 3.0));
    assert_eq!(s.decimals, 3);
    let vars = DimVars::of_style(s);
    assert!(vars.tolerance);
    assert!(near(vars.plus, 0.05));
    assert!(near(vars.minus, 0.02));
    assert_eq!(vars.tolerance_decimals, 4);
}
