// SPDX-License-Identifier: MIT
//! Command scripts with expectations, for `mitcad-cli run` and its tests.
//!
//! A script is a JSON array of steps: commands (`{"cmd": ...}`, see
//! `reference/core.md`), previews (`{"preview": {"cmd": "add_feature", ...}}`,
//! mitcad#2444: the command evaluated as a command panel previews it,
//! nothing committed, its status required to be ok; with
//! `"error_contains"` beside `"preview"`, mitcad#2697, required to be an
//! error containing that text; with `"result"`, mitcad#6251, its report
//! required to contain that value as a query's answer does, below), queries
//! (`{"query": {"query": "report"}}`,
//! mitcad#6052: asked of the document after the steps before it, the answer
//! the step's), expectations (`{"expect": {...}}`) and comments
//! (`{"comment": "..."}`). An expectation checks the document after the
//! steps before it:
//!
//! - `"bodies": n`: the number of bodies at the timeline marker;
//! - `"body": "Body1"` (a name or uid) with any of `"volume"`, `"area"`
//!   (relative `"tolerance"`, default 1e-6), `"faces"`, `"edges"` (counts),
//!   `"has_face"`, `"no_face"` (mitcad#1588), `"has_edge"` and `"no_edge"`
//!   (topological names),
//!   `"min"`, `"max"` (bounding box corners, the same tolerance; a
//!   coordinate given as null is not checked, mitcad#5260),
//!   `"unique_faces": true` (no two of its faces have one name) and
//!   `"max_triangles"` (the most triangles its mesh at 0.1 mm may have);
//! - `"feature": "Fillet1"` (a name or uid) with `"status"` (`ok`,
//!   `warning`, `error`, `suppressed`, `rolled_back`) and `"error_contains"`
//!   (the error, or the warnings of a feature that succeeded with them);
//! - `"parameter": "d3"` with `"value"` (exactly, or within a relative
//!   `"tolerance"` when the step gives one);
//! - `"total_volume"`: the volumes of all bodies added up (relative
//!   `"tolerance"`); with `"body"`, `"bbox": {"min": [x, y, z], "max": […]}`
//!   and `"center": [x, y, z]` (the centre of mass), both within `"tolerance"`
//!   in millimetres;
//! - `"query": {...}` with `"result"`: the query's answer contains the
//!   result (objects: the keys given; arrays: element by element; numbers
//!   within the relative `"tolerance"`, default 1e-6; an `interference`
//!   check's `"pairs"` without `"uncomputed"` also require that every
//!   pair's overlap was computed, mitcad#6392); with `"none"` or
//!   `"some"` (mitcad#1702), no element or at least one element of the
//!   answer (an array, or the array at the key path `"at"` of the answer,
//!   mitcad#5178, mitcad#5614) contains the given value the same way; a spline in the
//!   answer is compared by where it runs with `"runs": {"ends", "through",
//!   "length", "tolerance"}` in its expected geometry (mitcad#1669: in
//!   millimetres, default 1e-6), not by its control points, which the
//!   kernel's approximation makes differ by platform;
//! - `"query": {...}` with `"error_contains"` and no `"feature"`
//!   (mitcad#3345): the query is refused, its error containing the text;
//! - `"command": {...}` with `"error_contains"` (mitcad#3345): the command
//!   is refused, its error containing the text, and leaves the design as
//!   it was (no undo step, every occurrence where it was);
//! - `"sketch": "Sketch1"` (a name or uid) with `"regions"` (its profile
//!   region keys, in any order) and `"dof"` (its degrees of freedom);
//! - components (F6): `"occurrence"` (a path from the root like
//!   `Arm:1/Pin:2`, or an occurrence placed once) with `"body"` measures
//!   the body as that occurrence places it in the design (`volume`,
//!   `area`, `bbox`, `center`, `min`, `max`), of bodies that share the name
//!   the one of the occurrence's component (mitcad#6935); `"instances": n` counts the
//!   visible bodies in the design (every occurrence's) and
//!   `"world_volume"` adds up their volumes.
//! - with `"body"`, `"keep": "<name>"` keeps the body's volume under that
//!   name for later steps of the same script, and `"volume_kept":
//!   "<name>"` expects the volume kept under it (relative `"tolerance"`)
//!   (mitcad#2568: a rigid move of faces on a reported design keeps the
//!   design's own volume, whatever it is); `keep` keeps the body's
//!   bounding box too, and `"scaled": [x, y, z]` beside `volume_kept`
//!   expects the kept body scaled about the origin by those factors
//!   (mitcad#2963): its volume times their product, its box's corners
//!   times them, within the relative `"tolerance"`; `"added": x` beside
//!   `volume_kept` expects the kept volume (scaled) plus x (mitcad#3518);
//! - with `"query"` and `"at": "<key path>"` (object keys and array
//!   indices joined by dots, `"area"`, `"bounds.min.0"`), `"keep"` keeps
//!   the number there under a name and `"value_kept": "<name>"` expects
//!   the number kept under it plus `"added"` (default 0, relative
//!   `"tolerance"`) (mitcad#3518: two rounds added to a reported sheet's
//!   Flat Pattern, whatever its area);
//! - `"explain": [{query}, …]` beside any of these (mitcad#5373): when the
//!   expectation fails, the queries are asked and their answers (each
//!   cut after 8000 characters) added to the failure's message, so that a
//!   failing run shows why (a sheet's diagnostics, a body's faces).

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::prelude::*;
use super::{ApiError, read_json};
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, OccurrenceUid};
use mitcad_model::internal::document::{noted_message, noted_status};
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::geometry::{Curve2, Nurbs, P2};
use mitcad_model::topo::{EdgeName, FaceName, RegionKey};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expectation {
    bodies: Option<usize>,
    body: Option<String>,
    volume: Option<f64>,
    area: Option<f64>,
    tolerance: Option<f64>,
    faces: Option<usize>,
    edges: Option<usize>,
    has_face: Option<FaceName>,
    // Copies a pattern left out (mitcad#1588).
    no_face: Option<FaceName>,
    has_edge: Option<EdgeName>,
    no_edge: Option<EdgeName>,
    // A coordinate given as null is not checked (mitcad#5260).
    min: Option<[Option<f64>; 3]>,
    max: Option<[Option<f64>; 3]>,
    feature: Option<String>,
    status: Option<String>,
    error_contains: Option<String>,
    parameter: Option<String>,
    value: Option<f64>,
    // Transforms, patterns and primitives (F4).
    total_volume: Option<f64>,
    bbox: Option<BoxExpectation>,
    center: Option<[f64; 3]>,
    query: Option<Value>,
    result: Option<Value>,
    // The general sketch (S1).
    sketch: Option<String>,
    regions: Option<Vec<RegionKey>>,
    dof: Option<usize>,
    // Components and occurrences (F6).
    occurrence: Option<String>,
    instances: Option<usize>,
    world_volume: Option<f64>,
    // Thread end chamfers (mitcad#304): no sliver faces.
    min_face_area: Option<f64>,
    // No two faces under one name.
    #[serde(default)]
    unique_faces: bool,
    // Envelopes (mitcad#1271): light bodies.
    max_triangles: Option<usize>,
    // A query's answer, an array (mitcad#1702), or the array at `at`
    // (mitcad#5614): no element / some element contains this.
    none: Option<Value>,
    some: Option<Value>,
    // A body's volume kept for later steps, and compared with (mitcad#2568).
    keep: Option<String>,
    volume_kept: Option<String>,
    // The kept body scaled about the origin by these factors (mitcad#2963).
    scaled: Option<[f64; 3]>,
    // A command that is refused and changes nothing (mitcad#3345).
    command: Option<Value>,
    // A number of a query's answer kept and compared with (mitcad#3518):
    // its key path, the name it was kept under, and what is expected to
    // have been added to it (also beside `volume_kept`).
    at: Option<String>,
    value_kept: Option<String>,
    added: Option<f64>,
    // Queries whose answers a failing expectation adds to its message
    // (mitcad#5373), so that one run says why.
    explain: Option<Vec<Value>>,
}

/// A body's volume and bounding box `"keep"` kept (mitcad#2568,
/// mitcad#2963), or a number of a query's answer (mitcad#3518: in
/// `volume`, without a box).
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeptBody {
    volume: f64,
    bbox: Option<([f64; 3], [f64; 3])>,
}

/// The bodies `"keep"` kept by name in one run of a script (mitcad#2568).
pub(crate) type Kept = BTreeMap<String, KeptBody>;

/// A body's bounding box.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoxExpectation {
    min: [f64; 3],
    max: [f64; 3],
}

fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance * expected.abs().max(1.0)
}

/// An expected box corner as a script writes it, a coordinate left
/// unchecked as `any` (mitcad#5260): `[any, -5.0, 0.0]`.
fn corner_text(corner: &[Option<f64>; 3]) -> String {
    let parts: Vec<String> = corner
        .iter()
        .map(|c| c.map_or_else(|| "any".to_owned(), |v| format!("{v:?}")))
        .collect();
    format!("[{}]", parts.join(", "))
}

/// What a script's commands report beside the design (`mitcad-cli run`
/// prints it before the report): a line for each item a `place_on_plate`
/// took off another plate (mitcad#1595), `Plates: Body1 moved from one to
/// two (count 2)`; empty without one. `results` is [`ScriptApi::run_script`]'s
/// answer.
pub fn script_notes(results: &str) -> String {
    let Ok(Value::Array(results)) = serde_json::from_str::<Value>(results) else {
        return String::new();
    };
    let mut out = String::new();
    for result in &results {
        for moved in result["moved"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "Plates: {}\n",
                super::print_plates::plate_move_text(moved)
            ));
        }
    }
    out
}

/// Scripts of JSON commands run on a document. An extension trait
/// (mitcad#777), so that the api can live in a crate above the model.
pub trait ScriptApi<K: Kernel> {
    /// Runs a script; fails at the first command or expectation that fails.
    /// Returns the results of the commands as a JSON array.
    fn run_script(&mut self, json: &str) -> Result<String, ApiError>;

    /// Runs a script as `run_script` does and, with `times`, appends how
    /// long each step took (`mitcad-cli run --timings`, mitcad#670): one
    /// line per command or expectation, `Timing steps[3] sketch.drag:
    /// 1.25 ms` (an expectation's name is `expect`, with its query's name
    /// when it has one), in the format of the application's
    /// MITCAD_LOG_TIMING lines. With MITCAD_LOG_TIMING on (not `0`) the
    /// script writes `Timing script steps: started` on standard error as
    /// it starts and each step a line as it ends (mitcad#5512), after the
    /// `Timing evaluate` lines of the features it evaluated:
    /// `Timing script steps[3] set_parameter: 2340.87 ms, processor
    /// 2290.11 ms`, the processor time of every thread of the process
    /// during the step (`processor none` on a system without that clock),
    /// so that a timing test sees what each step evaluated and tells its
    /// own work from its waits for a processor.
    fn run_script_timed(
        &mut self,
        json: &str,
        times: Option<&mut String>,
    ) -> Result<String, ApiError>;

    /// Runs a script as `run_script_timed` does and returns each step's
    /// answer in the order of the steps (`mitcad-cli run --answers`,
    /// mitcad#4331): a command's, a preview's or a query's result, None for
    /// a comment or an expectation that holds. `run_script`'s array is these answers
    /// without the Nones.
    fn run_script_steps(
        &mut self,
        json: &str,
        times: Option<&mut String>,
    ) -> Result<Vec<Option<Value>>, ApiError>;
}

impl<K: Kernel> ScriptApi<K> for Document<K> {
    fn run_script(&mut self, json: &str) -> Result<String, ApiError> {
        self.run_script_timed(json, None)
    }

    fn run_script_timed(
        &mut self,
        json: &str,
        times: Option<&mut String>,
    ) -> Result<String, ApiError> {
        let answers = self.run_script_steps(json, times)?;
        Ok(Value::Array(answers.into_iter().flatten().collect()).to_string())
    }

    fn run_script_steps(
        &mut self,
        json: &str,
        mut times: Option<&mut String>,
    ) -> Result<Vec<Option<Value>>, ApiError> {
        let Value::Array(steps) = read_json(json)? else {
            return Err(ApiError("a script is a JSON array of steps".to_owned()));
        };
        // The 2D drafting's dimensions drawn as the sheets' (mitcad#4745),
        // as `command` installs it: the steps run their commands directly,
        // and without it a script's DXF export wrote dimensions without
        // their blocks (mitcad#5033).
        mitcad_model_drawing::annotate::drafting::install();
        let mut results = Vec::new();
        let mut kept = Kept::new();
        if log_steps() {
            // The evaluations logged before it were the design's opening.
            eprintln!("Timing script steps: started");
        }
        for (i, step) in steps.into_iter().enumerate() {
            let fail = |e: ApiError| ApiError(format!("steps[{i}]: {e}"));
            let started = std::time::Instant::now();
            let processor = log_steps()
                .then(mitcad_test_time::process_cpu_time)
                .flatten();
            let name = if let Some(expect) = step.get("expect") {
                let expectation: Expectation = serde_json::from_value(expect.clone())
                    .map_err(|e| fail(ApiError(format!("invalid expectation: {e}"))))?;
                check_expectation(self, &expectation, &mut kept).map_err(fail)?;
                results.push(None);
                match expect.pointer("/query/query").and_then(Value::as_str) {
                    Some(query) => format!("expect {query}"),
                    None => "expect".to_owned(),
                }
            } else if step.get("comment").is_some()
                && step.as_object().is_some_and(|o| o.len() == 1)
            {
                results.push(None);
                continue;
            } else if let Some(command) = step
                .get("preview")
                .filter(|c| c.is_object() && step.get("cmd").is_none())
            {
                // A command panel's preview (mitcad#2444): the add_feature
                // or edit_feature command evaluated as the panel previews
                // it, nothing committed; a preview whose status is not ok
                // fails the script. (A command's own `"preview": true`, as
                // sketch3d.drag takes it, stays the command's.)
                let name = command
                    .get("def")
                    .and_then(|d| d.get("type"))
                    .and_then(Value::as_str)
                    .map_or_else(|| "preview".to_owned(), |t| format!("preview {t}"));
                let answer = DocumentApi::preview(self, &command.to_string()).map_err(fail)?;
                let report = read_json(&answer).map_err(fail)?;
                // A preview that is to fail (mitcad#2697): `"error_contains"`
                // beside it, its status an error containing the text.
                if let Some(part) = step.get("error_contains").and_then(Value::as_str) {
                    let error = report["error"].as_str().unwrap_or_default();
                    if report["status"] != "error" || !error.contains(part) {
                        return Err(fail(ApiError(format!(
                            "expected the preview to fail with “{part}”, its status is {}: {}",
                            report["status"], report["error"]
                        ))));
                    }
                } else if report["status"] != "ok" {
                    return Err(fail(ApiError(format!(
                        "the preview's status is {}: {}",
                        report["status"], report["error"]
                    ))));
                }
                // What the preview's report is to contain (mitcad#6251),
                // as an expectation's query and result.
                if let Some(expected) = step.get("result") {
                    contains(&report, expected, 1e-6, "").map_err(|e| {
                        fail(ApiError(format!("expected {e} in the answer to {command}")))
                    })?;
                }
                results.push(Some(report));
                name
            } else if let Some(query) = asked_query(&step) {
                let name = query
                    .get("query")
                    .and_then(Value::as_str)
                    .map_or_else(|| "query".to_owned(), |q| format!("query {q}"));
                results.push(Some(answer_of(self, query).map_err(fail)?));
                name
            } else {
                let name = step
                    .get("cmd")
                    .and_then(Value::as_str)
                    .unwrap_or("command")
                    .to_owned();
                results.push(Some(self.run_command(step).map_err(fail)?));
                name
            };
            let ms = started.elapsed().as_secs_f64() * 1e3;
            if log_steps() {
                log_step(i, &name, ms, processor);
            }
            if let Some(times) = times.as_deref_mut() {
                times.push_str(&format!("Timing steps[{i}] {name}: {ms:.2} ms\n"));
            }
        }
        Ok(results)
    }
}

/// The query a script step asks (mitcad#6052): `{"query": {...}}` with no
/// `cmd` beside it, so that a command's own field of that name stays the
/// command's.
fn asked_query(step: &Value) -> Option<&Value> {
    step.get("query")
        .filter(|q| q.is_object() && step.get("cmd").is_none())
}

/// The answer to a script step's query, of the document as it is.
fn answer_of<K: Kernel>(doc: &Document<K>, query: &Value) -> Result<Value, ApiError> {
    read_json(&doc.query(&query.to_string())?)
}

/// Whether `MITCAD_LOG_TIMING` (not `0`) asks for a line on standard error
/// per script step (mitcad#5512), as the recompute writes one per
/// evaluated feature.
fn log_steps() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("MITCAD_LOG_TIMING").is_some_and(|v| v != "0" && !v.is_empty())
    })
}

/// A script step's line on standard error: its wall time `ms` and the
/// process's processor time since `processor`, read as the step started.
/// (A log: the translations' message scan passes `eprintln!` texts by.)
fn log_step(i: usize, name: &str, ms: f64, processor: Option<std::time::Duration>) {
    let used = processor.and_then(|start| {
        let now = mitcad_test_time::process_cpu_time()?;
        Some(now.saturating_sub(start).as_secs_f64() * 1e3)
    });
    match used {
        Some(used) => {
            eprintln!("Timing script steps[{i}] {name}: {ms:.2} ms, processor {used:.2} ms")
        }
        None => eprintln!("Timing script steps[{i}] {name}: {ms:.2} ms, processor none"),
    }
}

/// Runs one step of a script as [`ScriptApi::run_script`] does: a
/// command's or a query's result, None for a comment or an expectation that
/// holds (the `run_script` command, mitcad#2245). `kept`: the volumes the
/// script's earlier steps kept.
pub(crate) fn run_step<K: Kernel>(
    doc: &mut Document<K>,
    step: Value,
    kept: &mut Kept,
) -> Result<Option<Value>, ApiError> {
    if let Some(expect) = step.get("expect") {
        let expectation: Expectation = serde_json::from_value(expect.clone())
            .map_err(|e| ApiError(format!("invalid expectation: {e}")))?;
        check_expectation(doc, &expectation, kept)?;
        return Ok(None);
    }
    if step.get("comment").is_some() && step.as_object().is_some_and(|o| o.len() == 1) {
        return Ok(None);
    }
    if let Some(query) = asked_query(&step) {
        return answer_of(doc, query).map(Some);
    }
    doc.run_command(step).map(Some)
}

/// An expectation checked; a failure carries the answers to its
/// `"explain"` queries (mitcad#5373).
fn check_expectation<K: Kernel>(
    doc: &mut Document<K>,
    expect: &Expectation,
    kept: &mut Kept,
) -> Result<(), ApiError> {
    let checked = check_refused(doc, expect)
        .and_then(|()| doc.check(expect))
        .and_then(|()| doc.check_kept(expect, kept));
    let (mut message, queries) = match (checked, &expect.explain) {
        (Err(ApiError(message)), Some(queries)) => (message, queries),
        (checked, _) => return checked,
    };
    for query in queries {
        let mut answer = match doc.query(&query.to_string()) {
            Ok(answer) => answer,
            Err(e) => format!("refused: {}", e.0),
        };
        if let Some((cut, _)) = answer.char_indices().nth(8000) {
            answer.truncate(cut);
            answer.push('…');
        }
        message.push_str(&format!("\n  the answer to {query}: {answer}"));
    }
    Err(ApiError(message))
}

/// An expectation's `"command"` (mitcad#3345): the command is refused, its
/// error containing `"error_contains"`, and the design stays as it was (no
/// undo step, every occurrence's placement the same). Nothing without one.
fn check_refused<K: Kernel>(doc: &mut Document<K>, expect: &Expectation) -> Result<(), ApiError> {
    let Some(command) = &expect.command else {
        return Ok(());
    };
    let fail = |message: String| Err(ApiError(format!("expected {message}")));
    let placements = |doc: &Document<K>| -> Vec<_> {
        doc.assembly()
            .occurrences
            .iter()
            .map(|o| (o.uid, doc.placement(o.uid)))
            .collect()
    };
    let depth = doc.undo_depth();
    let before = placements(doc);
    let error = match doc.run_command(command.clone()) {
        Ok(answer) => return fail(format!("{command} to be refused, got {answer}")),
        Err(e) => e.0,
    };
    if let Some(part) = &expect.error_contains
        && !error.contains(part.as_str())
    {
        return fail(format!(
            "the refusal of {command} to contain “{part}”, got “{error}”"
        ));
    }
    if doc.undo_depth() != depth {
        return fail(format!("no undo step from the refused {command}"));
    }
    if placements(doc) != before {
        return fail(format!(
            "every occurrence where it was after the refused {command}"
        ));
    }
    Ok(())
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait ScriptLocal<K: Kernel> {
    fn check(&self, expect: &Expectation) -> Result<(), ApiError>;

    /// The path from the root to an occurrence given by its path
    /// (`Arm:1/Pin:2`, `O1/O4`), or by its uid or name when its component
    /// is placed once.
    fn instance_path(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError>;

    /// Which of the bodies `named` as an expectation's `body` it means:
    /// with an `occurrence` the one of that occurrence's component, as
    /// bodies of different components may share a name (mitcad#6935),
    /// otherwise the first.
    fn body_meant(&self, named: &[BodyUid], expect: &Expectation) -> Option<BodyUid>;

    /// `instances` and `world_volume`: the visible bodies as placed.
    fn check_instances(&self, expect: &Expectation) -> Result<(), ApiError>;

    /// The profile regions and degrees of freedom of a sketch.
    fn check_sketch(&self, wanted: &str, expect: &Expectation) -> Result<(), ApiError>;

    /// `keep` and `volume_kept` (mitcad#2568): a body's volume compared
    /// with the one kept under a name, then kept under a name.
    fn check_kept(&self, expect: &Expectation, kept: &mut Kept) -> Result<(), ApiError>;

    /// `at` with `keep` and `value_kept` (mitcad#3518): the number at a key
    /// path of a query's answer compared with the one kept under a name
    /// plus `added`, then kept under a name.
    fn check_kept_value(&self, expect: &Expectation, kept: &mut Kept) -> Result<(), ApiError>;
}

impl<K: Kernel> ScriptLocal<K> for Document<K> {
    fn check(&self, expect: &Expectation) -> Result<(), ApiError> {
        let fail = |message: String| Err(ApiError(format!("expected {message}")));
        let bodies = self.bodies();
        if let Some(count) = expect.bodies
            && bodies.len() != count
        {
            let names: Vec<_> = bodies.iter().map(|b| b.name.as_str()).collect();
            if names.is_empty() {
                return fail(format!("{count} bodies, got none"));
            }
            return fail(format!(
                "{count} bodies, got {}: {}",
                bodies.len(),
                names.join(", ")
            ));
        }
        if let Some(total) = expect.total_volume {
            let tolerance = expect.tolerance.unwrap_or(1e-6);
            let mut sum = 0.0;
            for body in &bodies {
                let mass = self
                    .kernel()
                    .mass_properties(body.shape)
                    .map_err(|e| ApiError(format!("{}: {e}", body.name)))?;
                sum += mass.volume;
            }
            if !close(sum, total, tolerance) {
                return fail(format!("a total volume of {total}, got {sum}"));
            }
        }
        self.check_instances(expect)?;
        if let Some(wanted) = &expect.body {
            let named: Vec<BodyUid> = bodies
                .iter()
                .filter(|b| &b.name == wanted || &b.uid.to_string() == wanted)
                .map(|b| b.uid)
                .collect();
            let uid = self.body_meant(&named, expect);
            let Some(body) = bodies.iter().find(|b| Some(b.uid) == uid) else {
                return fail(format!("a body {wanted}"));
            };
            let kernel = self.kernel();
            let error = |e: mitcad_model::kernel::KernelError| ApiError(format!("{wanted}: {e}"));
            let tolerance = expect.tolerance.unwrap_or(1e-6);
            // With an occurrence, the body as that occurrence places it.
            let placed;
            let shape = match &expect.occurrence {
                Some(occurrence) => {
                    let path = self.instance_path(occurrence)?;
                    let component = self
                        .assembly()
                        .occurrence(*path.last().expect("not empty"))
                        .map(|o| o.component);
                    if component.is_none() || component != self.body_component(body.uid) {
                        return fail(format!(
                            "{wanted} to be a body of the component of {occurrence}"
                        ));
                    }
                    placed = kernel
                        .transform_shape(body.shape, &self.path_transform(&path), None)
                        .map_err(error)?;
                    &placed
                }
                None => body.shape,
            };
            let body = mitcad_model::BodyView {
                uid: body.uid,
                name: body.name.clone(),
                shape,
            };
            if expect.volume.is_some() || expect.area.is_some() {
                let mass = kernel.mass_properties(body.shape).map_err(error)?;
                if let Some(volume) = expect.volume.filter(|v| !close(mass.volume, *v, tolerance)) {
                    return fail(format!(
                        "{wanted} to have volume {volume}, got {}",
                        mass.volume
                    ));
                }
                if let Some(area) = expect.area.filter(|a| !close(mass.area, *a, tolerance)) {
                    return fail(format!("{wanted} to have area {area}, got {}", mass.area));
                }
            }
            if let Some(center) = expect.center {
                let mass = kernel.mass_properties(body.shape).map_err(error)?;
                if (0..3).any(|i| (mass.center[i] - center[i]).abs() > tolerance) {
                    return fail(format!(
                        "{wanted} to have its center at {center:?}, got {:?}",
                        mass.center
                    ));
                }
            }
            if let Some(expected) = &expect.bbox {
                let actual = kernel.bounding_box(body.shape).map_err(error)?;
                let near =
                    |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= tolerance);
                if !actual.is_some_and(|b| near(b.min, expected.min) && near(b.max, expected.max)) {
                    return fail(format!(
                        "{wanted} to have the box {:?} .. {:?}, got {actual:?}",
                        expected.min, expected.max
                    ));
                }
            }
            if let Some(count) = expect.faces {
                let actual = kernel.face_count(body.shape).map_err(error)?;
                if actual != count {
                    return fail(format!("{wanted} to have {count} faces, got {actual}"));
                }
            }
            if let Some(count) = expect.edges {
                let actual = kernel.edge_count(body.shape).map_err(error)?;
                if actual != count {
                    return fail(format!("{wanted} to have {count} edges, got {actual}"));
                }
            }
            if let Some(face) = &expect.has_face
                && kernel.count_faces(body.shape, face).map_err(error)? == 0
            {
                return fail(format!("{wanted} to have a face {face}"));
            }
            if let Some(face) = &expect.no_face
                && kernel.count_faces(body.shape, face).map_err(error)? > 0
            {
                return fail(format!("{wanted} to have no face {face}"));
            }
            if let Some(least) = expect.min_face_area {
                let faces = kernel.faces(body.shape).map_err(error)?;
                if let Some(small) = faces.iter().find(|f| f.area < least) {
                    return fail(format!(
                        "every face of {wanted} to have an area of {least} or more, got {} for {:?}",
                        small.area, small.names
                    ));
                }
            }
            if expect.unique_faces {
                let faces = kernel.faces(body.shape).map_err(error)?;
                let mut names: Vec<&String> = faces.iter().flat_map(|f| &f.names).collect();
                names.sort_unstable();
                if let Some(double) = names.windows(2).find(|two| two[0] == two[1]) {
                    return fail(format!(
                        "every face of {wanted} to have names of its own, got two faces {}",
                        double[0]
                    ));
                }
            }
            if let Some(most) = expect.max_triangles {
                let tolerance = mitcad_model::exchange::MeshTolerance {
                    deviation: 0.1,
                    angle: 0.5,
                    face_triangles: 0,
                    max_edge: 0.0,
                };
                let count = kernel
                    .triangle_mesh(body.shape, &tolerance)
                    .map_err(error)?
                    .triangles
                    .len();
                if count > most {
                    return fail(format!(
                        "{wanted} to have at most {most} triangles, got {count}"
                    ));
                }
            }
            if let Some(edge) = &expect.has_edge
                && kernel.count_edges(body.shape, edge) == 0
            {
                return fail(format!("{wanted} to have an edge {edge}"));
            }
            if let Some(edge) = &expect.no_edge
                && kernel.count_edges(body.shape, edge) != 0
            {
                return fail(format!("{wanted} to have no edge {edge}"));
            }
            if expect.min.is_some() || expect.max.is_some() {
                let Some(bounds) = kernel.bounding_box(body.shape).map_err(error)? else {
                    return fail(format!("{wanted} to have a bounding box"));
                };
                for (corner, expected, actual) in [
                    ("min", expect.min, bounds.min),
                    ("max", expect.max, bounds.max),
                ] {
                    if let Some(expected) = expected
                        && (0..3)
                            .any(|i| expected[i].is_some_and(|e| !close(actual[i], e, tolerance)))
                    {
                        return fail(format!(
                            "{wanted} to have bounding box {corner} {}, got {actual:?}",
                            corner_text(&expected)
                        ));
                    }
                }
            }
        }
        if let Some(wanted) = &expect.feature {
            // A name several features share is refused with their uids
            // (mitcad#1107).
            let Some(entry) = self.feature_by_text(wanted, None)? else {
                return fail(format!("a feature {wanted}"));
            };
            let status = self.status(entry.uid);
            let warnings = self.warnings(entry.uid);
            let text = noted_status(status, warnings, self.import_note(entry.uid));
            let message =
                noted_message(status, warnings, self.import_note(entry.uid)).unwrap_or_default();
            if let Some(expected) = expect.status.as_ref().filter(|s| s.as_str() != text) {
                return fail(format!("{wanted} to be {expected}, got {text} {message}"));
            }
            if let Some(part) = &expect.error_contains
                && !message.contains(part.as_str())
            {
                return fail(format!(
                    "the error of {wanted} to contain “{part}”, got “{message}”"
                ));
            }
        }
        // A query that is refused (mitcad#3345): `error_contains` without a
        // feature or a command is its error's.
        let refused = expect
            .error_contains
            .as_ref()
            .filter(|_| expect.feature.is_none() && expect.command.is_none());
        if let (Some(query), Some(part)) = (&expect.query, refused) {
            match self.query(&query.to_string()) {
                Ok(answer) => return fail(format!("{query} to be refused, got {answer}")),
                Err(e) if !e.0.contains(part.as_str()) => {
                    return fail(format!(
                        "the refusal of {query} to contain “{part}”, got “{}”",
                        e.0
                    ));
                }
                Err(_) => {}
            }
        } else if let Some(query) = &expect.query {
            let answer: Value = serde_json::from_str(&self.query(&query.to_string())?)
                .expect("queries answer JSON");
            if let Some(expected) = &expect.result {
                contains(&answer, expected, expect.tolerance.unwrap_or(1e-6), "")
                    .map_err(|e| ApiError(format!("expected {e} in the answer to {query}")))?;
                // Expected pairs of an interference check are all of them: a
                // pair it could not compute is no pair without an overlap
                // (mitcad#6392).
                if query["query"] == "interference"
                    && expected.get("pairs").is_some()
                    && expected.get("uncomputed").is_none()
                    && let Some(uncomputed) = answer.get("uncomputed")
                {
                    return fail(format!(
                        "every pair's overlap computed, got {uncomputed} without one in the \
                         answer to {query}"
                    ));
                }
            }
            let tolerance = expect.tolerance.unwrap_or(1e-6);
            // With `at` beside `none` or `some` (mitcad#5178, mitcad#5614:
            // `glyphs.1.arrows`, the `timeline` query's `features`), the array
            // at that key path of the answer, else the answer itself.
            let listed = match &expect.at {
                Some(at) if listed_at(expect) => {
                    match value_at(&answer, at).filter(|value| value.is_array()) {
                        Some(list) => list,
                        None => return fail(format!("an array at {at} in the answer to {query}")),
                    }
                }
                _ => &answer,
            };
            let elements = listed.as_array().map(Vec::as_slice).unwrap_or_default();
            let holds = |wanted: &Value| {
                elements
                    .iter()
                    .filter(|element| contains(element, wanted, tolerance, "").is_ok())
                    .count()
            };
            if let Some(wanted) = &expect.none {
                let found = holds(wanted);
                if found > 0 {
                    return fail(format!(
                        "no element with {wanted} in the answer to {query}, got {found}"
                    ));
                }
            }
            if let Some(wanted) = &expect.some
                && holds(wanted) == 0
            {
                return fail(format!(
                    "an element with {wanted} in the answer to {query}, got none of {}",
                    elements.len()
                ));
            }
        }
        if let Some(name) = &expect.parameter {
            let parameters = self.parameters();
            let Some(id) = parameters.find(name) else {
                return fail(format!("a parameter {name}"));
            };
            let actual = parameters.value(id).unwrap_or(f64::NAN);
            // Exact unless the step gives a relative `"tolerance"` (a length
            // on a curved face the kernel sums numerically).
            let tolerance = expect.tolerance.unwrap_or(1e-12);
            if let Some(value) = expect.value.filter(|v| !close(actual, *v, tolerance)) {
                return fail(format!("{name} = {value}, got {actual}"));
            }
        }
        if let Some(wanted) = &expect.sketch {
            self.check_sketch(wanted, expect)?;
        }
        Ok(())
    }

    fn instance_path(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError> {
        let a = self.assembly();
        if let Some(path) = a.find_path(text).filter(|p| !p.is_empty()) {
            return Ok(path);
        }
        let uid = self.occurrence_ref(text)?;
        let component = a.occurrence(uid).map(|o| o.component).expect("found");
        let mut paths: Vec<_> = a
            .paths_to(component)
            .into_iter()
            .filter(|p| p.last() == Some(&uid))
            .collect();
        match paths.len() {
            1 => Ok(paths.remove(0)),
            0 => Err(ApiError(format!("{text} is not placed in the design"))),
            _ => Err(ApiError(format!(
                "{text} is placed more than once; give its path from the root"
            ))),
        }
    }

    fn body_meant(&self, named: &[BodyUid], expect: &Expectation) -> Option<BodyUid> {
        // An occurrence that is not found is reported by the check itself.
        let component = expect
            .occurrence
            .as_ref()
            .and_then(|text| self.instance_path(text).ok())
            .and_then(|path| self.assembly().occurrence(*path.last()?))
            .map(|o| o.component);
        named
            .iter()
            .copied()
            .find(|uid| component.is_some() && self.body_component(*uid) == component)
            .or_else(|| named.first().copied())
    }

    fn check_instances(&self, expect: &Expectation) -> Result<(), ApiError> {
        if expect.instances.is_none() && expect.world_volume.is_none() {
            return Ok(());
        }
        let shown: Vec<_> = self.instances().into_iter().filter(|i| i.visible).collect();
        if let Some(count) = expect.instances
            && shown.len() != count
        {
            let names: Vec<String> = shown
                .iter()
                .map(|i| format!("{}/{}", i.path_name, i.name))
                .collect();
            return Err(ApiError(format!(
                "expected {count} visible bodies in the design, got {}: {}",
                shown.len(),
                names.join(", ")
            )));
        }
        if let Some(total) = expect.world_volume {
            let tolerance = expect.tolerance.unwrap_or(1e-6);
            let mut sum = 0.0;
            for i in &shown {
                let shape = self.body_shape(i.body).expect("at the marker");
                // A rigid motion keeps the volume.
                sum += self
                    .kernel()
                    .mass_properties(shape)
                    .map_err(|e| ApiError(format!("{}: {e}", i.name)))?
                    .volume;
            }
            if !close(sum, total, tolerance) {
                return Err(ApiError(format!(
                    "expected a volume of {total} in the design, got {sum}"
                )));
            }
        }
        Ok(())
    }

    fn check_sketch(&self, wanted: &str, expect: &Expectation) -> Result<(), ApiError> {
        let fail = |message: String| Err(ApiError(format!("expected {message}")));
        // The sketch of a name it shares with other features (its extrude,
        // mitcad#1107).
        let is_sketch = |def: &FeatureDef| matches!(def, FeatureDef::Sketch(_));
        let Some(entry) = self.feature_by_text(wanted, Some(&is_sketch))? else {
            return fail(format!("a sketch {wanted}"));
        };
        if let Some(regions) = &expect.regions {
            let Some(output) = self.sketch_output(entry.uid) else {
                return fail(format!("{wanted} to be an evaluated sketch"));
            };
            let mut actual: Vec<String> =
                output.regions.iter().map(|r| r.key.to_string()).collect();
            let mut expected: Vec<String> = regions.iter().map(ToString::to_string).collect();
            actual.sort();
            expected.sort();
            if actual != expected {
                return fail(format!(
                    "{wanted} to have the regions {expected:?}, got {actual:?}"
                ));
            }
        }
        if let Some(dof) = expect.dof {
            let Some(output) = self.sketch_output(entry.uid) else {
                return fail(format!("{wanted} to be an evaluated sketch"));
            };
            let actual = output.status().dof;
            if actual != dof {
                return fail(format!(
                    "{wanted} to have {dof} degrees of freedom, got {actual}"
                ));
            }
        }
        Ok(())
    }

    fn check_kept(&self, expect: &Expectation, kept: &mut Kept) -> Result<(), ApiError> {
        let fail = |message: String| Err(ApiError(format!("expected {message}")));
        if listed_at(expect) {
            // `at` names the array `some` or `none` looks in (mitcad#5178,
            // mitcad#5614); otherwise it keeps or compares a number.
            return Ok(());
        }
        if expect.at.is_some() || expect.value_kept.is_some() {
            return self.check_kept_value(expect, kept);
        }
        if expect.added.is_some() && expect.volume_kept.is_none() {
            return fail("\"added\" beside \"volume_kept\" or \"value_kept\"".to_owned());
        }
        if expect.keep.is_none() && expect.volume_kept.is_none() {
            return Ok(());
        }
        let Some(wanted) = &expect.body else {
            return fail("a body to keep or compare the volume of".to_owned());
        };
        let bodies = self.bodies();
        let named: Vec<BodyUid> = bodies
            .iter()
            .filter(|b| &b.name == wanted || &b.uid.to_string() == wanted)
            .map(|b| b.uid)
            .collect();
        let uid = self.body_meant(&named, expect);
        let Some(body) = bodies.iter().find(|b| Some(b.uid) == uid) else {
            return fail(format!("a body {wanted}"));
        };
        let before = match &expect.volume_kept {
            Some(name) => match kept.get(name) {
                Some(&body) => Some((name, body)),
                None => return fail(format!("a volume kept as {name} by an earlier step")),
            },
            None => None,
        };
        if expect.scaled.is_some() && before.is_none() {
            return fail("\"scaled\" beside \"volume_kept\"".to_owned());
        }
        let error = |e: mitcad_model::kernel::KernelError| ApiError(format!("{wanted}: {e}"));
        let volume = self
            .kernel()
            .mass_properties(body.shape)
            .map_err(error)?
            .volume;
        let bbox = self
            .kernel()
            .bounding_box(body.shape)
            .map_err(error)?
            .map(|b| (b.min, b.max));
        let tolerance = expect.tolerance.unwrap_or(1e-6);
        if let Some((name, before)) = before {
            let factors = expect.scaled.unwrap_or([1.0; 3]);
            let added = expect.added.unwrap_or(0.0);
            let expected = before.volume * factors.iter().product::<f64>() + added;
            if !close(volume, expected, tolerance) {
                let plus = expect
                    .added
                    .map_or_else(String::new, |a| format!(" plus {a}"));
                return fail(format!(
                    "{wanted} to have the volume kept as {name} times {}{plus}, {expected}, \
                     got {volume}",
                    factors.iter().product::<f64>()
                ));
            }
            if expect.scaled.is_some() {
                let Some((min, max)) = before.bbox else {
                    return fail(format!("a box kept as {name}"));
                };
                let scale = |p: [f64; 3]| std::array::from_fn::<f64, 3, _>(|i| p[i] * factors[i]);
                let (min, max) = (scale(min), scale(max));
                let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| close(a[i], b[i], tolerance));
                if !bbox.is_some_and(|(a, b)| near(a, min) && near(b, max)) {
                    return fail(format!(
                        "{wanted} to have the box kept as {name} scaled by {factors:?}, \
                         {min:?} .. {max:?}, got {bbox:?}"
                    ));
                }
            }
        }
        if let Some(name) = &expect.keep {
            kept.insert(name.clone(), KeptBody { volume, bbox });
        }
        Ok(())
    }

    fn check_kept_value(&self, expect: &Expectation, kept: &mut Kept) -> Result<(), ApiError> {
        let fail = |message: String| Err(ApiError(format!("expected {message}")));
        let (Some(query), Some(at)) = (&expect.query, &expect.at) else {
            return fail("\"query\" and \"at\" to keep or compare a number of".to_owned());
        };
        if expect.volume_kept.is_some() || expect.scaled.is_some() {
            return fail(
                "\"value_kept\" beside \"at\", not \"volume_kept\" or \"scaled\"".to_owned(),
            );
        }
        if expect.keep.is_none() && expect.value_kept.is_none() {
            return fail("\"keep\" or \"value_kept\" beside \"at\"".to_owned());
        }
        let answer: Value =
            serde_json::from_str(&self.query(&query.to_string())?).expect("queries answer JSON");
        let Some(number) = value_at(&answer, at).and_then(Value::as_f64) else {
            return fail(format!("a number at {at} in the answer to {query}"));
        };
        if let Some(name) = &expect.value_kept {
            let Some(before) = kept.get(name) else {
                return fail(format!("a value kept as {name} by an earlier step"));
            };
            let added = expect.added.unwrap_or(0.0);
            let expected = before.volume + added;
            if !close(number, expected, expect.tolerance.unwrap_or(1e-6)) {
                return fail(format!(
                    "{at} of {query} to be the value kept as {name} plus {added}, {expected}, \
                     got {number}"
                ));
            }
        }
        if let Some(name) = &expect.keep {
            kept.insert(
                name.clone(),
                KeptBody {
                    volume: number,
                    bbox: None,
                },
            );
        }
        Ok(())
    }
}

/// Whether a step's `at` names the array its `some` or `none` looks in
/// (mitcad#5178, mitcad#5614), not a number to keep or compare.
fn listed_at(expect: &Expectation) -> bool {
    expect.at.is_some()
        && (expect.some.is_some() || expect.none.is_some())
        && expect.keep.is_none()
        && expect.value_kept.is_none()
}

/// The value at a key path of a query's answer: object keys and array
/// indices, joined by dots (`bounds.min.0`).
fn value_at<'a>(answer: &'a Value, at: &str) -> Option<&'a Value> {
    at.split('.').try_fold(answer, |value, key| match value {
        Value::Array(items) => key.parse::<usize>().ok().and_then(|i| items.get(i)),
        _ => value.get(key),
    })
}

/// Checks that `actual` contains `expected`; the error names the first
/// difference by its path (`bodies[0].volume`).
fn contains(actual: &Value, expected: &Value, tolerance: f64, path: &str) -> Result<(), String> {
    let at = |key: &dyn std::fmt::Display| {
        if path.is_empty() {
            key.to_string()
        } else {
            format!("{path}.{key}")
        }
    };
    let here = if path.is_empty() { "the answer" } else { path };
    match (actual, expected) {
        (Value::Number(a), Value::Number(e)) => {
            let (a, e) = (
                a.as_f64().unwrap_or(f64::NAN),
                e.as_f64().unwrap_or(f64::NAN),
            );
            if close(a, e, tolerance) {
                Ok(())
            } else {
                Err(format!("{here} = {e}, got {a}"))
            }
        }
        (Value::Object(a), Value::Object(e)) => {
            for (key, value) in e {
                if key == "runs" {
                    runs(a, value, &at(key))?;
                    continue;
                }
                let Some(found) = a.get(key) else {
                    return Err(format!("{} (missing)", at(key)));
                };
                contains(found, value, tolerance, &at(key))?;
            }
            Ok(())
        }
        (Value::Array(a), Value::Array(e)) => {
            if a.len() != e.len() {
                // What it holds, so that a failing run says why (an
                // answer's diagnostics, mitcad#2883), its start only.
                let mut got = actual.to_string();
                if let Some((cut, _)) = got.char_indices().nth(600) {
                    got.truncate(cut);
                    got.push('…');
                }
                return Err(format!(
                    "{here} with {} items, got {}: {got}",
                    e.len(),
                    a.len()
                ));
            }
            for (i, (found, value)) in a.iter().zip(e).enumerate() {
                contains(found, value, tolerance, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (a, e) if a == e => Ok(()),
        (a, e) => Err(format!("{here} = {e}, got {a}")),
    }
}

/// Where a spline runs (`"runs"` in an expected spline geometry,
/// mitcad#1669): its ends (in either order), points it passes through and
/// its length, all within `"tolerance"` millimetres (default 1e-6).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Runs {
    ends: Option<[P2; 2]>,
    #[serde(default)]
    through: Vec<P2>,
    length: Option<f64>,
    tolerance: Option<f64>,
}

/// Checks `"runs"` against a spline geometry as the `sketch` and
/// `plane_geometry` queries answer it (`degree`, `control`, `weights`,
/// `knots`): where the curve runs, not its control points, knots or
/// weights. A spline the kernel approximated (an intersection of two
/// surfaces) has other control points on another platform, on the same
/// path.
fn runs(
    geometry: &serde_json::Map<String, Value>,
    expected: &Value,
    path: &str,
) -> Result<(), String> {
    let expected: Runs = serde_json::from_value(expected.clone())
        .map_err(|e| format!("{path} as ends, through, length and tolerance ({e})"))?;
    let Some(spline) = answered_spline(geometry) else {
        return Err(format!(
            "{path}: a spline's geometry (degree, control, weights, knots), got {}",
            Value::Object(geometry.clone())
        ));
    };
    let length = spline_length(&spline);
    let curve = Curve2::Nurbs(spline);
    let tolerance = expected.tolerance.unwrap_or(1e-6);
    let distance = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]);
    if let Some([a, b]) = expected.ends {
        let Some((start, end)) = curve.ends() else {
            return Err(format!("{path}.ends = {a:?} and {b:?}, got a closed curve"));
        };
        let near = |p: P2, q: P2| distance(p, q) <= tolerance;
        if !((near(start, a) && near(end, b)) || (near(start, b) && near(end, a))) {
            return Err(format!(
                "{path}.ends = {a:?} and {b:?} within {tolerance} mm, got {start:?} and {end:?}"
            ));
        }
    }
    for (i, point) in expected.through.iter().enumerate() {
        let (_, off) = curve.closest(*point);
        if off > tolerance {
            return Err(format!(
                "{path}.through[{i}] = {point:?} within {tolerance} mm, got {off} mm off the curve"
            ));
        }
    }
    if let Some(wanted) = expected.length
        && (length - wanted).abs() > tolerance
    {
        return Err(format!(
            "{path}.length = {wanted} within {tolerance} mm, got {length}"
        ));
    }
    Ok(())
}

/// The spline of an answered geometry; None when it is not one, or its
/// knots do not fit its control points.
fn answered_spline(geometry: &serde_json::Map<String, Value>) -> Option<Nurbs> {
    let degree = usize::try_from(geometry.get("degree")?.as_u64()?).ok()?;
    let control: Vec<P2> = serde_json::from_value(geometry.get("control")?.clone()).ok()?;
    let knots: Vec<f64> = serde_json::from_value(geometry.get("knots")?.clone()).ok()?;
    let weights: Vec<f64> = match geometry.get("weights") {
        Some(weights) => serde_json::from_value(weights.clone()).ok()?,
        None => Vec::new(),
    };
    let fits = degree >= 1
        && control.len() > degree
        && knots.len() == control.len() + degree + 1
        && (weights.is_empty() || weights.len() == control.len())
        && knots.windows(2).all(|w| w[0] <= w[1]);
    if !fits {
        return None;
    }
    Some(Nurbs {
        degree,
        control,
        weights,
        knots,
    })
}

/// A spline's length: Simpson's rule on its speed, 256 steps in each knot
/// span (its polynomial pieces).
fn spline_length(spline: &Nurbs) -> f64 {
    const STEPS: usize = 256;
    let (lo, hi) = spline.domain();
    let speed = |t: f64| {
        let d = spline.eval(t)[1];
        d[0].hypot(d[1])
    };
    let mut cuts: Vec<f64> = spline
        .knots
        .iter()
        .copied()
        .filter(|k| *k > lo && *k < hi)
        .collect();
    cuts.dedup();
    cuts.insert(0, lo);
    cuts.push(hi);
    cuts.windows(2)
        .filter(|w| w[1] > w[0])
        .map(|w| {
            let h = (w[1] - w[0]) / STEPS as f64;
            let inner: f64 = (1..STEPS)
                .map(|i| {
                    let factor = if i % 2 == 1 { 4.0 } else { 2.0 };
                    factor * speed(w[0] + h * i as f64)
                })
                .sum();
            (speed(w[0]) + inner + speed(w[1])) * h / 3.0
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::contains;

    /// An answer of one spline, as `plane_geometry` lists it.
    fn answer(geometry: Value) -> Value {
        json!([{"source": "E{F1:side0|F2:side0}", "kind": "spline", "geometry": geometry}])
    }

    fn expect_runs(runs: Value) -> Value {
        json!([{"kind": "spline", "geometry": {"runs": runs}}])
    }

    /// The parabola from (0, 0) over (1, 1) to (2, 0) as one quadratic
    /// piece, and the same path with a knot inserted: other control
    /// points and knots.
    fn parabolas() -> [Value; 2] {
        [
            json!({"degree": 2, "control": [[0.0, 0.0], [1.0, 2.0], [2.0, 0.0]],
                   "weights": [], "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]}),
            json!({"degree": 2, "control": [[0.0, 0.0], [0.5, 1.0], [1.5, 1.0], [2.0, 0.0]],
                   "weights": [], "knots": [0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0]}),
        ]
    }

    /// Its length: the integral of sqrt(1 + (2 - 2x)²) over [0, 2].
    fn parabola_length() -> f64 {
        5f64.sqrt() + 2f64.asinh() / 2.0
    }

    #[test]
    fn runs_compares_where_a_spline_runs_not_its_control_points() {
        // mitcad#1669: the same path from other control points passes.
        let runs = expect_runs(json!({
            "ends": [[0.0, 0.0], [2.0, 0.0]],
            "through": [[1.0, 1.0], [0.5, 0.75], [1.5, 0.75]],
            "length": parabola_length()
        }));
        for geometry in parabolas() {
            contains(&answer(geometry), &runs, 1e-6, "").unwrap();
        }
        // The ends in either order.
        let reversed = expect_runs(json!({"ends": [[2.0, 0.0], [0.0, 0.0]]}));
        contains(&answer(parabolas()[1].clone()), &reversed, 1e-6, "").unwrap();
        // Other keys of the geometry are still compared as given.
        let with_degree = json!([{"geometry": {"degree": 2, "runs": {"through": [[1.0, 1.0]]}}}]);
        contains(&answer(parabolas()[0].clone()), &with_degree, 1e-6, "").unwrap();
    }

    #[test]
    fn runs_refuses_a_path_elsewhere() {
        let [geometry, _] = parabolas();
        let off = expect_runs(json!({"through": [[1.0, 1.001]]}));
        let error = contains(&answer(geometry.clone()), &off, 1e-6, "").unwrap_err();
        assert!(error.contains("[0].geometry.runs.through[0]"), "{error}");
        // Within a looser tolerance of its own.
        let loose = expect_runs(json!({"through": [[1.0, 1.001]], "tolerance": 0.01}));
        contains(&answer(geometry.clone()), &loose, 1e-6, "").unwrap();
        let ends = expect_runs(json!({"ends": [[0.0, 0.0], [2.0, 0.1]]}));
        let error = contains(&answer(geometry.clone()), &ends, 1e-6, "").unwrap_err();
        assert!(error.contains("runs.ends"), "{error}");
        let length = expect_runs(json!({"length": parabola_length() + 1e-4}));
        let error = contains(&answer(geometry), &length, 1e-6, "").unwrap_err();
        assert!(error.contains("runs.length"), "{error}");
    }

    #[test]
    fn runs_measures_a_rational_spline() {
        // A quarter of a circle of radius 10 as a rational quadratic.
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let geometry = json!({"degree": 2, "control": [[10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
                              "weights": [1.0, w, 1.0], "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]});
        let (s, c) = std::f64::consts::FRAC_PI_6.sin_cos();
        let runs = expect_runs(json!({
            "ends": [[10.0, 0.0], [0.0, 10.0]],
            "through": [[10.0 * c, 10.0 * s], [10.0 * s, 10.0 * c]],
            "length": 5.0 * std::f64::consts::PI
        }));
        contains(&answer(geometry), &runs, 1e-6, "").unwrap();
    }

    #[test]
    fn runs_needs_a_spline() {
        let line = json!({"start": [0.0, 0.0], "end": [2.0, 0.0]});
        let runs = expect_runs(json!({"ends": [[0.0, 0.0], [2.0, 0.0]]}));
        let error = contains(&answer(line), &runs, 1e-6, "").unwrap_err();
        assert!(error.contains("a spline's geometry"), "{error}");
        let unknown = expect_runs(json!({"points": [[1.0, 1.0]]}));
        let error = contains(&answer(parabolas()[0].clone()), &unknown, 1e-6, "").unwrap_err();
        assert!(error.contains("runs as ends"), "{error}");
    }
}
