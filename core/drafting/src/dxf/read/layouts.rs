// SPDX-License-Identifier: MIT
//! A file's layouts (mitcad#4748): each paper space read, by its block's
//! name, with its `LAYOUT` object's name and tab order (the `LAYOUT`
//! names its block record, DXF 330 after `AcDbLayout`; the record its
//! block's name), and its paper as its sheet's size (mitcad#5032). A
//! paper space a `LAYOUT` names is a layout also when it is empty
//! (mitcad#5084).

use std::collections::HashMap;

use crate::dxf::{LayoutPaper, LayoutRead};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::space::Drafting;

/// The groups of a `LAYOUT` object after its `AcDbLayout` marker; None
/// for another object.
fn layout_groups(o: &RawObject) -> Option<&[RawGroup]> {
    let at = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim() == "AcDbLayout")?;
    Some(&o.groups[at + 1..])
}

/// A `LAYOUT` object's tab order (DXF 71; 0 where it gives none); None
/// for another object. The writer puts a new layout after the file's
/// (mitcad#5084).
pub(crate) fn layout_tab(o: &RawObject) -> Option<i64> {
    layout_groups(o).map(|rest| integer(rest, 71).unwrap_or(0))
}

/// A `LAYOUT` object's name, tab order and block record.
fn layout_of(o: &RawObject) -> Option<(String, i64, Handle)> {
    let rest = layout_groups(o)?;
    let name = rest.iter().find(|g| g.0 == 1)?.1.trim().to_string();
    let tab = layout_tab(o).unwrap_or(0);
    let record = rest
        .iter()
        .rev()
        .find(|g| g.0 == 330)
        .and_then(|g| Handle::parse_hex(&g.1))?;
    Some((name, tab, record))
}

/// The block records' names by their handles.
fn record_names(d: &Drafting) -> HashMap<Handle, String> {
    let mut out: HashMap<Handle, String> = HashMap::new();
    for o in d.objects.iter().filter(|o| o.kind == "BLOCK_RECORD") {
        if let Some(name) = o.value(2) {
            out.insert(o.handle, name.trim().to_string());
        }
    }
    out
}

/// The `LAYOUT` object of a paper space of a drawing read from a file, by
/// the space's key (its block's name, any case): the one naming the
/// space's block record; None for a paper space MitCad made.
pub fn layout_object<'a>(d: &'a Drafting, key: &str) -> Option<&'a RawObject> {
    let records = record_names(d);
    d.objects.iter().map(|o| &**o).find(|o| {
        o.kind == "LAYOUT"
            && layout_of(o)
                .and_then(|(_, _, record)| records.get(&record))
                .is_some_and(|block| block.eq_ignore_ascii_case(key.trim()))
    })
}

fn number(groups: &[RawGroup], code: i32) -> Option<f64> {
    groups
        .iter()
        .find(|g| g.0 == code)
        .and_then(|g| g.1.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn integer(groups: &[RawGroup], code: i32) -> Option<i64> {
    groups
        .iter()
        .find(|g| g.0 == code)
        .and_then(|g| g.1.trim().parse::<i64>().ok())
}

/// Below this longest side, a paper size of a layout plotted in inches
/// (DXF 72 0) is read in inches: no paper is that small in millimeters.
const INCH_PAPER_MAX: f64 = 60.0;

/// A `LAYOUT` object's paper as its sheet takes it (mitcad#5032): its
/// paper size (DXF 44 and 45, millimeters whatever its units, 72, which
/// say how its margins and scale are measured; a size under 60 each way
/// in a layout plotted in inches, as some writers give it, in inches),
/// turned by its rotation (73, quarter turns: 1 and 3 swap the sides);
/// where it gives no paper size, its limits (10/20 to 11/21, in the
/// drawing's unit). None when it gives neither, or for another object.
/// Its margins (40 to 43) stay with its page setup
/// ([`crate::plot::page_setup`]).
pub fn layout_paper(d: &Drafting, o: &RawObject) -> Option<LayoutPaper> {
    let marker = |name: &str| {
        o.groups
            .iter()
            .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case(name))
    };
    let at = marker("AcDbLayout")?;
    let plot_start = marker("AcDbPlotSettings").map_or(0, |i| (i + 1).min(at));
    let plot = &o.groups[plot_start..at];
    let layout = &o.groups[at + 1..];
    let positive = |code| number(plot, code).filter(|v| *v > 0.0);
    if let (Some(w), Some(h)) = (positive(44), positive(45)) {
        let inches = integer(plot, 72) == Some(0) && w.max(h) < INCH_PAPER_MAX;
        let to_mm = if inches { 25.4 } else { 1.0 };
        let (w, h) = (w * to_mm, h * to_mm);
        let turned = matches!(integer(plot, 73).map(|r| r.rem_euclid(4)), Some(1 | 3));
        let (width, height) = if turned { (h, w) } else { (w, h) };
        return Some(LayoutPaper {
            width,
            height,
            from_limits: false,
        });
    }
    let (x0, y0) = (number(layout, 10)?, number(layout, 20)?);
    let (x1, y1) = (number(layout, 11)?, number(layout, 21)?);
    let width = d.header.units.to_mm(x1 - x0);
    let height = d.header.units.to_mm(y1 - y0);
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return None;
    }
    Some(LayoutPaper {
        width,
        height,
        from_limits: true,
    })
}

/// The layouts of the paper spaces read, in tab order: each paper space a
/// `LAYOUT` names, also an empty one (mitcad#5084), and each other paper
/// space with entities, named by its block (an empty paper space without
/// a `LAYOUT` is none).
pub(super) fn layouts(d: &Drafting, keys: &[String]) -> Vec<LayoutRead> {
    let record_names = record_names(d);
    let mut named: HashMap<String, (String, i64, Option<LayoutPaper>)> = HashMap::new();
    for o in d.objects.iter().filter(|o| o.kind == "LAYOUT") {
        if let Some((name, tab, record)) = layout_of(o)
            && let Some(block) = record_names.get(&record)
        {
            named.insert(block.to_ascii_lowercase(), (name, tab, layout_paper(d, o)));
        }
    }
    let mut out: Vec<LayoutRead> = keys
        .iter()
        .filter(|k| d.papers.contains_key(*k) || named.contains_key(&k.to_ascii_lowercase()))
        .map(|key| {
            let (name, tab, paper) = named
                .get(&key.to_ascii_lowercase())
                .cloned()
                .unwrap_or_else(|| (key.trim_start_matches('*').to_string(), i64::MAX, None));
            LayoutRead {
                key: key.clone(),
                name,
                tab,
                paper,
            }
        })
        .collect();
    out.sort_by_key(|l| l.tab);
    out
}
