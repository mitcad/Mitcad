// SPDX-License-Identifier: MIT
//! The design sketch's commands and its `sketch` query on a drawing sketch
//! (mitcad#5837; reference/drawing-annotations.md, "The design sketch's
//! commands on a drawing sketch").
//!
//! A drawing sketch (mitcad#5811, `drawing_sketches.rs`) keeps the design
//! sketch's own entities, constraints and dimensions, true size in its
//! view. A `sketch.*` command that names it with `"drawing_sketch":
//! {"drawing", "view", "sketch"}` in place of `"sketch"` edits it as the
//! command edits a design sketch: the drawing sketch is put into a
//! [`SketchDef`] (a parameter for each driving dimension, in a copy of the
//! design's parameters), the command runs through the same handlers and
//! the same [`mitcad_model::sketch::edit::SketchEdit`] while the model
//! redirects that sketch's edits to it ([`SketchRedirect`]), and what it
//! made is stored back in the view as one undo step. Its projected curves
//! are fixed reference curves, as the design sketch's projections are.
//! Nothing of the design changes: no feature, no parameter.
//!
//! The commands taken are those whose results a drawing sketch keeps:
//! points, lines, circles and arcs with their constraints and dimensions
//! ([`TAKEN`]). The others are refused in words.
//!
//! The `drawing_sketch` query with `"form": "sketch"` answers the same
//! sketch in the `sketch` query's form, in the sketch's own coordinates
//! (true size), with the view's `map` to the sheet.

use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawing_sketch_breaks::map_json;
use super::drawing_sketches::{SketchOn, refresh_links, solve_view_sketch};
use super::drawings::view_map;
use super::prelude::*;
use super::sketch::{SketchSource, parse_sketch_command, sketch_def_json, with_shown_texts};
use mitcad_model::expr::{Unit, rename_names, with_decimal_points};
use mitcad_model::features::SketchPlane;
use mitcad_model::features::sketch::SketchDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::Parameters;
use mitcad_model::sketch::{Dimension, EntityKind};
use mitcad_model::{Document, SketchRedirect};
use mitcad_model_drawing::view_sketch_def::ViewSketch;

/// Where a drawing sketch is: a sketch of a drawing's view.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SketchAddress {
    pub(super) drawing: String,
    pub(super) view: u32,
    pub(super) sketch: u32,
}

/// The uid the commands name a drawing sketch by while they edit it, and
/// the owner of its dimensions' parameters: no feature has it. It is the
/// largest feature id that still parses (mitcad#929 refuses the type's
/// maximum), since the redirected command is read with it (mitcad#5845).
pub(super) const DRAWING_SKETCH_UID: FeatureUid = FeatureUid(u64::MAX - 1);

/// The `sketch.*` commands a drawing sketch takes: those that draw points,
/// lines, circles and arcs, constrain and dimension them, drag, move,
/// scale, offset, mirror, trim, extend, break, fillet, chamfer, repair and
/// delete. The commands' JSON Schemas (`core/mcp/src/schemas/sketch.rs`)
/// list `drawing_sketch` for these.
pub const TAKEN: &[&str] = &[
    "sketch.add_point",
    "sketch.add_line",
    "sketch.rectangle",
    "sketch.circle",
    "sketch.arc",
    "sketch.polygon",
    "sketch.slot",
    "sketch.add_constraint",
    "sketch.add_dimension",
    "sketch.set_dimension",
    "sketch.set_driven",
    "sketch.set_signed",
    "sketch.set_diameter",
    "sketch.set_dimension_text",
    "sketch.set_active",
    "sketch.remove",
    "sketch.set_construction",
    "sketch.set_fixed",
    "sketch.drag",
    "sketch.move",
    "sketch.trim",
    "sketch.extend",
    "sketch.break",
    "sketch.fillet",
    "sketch.chamfer",
    "sketch.extend_to_meet",
    "sketch.separate_point",
    // The commands with a panel (mitcad#6318).
    "sketch.offset",
    "sketch.mirror",
    "sketch.scale",
    "sketch.add_equal_spacing",
    "sketch.edit_equal_spacing",
    "sketch.auto_constrain",
    "sketch.join_open_ends",
    "sketch.close_with_line",
    "sketch.remove_duplicates",
    "sketch.merge_regions",
    "sketch.fit_lines_and_arcs",
    "sketch.check",
    "sketch.clean_up",
];

/// An offset linked to its source, which a drawing sketch does not keep
/// (mitcad#6318): its curves are made plain ones.
const OFFSET_STAYS_PLAIN: &str = "a drawing sketch keeps an offset's curves as plain curves, \
     not linked to their source: give “constrained” as false";

/// What a drawing sketch cannot keep.
const KEEPS_ONLY: &str = "a drawing sketch keeps points, lines, circles and arcs with their \
     constraints and dimensions, and this would make something else";

/// A command a drawing sketch does not take.
fn not_taken(command: &str) -> String {
    let name = command.strip_prefix("sketch.").unwrap_or(command);
    format!(
        "a drawing sketch does not take “{name}”: it takes the sketch commands that draw \
         points, lines, circles and arcs, constrain, dimension, drag, move, scale, offset, \
         mirror, trim, extend, break, fillet, chamfer, repair and delete"
    )
}

/// What each of the sketch's own values is written as, by the name its
/// parameter has only while a command edits the sketch (mitcad#6318). A
/// command may write one value by another's name (the later corners of a
/// chamfer by the first one's): the drawing sketch keeps no such names, so
/// what is stored says the other's value itself.
fn own_values(params: &Parameters) -> HashMap<String, String> {
    let mut written: HashMap<String, String> = params
        .owned_by(DRAWING_SKETCH_UID)
        .into_iter()
        .filter_map(|id| params.get(id))
        .map(|p| (p.name().to_owned(), p.expression().to_owned()))
        .collect();
    // A value written by another's name that is written by a third's: no
    // longer a chain than there are values (they are not circular).
    for _ in 0..written.len() {
        let next: HashMap<String, String> = written
            .iter()
            .map(|(name, text)| (name.clone(), without_own_names(text, &written)))
            .collect();
        if next == written {
            break;
        }
        written = next;
    }
    written
}

/// An expression with the sketch's own parameters' names (`own_values`)
/// replaced by what they are written as: in parentheses beside anything
/// else.
fn without_own_names(text: &str, own: &HashMap<String, String>) -> String {
    if let Some(value) = own.get(text.trim()) {
        return value.clone();
    }
    let nested: HashMap<String, String> = own
        .iter()
        .map(|(name, value)| (name.clone(), format!("({value})")))
        .collect();
    rename_names(text, &nested)
}

/// The unit a dimension's value is written in when it gives none.
fn unit_of<P>(d: &Dimension<P>) -> Unit {
    if d.kind.is_angular() {
        Unit::RAD
    } else {
        Unit::MM
    }
}

/// A drawing sketch as the design sketch's definition on the XY plane,
/// with the design's parameters and a parameter for each driving
/// dimension, its value as written.
pub(super) fn sketch_def(
    sketch: &ViewSketch,
    design: &Parameters,
) -> Result<(SketchDef, Parameters), String> {
    let mut params = design.clone();
    let mut def = SketchDef::new(SketchPlane::Xy);
    def.entities = sketch.entities.clone();
    def.constraints = sketch.constraints.clone();
    for d in &sketch.dimensions {
        let unit = unit_of(d);
        let mut written = d.clone();
        written.reference = None;
        let dimension = written.map_value(&mut |_, text: &String| {
            params
                .add_dimension(
                    &with_decimal_points(text),
                    unit,
                    "",
                    Some(DRAWING_SKETCH_UID),
                )
                .map_err(|e| format!("“{text}” is not a value: {e}"))
        })?;
        def.dimensions.push(dimension);
    }
    Ok((def, params))
}

/// Stores what a design sketch's command made of `def` in the drawing
/// sketch: its entities, constraints and dimensions (each driving value as
/// its parameter's expression, as written before where it did not change),
/// and the links, pens and hidden marks of the curves it still has.
/// Refused, in words, when `def` holds anything a drawing sketch does not
/// keep.
pub(super) fn store_def(
    def: &SketchDef,
    params: &Parameters,
    sketch: &mut ViewSketch,
) -> Result<(), String> {
    let mut rest = def.clone();
    rest.entities.clear();
    rest.constraints.clear();
    rest.dimensions.clear();
    rest.steps = Default::default();
    if rest != SketchDef::new(SketchPlane::Xy) {
        return Err(KEEPS_ONLY.to_owned());
    }
    let kept_kind = |kind: &EntityKind| {
        matches!(
            kind,
            EntityKind::Point { .. }
                | EntityKind::Line { .. }
                | EntityKind::Circle { .. }
                | EntityKind::Arc { .. }
        )
    };
    if def.entities.iter().any(|e| !kept_kind(&e.kind)) {
        return Err(KEEPS_ONLY.to_owned());
    }
    let own = own_values(params);
    let mut dimensions: Vec<Dimension<String>> = Vec::with_capacity(def.dimensions.len());
    for d in &def.dimensions {
        let mut driving = d.clone();
        driving.reference = None;
        let mut stored = driving.map_value(&mut |_, id| {
            params
                .get(*id)
                .map(|p| without_own_names(p.expression(), &own))
                .ok_or_else(|| "a dimension of the sketch lost its value".to_owned())
        })?;
        // Written as before where it did not change.
        if let Some(expression) = &stored.value
            && let Some(before) = sketch
                .dimensions
                .iter()
                .find(|b| b.id == d.id)
                .and_then(|b| b.value.as_ref())
            && with_decimal_points(before) == *expression
        {
            stored.value = Some(before.clone());
        }
        dimensions.push(stored);
    }
    sketch.entities = def.entities.clone();
    sketch.constraints = def.constraints.clone();
    sketch.dimensions = dimensions;
    let curves: BTreeSet<_> = sketch
        .entities
        .iter()
        .filter(|e| !e.is_point())
        .map(|e| e.id)
        .collect();
    sketch.links.retain(|l| curves.contains(&l.curve.uid()));
    sketch.pens.retain(|p| curves.contains(&p.curve.uid()));
    sketch.hidden.retain(|r| curves.contains(&r.uid()));
    Ok(())
}

/// The design sketch's commands and `sketch` query on drawing sketches.
pub(super) trait DrawingSketchEditorOps<K: Kernel> {
    /// A `sketch.*` command with `drawing_sketch` in place of `sketch`:
    /// one undo step (`Add Line to Sketch1 in view 1 of Drawing1`) when it
    /// changes the sketch; its answer as the design sketch's, with
    /// `drawing_sketch` and the degrees of freedom left (`dof`).
    fn run_drawing_sketch_command(&mut self, command: Value) -> Result<Value, ApiError>;

    /// The `drawing_sketch` query with `"form": "sketch"`.
    fn drawing_sketch_as_sketch_json(&self, address: &SketchAddress) -> Result<Value, ApiError>;
}

impl<K: Kernel> DrawingSketchEditorOps<K> for Document<K> {
    fn run_drawing_sketch_command(&mut self, mut command: Value) -> Result<Value, ApiError> {
        let name = command
            .get("cmd")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let address: SketchAddress =
            serde_json::from_value(command.get("drawing_sketch").cloned().unwrap_or_default())
                .map_err(|e| {
                    ApiError(format!(
                        "drawing_sketch: {e} (it is {{\"drawing\", \"view\", \"sketch\"}})"
                    ))
                })?;
        if !TAKEN.contains(&name.as_str()) {
            return Err(ApiError(not_taken(&name)));
        }
        let old = self.find_drawing(&address.drawing)?.clone();
        let (si, view) = old
            .find_view(address.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, address.view)))?;
        let k = view
            .sketches
            .iter()
            .position(|s| s.id == address.sketch)
            .ok_or_else(|| {
                ApiError(format!(
                    "view {} has no sketch {}",
                    address.view, address.sketch
                ))
            })?;
        // Said once the sketch is found: a wrong address is named first, as
        // for the other commands.
        if name == "sketch.offset" && command.get("constrained") != Some(&Value::Bool(false)) {
            return Err(ApiError(OFFSET_STAYS_PLAIN.to_owned()));
        }
        let mut sketch = view.sketches[k].clone();
        // Its projected curves where the view sees their edges now.
        {
            let evaluated = self.evaluate_views(&old, si);
            let at = self.view_at(&old, si, &evaluated, address.view).ok();
            let on = SketchOn {
                drawing: &old,
                si,
                view: address.view,
            };
            refresh_links(self, on, at.as_ref(), &mut sketch);
        }
        let (def, params) = sketch_def(&sketch, self.parameters()).map_err(ApiError)?;
        if let Some(fields) = command.as_object_mut() {
            fields.remove("drawing_sketch");
            fields.insert("sketch".to_owned(), json!(DRAWING_SKETCH_UID));
        }
        let parsed = parse_sketch_command(command)?;
        let before = self.redirect_sketch_edits(Some(SketchRedirect {
            uid: DRAWING_SKETCH_UID,
            name: sketch.name.clone(),
            def,
            params,
            label: None,
        }));
        let answer = self.run_sketch_command(parsed);
        let redirect = self.redirect_sketch_edits(before);
        let mut answer = answer?;
        if let Some(redirect) = redirect
            && let Some(label) = &redirect.label
        {
            store_def(&redirect.def, &redirect.params, &mut sketch).map_err(ApiError)?;
            sketch.check().map_err(ApiError)?;
            let solved = solve_view_sketch(self, &mut sketch).map_err(ApiError)?;
            let mut changed = old.clone();
            let i = changed.sheets[si]
                .view_index(address.view)
                .expect("the view is on its sheet");
            changed.sheets[si].views[i].sketches[k] = sketch;
            let step = match old.model_space_number(address.view) {
                Some(n) => format!("{label} in Model Space View {n} of {}", old.name),
                None => format!("{label} in view {} of {}", address.view, old.name),
            };
            self.set_drawing(old.uid, step, changed)?;
            answer["dof"] = json!(solved.status.dof);
        }
        // Named as it was named, not by the uid it was edited under; its
        // values are its dimensions', not parameters of the design.
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("sketch");
            fields.remove("step");
            fields.remove("parameters");
        }
        answer["drawing_sketch"] =
            json!({"drawing": old.uid, "view": address.view, "sketch": address.sketch});
        Ok(with_shown_texts(answer))
    }

    fn drawing_sketch_as_sketch_json(&self, address: &SketchAddress) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&address.drawing)?;
        let (si, view) = drawing
            .find_view(address.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", drawing.name, address.view)))?;
        let mut sketch = view
            .sketches
            .iter()
            .find(|s| s.id == address.sketch)
            .cloned()
            .ok_or_else(|| {
                ApiError(format!(
                    "view {} has no sketch {}",
                    address.view, address.sketch
                ))
            })?;
        let map = view_map(&drawing.sheets[si], view);
        let warnings = {
            let evaluated = self.evaluate_views(drawing, si);
            let at = self.view_at(drawing, si, &evaluated, address.view).ok();
            let on = SketchOn {
                drawing,
                si,
                view: address.view,
            };
            refresh_links(self, on, at.as_ref(), &mut sketch)
        };
        let (def, params) = sketch_def(&sketch, self.parameters()).map_err(ApiError)?;
        let mut answer = sketch_def_json(
            self,
            SketchSource {
                uid: DRAWING_SKETCH_UID,
                name: &sketch.name,
                def: &def,
                params: &params,
                output: None,
                evaluated: None,
                warnings,
                acknowledged: false,
            },
        )?;
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("uid");
        }
        answer["drawing_sketch"] =
            json!({"drawing": drawing.uid, "view": address.view, "sketch": address.sketch});
        // The sketch's own plane: its coordinates are true size in its
        // view, and the view's map puts them on the sheet as the
        // `drawing_sketch` query's `map` says.
        answer["frame"] = json!({"origin": [0.0, 0.0, 0.0], "x_axis": [1.0, 0.0, 0.0],
                                 "y_axis": [0.0, 1.0, 0.0], "normal": [0.0, 0.0, 1.0]});
        answer["map"] = map_json(&map, sketch.turn);
        // Its projected curves are the view's edges: fixed, and linked.
        let projected: Vec<String> = sketch.links.iter().map(|l| l.curve.to_string()).collect();
        answer["projected"] = json!(projected);
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawing_sketch_uid_is_read_back_from_a_command() {
        // run_drawing_sketch_command writes it into the command it parses
        // (mitcad#5845): a uid the parser refuses fails every sketch.* edit.
        let written = json!(DRAWING_SKETCH_UID);
        let read: FeatureUid = serde_json::from_value(written.clone())
            .unwrap_or_else(|e| panic!("{written} is not read back: {e}"));
        assert_eq!(read, DRAWING_SKETCH_UID);
        let command = parse_sketch_command(json!({"cmd": "sketch.add_line", "sketch": written,
                                                  "start": [0.0, 0.0], "end": [1.0, 0.0]}));
        assert!(command.is_ok(), "{:?}", command.err());
    }
}
