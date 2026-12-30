// SPDX-License-Identifier: MIT
//! A feature's definition through its JSON form (mitcad#6460): what a copy,
//! a rename or a repair does to the references of any feature type without
//! knowing the type. The parameters ride along as markers, so that the
//! strings of the JSON are references and texts only, and [`Place`] tells
//! which of them are texts: the one place that knows it.

use serde_json::{Map, Value};

use crate::features::FeatureDef;
use crate::ids::BodyUid;
use crate::parameters::ParamId;

/// Marks a parameter in the JSON form of a definition: `\u{1}<n>`, the
/// n-th parameter.
#[doc(hidden)]
pub const PARAM: char = '\u{1}';

/// Fields that are texts wherever they are, never references. `source` is
/// one in some places and a reference in others ([`Place::field`]).
pub(crate) const TEXT_FIELDS: [&str; 4] = ["name", "text", "font", "brep"];

/// The lists of a sketch whose items name what they project in `source`.
const PROJECTIONS: [&str; 2] = ["projections", "unlinked_projections"];

/// A sketch's projections linked to an assembly's file: their bodies, faces
/// and occurrences are that design's, whatever this one names the same.
const FOREIGN: &str = "assembly_projections";

/// A definition with a marker for each parameter, and the parameters by
/// marker.
pub(crate) fn marked(def: &FeatureDef) -> (FeatureDef<String>, Vec<ParamId>) {
    let mut slots = Vec::new();
    let marked = def
        .map_params(&mut |_, id: &ParamId| {
            slots.push(*id);
            Ok::<_, ()>(format!("{PARAM}{}", slots.len() - 1))
        })
        .expect("never fails");
    (marked, slots)
}

/// The JSON form of a definition with its parameters as markers, and the
/// parameters by marker.
#[doc(hidden)]
pub fn to_json(def: &FeatureDef) -> Result<(Value, Vec<ParamId>), String> {
    let (marked, slots) = marked(def);
    let value = serde_json::to_value(&marked).map_err(|e| e.to_string())?;
    Ok((value, slots))
}

/// The definition of a JSON form of [`to_json`], its markers the parameters
/// `slots` again.
pub(crate) fn from_json(value: Value, slots: &[ParamId]) -> Result<FeatureDef, String> {
    let marked: FeatureDef<String> = serde_json::from_value(value).map_err(|e| e.to_string())?;
    marked.map_params(&mut |slot, marker: &String| {
        marker
            .strip_prefix(PARAM)
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| slots.get(i).copied())
            .ok_or_else(|| format!("{slot} lost its parameter"))
    })
}

/// A definition with its JSON form edited by `edit`, when `edit` says that
/// it changed it; None otherwise.
#[doc(hidden)]
pub fn edit_def(
    def: &FeatureDef,
    edit: &mut dyn FnMut(&mut Value) -> bool,
) -> Result<Option<FeatureDef>, String> {
    let (mut value, slots) = to_json(def)?;
    if !edit(&mut value) {
        return Ok(None);
    }
    from_json(value, &slots).map(Some)
}

/// Where a walk through a definition's JSON form is, as far as it decides
/// what is a text: [`Place::default`] at its root.
#[derive(Debug, Clone, Copy, Default)]
#[doc(hidden)]
pub struct Place {
    /// In a base feature, whose sources are records of where its bodies
    /// come from (a file, the names in a linked design).
    base: bool,
    /// In a list of a sketch's projections, or an item of it.
    projections: bool,
    /// At the root of a wing structure, whose source is a feature
    /// (mitcad#7196).
    structure: bool,
}

impl Place {
    /// Within the object `fields` that stands here.
    #[doc(hidden)]
    pub fn within(self, fields: &Map<String, Value>) -> Self {
        let kind = fields.get("type").and_then(Value::as_str);
        Self {
            base: self.base || kind == Some("base"),
            structure: kind == Some("wing_structure"),
            ..self
        }
    }

    /// The place of the field `key` of the object here ([`Place::within`]);
    /// None when it is a text, not a reference, or names another design's
    /// geometry.
    ///
    /// `source` is a text in a base feature and where it is a plain string
    /// (the file a body or a cage comes from, a library's id; an occurrence
    /// link's, whose path those that follow links rewrite themselves), but
    /// for a projection's, which names the edge or the face projected, and
    /// a wing structure's, which names the wing.
    /// Where it is an object it names geometry (a curve to offset, what a
    /// 3D sketch's point is attached to).
    #[doc(hidden)]
    pub fn field(self, key: &str, item: &Value) -> Option<Self> {
        if TEXT_FIELDS.contains(&key) || key == FOREIGN {
            return None;
        }
        let reference = self.projections || self.structure;
        if key == "source" && (self.base || (item.is_string() && !reference)) {
            return None;
        }
        Some(Self {
            base: self.base,
            projections: PROJECTIONS.contains(&key),
            structure: false,
        })
    }
}

/// Every string of a definition's JSON form that can be a reference (no
/// text, no parameter), for `visit` to change; whether it changed any. Each
/// is visited, also after one that changed.
#[doc(hidden)]
pub fn walk_references(value: &mut Value, visit: &mut dyn FnMut(&mut String) -> bool) -> bool {
    walk_beside(value, &mut |text, _| visit(text))
}

/// The body an object's faces, edges and vertices are on, as every form of
/// a reference names it: in its field `body` (`{"body": "F2.b0", "face":
/// "F2:end"}`). None: it names none, and what holds it may.
#[doc(hidden)]
pub fn body_beside(fields: &Map<String, Value>) -> Option<String> {
    let body = fields.get("body")?.as_str()?;
    body.parse::<BodyUid>().ok()?;
    Some(body.to_owned())
}

/// The end of the name of a field with one pick's own occurrence path.
const PICKED_AT: &str = "_occurrence";

/// The field with the path of the occurrence that the pick in the field
/// `key` was picked in, where the pick has one of its own beside it
/// (mitcad#7756): `to_occurrence` of `to`, `part_occurrence` of `part_face`,
/// and `body_occurrence` of a `face` too, which is on that body. None: it
/// has none, whatever other picks beside it have.
#[doc(hidden)]
pub fn path_field(fields: &Map<String, Value>, key: &str) -> Option<String> {
    if key.ends_with(PICKED_AT) {
        return None;
    }
    let of = |pick: &str| {
        let field = format!("{pick}{PICKED_AT}");
        let there = fields.get(&field).is_some_and(Value::is_string);
        there.then_some(field)
    };
    of(key)
        .or_else(|| {
            let mut ends = key.rmatch_indices('_');
            ends.find_map(|(end, _)| of(&key[..end]))
        })
        .or_else(|| if key == "face" { of("body") } else { None })
}

/// What visits a reference with the body that stands beside it, by the name
/// it had before the walk ([`body_beside`]); it tells whether it changed it.
type VisitBeside<'a> = dyn FnMut(&mut String, Option<&str>) -> bool + 'a;

/// [`walk_references`], each with the body it is on (mitcad#7689: two
/// bodies may have a face of the same name).
pub(crate) fn walk_beside(value: &mut Value, visit: &mut VisitBeside<'_>) -> bool {
    fn walk(
        value: &mut Value,
        at: Place,
        beside: Option<&str>,
        visit: &mut VisitBeside<'_>,
    ) -> bool {
        match value {
            Value::String(text) if !text.starts_with(PARAM) => visit(text, beside),
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= walk(item, at, beside, visit);
                }
                changed
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                let body = body_beside(fields);
                let beside = body.as_deref().or(beside);
                let mut changed = false;
                for (key, item) in fields.iter_mut() {
                    if let Some(at) = at.field(key, item) {
                        changed |= walk(item, at, beside, visit);
                    }
                }
                changed
            }
            _ => false,
        }
    }
    walk(value, Place::default(), None, visit)
}

/// The strings [`walk_references`] visits, read only.
#[doc(hidden)]
pub fn read_references(value: &Value, visit: &mut dyn FnMut(&str)) {
    fn walk(value: &Value, at: Place, visit: &mut dyn FnMut(&str)) {
        match value {
            Value::String(text) if !text.starts_with(PARAM) => visit(text),
            Value::Array(items) => {
                for item in items {
                    walk(item, at, visit);
                }
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                for (key, item) in fields {
                    if let Some(at) = at.field(key, item) {
                        walk(item, at, visit);
                    }
                }
            }
            _ => {}
        }
    }
    walk(value, Place::default(), visit);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The references of `value`, sorted, and each made `x` in it.
    fn references(value: &Value) -> (Vec<String>, Value) {
        let mut found = Vec::new();
        read_references(value, &mut |text| found.push(text.to_owned()));
        found.sort();
        let mut changed = value.clone();
        let mut visited = Vec::new();
        walk_references(&mut changed, &mut |text| {
            visited.push(std::mem::replace(text, "x".to_owned()));
            true
        });
        visited.sort();
        assert_eq!(found, visited);
        (found, changed)
    }

    /// mitcad#6460: `source` is a text of a base feature and a reference of
    /// a projection.
    #[test]
    fn a_projection_s_source_is_a_reference_and_a_file_s_a_text() {
        let (found, changed) = references(&json!({
            "type": "sketch", "plane": "xy",
            "projections": [
                {"source": "E{F2:a|F3:b}", "body": "F2.b0", "entities": ["c1"],
                 "link": {"source": "O1", "target": "O2"}},
                {"source": {"feature": "F5"}, "entities": []}],
            "unlinked_projections": [{"source": "F4:end", "entities": []}],
            "assembly_projections": [{"assembly": "a", "body": "F2.b0", "source": "F2:a"}],
            "texts": [{"text": "F2:a", "font": "F2:a", "height": "\u{1}0"}],
        }));
        assert_eq!(
            found,
            [
                "E{F2:a|F3:b}",
                "F2.b0",
                "F4:end",
                "F5",
                "O2",
                "c1",
                "sketch",
                "xy"
            ]
        );
        // The path a link's source is stays with those that follow links.
        assert_eq!(changed["projections"][0]["link"]["source"], "O1");
        assert_eq!(changed["texts"][0]["height"], "\u{1}0");

        let (found, _) = references(&json!({
            "type": "base", "source": "F2:a",
            "bodies": [{"name": "F2:a", "brep": "F2:a",
                        "source": {"body": "F2.b0", "faces": [["F2:a"]]}}],
            "participants": ["F1.b0"],
        }));
        assert_eq!(found, ["F1.b0", "base"]);
    }

    #[test]
    fn a_source_that_holds_geometry_is_read_through() {
        let (found, _) = references(&json!({
            "type": "offset_curve",
            "source": {"edges": ["E{F2:a|F3:b}"], "body": "F2.b0"},
        }));
        assert_eq!(found, ["E{F2:a|F3:b}", "F2.b0", "offset_curve"]);
    }

    /// mitcad#7196: a copied structure is of the copied wing.
    #[test]
    fn a_wing_structure_s_source_is_a_reference() {
        let (found, _) = references(&json!({
            "type": "wing_structure", "source": "F2",
            "spars": [{"id": "s1", "name": "F2", "path": {"type": "custom",
                       "curves": {"edges": ["E{F2:a|F3:b}"], "body": "F2.b0"}}}],
        }));
        assert_eq!(
            found,
            [
                "E{F2:a|F3:b}",
                "F2",
                "F2.b0",
                "custom",
                "s1",
                "wing_structure"
            ]
        );
    }
}
