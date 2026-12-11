// SPDX-License-Identifier: MIT
//! The file's appearances as document appearances (mitcad#4191).
//!
//! A SolidCraft design keeps the looks given by choice in `appearances`:
//! `bodies` by body name, `faces` (a body's name, a point on the face, a
//! name of the face) and `components` by component id, each a look (a
//! name, a library entry's or `Custom`, an sRGB colour of bytes and an
//! opacity). A face's look wins over its body's, a body's over its
//! component's (which covers the bodies the component owns, not those of
//! the components placed inside it), a component's over the physical
//! material's. Here:
//!
//! - each colour and opacity is one document appearance, named by the
//!   file's name of the look that first uses it (`Custom` by its colour:
//!   `Custom(204,51,51)`, `Custom(210,226,240,0.35)`, as SolidCraft names a
//!   colour without a name), made once for all the bodies and faces that
//!   have it;
//! - a body gets its own look, else its component's; a body with neither
//!   keeps MitCad's look (the file stores no default colour: a body
//!   without a look shows SolidCraft's own grey);
//! - a face gets its look where the body has a face through the file's
//!   point (within 5 % of the body's size, as SolidCraft finds it), by
//!   MitCad's topological name, which follows later edits;
//! - physical materials (`materials`, `user_materials`) are not mapped.
//!
//! Every change is part of the import's undo step.

use std::collections::BTreeMap;

use mitcad_model::appearance::{self, AppearanceChange};
use mitcad_model::{BodyUid, FaceName, Kernel};
use serde_json::Value;

use super::Importer;
use super::report::AppearanceReport;
use mitcad_import_base::geom::distance;

/// The name SolidCraft gives a colour picked or typed in: no library
/// entry's, no file's.
const CUSTOM: &str = "Custom";

/// A look of the file: its name, sRGB bytes and opacity (1: opaque).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Look {
    pub name: String,
    pub color: [u8; 3],
    pub opacity: f64,
}

/// A colour as the import tells colours apart: its bytes and its opacity
/// in hundredths.
type LookKey = ([u8; 3], u32);

impl Look {
    /// A look of the file (`{"name", "color", "opacity"}`); none when it
    /// has no colour. Colours are bytes; an old design's fractions (all
    /// at most 1, not all whole) are read as fractions.
    pub fn read(v: &Value) -> Option<Look> {
        let c = v.get("color")?.as_array()?;
        if c.len() != 3 {
            return None;
        }
        let numbers: Vec<f64> = c.iter().map(Value::as_f64).collect::<Option<_>>()?;
        let whole = c.iter().all(|x| x.as_u64().is_some());
        let fractions = !whole && numbers.iter().all(|x| *x <= 1.0);
        let byte = |x: f64| {
            let x = if fractions { x * 255.0 } else { x };
            x.round().clamp(0.0, 255.0) as u8
        };
        let opacity = v
            .get("opacity")
            .and_then(Value::as_f64)
            .filter(|o| o.is_finite())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let name = v
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(CUSTOM)
            .to_owned();
        Some(Look {
            name,
            color: [byte(numbers[0]), byte(numbers[1]), byte(numbers[2])],
            opacity,
        })
    }

    fn key(&self) -> LookKey {
        (self.color, (self.opacity * 100.0).round() as u32)
    }

    /// The appearance's name: the file's, `Custom` by its colour as
    /// SolidCraft names a colour without a name (`Custom(R,G,B)` when
    /// opaque, else `Custom(R,G,B,opacity)`, the opacity to two decimals
    /// with at least one shown).
    pub fn appearance_name(&self) -> String {
        if self.name != CUSTOM {
            return self.name.clone();
        }
        let [r, g, b] = self.color;
        let hundredths = self.key().1;
        if hundredths >= 100 {
            return format!("{CUSTOM}({r},{g},{b})");
        }
        let mut fraction = format!("{:02}", hundredths % 100);
        if fraction.ends_with('0') {
            fraction.pop();
        }
        format!("{CUSTOM}({r},{g},{b},0.{fraction})")
    }
}

/// The appearances made, by their colour: the document's id and the
/// report's entry.
#[derive(Default)]
pub(crate) struct Shades {
    by_key: BTreeMap<LookKey, (String, usize)>,
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The file's appearances on the bodies and faces made, as they are at
    /// the end of the history.
    pub(crate) fn apply_appearances(&mut self) {
        let design = self.design;
        let looks = &design.appearances;
        let bodies: Vec<(String, Look)> = looks
            .get("bodies")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(name, v)| Some((name.clone(), Look::read(v)?)))
            .collect();
        let components: BTreeMap<u64, Look> = looks
            .get("components")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(id, v)| Some((id.parse().ok()?, Look::read(v)?)))
            .collect();
        let faces: Vec<Value> = looks
            .get("faces")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if bodies.is_empty() && components.is_empty() && faces.is_empty() {
            return;
        }
        let mut made = Shades::default();
        let mut missing: Vec<String> = Vec::new();
        // Bodies' own looks.
        let mut own: BTreeMap<BodyUid, Look> = BTreeMap::new();
        for (name, look) in bodies {
            match self.bodies.get(&name) {
                Some(uid) => {
                    own.insert(*uid, look);
                }
                None => missing.push(name),
            }
        }
        // A component's look on the bodies it owns that have none.
        for (id, look) in &components {
            let Some(component) = self.components.get(id).copied() else {
                continue;
            };
            for uid in self.component_bodies(component) {
                own.entry(uid).or_insert_with(|| look.clone());
            }
        }
        // The bodies there are at the end, by their names (the file's): a
        // body a later feature took in (a join) shows no colour in the
        // file either.
        let names: BTreeMap<BodyUid, String> = self
            .doc
            .bodies()
            .iter()
            .map(|b| (b.uid, b.name.clone()))
            .collect();
        own.retain(|uid, _| names.contains_key(uid));
        for (uid, look) in own {
            let Some(id) = self.appearance_of(&look, &mut made) else {
                continue;
            };
            let label = names.get(&uid).cloned().unwrap_or_default();
            match self.doc.set_body_appearance(uid, Some(&id)) {
                Ok(()) => {
                    if let Some(entry) = self.entry_of(&look, &made) {
                        entry.bodies.push(label);
                    }
                }
                Err(e) => self
                    .report
                    .notes
                    .push(format!("the color of body {label} was not set: {e}")),
            }
        }
        // Faces: each found by its point, grouped by body and appearance.
        let mut groups: BTreeMap<(BodyUid, String), (Look, Vec<String>)> = BTreeMap::new();
        let mut lost: BTreeMap<String, usize> = BTreeMap::new();
        for f in &faces {
            let (Some(body), Some(look)) = (
                f.get("body").and_then(Value::as_str),
                f.get("look").and_then(Look::read),
            ) else {
                continue;
            };
            let Some(uid) = self.bodies.get(body).copied() else {
                missing.push(body.to_owned());
                continue;
            };
            let Some(point) = point(f.get("point")) else {
                *lost.entry(body.to_owned()).or_default() += 1;
                continue;
            };
            let Some(face) = self.colored_face(uid, point) else {
                *lost.entry(body.to_owned()).or_default() += 1;
                continue;
            };
            let Some(id) = self.appearance_of(&look, &mut made) else {
                continue;
            };
            let (_, list) = groups
                .entry((uid, id))
                .or_insert_with(|| (look, Vec::new()));
            if !list.contains(&face) {
                list.push(face);
            }
        }
        for ((uid, id), (look, faces)) in groups {
            let label = names.get(&uid).cloned().unwrap_or_default();
            match self.doc.set_face_appearance(uid, &faces, Some(&id)) {
                Ok(()) => {
                    if let Some(entry) = self.entry_of(&look, &made) {
                        entry.faces += faces.len();
                    }
                }
                Err(e) => self.report.notes.push(format!(
                    "the colors of faces of body {label} were not set: {e}"
                )),
            }
        }
        missing.sort();
        missing.dedup();
        if !missing.is_empty() {
            self.report.notes.push(format!(
                "colors of bodies that did not come in, not set: {}",
                missing.join(", ")
            ));
        }
        if !lost.is_empty() {
            let lost: Vec<String> = lost.iter().map(|(b, n)| format!("{b} ({n})")).collect();
            self.report.notes.push(format!(
                "face colors not set (no face of the body where the file has it): {}",
                lost.join(", ")
            ));
        }
    }

    /// The document appearance of a look, made the first time its colour
    /// is asked for.
    fn appearance_of(&mut self, look: &Look, made: &mut Shades) -> Option<String> {
        if let Some((id, _)) = made.by_key.get(&look.key()) {
            return Some(id.clone());
        }
        let base = look.appearance_name();
        let doc = &*self.doc;
        let taken = |name: &str| {
            appearance::library().iter().any(|a| a.name == name)
                || doc.custom_appearances().iter().any(|a| a.name == name)
        };
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base} ({n})")))
            .take(1000)
            .find(|n| !taken(n))?;
        let change = AppearanceChange {
            name: Some(name.clone()),
            base_color: Some(look.color.map(|c| f64::from(c) / 255.0)),
            opacity: (look.opacity < 1.0).then_some(look.opacity),
            ..AppearanceChange::default()
        };
        match self.doc.create_appearance(&change) {
            Ok(id) => {
                made.by_key
                    .insert(look.key(), (id.clone(), self.report.appearances.len()));
                self.report.appearances.push(AppearanceReport {
                    name,
                    color: look.color,
                    opacity: look.opacity,
                    bodies: Vec::new(),
                    faces: 0,
                });
                Some(id)
            }
            Err(e) => {
                self.report
                    .notes
                    .push(format!("the color {name} was not made: {e}"));
                None
            }
        }
    }

    fn entry_of(&mut self, look: &Look, made: &Shades) -> Option<&mut AppearanceReport> {
        let (_, index) = made.by_key.get(&look.key())?;
        self.report.appearances.get_mut(*index)
    }

    /// The face of a body nearest a point the file colours it at, within
    /// 5 % of the body's size (SolidCraft's reach for a face's colour).
    fn colored_face(&self, uid: BodyUid, p: [f64; 3]) -> Option<String> {
        let kernel = self.doc.kernel();
        let shape = self.doc.body_shape(uid)?;
        let size = kernel
            .bounding_box(shape)
            .ok()
            .flatten()
            .map_or(0.0, |b| distance(b.min, b.max));
        let reach = (size * 0.05).max(super::refs::REACH);
        let mut best: Option<(f64, String)> = None;
        for face in kernel.faces(shape).ok()? {
            let Some(name) = face.names.first() else {
                continue;
            };
            let Ok(parsed) = name.parse::<FaceName>() else {
                continue;
            };
            let Ok(near) = kernel.face_point_normal(shape, &parsed, p) else {
                continue;
            };
            let d = distance(near.point, p);
            if best.as_ref().is_none_or(|(b, _)| d < *b) {
                best = Some((d, name.clone()));
            }
        }
        best.filter(|(d, _)| *d <= reach).map(|(_, name)| name)
    }
}

/// A point `[x, y, z]`.
fn point(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn looks_are_read_and_named_as_solidcraft_names_them() {
        let red =
            Look::read(&json!({"name": "Custom", "color": [204, 51, 51], "opacity": 1.0})).unwrap();
        assert_eq!(red.color, [204, 51, 51]);
        assert_eq!(red.appearance_name(), "Custom(204,51,51)");
        let glass =
            Look::read(&json!({"name": "Custom", "color": [210, 226, 240], "opacity": 0.35}))
                .unwrap();
        assert_eq!(glass.appearance_name(), "Custom(210,226,240,0.35)");
        let half =
            Look::read(&json!({"name": "Custom", "color": [1, 2, 3], "opacity": 0.5})).unwrap();
        assert_eq!(half.appearance_name(), "Custom(1,2,3,0.5)");
        let named = Look::read(&json!({"name": "Signal yellow", "color": [240, 200, 0]})).unwrap();
        assert_eq!(named.appearance_name(), "Signal yellow");
        assert_eq!(named.opacity, 1.0);
        // An old design's colour as fractions.
        let old = Look::read(&json!({"name": "Custom", "color": [1.0, 0.0, 0.0]})).unwrap();
        assert_eq!(old.color, [255, 0, 0]);
        assert!(Look::read(&json!({"name": "Custom"})).is_none());
        assert_ne!(red.key(), glass.key());
    }
}
