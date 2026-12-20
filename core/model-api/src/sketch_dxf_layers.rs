// SPDX-License-Identifier: MIT
//! `sketch.import_dxf_layers` (mitcad#5748, see `reference/sketch-geometry.md`,
//! "One sketch per DXF layer"): Insert DXF's One sketch per layer. The
//! drawing is read and converted to millimetres once, split by layer in one
//! pass ([`mitcad_dxf::Drawing::on_each_layer`]) before any geometry goes
//! in, and each checked layer becomes a sketch of its own, named as the
//! layer (the ordinary generated name for a blank one), on the same plane,
//! component and occurrence, moved by the same `at`. The sketches are one
//! undo step `Insert <file>`; a layer that cannot be inserted, also one with
//! nothing a sketch can take, is named in the refusal and every sketch made
//! before it goes again, so nothing of the file is left.
//!
//! Each layer's geometry is inserted on its own, so no end of one layer is
//! joined to an end of another (`insert_drawing`'s shared points work within
//! the drawing it is given).

use std::path::Path;

use serde_json::{Value, json};

use super::ApiError;
use super::sketch::{SketchCommand, SketchOps, dxf_unit, read_dxf};
use mitcad_model::Document;
use mitcad_model::features::{OccurrencePath, SketchPlane};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;

/// The command's inputs.
pub(super) struct LayerImport {
    pub plane: SketchPlane,
    pub occurrence: Option<OccurrencePath>,
    pub context: Option<OccurrencePath>,
    pub path: String,
    pub unit: Option<String>,
    pub at: [f64; 2],
    pub layers: Vec<String>,
}

/// Runs `sketch.import_dxf_layers`: `{"sketches": [{"uid", "name", "layer",
/// "curves", "points", "text_count", "region_count", "warnings"}], "curves",
/// "points", "text_count", "warnings"}`, the sketches in the order of the
/// layers.
pub(super) fn import_dxf_layers<K: Kernel>(
    doc: &mut Document<K>,
    import: LayerImport,
) -> Result<Value, ApiError> {
    let LayerImport {
        plane,
        occurrence,
        context,
        path,
        unit,
        at,
        layers,
    } = import;
    // Each layer once, in the order given.
    let mut chosen: Vec<String> = Vec::new();
    for layer in layers {
        if !chosen.contains(&layer) {
            chosen.push(layer);
        }
    }
    if chosen.is_empty() {
        return Err(ApiError(
            "Check a layer to insert: each checked layer becomes a sketch.".to_owned(),
        ));
    }
    let unitless = dxf_unit(unit.as_deref())?;
    let drawing = read_dxf(&path)?.to_millimeters(unitless);
    let used = drawing.used_layers();
    if let Some(missing) = chosen
        .iter()
        .find(|layer| !used.iter().any(|(name, _)| name == *layer))
    {
        return Err(ApiError(format!(
            "The drawing has nothing on the layer {missing}, so no sketch was made for it or \
             any other layer."
        )));
    }
    let parts = drawing.on_each_layer(&chosen);
    let file = Path::new(&path)
        .file_name()
        .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
    let label = format!("Insert {file}");
    let depth = doc.undo_depth();
    let mut sketches = Vec::new();
    let mut warnings = drawing.warnings.clone();
    let (mut curves, mut points, mut texts) = (0usize, 0usize, 0usize);
    for (layer, part) in chosen.iter().zip(&parts) {
        let inserted = insert_layer(
            doc,
            &plane,
            occurrence.as_ref(),
            context.as_ref(),
            layer,
            part,
            at,
        );
        match inserted {
            Ok(layer_import) => {
                curves += layer_import.curves;
                points += layer_import.points;
                texts += layer_import.texts;
                warnings.extend(layer_import.skipped.iter().cloned());
                sketches.push(layer_import.json(layer));
            }
            Err(error) => {
                let refusal = format!(
                    "The layer {layer} could not be inserted, so no sketch of the drawing was \
                     made: {error}"
                );
                // Everything made for the file goes, kept for no redo.
                if doc.undo_depth() > depth {
                    doc.merge_undo(depth, &label);
                    if let Err(undo) = doc.try_undo_dropping() {
                        return Err(ApiError(format!("{refusal} ({})", ApiError::from(undo).0)));
                    }
                }
                return Err(ApiError(refusal));
            }
        }
    }
    doc.merge_undo(depth, &label);
    Ok(json!({
        "sketches": sketches,
        "curves": curves,
        "points": points,
        "text_count": texts,
        "warnings": warnings,
    }))
}

/// One layer's sketch and what went into it.
struct LayerSketch {
    uid: FeatureUid,
    name: String,
    curves: usize,
    points: usize,
    texts: usize,
    skipped: Vec<String>,
    regions: usize,
}

impl LayerSketch {
    fn json(&self, layer: &str) -> Value {
        json!({
            "uid": self.uid,
            "name": self.name,
            "layer": layer,
            "curves": self.curves,
            "points": self.points,
            "text_count": self.texts,
            "region_count": self.regions,
            "warnings": self.skipped,
        })
    }
}

/// A new sketch on `plane` named as `layer` (the generated name when it is
/// blank), with `part`'s entities moved by `at`.
fn insert_layer<K: Kernel>(
    doc: &mut Document<K>,
    plane: &SketchPlane,
    occurrence: Option<&OccurrencePath>,
    context: Option<&OccurrencePath>,
    layer: &str,
    part: &mitcad_dxf::Drawing,
    at: [f64; 2],
) -> Result<LayerSketch, ApiError> {
    let created = doc.run_sketch_command(SketchCommand::Create {
        plane: plane.clone(),
        frame: None,
        name: (!layer.trim().is_empty()).then(|| layer.to_owned()),
        occurrence: occurrence.cloned(),
        context: context.cloned(),
        upright: false,
        project_face: false,
        project_face_construction: false,
        origin: None,
    })?;
    let uid: FeatureUid =
        serde_json::from_value(created["uid"].clone()).map_err(|e| ApiError(e.to_string()))?;
    let name = created["name"].as_str().unwrap_or_default().to_owned();
    let (inserted, _report) = doc.edit_sketch(uid, "Insert DXF into {sketch}", |edit| {
        mitcad_model::sketch::dxf::insert_drawing(edit, part, at)
    })?;
    if inserted.curves + inserted.points + inserted.texts == 0 {
        return Err(ApiError(
            "nothing on it is geometry or text a sketch can take".to_owned(),
        ));
    }
    let regions = doc
        .sketch_output(uid)
        .map_or(0, |output| output.region_info.len());
    Ok(LayerSketch {
        uid,
        name,
        curves: inserted.curves,
        points: inserted.points,
        texts: inserted.texts,
        skipped: inserted.skipped,
        regions,
    })
}
