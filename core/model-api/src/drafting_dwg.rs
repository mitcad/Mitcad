// SPDX-License-Identifier: MIT
//! A `.dwg` drawing's 2D content as a drawing (mitcad#4752; `reference/drafting.md`
//! "2D drafting", "A DWG file opened as a drawing"): the command
//! `drafting_import_dwg` reads a drawing of R13 to R2018 with
//! `mitcad_drafting::dwg::read_file` into a new drawing of the design, as
//! `drafting_import_dxf` reads a DXF file: its model space, each layout a
//! sheet with its paper space and model space viewports. A layout's
//! viewport that looks at the model space from another side than above
//! becomes a base view of the design's bodies seen that way, at the
//! viewport's place and scale (the 3D content comes through
//! `import_dwg`). One undo step. With `only_with_2d` (File › Open of a
//! `.dwg`, which reads its 3D content with `import_dwg` too) a file with
//! no 2D content adds no drawing. Its external references are loaded from
//! their files (mitcad#5192), as `drafting_import_dxf` loads a DXF file's:
//! `xrefs` counts them, and a note says how many were not found.
//! `drafting_export_dwg` (mitcad#8119) writes a drawing as a `.dwg` file, as
//! `drafting_export_dxf` writes it as DXF: its model space and each sheet as
//! a layout with its viewports.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_dxf::{fit_model_views, for_a_dwg, model_space_view, sheets_of};
use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::drafting::dwg::{Version, read_file, write_file};
use mitcad_model::drafting::dxf::DxfVersion;
use mitcad_model::drafting::dxf::constraints::{export_notes, not_carried};
// Recover (mitcad#5229).
use super::drafting_dxf::recovered_json;
use super::drafting_dxf::unread_regions_json;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::drafting::recover;
use mitcad_model::drafting::rect::Rect;
use mitcad_model::drafting::space::{Drafting, SpaceId};
use mitcad_model::drafting::xref::load_opened_files;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::{
    Drawing, DrawingDefaults, DrawingSheet, DrawingUid, Subject, ViewDirection, ViewKind,
};
use mitcad_model_drawing::drafting_def::DrawingDrafting;
use mitcad_vec3::{cross, dot, unit};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingDwgCommand {
        "drafting_import_dwg" => Import {
            /// The `.dwg` file.
            path: String,
            /// The new drawing's name; the file's name without its
            /// extension when left out (the next free `DrawingN` when a
            /// drawing has that name).
            #[serde(default)]
            name: Option<String>,
            /// A sheet with no model space viewport and an empty paper
            /// space gets one showing the whole model space, fitted to
            /// the sheet (as `drafting_import_dxf`'s).
            #[serde(default)]
            fit_model: bool,
            /// Adds no drawing when the file has no 2D content (no entity
            /// in its plane: block references, viewports and lines
            /// rising off the plane are none by themselves): the answer's
            /// `drawing` is null, with the file's version and notes. For
            /// File › Open of a `.dwg`, which reads its 3D content with
            /// `import_dwg` and its 2D content with this.
            #[serde(default)]
            only_with_2d: bool,
            /// Recover (mitcad#5229): a damaged drawing read as far as it
            /// can be (its pages, sections and object map), then audited
            /// with its defects fixed; the answer's `recovered` says what
            /// was damaged and mended.
            #[serde(default)]
            recover: bool,
        },
        "drafting_export_dwg" => Export {
            /// The drawing (`D1`, or its name).
            drawing: String,
            /// The `.dwg` file written.
            path: String,
            /// The version written: `r2000`, `r2004`, `r2007`, `r2010`,
            /// `r2013` or `r2018`; the drawing's own when left out (R2000
            /// for one that is not written).
            #[serde(default)]
            version: Option<String>,
            /// What the Model tab shows, two opposite corners in the model
            /// space: written as the file's active view.
            #[serde(default)]
            active_view: Option<[[f64; 2]; 2]>,
        },
    }
}

/// Runs `drafting_import_dwg` and `drafting_export_dwg`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingDwgCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingDwgCommand::Import {
            path,
            name,
            fit_model,
            only_with_2d,
            recover,
        } => import(doc, &path, name, fit_model, only_with_2d, recover),
        DraftingDwgCommand::Export {
            drawing,
            path,
            version,
            active_view,
        } => export(doc, &drawing, &path, version.as_deref(), active_view),
    }
}

fn import<K: Kernel>(
    doc: &mut Document<K>,
    path: &str,
    name: Option<String>,
    fit_model: bool,
    only_with_2d: bool,
    recover: bool,
) -> Result<Value, ApiError> {
    let (read, recovery) = if recover {
        let (read, recovery) = recover::dwg_file(path).map_err(ApiError)?;
        (read, Some(recovery))
    } else {
        (read_file(path).map_err(ApiError)?, None)
    };
    // 2D content: an entity in the drawing's plane or parallel to it (not
    // a block reference, which may hold only 3D bodies, nor a viewport,
    // nor a line rising off the plane), in the model space, on a layout or
    // in a block.
    if only_with_2d && read.plane_entities == 0 {
        let notes = read.notes();
        return Ok(json!({
            "drawing": null,
            "version": read.version.name(),
            "three_d": read.three_d,
            "notes": notes,
            "warnings": read.warnings,
        }));
    }
    let name = match name {
        Some(name) => name,
        None => {
            let stem = std::path::Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .trim()
                .to_owned();
            if doc.find_drawing(&stem).is_ok() {
                String::new()
            } else {
                stem
            }
        }
    };
    let mut notes = read.notes();
    let dxf = read.dxf;
    // The regions whose body MitCad cannot read (mitcad#5317): counted in
    // words among the notes, their handles in `unread_regions`.
    notes.extend(dxf.unread_regions_note());
    let unread_regions = unread_regions_json(&dxf.unread_regions);
    // A defect's `line` is its object's handle.
    let defects: Vec<Value> = dxf
        .defects
        .iter()
        .map(|d| json!({"handle": format!("{:X}", d.line), "type": d.kind, "reason": d.reason}))
        .collect();
    let entities = dxf.read_count();
    let refused = dxf.refused_count();
    let mut drafting = dxf.drafting;
    // Each external reference's drawing loaded from its file, a relative
    // path against the file's folder (mitcad#5192).
    let xrefs = load_opened_files(&mut drafting, std::path::Path::new(path));
    notes.extend(xrefs.notes(false));
    // The images' and PDF underlays' files (mitcad#5219).
    notes.extend(super::drafting_images::load_image_files(
        &mut drafting,
        std::path::Path::new(path),
    ));
    let mut sheets = sheets_of(&mut drafting, &dxf.layouts);
    let views_3d = add_3d_views(&drafting, &mut sheets);
    if fit_model {
        fit_model_views(&drafting, &mut sheets);
    }
    let drawing = Drawing {
        uid: DrawingUid(0),
        name,
        component: ComponentUid::ROOT,
        sheets: sheets.into_iter().map(Into::into).collect(),
        revisions: Vec::new(),
        exported: 0,
        defaults: DrawingDefaults::default(),
        cut_sheet: None,
        instructions: None,
        drafting: DrawingDrafting::of(drafting),
    };
    let uid = doc.add_drawing(drawing)?;
    let added = doc.find_drawing(&uid.to_string())?;
    let mut warnings = read.warnings;
    warnings.extend(dxf.warnings);
    let mut answer = json!({
        "drawing": uid,
        "name": added.name,
        "version": read.version.name(),
        "units": added.drafting.units(),
        "entities": entities,
        "read": dxf.read,
        "not_read": dxf.not_read,
        "refused": refused,
        "defects": defects,
        "proxies": read.proxies,
        "kept": read.kept,
        "not_drawn": read.not_drawn,
        "flattened": read.flattened,
        "three_d": read.three_d,
        "failed": read.failed,
        "views_3d": views_3d,
        "xrefs": xrefs,
        "notes": notes,
        "warnings": warnings,
        "unread_regions": unread_regions,
        "handle_clashes": dxf.handle_clashes,
        "sheets": added.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
    });
    if let Some(recovery) = &recovery {
        answer["recovered"] = recovered_json(&uid, recovery);
    }
    Ok(answer)
}

/// Runs `drafting_export_dwg` (mitcad#8119).
fn export<K: Kernel>(
    doc: &Document<K>,
    drawing: &str,
    path: &str,
    version: Option<&str>,
    active: Option<[[f64; 2]; 2]>,
) -> Result<Value, ApiError> {
    let chosen = version
        .map(|name| {
            DxfVersion::named(name)
                .and_then(|v| Version::from_id(v.code()))
                .ok_or_else(|| {
                    ApiError(format!(
                        "unknown DWG version “{name}” (expected r2000, r2004, r2007, r2010, \
                         r2013 or r2018)"
                    ))
                })
        })
        .transpose()?;
    let (drafting, options) = for_a_dwg(doc, drawing, active)?;
    let written = write_file(&drafting, &options, chosen, path).map_err(ApiError)?;
    let mut notes = export_notes(&drafting);
    notes.extend(written.notes);
    Ok(json!({
        "path": path,
        "bytes": written.bytes.len(),
        "version": written.version.name(),
        "layouts": options.layouts.len(),
        "constraints_not_written": not_carried(&drafting),
        "left_out": written.left_out,
        "notes": notes,
        "warnings": written.warnings,
    }))
}

/// A viewport's view of the design: its direction toward the eye and the
/// view's x axis, the viewport's twist turning it (DXF 16 and 51).
fn view_axes(direction: [f64; 3], twist: f64) -> Option<(Vec3, Vec3)> {
    let toward_eye = unit(direction)?;
    // The view's x axis untwisted: the world's X seen from above or below,
    // else level, square to the direction.
    let level = cross([0.0, 0.0, 1.0], toward_eye);
    let x = unit(level).unwrap_or([1.0, 0.0, 0.0]);
    // Turned about the direction by the twist (Rodrigues).
    let (s, c) = twist.sin_cos();
    let k = toward_eye;
    let kx = cross(k, x);
    let along = dot(k, x) * (1.0 - c);
    let turned = [
        x[0] * c + kx[0] * s + k[0] * along,
        x[1] * c + kx[1] * s + k[1] * along,
        x[2] * c + kx[2] * s + k[2] * along,
    ];
    Some((toward_eye, unit(turned)?))
}

/// A base view of the design for each layout viewport that looks at the
/// model space from another side than above: the viewport's direction and
/// twist, at its place and scale. How many were added.
fn add_3d_views(drafting: &Drafting, sheets: &mut [DrawingSheet]) -> usize {
    let mm = drafting.mm_per_unit(&SpaceId::Model);
    if !(mm.is_finite() && mm > 0.0) {
        return 0;
    }
    let mut next_view = sheets
        .iter()
        .flat_map(|s| s.views.iter().map(|v| v.id))
        .max()
        .unwrap_or(0)
        + 1;
    let mut added = 0;
    for sheet in sheets.iter_mut() {
        let Some(paper) = sheet.paper.as_ref().and_then(|k| drafting.papers.get(k)) else {
            continue;
        };
        for e in paper.iter() {
            let EntityKind::Viewport(vp) = &e.kind else {
                continue;
            };
            let [x, y, z] = vp.view_direction;
            let from_above = x == 0.0 && y == 0.0 && z > 0.0;
            let sized = [vp.width, vp.height, vp.view_height]
                .iter()
                .all(|v| v.is_finite() && *v > 0.0);
            if vp.id == 1 || from_above || !sized {
                continue;
            }
            let Some((toward_eye, x_axis)) = view_axes(vp.view_direction, vp.twist) else {
                continue;
            };
            let scale = vp.height / (vp.view_height * mm);
            if !(scale.is_finite() && scale > 0.0) {
                continue;
            }
            let mut view = model_space_view(
                next_view,
                vp.center,
                Rect::new([0.0, 0.0], [0.0, 0.0]),
                scale,
                Vec::new(),
            );
            view.kind = ViewKind::Base {
                direction: ViewDirection::Given { toward_eye, x_axis },
            };
            view.subject = Some(Subject::Design);
            view.scale = Some(scale);
            sheet.views.push(view);
            next_view += 1;
            added += 1;
        }
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12)
    }

    #[test]
    fn a_viewport_s_direction_and_twist_give_the_view_s_axes() {
        // From the front: x to the right is the world's X.
        let (eye, x) = view_axes([0.0, -2.0, 0.0], 0.0).unwrap();
        assert!(close(eye, [0.0, -1.0, 0.0]));
        assert!(close(x, [1.0, 0.0, 0.0]));
        // From the right: the world's Y.
        let (_, x) = view_axes([1.0, 0.0, 0.0], 0.0).unwrap();
        assert!(close(x, [0.0, 1.0, 0.0]));
        // From above, a quarter turn: the world's Y.
        let (_, x) = view_axes([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2).unwrap();
        assert!(close(x, [0.0, 1.0, 0.0]));
        assert!(view_axes([0.0; 3], 0.0).is_none());
    }
}
