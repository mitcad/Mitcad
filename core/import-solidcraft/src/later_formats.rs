// SPDX-License-Identifier: MIT
//! What the formats after 63 (mitcad#7141) add to the features the import
//! already maps:
//!
//! - [`Importer::with_feature_bodies`]: selections that name features
//!   instead of bodies (`target_features`, `tool_features`,
//!   `body_features`, `participant_features`): every body such a feature
//!   made or changed that is still there;
//! - [`check`]: the options MitCad's features do not take. An option that
//!   changes the shape makes the feature a placeholder with the reason, one
//!   that changes only what is kept beside the shape a note. The reader
//!   drops a field it does not know without a word, so every option of
//!   these formats is either mapped by its feature, listed here, or named
//!   in `docs/solidcraft.md` as changing nothing;
//! - [`Importer::object_ref`]: an extent's object given as a reference.

use mitcad_model::{BodyUid, ComponentUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::kinds::{GeoRef, PlaneRef};
use serde_json::{Value, json};

use super::{Importer, NotMapped};

/// The value at `pointer` of a feature's definition when it says something:
/// not absent, null, false, zero, an empty text, list or object.
pub(super) fn set<'a>(f: &'a Feature, pointer: &str) -> Option<&'a Value> {
    f.def.pointer(pointer).filter(|v| match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    })
}

/// Whether the flag or value at `pointer` is set.
pub(super) fn has(f: &Feature, pointer: &str) -> bool {
    set(f, pointer).is_some()
}

/// The text at `pointer`.
pub(super) fn text<'a>(f: &'a Feature, pointer: &str) -> Option<&'a str> {
    f.def.pointer(pointer).and_then(Value::as_str)
}

/// The point at `pointer`.
pub(super) fn point(f: &Feature, pointer: &str) -> Option<[f64; 3]> {
    f.def
        .pointer(pointer)
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// The points at `pointer`.
pub(super) fn points(f: &Feature, pointer: &str) -> Vec<[f64; 3]> {
    f.def
        .pointer(pointer)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// When a rule applies to the value at its pointer.
enum When {
    /// It is set ([`set`]).
    Set,
    /// It is this text.
    Is(&'static str),
    /// It is a text other than this one.
    Not(&'static str),
}

/// What an option MitCad's feature does not take makes of the feature.
enum Say {
    /// A placeholder with this reason: the shape would be another.
    Reason(&'static str),
    /// The feature with this note.
    Note(&'static str),
}

struct Rule {
    kinds: &'static [&'static str],
    pointer: &'static str,
    when: When,
    say: Say,
}

const fn reason(kinds: &'static [&'static str], pointer: &'static str, why: &'static str) -> Rule {
    Rule {
        kinds,
        pointer,
        when: When::Set,
        say: Say::Reason(why),
    }
}

const fn reason_for(
    kinds: &'static [&'static str],
    pointer: &'static str,
    text: &'static str,
    why: &'static str,
) -> Rule {
    Rule {
        kinds,
        pointer,
        when: When::Is(text),
        say: Say::Reason(why),
    }
}

const fn note(kinds: &'static [&'static str], pointer: &'static str, what: &'static str) -> Rule {
    Rule {
        kinds,
        pointer,
        when: When::Set,
        say: Say::Note(what),
    }
}

/// The options of the formats after 63 that MitCad's features do not take.
const RULES: &[Rule] = &[
    note(
        &["thread"],
        "/to_bottom",
        "the file trims its last turn at the hole's bottom; MitCad's thread ends its own way there",
    ),
    note(
        &["move"],
        "/carry",
        "the construction geometry it carries along with the bodies stays where it is",
    ),
    note(
        &[],
        "/keep_removed",
        "the material it cuts away, which the file keeps as bodies of its own, is not kept",
    ),
    reason(
        &["extrude", "surface_extrude"],
        "/extent/symmetric_offset",
        "it leaves a gap on both sides of its sketch, where MitCad's extrusion starts once",
    ),
    reason(
        &["combine"],
        "/placement",
        "the tool is placed against the target by constraints of the combine's own, where MitCad's combine takes the bodies where they are",
    ),
    reason(
        &["combine"],
        "/offset_faces",
        "only some faces of the tool are moved before it cuts, where MitCad's clearance moves them all",
    ),
    reason(
        &["draft"],
        "/tangent",
        "it finds where the picked rounds turn along the pull and fills out to the plane from there, which MitCad's draft does not",
    ),
    reason(
        &["loft"],
        "/leave/0",
        "an angle and a strength the loft leaves its first section with, measured as MitCad's loft does not measure them",
    ),
    reason(
        &["loft"],
        "/leave/1",
        "an angle and a strength the loft arrives at its last section with, measured as MitCad's loft does not measure them",
    ),
    reason(
        &["surface_loft"],
        "/leave/0",
        "an angle and a strength the surface leaves its first section with, measured as MitCad's loft does not measure them",
    ),
    reason(
        &["surface_loft"],
        "/leave/1",
        "an angle and a strength the surface arrives at its last section with, measured as MitCad's loft does not measure them",
    ),
    reason(
        &["split"],
        "/plane_trim",
        "a trim by several planes that keeps one piece picked by its sides, which MitCad's Split Body does not take",
    ),
    reason(
        &["split_face"],
        "/drawn_polylines",
        "it splits along the short lines its curves are drawn with, not along the curves",
    ),
    reason(
        &["split_face"],
        "/swept_through",
        "its closed curve cuts the faces wherever its sweep meets them, not along itself only",
    ),
    reason(
        &["scale"],
        "/turn",
        "it scales along axes turned from the component's own, where MitCad scales along the component's",
    ),
    reason(
        &["frame_member"],
        "/continuous",
        "one member bent along a chain of lines and arcs, which the import does not build from a frame member",
    ),
    reason(
        &["frame_member"],
        "/groups",
        "groups of lines each placed its own way in one feature",
    ),
    reason(
        &["frame_member"],
        "/pairs",
        "members between picked points, without a sketch line to run along",
    ),
    reason(
        &["frame_member"],
        "/turns",
        "members each turned about their own line",
    ),
    reason(
        &["frame_member"],
        "/corners",
        "corners each finished their own way, where the import ends every member square to its line",
    ),
    reason(
        &["frame_member"],
        "/fit_ends",
        "ends fitted to the tubes they meet, where the import ends every member square to its line",
    ),
    reason(
        &["frame_member"],
        "/coped",
        "ends coped to the tubes they meet, where the import ends every member square to its line",
    ),
    reason(
        &["frame_member"],
        "/gap",
        "a weld gap at the members' ends, where the import ends every member square to its line",
    ),
    reason(
        &["align"],
        "/coaxial",
        "it brings a round face onto an axis and keeps the place along it, turning the least way, which MitCad's Align does not",
    ),
    reason(
        &["cell_grid"],
        "/cell_sketch",
        "cells drawn in a sketch of their own, where MitCad's cells are regular shapes",
    ),
    reason_for(
        &["cell_grid"],
        "/shape",
        "voronoi",
        "voronoi cells, which MitCad's cell grid does not have",
    ),
    reason_for(
        &["cell_grid"],
        "/mode",
        "raised",
        "cells raised from the face, where MitCad's cell grid cuts them",
    ),
    reason_for(
        &["coil"],
        "/end_cut",
        "square",
        "ends cut square to the wire, where MitCad's coil ends in planes through its axis",
    ),
    reason(
        &["sheet_flange"],
        "/start_extension",
        "flats that run on past their bends, which MitCad's flange does not make",
    ),
    reason(
        &["sheet_flange"],
        "/end_extension",
        "flats that run on past their bends, which MitCad's flange does not make",
    ),
    reason(
        &["sheet_convert", "sheet_surface_convert"],
        "/keep_body",
        "it keeps the body beside the new sheet, where MitCad's conversion turns the body into the sheet",
    ),
    reason(
        &["patch", "surface_untrim", "surface_offset", "surface_ruled"],
        "/shown_pick",
        "its picks are where another component's surface is shown, not where it is modeled",
    ),
    reason(
        &["stitch"],
        "/form_seam",
        "a seam a freeform body's own weld wrote, which only SolidCraft builds",
    ),
    reason(
        &["thicken"],
        "/form_half_walls",
        "walls of a freeform body built the way its slot was drawn, which only SolidCraft builds",
    ),
    reason(
        &["surface_extrude"],
        "/to_next",
        "a surface that runs on until it meets a body, where MitCad's surface extrusion ends at a distance or an object",
    ),
    reason(
        &["unstitch"],
        "/edges",
        "it comes apart along picked edges, where MitCad's Unstitch takes faces off",
    ),
    reason(
        &["loft"],
        "/centerline",
        "a centerline its sections are carried along one after another, where MitCad's loft along a centerline is one smooth run",
    ),
    reason(
        &["emboss"],
        "/offset_x",
        "its outline is moved along the face it wraps on, which MitCad's Emboss does not take",
    ),
    reason(
        &["emboss"],
        "/offset_y",
        "its outline is moved along the face it wraps on, which MitCad's Emboss does not take",
    ),
    reason(
        &["rib"],
        "/new_body",
        "a wall that stays a body of its own, where MitCad's Rib and Web join it to the body",
    ),
    reason(
        &["rib"],
        "/draft",
        "its sides lean, and the file does not tell at which height its thickness is measured",
    ),
    reason(
        &["surface_loft"],
        "/centerline",
        "a centerline its walls follow, which MitCad's surface loft is not given by the import",
    ),
    reason(
        &["surface_extend"],
        "/extend_target",
        "the surface it runs to grows to meet it as well, where MitCad extends one of them",
    ),
    reason_for(
        &["surface_extend"],
        "/mode",
        "law",
        "an extension at an angle to the surface, where MitCad's runs on tangent or along the surface",
    ),
    reason(
        &["surface_trim"],
        "/curves/face_normal",
        "its curves are laid onto the surface square to it, where MitCad's Trim sweeps them along one direction",
    ),
    reason(
        &["surface_trim"],
        "/with_more",
        "three or more surfaces trimmed by each other in one step, where MitCad trims two",
    ),
    reason(
        &["import"],
        "/body_index",
        "one body picked by its place in the STEP file, where MitCad's import takes them all",
    ),
    Rule {
        kinds: &["loft"],
        pointer: "/continuity/0",
        when: When::Not("g0"),
        say: Say::Reason(
            "it leaves its first section smoothly from the face there, which the import does not carry over to MitCad's loft",
        ),
    },
    Rule {
        kinds: &["loft"],
        pointer: "/continuity/1",
        when: When::Not("g0"),
        say: Say::Reason(
            "it arrives at its last section smoothly from the face there, which the import does not carry over to MitCad's loft",
        ),
    },
    Rule {
        kinds: &["frame_member"],
        pointer: "/corner",
        when: When::Not("none"),
        say: Say::Reason(
            "ends mitered or butted where members meet, where the import ends every member square to its line",
        ),
    },
    Rule {
        kinds: &["mesh_convert"],
        pointer: "/method",
        when: When::Not("standard"),
        say: Say::Reason(
            "a way of finding the faces other than the standard one, which MitCad's Convert Mesh does not have",
        ),
    },
    reason(
        &["mesh_convert"],
        "/repair",
        "it repairs the mesh first, which MitCad does as a feature of its own with a tolerance the file does not give",
    ),
];

/// The notes of the options MitCad's feature does not take, or the reason
/// it is a placeholder (the module's text).
pub(super) fn check(f: &Feature) -> Result<Vec<String>, NotMapped> {
    for (list, names) in SELECTIONS {
        if has(f, list) && !has(f, names) {
            return Err(NotMapped::Failed(
                "the features whose bodies it works on have no body here".to_owned(),
            ));
        }
    }
    let mut notes = Vec::new();
    for rule in RULES {
        if !rule.kinds.is_empty() && !rule.kinds.contains(&f.kind.as_str()) {
            continue;
        }
        let applies = match rule.when {
            When::Set => has(f, rule.pointer),
            When::Is(wanted) => text(f, rule.pointer) == Some(wanted),
            When::Not(usual) => text(f, rule.pointer).is_some_and(|t| t != usual),
        };
        if !applies {
            continue;
        }
        match rule.say {
            Say::Reason(why) => return Err(NotMapped::Unmapped(why.to_owned())),
            Say::Note(what) => notes.push(what.to_owned()),
        }
    }
    Ok(notes)
}

/// The lists of features and the lists of body names they add to.
const SELECTIONS: [(&str, &str); 5] = [
    ("/target_features", "/targets"),
    ("/tool_features", "/tools"),
    ("/body_features", "/bodies"),
    ("/tool_body_features", "/tool_bodies"),
    ("/participant_features", "/participants"),
];

impl<K: Kernel> Importer<'_, '_, K> {
    /// `f` with the bodies of the features its selections name added to the
    /// bodies it names (SolidCraft's `resolve_body_inputs`,
    /// `crates/doc/src/eval.rs`): every body the feature made or changed
    /// that is still there. A named body that is gone is then skipped, as
    /// SolidCraft skips it. A part named as a whole (`*component:<id>`,
    /// format 91) is every body of its component now. None when it names
    /// neither.
    pub(crate) fn with_feature_bodies(&self, f: &Feature) -> Option<Feature> {
        let mut out = self.with_part_bodies(f);
        for (list, names) in SELECTIONS {
            let Some(ids) = set(f, list).and_then(Value::as_array) else {
                continue;
            };
            let mut bodies: Vec<String> = f
                .def
                .pointer(names)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|n| *n == "*" || self.bodies.contains_key(*n))
                .map(str::to_owned)
                .collect();
            for id in ids.iter().filter_map(Value::as_u64) {
                let made: &[BodyUid] = self.feature_bodies.get(&id).map_or(&[], Vec::as_slice);
                for (name, uid) in &self.bodies {
                    if made.contains(uid) && !bodies.contains(name) {
                        bodies.push(name.clone());
                    }
                }
            }
            let g = out.get_or_insert_with(|| f.clone());
            g.def[&names[1..]] = json!(bodies);
            if names == "/participants" {
                g.participants.clone_from(&bodies);
                // The bodies a join, cut or intersection without targets of
                // its own works on.
                if !has(g, "/targets") && !has(g, "/target_features") {
                    g.def["targets"] = json!(bodies);
                }
            }
        }
        out
    }

    /// `f` with the bodies of the parts its participants name as a whole as
    /// its targets. A part without bodies fails the step ([`check`]) rather
    /// than widen it to every body.
    fn with_part_bodies(&self, f: &Feature) -> Option<Feature> {
        let parts: Vec<u64> = f
            .participants
            .iter()
            .filter_map(|p| p.strip_prefix("*component:")?.parse().ok())
            .collect();
        if parts.is_empty() || has(f, "/targets") {
            return None;
        }
        let inside: Vec<BodyUid> = parts
            .iter()
            .flat_map(|id| self.component_bodies(self.component_of(*id)))
            .collect();
        let names: Vec<String> = self
            .bodies
            .iter()
            .filter(|(_, uid)| inside.contains(uid))
            .map(|(name, _)| name.clone())
            .collect();
        let mut g = f.clone();
        g.def["targets"] = json!(names);
        g.def["participants"] = json!(names);
        if names.is_empty() {
            g.def["target_features"] = json!(parts);
        }
        g.participants = names;
        Some(g)
    }

    /// The object at `pointer` (`to_ref`, `from_ref`, `to2_ref`: format 72)
    /// as an extent's object: a construction or origin plane, or a point,
    /// found again on every recompute. None when the file gives none.
    pub(super) fn object_ref(
        &mut self,
        f: &Feature,
        pointer: &str,
        component: ComponentUid,
    ) -> Result<Option<Value>, String> {
        let Some(value) = set(f, pointer) else {
            return Ok(None);
        };
        let geo: GeoRef = serde_json::from_value(value.clone())
            .map_err(|e| format!("the object it runs to does not read: {e}"))?;
        let mut notes = Vec::new();
        let reference = self.geo(&geo, component, &mut notes)?;
        Ok(Some(if is_plane(&geo) {
            json!({"type": "plane", "plane": reference})
        } else {
            json!({"type": "point", "point": reference})
        }))
    }
}

/// Whether a reference is a plane (else a point).
pub(super) fn is_plane(geo: &GeoRef) -> bool {
    match geo {
        GeoRef::Plane { .. } | GeoRef::SketchPlane { .. } | GeoRef::Face { .. } => true,
        GeoRef::Datum { datum } => mitcad_solidcraft::kinds::datum_key(datum)
            .is_some_and(|(_, item)| matches!(item.as_str(), "XY" | "XZ" | "YZ")),
        _ => false,
    }
}

/// The plane through the axis `axis` and the point `at`, as the file writes
/// it.
pub(super) fn plane_through(axis: GeoRef, at: GeoRef) -> PlaneRef {
    PlaneRef::AxisPoint {
        axis: Box::new(axis),
        point: Box::new(at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A feature of `kind` whose value at `pointer` is `value`.
    fn feature(kind: &str, pointer: &str, value: Value) -> Feature {
        let mut value = value;
        for key in pointer
            .split('/')
            .skip(1)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            value = match key.parse::<usize>() {
                Ok(i) => {
                    let mut list = vec![Value::Null; i];
                    list.push(value);
                    json!(list)
                }
                Err(_) => {
                    let mut object = serde_json::Map::new();
                    object.insert(key.to_owned(), value);
                    Value::Object(object)
                }
            };
        }
        value["id"] = json!(1);
        value["name"] = json!("Step");
        value["type"] = json!(kind);
        serde_json::from_value(value).expect("a feature")
    }

    /// Every rule speaks up when its option is set and is silent when it is
    /// not, in words.
    #[test]
    fn every_option_has_its_say() {
        for rule in RULES {
            let (on, off) = match rule.when {
                When::Set => (json!("1"), json!(null)),
                When::Is(wanted) => (json!(wanted), json!("other")),
                When::Not(usual) => (json!("other"), json!(usual)),
            };
            let kind = rule.kinds.first().copied().unwrap_or("extrude");
            let at = rule.pointer;
            let said = match (check(&feature(kind, at, on)), &rule.say) {
                (Err(NotMapped::Unmapped(why)), Say::Reason(own)) => {
                    assert_eq!(why, *own, "{kind} {at}");
                    why
                }
                (Ok(notes), Say::Note(own)) => {
                    assert_eq!(notes, [*own], "{kind} {at}");
                    notes.join(" ")
                }
                _ => panic!("{kind} {at}: another say"),
            };
            assert!(said.contains(' ') && !said.contains('`'), "{said}");
            assert!(
                check(&feature(kind, at, off)).is_ok_and(|notes| notes.is_empty()),
                "{kind} {at}: said without its option"
            );
        }
    }

    /// Features that made no body here fail the step rather than widen it to
    /// every body.
    #[test]
    fn a_selection_without_bodies_fails() {
        let f = feature("extrude", "/target_features", json!([7]));
        assert!(matches!(check(&f), Err(NotMapped::Failed(_))));
    }
}
