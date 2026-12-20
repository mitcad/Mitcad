// SPDX-License-Identifier: MIT
//! Contour flanges (mitcad#2930): a `contour` sheet item (`SCHEMA.md`,
//! *Sheet metal*; the `.sldprt` decoder's base flange of an open profile)
//! as MitCad's `sheet_contour` with its rules.
//!
//! The item names its sketch (`profile`, as an extrusion's), the lines the
//! chain runs along in order (`curves`, the file's sketch curve ids; an arc
//! between two lines is the bend there, of its radius, mitcad#5489), the
//! material's `side` of travel (`left`, `right`), its `width` (cm) and how
//! it runs from the sketch plane (`width_type`: `one` along the sketch's
//! normal, `reverse` against it, `symmetric` about the plane), the bends'
//! `radius` (cm) and `rules` as a face's. The chain is the sheet's surface
//! on the rules' reference side (the front), the material on `side` of it.

use mitcad_dump::Reference;
use mitcad_model::sheet::SheetReferenceSide;
use serde_json::{Map, Value, json};

use mitcad_import_replay::report::InputProvenance;
use mitcad_import_replay::{Candidate, ImportKernel, Importer};

use crate::sheet::Sheets;

/// The contour flanges of the sheet family.
pub trait Contours<K: ImportKernel> {
    /// A base flange of an open profile as a `sheet_contour` of its lines,
    /// the rules first where none of its rule were made before.
    fn sheet_contour_item(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;
}

impl<K: ImportKernel> Contours<K> for Importer<'_, K> {
    fn sheet_contour_item(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        let profiles: Vec<Reference> = sheet
            .get("profile")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| Some(Reference::from_map(v.as_object()?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        let info = &self.sketches[&sketch];
        let curves: Vec<String> = sheet
            .get("curves")
            .and_then(Value::as_array)
            .ok_or("its lines were not decoded")?
            .iter()
            .map(|c| {
                c.as_str()
                    .and_then(|id| info.ids.get(id))
                    .cloned()
                    .ok_or_else(|| format!("its line {c} is not in its sketch"))
            })
            .collect::<Result<_, _>>()?;
        let sketch_uid = info.uid.to_string();
        let side = match sheet.get("side").and_then(Value::as_str) {
            Some(s @ ("left" | "right")) => s,
            _ => return Err("its material's side was not decoded".to_owned()),
        };
        let width = self.sheet_value(sheet.get("width").unwrap_or(&Value::Null), "width")?;
        let radius =
            self.sheet_value(sheet.get("radius").unwrap_or(&Value::Null), "bend radius")?;
        let rules = sheet
            .get("rules")
            .and_then(Value::as_object)
            .ok_or("its rules were not decoded")?;
        let (rules_def, inferred) = self.sheet_rules_def(rules, "front")?;
        let name = rules
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
            .map_or_else(|| "Sheet rules".to_owned(), |n| format!("Sheet rules {n}"));
        let existing = self.sheet_rules_made(&name, SheetReferenceSide::Front);
        let mut defs = Vec::new();
        let rules_ref = match existing {
            Some(uid) => json!(uid.to_string()),
            None => {
                let mut def = rules_def;
                def["_import_name"] = json!(name);
                defs.push(def);
                json!("$0")
            }
        };
        let mut contour = json!({"type": "sheet_contour", "rules": rules_ref,
            "sketch": sketch_uid, "curves": curves, "width": width, "side": side,
            "radius": radius});
        match sheet.get("width_type").and_then(Value::as_str) {
            Some("one") | None => {}
            Some("reverse") => contour["reverse"] = json!(true),
            Some("symmetric") => contour["symmetric"] = json!(true),
            Some(other) => return Err(format!("its width of type {other} is not known")),
        }
        defs.push(contour);
        let mut c = Candidate::new(defs.remove(0));
        c.defs.extend(defs);
        c.input_provenance = if !last_sketch && inferred.is_empty() {
            InputProvenance::Read
        } else {
            InputProvenance::Inferred
        };
        if !inferred.is_empty() && existing.is_none() {
            c.note = Some(format!(
                "rules' inputs not read from the file: {}",
                inferred.join("; ")
            ));
        }
        Ok(vec![c])
    }
}
