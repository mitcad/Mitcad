// SPDX-License-Identifier: MIT
//! Conversions to sheet metal (mitcad#5444): a `convert` sheet item
//! (`SCHEMA.md`, *Sheet metal*; the `.sldprt` decoder's insert bends of a
//! curved wall) as MitCad's `sheet_convert` with its rules.
//!
//! The item names the face that becomes the sheet's front (`face`, a face
//! reference by a point inside it and its surface's kind, found in the
//! replay as a dressup's faces are), the rip's `corner_gap` (cm) where the
//! wall has one, and `rules` as a face's. The material lies behind the
//! face, as Convert to Sheet Metal keeps it; the face's body is the one
//! converted.

use mitcad_model::sheet::SheetReferenceSide;
use serde_json::{Map, Value, json};

use mitcad_import_replay::report::InputProvenance;
use mitcad_import_replay::{Candidate, ImportKernel, Importer};

use crate::sheet::Sheets;

/// The conversions to sheet metal of the sheet family.
pub trait Converts<K: ImportKernel> {
    /// A body converted to sheet metal from one of its faces, as a
    /// `sheet_convert`, the rules first where none of its rule were made
    /// before.
    fn sheet_convert_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;
}

impl<K: ImportKernel> Converts<K> for Importer<'_, K> {
    fn sheet_convert_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let face = sheet
            .get("face")
            .and_then(Value::as_object)
            .ok_or("the face it converts from was not decoded")?;
        let fp = mitcad_dump::Fingerprint::from_map(face.clone());
        if fp.point_on_face.is_none() {
            return Err("the face it converts from was not decoded".to_owned());
        }
        let (body, name) = mitcad_import_replay::internal::refs::resolve_face(self.doc, &fp)
            .ok_or("the face it converts from was not found in the replay")?;
        let rules = sheet
            .get("rules")
            .and_then(Value::as_object)
            .ok_or("its rules were not decoded")?;
        let (rules_def, inferred) = self.sheet_rules_def(rules, "front")?;
        let rules_name = rules
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
            .map_or_else(|| "Sheet rules".to_owned(), |n| format!("Sheet rules {n}"));
        let existing = self.sheet_rules_made(&rules_name, SheetReferenceSide::Front);
        let mut defs = Vec::new();
        let rules_ref = match existing {
            Some(uid) => json!(uid.to_string()),
            None => {
                let mut def = rules_def;
                def["_import_name"] = json!(rules_name);
                defs.push(def);
                json!("$0")
            }
        };
        let mut convert = json!({"type": "sheet_convert", "rules": rules_ref,
            "body": body.to_string(), "face": name.to_string()});
        if let Some(gap) = sheet.get("corner_gap") {
            convert["corner_gap"] = self.sheet_value(gap, "corner gap")?;
        }
        defs.push(convert);
        let mut c = Candidate::new(defs.remove(0));
        c.defs.extend(defs);
        c.input_provenance = if inferred.is_empty() {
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
