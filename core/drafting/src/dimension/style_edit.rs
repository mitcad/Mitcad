// SPDX-License-Identifier: MIT
//! A dimension style's own variables changed (mitcad#5031): the model's
//! `drafting_edit_dim_style` and the command line's Dimension Style set a
//! variable of a named style by its DXF name, as Dimension Override sets
//! one on single dimensions.
//!
//! A variable MitCad keeps a field of the style for (DIMTXT, DIMASZ,
//! DIMDEC, …) is set there; the others it draws with (DIMTOL, DIMTP,
//! DIMTM, DIMLIM, DIMTDEC, DIMTZIN, …) go into the style's `extra` by
//! their DXF groups, where a file's are read to and written from. The
//! dimensions of the style are drawn by it ([`super::style::DimVars`]):
//! one without a block (made or edited in MitCad) is drawn again with the
//! new value as it stands; one that still has its file's block, and has
//! no override of the variable, loses that block ([`super::refresh`]) and
//! is drawn by the layout from then on. One with an override of it keeps
//! its look: the override wins.

use super::refresh;
use super::style::{DimVars, dimension_of, number_of, overrides, small, text_of, variable_name};
use crate::entity::Entity;
use crate::handle::Handle;
use crate::space::Drafting;
use crate::store::Store;
use crate::tables::{DimStyle, DxfValue};

/// Whether a value suits its variable, in words when it does not: DIMTXT
/// above 0, DIMSCALE 0 or more, DIMLFAC not 0, every number finite.
fn check(code: u16, value: &DxfValue) -> Result<(), String> {
    let name = variable_name(code).ok_or_else(|| {
        "That is no dimension variable MitCad draws with (DIMTXT, DIMDEC, …).".to_string()
    })?;
    if matches!(code, 3 | 278) {
        return Ok(());
    }
    let Some(n) = number_of(value) else {
        return Err(format!("{name} takes a number."));
    };
    match code {
        140 if n <= 0.0 => Err(format!("{name} must be above 0.")),
        40 if n < 0.0 => Err(format!("{name} must be 0 or more.")),
        144 if n == 0.0 => Err(format!("{name} must not be 0.")),
        _ => Ok(()),
    }
}

/// Sets a variable of a style by its DXF group, without checking it: a
/// field of the style where it has one, else its `extra`.
pub fn set_style_variable(style: &mut DimStyle, code: u16, value: &DxfValue) {
    if code == 3 {
        style.text_format = text_of(value);
        return;
    }
    if code == 278 {
        let c = match value {
            DxfValue::Text(t) => t.chars().next(),
            other => number_of(other).and_then(|n| char::from_u32(n as u32)),
        };
        if let Some(c) = c.filter(|c| !c.is_control()) {
            style.decimal_separator = c;
        }
        return;
    }
    let Some(n) = number_of(value) else {
        return;
    };
    match code {
        40 => style.scale = n,
        41 => style.arrow_size = n,
        42 => style.extension_offset = n,
        43 => style.baseline_spacing = n,
        44 => style.extension_beyond = n,
        140 => style.text_height = n,
        144 => style.length_factor = n,
        147 => style.text_gap = n,
        271 => style.decimals = small(n),
        179 => style.angle_decimals = small(n),
        73 => style.text_inside_horizontal = n != 0.0,
        74 => style.text_outside_horizontal = n != 0.0,
        78 => style.zeros = small(n),
        _ => {
            style.extra.insert(code, value.clone());
        }
    }
}

/// A variable's value as a style's dimensions are drawn with it (its
/// default where the style has none of its own), as `drafting_dim_styles`
/// gives it: a number, the DIMPOST text, the DIMDSEP character.
pub fn shown_value(vars: &DimVars, code: u16) -> Option<DxfValue> {
    let real = |v: f64| Some(DxfValue::Real(v));
    let int = |v: i64| Some(DxfValue::Int(v));
    match code {
        3 => Some(DxfValue::Text(vars.text_format.clone())),
        40 => real(vars.scale),
        41 => real(vars.arrow_size),
        42 => real(vars.extension_offset),
        43 => real(vars.baseline_spacing),
        44 => real(vars.extension_beyond),
        45 => real(vars.rounding),
        47 => real(vars.plus),
        48 => real(vars.minus),
        71 => int(i64::from(vars.tolerance)),
        72 => int(i64::from(vars.limits)),
        73 => int(i64::from(vars.text_inside_horizontal)),
        74 => int(i64::from(vars.text_outside_horizontal)),
        75 => int(i64::from(vars.suppress_first)),
        76 => int(i64::from(vars.suppress_second)),
        78 => int(i64::from(vars.zeros)),
        79 => int(i64::from(vars.angle_zeros)),
        140 => real(vars.text_height),
        144 => real(vars.length_factor),
        147 => real(vars.text_gap),
        179 => int(i64::from(vars.angle_decimals)),
        271 => int(i64::from(vars.decimals)),
        272 => int(i64::from(vars.tolerance_decimals)),
        275 => int(i64::from(vars.angle_unit)),
        277 => int(i64::from(vars.length_unit)),
        278 => Some(DxfValue::Text(vars.decimal_separator.to_string())),
        284 => int(i64::from(vars.tolerance_zeros)),
        _ => None,
    }
}

/// Whether a dimension of `style` still has its file's block and no
/// override of the variable `code`: it is drawn again by the layout.
fn redrawn(e: &Entity, style: Handle, code: u16) -> bool {
    dimension_of(&e.kind).is_some_and(|d| d.style == style && d.block.is_some())
        && !overrides(&e.common.attached)
            .iter()
            .any(|(c, _)| *c == code)
}

/// Drops the file's blocks of a store's dimensions [`redrawn`] names; how
/// many.
fn redraw(store: &mut Store<Entity>, style: Handle, code: u16) -> usize {
    let handles: Vec<Handle> = store
        .iter()
        .filter(|e| redrawn(e, style, code))
        .map(|e| e.handle)
        .collect();
    if handles.is_empty() {
        return 0;
    }
    store.modify_many(&handles, |e| refresh(&mut e.kind))
}

/// Sets the variable `code` (a DXF group of [`super::style::VARIABLES`])
/// of the dimension style `style` to `value`, checked first. The style's
/// dimensions are drawn with the new value: those that still had their
/// file's block and no override of the variable lose it (in the model
/// space, the paper spaces and the named blocks). The number of those is
/// given back; nothing changes when the style has that value already.
pub fn set_variable(
    drafting: &mut Drafting,
    style: Handle,
    code: u16,
    value: &DxfValue,
) -> Result<usize, String> {
    check(code, value)?;
    let Some(old) = drafting.tables.dim_styles.get(style) else {
        return Err("The drawing has no such dimension style.".to_string());
    };
    let mut changed = old.clone();
    set_style_variable(&mut changed, code, value);
    if &changed == old {
        return Ok(0);
    }
    drafting.tables_mut().dim_styles.insert(changed);
    let mut count = redraw(&mut drafting.model, style, code);
    for store in drafting.papers.values_mut() {
        count += redraw(store, style, code);
    }
    let blocks: Vec<Handle> = drafting
        .tables
        .blocks
        .iter()
        .filter(|b| !b.anonymous && b.entities.iter().any(|e| redrawn(e, style, code)))
        .map(|b| b.handle)
        .collect();
    for h in blocks {
        if let Some(b) = drafting.tables_mut().blocks.get_mut(h) {
            count += redraw(&mut b.entities, style, code);
        }
    }
    Ok(count)
}

/// A dimension style by its name (without case) or its handle.
pub fn style_named(drafting: &Drafting, text: &str) -> Option<Handle> {
    let tables = &drafting.tables;
    if let Some(s) = tables.dim_styles.by_name(text.trim()) {
        return Some(s.handle);
    }
    Handle::parse_hex(text.trim()).filter(|h| tables.dim_styles.contains(*h))
}

#[cfg(test)]
#[path = "style_edit_tests.rs"]
mod tests;
