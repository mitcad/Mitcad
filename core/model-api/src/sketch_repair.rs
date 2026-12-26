// SPDX-License-Identifier: MIT
//! Sketch repair for imported outlines (mitcad#5835,
//! `core/sketch/src/repair.rs`, see `reference/sketch-geometry.md`,
//! "Sketch repair for imported outlines"): `sketch.join_open_ends`,
//! `sketch.close_with_line`, `sketch.remove_duplicates`,
//! `sketch.merge_regions`, `sketch.fit_lines_and_arcs`, `sketch.check` and
//! `sketch.clean_up`. Each is worked out on a copy first: when it would
//! change nothing, the design stays as it is with no undo step and the
//! answer says so (`changed` false); otherwise it is one undo step
//! (`Join Open Ends in Sketch1`).
//!
//! Every place in an answer is given in the sketch's coordinates (`at`)
//! and in the design's (`place`, a notice place `{"kind": "point", "at"}`
//! the application paints and zooms to).

use serde_json::{Value, json};

use super::ApiError;
use super::sketch::report_json;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::sketch::SketchDef;
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::edit::SketchEdit;
use mitcad_model::sketch::geometry::P2;
use mitcad_model::sketch::repair::{
    CleanUpOptions, CleanedUp, ClosedChain, Counts, Duplicate, JoinOptions, Joined, profile_counts,
};
use mitcad_model::sketch::repair_check::{CheckOptions, Checked, Problem, ProblemKind};
use mitcad_model::sketch::repair_fit::{LineArcOptions, LinesAndArcs};
use mitcad_model::sketch::repair_merge::Merged;

const JOIN: &str = "Join Open Ends in {sketch}";
const CLOSE: &str = "Close with a Line in {sketch}";
const DUPLICATES: &str = "Remove Duplicates in {sketch}";
const MERGE: &str = "Merge Regions in {sketch}";
const FIT: &str = "Fit to Lines and Arcs in {sketch}";
const CHECK: &str = "Check Sketch in {sketch}";
const CLEAN_UP: &str = "Clean Up in {sketch}";

/// Clean Up's fields as the command gives them.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct CleanUpFields {
    pub tolerance: Option<f64>,
    pub bridge: Option<f64>,
    pub merge_regions: bool,
    pub fit: bool,
    pub fit_tolerance: Option<f64>,
    pub max_angle: Option<f64>,
    pub keep_originals: bool,
    pub v_carve: bool,
}

/// Join Open Ends' settings, checked.
fn join_options(tolerance: Option<f64>, bridge: Option<f64>) -> Result<JoinOptions, ApiError> {
    let options = JoinOptions {
        tolerance: tolerance.unwrap_or(JoinOptions::default().tolerance),
        bridge,
    };
    options.check().map_err(ApiError)?;
    Ok(options)
}

/// Fit to Lines and Arcs' settings, checked.
fn fit_options(
    tolerance: Option<f64>,
    max_angle: Option<f64>,
    keep_originals: bool,
) -> Result<LineArcOptions, ApiError> {
    let defaults = LineArcOptions::default();
    let options = LineArcOptions {
        tolerance: tolerance.unwrap_or(defaults.tolerance),
        max_angle: max_angle.unwrap_or(defaults.max_angle),
        keep_originals,
    };
    options.check().map_err(ApiError)?;
    Ok(options)
}

/// Runs a repair on a copy, then, when it changes something, on the
/// sketch as one undo step `label`: the editing commands' answer (or
/// `made` empty), `changed` and `repair`, which `describe` makes of the
/// repair's outcome.
fn run<K: Kernel, T, E, C, D>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    label: &str,
    edit: E,
    changed: C,
    describe: D,
) -> Result<Value, ApiError>
where
    E: Fn(&mut SketchEdit<'_>) -> Result<T, String>,
    C: Fn(&T) -> bool,
    D: Fn(&Document<K>, &T) -> Value,
{
    let planned = doc.check_sketch_edit(sketch, label, &edit)?;
    if !changed(&planned) {
        return Ok(json!({
            "made": [],
            "changed": false,
            "repair": describe(&*doc, &planned),
        }));
    }
    let (made, report) = doc.edit_sketch(sketch, label, &edit)?;
    let mut value = report_json(&report, sketch_of(doc, sketch));
    value["changed"] = json!(true);
    value["repair"] = describe(&*doc, &made);
    Ok(value)
}

/// `sketch.join_open_ends`.
pub(super) fn join_open_ends<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: Option<Vec<EntityUid>>,
    tolerance: Option<f64>,
    bridge: Option<f64>,
) -> Result<Value, ApiError> {
    let options = join_options(tolerance, bridge)?;
    run(
        doc,
        sketch,
        JOIN,
        |e| e.join_open_ends(curves.as_deref(), &options),
        Joined::changed,
        |doc, joined| {
            let mut value = joined_json(doc, sketch, joined);
            value["tolerance"] = json!(options.tolerance);
            value["bridge"] = json!(options.bridge);
            value
        },
    )
}

/// `sketch.close_with_line`.
pub(super) fn close_with_line<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curve: EntityUid,
) -> Result<Value, ApiError> {
    run(
        doc,
        sketch,
        CLOSE,
        |e| e.close_with_line(curve),
        |_| true,
        |_, closed: &ClosedChain| {
            json!({
                "line": closed.line.map(curve_name),
                "gap": closed.gap,
                "before": counts_json(&closed.before),
                "after": counts_json(&closed.after),
            })
        },
    )
}

/// `sketch.remove_duplicates`.
pub(super) fn remove_duplicates<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: Option<Vec<EntityUid>>,
) -> Result<Value, ApiError> {
    run(
        doc,
        sketch,
        DUPLICATES,
        |e| e.remove_duplicates(curves.as_deref(), false),
        |removed: &Vec<Duplicate>| !removed.is_empty(),
        |doc, removed| json!({"removed": duplicates_json(doc, sketch, removed)}),
    )
}

/// `sketch.merge_regions`.
pub(super) fn merge_regions<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: Option<Vec<EntityUid>>,
) -> Result<Value, ApiError> {
    run(
        doc,
        sketch,
        MERGE,
        |e| e.merge_regions(curves.as_deref()),
        Merged::changed,
        |_, merged| merged_json(merged),
    )
}

/// `sketch.fit_lines_and_arcs`.
pub(super) fn fit_lines_and_arcs<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: Option<Vec<EntityUid>>,
    tolerance: Option<f64>,
    max_angle: Option<f64>,
    keep_originals: bool,
) -> Result<Value, ApiError> {
    let options = fit_options(tolerance, max_angle, keep_originals)?;
    run(
        doc,
        sketch,
        FIT,
        |e| e.fit_lines_and_arcs(curves.as_deref(), &options),
        |fitted: &LinesAndArcs| !fitted.made.is_empty(),
        |_, fitted| fitted_json(fitted, &options),
    )
}

/// `sketch.check`: nothing changes unless `repair`, which removes exact
/// duplicates and pieces of no length only.
pub(super) fn check<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: Option<Vec<EntityUid>>,
    v_carve: bool,
    repair: bool,
) -> Result<Value, ApiError> {
    let options = CheckOptions { v_carve };
    run(
        doc,
        sketch,
        CHECK,
        |e| e.checked(curves.as_deref(), &options, repair),
        |checked: &Checked| !checked.repaired.is_empty(),
        |doc, checked| {
            let mut value = problems_json(doc, sketch, &checked.problems);
            value["counts"] = counts_json(&checked.counts);
            value["repaired"] = duplicates_json(doc, sketch, &checked.repaired);
            value["v_carve"] = json!(v_carve);
            value
        },
    )
}

/// `sketch.clean_up`.
pub(super) fn clean_up<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: Option<Vec<EntityUid>>,
    fields: CleanUpFields,
) -> Result<Value, ApiError> {
    let options = CleanUpOptions {
        join: join_options(fields.tolerance, fields.bridge)?,
        merge_regions: fields.merge_regions,
        fit: if fields.fit {
            Some(fit_options(
                fields.fit_tolerance,
                fields.max_angle,
                fields.keep_originals,
            )?)
        } else {
            None
        },
        check: CheckOptions {
            v_carve: fields.v_carve,
        },
    };
    run(
        doc,
        sketch,
        CLEAN_UP,
        |e| e.clean_up(curves.as_deref(), &options),
        CleanedUp::changed,
        |doc, cleaned| {
            let mut value = problems_json(doc, sketch, &cleaned.problems);
            value["before"] = counts_json(&cleaned.before);
            value["after"] = counts_json(&cleaned.after);
            value["duplicates"] = duplicates_json(doc, sketch, &cleaned.duplicates);
            value["joined"] = joined_json(doc, sketch, &cleaned.joined);
            value["merged"] = cleaned.merged.as_ref().map_or(Value::Null, merged_json);
            value["fitted"] = match (&cleaned.fitted, &options.fit) {
                (Some(fitted), Some(fit)) => fitted_json(fitted, fit),
                _ => Value::Null,
            };
            value["tolerance"] = json!(options.join.tolerance);
            value["bridge"] = json!(options.join.bridge);
            value
        },
    )
}

/// The sketch's definition; a drawing sketch's while a command edits it
/// under its uid (mitcad#6318).
pub(super) fn sketch_of<K: Kernel>(doc: &Document<K>, sketch: FeatureUid) -> Option<&SketchDef> {
    if let Some(redirect) = doc.sketch_redirect().filter(|r| r.uid == sketch) {
        return Some(&redirect.def);
    }
    match doc.feature(sketch).map(|f| &f.def) {
        Some(FeatureDef::Sketch(def)) => Some(def),
        _ => None,
    }
}

fn curve_name(id: EntityUid) -> String {
    Ref::Curve(id).to_string()
}

fn point_name(id: EntityUid) -> String {
    Ref::Point(id).to_string()
}

/// A place of the sketch in the design: a notice place.
fn place<K: Kernel>(doc: &Document<K>, sketch: FeatureUid, at: P2) -> Value {
    let point = match doc.sketch_output(sketch) {
        Some(output) => match &output.developed {
            Some(developed) => developed.point(at),
            None => output.frame.point(at),
        },
        None => [at[0], at[1], 0.0],
    };
    json!({"kind": "point", "at": point})
}

/// The open and closed outlines of a sketch's own profile curves, as an
/// insert's answer gives them (`outlines`): the application offers Clean
/// Up when one is open.
pub(super) fn outlines_json(def: Option<&SketchDef>) -> Value {
    def.map_or(Value::Null, |def| counts_json(&profile_counts(def)))
}

fn counts_json(counts: &Counts) -> Value {
    json!({"open": counts.open, "closed": counts.closed, "loose_ends": counts.loose_ends})
}

fn joined_json<K: Kernel>(doc: &Document<K>, sketch: FeatureUid, joined: &Joined) -> Value {
    json!({
        "before": counts_json(&joined.before),
        "after": counts_json(&joined.after),
        "joined": joined.joined.iter().map(|j| json!({
            "point": point_name(j.kept),
            // Both points stay where a Coincident holds them together
            // (mitcad#6586).
            "gone": j.held.is_none().then(|| point_name(j.gone)),
            "held": j.held.map(|k| k.to_string()),
            "gap": j.gap,
            "at": j.at,
            "place": place(doc, sketch, j.at),
        })).collect::<Vec<_>>(),
        "bridged": joined.bridged.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
        "wider": joined.wider.iter().map(|g| json!({
            "width": g.width,
            "at": g.at,
            "place": place(doc, sketch, g.at),
            "ends": g.ends.iter().map(|p| point_name(*p)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn duplicates_json<K: Kernel>(doc: &Document<K>, sketch: FeatureUid, list: &[Duplicate]) -> Value {
    json!(
        list.iter()
            .map(|d| json!({
                "curve": curve_name(d.curve),
                "kept": d.kept.map(curve_name),
                "how": d.how.name(),
                "at": d.at,
                "place": place(doc, sketch, d.at),
            }))
            .collect::<Vec<_>>()
    )
}

fn merged_json(merged: &Merged) -> Value {
    json!({
        "groups": merged.groups,
        "outlines": merged.outlines,
        "removed": merged.removed.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
        "pieces": merged.pieces.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
        "branched": merged.branched,
    })
}

fn fitted_json(fitted: &LinesAndArcs, options: &LineArcOptions) -> Value {
    json!({
        "replaced": fitted.replaced.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
        "made": fitted.made.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
        "lines": fitted.lines,
        "arcs": fitted.arcs,
        "circles": fitted.circles,
        "deviation": fitted.deviation,
        "tolerance": options.tolerance,
        "max_angle": options.max_angle,
        "keep_originals": options.keep_originals,
    })
}

/// The problems, each with its place, and how many of each kind are left
/// (the tolerated ones apart).
fn problems_json<K: Kernel>(doc: &Document<K>, sketch: FeatureUid, problems: &[Problem]) -> Value {
    let mut kinds = serde_json::Map::new();
    for kind in ProblemKind::ALL {
        let n = problems
            .iter()
            .filter(|p| p.kind == kind && !p.tolerated)
            .count();
        kinds.insert(kind.name().to_owned(), json!(n));
    }
    let tolerated = problems.iter().filter(|p| p.tolerated).count();
    json!({
        "problems": problems.iter().map(|p| json!({
            "kind": p.kind.name(),
            "message": p.kind.words(),
            "at": p.at,
            "place": place(doc, sketch, p.at),
            "curves": p.curves.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
            "point": p.point.map(point_name),
            "tolerated": p.tolerated,
        })).collect::<Vec<_>>(),
        "kinds": kinds,
        "unresolved": problems.len() - tolerated,
        "tolerated": tolerated,
    })
}
