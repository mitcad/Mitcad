// SPDX-License-Identifier: MIT
//! Sheet-metal items (mitcad#211): the decoded sheet items of the dump
//! (`SCHEMA.md`, *Sheet metal*) as Mitcad's native sheet features
//! (`reference/sheet-metal.md`, *Sheet rules and base Face*, *Folded sheet features*).
//!
//! A sheet item's detail is `{"sheet": {"kind": ..., ...}}`, written by the
//! `.ipt` and `.f3d` decoders alike. A face brings the rules its body
//! follows: the first face of a rule makes a `sheet_rules` feature (named
//! after the file's rule) with the face, in the face's item; later faces
//! of the same rule use it. Inputs the decoder could not read are listed in
//! the rules' `inferred`, and make the candidate `inferred` with a note
//! naming them.

use mitcad_dump::{Reference, TimelineItem};
use mitcad_model::FeatureUid;
use mitcad_model::features::FeatureDef;
use mitcad_model::sheet::SheetReferenceSide;
use mitcad_vec3::{add, cross, dot, norm, sub, unit_div};
use serde_json::{Map, Value, json};

use mitcad_import_replay::report::InputProvenance;
use mitcad_import_replay::{Candidate, ImportKernel, Importer};

/// A reference of the sheet item's JSON (a parameter, a profile).
fn reference(v: &Value) -> Option<Reference> {
    v.as_object().map(|m| Reference::from_map(m.clone()))
}

fn vector(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ])
}

/// The name of the rules feature made for a rule of the file.
fn rules_name(rules: &Map<String, Value>) -> String {
    match rules.get("name").and_then(Value::as_str) {
        Some(n) if !n.trim().is_empty() => format!("Sheet rules {n}"),
        _ => "Sheet rules".to_owned(),
    }
}

/// The sheet-metal family of the replay (mitcad#211, mitcad#785): sheet
/// items as Mitcad's native sheet features. The core reaches it through
/// `Families::sheet_item` and `Families::dressups_on_sheets`.
pub trait Sheets<K: ImportKernel> {
    /// The candidates of a sheet item.
    fn sheet_item(
        &mut self,
        index: i64,
        item: &TimelineItem,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// A rule's value: a parameter reference (its imported parameter or
    /// value, mm), or a number given as `{"value": v}` (unitless).
    fn sheet_value(&self, v: &Value, what: &str) -> Result<Value, String>;

    /// The `sheet_rules` definition of a decoded rule, with the reference
    /// side, and the inputs the decoder did not read.
    fn sheet_rules_def(
        &self,
        rules: &Map<String, Value>,
        side: &str,
    ) -> Result<(Value, Vec<String>), String>;

    /// An earlier rules feature made for this rule of the file with this
    /// reference side (the file's faces of one rule share it; its values
    /// are the rule's parameters).
    fn sheet_rules_made(&self, name: &str, side: SheetReferenceSide) -> Option<FeatureUid>;

    /// A sheet-metal face: the regions of its profile in its sketch as a
    /// `sheet_face`, its material on the side of the sketch's plane the
    /// decoded direction points to (the rules' reference side: `front`
    /// along the Mitcad sketch's normal, `back` against it).
    fn sheet_face(
        &mut self,
        index: i64,
        item: &TimelineItem,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// A face whose regions make new sheet bodies (`sheet_face` without a
    /// body), with the rules of its rule and side.
    fn sheet_new_face(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// A sheet-metal cut (mitcad#211, mitcad#242): a cut of sketch profiles
    /// straight along the sketch's normal, as the file's cut with neither
    /// option set goes (through a bend too), as a `sheet_cut` of mode
    /// `straight` with the file's extent (a distance or through all) and
    /// direction, when it goes into the material at least the sheet's
    /// thickness. A cut of part of the thickness has no sheet counterpart
    /// and is not translated.
    fn sheet_cut(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// A flange whose edge, position and length datum the decoder read
    /// (the `.f3d` edge flange): the edge found in the replay by its
    /// geometry is a boundary of a panel (`sheet_reference`); the flange
    /// turns towards the side of the face the edge was selected on (a back
    /// face's edge: a positive angle, towards the material's front-to-back
    /// normal).
    fn sheet_edge_flange(
        &mut self,
        sheet: &Map<String, Value>,
        edges: &[Map<String, Value>],
        count: usize,
    ) -> Result<Vec<Candidate>, String>;

    /// A face joined to the sheet (the `.ipt` face of operation join,
    /// mitcad#242). Its material is its sketch's slab, along the decoded
    /// direction (against it for side 1). Where that slab is a panel's of
    /// the sheet (the sketch on the panel's front or back surface, the
    /// material going into it), the face is joined in that plane: a
    /// `sheet_face` joined to the sheet body, which adds its regions to the
    /// panel it touches (`read`) *(verified: the two joined faces the
    /// corpora reach with a valid sheet, which #211 took for double bends
    /// because it did not read the side)*. A face at an angle to the panels
    /// is joined by a bend between edges the file names by B-rep naming
    /// ids (not decoded yet): it falls back with that reason.
    fn sheet_joined_face(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// A corner round or chamfer (the `.ipt` sheet-metal corners): its
    /// edges, read by their names (mitcad#242), found in the replay as a
    /// fillet's or chamfer's given edges are (an item without them: from
    /// the history state, as before), each the thickness edge where
    /// two walls of a panel meet, which `sheet_reference` names as the
    /// corner of the panel's contour; then `sheet_corner_round` with the
    /// radius, or `sheet_corner_chamfer` with the distances (first along
    /// the incoming boundary; a two-distance chamfer either way round).
    fn sheet_corner(
        &mut self,
        kind: &str,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String>;

    /// A rounding's or chamfer's candidate as sheet corner rounds or
    /// chamfers: where every edge is the thickness edge at a straight corner
    /// of a valid sheet's panel (`sheet_reference`), the same geometry as
    /// `sheet_corner_round` / `sheet_corner_chamfer` of those corners.
    fn as_sheet_corners(&self, c: &Candidate, round: bool) -> Option<Candidate>;

    /// An ordinary rounding's or chamfer's candidates on a sheet, each tried
    /// first as the sheet corners it rounds or bevels, where all its edges
    /// are such corners: the same geometry, and the body stays a sheet for
    /// the sheet items after it (mitcad#211).
    fn dressups_on_sheets(&self, candidates: Vec<Candidate>, round: bool) -> Vec<Candidate>;

    /// Why a body is not a valid sheet, naming the timeline item that took
    /// its sheet meaning away (the sheet state's `invalidated` or first
    /// blocker): the note of a sheet item that falls back there.
    fn lost_sheet(&self, body: &str, state: &Value) -> String;

    /// A bend between two faces of the sheet (the `.ipt` bend, mitcad#242):
    /// its two edges read from the file by their names, found in the
    /// replay, each a straight boundary of a panel. Mitcad's `sheet_bend`
    /// joins two separate sheet bodies by their already placed ports
    /// (`tangent_ports`), or opens a shared coplanar seam of one body
    /// (`virtual_sharp`); a bend between two panels of one body that meet
    /// at no seam closes a loop of material, which the model does not
    /// make.
    fn sheet_bend_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;

    /// A bend between edges of parallel panels of two sheet bodies (the
    /// `.ipt` bend whose bend record's kinds are 3 and 5, mitcad#280): two
    /// opposite 45-degree bends and a straight between them, Mitcad's
    /// `sheet_bend` of port mode `double`. The fixed edge (whose panel stays
    /// whole) is the one pointing along the bend record's axis × direction
    /// away from its panel's material; the direction must point from its
    /// panel's plane to the other's. The body the file's bend works on keeps
    /// its id; the other is consumed.
    fn sheet_double_bend(
        &mut self,
        sheet: &Map<String, Value>,
        edges: &[Map<String, Value>],
        found: &[(String, Value)],
    ) -> Result<Vec<Candidate>, String>;

    /// A fold along a line of its sketch as a `sheet_fold`: a `.sldprt`
    /// sketched bend (mitcad#6212), or the one case of the `.ipt` fold whose
    /// fixed side and direction are decoded (mitcad#242, mitcad#280;
    /// [`fold_form`]).
    fn sheet_fold_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;

    /// The thickness of a sheet's rules.
    fn sheet_thickness(&self, state: &Value) -> Option<f64>;

    /// A flange's offsets (`{start, end}`) from a width extent of the
    /// `.ipt` (mitcad#242: `from`, `to` the ends of the edge the offsets
    /// `offset_from`, `offset_to` are measured from, cm): the boundary's
    /// axial start is its chart edge's end where the panel's front-to-back
    /// sign is positive, else its start (as the model's port frame).
    fn sheet_offsets(
        &self,
        state: &Value,
        b: &Value,
        x: &Value,
    ) -> Result<(&'static str, Value), String>;

    /// A sheet body's state at the marker, as the `sheet_state` query
    /// answers it (mitcad#778: asked of the model, without the api).
    fn sheet_state(&self, body: &str) -> Result<Value, String>;

    /// Every sheet body's state at the marker (the `sheet_state` query
    /// without a body).
    fn sheet_states(&self) -> Result<Value, String>;

    /// A sheet-metal rules feature's rules at the marker, as the
    /// `sheet_rules` query answers them.
    fn sheet_rules(&self, feature: &str) -> Result<Value, String>;

    /// The semantic reference of a sheet body's edge (`at`: a point on
    /// it, mm), as the `sheet_reference` query answers it.
    fn sheet_reference(
        &self,
        body: &str,
        edge: &str,
        at: Option<[f64; 3]>,
    ) -> Result<Value, String>;

    /// The sheet body a sheet item works on: its decoded body, else the
    /// document's only valid sheet body.
    fn sheet_body(&self, sheet: &Map<String, Value>) -> Result<String, String>;

    /// A sheet-metal flange on one edge (mitcad#211). The decoder gives the
    /// flange's stored path across the middle of the edge (from the
    /// stationary tangent line on the inner face through the bend to the
    /// flange's end), the point its length is measured from, and its angle,
    /// length and bend radius parameters. Here:
    ///
    /// - the panel is the one whose inner or outer surface holds the path's
    ///   start, and the boundary is the panel's straight free boundary the
    ///   path's start direction meets first;
    /// - the bend goes towards the side of the surface the path starts on
    ///   (the back surface: a positive angle, towards the material's
    ///   front-to-back normal; the front: a negative one);
    /// - the position is the one whose distance from the boundary to the
    ///   tangent line (`inside`: the outer setback, `outside`: the inner
    ///   setback, `bend_line`: half the allowance) is the path start's;
    /// - the length's mode is `outer` or `inner` where its datum is the
    ///   outer or inner virtual sharp of the bend, `tangent` on the tangent
    ///   line.
    ///
    /// Each must match exactly one choice within 1e-3 mm, or the flange is
    /// not translated. The flange's edges (one or several) are those the
    /// decoder read by their names (mitcad#242): one `sheet_flange` per
    /// edge with those inputs, the path's boundary among them.
    fn sheet_flange(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;

    /// A hem (the `.f3d` hem, mitcad#1364, mitcad#1378): the flange
    /// `hem_as_flange` makes of it, on its edge as an edge flange's (a
    /// rolled hem a flange past 180 degrees with no wall; a teardrop, rope
    /// or double hem the flange's hem of that form).
    fn sheet_hem(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;

    /// Why the sheet item works on a body that is no longer a valid sheet
    /// (mitcad#2117), before its edges are looked for: its decoded body,
    /// else the document's only valid sheet body, else, where no sheet body
    /// is valid, the only sheet body there is; the note names the item that
    /// took the sheet meaning away ([`Sheets::lost_sheet`]). `None` where
    /// the body is a valid sheet or none is known.
    fn sheet_lost_before(&self, sheet: &Map<String, Value>) -> Option<String>;

    /// Why an edge the file names (`fp`, found in the file's history) is
    /// not found in the replay: the first deviation, where the decoder
    /// found it, its middle and length, and the nearest edge of the
    /// replay's bodies to that middle with its distance and length.
    fn edge_not_found(&self, fp: &mitcad_dump::Fingerprint) -> String;

    /// The sheet domain (`{kind, id}`, the `sheet_reference` answer's) of a
    /// face the file names (mitcad#2117), found in the replay by its
    /// geometry, on the sheet body `body`; `what` names the face in the
    /// reasons.
    fn sheet_face_domain(
        &self,
        body: &str,
        face: &Map<String, Value>,
        what: &str,
    ) -> Result<Value, String>;

    /// An Unfold (the `.f3d` Unfold, mitcad#2117): its stationary face and
    /// its bends' faces read from the file by their names, found in the
    /// replay, a panel and bends of the sheet (`sheet_reference`), as a
    /// `sheet_unfold` of those bends (each once: the file names both
    /// faces of a bend) about that panel.
    fn sheet_unfold_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;

    /// A Refold (the `.f3d` Refold, mitcad#2117): it names its body only,
    /// and closes the bends the Unfold it is paired with opened: a
    /// `sheet_refold` of the last `sheet_unfold` of its body, every bend
    /// that Unfold still holds open.
    fn sheet_refold_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String>;

    /// The `.f3d` wall ends' signed offsets of one edge (mitcad#4378,
    /// `edge_offsets` of the flange item) as the flange's `offsets` or
    /// `width` fields: from the edge's own ends `offsets` where both
    /// narrow the wall, else a `middle` width of half the edge's `length`
    /// (mm) and each offset; between two picked objects with no offset a
    /// `between` width. `along`: the file's edge runs along the boundary's
    /// axial direction.
    fn sheet_offset_width(
        &self,
        offsets: &Map<String, Value>,
        along: Option<bool>,
        length: Option<f64>,
    ) -> Result<Map<String, Value>, String>;

    /// A to-object flange's target (mitcad#4378, `to` of the flange item)
    /// as the length's `to`: a construction or origin plane, a planar face
    /// or a point. Refused with an offset from it.
    fn sheet_flange_target(&self, to: &Value) -> Result<Value, String>;

    /// An object picked for a flange's width or length (a plane, a planar
    /// face or a point) as a geometry reference; none where it is not in
    /// the replay.
    fn sheet_pick(&self, r: &Value) -> Option<Value>;
}

impl<K: ImportKernel> Sheets<K> for Importer<'_, K> {
    fn sheet_item(
        &mut self,
        index: i64,
        item: &TimelineItem,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        match sheet.get("kind").and_then(Value::as_str) {
            Some("face") => self.sheet_face(index, item, sheet),
            Some("flange") => self.sheet_flange(sheet),
            Some("cut") => self.sheet_cut(index, sheet),
            Some(kind @ ("corner_round" | "corner_chamfer")) => self.sheet_corner(kind, sheet),
            Some("bend") => self.sheet_bend_item(sheet),
            Some("fold") => self.sheet_fold_item(sheet),
            Some("hem") => self.sheet_hem(sheet),
            Some("unfold") => self.sheet_unfold_item(sheet),
            Some("refold") => self.sheet_refold_item(sheet),
            Some("contour") => crate::contour::Contours::sheet_contour_item(self, index, sheet),
            Some("convert") => crate::convert::Converts::sheet_convert_item(self, sheet),
            Some(kind) => Err(format!("a sheet-metal {kind}: not translated yet")),
            None => Err("a sheet-metal item of no kind".to_owned()),
        }
    }

    fn sheet_value(&self, v: &Value, what: &str) -> Result<Value, String> {
        // A rule's expression of the file's parameters (the `.f3d` rule's
        // `Thickness * 0.5` as `d7 * 0.5`): in the imported parameters'
        // names, when every name in it was imported.
        if v.get("name").is_none()
            && let Some(e) = v.get("expression").and_then(Value::as_str)
        {
            let mut out = String::new();
            let mut word = String::new();
            let mut ok = true;
            let flush = |word: &mut String, out: &mut String, ok: &mut bool| {
                if word.is_empty() {
                    return;
                }
                if word.starts_with(|c: char| c.is_ascii_digit()) {
                    out.push_str(word);
                } else if let Some(name) = self.params.get(word.as_str()) {
                    out.push_str(name);
                } else {
                    *ok = false;
                }
                word.clear();
            };
            for c in e.chars() {
                if c.is_alphanumeric() || c == '_' || c == '.' {
                    word.push(c);
                } else {
                    flush(&mut word, &mut out, &mut ok);
                    out.push(c);
                }
            }
            flush(&mut word, &mut out, &mut ok);
            if ok {
                return Ok(json!(out));
            }
        }
        if let Some(r) = reference(v)
            && let Some(value) = self.value(&Some(r))
        {
            return Ok(value);
        }
        v.get("value")
            .and_then(Value::as_f64)
            .map(|x| json!(x))
            .ok_or_else(|| format!("its rule's {what} was not decoded"))
    }

    fn sheet_rules_def(
        &self,
        rules: &Map<String, Value>,
        side: &str,
    ) -> Result<(Value, Vec<String>), String> {
        let get = |k: &str| rules.get(k).unwrap_or(&Value::Null);
        let relief = |k: &str| -> Result<Value, String> {
            let r = get(k);
            Ok(json!({
                "type": r["type"].as_str().ok_or_else(|| format!("no {k} type"))?,
                "width": self.sheet_value(&r["width"], &format!("{k} width"))?,
                "depth": self.sheet_value(&r["depth"], &format!("{k} depth"))?,
            }))
        };
        let def = json!({
            "type": "sheet_rules",
            "thickness": self.sheet_value(get("thickness"), "thickness")?,
            "bend_radius": self.sheet_value(get("bend_radius"), "bend radius")?,
            "allowance": {"type": "k_factor", "k": self.sheet_value(get("k_factor"), "K-factor")?},
            "reference_side": side,
            "bend_relief": relief("bend_relief")?,
            "corner_relief": relief("corner_relief")?,
            // The import replays the file's corners as they are built
            // (mitcad#2342): no automatic corner relief at flange corners.
            "flange_corner_relief": false,
        });
        let inferred = get("inferred")
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Ok((def, inferred))
    }

    fn sheet_rules_made(&self, name: &str, side: SheetReferenceSide) -> Option<FeatureUid> {
        self.doc
            .features()
            .take(self.doc.marker())
            .filter(|f| !f.suppressed && f.name == name)
            .find(|f| matches!(&f.def, FeatureDef::SheetRules(d) if d.reference_side == side))
            .map(|f| f.uid)
    }

    fn sheet_face(
        &mut self,
        index: i64,
        _item: &TimelineItem,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        match sheet.get("operation").and_then(Value::as_str) {
            Some("NewBodyFeatureOperation") => self.sheet_new_face(index, sheet),
            Some("JoinFeatureOperation") => self.sheet_joined_face(index, sheet),
            other => Err(format!("a sheet-metal face of operation {other:?}")),
        }
    }

    fn sheet_new_face(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        let profiles: Vec<Reference> = sheet
            .get("profile")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(reference).collect())
            .unwrap_or_default();
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        // The regions the decoded loops select (`.f3d`), else those of the
        // measured profiles (`.ipt`).
        let sets = match self.mapped_set(sheet, sketch) {
            Some(set) => vec![set],
            None => self.region_sets(&profiles, sketch, None, None)?,
        };
        let info = &self.sketches[&sketch];
        let frame = self
            .doc
            .sketch_output(info.uid)
            .map(|o| o.frame)
            .ok_or("its sketch did not evaluate")?;
        let sketch_uid = info.uid.to_string();
        // The material along the file's sketch normal (the `.f3d` base
        // flange), or along a decoded direction.
        let direction = if sheet.get("along_sketch_normal") == Some(&json!(true)) {
            info.frame.normal()
        } else {
            material_direction(sheet)?
        };
        let along = dot(direction, frame.normal());
        if along.abs() < 1e-6 {
            return Err("its material direction lies in the sketch's plane".to_owned());
        }
        let side = if along > 0.0 { "front" } else { "back" };
        let rules = sheet
            .get("rules")
            .and_then(Value::as_object)
            .ok_or("its rules were not decoded")?;
        let (rules_def, inferred) = self.sheet_rules_def(rules, side)?;
        let name = rules_name(rules);
        let existing = self.sheet_rules_made(
            &name,
            if side == "front" {
                SheetReferenceSide::Front
            } else {
                SheetReferenceSide::Back
            },
        );
        let mut candidates = Vec::new();
        for set in &sets {
            let regions: Vec<Value> = set
                .keys
                .iter()
                .map(|r| json!({"sketch": sketch_uid, "region": r}))
                .collect();
            let mut defs = Vec::new();
            let rules_ref = match existing {
                Some(uid) => json!(uid.to_string()),
                None => {
                    let mut def = rules_def.clone();
                    def["_import_name"] = json!(name);
                    defs.push(def);
                    json!("$0")
                }
            };
            defs.push(json!({"type": "sheet_face", "rules": rules_ref, "profiles": regions}));
            let mut c = Candidate::new(defs.remove(0));
            c.defs.extend(defs);
            c.guess = set.guess;
            let read = !set.guess && !last_sketch && inferred.is_empty();
            c.input_provenance = if read {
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
            candidates.push(c);
        }
        Ok(candidates)
    }

    fn sheet_cut(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        if sheet.get("operation").and_then(Value::as_str) != Some("CutFeatureOperation") {
            return Err("a sheet-metal cut that does not cut".to_owned());
        }
        let profiles: Vec<Reference> = sheet
            .get("profile")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(reference).collect())
            .unwrap_or_default();
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        let body = self.sheet_body(sheet)?;
        let state = self.sheet_state(&body)?;
        if state["status"] != "valid" {
            return Err(self.lost_sheet(&body, &state));
        }
        let rules_uid = state["rules"].as_str().ok_or("its sheet has no rules")?;
        let rules = self.sheet_rules(rules_uid)?;
        let t = rules["rules"]["thickness"]
            .as_f64()
            .ok_or("its rules have no thickness")?;
        // Its two options beyond an extrusion's: slot 31, cut across the
        // bends (the profile cut from the developed sheet, mitcad#280
        // *(verified: the one such cut of the corpora gives its state)*),
        // and slot 33 (cut normal to the face by the defaults' order; true
        // in no cut of the corpora, not decoded). A cut with neither is an
        // extrusion's straight cut.
        let option = |k: usize| sheet["options"][k] == json!(true);
        if option(1) {
            return Err(
                "a sheet-metal cut with its slot-33 option set (normal to the face): not \
                 decoded"
                    .to_owned(),
            );
        }
        let across = option(0);
        let extent = sheet.get("extentOne").cloned().unwrap_or(Value::Null);
        let extent = match extent["_type"].as_str() {
            Some("ThroughAllExtentDefinition") => json!({"type": "through_all"}),
            Some("DistanceExtentDefinition") => {
                let d = reference(&extent["distance"])
                    .as_ref()
                    .and_then(Reference::parameter)
                    .and_then(|p| p.value)
                    .ok_or("its distance was not decoded")?;
                if d.abs() * 10.0 < t - 1e-6 {
                    return Err(format!(
                        "a cut {:.4} mm deep into a sheet {t:.4} mm thick: not a cut through \
                         the sheet",
                        d.abs() * 10.0
                    ));
                }
                let value = self
                    .value(&reference(&extent["distance"]))
                    .ok_or("its distance was not decoded")?;
                json!({"type": "distance", "distance": match (d < 0.0, value) {
                    (true, Value::String(name)) => json!(format!("-({name})")),
                    (true, v) => json!(-v.as_f64().unwrap_or(0.0)),
                    (false, v) => v,
                }})
            }
            other => return Err(format!("a sheet-metal cut with the extent {other:?}")),
        };
        if sheet.get("extentType").and_then(Value::as_str) != Some("OneSideFeatureExtentType") {
            return Err("a sheet-metal cut to two sides".to_owned());
        }
        let info = &self.sketches[&sketch];
        let frame = self
            .doc
            .sketch_output(info.uid)
            .map(|o| o.frame)
            .ok_or("its sketch did not evaluate")?;
        let sketch_uid = info.uid.to_string();
        let direction = sheet
            .get("direction")
            .and_then(vector)
            .and_then(unit_div)
            .ok_or("its direction was not decoded")?;
        let along = dot(direction, frame.normal());
        if along.abs() < 1.0 - 1e-6 {
            return Err("its direction is not normal to its sketch".to_owned());
        }
        // Across the bends: cut from the developed sheet, every bend opened
        // while the panel whose surface holds the sketch stays.
        let developed = if across {
            let mut panels = Vec::new();
            for chart in state["charts"].as_array().into_iter().flatten() {
                if chart["domain"]["kind"] != "panel" {
                    continue;
                }
                let f = &chart["embedding"]["front_frame"];
                let (Some(o), Some(x), Some(y)) = (
                    vector(&f["origin"]),
                    vector(&f["x_axis"]),
                    vector(&f["y_axis"]),
                ) else {
                    continue;
                };
                let n = unit_div(cross(x, y)).ok_or("a panel without a plane")?;
                let q = dot(sub(frame.origin, o), n).abs();
                if dot(n, frame.normal()).abs() > 1.0 - 1e-9 && (q <= 1e-4 || (q - t).abs() <= 1e-4)
                {
                    panels.push(chart["domain"]["id"].clone());
                }
            }
            let [panel] = panels.as_slice() else {
                return Err(format!(
                    "a cut across the bends whose sketch lies on {} panels' surfaces (one is \
                     needed)",
                    panels.len()
                ));
            };
            let bends: Vec<Value> = state["bends"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| b["id"].clone())
                .collect();
            Some((panel.clone(), bends))
        } else {
            None
        };
        let sets = self.region_sets(&profiles, sketch, None, None)?;
        let mut candidates = Vec::new();
        for set in &sets {
            let regions: Vec<Value> = set
                .keys
                .iter()
                .map(|r| json!({"sketch": sketch_uid, "region": r}))
                .collect();
            let def = match &developed {
                Some((panel, bends)) => json!({
                    "type": "sheet_cut", "body": body, "stationary": panel,
                    "open_bends": bends, "profiles": regions,
                }),
                None => json!({
                    "type": "sheet_cut", "body": body, "mode": "straight",
                    "extent": extent, "flip": along < 0.0, "profiles": regions,
                }),
            };
            let mut c = Candidate::new(def);
            c.guess = set.guess;
            c.input_provenance = if c.guess || last_sketch {
                InputProvenance::Inferred
            } else {
                InputProvenance::Read
            };
            candidates.push(c);
        }
        Ok(candidates)
    }

    fn sheet_edge_flange(
        &mut self,
        sheet: &Map<String, Value>,
        edges: &[Map<String, Value>],
        count: usize,
    ) -> Result<Vec<Candidate>, String> {
        // A body whose sheet an earlier item took away (a fallback's base
        // feature, an ordinary feature): the note names that item, as a
        // cut's and a joined face's do, before its edges are looked for
        // (mitcad#2117).
        if let Some(note) = self.sheet_lost_before(sheet) {
            return Err(note);
        }
        let position = flange_position(sheet.get("position").and_then(Value::as_str))?;
        // Height datum 3: from the plane tangent to the bend's outer
        // surface, normal to the wall (mitcad#242) *(verified as above)*.
        let mode = match sheet.get("length_mode").and_then(Value::as_str) {
            Some(m @ ("inner" | "outer")) => m,
            Some("tangent") => "outer_tangent",
            // The wall's straight length from the bend's tangent line (a
            // rolled hem's 0, mitcad#1378).
            Some("straight") => "tangent",
            other => return Err(format!("length datum {other:?} is not known")),
        };
        // The width owners with the edge each is for (mitcad#4378: one per
        // edge where a flange on several edges has one per edge).
        let widths: Vec<(String, Value, Option<u64>)> = sheet
            .get("widths")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|w| {
                Some((
                    w.get("role")?.as_str()?.to_owned(),
                    w.get("parameter")?.clone(),
                    w.get("edge").and_then(Value::as_u64),
                ))
            })
            .collect();
        // The `.f3d` wall ends' signed offsets per edge (mitcad#4378).
        let edge_offsets: Vec<Map<String, Value>> = sheet
            .get("edge_offsets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|o| o.as_object().cloned())
            .collect();
        // Each edge in the replay (an edge may come twice in the inputs):
        // its body, name, boundary and the side its face is on.
        let mut found: Vec<FoundEdge> = Vec::new();
        // Each found edge's ends in the file (cm), for the corners its
        // walls make (mitcad#3807).
        let mut ends: Vec<Option<([f64; 3], [f64; 3])>> = Vec::new();
        // Each found edge's length in the replay (mm), for the offsets of
        // its wall's ends (mitcad#4378).
        let mut lengths: Vec<Option<f64>> = Vec::new();
        for edge in edges {
            let fp = mitcad_dump::Fingerprint::from_map(edge.clone());
            let Some(mid) = fp.mid_point else {
                return Err(self.edge_not_found(&fp));
            };
            // The replay's edge; or, where the replay has the file's one
            // straight edge as several (a base face over collinear sketch
            // lines: a wall per line, mitcad#2117), those edges end to end,
            // the flange then along their whole run from the first.
            // Only among the bodies of the item's own component: a flange
            // bends its own component's sheet, and another component's
            // body may have an edge at the same place (mitcad#4267: the
            // walls of three components of an enclosure).
            use mitcad_import_replay::internal::refs;
            let component = self.component;
            let own = |b: mitcad_model::BodyUid| self.doc.body_component(b) == Some(component);
            let (body, name, run) = match refs::resolve_edge_where(self.doc, &fp, &own) {
                Some((body, name)) => (body.to_string(), name.to_string(), false),
                None => match refs::resolve_edge_chain(self.doc, &fp, &own) {
                    Some((body, names)) if names.len() > 1 => {
                        (body.to_string(), names[0].to_string(), true)
                    }
                    _ => return Err(self.edge_not_found(&fp)),
                },
            };
            if found.iter().any(|f| f.0 == body && f.1 == name) {
                continue;
            }
            // (The edge's own body: its sheet may be gone where another
            // body is a valid sheet.)
            let state = self.sheet_state(&body)?;
            if matches!(state["status"].as_str(), Some("invalid" | "blocked")) {
                return Err(self.lost_sheet(&body, &state));
            }
            let answer = self.sheet_reference(&body, &name, Some(mid.map(|x| x * 10.0)))?;
            let boundary = answer
                .get("boundary")
                .filter(|b| b.is_object())
                .cloned()
                .ok_or_else(|| format!("its edge {name} is not a panel's boundary"))?;
            if answer["straight"] != true {
                return Err("its edge is not straight".to_owned());
            }
            // The surface its face is: by the edge's name, or, for an edge
            // named after an ordinary feature (material a Join added),
            // where `sheet_reference` found it (mitcad#2117).
            let on_back = match answer["surface"].as_str() {
                Some("back") => true,
                Some("front") => false,
                _ if name.contains("sheet_back(") => true,
                _ if name.contains("sheet_front(") => false,
                _ => return Err(format!("its edge {name} is not on a panel's surface")),
            };
            // Whether the file's edge runs along the boundary's axial
            // direction (where Mitcad's flange offsets start), for the
            // widths measured from the edge's ends.
            let along = match (
                fp.start_point,
                fp.end_point,
                answer["axial"]["start"].as_array(),
                answer["axial"]["end"].as_array(),
            ) {
                (Some(Some(s)), Some(Some(e)), Some(a), Some(b))
                    if a.len() == 3 && b.len() == 3 =>
                {
                    let axis: Vec<f64> = (0..3)
                        .map(|i| b[i].as_f64().unwrap_or(0.0) - a[i].as_f64().unwrap_or(0.0))
                        .collect();
                    Some((0..3).map(|i| (e[i] - s[i]) * axis[i]).sum::<f64>() > 0.0)
                }
                _ => None,
            };
            lengths.push(
                match (
                    vector(&answer["axial"]["start"]),
                    vector(&answer["axial"]["end"]),
                ) {
                    (Some(a), Some(b)) => Some(norm(sub(b, a))),
                    _ => None,
                },
            );
            found.push((body, name, boundary, on_back, along, run));
            ends.push(match (fp.start_point, fp.end_point) {
                (Some(Some(s)), Some(Some(e))) => Some((s, e)),
                _ => None,
            });
        }
        if found.len() != count {
            return Err(format!(
                "{} of its {count} edges found in the replay",
                found.len()
            ));
        }
        if found.iter().any(|f| f.0 != found[0].0) {
            return Err("its edges are on several bodies".to_owned());
        }
        let signed = |key: &str, negative: bool| -> Result<Value, String> {
            let v = sheet.get(key).ok_or_else(|| format!("no {key}"))?;
            let v = match (v.get("model"), self.value(&reference(v))) {
                // A value the import made in the model's terms (a hem's
                // angle and radius, mitcad#1364).
                (Some(m), _) => m.clone(),
                (None, Some(v)) => v,
                (None, None) => json!(
                    v.get("value")
                        .and_then(Value::as_f64)
                        .ok_or_else(|| format!("no {key}"))?
                        * 10.0
                ),
            };
            Ok(match (negative, &v) {
                (false, _) => v,
                (true, Value::String(name)) => json!(format!("-{name}")),
                (true, v) => json!(-v.as_f64().unwrap_or(0.0)),
            })
        };
        let width_value = |p: &Value| -> Result<Value, String> {
            match self.value(&reference(p)) {
                Some(v) => Ok(v),
                None => p
                    .get("value")
                    .and_then(Value::as_f64)
                    .map(|v| json!(v * 10.0))
                    .ok_or_else(|| "a width was not decoded".to_owned()),
            }
        };
        // A role's owner for the edge `k`: the one for that edge, or the
        // role's only one, every edge's (mitcad#4378).
        let role = |name: &str, k: usize| {
            let of_role: Vec<&(String, Value, Option<u64>)> =
                widths.iter().filter(|(r, _, _)| r == name).collect();
            match of_role.as_slice() {
                [one] => Some(&one.1),
                many => many
                    .iter()
                    .find(|(_, _, e)| *e == Some(k as u64))
                    .map(|(_, p, _)| p),
            }
        };
        let mut roles: Vec<&str> = widths.iter().map(|(r, _, _)| r.as_str()).collect();
        roles.sort_unstable();
        roles.dedup();
        // One flange per edge, in the file's order; flipped, a flange turns
        // to the other side.
        let flip = sheet.get("flip") == Some(&json!(true));
        let mut defs = Vec::new();
        for (k, (body, _, boundary, on_back, along, run)) in found.iter().enumerate() {
            let back = *on_back != flip;
            let mut def = json!({
                "type": "sheet_flange",
                "body": body,
                "boundary": boundary,
                "angle": signed("angle", !back)?,
                "length": {"mode": mode, "value": signed("length", false)?},
                "position": position,
            });
            // Along the straight run of the replay's boundaries that are
            // the file's one edge (mitcad#2117).
            if *run {
                def["run"] = json!(true);
            }
            // The edge flange's bend relief where the panel goes on along
            // the bend line past an end (a concave corner): the rule's
            // relief inside the span (mitcad#2117) *(verified: the reported
            // design's first edge flange, four such ends, its history
            // state)*. Not for hems.
            if !sheet.contains_key("form") {
                def["relieve_ends"] = json!(true);
            }
            // A flat, open or rolled hem sets its bend's radius itself
            // (mitcad#2112): the flange then has none.
            if sheet.contains_key("radius") || sheet.get("hem_model").is_none() {
                def["radius"] = signed("radius", false)?;
            }
            // A hem whose bends follow from its sizes (mitcad#1378).
            if let Some(hem) = sheet.get("hem_model") {
                def["hem"] = hem.clone();
            }
            // Its width along the edge (mitcad#242), measured from the
            // edge's midpoint: the same distance both ways (`EdgeWidth`),
            // or one towards the file's edge's start point and one towards
            // its end (`EdgeWidth_1`, `EdgeWidth_2`) *(verified: the partial
            // flanges of both designs, one wider than its edge, give their
            // states)*.
            let owner = |name: &str| {
                role(name, k).ok_or_else(|| "an edge of it has no width of its own".to_owned())
            };
            match roles.as_slice() {
                [] => {}
                ["EdgeWidth"] => {
                    let w = width_value(owner("EdgeWidth")?)?;
                    def["width"] = json!({"type": "middle", "before": w, "after": w});
                }
                ["EdgeWidth_1", "EdgeWidth_2"] => {
                    let first = width_value(owner("EdgeWidth_1")?)?;
                    let second = width_value(owner("EdgeWidth_2")?)?;
                    let Some(along) = along else {
                        return Err("its edge's direction was not found".to_owned());
                    };
                    def["width"] = if *along {
                        json!({"type": "middle", "before": first, "after": second})
                    } else {
                        json!({"type": "middle", "before": second, "after": first})
                    };
                }
                other => {
                    return Err(format!(
                        "a flange along part of its edge with the widths {other:?}: not seen, \
                         not translated"
                    ));
                }
            }
            // The wall ends' signed offsets (mitcad#4378).
            if let Some(o) = edge_offsets
                .iter()
                .find(|o| o.get("edge").and_then(Value::as_u64) == Some(k as u64))
            {
                if def.get("width").is_some() {
                    return Err("a flange with both widths and offsets: not seen".to_owned());
                }
                let length = lengths[k];
                let width = self.sheet_offset_width(o, *along, length)?;
                if let Some(m) = def.as_object_mut() {
                    m.remove("relieve_ends");
                    m.extend(width);
                }
            }
            // A flange up to an object (mitcad#4378): its wall ends there.
            if let Some(to) = sheet.get("to") {
                def["length"]["to"] = self.sheet_flange_target(to)?;
            }
            defs.push(def);
        }
        // A flange on several edges with the miter option whose edges meet
        // end to end in the file's order (mitcad#3807): one flange on all
        // of them, its walls mitred where the edges meet (a corner gap of
        // the thickness, as the file's walls have) *(verified: the square
        // corner's stored body)*, and the rule's square corner relief at
        // each corner ([`corner_relief_kind`]), a Corner Relief of the two
        // bends without
        // a relief of its own (the rules' shape and size, an expression of
        // the thickness); the rule's trim to bend is the flange's own
        // `trim_to_bend` corner shape ([`flange_corner_shape`],
        // mitcad#3820). Its ends take no bend relief there (MitCad's
        // flange on several edges has none). The round and tear corners
        // (mitcad#4385) are Trim to Bend with the round Corner Relief and
        // Diagonal ([`flange_corner_shape`]). Without the miter option
        // (mitcad#4385) such edges with the rule's trim to bend are one
        // flange whose corners are Trim Walls to Bend
        // ([`unmitred_corner_shape`]). Edges that do not meet, a flange
        // without the miter option and another corner shape, a hem,
        // partial widths or wall-end offsets (mitcad#4378) stay one flange
        // per edge as above.
        let mitred = sheet.get("miter") == Some(&json!(true));
        let unmitred = sheet.get("miter") == Some(&json!(false));
        let shape = sheet.get("corner_shape").and_then(Value::as_str);
        let own_shape = if mitred {
            shape.and_then(flange_corner_shape)
        } else {
            shape.and_then(unmitred_corner_shape)
        };
        let one_flange = mitred || (unmitred && own_shape.is_some());
        let same_side = found.iter().all(|f| f.3 == found[0].3 && !f.5);
        let corners = mitred_corners(&ends);
        if let Some(corners) = corners.filter(|_| {
            one_flange
                && same_side
                && roles.is_empty()
                && edge_offsets.is_empty()
                && !sheet.contains_key("form")
        }) {
            let body = found[0].0.clone();
            let mut first = defs.remove(0);
            if let Some(m) = first.as_object_mut() {
                m.remove("relieve_ends");
            }
            first["boundaries"] = json!(found[1..].iter().map(|f| f.2.clone()).collect::<Vec<_>>());
            if let Some(own) = own_shape {
                first["corner_shape"] = json!(own);
            }
            let mut c = Candidate::new(first);
            if mitred && shape.and_then(corner_relief_kind).is_some() {
                for (a, b) in &corners {
                    c.defs.push(json!({
                        "type": "sheet_corner_relief",
                        "body": body,
                        "bends": [{"feature": "$0", "slot": a}, {"feature": "$0", "slot": b}],
                    }));
                }
            }
            c.input_provenance = InputProvenance::Read;
            let relief = shape.map_or("not read".to_owned(), |s| s.replace('_', " "));
            c.note = Some(if mitred {
                format!(
                    "one flange on all its edges, mitred where they meet; corner relief: {relief}"
                )
            } else {
                format!(
                    "one flange on all its edges, each wall ending at the other's bend where they \
                     meet; corner relief: {relief}"
                )
            });
            return Ok(vec![c]);
        }
        let mut c = Candidate::new(defs.remove(0));
        c.defs.extend(defs);
        c.input_provenance = InputProvenance::Read;
        Ok(vec![c])
    }

    fn sheet_joined_face(
        &mut self,
        index: i64,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        let profiles: Vec<Reference> = sheet
            .get("profile")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(reference).collect())
            .unwrap_or_default();
        let (sketch, last_sketch) = self.profile_sketch(&profiles, index)?;
        let body = self.sheet_body(sheet)?;
        let state = self.sheet_state(&body)?;
        if state["status"] != "valid" {
            return Err(self.lost_sheet(&body, &state));
        }
        let rules_uid = state["rules"]
            .as_str()
            .ok_or("its sheet has no rules")?
            .to_owned();
        let rules = self.sheet_rules(&rules_uid)?;
        let t = rules["rules"]["thickness"]
            .as_f64()
            .ok_or("its rules have no thickness")?;
        let info = &self.sketches[&sketch];
        let frame = self
            .doc
            .sketch_output(info.uid)
            .map(|o| o.frame)
            .ok_or("its sketch did not evaluate")?;
        let sketch_uid = info.uid.to_string();
        // The face's material: from its sketch's plane along the decoded
        // direction (against it for side 1), as thick as the sheet.
        let direction = unit_div(material_direction(sheet)?).ok_or("no material direction")?;
        let along = dot(direction, frame.normal());
        if along.abs() < 1.0 - 1e-6 {
            return Err("its material direction is not normal to its sketch".to_owned());
        }
        // A panel whose material is the face's slab: the sketch on one of
        // its surfaces, the material going into it.
        let mut coplanar = false;
        for chart in state["charts"].as_array().into_iter().flatten() {
            if chart["domain"]["kind"] != "panel" || chart["embedding"]["type"] != "plane" {
                continue;
            }
            let f = &chart["embedding"]["front_frame"];
            let (Some(o), Some(x), Some(y)) = (
                vector(&f["origin"]),
                vector(&f["x_axis"]),
                vector(&f["y_axis"]),
            ) else {
                continue;
            };
            let sign = if chart["embedding"]["front_to_back_sign"] == "negative" {
                -1.0
            } else {
                1.0
            };
            let n = cross(x, y).map(|c| c * sign);
            let q = dot(sub(frame.origin, o), n);
            let into = dot(direction, n);
            if (q.abs() <= 1e-3 && into > 1.0 - 1e-6)
                || ((q - t).abs() <= 1e-3 && into < -1.0 + 1e-6)
            {
                coplanar = true;
            }
        }
        if !coplanar {
            // The joint is its bend part's list (slot 0, mitcad#280). An
            // empty list: the face is joined by no bend, and its regions,
            // lying in no panel's plane, touch no material of the sheet (the
            // file's body holds them as separate lumps): each is a new sheet
            // body with the sheet's rules, which the history state checks.
            let bend = sheet.get("bend").unwrap_or(&Value::Null);
            return match bend.get("listed").and_then(Value::as_u64) {
                Some(0) => {
                    let mut candidates = self.sheet_new_face(index, sheet)?;
                    for c in &mut candidates {
                        let note = "joined by no bend (its bend part lists no edge), its \
                                    regions apart from the sheet: new sheet bodies";
                        c.note = Some(match c.note.take() {
                            Some(n) => format!("{note}; {n}"),
                            None => note.to_owned(),
                        });
                    }
                    Ok(candidates)
                }
                // A face bent onto the sheet: its bend part lists items of
                // the face's own plate (class `3839a63b…`), not decoded; it
                // is not translated, and never by choosing among candidate
                // edge pairs.
                Some(n) => Err(format!(
                    "a face joined by a bend: its bend part lists {n} items of the face's own \
                     plate, not decoded yet"
                )),
                None => Err("a face joined by a bend: its bend part was not decoded".to_owned()),
            };
        }
        let sets = match self.mapped_set(sheet, sketch) {
            Some(set) => vec![set],
            None => self.region_sets(&profiles, sketch, None, None)?,
        };
        let mut candidates = Vec::new();
        for set in &sets {
            let regions: Vec<Value> = set
                .keys
                .iter()
                .map(|r| json!({"sketch": sketch_uid, "region": r}))
                .collect();
            let mut c = Candidate::new(json!({
                "type": "sheet_face", "rules": rules_uid, "body": body, "profiles": regions,
            }));
            c.guess = set.guess;
            c.input_provenance = if set.guess || last_sketch {
                InputProvenance::Inferred
            } else {
                InputProvenance::Read
            };
            candidates.push(c);
        }
        Ok(candidates)
    }

    fn sheet_corner(
        &mut self,
        kind: &str,
        sheet: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        let dressup = sheet
            .get("dressup")
            .and_then(Value::as_object)
            .cloned()
            .ok_or("its edges and sizes were not decoded")?;
        let round = kind == "corner_round";
        // The `.ipt` corner's edges by their names (mitcad#242), in its
        // edge sets: every one read from the file, or it is not translated.
        let named = match sheet.get("edge_errors").and_then(Value::as_array) {
            Some(errors) if !errors.is_empty() => {
                let errors: Vec<&str> = errors.iter().filter_map(Value::as_str).collect();
                return Err(format!(
                    "its edges were not all found by their names in the file: {}",
                    errors.join("; ")
                ));
            }
            Some(_) => true,
            None => false,
        };
        // On a body that is no longer a valid sheet there is no sheet corner.
        if let Ok(body) = self.sheet_body(sheet) {
            let state = self.sheet_state(&body)?;
            if state["status"] != "valid" {
                return Err(self.lost_sheet(&body, &state));
            }
        }
        let dressups = if round {
            let d = mitcad_dump::FilletDetail::from_map(dressup);
            self.fillet(&d)?
        } else {
            let d = mitcad_dump::ChamferDetail::from_map(dressup);
            self.chamfer(&d)?
        };
        let mut out = Vec::new();
        for c in dressups {
            // (A body whose sheet meaning is gone gives no sheet corner: the
            // item falls back, its note naming what took the meaning away.)
            let lost = c
                .defs
                .iter()
                .filter_map(|d| d["body"].as_str())
                .find_map(|body| {
                    let s = self.sheet_state(body).ok()?;
                    (s["status"] != "valid").then(|| self.lost_sheet(body, &s))
                });
            if let Some(note) = lost {
                return Err(note);
            }
            if let Some(mut n) = self.as_sheet_corners(&c, round) {
                if named {
                    // Its edges read from the file, its sizes its
                    // parameters (a two-distance chamfer's other reading
                    // is a guess).
                    n.input_provenance = if c.guess {
                        InputProvenance::Inferred
                    } else {
                        InputProvenance::Read
                    };
                    n.note =
                        Some("its corners: edges read from the file by their names".to_owned());
                }
                out.push(n);
            }
        }
        if out.is_empty() {
            return Err("no corner of the sheet's panels among its edges".to_owned());
        }
        Ok(out)
    }

    fn as_sheet_corners(&self, c: &Candidate, round: bool) -> Option<Candidate> {
        let mut defs = Vec::new();
        for def in &c.defs {
            let body = def["body"].as_str()?;
            let state = self.sheet_state(body).ok()?;
            if state["status"] != "valid" {
                return None;
            }
            for set in def["sets"].as_array().into_iter().flatten() {
                let mut corners = Vec::new();
                for e in set["edges"].as_array().into_iter().flatten() {
                    let name = e.as_str()?;
                    let a = self.sheet_reference(body, name, None).ok()?;
                    // (A round also where a straight side meets an arc,
                    // mitcad#3520: the model's round says whether it fits.)
                    if !a["corner"].is_object() || (a["straight"] != true && !round) {
                        return None;
                    }
                    corners.push(a["corner"].clone());
                }
                if corners.is_empty() {
                    return None;
                }
                let size = &set["size"];
                if round {
                    if size["type"] != "constant" {
                        return None;
                    }
                    defs.push(json!({"type": "sheet_corner_round", "body": body,
                                     "corners": corners, "radius": size["radius"]}));
                } else {
                    let (first, second) = match size["type"].as_str() {
                        Some("equal_distance") => {
                            (size["distance"].clone(), size["distance"].clone())
                        }
                        Some("two_distances") => {
                            let (a, b) = (size["distance1"].clone(), size["distance2"].clone());
                            if set["flip"] == true { (b, a) } else { (a, b) }
                        }
                        _ => return None,
                    };
                    defs.push(json!({"type": "sheet_corner_chamfer", "body": body,
                        "corners": corners, "distances": {"first": first, "second": second}}));
                }
            }
        }
        if defs.is_empty() {
            return None;
        }
        let mut n = Candidate::new(defs.remove(0));
        n.defs.extend(defs);
        n.guess = c.guess;
        n.input_provenance = InputProvenance::Inferred;
        n.note = Some(
            "its corners: the edges the history state rounds or bevels (the file names them \
             by B-rep naming ids)"
                .to_owned(),
        );
        Some(n)
    }

    fn dressups_on_sheets(&self, candidates: Vec<Candidate>, round: bool) -> Vec<Candidate> {
        // (Nothing to do in a design without a valid sheet.)
        let any = self
            .sheet_states()
            .ok()
            .and_then(|s| {
                s.as_array()
                    .map(|a| a.iter().any(|s| s["status"] == "valid"))
            })
            .unwrap_or(false);
        if !any {
            return candidates;
        }
        let mut out = Vec::new();
        for c in candidates {
            if let Some(n) = self.as_sheet_corners(&c, round) {
                out.push(n);
            }
            out.push(c);
        }
        out
    }

    fn lost_sheet(&self, body: &str, state: &Value) -> String {
        lost_note(body, state, &|feature: &str| {
            feature
                .parse::<FeatureUid>()
                .ok()
                .and_then(|uid| self.doc.feature(uid))
                .map_or_else(|| feature.to_owned(), |f| format!("{} ({feature})", f.name))
        })
    }

    fn sheet_bend_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let errors: Vec<&str> = sheet
            .get("edge_errors")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !errors.is_empty() {
            return Err(format!(
                "its edges were not all found by their names in the file: {}",
                errors.join("; ")
            ));
        }
        let edges: Vec<Map<String, Value>> = sheet
            .get("edge_list")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|e| e.as_object().cloned()).collect())
            .unwrap_or_default();
        if edges.len() != 2 {
            return Err(format!("a bend of {} edges read", edges.len()));
        }
        let mut found = Vec::new();
        for (k, e) in edges.iter().enumerate() {
            let fp = mitcad_dump::Fingerprint::from_map(e.clone());
            let mid = fp
                .mid_point
                .ok_or_else(|| format!("edge {}: no middle point", k + 1))?;
            let (body, name) = mitcad_import_replay::internal::refs::resolve_edge(self.doc, &fp)
                .ok_or_else(|| format!("edge {}: not found in the replay", k + 1))?;
            let (body, name) = (body.to_string(), name.to_string());
            let state = self.sheet_state(&body)?;
            if state["status"] != "valid" {
                return Err(self.lost_sheet(&body, &state));
            }
            let answer = self.sheet_reference(&body, &name, Some(mid.map(|x| x * 10.0)))?;
            let boundary = answer
                .get("boundary")
                .filter(|b| b.is_object())
                .cloned()
                .ok_or_else(|| format!("edge {}: {name} is not a panel's boundary", k + 1))?;
            found.push((body, boundary));
        }
        // The panels' material normals: parallel panels need two bends (a
        // jog), which one `sheet_bend` does not make.
        let normal = |body: &str, panel: &Value| -> Option<[f64; 3]> {
            let s = self.sheet_state(body).ok()?;
            let chart = s["charts"]
                .as_array()?
                .iter()
                .find(|c| c["domain"]["kind"] == "panel" && c["domain"]["id"] == *panel)?;
            let f = &chart["embedding"]["front_frame"];
            unit_div(cross(vector(&f["x_axis"])?, vector(&f["y_axis"])?))
        };
        let parallel = match (
            normal(&found[0].0, &found[0].1["panel"]),
            normal(&found[1].0, &found[1].1["panel"]),
        ) {
            (Some(a), Some(b)) => norm(cross(a, b)) < 1e-6,
            _ => false,
        };
        if parallel && found[0].0 != found[1].0 {
            return self.sheet_double_bend(sheet, &edges, &found);
        }
        if parallel {
            return Err(format!(
                "its two edges are boundaries of parallel panels ({} and {}): a double bend \
                 (two bends and a jog between them), which one sheet_bend does not make{}",
                found[0].1["panel"],
                found[1].1["panel"],
                if found[0].0 == found[1].0 {
                    "; the panels are of one sheet body, so the bend also closes a loop of \
                     material"
                } else {
                    ""
                }
            ));
        }
        if found[0].0 == found[1].0 {
            return Err(format!(
                "its two edges are boundaries of panels of one sheet body ({} and {}) that \
                 meet at no seam: the bend closes a loop of material, which Mitcad's sheet_bend \
                 does not make",
                found[0].1["panel"], found[1].1["panel"]
            ));
        }
        Err(
            "a bend between two sheet bodies: the bend's angle and sides are not decoded \
             (no such bend in the test files to read them from)"
                .to_owned(),
        )
    }

    fn sheet_double_bend(
        &mut self,
        sheet: &Map<String, Value>,
        edges: &[Map<String, Value>],
        found: &[(String, Value)],
    ) -> Result<Vec<Candidate>, String> {
        let record = sheet.get("bend_record").unwrap_or(&Value::Null);
        let kinds: Vec<Option<u64>> = record["kinds"]
            .as_array()
            .map(|a| a.iter().map(Value::as_u64).collect())
            .unwrap_or_default();
        if kinds != [Some(3), Some(5)] {
            return Err(format!(
                "its two edges are boundaries of parallel panels, and its bend record's kinds \
                 {kinds:?} are not the double bend's (3 and 5, two 45-degree bends): not decoded"
            ));
        }
        let (Some(axis), Some(direction)) = (vector(&record["axis"]), vector(&record["direction"]))
        else {
            return Err("its double bend's axis and direction were not read".to_owned());
        };
        let outward = unit_div(cross(axis, direction))
            .ok_or("its double bend's axis and direction are parallel")?;
        // Each edge's middle, and a point of its panel's material (the mean
        // of its chart's corners).
        let mut sides = Vec::new();
        for (k, (body, boundary)) in found.iter().enumerate() {
            let mid = edges[k]
                .get("mid_point")
                .and_then(vector)
                .map(|p| p.map(|x| x * 10.0))
                .ok_or_else(|| format!("edge {}: no middle point", k + 1))?;
            let state = self.sheet_state(body)?;
            let chart = state["charts"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["domain"]["kind"] == "panel" && c["domain"]["id"] == boundary["panel"])
                .ok_or_else(|| format!("edge {}: its panel was not found", k + 1))?;
            let f = &chart["embedding"]["front_frame"];
            let (Some(o), Some(x), Some(y)) = (
                vector(&f["origin"]),
                vector(&f["x_axis"]),
                vector(&f["y_axis"]),
            ) else {
                return Err(format!("edge {}: its panel is not planar", k + 1));
            };
            let corners: Vec<[f64; 2]> = chart["regions"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|r| r["loops"].as_array().into_iter().flatten().take(1))
                .flat_map(|l| l["edges"].as_array().into_iter().flatten())
                .filter_map(|e| vector2(&e["curve"]["geometry"]["start"]))
                .collect();
            if corners.is_empty() {
                return Err(format!("edge {}: its panel's outline was not read", k + 1));
            }
            let n = corners.len() as f64;
            let c = [
                corners.iter().map(|p| p[0]).sum::<f64>() / n,
                corners.iter().map(|p| p[1]).sum::<f64>() / n,
            ];
            let inside = add(o, add(x.map(|v| v * c[0]), y.map(|v| v * c[1])));
            sides.push((mid, dot(sub(inside, mid), outward) < 0.0));
        }
        let fixed = match (sides[0].1, sides[1].1) {
            (true, false) => 0,
            (false, true) => 1,
            _ => {
                return Err(
                    "its double bend's stored axis and direction point away from both or \
                     neither of its edges' panels"
                        .to_owned(),
                );
            }
        };
        if dot(sub(sides[1 - fixed].0, sides[fixed].0), direction) <= 0.0 {
            return Err(
                "its double bend's stored direction does not point from the fixed edge's panel \
                 to the other"
                    .to_owned(),
            );
        }
        // The body the file's bend works on keeps its id.
        let body = self.sheet_body(sheet)?;
        let stationary = found
            .iter()
            .position(|(b, _)| *b == body)
            .ok_or("neither of its edges is on the body it works on")?;
        let moving = 1 - stationary;
        let radius = self
            .value(&sheet.get("radius").and_then(reference))
            .ok_or("no bend radius")?;
        let def = json!({
            "type": "sheet_bend",
            "body": found[stationary].0,
            "moving_body": found[moving].0,
            "stationary": found[stationary].1,
            "moving": found[moving].1,
            "angle": std::f64::consts::FRAC_PI_4,
            "port_mode": "double",
            "fixed": if fixed == stationary { "stationary" } else { "moving" },
            "radius": radius,
        });
        let mut c = Candidate::new(def);
        c.input_provenance = InputProvenance::Read;
        c.note = Some(
            "a double bend: two 45-degree bends (its bend record's kinds 3 and 5), its edges read \
             from the file by their names, the fixed one by the stored axis and direction"
                .to_owned(),
        );
        Ok(vec![c])
    }

    fn sheet_fold_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let body = self.sheet_body(sheet)?;
        let state = self.sheet_state(&body)?;
        if state["status"] != "valid" {
            return Err(self.lost_sheet(&body, &state));
        }
        let form = fold_form(sheet)?;
        let line = &sheet["line"];
        let (Some(point), Some(direction)) = (vector(&line["point"]), vector(&line["direction"]))
        else {
            return Err("its line was not read".to_owned());
        };
        let point = point.map(|x| x * 10.0);
        let direction = unit_div(direction).ok_or("its line has no direction")?;
        let index = sheet["sketch"]["timeline_index"]
            .as_i64()
            .ok_or("its sketch was not decoded")?;
        let info = self
            .sketches
            .get(&index)
            .ok_or_else(|| format!("its sketch (item {index}) was not imported"))?;
        let output = self
            .doc
            .sketch_output(info.uid)
            .ok_or("its sketch did not evaluate")?;
        let frame = output.frame;
        let sketch_uid = info.uid.to_string();
        // The sketch's line on the fold's line (both ends on it).
        let off = |p: [f64; 3]| {
            let d = sub(p, point);
            norm(sub(d, direction.map(|c| c * dot(d, direction))))
        };
        let on: Vec<_> = output
            .solved
            .curves
            .iter()
            .filter_map(|(id, c)| match c {
                mitcad_model::sketch::geometry::Curve2::Line { a, b } => {
                    let (p, q) = (frame.point(*a), frame.point(*b));
                    (off(p) <= 1e-4 && off(q) <= 1e-4 && norm(sub(q, p)) > 1e-4)
                        .then_some((*id, p, q))
                }
                _ => None,
            })
            .collect();
        let [(curve, p, q)] = on.as_slice() else {
            return Err(format!(
                "{} lines of its sketch lie on its line (one is needed)",
                on.len()
            ));
        };
        let middle = add(*p, sub(*q, *p).map(|c| c / 2.0));
        // The panel whose plane holds the line, its material around it.
        let (stays, turns) = form.directions(direction, frame.normal());
        let t = self
            .sheet_thickness(&state)
            .ok_or("its sheet has no thickness")?;
        let mut found = Vec::new();
        for chart in state["charts"].as_array().into_iter().flatten() {
            if chart["domain"]["kind"] != "panel" {
                continue;
            }
            let f = &chart["embedding"]["front_frame"];
            let (Some(o), Some(x), Some(y)) = (
                vector(&f["origin"]),
                vector(&f["x_axis"]),
                vector(&f["y_axis"]),
            ) else {
                continue;
            };
            let sign = if chart["embedding"]["front_to_back_sign"] == "negative" {
                -1.0
            } else {
                1.0
            };
            let n = cross(x, y).map(|c| c * sign);
            let depth = dot(sub(middle, o), n);
            if !(depth.abs() <= 1e-4 || (depth - t).abs() <= 1e-4) {
                continue;
            }
            let local = [dot(sub(middle, o), x), dot(sub(middle, o), y)];
            let outline: Vec<[f64; 2]> = chart["regions"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|r| r["loops"].as_array().into_iter().flatten().take(1))
                .flat_map(|l| l["edges"].as_array().into_iter().flatten())
                .filter_map(|e| vector2(&e["curve"]["geometry"]["start"]))
                .collect();
            if inside2(local, &outline) {
                found.push((chart["domain"]["id"].clone(), x, y, n));
            }
        }
        let [(panel, x, y, n)] = found.as_slice() else {
            return Err(format!(
                "{} panels of the sheet hold its line (one is needed)",
                found.len()
            ));
        };
        // Left or right of the Mitcad line (its own direction, in the
        // panel's front frame): where the side that stays lies.
        let along = [dot(sub(*q, *p), *x), dot(sub(*q, *p), *y)];
        let right = [along[1], -along[0]];
        let side = if dot(stays, *x) * right[0] + dot(stays, *y) * right[1] > 0.0 {
            "right"
        } else {
            "left"
        };
        // A positive angle turns the moving side towards the material's
        // front-to-back normal.
        let negative = dot(turns, *n) < 0.0;
        let value = |key: &str, negative: bool| -> Result<Value, String> {
            let v = self
                .value(&sheet.get(key).and_then(reference))
                .ok_or_else(|| format!("no {key}"))?;
            Ok(match (negative, &v) {
                (false, _) => v,
                (true, Value::String(name)) => json!(format!("-({name})")),
                (true, v) => json!(-v.as_f64().unwrap_or(0.0)),
            })
        };
        let mut def = json!({
            "type": "sheet_fold",
            "body": body,
            "panel": panel,
            "line": {"sketch": sketch_uid, "curve": format!("c{}", curve.0)},
            "stationary_side": side,
            "angle": value("angle", negative)?,
            "position": form.position(),
            "radius": value("radius", false)?,
        });
        // The fold's own K-factor, where the file gives it another than
        // its sheet's (mitcad#6212).
        if let Some(k) = sheet.get("k_factor") {
            def["allowance"] = json!({"type": "k_factor", "k": self.sheet_value(k, "K-factor")?});
        }
        let mut c = Candidate::new(def);
        c.input_provenance = InputProvenance::Read;
        c.note = Some(form.note().to_owned());
        Ok(vec![c])
    }

    fn sheet_thickness(&self, state: &Value) -> Option<f64> {
        let rules = state["rules"].as_str()?;
        self.sheet_rules(rules).ok()?["rules"]["thickness"].as_f64()
    }

    fn sheet_offsets(
        &self,
        state: &Value,
        b: &Value,
        x: &Value,
    ) -> Result<(&'static str, Value), String> {
        let edge = state["charts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["domain"]["kind"] == "panel" && c["domain"]["id"] == b["panel"])
            .flat_map(|c| {
                c["regions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|r| r["loops"].as_array().into_iter().flatten())
                    .flat_map(|l| l["edges"].as_array().into_iter().flatten())
                    .map(move |e| (c, e))
            })
            .find(|(_, e)| {
                e["piece"]["curve"] == b["curve"]
                    && b.get("piece").is_none_or(|p| e["piece"]["piece"] == *p)
            });
        let (chart, edge) = edge.ok_or("its boundary was not found in the sheet")?;
        let g = &edge["curve"]["geometry"];
        let f = &chart["embedding"]["front_frame"];
        let (Some(o), Some(ax), Some(ay), Some(a), Some(z)) = (
            vector(&f["origin"]),
            vector(&f["x_axis"]),
            vector(&f["y_axis"]),
            vector2(&g["start"]),
            vector2(&g["end"]),
        ) else {
            return Err("its boundary is not a line of a planar panel".to_owned());
        };
        let at = |p: [f64; 2]| add(o, add(ax.map(|c| c * p[0]), ay.map(|c| c * p[1])));
        let positive = chart["embedding"]["front_to_back_sign"] == "positive";
        let (start, end) = if positive {
            (at(z), at(a))
        } else {
            (at(a), at(z))
        };
        let (Some(from), Some(to)) = (vector(&x["from"]), vector(&x["to"])) else {
            return Err("its ends were not read".to_owned());
        };
        let (from, to) = (from.map(|c| c * 10.0), to.map(|c| c * 10.0));
        // (The ends lie on either surface of the panel: compared in its
        // plane.)
        let n = unit_div(cross(ax, ay)).ok_or("its panel has no plane")?;
        let near = |p: [f64; 3], q: [f64; 3]| {
            let d = sub(p, q);
            norm(sub(d, n.map(|c| c * dot(d, n)))) <= 1e-2
        };
        let value = |key: &str| {
            self.value(&x.get(key).and_then(reference))
                .ok_or_else(|| format!("its {key} was not read"))
        };
        let (first, second) = if near(from, start) && near(to, end) {
            ("offset_from", "offset_to")
        } else if near(to, start) && near(from, end) {
            ("offset_to", "offset_from")
        } else {
            return Err("its ends are not the ends of its boundary in the replay".to_owned());
        };
        // A negative offset: the flange goes beyond that end of the edge.
        // Mitcad's width from the boundary's midpoint takes it: each side
        // half the boundary less the offset (mitcad#242).
        let negative = [first, second].iter().any(|key| {
            x.get(*key)
                .and_then(reference)
                .as_ref()
                .and_then(Reference::parameter)
                .and_then(|p| p.value)
                .is_some_and(|v| v < 0.0)
        });
        if !negative {
            return Ok((
                "offsets",
                json!({"start": value(first)?, "end": value(second)?}),
            ));
        }
        let half = norm(sub(end, start)) / 2.0;
        let less = |key: &str| -> Result<Value, String> {
            Ok(match value(key)? {
                Value::String(name) => json!(format!("{} mm - ({name})", fmt_mm(half))),
                v => json!(half - v.as_f64().unwrap_or(0.0)),
            })
        };
        Ok((
            "width",
            // The overhang starts at the bend's moving tangent line, not
            // cut back by a relief *(seen: the corpus's overhanging flange,
            // its history state)*.
            json!({"type": "middle", "before": less(first)?, "after": less(second)?,
                   "root": 0}),
        ))
    }

    fn sheet_state(&self, body: &str) -> Result<Value, String> {
        Ok(self.doc.sheet_state_json(Some(query_body(body)?)))
    }

    fn sheet_states(&self) -> Result<Value, String> {
        Ok(self.doc.sheet_state_json(None))
    }

    fn sheet_rules(&self, feature: &str) -> Result<Value, String> {
        let feature = feature
            .parse::<FeatureUid>()
            .map_err(|e| format!("invalid query: {e}"))?;
        Ok(self.doc.sheet_rules_json(Some(feature)))
    }

    fn sheet_reference(
        &self,
        body: &str,
        edge: &str,
        at: Option<[f64; 3]>,
    ) -> Result<Value, String> {
        self.doc
            .sheet_reference_json(query_body(body)?, None, Some(edge), at)
    }

    fn sheet_body(&self, sheet: &Map<String, Value>) -> Result<String, String> {
        let refs: Option<Vec<Reference>> = sheet
            .get("participantBodies")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(reference).collect());
        if let Some(b) = self.participants(&refs).into_iter().next() {
            return Ok(b);
        }
        let all = self.sheet_states()?;
        let valid: Vec<&Value> = all
            .as_array()
            .map(|a| a.iter().filter(|s| s["status"] == "valid").collect())
            .unwrap_or_default();
        match valid.as_slice() {
            [one] => one["body"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "a sheet body without an id".to_owned()),
            [] => Err("no valid sheet body before it".to_owned()),
            _ => Err("its sheet body was not decoded, and there are several".to_owned()),
        }
    }

    fn sheet_flange(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let edges = sheet.get("edges").and_then(Value::as_u64).unwrap_or(0);
        // The decoded edges (the `.f3d` edge flange's inputs).
        let decoded: Vec<Map<String, Value>> = match sheet.get("edge_list") {
            Some(Value::Array(list)) => {
                list.iter().filter_map(|e| e.as_object().cloned()).collect()
            }
            _ => sheet
                .get("edge")
                .and_then(Value::as_object)
                .cloned()
                .into_iter()
                .collect(),
        };
        // (The `.ipt` flange gives its stored path besides its edges.)
        if !decoded.is_empty() && sheet.get("path").is_none() {
            return self.sheet_edge_flange(sheet, &decoded, edges as usize);
        }
        // The `.ipt` flange's edges by their names (mitcad#242): every one
        // read from the file, or the flange is not translated.
        let errors: Vec<&str> = sheet
            .get("edge_errors")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !errors.is_empty() {
            return Err(format!(
                "its edges were not all found by their names in the file: {}",
                errors.join("; ")
            ));
        }
        if decoded.len() != edges as usize {
            return Err(format!(
                "{} of its {edges} edges read from the file",
                decoded.len()
            ));
        }
        // A flange on several edges with corner settings of its own (not
        // the style's): the corners it makes where its walls meet are not
        // decoded (mitcad#242, `core/ipt/README.md`, *Sheet metal*); with
        // the style's settings Mitcad's trim across the earlier bend gives
        // the file's corners *(verified: the corpus's flanges on adjacent
        // edges)*.
        // Settings of its own with a relief shape the style's settings have
        // in the corpora (102 and 103) and a gap of its own: the flange's
        // walls meet at Diagonal corners with that gap (mitcad#3520, below).
        let corner = sheet.get("corner").unwrap_or(&Value::Null);
        let own_gap = edges > 1
            && corner["style"] == false
            && matches!(corner["relief_shape"].as_i64(), Some(102 | 103));
        let corner_gap = if own_gap {
            Some(
                self.value(&corner.get("gap").and_then(reference))
                    .ok_or("its corner gap was not read")?,
            )
        } else {
            None
        };
        if edges > 1 && corner["style"] == false && corner_gap.is_none() {
            return Err(format!(
                "a flange on {edges} edges with corner settings of its own (corner relief \
                 shape {}, gap {}): the corners its walls make are not decoded",
                corner["relief_shape"],
                corner["gap"]["value"]
                    .as_f64()
                    .map_or("?".to_owned(), |g| format!("{:.4} mm", g * 10.0))
            ));
        }
        if sheet.get("operation").and_then(Value::as_str) != Some("JoinFeatureOperation") {
            return Err("a sheet-metal flange that makes a new body".to_owned());
        }
        let body = self.sheet_body(sheet)?;
        let state = self.sheet_state(&body)?;
        if state["status"] != "valid" {
            return Err(self.lost_sheet(&body, &state));
        }
        let rules_uid = state["rules"].as_str().ok_or("its sheet has no rules")?;
        let rules = self.sheet_rules(rules_uid)?;
        let t = rules["rules"]["thickness"]
            .as_f64()
            .ok_or("its rules have no thickness")?;
        let k = rules["rules"]["allowance"]["k"]
            .as_f64()
            .ok_or("its rules have no K-factor")?;
        let points: Vec<[f64; 3]> = sheet
            .get("path")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(vector)
                    .map(|p| p.map(|x| x * 10.0))
                    .collect()
            })
            .unwrap_or_default();
        let (Some(&start), Some(&end)) = (points.first(), points.last()) else {
            return Err("its path was not decoded".to_owned());
        };
        // The path's start direction (the first point 1e-3 mm away).
        let along = points
            .iter()
            .map(|p| sub(*p, start))
            .find(|d| norm(*d) > 1e-3)
            .and_then(unit_div)
            .ok_or("its path has no length")?;
        let param_value = |key: &str| -> Option<f64> {
            reference(sheet.get(key)?)
                .as_ref()
                .and_then(Reference::parameter)
                .and_then(|p| p.value)
        };
        let theta = param_value("angle").ok_or("no angle")?.abs();
        let r = param_value("radius").ok_or("no bend radius")? * 10.0;
        let datum = sheet
            .get("length_datum")
            .and_then(vector)
            .map(|p| p.map(|x| x * 10.0))
            .ok_or("no length datum")?;
        let si = r * (theta / 2.0).tan();
        let so = (r + t) * (theta / 2.0).tan();
        let ba = theta * (r + k * t);
        const TOL: f64 = 1e-3;

        // The panel whose surface holds the path's start.
        let mut found: Option<(Value, Value, f64, bool, [f64; 3])> = None;
        for chart in state["charts"].as_array().into_iter().flatten() {
            if chart["domain"]["kind"] != "panel" || chart["embedding"]["type"] != "plane" {
                continue;
            }
            let f = &chart["embedding"]["front_frame"];
            let (Some(o), Some(x), Some(y)) = (
                vector(&f["origin"]),
                vector(&f["x_axis"]),
                vector(&f["y_axis"]),
            ) else {
                continue;
            };
            let sign = if chart["embedding"]["front_to_back_sign"] == "negative" {
                -1.0
            } else {
                1.0
            };
            let n = cross(x, y).map(|c| c * sign);
            let q = dot(sub(start, o), n);
            let back = (q - t).abs() <= TOL;
            // (The path's first points are on its bend's arc, which leaves
            // the surface tangentially: the chord to the next point is a
            // little off the plane.)
            if !back && q.abs() > TOL || dot(along, n).abs() > 0.5 {
                continue;
            }
            let p = [dot(sub(start, o), x), dot(sub(start, o), y)];
            let flat = [dot(along, x), dot(along, y)];
            let len = (flat[0] * flat[0] + flat[1] * flat[1]).sqrt();
            let d = [flat[0] / len, flat[1] / len];
            let in_plane = [0, 1, 2].map(|i| d[0] * x[i] + d[1] * y[i]);
            // The first straight boundary the ray meets.
            let mut best: Option<(f64, &Value)> = None;
            for e in chart["regions"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|r| r["loops"].as_array().into_iter().flatten())
                .flat_map(|l| l["edges"].as_array().into_iter().flatten())
            {
                let g = &e["curve"]["geometry"];
                if g["type"] != "line" {
                    continue;
                }
                let (Some(a), Some(b)) = (vector2(&g["start"]), vector2(&g["end"])) else {
                    continue;
                };
                if let Some(s) = ray_hit(p, d, a, b)
                    && best.is_none_or(|(bs, _)| s < bs)
                {
                    best = Some((s, e));
                }
            }
            if let Some((s, e)) = best {
                if found.is_some() {
                    return Err("its path starts on two panels".to_owned());
                }
                found = Some((chart["domain"]["id"].clone(), e.clone(), s, back, in_plane));
            }
        }
        let (panel, edge, s, back, along) = found.ok_or("no panel holds its path's start")?;
        let mut notes =
            vec!["edge: the panel's boundary its stored path starts towards".to_owned()];
        let position = [
            ("outside", si),
            ("inside", so),
            ("bend_line", ba / 2.0),
            ("edge", 0.0),
        ]
        .into_iter()
        .filter(|(_, v)| (v - s).abs() <= TOL)
        .map(|(p, _)| p)
        .collect::<Vec<_>>();
        let [position] = position.as_slice() else {
            return Err(format!(
                "its tangent line lies {s:.4} mm from its edge: no single position \
                 (outside {si:.4}, inside {so:.4}, bend line {:.4})",
                ba / 2.0
            ));
        };
        notes.push(format!("position {position} from the path"));
        // The material's front-to-back normal of the panel.
        let n_back = {
            let f = &state["charts"]
                .as_array()
                .and_then(|c| {
                    c.iter()
                        .find(|c| c["domain"]["id"] == panel && c["domain"]["kind"] == "panel")
                })
                .ok_or("no chart")?["embedding"];
            let (x, y) = (
                vector(&f["front_frame"]["x_axis"]).ok_or("no frame")?,
                vector(&f["front_frame"]["y_axis"]).ok_or("no frame")?,
            );
            let sign = if f["front_to_back_sign"] == "negative" {
                -1.0
            } else {
                1.0
            };
            cross(x, y).map(|c| c * sign)
        };
        // The bend goes to the side the path's end lies on: towards the
        // back (a positive angle) or the front; that side's surface is the
        // inner one. The path runs on either surface *(seen: on the back
        // surface in every flange of the corpus, inner or outer)*.
        let towards = dot(sub(end, start), n_back);
        if towards.abs() <= TOL {
            return Err("its path ends in its panel's plane".to_owned());
        }
        let positive = towards > 0.0;
        let n_inner = n_back.map(|c| if positive { c } else { -c });
        // The path's start on the inner surface.
        let inner_start = if back == positive {
            start
        } else {
            add(start, n_inner.map(|c| c * t))
        };
        let edge_dir = unit_div(cross(along, n_inner)).ok_or("no edge direction")?;
        let in_section = |p: [f64; 3]| {
            let v = sub(p, inner_start);
            sub(v, edge_dir.map(|c| c * dot(v, edge_dir)))
        };
        let datum = in_section(datum);
        let inner_sharp = along.map(|c| c * si);
        let outer_sharp = sub(along.map(|c| c * so), n_inner.map(|c| c * t));
        let mode = if norm(sub(datum, outer_sharp)) <= TOL {
            "outer"
        } else if norm(sub(datum, inner_sharp)) <= TOL {
            "inner"
        } else if norm(datum) <= TOL || norm(add(datum, n_inner.map(|c| c * t))) <= TOL {
            "tangent"
        } else {
            return Err("its length is measured from no virtual sharp of the bend".to_owned());
        };
        notes.push(format!("length datum {mode} from its dimension's point"));
        let signed = |key: &str, negative: bool| -> Result<Value, String> {
            let v = self
                .value(&sheet.get(key).and_then(reference))
                .ok_or_else(|| format!("no {key}"))?;
            Ok(match (negative, &v) {
                (false, _) => v,
                (true, Value::String(name)) => json!(format!("-{name}")),
                (true, v) => json!(-v.as_f64().unwrap_or(0.0)),
            })
        };
        let mut boundary = json!({"panel": panel, "curve": edge["piece"]["curve"]});
        // A curve in pieces names its piece.
        let pieces = state["charts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["domain"]["id"] == panel && c["domain"]["kind"] == "panel")
            .flat_map(|c| c["regions"].as_array().into_iter().flatten())
            .flat_map(|r| r["loops"].as_array().into_iter().flatten())
            .flat_map(|l| l["edges"].as_array().into_iter().flatten())
            .filter(|e| e["piece"]["curve"] == edge["piece"]["curve"])
            .count();
        if pieces > 1 {
            boundary["piece"] = edge["piece"]["piece"].clone();
        }
        let def = json!({
            "type": "sheet_flange",
            "body": body,
            "boundary": boundary,
            "angle": signed("angle", !positive)?,
            "length": {"mode": mode, "value": signed("length", false)?},
            "position": position,
            "radius": signed("radius", false)?,
            // The file's wall spans the edge the file names, not the panel
            // at the bend's start, where a side beside the edge leans
            // outward (a chamfered corner, mitcad#6439): the bend's end
            // runs from the panel's corner to the wall's *(seen: one
            // flange, its history state)*.
            "keep_width": true,
        });
        if decoded.is_empty() {
            // (A file without names of its edges: the flange's edge is the
            // boundary its path starts towards.)
            if edges > 1 {
                return Err(format!(
                    "a flange on {edges} edges whose edges were not read from the file"
                ));
            }
            let mut c = Candidate::new(def);
            c.input_provenance = InputProvenance::Inferred;
            c.note = Some(notes.join("; "));
            return Ok(vec![c]);
        }
        // Each edge read from the file (mitcad#242), found in the replay by
        // its geometry in the history state the flange starts from: a
        // straight boundary of a panel of the sheet, on the surface the
        // path's edge is on (the flange bends the same way at each).
        let mut defs: Vec<Value> = Vec::new();
        let mut sides: Vec<bool> = Vec::new();
        let mut path_side = None;
        for (k, e) in decoded.iter().enumerate() {
            let fp = mitcad_dump::Fingerprint::from_map(e.clone());
            let mid = fp
                .mid_point
                .ok_or_else(|| format!("edge {}: no middle point", k + 1))?;
            let (on, name) = mitcad_import_replay::internal::refs::resolve_edge(self.doc, &fp)
                .ok_or_else(|| format!("edge {}: not found in the replay", k + 1))?;
            if on.to_string() != body {
                return Err(format!("edge {}: on another body than its sheet", k + 1));
            }
            let name = name.to_string();
            let answer = self.sheet_reference(&body, &name, Some(mid.map(|x| x * 10.0)))?;
            let b = answer
                .get("boundary")
                .filter(|b| b.is_object())
                .cloned()
                .ok_or_else(|| format!("edge {}: {name} is not a panel's boundary", k + 1))?;
            if answer["straight"] != true {
                return Err(format!("edge {}: not straight", k + 1));
            }
            let on_back = name.contains("sheet_back(");
            if !on_back && !name.contains("sheet_front(") {
                return Err(format!(
                    "edge {}: {name} is not on a panel's surface",
                    k + 1
                ));
            }
            // The path's edge: the boundary it starts towards.
            if b["panel"] == boundary["panel"]
                && b["curve"] == boundary["curve"]
                && b.get("piece")
                    .is_none_or(|p| Some(p) == boundary.get("piece"))
            {
                path_side = Some(on_back);
            }
            let mut d = def.clone();
            // A width extent: offsets from the edge's two ends, each
            // measured from the end the file names; Mitcad's start offset
            // is at the boundary's start along its axial direction.
            if let Some(x) = e.get("width_extent").filter(|x| x.is_object()) {
                let (key, v) = self
                    .sheet_offsets(&state, &b, x)
                    .map_err(|why| format!("edge {}: its width extent: {why}", k + 1))?;
                if corner_gap.is_some() {
                    return Err(format!(
                        "edge {}: a width extent on a flange whose corners keep a gap of \
                         their own (MitCad's corner gap covers each edge whole)",
                        k + 1
                    ));
                }
                d[key] = v;
            }
            if let Some(gap) = &corner_gap {
                d["corner_gap"] = gap.clone();
            }
            d["boundary"] = b;
            defs.push(d);
            sides.push(on_back);
        }
        let Some(side) = path_side else {
            return Err("its stored path starts towards none of the edges it names".to_owned());
        };
        if sides.iter().any(|&s| s != side) {
            return Err("its edges lie on both surfaces of the sheet".to_owned());
        }
        // Corner settings of its own (mitcad#3520): one flange on all its
        // edges whose corners are Diagonal with the file's gap: each wall
        // ends square where it clears the corner's bisecting plane half the
        // gap off it, each bend on the straight line in the flat from where
        // its tangent line ends to its wall's end *(verified: the reported
        // tray's two four-edge flanges give their history states)*.
        let mut c = if corner_gap.is_some() {
            let mut one = defs.remove(0);
            let rest: Vec<Value> = defs.iter().map(|d| d["boundary"].clone()).collect();
            if !rest.is_empty() {
                one["boundaries"] = json!(rest);
            }
            one["corner_shape"] = json!("diagonal");
            Candidate::new(one)
        } else {
            let mut c = Candidate::new(defs.remove(0));
            c.defs.extend(defs);
            c
        };
        c.input_provenance = InputProvenance::Inferred;
        notes[0] = format!("edges: {} read from the file by their names", decoded.len());
        if corner_gap.is_some() {
            notes.push("Diagonal corners with the gap of its own corner settings".to_owned());
        }
        c.note = Some(notes.join("; "));
        Ok(vec![c])
    }

    fn sheet_hem(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        // A parameter in the model's terms: the imported parameter, else
        // its value (mm; an angle in radians).
        let model = |key: &str| {
            sheet.get(key).and_then(|p| {
                self.value(&reference(p)).or_else(|| {
                    let v = p.get("value").and_then(Value::as_f64)?;
                    Some(json!(if key == "hem_angle" { v } else { v * 10.0 }))
                })
            })
        };
        // The forms its parameters leave open (the `.f3d` hem whose stored
        // form is not its parameters', mitcad#4378): a candidate of each,
        // the file's result telling them apart; the decoder's note on why.
        let forms: Vec<String> = match sheet.get("forms").and_then(Value::as_array) {
            Some(list) => list
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            None => vec![],
        };
        let form_note = sheet.get("form_note").and_then(Value::as_str);
        let variants: Vec<Map<String, Value>> = if forms.is_empty() {
            vec![sheet.clone()]
        } else {
            forms
                .iter()
                .map(|f| {
                    let mut s = sheet.clone();
                    s.insert("form".to_owned(), json!(f));
                    s
                })
                .collect()
        };
        // (Each form as a flange first: `model` reads the replay's
        // parameters, which the flanges' translation then extends.)
        let mut first_error = None;
        let flanges: Vec<(Map<String, Value>, String)> = variants
            .iter()
            .filter_map(|variant| match hem_as_flange(variant, &model) {
                Ok(x) => Some(x),
                Err(e) => {
                    first_error.get_or_insert(e);
                    None
                }
            })
            .collect();
        let mut candidates = Vec::new();
        for (flange, note) in flanges {
            let edges: Vec<Map<String, Value>> = match flange.get("edge_list") {
                Some(Value::Array(list)) => {
                    list.iter().filter_map(|e| e.as_object().cloned()).collect()
                }
                _ => flange
                    .get("edge")
                    .and_then(Value::as_object)
                    .cloned()
                    .into_iter()
                    .collect(),
            };
            if edges.is_empty() {
                return Err("its edge was not decoded".to_owned());
            }
            match self.sheet_edge_flange(&flange, &edges, 1) {
                Ok(made) => {
                    for mut c in made {
                        c.note = Some(match form_note {
                            Some(why) => format!("{note}; {why}"),
                            None => note.clone(),
                        });
                        if form_note.is_some() {
                            c.input_provenance = InputProvenance::Inferred;
                        }
                        candidates.push(c);
                    }
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        if candidates.is_empty() {
            return Err(first_error.unwrap_or_else(|| "a hem of no form".to_owned()));
        }
        Ok(candidates)
    }

    fn sheet_lost_before(&self, sheet: &Map<String, Value>) -> Option<String> {
        let body = match self.sheet_body(sheet) {
            Ok(body) => body,
            Err(_) => lost_body(&self.sheet_states().ok()?)?,
        };
        let state = self.sheet_state(&body).ok()?;
        matches!(state["status"].as_str(), Some("invalid" | "blocked"))
            .then(|| self.lost_sheet(&body, &state))
    }

    fn edge_not_found(&self, fp: &mitcad_dump::Fingerprint) -> String {
        let Some(mid) = fp.mid_point.map(|p| p.map(|x| x * 10.0)) else {
            return match fp.f3d.as_ref().and_then(|f| f.found.as_deref()) {
                Some(why) => format!("its edge was not found in the file's history: {why}"),
                None => "its edge was not found in the file's history".to_owned(),
            };
        };
        let kernel = self.doc.kernel();
        // (distance, body, edge, length) of the nearest edge.
        let mut nearest: Option<(f64, String, String, f64)> = None;
        for body in self.doc.bodies() {
            let Ok(middles) = kernel.edge_middles(body.shape) else {
                continue;
            };
            for m in middles {
                let d = norm(sub(m.point, mid));
                if nearest.as_ref().is_none_or(|n| d < n.0) {
                    nearest = Some((d, body.uid.to_string(), m.name, m.length));
                }
            }
        }
        let found = fp
            .f3d
            .as_ref()
            .and_then(|f| f.found.as_deref())
            .map_or_else(String::new, |f| format!(" (found in {f})"));
        let length = fp
            .length
            .map_or_else(String::new, |l| format!(", {} mm long", fmt_mm(l * 10.0)));
        let replay = match nearest {
            Some((d, body, edge, l)) => format!(
                "the nearest edge of the replay, {edge} of {body}, is {} mm from it and {} mm \
                 long",
                fmt_mm(d),
                fmt_mm(l)
            ),
            None => "the replay has no edge".to_owned(),
        };
        format!(
            "its edge was not found: the file's edge{found} has its middle at [{}] mm{length}; \
             {replay}",
            mid.map(fmt_mm).join(", ")
        )
    }

    fn sheet_face_domain(
        &self,
        body: &str,
        face: &Map<String, Value>,
        what: &str,
    ) -> Result<Value, String> {
        let fp = mitcad_dump::Fingerprint::from_map(face.clone());
        let Some(point) = fp.point_on_face.map(|p| p.map(|x| x * 10.0)) else {
            let why = fp
                .f3d
                .as_ref()
                .and_then(|f| f.found.as_deref())
                .map_or_else(String::new, |f| format!(": {f}"));
            return Err(format!("{what} was not found in the file's history{why}"));
        };
        let (on, name) = mitcad_import_replay::internal::refs::resolve_face(self.doc, &fp)
            .ok_or_else(|| {
                format!(
                    "{what} was not found in the replay (its point [{}] mm)",
                    point.map(fmt_mm).join(", ")
                )
            })?;
        if on.to_string() != body {
            return Err(format!("{what} is on {on}, not on its sheet body {body}"));
        }
        let name = name.to_string();
        let answer = self
            .doc
            .sheet_reference_json(query_body(body)?, Some(name.as_str()), None, Some(point))
            .map_err(|e| format!("{what} {name}: {e}"))?;
        answer
            .get("domain")
            .filter(|d| d.is_object())
            .cloned()
            .ok_or_else(|| format!("{what} {name} is no panel's or bend's face"))
    }

    fn sheet_unfold_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let body = self.sheet_body(sheet)?;
        let state = self.sheet_state(&body)?;
        if state["status"] != "valid" {
            return Err(self.lost_sheet(&body, &state));
        }
        let stationary = sheet
            .get("stationary")
            .and_then(Value::as_object)
            .ok_or("its stationary face was not decoded")?;
        let fixed = self.sheet_face_domain(&body, stationary, "its stationary face")?;
        if fixed["kind"] != "panel" {
            return Err(format!(
                "its stationary face lies on the sheet's {} {}, not on a panel",
                fixed["kind"], fixed["id"]
            ));
        }
        let faces: Vec<&Map<String, Value>> = sheet
            .get("bends")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_object).collect())
            .unwrap_or_default();
        if faces.is_empty() {
            return Err("its bends were not decoded".to_owned());
        }
        // Each bend once (the file names both cylinders of a bend), in the
        // file's order.
        let mut bends: Vec<Value> = Vec::new();
        for (k, face) in faces.iter().enumerate() {
            let what = format!("bend face {}", k + 1);
            let domain = self.sheet_face_domain(&body, face, &what)?;
            if domain["kind"] != "bend" {
                return Err(format!(
                    "{what} lies on the sheet's {} {}, not on a bend",
                    domain["kind"], domain["id"]
                ));
            }
            if !bends.contains(&domain["id"]) {
                bends.push(domain["id"].clone());
            }
        }
        let n = bends.len();
        let mut c = Candidate::new(json!({
            "type": "sheet_unfold",
            "body": body,
            "stationary": fixed["id"],
            "bends": bends,
        }));
        c.input_provenance = InputProvenance::Read;
        c.note = Some(format!(
            "its stationary face and its {} bend faces read from the file by their names: {n} \
             bends of the sheet unfolded about the panel",
            faces.len()
        ));
        Ok(vec![c])
    }

    fn sheet_refold_item(&mut self, sheet: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let body = self.sheet_body(sheet)?;
        let state = self.sheet_state(&body)?;
        if state["status"] != "valid" {
            return Err(self.lost_sheet(&body, &state));
        }
        // The Unfold it is paired with: the last one of its body.
        let unfold = self
            .doc
            .features()
            .take(self.doc.marker())
            .filter(|f| !f.suppressed)
            .filter(|f| matches!(&f.def, FeatureDef::SheetUnfold(d) if d.body.to_string() == body))
            .map(|f| f.uid)
            .last()
            .ok_or(
                "no Unfold of its sheet body was replayed before it (the file's Refold closes \
                 the bends of the Unfold it is paired with)",
            )?;
        let mut c = Candidate::new(json!({
            "type": "sheet_refold",
            "body": body,
            "unfold": unfold.to_string(),
        }));
        c.input_provenance = InputProvenance::Read;
        c.note = Some(format!(
            "closes every bend its Unfold ({unfold}) opened, as the file's Refold paired with it"
        ));
        Ok(vec![c])
    }

    fn sheet_offset_width(
        &self,
        offsets: &Map<String, Value>,
        along: Option<bool>,
        length: Option<f64>,
    ) -> Result<Map<String, Value>, String> {
        // Each offset in the model's terms (its parameter, else mm) and
        // its signed value (mm); none for no owner (no offset).
        let side = |key: &str| -> Result<Option<(Value, f64)>, String> {
            let Some(p) = offsets.get(key).filter(|p| !p.is_null()) else {
                return Ok(None);
            };
            let mm = p
                .get("value")
                .and_then(Value::as_f64)
                .map(|v| v * 10.0)
                .ok_or("an offset of its wall's end was not decoded")?;
            Ok(Some((self.value(&reference(p)).unwrap_or(json!(mm)), mm)))
        };
        let first = side("first")?;
        let second = side("second")?;
        let picked = |key: &str| offsets.get(key).filter(|b| !b.is_null());
        let picks = match (picked("first_boundary"), picked("second_boundary")) {
            (None, None) => None,
            (Some(a), Some(b)) => {
                let pick = |r: &Value| {
                    self.sheet_pick(r)
                        .ok_or("an object its wall's end is on is not in the replay")
                };
                Some((pick(a)?, pick(b)?))
            }
            _ => {
                return Err(
                    "one end of its wall is offset from a picked face, point or plane \
                            and the other from its edge's end: not translated"
                        .to_owned(),
                );
            }
        };
        offset_width(first, second, picks, along, length)
    }

    fn sheet_flange_target(&self, to: &Value) -> Result<Value, String> {
        let offset = to["offset"]["value"].as_f64().unwrap_or(0.0);
        if offset.abs() > 1e-6 {
            return Err(
                "its wall runs to an object with an offset: MitCad's flange runs to the \
                 object itself"
                    .to_owned(),
            );
        }
        self.sheet_pick(&to["target"])
            .ok_or_else(|| "the object its wall runs to is not in the replay".to_owned())
    }

    fn sheet_pick(&self, r: &Value) -> Option<Value> {
        let r = reference(r)?;
        match &r {
            Reference::ConstructionPlane(_) | Reference::Face(_) => self.plane_ref(&r),
            Reference::Vertex(_) | Reference::ConstructionPoint(_) | Reference::SketchEntity(_) => {
                self.point_options(Some(&r)).into_iter().next()
            }
            _ => None,
        }
    }
}

/// An offset of a wall's end: in the model's terms (its parameter's name,
/// else mm) and its signed value (mm).
type WallOffset = (Value, f64);

/// The flange fields of one edge's signed wall-end offsets (the `.f3d`
/// `EdgeOffset_1`/`EdgeOffset_2`, mitcad#4378; [`Sheets::sheet_offset_width`]):
/// `first` from the file's edge's start, `second` from its end (as
/// `EdgeWidth_1` and `EdgeWidth_2` are, mitcad#242), none for no offset.
/// From the edge's own ends (`picks` none): `offsets` from the boundary's
/// axial start and end where both narrow the wall (a negative offset
/// narrows it), else a `middle` width of half the edge's `length` (mm)
/// and each offset, the wall passing that end. Between two picked objects
/// (`picks`: their geometry references) a `between` width, refused with
/// an offset from them: the flange runs between the picks themselves.
/// `along`: the file's edge runs along the boundary's axial direction.
fn offset_width(
    first: Option<WallOffset>,
    second: Option<WallOffset>,
    picks: Option<(Value, Value)>,
    along: Option<bool>,
    length: Option<f64>,
) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    if let Some((from, to)) = picks {
        if [&first, &second]
            .iter()
            .any(|s| s.as_ref().is_some_and(|(_, mm)| mm.abs() > 1e-6))
        {
            return Err(
                "its wall's ends are offset from picked faces, points or planes: MitCad's \
                 flange runs between picked objects only without an offset"
                    .to_owned(),
            );
        }
        out.insert(
            "width".to_owned(),
            json!({"type": "between", "from": from, "to": to}),
        );
        return Ok(out);
    }
    let along = along.ok_or("its edge's direction was not found")?;
    let (start, end) = if along {
        (first, second)
    } else {
        (second, first)
    };
    let narrows = |s: &Option<WallOffset>| s.as_ref().is_none_or(|(_, mm)| *mm <= 0.0);
    if narrows(&start) && narrows(&end) {
        let inward = |s: Option<WallOffset>| match s {
            None => json!(0.0),
            Some((Value::String(name), _)) => json!(format!("-({name})")),
            Some((v, _)) => json!(-v.as_f64().unwrap_or(0.0)),
        };
        out.insert(
            "offsets".to_owned(),
            json!({"start": inward(start), "end": inward(end)}),
        );
        return Ok(out);
    }
    // A wall past an end of its edge: measured from the edge's midpoint.
    let half = length.ok_or("its edge's length was not found")? / 2.0;
    let from_middle = |s: Option<WallOffset>| match s {
        None => json!(half),
        Some((Value::String(name), _)) => json!(format!("{} mm + ({name})", fmt_mm(half))),
        Some((v, _)) => json!(half + v.as_f64().unwrap_or(0.0)),
    };
    out.insert(
        "width".to_owned(),
        json!({"type": "middle", "before": from_middle(start), "after": from_middle(end)}),
    );
    Ok(out)
}

/// The `sheet_flange` position of an `.f3d` flange's bend position
/// (mitcad#242, mitcad#4378).
fn flange_position(position: Option<&str>) -> Result<&'static str, String> {
    match position {
        Some("inside") => Ok("inside"),
        Some("outside") => Ok("outside"),
        // The bend tangent to the side face: its outer surface touches
        // the side plane through the edge (mitcad#242) *(verified: the
        // hems and the 90-degree flanges of both designs give their
        // states)*.
        Some("tangent") => Ok("side_tangent"),
        // Adjacent: the bend starts at the edge, outside the panel, which
        // keeps all its material: the flange's `edge` position
        // (mitcad#4378) *(verified: the adjacent variant's stored body
        // reaches r + t past the edge and holds the panel's whole strip,
        // 1.25 cm³ more than the tangent variant's)*.
        Some("adjacent") => Ok("edge"),
        Some(other) => Err(format!(
            "bend position {other}: MitCad's flange has no such position (inside, outside, \
             bend line, edge, side tangent)"
        )),
        None => Err("no bend position".to_owned()),
    }
}

/// The note of a sheet item on a body that is no longer a valid sheet
/// ([`Sheets::lost_sheet`]): the item that took the sheet meaning away (the
/// sheet state's `invalidated`, else its first blocker), `name` naming a
/// feature by its uid.
fn lost_note(body: &str, state: &Value, name: &dyn Fn(&str) -> String) -> String {
    let culprit = state["invalidated"]
        .as_object()
        .or_else(|| state["blockers"].as_array()?.first()?.as_object());
    let Some(c) = culprit else {
        return format!("its sheet body {body} is {}", state["status"]);
    };
    let feature = c.get("feature").and_then(Value::as_str).unwrap_or("?");
    format!(
        "its sheet body {body} is no longer a valid sheet: {} took its sheet meaning away ({})",
        name(feature),
        c.get("message").and_then(Value::as_str).unwrap_or("")
    )
}

/// The sheet body an item whose body was not decoded works on where no
/// sheet body is valid any more (the `sheet_state` answer of every sheet
/// body): the only sheet body there is, `None` for none or several.
fn lost_body(states: &Value) -> Option<String> {
    let states = states.as_array()?;
    if states.iter().any(|s| s["status"] == "valid") {
        return None;
    }
    match states.as_slice() {
        [one] => one["body"].as_str().map(str::to_owned),
        _ => None,
    }
}

/// The flange a hem is (mitcad#1364, mitcad#1378), with a note, or why it
/// is none; `model` gives a hem parameter (`gap`, `length`, `hem_radius`,
/// `hem_angle`, `setback`) in the model's terms: an imported parameter's
/// name, else its value (mm, an angle in radians). Every form folds over
/// the panel at the hem's bend position (`tangent`: `side_tangent`), its
/// length measured from the plane touching the bend's outer surface (the
/// length datum `tangent`, MitCad's `outer_tangent`):
///
/// - an open or flat hem folds its wall back over the panel in one bend of
///   180 degrees whose inside radius is half the gap: the flange's `open`
///   or `flat` hem of that gap (mitcad#2112; before it, the flange of 180
///   degrees of that radius, which gives the same bends) *(verified: the
///   volumes of the open hem of gap 2 mm and the flat hem of gap 0.02 mm of
///   the reference models; the flat hem's gap is its inside diameter too)*;
/// - a rolled hem is one bend of its angle and inside radius with no wall:
///   the flange's `rolled` hem of that angle and radius (mitcad#2112; the
///   flange of that angle with a length of 0 from the bend's tangent line,
///   `straight`, MitCad's `tangent`, where the angle is no more than 180
///   degrees, which the form does not take) *(verified: the reference
///   model's rolled hem of 270 degrees and radius 3 mm, its volume)*;
/// - a teardrop or rope hem is the flange's hem of that form with the
///   hem's gap, its radius the hem's radius *(verified: the volumes of the
///   reference models' teardrop and rope hems of radius 2 mm, gap 1 mm and
///   length 10 mm; the inner end corner of the teardrop's wall lies a gap
///   above the panel and its outer one at the length; the rope's second
///   bend, of the same radius, turns back by as much as the first passes
///   180 degrees, its wall a gap above the panel, ending at the length)*;
/// - a double hem is the flange's double hem with the hem's gap and
///   setback, every bend's inside radius half the gap: its length runs to
///   the second fold's outer surface, and the wall folded under ends the
///   setback short of the first wall's inner surface *(verified: the
///   reference model's double hem of gap 2 mm, length 10 mm, setback 1 mm:
///   its stored faces (two bends of 90 degrees with a wall of gap +
///   thickness between them, walls of 3 mm over and under the 180-degree
///   fold) and volume)*.
fn hem_as_flange(
    sheet: &Map<String, Value>,
    model: &dyn Fn(&str) -> Option<Value>,
) -> Result<(Map<String, Value>, String), String> {
    let form = sheet
        .get("form")
        .and_then(Value::as_str)
        .ok_or("a hem of no form")?;
    let needed =
        |key: &str, what: &str| model(key).ok_or_else(|| format!("its {what} was not decoded"));
    let half = |gap: Value| -> Result<Value, String> {
        Ok(match gap {
            Value::String(name) => json!(format!("{name} / 2")),
            v => json!(v.as_f64().ok_or("its gap is not a number")? / 2.0),
        })
    };
    let mut flange = sheet.clone();
    flange.insert("kind".to_owned(), json!("flange"));
    flange.insert("angle".to_owned(), json!({"model": std::f64::consts::PI}));
    flange.insert("length_mode".to_owned(), json!("tangent"));
    let note = match form {
        "open" | "flat" => {
            let gap = needed("gap", "gap")?;
            flange.insert("hem_model".to_owned(), json!({"form": form, "gap": gap}));
            format!(
                "{} hem: the flange's {form} hem of its gap and length, one bend of 180 degrees                  whose inside radius is half its gap",
                if form == "open" { "an open" } else { "a flat" }
            )
        }
        "rolled" => {
            let angle = needed("hem_angle", "angle")?;
            let radius = needed("hem_radius", "radius")?;
            flange.insert("length".to_owned(), json!({"model": 0.0}));
            // The rolled form turns past 180 degrees; a rolled hem of no
            // more stays the plain flange of its angle with no wall.
            let past = sheet
                .get("hem_angle")
                .and_then(|p| p.get("value"))
                .and_then(Value::as_f64)
                .is_none_or(|v| v.abs() > std::f64::consts::PI + 1e-9);
            if !past {
                flange.insert("angle".to_owned(), json!({"model": angle}));
                flange.insert("radius".to_owned(), json!({"model": radius}));
                flange.insert("length_mode".to_owned(), json!("straight"));
                return Ok((
                    flange,
                    "a rolled hem of up to 180 degrees: a flange of its angle and radius with no                      wall"
                        .to_owned(),
                ));
            }
            flange.insert(
                "hem_model".to_owned(),
                json!({"form": "rolled", "angle": angle, "radius": radius}),
            );
            "a rolled hem: the flange's rolled hem of its angle and radius, with no wall".to_owned()
        }
        "teardrop" | "rope" => {
            let radius = needed("hem_radius", "radius")?;
            let gap = needed("gap", "gap")?;
            flange.insert("radius".to_owned(), json!({"model": radius}));
            flange.insert("hem_model".to_owned(), json!({"form": form, "gap": gap}));
            format!(
                "a {form} hem: a flange's {form} hem of its gap, radius and length, its bend past \
                 180 degrees"
            )
        }
        "double" => {
            let gap = needed("gap", "gap")?;
            let setback = needed("setback", "setback")?;
            flange.insert("radius".to_owned(), json!({"model": half(gap.clone())?}));
            flange.insert(
                "hem_model".to_owned(),
                json!({"form": "double", "gap": gap, "setback": setback}),
            );
            "a double hem: a flange's double hem of its gap, setback and length, every bend's \
             inside radius half its gap"
                .to_owned()
        }
        other => return Err(format!("a hem of form {other}: not known")),
    };
    Ok((flange, note))
}

/// A length in mm for an expression: at most 12 significant digits.
fn fmt_mm(v: f64) -> String {
    let s = format!("{v:.12}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn vector2(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

/// The direction a face's material lies along from its sketch's plane:
/// the decoded direction, reversed by side 1 (the `.ipt` plate's side
/// enumeration, mitcad#242).
fn material_direction(sheet: &Map<String, Value>) -> Result<[f64; 3], String> {
    let direction = sheet
        .get("direction")
        .and_then(vector)
        .ok_or("its material direction was not decoded")?;
    Ok(match sheet.get("side").and_then(Value::as_u64) {
        Some(1) => direction.map(|c| -c),
        Some(0) | None => direction,
        Some(other) => return Err(format!("its plate's side {other} is not known")),
    })
}

/// An `.f3d` flange's edge found in the replay: its body, name, panel
/// boundary, whether it lies on the panel's back surface, whether the
/// file's edge runs along the boundary's axial direction, and whether it is
/// several replay edges end to end (the flange along their run,
/// mitcad#2117).
type FoundEdge = (String, String, Value, bool, Option<bool>, bool);

/// The corners of a flange on several edges (mitcad#3807): the pairs of
/// its edges (indices in order) that share an end, each edge meeting the
/// next one in order, and the last the first where more than two close a
/// loop. None for one edge, an edge without its ends, or edges that do not
/// meet so (then the flange is one flange per edge). Ends in cm; ends
/// within 1e-3 cm (the import's 0.01 mm) are one.
fn mitred_corners(ends: &[Option<([f64; 3], [f64; 3])>]) -> Option<Vec<(usize, usize)>> {
    if ends.len() < 2 {
        return None;
    }
    let ends: Vec<([f64; 3], [f64; 3])> = ends.iter().copied().collect::<Option<_>>()?;
    let meet = |a: &([f64; 3], [f64; 3]), b: &([f64; 3], [f64; 3])| {
        [a.0, a.1]
            .iter()
            .any(|p| [b.0, b.1].iter().any(|q| norm(sub(*p, *q)) <= 1e-3))
    };
    let mut corners = Vec::new();
    for k in 0..ends.len() - 1 {
        if !meet(&ends[k], &ends[k + 1]) {
            return None;
        }
        corners.push((k, k + 1));
    }
    let last = ends.len() - 1;
    if last > 1 && meet(&ends[last], &ends[0]) {
        corners.push((last, 0));
    }
    Some(corners)
}

/// The Corner Relief type of an `.f3d` rule's corner relief shape
/// (`corner_shape` of an edge flange, mitcad#3807) at the corners of a
/// mitred flange: its square is a square of the rule's size centred where
/// the two bends' centre lines cross in the flat pattern, as
/// `sheet_corner_relief`'s `rectangular` is *(verified: the square corner's
/// stored body)*. Its round one is a disc of the rule's size about the same
/// point, developed through the face, both bends and both walls, as
/// `sheet_corner_relief`'s `round` is, at a corner the flange opens
/// ([`flange_corner_shape`], mitcad#4385) *(verified: the round corner's
/// stored body, each bend's end on the disc from 1.30 mm short of the other
/// bend's tangent line on the face to 2.17 mm short of it at the bend's
/// centre line)*. Tear and trim to bend have none.
fn corner_relief_kind(shape: &str) -> Option<&'static str> {
    match shape {
        "square" => Some("rectangular"),
        "round" => Some("round"),
        _ => None,
    }
}

/// The `sheet_flange` `corner_shape` of an `.f3d` rule's corner relief
/// shape at the corners of a mitred flange:
///
/// - trim to bend (mitcad#3820) opens each corner, each bend running on to
///   the other's tangent line with the zone where they would cross left
///   open and nothing else cut, which is the flange's `trim_to_bend`
///   *(verified: the trim to bend corner's stored body)*;
/// - round (mitcad#4385) opens the corner so too and cuts the rule's disc
///   about the bends' centre lines' crossing, which reaches past each
///   bend's mitred end: `trim_to_bend` and the Corner Relief
///   ([`corner_relief_kind`]) *(verified: the round corner's stored body)*;
/// - tear (mitcad#4385) mitres the walls a thickness apart and ends each
///   bend on the straight line, in the flat pattern, from the inner corner
///   of the two bends' tangent lines on the face to its wall's end, which
///   is the flange's `diagonal` with the default Corner Gap of the
///   thickness *(verified: the tear corner's stored body)*.
///
/// The square one keeps the default miter (its Corner Relief reaches past
/// the mitred bends' ends).
fn flange_corner_shape(shape: &str) -> Option<&'static str> {
    match shape {
        "trim_to_bend" | "round" => Some("trim_to_bend"),
        "tear" => Some("diagonal"),
        _ => None,
    }
}

/// The `sheet_flange` `corner_shape` of an `.f3d` rule's corner relief
/// shape at the corners of a flange without the miter option (mitcad#4385):
/// with trim to bend neither wall is mitred, each wall and its bend ending
/// square at the other bend's tangent line on the face, the corner left
/// open, which is the flange's `trim_walls_to_bend` *(verified: the
/// unmitred corner's stored body)*. None for the other shapes, whose
/// unmitred corners are not seen: one flange per edge.
fn unmitred_corner_shape(shape: &str) -> Option<&'static str> {
    match shape {
        "trim_to_bend" => Some("trim_walls_to_bend"),
        _ => None,
    }
}

/// Where the ray `p + s d` (s > 0) crosses the segment `a b`.
/// Whether a point lies inside a polygon (even-odd).
fn inside2(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

fn ray_hit(p: [f64; 2], d: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<f64> {
    let e = [b[0] - a[0], b[1] - a[1]];
    let den = d[0] * e[1] - d[1] * e[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let w = [a[0] - p[0], a[1] - p[1]];
    let s = (w[0] * e[1] - w[1] * e[0]) / den;
    let u = (w[0] * d[1] - w[1] * d[0]) / den;
    (s > -1e-6 && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some(s.max(0.0))
}

/// How a fold item bends its sheet about its line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FoldForm {
    /// The unit vectors from the line towards the side that stays and the
    /// one the other side turns towards, and where the bend lies against the
    /// line, a Fold's `position` (a `.sldprt` sketched bend, mitcad#6212).
    Given {
        stays: [f64; 3],
        turns: [f64; 3],
        position: &'static str,
    },
    /// The one decoded case of an `.ipt` fold (mitcad#280): the bend starts
    /// at the line, the material on the line's right (seen along the
    /// sketch's normal) stays and the other side turns against the sketch's
    /// normal.
    RightStays,
}

impl FoldForm {
    /// The side that stays and the one the other side turns towards, for a
    /// line along `direction` in a sketch of normal `normal`.
    fn directions(&self, direction: [f64; 3], normal: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        match *self {
            FoldForm::Given { stays, turns, .. } => (stays, turns),
            FoldForm::RightStays => (cross(direction, normal), normal.map(|c| -c)),
        }
    }

    fn position(&self) -> &'static str {
        match *self {
            FoldForm::Given { position, .. } => position,
            FoldForm::RightStays => "edge",
        }
    }

    /// The candidate's note: where its sides come from.
    fn note(&self) -> &'static str {
        match self {
            FoldForm::Given { .. } => {
                "a fold: its line a line of its sketch, the side that stays, its direction and \
                 its place against the line from its faces on the stored bodies"
            }
            FoldForm::RightStays => {
                "a fold: its line a line of its sketch, the side that stays and its direction \
                 from the fold's enumeration and booleans (the one decoded case)"
            }
        }
    }
}

/// A fold item's form: `stays`, `turns` and `position` where the decoder
/// read them, else an `.ipt` fold's enumeration 1 with both first booleans
/// false, the one case decoded.
fn fold_form(sheet: &Map<String, Value>) -> Result<FoldForm, String> {
    if let Some(stays) = sheet.get("stays") {
        let (Some(stays), Some(turns)) = (vector(stays), sheet.get("turns").and_then(vector))
        else {
            return Err("its fixed side and direction were not read".to_owned());
        };
        let position = match sheet.get("position").and_then(Value::as_str) {
            Some("bend_line") => "bend_line",
            Some("inside") => "inside",
            Some("outside") => "outside",
            Some("edge") => "edge",
            _ => return Err("its place against its line was not read".to_owned()),
        };
        return Ok(FoldForm::Given {
            stays,
            turns,
            position,
        });
    }
    let flags: Vec<Option<bool>> = sheet
        .get("flags")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(Value::as_bool).collect())
        .unwrap_or_default();
    let kind = sheet.get("kind_enumeration").and_then(Value::as_u64);
    if kind != Some(1) || flags.get(..2) != Some(&[Some(false), Some(false)][..]) {
        return Err(format!(
            "a fold of enumeration {kind:?} and booleans {flags:?}: only 1 with both first \
             booleans false is decoded"
        ));
    }
    Ok(FoldForm::RightStays)
}

/// A body by its id as the sheet queries take it.
fn query_body(body: &str) -> Result<mitcad_model::BodyUid, String> {
    body.parse().map_err(|e| format!("invalid query: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fold item's sense: a `.sldprt` sketched bend's as it gives it
    /// (mitcad#6212), an `.ipt` fold's from its enumeration and booleans
    /// (mitcad#280: the line's right stays, the rest turns against the
    /// sketch's normal, from the line on); anything else is not decoded.
    #[test]
    fn a_fold_s_fixed_side_direction_and_position() {
        let form = |v: Value| fold_form(v.as_object().expect("an object"));
        let sides = |f: &FoldForm| f.directions([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let given = json!({"stays": [-1.0, 0.0, 0.0], "turns": [0.0, 0.0, 1.0],
            "position": "bend_line"});
        let f = form(given.clone()).unwrap();
        assert_eq!(sides(&f), ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        assert_eq!(f.position(), "bend_line");
        let mut other = given;
        other["position"] = json!("elsewhere");
        assert!(form(other).is_err());
        let f = form(json!({"kind_enumeration": 1, "flags": [false, false, true]})).unwrap();
        assert_eq!(sides(&f), ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]));
        assert_eq!(f.position(), "edge");
        assert!(form(json!({"kind_enumeration": 1, "flags": [true, false]})).is_err());
        assert!(form(json!({})).is_err());
    }

    /// A flange's edges that meet end to end in order make its corners
    /// (mitcad#3807): two edges of a plate's corner one, three round three
    /// sides of a square two, four closing it four; edges apart (two
    /// parallel sides), an edge without its ends or one edge make none.
    /// The square corner relief is MitCad's rectangular one.
    #[test]
    fn a_flange_s_edges_meeting_end_to_end_make_its_corners() {
        let e = |a: [f64; 3], b: [f64; 3]| Some((a, b));
        let (p0, p1, p2, p3) = (
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 8.0, 0.0],
            [0.0, 8.0, 0.0],
        );
        assert_eq!(mitred_corners(&[e(p0, p1), e(p1, p2)]), Some(vec![(0, 1)]));
        // The second edge reversed, 0.005 mm off the corner.
        assert_eq!(
            mitred_corners(&[e(p0, p1), e(p2, [10.0005, 0.0, 0.0])]),
            Some(vec![(0, 1)])
        );
        assert_eq!(
            mitred_corners(&[e(p0, p1), e(p1, p2), e(p2, p3)]),
            Some(vec![(0, 1), (1, 2)])
        );
        assert_eq!(
            mitred_corners(&[e(p0, p1), e(p1, p2), e(p2, p3), e(p3, p0)]),
            Some(vec![(0, 1), (1, 2), (2, 3), (3, 0)])
        );
        assert_eq!(mitred_corners(&[e(p0, p1), e(p3, p2)]), None);
        assert_eq!(mitred_corners(&[e(p0, p1), None]), None);
        assert_eq!(mitred_corners(&[e(p0, p1)]), None);
        assert_eq!(corner_relief_kind("square"), Some("rectangular"));
        assert_eq!(corner_relief_kind("round"), Some("round"));
        assert_eq!(corner_relief_kind("tear"), None);
        assert_eq!(corner_relief_kind("trim_to_bend"), None);
    }

    /// The `.f3d` bend positions as the flange's (mitcad#4378: Adjacent is
    /// the flange's `edge`).
    #[test]
    fn an_adjacent_bend_is_the_flange_s_edge_position() {
        assert_eq!(flange_position(Some("adjacent")), Ok("edge"));
        assert_eq!(flange_position(Some("tangent")), Ok("side_tangent"));
        assert_eq!(flange_position(Some("inside")), Ok("inside"));
        assert_eq!(flange_position(Some("outside")), Ok("outside"));
        assert!(flange_position(Some("other")).is_err());
        assert!(flange_position(None).is_err());
    }

    /// An `.f3d` edge's signed wall-end offsets (mitcad#4378): narrowing
    /// ones are the flange's offsets from the boundary's ends (turned
    /// round where the file's edge runs against the boundary's axis), an
    /// extending one makes a width from the edge's midpoint, and offsets
    /// from two picked objects are a width between them only when zero.
    #[test]
    fn wall_end_offsets_narrow_extend_or_run_between_picks() {
        let p = |name: &str, mm: f64| Some((json!(name), mm));
        let n = |mm: f64| Some((json!(mm), mm));
        let w = offset_width(p("d5", -3.0), p("d6", 0.0), None, Some(true), Some(100.0));
        assert_eq!(
            w.map(Value::Object),
            Ok(json!({"offsets": {"start": "-(d5)", "end": "-(d6)"}}))
        );
        let w = offset_width(n(-3.0), None, None, Some(false), Some(100.0));
        assert_eq!(
            w.map(Value::Object),
            Ok(json!({"offsets": {"start": 0.0, "end": 3.0}}))
        );
        let w = offset_width(p("d5", 5.0), n(-2.0), None, Some(true), Some(100.0));
        assert_eq!(
            w.map(Value::Object),
            Ok(json!({"width": {"type": "middle", "before": "50 mm + (d5)", "after": 48.0}}))
        );
        assert!(offset_width(p("d5", 5.0), None, None, Some(true), None).is_err());
        assert!(offset_width(p("d5", -1.0), None, None, None, Some(10.0)).is_err());
        let face = json!({"body": "F2.b0", "face": "F2:end"});
        let picks = Some((json!("xy"), face.clone()));
        let w = offset_width(p("d5", 0.0), p("d6", 0.0), picks.clone(), None, None);
        assert_eq!(
            w.map(Value::Object),
            Ok(json!({"width": {"type": "between", "from": "xy", "to": face}}))
        );
        assert!(offset_width(p("d5", 2.0), None, picks, None, None).is_err());
    }

    /// The rule's trim to bend and round corners are the mitred flange's
    /// own `trim_to_bend` corner shape (mitcad#3820, mitcad#4385; the round
    /// one with its Corner Relief), the tear one its `diagonal`
    /// (mitcad#4385); the square one leaves the flange's default miter.
    #[test]
    fn a_trim_to_bend_corner_is_the_flange_s_corner_shape() {
        assert_eq!(flange_corner_shape("trim_to_bend"), Some("trim_to_bend"));
        assert_eq!(flange_corner_shape("round"), Some("trim_to_bend"));
        assert_eq!(flange_corner_shape("tear"), Some("diagonal"));
        assert_eq!(flange_corner_shape("square"), None);
    }

    /// Without the miter option (mitcad#4385) the rule's trim to bend
    /// corner is the flange's `trim_walls_to_bend`; the other shapes have
    /// none (one flange per edge).
    #[test]
    fn an_unmitred_trim_to_bend_corner_trims_the_walls_too() {
        assert_eq!(
            unmitred_corner_shape("trim_to_bend"),
            Some("trim_walls_to_bend")
        );
        for shape in ["round", "square", "tear"] {
            assert_eq!(unmitred_corner_shape(shape), None);
        }
    }

    /// The ray from inside a square meets the side it points to, at its
    /// distance; one pointing away from a segment misses it.
    #[test]
    fn a_ray_meets_the_boundary_it_points_to() {
        let p = [2.0, 3.0];
        let hit = ray_hit(p, [0.0, -1.0], [0.0, 0.0], [10.0, 0.0]);
        assert!((hit.unwrap() - 3.0).abs() < 1e-12);
        assert_eq!(ray_hit(p, [0.0, 1.0], [0.0, 0.0], [10.0, 0.0]), None);
        assert_eq!(ray_hit(p, [1.0, 0.0], [0.0, 0.0], [10.0, 0.0]), None);
    }

    /// A decoded hem of a form (the decoder's keys, parameters in cm).
    fn hem(form: &str) -> Map<String, Value> {
        let p = |name: &str, value: f64| json!({"kind": "parameter", "name": name, "value": value, "unit": "mm"});
        let v = json!({
            "kind": "hem", "operation": "JoinFeatureOperation", "form": form,
            "edges": 1, "position": "tangent",
            "edge_list": [{"kind": "edge", "mid_point": [5.0, 0.0, 0.25]}],
            "gap": p("d2", 0.2), "length": p("d3", 1.0), "hem_radius": p("d4", 0.3),
            "hem_angle": {"kind": "parameter", "name": "d5",
                          "value": 1.5 * std::f64::consts::PI, "unit": "deg"},
            "setback": p("d6", 0.1),
            "rule_radius": {"value": 0.25, "from_rule": true},
        });
        v.as_object().expect("an object").clone()
    }

    /// The hem's parameters by their imported names (`None`: not imported).
    fn names(key: &str) -> Option<Value> {
        let name = match key {
            "gap" => "d2",
            "length" => "d3",
            "hem_radius" => "d4",
            "hem_angle" => "d5",
            "setback" => "d6",
            _ => return None,
        };
        Some(json!(name))
    }

    /// An open or flat hem is the flange's hem of that form (mitcad#2112):
    /// one bend of 180 degrees of half its gap, its length from the bend's
    /// outer surface, on its edge at its position, the flange with no
    /// radius of its own.
    #[test]
    fn an_open_hem_is_the_flanges_open_hem() {
        let (f, note) = hem_as_flange(&hem("open"), &names).expect("a flange");
        assert_eq!(f["kind"], "flange");
        assert_eq!(f["angle"], json!({"model": std::f64::consts::PI}));
        assert!(f.get("radius").is_none());
        assert_eq!(f["length_mode"], "tangent");
        assert_eq!(f["position"], "tangent");
        assert_eq!(f["length"]["name"], "d3");
        assert_eq!(f["edge_list"].as_array().map(Vec::len), Some(1));
        assert_eq!(f["hem_model"], json!({"form": "open", "gap": "d2"}));
        assert!(
            note.starts_with("an open hem: the flange's open hem"),
            "{note}"
        );
        // A gap that is no imported parameter: its mm.
        let mm = |key: &str| {
            if key == "gap" {
                Some(json!(0.02))
            } else {
                None
            }
        };
        let (f, note) = hem_as_flange(&hem("flat"), &mm).expect("a flange");
        assert_eq!(f["hem_model"], json!({"form": "flat", "gap": 0.02}));
        assert!(note.starts_with("a flat hem"), "{note}");
        assert!(hem_as_flange(&hem("open"), &|_: &str| -> Option<Value> { None }).is_err());
    }

    /// The forms past 180 degrees (mitcad#1378): a rolled hem is a flange
    /// of its angle and radius with no wall; a teardrop, rope or double hem
    /// the flange's hem of that form, its length from the bend's outer
    /// surface (a double hem's every bend of half its gap).
    #[test]
    fn hems_past_half_a_turn_are_flanges_with_their_form() {
        // A rolled hem: the flange's rolled hem of its angle and radius
        // (mitcad#2112); one of no more than 180 degrees the plain flange
        // of its angle with no wall.
        let (f, note) = hem_as_flange(&hem("rolled"), &names).expect("a rolled flange");
        assert_eq!(f["angle"], json!({"model": std::f64::consts::PI}));
        assert!(f.get("radius").is_none());
        assert_eq!(f["length"], json!({"model": 0.0}));
        assert_eq!(f["length_mode"], "tangent");
        assert_eq!(
            f["hem_model"],
            json!({"form": "rolled", "angle": "d5", "radius": "d4"})
        );
        assert!(note.starts_with("a rolled hem"), "{note}");
        let mut quarter = hem("rolled");
        quarter["hem_angle"]["value"] = json!(std::f64::consts::FRAC_PI_2);
        let (f, note) = hem_as_flange(&quarter, &names).expect("a plain rolled flange");
        assert_eq!(f["angle"], json!({"model": "d5"}));
        assert_eq!(f["radius"], json!({"model": "d4"}));
        assert_eq!(f["length_mode"], "straight");
        assert!(f.get("hem_model").is_none());
        assert!(note.contains("up to 180 degrees"), "{note}");
        for form in ["teardrop", "rope"] {
            let (f, note) = hem_as_flange(&hem(form), &names).expect("a hem flange");
            assert_eq!(f["angle"], json!({"model": std::f64::consts::PI}));
            assert_eq!(f["radius"], json!({"model": "d4"}));
            assert_eq!(f["length"]["name"], "d3");
            assert_eq!(f["length_mode"], "tangent");
            assert_eq!(f["hem_model"], json!({"form": form, "gap": "d2"}));
            assert!(note.contains(form), "{note}");
        }
        let (f, _) = hem_as_flange(&hem("double"), &names).expect("a double hem flange");
        assert_eq!(f["radius"], json!({"model": "d2 / 2"}));
        assert_eq!(
            f["hem_model"],
            json!({"form": "double", "gap": "d2", "setback": "d6"})
        );
        // An angle that is no imported parameter stays in radians.
        let raw = |key: &str| {
            if key == "hem_angle" {
                Some(json!(4.5))
            } else {
                names(key)
            }
        };
        let (f, _) = hem_as_flange(&hem("rolled"), &raw).expect("a rolled flange");
        assert_eq!(f["hem_model"]["angle"], json!(4.5));
        let none = |key: &str| if key == "setback" { None } else { names(key) };
        assert!(
            hem_as_flange(&hem("double"), &none)
                .unwrap_err()
                .contains("setback")
        );
        assert!(hem_as_flange(&hem("spiral"), &names).is_err());
    }

    /// A sheet item after a fallback that replaced the sheet body
    /// (mitcad#2117): an edge flange names no body of its own, and no
    /// sheet body is valid any more, so it works on the only sheet body
    /// there is, and its note names the fallback's base feature that took
    /// the sheet meaning away. Where a sheet body is still valid, or there
    /// are several sheet bodies, none is taken.
    #[test]
    fn a_sheet_item_after_a_fallback_names_the_fallback() {
        let message = "ordinary modeling replaced this body and the sheet-domain adapter could \
                       not re-derive its material: material added";
        let states = json!([{
            "body": "F3.b0", "status": "invalid",
            "invalidated": {"feature": "F9", "message": message},
            "blockers": [],
        }]);
        let body = lost_body(&states).expect("the only sheet body");
        assert_eq!(body, "F3.b0");
        let names = |feature: &str| match feature {
            "F9" => "Base Feature2 (F9)".to_owned(),
            other => other.to_owned(),
        };
        let note = lost_note(&body, &states[0], &names);
        assert_eq!(
            note,
            format!(
                "its sheet body F3.b0 is no longer a valid sheet: Base Feature2 (F9) took its \
                 sheet meaning away ({message})"
            )
        );
        // A blocked sheet names its first blocker.
        let blocked = json!({"body": "F3.b0", "status": "blocked",
            "blockers": [{"feature": "F9", "message": "failed"}]});
        assert!(
            lost_note("F3.b0", &blocked, &names).contains("Base Feature2 (F9) took its sheet"),
            "{}",
            lost_note("F3.b0", &blocked, &names)
        );
        let valid = json!([states[0].clone(), {"body": "F5.b0", "status": "valid"}]);
        assert_eq!(lost_body(&valid), None);
        let two = json!([states[0].clone(), {"body": "F5.b0", "status": "invalid"}]);
        assert_eq!(lost_body(&two), None);
        assert_eq!(lost_body(&json!([])), None);
    }
}
