// SPDX-License-Identifier: MIT
//! Sheet metal (SolidCraft's `crates/doc/src/sheet.rs`) as Mitcad's native
//! sheet features (`reference/sheet-metal.md`, *Sheet rules and base Face*, *Folded
//! sheet features*).
//!
//! - A rule (the feature's, the design's active one, else SolidCraft's
//!   default, steel 2.5 mm, K 0.44, bend radius = thickness) is a
//!   `sheet_rules` feature, made once per rule and side; `Thickness` in its
//!   expressions is its thickness. Bend reliefs are the rule's shape
//!   (rectangular unless it says otherwise), the corner relief the rule's shape (a notch is a rectangular relief of
//!   the rule's size).
//! - A base flange is a Face of the sketch's profiles (material along the
//!   sketch normal, or against it with `flip`).
//! - The later formats' own bend radius, unfolding (a K-factor, a bend
//!   allowance or deduction), relief shape, setbacks and a contour's side
//!   are MitCad's (mitcad#7141); which end a setback is at, a flange whose
//!   outline is drawn in a sketch and corners closed by a flange or by a
//!   step of their own are in [`super::sheet_walls`] (mitcad#7335).
//! - An edge flange is a Flange on the boundary at each pick: its height
//!   is measured to the outer face from the virtual sharp (`outer`), the
//!   bend inside, at the edge (outside) or on the bend line (middle); it
//!   turns towards the side of the sheet the pick is on, the other way
//!   with `flip`. A hem is a Flange of 180 degrees over the face opposite
//!   the pick (over the picked one with `flip`), its length measured to the
//!   bend's outer face (`outer_tangent`), its inside radius half
//!   its gap (the space between its leg and the face it folds over; a hem
//!   without one takes its rule's `hem_gap`). Picked edges are found by
//!   their saved names where the import translates them (a base flange's
//!   rims, format 62), else at the pick.
//! - A fold is a Fold on the sketch line, or on a hidden sketch of the line
//!   between its two points (mitcad#7141), at the bend's centre, its
//!   start (`edge`), its end (`bend_end`, mitcad#7179) or at the outer
//!   mould line (`inside`: the folded leg's outer face lands on the line at
//!   90 degrees); the side that stays is the one the file saves,
//!   else its fixed point's. It rises from the sheet's surface, the face
//!   away from the base flange's sketch. A path flange whose path is
//!   the outside of the sheet is a Contour Flange on the edge.
//! - The corners the file closes by itself, at the bends of edge flanges,
//!   path flanges and hems, are in [`super::sheet_corners`].
//! - Unfold and refold are Unfold and Refold of every bend, the base panel
//!   staying.
//! - A contour flange is a Contour Flange of the sketch lines (mitcad#461),
//!   the material right of travel (left with `flip`), the width along the
//!   sketch normal (against it with `reverse`).
//! - A conversion is a Convert to Sheet Metal of the face and edges at its
//!   points, with rules of the thickness the file measures from the body
//!   (a plate's, a shell's walls') where it does. Recognize Sheet Metal
//!   of a plate from a picked face (format 62, as an older design's
//!   conversion of a plate opens) is the same conversion of the plate;
//!   other recognitions, a conversion of several faces, with engravings
//!   or the material outside, and a conversion of a whole body from its
//!   faces are placeholders.
//! - A perforation field is a Perforate of the newest sheet (or its body).

use mitcad_model::{BodyUid, ComponentUid, FeatureUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds as k;
use serde_json::{Value, json};

use super::later_formats as later;
use super::params::Reads;
use super::sheet_corners::HEMS_MEET;
use super::sheet_walls::{EdgePlace, EdgeWall, edges_meet, meeting_ends, setback_order};
use super::{Importer, MapResult, Mapped, NotMapped};

/// Halfway between two points.
fn middle(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| (a[i] + b[i]) / 2.0)
}

/// The line of a fold's hidden sketch, past the numbers of its two points.
const FOLD_LINE: &str = "c3";

/// Why a fold on a sheet that no base flange made is left out.
fn side_unknown() -> NotMapped {
    NotMapped::Unmapped(
        "its line or the side of it that stays is given from the sheet's surface, which the import knows only of a base flange's sheet"
            .to_owned(),
    )
}

/// A point on the side of a fold's line that stays, where the file saves
/// that side (`stays`): left or right of the line as drawn, seen from the
/// sheet's surface.
fn kept_side(
    fo: &k::SheetFold,
    a: [f64; 3],
    b: [f64; 3],
    surface: BaseSurface,
) -> Option<[f64; 3]> {
    use mitcad_import_base::geom::{add, cross, scale, sub, unit};
    let left = match fo.stays.as_deref()? {
        "left" => 1.0,
        "right" => -1.0,
        _ => return None,
    };
    let out = scale(surface.normal, if surface.flipped { -1.0 } else { 1.0 });
    let to_left = cross(out, unit(sub(b, a))?);
    Some(add(middle(a, b), scale(to_left, left)))
}

/// How the base panel of a base flange's sheet lies. MitCad's front is the
/// face its material grows from along the sketch's normal, its sides of a
/// line are seen against that normal, and a positive angle rises out of the
/// back. SolidCraft's surface of the sheet, which its sides are seen from and
/// its folds rise from, is the face away from the sketch: MitCad's back, and
/// the front of a flipped base.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BaseSurface {
    /// The base sketch's normal.
    normal: [f64; 3],
    flipped: bool,
}

/// A rule of the file: its expressions (SolidCraft's syntax).
pub(super) struct Rule {
    name: String,
    thickness: String,
    k_factor: String,
    bend_radius: String,
    relief_width: String,
    relief_depth: String,
    corner_relief: String,
    pub(super) corner_shape: String,
    bend_shape: String,
    /// How its bends unfold when not by the K-factor: MitCad's allowance
    /// type and its value's field, and the value.
    unfold: Option<(&'static str, &'static str, String)>,
    /// The space between a hem's leg and the face it folds over (format
    /// 62; older designs' values doubled as they open).
    hem_gap: String,
    /// The gap between the walls that meet at a corner.
    pub(super) gap: String,
    /// The unit its expressions were typed in (format 92).
    units: String,
}

impl<K: Kernel> Importer<'_, '_, K> {
    pub(super) fn sheet_feature(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        match f.kind.as_str() {
            "sheet_base" => self.sheet_base(f, component),
            "sheet_flange" => self.sheet_flange(f, component),
            "sheet_hem" => self.sheet_hem(f, component),
            "sheet_fold" => self.sheet_fold(f, component),
            "sheet_unfold" => self.sheet_unfold(f, component),
            "sheet_contour" => self.sheet_contour(f, component),
            "sheet_perforate" => self.sheet_perforate(f, component),
            "sheet_convert" => self.sheet_convert(f, component),
            // Format 62: Recognize Sheet Metal (an older design's
            // conversion of a plate opens as one), and a conversion of a
            // whole body from its faces.
            "sheet_recognize" => self.sheet_recognize(f, component),
            "sheet_surface_convert" => Err(NotMapped::Unmapped(
                "MitCad has no conversion of a whole body to sheet metal from its faces (every face a panel of the rule's thickness, no fixed face)".to_owned(),
            )),
            // Format 36: a chain of edge flanges along sketch lines drawn
            // across an edge.
            "sheet_path" => self.sheet_path(f, component),
            // The formats after 63 (mitcad#7141).
            "sheet_tab" => self.sheet_tab(f, component),
            "sheet_bead" => self.sheet_bead(f, component),
            "sheet_jog" => Err(NotMapped::Unmapped(
                "a jog: two bends a short wall apart in one step, which MitCad has no feature for"
                    .to_owned(),
            )),
            "sheet_corner_join" => self.sheet_corner_join(f, component),
            other => Err(NotMapped::Unmapped(format!(
                "`{other}` is not a sheet feature this import knows"
            ))),
        }
    }

    /// The rule a feature names ([`rule_of`]); the lengths put into its
    /// other expressions have their units.
    fn rule(&self, name: Option<&str>) -> Rule {
        let mut rule = rule_of(self.design, name);
        rule.thickness = self.params.rule_length(&rule.thickness, &rule.units);
        rule.hem_gap = self.params.rule_length(&rule.hem_gap, &rule.units);
        rule.gap = self.params.rule_length(&rule.gap, &rule.units);
        rule
    }

    /// The rule a sheet was made under, with the thickness a conversion
    /// measured on its body.
    pub(super) fn body_rule(&self, body: BodyUid) -> Rule {
        let name = self.sheet_body_rules.get(&body).cloned().flatten();
        let mut rule = self.rule(name.as_deref());
        if let Some(t) = self.sheet_thicknesses.get(&body) {
            rule.thickness = format!("{t} mm");
        }
        rule
    }

    /// An expression of a rule in MitCad's language: `Thickness` in it is
    /// the rule's thickness, its numbers without a unit are read in the
    /// unit the rule was typed in (mitcad#7173).
    pub(super) fn rule_expression(
        &mut self,
        rule: &Rule,
        e: &str,
        kind: Kind,
    ) -> Result<String, String> {
        let e = replace_word(e, "Thickness", &format!("({})", rule.thickness));
        self.params
            .expression(self.doc, &e, &Reads::Rule(rule.units.clone(), kind))
    }

    /// The `sheet_rules` feature of a rule and side, made the first time.
    fn sheet_rules(
        &mut self,
        name: Option<&str>,
        back: bool,
        component: ComponentUid,
    ) -> Result<FeatureUid, String> {
        self.sheet_rules_of(name, back, None, component)
    }

    /// [`Self::sheet_rules`], with the thickness a conversion measured in
    /// place of the rule's (`Thickness` in its other values is that one).
    fn sheet_rules_of(
        &mut self,
        name: Option<&str>,
        back: bool,
        thickness: Option<f64>,
        component: ComponentUid,
    ) -> Result<FeatureUid, String> {
        let mut rule = self.rule(name);
        if let Some(t) = thickness {
            rule.thickness = format!("{t} mm");
            rule.name = format!("{} ({t} mm)", rule.name);
        }
        let key = (rule.name.clone(), back);
        if let Some(uid) = self.sheet_rule_features.get(&key) {
            return Ok(*uid);
        }
        let length = Reads::Rule(rule.units.clone(), Kind::Length);
        let thickness = self.params.expression(self.doc, &rule.thickness, &length)?;
        let mut slot_of = |e: &str, kind: Kind| -> Result<String, String> {
            let e = self.rule_expression(&rule, e, kind)?;
            Ok(self.params.unnamed(self.doc, &e))
        };
        let allowance = match &rule.unfold {
            Some((kind, field, value)) => {
                json!({"type": kind, *field: slot_of(value, Kind::Length)?})
            }
            None => json!({"type": "k_factor", "k": slot_of(&rule.k_factor, Kind::Unitless)?}),
        };
        let mut slot = |e: &str| slot_of(e, Kind::Length);
        let kind = match rule.corner_shape.as_str() {
            "round" => "round",
            "tear" => "tear",
            _ => "rectangular",
        };
        let mut def = json!({"type": "sheet_rules",
            "bend_radius": slot(&rule.bend_radius)?,
            "allowance": allowance,
            "reference_side": if back { "back" } else { "front" },
            "bend_relief": {"type": bend_relief(&rule.bend_shape), "width": slot(&rule.relief_width)?, "depth": slot(&rule.relief_depth)?},
            "corner_relief": {"type": kind, "width": slot(&rule.corner_relief)?, "depth": slot(&rule.corner_relief)?},
            // The import replays the file's corners as they are built
            // (mitcad#2342): no automatic corner relief at flange corners.
            "flange_corner_relief": false});
        // Named like the others: the name MitCad gives a value without one
        // could be one of theirs.
        def["thickness"] = json!(self.params.unnamed(self.doc, &thickness));
        let name = format!("{}{}", rule.name, if back { " (back)" } else { "" });
        let uid = self.add(&def, Some(&name), component)?;
        self.sheet_rule_features.insert(key, uid);
        Ok(uid)
    }

    fn sheet_base(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let b: k::SheetBase = f.typed()?;
        let rules = self.sheet_rules(b.rule.as_deref(), b.flip, component)?;
        let profiles = self.profiles(b.sketch, &b.profiles)?;
        let def = json!({"type": "sheet_face", "rules": rules.to_string(), "profiles": profiles});
        let uid = self.add(&def, Some(&f.name), component)?;
        let normal = self.sketches.get(&b.sketch).map(|s| s.frame.normal());
        for body in self.doc.bodies().iter().filter(|x| x.uid.feature == uid) {
            self.sheet_bases.insert(body.uid, uid);
            self.sheet_body_rules.insert(body.uid, b.rule.clone());
            // (See [`BaseSurface`].)
            self.sheet_fronts.insert(body.uid, b.flip);
            if let Some(normal) = normal {
                let flipped = b.flip;
                self.sheet_surfaces
                    .insert(body.uid, BaseSurface { normal, flipped });
            }
        }
        Ok(Mapped::parametric())
    }

    /// A contour flange: the chain of sketch lines in the file's order, the
    /// material right of travel (left with `flip`), the width along the
    /// sketch's normal (against it with `reverse`).
    fn sheet_contour(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let c: k::SheetContour = f.typed()?;
        let rules = self.sheet_rules(c.rule.as_deref(), false, component)?;
        let s = self
            .sketches
            .get(&c.sketch)
            .cloned()
            .ok_or("the sketch did not come in")?;
        let curves = c
            .curves
            .iter()
            .map(|id| s.curve(id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut def = json!({"type": "sheet_contour", "rules": rules.to_string(),
            "sketch": s.uid.to_string(), "curves": curves});
        // To both sides of the sketch plane, the distance each (format 66).
        def["width"] = if c.symmetric {
            def["symmetric"] = json!(true);
            json!(self.slot_of(f, "/distance", |n| format!("2 * {n}"))?)
        } else {
            json!(self.slot(f, "/distance")?)
        };
        // Where the profile lies across the thickness (format 66): on the
        // face the material grows from, in the middle, or on the other face.
        let left = c.flip != (c.orientation.as_deref() == Some("side2"));
        if c.orientation.as_deref() == Some("center") {
            def["side"] = json!("center");
        } else if left {
            def["side"] = json!("left");
        }
        if c.radius.is_some() {
            def["radius"] = json!(self.slot(f, "/radius")?);
        }
        if c.reverse {
            def["reverse"] = json!(true);
        }
        let uid = self.add(&def, Some(&f.name), component)?;
        // The file's surface is the face its material lies right of (left
        // of with `flip`), whichever face the lines are drawn on; MitCad's
        // front is the face they are drawn on, `side2`'s the other one, and
        // of centered lines the face on their left.
        let front = match c.orientation.as_deref() {
            Some("center") => !c.flip,
            Some("side2") => false,
            _ => true,
        };
        for body in self.doc.bodies().iter().filter(|x| x.uid.feature == uid) {
            self.sheet_bases.insert(body.uid, uid);
            self.sheet_body_rules.insert(body.uid, c.rule.clone());
            self.sheet_fronts.insert(body.uid, front);
        }
        Ok(Mapped::parametric())
    }

    /// A perforation field: its holes cut through the sheet, laid out on
    /// the developed sheet with the first panel fixed. Without a body it
    /// goes on the newest sheet, as in the file's own evaluation.
    fn sheet_perforate(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let p: k::SheetPerforate = f.typed()?;
        let body = match p.body.as_deref() {
            Some(name) => self.body(name)?,
            None => self
                .component_bodies(component)
                .into_iter()
                .filter_map(|b| self.sheet_bases.get(&b).map(|base| (*base, b)))
                .max()
                .map(|(_, b)| b)
                .ok_or("no sheet metal body")?,
        };
        let pattern = match p.pattern.as_deref() {
            None | Some("staggered") => "staggered",
            Some("square") => "square",
            Some(other) => {
                return Err(NotMapped::Failed(format!("perforation pattern `{other}`")));
            }
        };
        let mut def = json!({"type": "sheet_perforate", "body": body.to_string(),
            "diameter": self.slot(f, "/diameter")?, "pitch": self.slot(f, "/pitch")?,
            "pattern": pattern});
        if p.margin.is_some() {
            def["margin"] = json!(self.slot(f, "/margin")?);
        }
        if let Some(sketch) = p.sketch {
            let selection = p.profiles.as_ref().unwrap_or(&k::ProfileSel::All);
            def["outline"] = json!({"profiles": self.profiles(sketch, selection)?});
        } else if p.profiles.is_some() {
            return Err("a perforation outline's profiles require a sketch".into());
        }
        let anchor = if p.sketch.is_some() {
            "the outline in the developed sheet"
        } else {
            "the developed sheet"
        };
        self.add(&def, Some(&f.name), component)?;
        // Holes shown in the flat pattern only until format 75, whose own
        // choice is to cut them through the model.
        let cut = if later::text(f, "/cut") == Some("model") {
            ""
        } else {
            "the holes are cut through the sheet; "
        };
        Ok(Mapped::partial(vec![format!(
            "{cut}the grid starts at the corner of {anchor} in its first panel's axes"
        )]))
    }

    /// A conversion to sheet metal: the face at the fixed point, the edges
    /// at the bend points. The file's conversion measures its thickness: a
    /// plate's is its volume over the face's area, a shell's (the nearest
    /// parallel face behind the fixed face, no further than a quarter of
    /// the face's size) its wall's; any other body takes the rule's. The
    /// rules are made with that thickness.
    fn sheet_convert(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let c: k::SheetConvert = f.typed()?;
        // What format 62 adds to a conversion of picked faces: MitCad's
        // converts the body from one face, the material behind it.
        if !c.faces.is_empty() {
            return Err(NotMapped::Unmapped(
                "it converts several picked faces, where MitCad's Convert to Sheet Metal starts from one face"
                    .to_owned(),
            ));
        }
        if !c.engrave.is_empty() {
            return Err(NotMapped::Unmapped(
                "it keeps faces of recesses as engravings of the panels round them, which MitCad's Convert to Sheet Metal does not take"
                    .to_owned(),
            ));
        }
        if !matches!(c.direction.as_str(), "" | "inside") {
            return Err(NotMapped::Unmapped(format!(
                "its material lies `{}` the faces, where MitCad's Convert to Sheet Metal keeps it behind the face",
                c.direction
            )));
        }
        self.convert_from_face(f, component, &c.body, c.face, &c.bends, c.rule.as_deref())
            .map(|notes| {
                if notes.is_empty() {
                    Mapped::parametric()
                } else {
                    Mapped::partial(notes)
                }
            })
    }

    /// Recognize Sheet Metal (format 62), as an older design's conversion
    /// of a plate opens: the plate from the face it picked is MitCad's
    /// conversion of a plate. A recognition of the body's largest face,
    /// with faces left out or with bend edges has no MitCad counterpart.
    fn sheet_recognize(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let r: k::SheetRecognize = f.typed()?;
        let Some(face) = r.face else {
            return Err(NotMapped::Unmapped(
                "it recognizes sheet metal from the body's largest face, where MitCad's Convert to Sheet Metal needs a picked face"
                    .to_owned(),
            ));
        };
        if !r.skip.is_empty() || !r.bends.is_empty() {
            return Err(NotMapped::Unmapped(
                "it recognizes a body of bent walls as sheet metal (faces left out, bends where cylinders join them), which MitCad has no feature for"
                    .to_owned(),
            ));
        }
        let mut notes =
            self.convert_from_face(f, component, &r.body, face, &[], r.rule.as_deref())?;
        notes.push(
            "a plate read as one sheet from the picked face (SolidCraft from 0.45.0 makes it the rule's thickness, and says so where the plate's differs)"
                .to_owned(),
        );
        Ok(Mapped::partial(notes))
    }

    /// A MitCad Convert to Sheet Metal of `body_name` from the face at
    /// `face_at`, bent at the edges at `bend_points`: the notes it gives.
    fn convert_from_face(
        &mut self,
        f: &Feature,
        component: ComponentUid,
        body_name: &str,
        face_at: [f64; 3],
        bend_points: &[[f64; 3]],
        rule: Option<&str>,
    ) -> Result<Vec<String>, NotMapped> {
        let body = self.body(body_name)?;
        let (on, face) = self.face_at(component, Some(body_name), face_at)?;
        if on != body {
            return Err(NotMapped::Failed(
                "the fixed face is on another body".to_owned(),
            ));
        }
        let mut bends = Vec::new();
        for p in bend_points {
            let (on, edge) = self.edge_at(component, Some(body_name), *p)?;
            if on != body {
                return Err(NotMapped::Failed(format!(
                    "the bend edge at {p:?} is on another body"
                )));
            }
            bends.push(edge);
        }
        let thickness = self.convert_thickness(body, &face, bend_points.is_empty())?;
        let rules = self.sheet_rules_of(rule, false, thickness, component)?;
        let def = json!({"type": "sheet_convert", "rules": rules.to_string(),
            "body": body.to_string(), "face": face, "bends": bends});
        let uid = self.add(&def, Some(&f.name), component)?;
        self.sheet_bases.insert(body, uid);
        self.sheet_body_rules.insert(body, rule.map(str::to_owned));
        // Both take the picked face, the material behind it.
        self.sheet_fronts.insert(body, true);
        if let Some(t) = thickness {
            self.sheet_thicknesses.insert(body, t);
        }
        let mut notes = Vec::new();
        if let Some(t) = thickness {
            notes.push(format!("the sheet is {t} mm thick, as the body"));
        }
        Ok(notes)
    }

    /// The thickness a conversion takes from the body (see
    /// [`Self::sheet_convert`]), or `None` for the rule's.
    fn convert_thickness(
        &self,
        body: BodyUid,
        face: &str,
        plate: bool,
    ) -> Result<Option<f64>, String> {
        let kernel = self.doc.kernel();
        let shape = self.doc.body_shape(body).ok_or("the body is gone")?;
        let area = kernel
            .faces(shape)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|info| info.names.iter().any(|n| n == face))
            .map(|info| info.area)
            .ok_or_else(|| format!("the body has no face {face}"))?;
        if area.is_nan() || area <= 0.0 {
            return Err(format!("face {face} has no area"));
        }
        let round = |t: f64| (t * 1e9).round() / 1e9;
        if plate {
            let volume = kernel
                .mass_properties(shape)
                .map_err(|e| e.to_string())?
                .volume;
            return Ok(Some(round(volume / area)));
        }
        let Ok(mitcad_model::topo::TopoName::Face(name)) = face.parse() else {
            return Err(format!("{face} is not a face name"));
        };
        let mitcad_model::datum::SurfaceGeometry::Plane { origin, normal } = kernel
            .face_geometry(shape, &name)
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let behind = kernel
            .face_geometries(shape)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|(_, s)| match s {
                mitcad_model::datum::SurfaceGeometry::Plane {
                    origin: o,
                    normal: n,
                } if mitcad_import_base::geom::dot(n, normal) < -1.0 + 1e-9 => Some(
                    mitcad_import_base::geom::dot(mitcad_import_base::geom::sub(origin, o), normal),
                ),
                _ => None,
            })
            .filter(|d| *d > 1e-9)
            .fold(f64::INFINITY, f64::min);
        Ok((behind.is_finite() && behind * behind * 16.0 <= area).then(|| round(behind)))
    }

    /// The sheet a feature works on: its body, else the component's only
    /// sheet.
    fn sheet_body(&self, body: Option<&str>, component: ComponentUid) -> Result<BodyUid, String> {
        if let Some(name) = body {
            return self.body(name);
        }
        let sheets: Vec<BodyUid> = self
            .component_bodies(component)
            .into_iter()
            .filter(|b| self.sheet_bases.contains_key(b))
            .collect();
        match sheets.as_slice() {
            [one] => Ok(*one),
            [] => Err("no sheet metal body".to_owned()),
            _ => Err("several sheet metal bodies: the feature names none".to_owned()),
        }
    }

    /// The boundary of the sheet at an edge pick (and its saved name, the
    /// model's since format 62, where the import translates it), whether
    /// the pick is on the sheet's back surface, and the ends of a straight
    /// edge.
    fn edge_place(
        &self,
        body: BodyUid,
        pick: [f64; 3],
        name: Option<&str>,
        component: ComponentUid,
    ) -> Result<EdgePlace, String> {
        let (on, edge) = self.edge_named(component, None, pick, name)?;
        if on != body {
            return Err("the edge is on another body".to_owned());
        }
        // (mitcad#778: asked of the model, without the api.)
        let answer = self
            .doc
            .sheet_reference_json(body, None, Some(edge.as_str()), Some(pick))?;
        let boundary = answer
            .get("boundary")
            .cloned()
            .ok_or_else(|| format!("the edge at {pick:?} is no boundary of a panel"))?;
        let end = |which: &str| -> Option<[f64; 3]> {
            serde_json::from_value(answer.get("axial")?.get(which)?.clone()).ok()
        };
        Ok(EdgePlace {
            boundary,
            back: edge.contains("sheet_back"),
            ends: end("start").zip(end("end")),
        })
    }

    fn sheet_flange(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let mapped = self.edge_flanges(f, component);
        if mapped.is_err() {
            // Its walls are taken back with it.
            self.sheet_walls.remove(&f.id);
        }
        mapped
    }

    /// A MitCad flange on each edge of an edge flange, and a Corner Seam at
    /// each corner it closes, its own way or as the file closes the others
    /// ([`super::sheet_corners`]).
    fn edge_flanges(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let fl: k::SheetFlange = f.typed()?;
        // An edge split into stretches, each with a bend of its own (format
        // 52).
        if fl.edges.iter().any(|e| !e.segments.is_empty()) {
            return Err(NotMapped::Unmapped(
                "an edge of it is split into stretches with bends of their own, which MitCad's flange does not take"
                    .to_owned(),
            ));
        }
        // Its outline drawn in a sketch (format 83), which gives the flange
        // its height and its ends.
        let set_back = fl.start_setback.is_some() || fl.end_setback.is_some();
        if fl.profile.is_some()
            && (fl.edges.len() != 1
                || fl.height_from.is_some()
                || !fl.corners.is_empty()
                || set_back)
        {
            return Err(
                "its outline is drawn in a sketch, and SolidCraft then refuses several edges, a height datum, corners and setbacks"
                    .into(),
            );
        }
        if later::has(f, "/offset") {
            return Err(NotMapped::Unmapped(
                "its bends are moved out from where its position puts them, which MitCad's flange does not take"
                    .to_owned(),
            ));
        }
        let mut notes = Vec::new();
        let body = self.sheet_body(fl.body.as_deref(), component)?;
        // How far its ends stop short (format 76): the file counts the start
        // and the end along the edge with the sheet on the left, seen from
        // its surface, MitCad seen from the sheet's front.
        let order = setback_order(
            self.sheet_fronts.get(&body).copied(),
            fl.start_setback == fl.end_setback,
        )?;
        let position = match fl.position.as_str() {
            "outside" => "edge",
            "middle" | "mid" => {
                notes.push(
                    "a bend in the middle is on the bend line (half the allowance)".to_owned(),
                );
                "bend_line"
            }
            // Format 37: the inner virtual sharp on the edge (the flange's
            // inside flush with the edge's face at 90 degrees), and the
            // bend's outside touching the edge's face.
            "material_outside" => "outside",
            "tangent" => "side_tangent",
            "inside" => "inside",
            other => {
                return Err(NotMapped::Unmapped(format!(
                    "a flange at `{other}` is not one of MitCad's positions"
                )));
            }
        };
        // Where the heights are measured from (format 37): the outer
        // virtual sharp (none) or the inner one, or the line touching the
        // bend's outside, which up to 90 degrees is the outer virtual sharp
        // (each flange's own angle says, below).
        let length_mode = match fl.height_from.as_deref() {
            None | Some("outer") => "outer",
            Some("inner") => "inner",
            Some("tangent") => "tangent",
            Some(other) => {
                return Err(NotMapped::Unmapped(format!(
                    "its heights are measured from `{other}`, which MitCad's flange lengths do not take"
                )));
            }
        };
        if fl.corner_relief_shape.is_some() || fl.corner_relief.is_some() {
            notes.push("the corner relief is the rule's".to_owned());
        }
        let several = fl.edges.len() > 1;
        // Its edges on the sheet as it is before any of the flanges: where
        // two of them meet, neither stops short.
        let mut before = Vec::new();
        if several {
            for (i, e) in fl.edges.iter().enumerate() {
                let name = f.edge_names.get(i).map(String::as_str);
                before.push(self.edge_place(body, e.point, name, component)?);
            }
        }
        let met: Vec<[bool; 2]> = (0..fl.edges.len())
            .map(|i| meeting_ends(&before, i))
            .collect();
        let meet: Vec<[usize; 2]> = (0..before.len())
            .flat_map(|j| (0..j).map(move |i| [i, j]))
            .filter(|[i, j]| edges_meet(&before[*i], &before[*j]))
            .collect();
        for (i, e) in fl.edges.iter().enumerate() {
            let name = f.edge_names.get(i).map(String::as_str);
            let place = self.edge_place(body, e.point, name, component)?;
            let (boundary, back) = (place.boundary.clone(), place.back);
            let angle_ptr = if e.angle.is_some() {
                format!("/edges/{i}/angle")
            } else {
                "/angle".to_owned()
            };
            let height_ptr = if e.height.is_some() {
                format!("/edges/{i}/height")
            } else {
                "/height".to_owned()
            };
            let up = back ^ fl.flip;
            // How far its ends stop short, in the order of MitCad's offsets.
            let mut stops = [0.0; 2];
            // The wall's outline, drawn on the wall (before the flange's own
            // values, some of which the plain flange measured for it has).
            let outline = match fl.profile {
                Some(sketch) => {
                    let angle = self.value_at(f, &angle_ptr, Kind::Angle)?;
                    let mut plain = json!({"type": "sheet_flange", "body": body.to_string(),
                        "boundary": boundary, "angle": if up { angle } else { -angle },
                        "position": position});
                    if fl.radius.is_some() {
                        plain["radius"] = json!(self.value_at(f, "/radius", Kind::Length)?);
                    }
                    if fl.k_factor.is_some() {
                        let k = self.value_at(f, "/k_factor", Kind::Unitless)?;
                        plain["allowance"] = json!({"type": "k_factor", "k": k});
                    } else if fl.bend_allowance.is_some() {
                        let own = self.value_at(f, "/bend_allowance", Kind::Length)?;
                        plain["allowance"] = json!({"type": "bend_allowance",
                            "allowance": own * std::f64::consts::FRAC_PI_2 / angle});
                    }
                    let (outline, ends) =
                        self.flange_outline(sketch, &plain, &place, body, component)?;
                    stops = ends;
                    Some(outline)
                }
                None => None,
            };
            let length_mode = if length_mode == "tangent" {
                let turn = self.value_at(f, &angle_ptr, Kind::Angle)?;
                if self.follows_a_parameter(f, &angle_ptr) {
                    notes.push(
                        "its height is measured as its angle is now (up to 90 degrees from the outer sharp, past it from the bend's outside)"
                            .to_owned(),
                    );
                }
                if turn > std::f64::consts::FRAC_PI_2 + 1e-9 {
                    "outer_tangent"
                } else {
                    "outer"
                }
            } else {
                length_mode
            };
            // Its own unfolding (format 91): a K-factor, or the flat length
            // of the bend at its own angle, where MitCad's is measured at 90
            // degrees and goes in proportion.
            let allowance = if fl.k_factor.is_some() {
                Some(json!({"type": "k_factor", "k": self.slot(f, "/k_factor")?}))
            } else if fl.bend_allowance.is_some() {
                let own = self.term(f, "/bend_allowance")?;
                let turn = self.term(f, &angle_ptr)?;
                let value = format!("{own} * 90 deg / {turn}");
                let value = self.params.unnamed(self.doc, &value);
                Some(json!({"type": "bend_allowance", "allowance": value}))
            } else {
                None
            };
            // Its own bend relief (format 72), of the rule's size.
            let relief = match fl.bend_relief_shape.as_deref() {
                Some(shape) => {
                    let rule = self.sheet_body_rules.get(&body).cloned().flatten();
                    let rule = self.rule(rule.as_deref());
                    let mut size = |e: &str| -> Result<String, String> {
                        let e = self.rule_expression(&rule, e, Kind::Length)?;
                        Ok(self.params.unnamed(self.doc, &e))
                    };
                    Some(json!({"type": bend_relief(shape),
                        "width": size(&rule.relief_width)?, "depth": size(&rule.relief_depth)?}))
                }
                None => None,
            };
            let angle = if up {
                self.slot(f, &angle_ptr)?
            } else {
                self.slot_of(f, &angle_ptr, |n| format!("-{n}"))?
            };
            let mut def = json!({"type": "sheet_flange", "body": body.to_string(), "boundary": boundary,
                "angle": angle, "length": {"mode": length_mode, "value": self.slot(f, &height_ptr)?},
                "position": position});
            if fl.radius.is_some() {
                def["radius"] = json!(self.slot(f, "/radius")?);
            }
            // Its set-backs in the order of MitCad's offsets, none where the
            // edge meets another of the feature's.
            if set_back {
                let given = [
                    ("/start_setback", fl.start_setback.is_some()),
                    ("/end_setback", fl.end_setback.is_some()),
                ];
                let mut offsets = Vec::new();
                for (end, which) in order.into_iter().enumerate() {
                    let (pointer, there) = given[which];
                    offsets.push(if there && !met[i][end] {
                        stops[end] = self.value_at(f, pointer, Kind::Length)?;
                        self.slot(f, pointer)?
                    } else {
                        self.params.unnamed(self.doc, "0 mm")
                    });
                }
                def["offsets"] = json!({"start": offsets[0], "end": offsets[1]});
            }
            if let Some(sketch) = outline {
                def["profile"] = json!(sketch.to_string());
            }
            if let Some(allowance) = allowance {
                def["allowance"] = allowance;
            }
            if let Some(relief) = relief {
                def["relief"] = relief;
            }
            let name = if several {
                format!("{} ({})", f.name, i + 1)
            } else {
                f.name.clone()
            };
            let flange = self.add(&def, Some(&name), component)?;
            self.sheet_walls.entry(f.id).or_default().push(EdgeWall {
                flange,
                body,
                place,
                name: f.edge_names.get(i).filter(|n| !n.is_empty()).cloned(),
                set_back: stops,
                relief: fl.corner_relief_shape.clone(),
            });
        }
        // Its corners once every wall stands, as in the file: first the ones
        // it closes its own way, then the others.
        for (i, corner) in fl.corners.iter().enumerate() {
            let name = format!("{} (corner {})", f.name, i + 1);
            let at = format!("/corners/{i}");
            for note in self.corner_seam(f, component, corner, &at, &name)? {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
        let walls = self.sheet_walls.get(&f.id).into_iter().flatten();
        let made: Vec<FeatureUid> = walls.map(|w| w.flange).collect();
        for note in self.close_corners(f, body, &made, &meet, fl.corners.len(), component) {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        Ok(Mapped::partial(notes))
    }

    fn sheet_hem(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let h: k::SheetHem = f.typed()?;
        let body = self.sheet_body(h.body.as_deref(), component)?;
        // The gap is the space between the hem's leg and the face it folds
        // over, so the bend's inside radius is half of it (format 62; the
        // upgrade doubles an older design's gaps, the inside radius
        // itself before); a hem without a gap of its own takes its rule's
        // `hem_gap`.
        let mut notes = vec![
            "a hem is a 180 degree flange whose inside radius is half the hem's gap".to_owned(),
        ];
        let rule_radius = match h.gap {
            Some(_) => None,
            None => {
                let rule_name = self.sheet_body_rules.get(&body).cloned().flatten();
                let rule = self.rule(rule_name.as_deref());
                // (`Thickness` is in its text already.)
                let length = Reads::Rule(rule.units.clone(), Kind::Length);
                let half = self
                    .params
                    .expression(self.doc, &hem_radius(None, &rule), &length)?;
                notes.push(format!(
                    "the gap is the rule's ({}: `{}`)",
                    rule.name, rule.hem_gap
                ));
                Some(half)
            }
        };
        let mut made = Vec::new();
        for (i, p) in h.edges.iter().enumerate() {
            let place =
                self.edge_place(body, *p, f.edge_names.get(i).map(String::as_str), component)?;
            let (boundary, back) = (&place.boundary, place.back);
            // A hem folds back over the face opposite the picked one, over
            // the picked one with `flip` (a flange turns towards its pick),
            // and its length runs to the outer face of its bend, R + T past
            // the leg's end at the bend (mitcad#7172).
            let up = back == h.flip;
            let angle = if up { "180 deg" } else { "-180 deg" };
            let angle = self.params.unnamed(self.doc, angle);
            let radius = match &rule_radius {
                Some(half) => self.params.unnamed(self.doc, half),
                None => self.slot_of(f, "/gap", |n| format!("{n} / 2"))?,
            };
            let mut def = json!({"type": "sheet_flange", "body": body.to_string(), "boundary": boundary,
                "angle": angle, "length": {"mode": "outer_tangent", "value": self.slot(f, "/length")?},
                "position": "edge", "radius": radius});
            // Where the file miters it with a hem before it, MitCad's flange
            // miters the two with the rule's gap (mitcad#7348).
            let meets = self
                .hem_radius_now(f, h.gap.is_some(), body)
                .is_ok_and(|now| self.hems_meet(body, &place, up, now));
            if meets {
                let rule = self.body_rule(body);
                let gap = self.rule_expression(&rule, &rule.gap, Kind::Length)?;
                def["corner_gap"] = json!(self.params.unnamed(self.doc, &gap));
            }
            let name = if h.edges.len() > 1 {
                format!("{} ({})", f.name, i + 1)
            } else {
                f.name.clone()
            };
            match self.add(&def, Some(&name), component) {
                Ok(hem) => made.push(hem),
                // Where MitCad does not miter two hems the file does, their
                // legs lie on each other, which it refuses.
                Err(_) if meets => return Err(NotMapped::Unmapped(HEMS_MEET.to_owned())),
                Err(why) => return Err(why.into()),
            }
        }
        for note in self.close_corners(f, body, &made, &[], 0, component) {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        Ok(Mapped::partial(notes))
    }

    /// A hem's inside radius now (mm): half its own gap, else its rule's.
    fn hem_radius_now(&mut self, f: &Feature, own_gap: bool, body: BodyUid) -> Result<f64, String> {
        if own_gap {
            return Ok(self.value_at(f, "/gap", Kind::Length)? / 2.0);
        }
        let rule_name = self.sheet_body_rules.get(&body).cloned().flatten();
        let rule = self.rule(rule_name.as_deref());
        let reads = Reads::Rule(rule.units.clone(), Kind::Length);
        self.params
            .value_in(self.doc, &hem_radius(None, &rule), Kind::Length, &reads)
    }

    fn sheet_fold(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let fo: k::SheetFold = f.typed()?;
        let mut notes = Vec::new();
        let body = self.sheet_body(fo.body.as_deref(), component)?;
        let base = *self
            .sheet_bases
            .get(&body)
            .ok_or("the body is no sheet of a base flange")?;
        let surface = self.sheet_surfaces.get(&body).copied();
        // The line: a sketch's, or two points on the sheet (a hidden sketch
        // of the line between them, mitcad#7141).
        let (sketch_uid, line, pa, pb, n) = match (fo.sketch, fo.curve.as_ref()) {
            (Some(sketch), Some(curve)) => {
                let s = self
                    .sketches
                    .get(&sketch)
                    .cloned()
                    .ok_or("the sketch did not come in")?;
                let line = s.curve(curve)?;
                let i = s.sketch.curve_index(curve).ok_or("no fold line")?;
                let mitcad_solidcraft::sketch::CurveKind::Line { a, b } = s.sketch.curves[i].kind
                else {
                    return Err(NotMapped::Failed(format!("{curve} is not a line")));
                };
                (
                    s.uid,
                    line,
                    s.frame.point(s.sketch.points[a].pos),
                    s.frame.point(s.sketch.points[b].pos),
                    s.frame.normal(),
                )
            }
            _ => {
                let normal = surface.ok_or_else(side_unknown)?.normal;
                let uid = self.fold_line(&fo, normal, component)?;
                (uid, FOLD_LINE.to_owned(), fo.a, fo.b, normal)
            }
        };
        // MitCad sees the line's sides against the panel's normal, whichever
        // way the line's own sketch looks.
        let n = surface.map_or(n, |s| s.normal);
        // The side that stays: the one the file saves since format 97, else
        // its fixed point's (which gave the saved one), else the larger side
        // (the side of the body's centre).
        let kept = surface.and_then(|s| kept_side(&fo, pa, pb, s));
        if fo.stays.is_some() && kept.is_none() && fo.fixed.is_none() {
            return Err(side_unknown());
        }
        let fixed = match kept.or(fo.fixed) {
            Some(p) => p,
            None => {
                let shape = self.doc.body_shape(body).ok_or("the body is gone")?;
                let bbox = self
                    .doc
                    .kernel()
                    .bounding_box(shape)
                    .ok()
                    .flatten()
                    .ok_or("the body has no box")?;
                notes.push("the side that stays is the side of the body's center".to_owned());
                std::array::from_fn(|k| (bbox.min[k] + bbox.max[k]) / 2.0)
            }
        };
        let d = mitcad_import_base::geom::sub(pb, pa);
        let side = mitcad_import_base::geom::dot(
            mitcad_import_base::geom::cross(d, mitcad_import_base::geom::sub(fixed, pa)),
            n,
        );
        let stationary = if side >= 0.0 { "left" } else { "right" };
        let position = match fo.position.as_str() {
            "centerline" | "centre" | "center" => "bend_line",
            // The line is the outer mould line: the bend starts
            // (R + T) tan(angle / 2) before it, the setback of MitCad's
            // `inside` (`outside` has the inner one, R tan(angle / 2);
            // mitcad#7172).
            "mould" | "mold" => "inside",
            // The bend starts at the line.
            "start" => "edge",
            // The bend ends at the line: it starts its whole allowance
            // before it (mitcad#7179).
            "end" => "bend_end",
            other => {
                notes.push(format!("a fold at `{other}` is on the bend line"));
                "bend_line"
            }
        };
        // It rises from the sheet's surface: out of MitCad's back, or the
        // front of a flipped base.
        let angle = if fo.flip != surface.is_some_and(|s| s.flipped) {
            self.slot_of(f, "/angle", |n| format!("-{n}"))?
        } else {
            self.slot(f, "/angle")?
        };
        let mut def = json!({"type": "sheet_fold", "body": body.to_string(),
            "panel": {"feature": base.to_string(), "slot": 0},
            "line": {"sketch": sketch_uid.to_string(), "curve": line},
            "stationary_side": stationary, "angle": angle, "position": position});
        if fo.radius.is_some() {
            def["radius"] = json!(self.slot(f, "/radius")?);
        }
        self.add(&def, Some(&f.name), component)?;
        Ok(Mapped::partial(notes))
    }

    /// The hidden sketch of a fold's line between two points on a panel of
    /// that normal, on a hidden plane through them.
    fn fold_line(
        &mut self,
        fo: &k::SheetFold,
        normal: [f64; 3],
        component: ComponentUid,
    ) -> Result<FeatureUid, String> {
        use mitcad_import_base::geom::{cross, distance, sub, unit};
        let along = unit(sub(fo.b, fo.a)).ok_or("the two points of its line are one")?;
        let across = unit(cross(normal, along)).ok_or("its line does not lie on the sheet")?;
        let plane = self.add_helper(
            &json!({"type": "construction_plane", "definition": {"type": "fixed",
                "origin": fo.a, "x_axis": along, "y_axis": across}}),
            component,
        )?;
        self.add_helper(
            &json!({"type": "sketch", "plane": plane.to_string(),
                "entities": [
                    {"id": "p1", "type": "point", "at": [0.0, 0.0], "fixed": true},
                    {"id": "p2", "type": "point", "at": [distance(fo.a, fo.b), 0.0],
                     "fixed": true},
                    {"id": FOLD_LINE, "type": "line", "start": "p1", "end": "p2"}],
                "constraints": [], "dimensions": []}),
            component,
        )
    }

    /// A path flange: edge flanges along a chain of sketch lines drawn
    /// across a free edge, each line one flange as long as the line and each
    /// corner one bend. The lengths and the turns are the flanges' heights
    /// and angles at their outer sharps, so a chain that starts at the
    /// sheet's outer face and keeps turning one way is the outside of the
    /// sheet: MitCad's Contour Flange along the edge.
    fn sheet_path(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        use mitcad_import_base::geom::{cross, distance, dot, sub, unit};
        use mitcad_solidcraft::sketch::CurveKind;
        let p: k::SheetPath = f.typed()?;
        let body = self.sheet_body(p.body.as_deref(), component)?;
        let made = self
            .sketches
            .get(&p.sketch)
            .cloned()
            .ok_or("the sketch did not come in")?;
        let mut lines = Vec::new();
        let mut curves = Vec::new();
        for id in &p.curves {
            let i = made.sketch.curve_index(id).ok_or("no such line")?;
            let CurveKind::Line { a, b } = made.sketch.curves[i].kind else {
                return Err("its path runs along something else than a line".into());
            };
            let end = |i: usize| made.frame.point(made.sketch.points[i].pos);
            lines.push((end(a), end(b)));
            curves.push(made.curve(id)?);
        }
        let name = f.edge_names.first().map(String::as_str);
        let (_, edge) = self.edge_named(component, None, p.edge, name)?;
        let near = |q: [f64; 3]| self.edge_foot(body, &edge, q);
        // The chain in order, from its end at the edge.
        let mut chain: Vec<[f64; 3]> = Vec::new();
        let ends: Vec<[f64; 3]> = lines.iter().flat_map(|(a, b)| [*a, *b]).collect();
        let free = |q: &[f64; 3]| ends.iter().filter(|e| distance(**e, *q) < 1e-6).count() == 1;
        let start = ends
            .iter()
            .copied()
            .filter(free)
            .min_by(|a, b| near(*a).total_cmp(&near(*b)))
            .ok_or("its path is no open chain")?;
        chain.push(start);
        while !lines.is_empty() {
            let at = chain[chain.len() - 1];
            let next = lines
                .iter()
                .position(|(a, b)| distance(*a, at) < 1e-6 || distance(*b, at) < 1e-6)
                .ok_or("its path is no open chain")?;
            let (a, b) = lines.swap_remove(next);
            chain.push(if distance(a, at) < 1e-6 { b } else { a });
        }
        // The face it starts on, and which way it turns there.
        let (edge_there, back) = {
            let (on, edge) = self.edge_named(component, None, start, None)?;
            if on != body {
                return Err("its path does not start at the sheet".into());
            }
            let back = edge.contains("sheet_back");
            (edge, back)
        };
        let names: Vec<String> = edge_there
            .parse::<mitcad_model::EdgeName>()
            .map_err(|_| "its path does not start at an edge of the sheet")?
            .faces()
            .iter()
            .map(ToString::to_string)
            .collect();
        let (broad, side): (Vec<String>, Vec<String>) = names
            .into_iter()
            .partition(|n| n.contains(if back { "sheet_back" } else { "sheet_front" }));
        let flat = "its path does not start at a flat panel of the sheet";
        let normal = broad
            .iter()
            .find_map(|n| self.planar_normal(body, n))
            .ok_or(flat)?;
        // The panel's wall there looks out of it.
        let wall = side
            .iter()
            .find_map(|n| self.planar_normal(body, n))
            .ok_or(flat)?;
        let on_the_edge = self.edge_foot(body, &edge_there, start) < 1e-4;
        let directions: Vec<[f64; 3]> = chain
            .windows(2)
            .filter_map(|w| unit(sub(w[1], w[0])))
            .collect();
        let across = unit(cross(made.frame.x, made.frame.y)).unwrap_or(normal);
        let mut turns = directions
            .windows(2)
            .map(|w| dot(cross(w[0], w[1]), across))
            .filter(|t| t.abs() > 1e-9);
        // Out of the panel, past the edge: square to the normal in the plane
        // of the path, the way the first line does not turn back over it.
        let first = directions[0];
        let into = dot(first, normal);
        let mut out = cross(normal, across);
        if dot(out, wall) < 0.0 {
            out = out.map(|c| -c);
        }
        let turn = dot(cross(out, first), across);
        if !on_the_edge || into > 1e-9 || !turns.all(|t| t * turn > 0.0) {
            return Err(NotMapped::Unmapped(
                "its path does not start on the outside of its first bend or turns both ways: the file takes only its lengths and turns, each from the outside of its own bend, where MitCad's Contour Flange takes the path as one face of the sheet"
                    .to_owned(),
            ));
        }
        let place = self.edge_place(body, p.edge, name, component)?;
        let mut def = json!({"type": "sheet_contour_flange", "body": body.to_string(),
            "boundary": place.boundary, "sketch": made.uid.to_string(), "curves": curves});
        if p.radius.is_some() {
            def["radius"] = json!(self.slot(f, "/radius")?);
        }
        let flange = self.add(&def, Some(&f.name), component)?;
        // One line is the edge flange of its angle and length, whose corners
        // a Corner Seam closes.
        if curves.len() == 1 {
            let wall = EdgeWall {
                flange,
                body,
                place,
                name: f.edge_names.first().filter(|n| !n.is_empty()).cloned(),
                set_back: [0.0; 2],
                relief: None,
            };
            self.sheet_walls.insert(f.id, vec![wall]);
        }
        let mut notes = Vec::new();
        for note in self.close_corners(f, body, &[flange], &[], 0, component) {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        Ok(Mapped::partial(notes))
    }

    /// How far a point lies from a straight edge of a body.
    fn edge_foot(&self, body: BodyUid, edge: &str, p: [f64; 3]) -> f64 {
        use mitcad_import_base::geom::{add, distance, dot, scale, sub, unit};
        let ends = || {
            let shape = self.doc.body_shape(body)?;
            let name: mitcad_model::EdgeName = edge.parse().ok()?;
            let g = self.doc.kernel().edge_geometry(shape, &name).ok()?;
            Some(super::refs::curve_ends(g))
        };
        let Some((a, b)) = ends() else {
            return f64::INFINITY;
        };
        let Some(d) = unit(sub(b, a)) else {
            return distance(a, p);
        };
        distance(p, add(a, scale(d, dot(sub(p, a), d))))
    }

    /// A tab: closed profiles on a panel's face, joined to that panel's
    /// outline through its thickness, as a Face joined to a sheet is.
    fn sheet_tab(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let t: k::SheetBase = f.typed()?;
        let body = self.sheet_body(later::text(f, "/body"), component)?;
        let rule = self.sheet_body_rules.get(&body).cloned().flatten();
        let rules = self.sheet_rules(rule.as_deref(), false, component)?;
        let profiles = self.profiles(t.sketch, &t.profiles)?;
        let def = json!({"type": "sheet_face", "rules": rules.to_string(),
            "body": body.to_string(), "profiles": profiles});
        self.add(&def, Some(&f.name), component)?;
        Ok(Mapped::parametric())
    }

    /// Beads along sketch lines: a trapezoid across with flanks at an angle
    /// (45 degrees unless given, or what leaves its crown width), a ramp at
    /// each end three times as long as the bead is deep unless given.
    fn sheet_bead(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        if later::text(f, "/shape").is_some_and(|s| s != "trapezoid") {
            return Err(NotMapped::Unmapped(
                "a bead of a section this import does not know".to_owned(),
            ));
        }
        if later::has(f, "/flip") {
            return Err(NotMapped::Unmapped(
                "it stands out of the other face than its lines are drawn on and is measured there, where MitCad's Bead is measured on its sketch's face"
                    .to_owned(),
            ));
        }
        let radius = |key: &str| f.def.get(key).filter(|v| !v.is_null());
        if radius("base_radius") != radius("crown_radius") {
            return Err(NotMapped::Unmapped(
                "its bends at the foot and at the crown have different radii, where MitCad's Bead has one"
                    .to_owned(),
            ));
        }
        let given = |key: &str| radius(key).is_some();
        let body = self.sheet_body(later::text(f, "/body"), component)?;
        let sketch = f
            .def
            .get("sketch")
            .and_then(Value::as_u64)
            .ok_or("it names no sketch")?;
        let made = self
            .sketches
            .get(&sketch)
            .cloned()
            .ok_or("the sketch did not come in")?;
        let ids: Vec<String> = serde_json::from_value(f.def["curves"].clone())
            .map_err(|e| format!("its lines do not read: {e}"))?;
        let mut curves = Vec::new();
        let mut ends = Vec::new();
        for id in &ids {
            curves.push(made.curve(id)?);
            let i = made.sketch.curve_index(id).ok_or("no such line")?;
            let mitcad_solidcraft::sketch::CurveKind::Line { a, b } = made.sketch.curves[i].kind
            else {
                return Err("a bead runs along something else than a line".into());
            };
            ends.extend([made.sketch.points[a].pos, made.sketch.points[b].pos]);
        }
        // MitCad runs one bead along lines that meet; SolidCraft presses
        // one along each.
        for (i, p) in ends.iter().enumerate() {
            if ends[..i]
                .iter()
                .any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6)
            {
                return Err(NotMapped::Unmapped(
                    "beads along lines that meet, which MitCad's Bead makes one of".to_owned(),
                ));
            }
        }
        let depth = self.term(f, "/depth")?;
        let width = self.term(f, "/width")?;
        let mut def = json!({"type": "sheet_bead", "body": body.to_string(),
            "sketch": made.uid.to_string(), "curves": curves, "profile": "trapezoid",
            "ends": "run_out"});
        let angle = if given("angle") {
            self.slot(f, "/angle")?
        } else if given("crown_width") {
            let crown = self.term(f, "/crown_width")?;
            let angle = super::new_kinds::flank_angle(&depth, &width, &crown);
            self.params.unnamed(self.doc, &angle)
        } else {
            self.params.unnamed(self.doc, "45 deg")
        };
        def["angle"] = json!(angle);
        def["width"] = json!(self.params.unnamed(self.doc, &width));
        def["depth"] = json!(self.params.unnamed(self.doc, &depth));
        def["run_out"] = json!(if given("end_length") {
            self.slot(f, "/end_length")?
        } else {
            self.params.unnamed(self.doc, &format!("3 * {depth}"))
        });
        if given("base_radius") {
            def["radius"] = json!(self.slot(f, "/base_radius")?);
        }
        self.add(&def, Some(&f.name), component)?;
        Ok(Mapped::parametric())
    }

    fn sheet_unfold(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let u: k::SheetUnfold = f.typed()?;
        let body = self.sheet_body(u.body.as_deref(), component)?;
        if u.refold {
            let unfold = *self
                .sheet_unfolds
                .get(&body)
                .ok_or("a refold without an unfold before it")?;
            let def = json!({"type": "sheet_refold", "body": body.to_string(), "unfold": unfold.to_string()});
            self.add(&def, Some(&f.name), component)?;
            return Ok(Mapped::parametric());
        }
        let base = *self
            .sheet_bases
            .get(&body)
            .ok_or("the body is no sheet of a base flange")?;
        let state = self.doc.sheet_state_json(Some(body));
        let bends: Vec<Value> = state
            .get("bends")
            .and_then(Value::as_array)
            .map(|b| b.iter().filter_map(|x| x.get("id").cloned()).collect())
            .unwrap_or_default();
        if bends.is_empty() {
            return Err(NotMapped::Failed(
                "the sheet has no bends to unfold".to_owned(),
            ));
        }
        let def = json!({"type": "sheet_unfold", "body": body.to_string(),
            "stationary": {"feature": base.to_string(), "slot": 0}, "bends": bends});
        let uid = self.add(&def, Some(&f.name), component)?;
        self.sheet_unfolds.insert(body, uid);
        let mut notes =
            vec!["the bends there are now are unfolded; the base panel stays".to_owned()];
        if later::has(f, "/fixed") {
            notes.push("the file keeps the panel at a picked point in place instead".to_owned());
        }
        Ok(Mapped::partial(notes))
    }
}

/// MitCad's bend relief of a shape of the file's (formats 64 and 72): the
/// file's tear takes no material, as MitCad's `slit`.
fn bend_relief(shape: &str) -> &'static str {
    match shape {
        "obround" => "round",
        "tear" => "slit",
        _ => "rectangular",
    }
}

/// The rule a feature names, else the design's active one, else its first,
/// with SolidCraft's defaults (`sheet.rs`, `SheetRule::steel`) for what it
/// leaves out; the default rule when the design has none.
fn rule_of(design: &mitcad_solidcraft::Design, name: Option<&str>) -> Rule {
    let found = design.sheet_rule(name);
    let found = found.as_ref();
    let text = |value: Option<&k::Expr>, default: &str| {
        value.map_or_else(|| default.to_owned(), |e| e.as_str().to_owned())
    };
    Rule {
        name: found
            .map(|r| r.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("Steel (mm)")
            .to_owned(),
        thickness: text(found.and_then(|r| r.thickness.as_ref()), "2.5 mm"),
        k_factor: text(found.and_then(|r| r.k_factor.as_ref()), "0.44"),
        bend_radius: text(found.and_then(|r| r.bend_radius.as_ref()), "Thickness"),
        relief_width: text(found.and_then(|r| r.relief_width.as_ref()), "Thickness"),
        relief_depth: text(
            found.and_then(|r| r.relief_depth.as_ref()),
            "Thickness * 0.5",
        ),
        corner_relief: text(
            found.and_then(|r| r.corner_relief.as_ref()),
            "Thickness * 4.0",
        ),
        corner_shape: found
            .and_then(|r| r.corner_relief_shape.clone())
            .unwrap_or_else(|| "notch".to_owned()),
        bend_shape: found
            .and_then(|r| r.bend_relief_shape.clone())
            .unwrap_or_else(|| "rectangular".to_owned()),
        unfold: found.and_then(|r| {
            let value = r.unfold_value.as_ref().filter(|v| !v.as_str().is_empty())?;
            let (kind, field) = match r.unfold_method.as_deref()? {
                "deduction" => ("bend_deduction", "deduction"),
                "allowance" => ("bend_allowance", "allowance"),
                _ => return None,
            };
            Some((kind, field, value.as_str().to_owned()))
        }),
        hem_gap: text(
            found.and_then(|r| r.hem_gap.as_ref()),
            k::SheetRule::DEFAULT_HEM_GAP,
        ),
        gap: text(
            found.and_then(|r| r.gap.as_ref()),
            k::SheetRule::DEFAULT_GAP,
        ),
        units: found.map(|r| r.units.clone()).unwrap_or_default(),
    }
}

/// A hem's inside radius as an expression of the file's: half its own gap,
/// else half its rule's `hem_gap` (`Thickness` in it the rule's thickness).
/// The gap is the space between the hem's leg and the face it folds over
/// (format 62; the upgrade doubles an older design's values).
fn hem_radius(gap: Option<&str>, rule: &Rule) -> String {
    match gap {
        Some(gap) => format!("({gap}) / 2"),
        None => format!(
            "({}) / 2",
            replace_word(&rule.hem_gap, "Thickness", &format!("({})", rule.thickness))
        ),
    }
}

/// `text` with the whole word `word` replaced.
fn replace_word(text: &str, word: &str, with: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let w: Vec<char> = word.chars().collect();
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = 0;
    while i < chars.len() {
        let starts = chars[i..].starts_with(&w)
            && (i == 0 || !ident(chars[i - 1]))
            && chars.get(i + w.len()).is_none_or(|c| !ident(*c));
        if starts {
            out.push_str(with);
            i += w.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod hem_tests {
    //! A hem's inside radius (mitcad#2153): half its gap, the space between
    //! its leg and the face it folds over since format 62, whose upgrade
    //! doubles an older design's values; a hem without a gap takes its
    //! rule's `hem_gap`.

    use mitcad_model::Document;
    use mitcad_model::testing::MockKernel;
    use mitcad_solidcraft::SolidcraftFile;
    use mitcad_solidcraft::inputs::Kind;
    use serde_json::{Value, json};

    use super::{hem_radius, rule_of};
    use crate::params::Params;

    /// A sheet of `t` thick under the rule `rule`, a hem with a gap of its
    /// own (`Own`) and one without (`Ruled`), in format `format`.
    fn design(format: u32, rule: Value) -> SolidcraftFile {
        SolidcraftFile::from_value(json!({
        "format": format!("solidcraft/{format}"), "name": "Hems", "units": "mm",
        "params": [{"name": "t", "expr": "2 mm", "unit": "mm"}],
        "sheet": {"rules": [rule], "active": "Plate"},
        "features": [
            {"id": 1, "name": "Own", "type": "sheet_hem", "edges": [[0, 0, 0]],
             "length": "10", "gap": "1 mm"},
            {"id": 2, "name": "Ruled", "type": "sheet_hem", "edges": [[0, 0, 0]],
             "length": "10"}
        ]}))
        .unwrap()
    }

    /// The inside radius of hem `name` of `file`, in mm.
    fn radius(file: &SolidcraftFile, name: &str) -> f64 {
        let d = &file.design;
        let hem = d.features.iter().find(|f| f.name == name).unwrap();
        let gap = hem.def.get("gap").and_then(Value::as_str);
        let expr = hem_radius(gap, &rule_of(d, None));
        let mut doc = Document::new(MockKernel::default());
        Params::new(d)
            .value(&mut doc, &expr, Kind::Length)
            .unwrap_or_else(|e| panic!("{expr}: {e}"))
    }

    #[test]
    fn a_format_57_hem_keeps_the_radius_its_gap_gave_it() {
        // SolidCraft 0.43.0 read a hem's gap as its inside radius.
        let file = design(
            57,
            json!({"name": "Plate", "thickness": "t", "hem_gap": "0.5 mm"}),
        );
        assert!((radius(&file, "Own") - 1.0).abs() < 1e-9);
        // The rule's `hem_gap` likewise.
        assert!((radius(&file, "Ruled") - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_format_63_hem_without_a_gap_takes_half_its_rules_hem_gap() {
        let file = design(
            63,
            json!({"name": "Plate", "thickness": "t", "hem_gap": "Thickness / 2"}),
        );
        // The steps of the later formats run, its own does not.
        assert!(
            !file.upgrades.iter().any(|u| u == "sheet-hem-gap"),
            "{:?}",
            file.upgrades
        );
        // Thickness 2: a gap of 1, an inside radius of 0.5.
        assert!((radius(&file, "Ruled") - 0.5).abs() < 1e-9);
        // Its own gap of 1 mm: an inside radius of 0.5.
        assert!((radius(&file, "Own") - 0.5).abs() < 1e-9);
        // A design without rules: SolidCraft's default rule's 0.01 mm.
        let bare = SolidcraftFile::from_value(json!({"format": "solidcraft/63", "name": "B",
            "params": [], "features": [{"id": 1, "name": "Ruled", "type": "sheet_hem",
            "edges": [[0, 0, 0]], "length": "10"}]}))
        .unwrap();
        assert!((radius(&bare, "Ruled") - 0.005).abs() < 1e-9);
    }
}
