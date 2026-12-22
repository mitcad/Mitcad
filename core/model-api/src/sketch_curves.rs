// SPDX-License-Identifier: MIT
//! The `sketch_curves` query (mitcad#5714, see `reference/sketch-geometry.md`,
//! "A sketch's curves, listed alone"): a sketch's curves as its last
//! evaluation drew them, each with its id, type and line kind, and nothing
//! else. The Browser lists them under each sketch's row while a command's
//! input takes sketch curves; the whole `sketch` query solved a sketch with
//! projections anew and wrote its regions and dimensions for them (0.2 s for
//! a dense design's sketch, on the window's thread as an edit's panel
//! opened).

use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;

/// `{"query": "sketch_curves", "uid": "F3"}`: `{"uid", "curves": [{"id",
/// "type", "construction"?, "centerline"?}, …]}`, the curves in the
/// definition's order that the last evaluation solved, without points and
/// the lines that stand for the sketch's axes; none for a sketch that is not
/// evaluated. A 3D sketch is refused, as by the `sketch` query.
pub(super) fn sketch_curves_json<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
) -> Result<Value, ApiError> {
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    let FeatureDef::Sketch(def) = &entry.def else {
        if matches!(entry.def, FeatureDef::SpatialSketch(_)) {
            return Err(ApiError(format!(
                "{} ({uid}) is a 3D sketch: the sketch3d query reads it",
                entry.name
            )));
        }
        return Err(ApiError(format!("{} ({uid}) is not a sketch", entry.name)));
    };
    let Some(output) = doc.sketch_output(uid) else {
        return Ok(json!({"uid": uid, "curves": []}));
    };
    // The entities as the `sketch` query lists them: linked projections
    // where their sources are now, offsets made again.
    let followed = doc.followed_sketch(uid, def);
    let def = followed.as_ref().unwrap_or(def);
    let curves: Vec<Value> = def
        .entities
        .iter()
        .filter(|e| !e.is_point() && e.axis.is_none() && output.solved.curves.contains_key(&e.id))
        .filter_map(|e| {
            let full = serde_json::to_value(e).ok()?;
            let mut curve = json!({"id": full.get("id")?, "type": full.get("type")?});
            for flag in ["construction", "centerline"] {
                if full.get(flag).and_then(Value::as_bool) == Some(true) {
                    curve[flag] = json!(true);
                }
            }
            Some(curve)
        })
        .collect();
    Ok(json!({"uid": uid, "curves": curves}))
}
