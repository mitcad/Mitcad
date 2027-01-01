// SPDX-License-Identifier: MIT
//! The `welds` query (mitcad#2644; reference/solid-features.md "welds"): the design's Weld
//! features with their joints, total length, filler volume and mass, as the
//! Welds panel lists them; the parts list (`parts_list` with `welds`) and
//! the cut list (`build_cut_list` with `welds`) add the same rows. It reads
//! the welds' last results ([`mitcad_model::features::WeldRuns`]): nothing
//! is computed.
//!
//! The mass is the filler's: the volume a fillet's or groove's bead fills,
//! of the density of the welded part's material (steel when it has none);
//! spot and stake welds lay no filler.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::{FeatureDef, WeldDef};
use mitcad_model::kernel::Kernel;

/// kg per mm³ for each g/cm³.
const KG_PER_MM3: f64 = 1e-6;

/// `{"welds": [row…], "count", "length", "volume", "mass"}`: a row per Weld
/// feature in timeline order (see `weld_row`), the totals of those that
/// were built.
pub(crate) fn welds_json<K: Kernel>(doc: &Document<K>) -> Value {
    let rows: Vec<Value> = doc
        .features()
        .filter_map(|entry| match &entry.def {
            FeatureDef::Weld(def) => Some(weld_row(doc, entry.uid, &entry.name, def)),
            _ => None,
        })
        .collect();
    let built = rows.iter().filter(|r| r["status"] == "ok");
    let (mut length, mut volume, mut mass) = (0.0, 0.0, 0.0);
    for row in built {
        length += row["length"].as_f64().unwrap_or(0.0);
        volume += row["volume"].as_f64().unwrap_or(0.0);
        mass += row["mass"].as_f64().unwrap_or(0.0);
    }
    json!({
        "count": rows.len(),
        "length": length,
        "volume": volume,
        "mass": mass,
        "welds": rows,
    })
}

/// A list's answer (an object) with the welds' rows as `welds` beside its
/// own when `asked`, as they are.
pub(crate) fn with_welds<K: Kernel>(doc: &Document<K>, asked: bool, mut list: Value) -> Value {
    if asked && list.is_object() {
        list["welds"] = welds_json(doc)["welds"].take();
    }
    list
}

/// One weld: its uid and name, its kind, side, bead and process, its
/// values (mm, the angles in degrees; a fillet's two legs, penetration and,
/// where it is given, root gap, bevel height and gap,
/// a groove's two bevels and two root gaps and their sums, also where the
/// definition leaves them out, mitcad#6571, mitcad#6702), its parts by name
/// (one for a seam of one part), its status (and error), the joint edges and
/// welds (spots) it has, all around or not, its total length (mm), filler
/// volume (mm³), the material and the filler's mass (kg), and the gaps it
/// leaves along its joint where it leaves some (mitcad#7373).
fn weld_row<K: Kernel>(
    doc: &Document<K>,
    uid: mitcad_model::ids::FeatureUid,
    name: &str,
    def: &WeldDef,
) -> Value {
    let value = |id: Option<mitcad_model::parameters::ParamId>| {
        id.and_then(|id| doc.parameters().value(id))
    };
    let body_name = |body: mitcad_model::ids::BodyUid| doc.body_name(body);
    let (status, error) = match doc.status(uid) {
        Some(FeatureStatus::Ok) => ("ok", None),
        Some(FeatureStatus::Failed(e)) => ("error", Some(e.message.clone())),
        Some(FeatureStatus::Suppressed) => ("suppressed", None),
        Some(FeatureStatus::RolledBack) | None => ("rolled_back", None),
    };
    let runs = (status == "ok")
        .then(|| doc.feature_inputs(uid).and_then(|i| i.weld.clone()))
        .flatten()
        .unwrap_or_default();
    let (material, _) = doc.body_material(def.body, None);
    let mass = runs.volume * material.density * KG_PER_MM3;
    // A seam of one part (mitcad#6562) names it once.
    let mut parts = vec![body_name(def.body)];
    if !def.one_part() {
        parts.push(body_name(def.other));
    }
    let mut row = json!({
        "uid": uid,
        "name": name,
        "kind": def.kind.key(),
        "side": def.side.key(),
        "bead": def.bead.key(),
        "process": def.process,
        "size": value(Some(def.size)),
        "body": def.body,
        "other": def.other,
        "parts": parts,
        "status": status,
        "joints": runs.edges.len(),
        "edges": runs.edges,
        "welds": runs.pieces.len(),
        "spots": runs.spots,
        "all_around": runs.closed,
        "length": runs.length,
        "section": runs.section,
        "volume": runs.volume,
        "material": material.name,
        "mass": mass,
    });
    if let Some(error) = error {
        row["error"] = json!(error);
    }
    // What a fillet leaves out of its joint (mitcad#7373), in no total.
    if !runs.gaps.is_empty() {
        row["gaps"] = json!(runs.gaps);
    }
    if def.kind == mitcad_model::features::WeldType::Fillet {
        row["leg2"] = json!(value(def.leg2.or(Some(def.size))));
        row["penetration"] = json!(value(def.penetration).unwrap_or(0.0));
        if let Some(gap) = value(def.root_gap) {
            row["root_gap"] = json!(gap);
        }
        for (key, size) in [
            ("bevel_height", def.bevel_height),
            ("gap_height", def.gap_height),
        ] {
            if let Some(size) = value(size) {
                row[key] = json!(size);
            }
        }
        if let Some(corner) = runs.corner {
            row["corner"] = json!(corner.to_degrees());
        }
    }
    if def.angle.is_some() || def.kind == mitcad_model::features::WeldType::Groove {
        let [bevel1, bevel2] = match (value(def.bevel1), value(def.bevel2)) {
            (Some(first), Some(second)) => [first, second],
            _ => {
                let angle = value(def.angle).unwrap_or(mitcad_model::features::weld::DEFAULT_ANGLE);
                [angle / 2.0; 2]
            }
        };
        row["angle"] = json!((bevel1 + bevel2).to_degrees());
        row["bevel1"] = json!(bevel1.to_degrees());
        row["bevel2"] = json!(bevel2.to_degrees());
        let [gap1, gap2] = match value(def.root_gap) {
            Some(gap) => [gap / 2.0; 2],
            None => [def.root_gap1, def.root_gap2].map(|id| value(id).unwrap_or(0.0)),
        };
        row["root_gap"] = json!(gap1 + gap2);
        row["root_gap1"] = json!(gap1);
        row["root_gap2"] = json!(gap2);
    }
    // The gap's depth and the bead's face, where the definition has them
    // (mitcad#8210).
    if let Some(depth) = value(def.gap_depth) {
        row["gap_depth"] = json!(depth);
    }
    if !def.fill_gap {
        row["fill_gap"] = json!(false);
    }
    if let Some(contour) = def.contour {
        row["contour"] = json!(contour);
    }
    for (key, size) in [
        ("contour_height", def.contour_height),
        ("cap_overlap", def.cap_overlap),
    ] {
        if let Some(size) = value(size) {
            row[key] = json!(size);
        }
    }
    if def.length.is_some() {
        row["weld_length"] = json!(value(def.length));
    }
    if def.pitch.is_some() || def.kind == mitcad_model::features::WeldType::Spot {
        row["pitch"] = json!(value(def.pitch).or_else(|| {
            (def.kind == mitcad_model::features::WeldType::Spot).then(|| {
                value(Some(def.size)).unwrap_or(0.0) * mitcad_model::features::weld::SPOT_PITCH
            })
        }));
    }
    row
}
