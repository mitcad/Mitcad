// SPDX-License-Identifier: MIT
//! Print Appearance (mitcad#6169, see `reference/printing.md`, "Print
//! appearances"): the relief of the appearances' height images in the 3D
//! print. The command `set_print_appearance`, run by the document's method
//! of the same name, and the `print_appearance` query, what a setting does
//! on a body's faces, with the triangles the command's card shows.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::exchange::{NoRelief, PrintAppearanceReport};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, PrintAppearance};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum PrintAppearanceCommand {
        "set_print_appearance" => Set {
            uid: BodyUid,
            /// Null or left out takes the body's own setting away.
            #[serde(default)]
            setting: Option<PrintAppearance>,
        },
    }
}

/// Runs a command of print appearances: answers with the body's setting
/// after it.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PrintAppearanceCommand,
) -> Result<Value, ApiError> {
    match command {
        PrintAppearanceCommand::Set { uid, setting } => {
            doc.set_print_appearance(uid, setting)?;
            Ok(json!({"print_appearance": body_json(doc, uid)}))
        }
    }
}

/// A body's print appearance in the `bodies` query; None without relief.
/// `own` is false for one it takes from the body it was made from.
pub(crate) fn body_json<K: Kernel>(doc: &Document<K>, uid: BodyUid) -> Option<Value> {
    let (setting, inherited) = doc.print_appearance(uid)?;
    let mut value = setting_json(setting, setting.faces.iter());
    value["own"] = json!(!inherited);
    Some(value)
}

fn setting_json<'a>(setting: &PrintAppearance, faces: impl Iterator<Item = &'a String>) -> Value {
    json!({
        "depth": setting.depth,
        "detail": setting.detail,
        "scope": setting.scope,
        "faces": faces.collect::<Vec<_>>(),
        "exclude": setting.exclude,
    })
}

/// The `print_appearance` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PrintAppearanceQuery {
    body: BodyUid,
    /// What is asked about in place of the body's own.
    #[serde(default)]
    setting: Option<PrintAppearance>,
    /// An appearance the picked faces are asked about in, in place of the
    /// one they have.
    #[serde(default)]
    appearance: Option<String>,
    /// The body's mesh with the relief, of at most about this many
    /// triangles; none when 0 or left out.
    #[serde(default)]
    mesh: usize,
    /// The relief made as a print export makes it, and refused as there
    /// when it cannot be printed.
    #[serde(default)]
    check: bool,
    /// The design file's folder, which relative image paths are relative
    /// to.
    #[serde(default)]
    design_folder: Option<String>,
}

pub(crate) fn query_json<K: Kernel>(
    doc: &Document<K>,
    query: PrintAppearanceQuery,
) -> Result<Value, ApiError> {
    let mut setting = query.setting;
    if let Some(setting) = &mut setting {
        setting.check().map_err(ApiError)?;
    }
    let folder = query.design_folder.as_deref().map(std::path::Path::new);
    let report = doc.print_appearance_report(
        query.body,
        setting.as_ref(),
        query.appearance.as_deref(),
        folder,
        query.mesh,
        query.check,
    )?;
    let count = |why: NoRelief| report.faces.iter().filter(|f| **f == Some(why)).count();
    let not_picked = count(NoRelief::NotPicked);
    let name = |id: &String| {
        doc.appearance(id)
            .map_or_else(String::new, |a| a.name.clone())
    };
    let mut value = json!({
        "body": query.body,
        "name": doc.body_name(query.body),
        "on": report.setting.is_on(),
        "setting": setting_json(&report.setting, report.named.iter()),
        "faces": report.faces.len(),
        "picked": report.faces.len() - not_picked,
        "relief": report.faces.iter().filter(|f| f.is_none()).count(),
        "left_out": count(NoRelief::LeftOut),
        "curved": count(NoRelief::Curved),
        "no_image": count(NoRelief::NoImage),
        "kinds": report
            .kinds
            .iter()
            .map(|(kind, faces)| (kind.as_str().to_owned(), json!(faces)))
            .collect::<serde_json::Map<_, _>>(),
        "without_image": report
            .without_image
            .iter()
            .map(|id| json!({"appearance": id, "name": name(id)}))
            .collect::<Vec<_>>(),
        "flat": count(NoRelief::Flat),
        "flat_images": report
            .flat_images
            .iter()
            .map(|id| json!({"appearance": id, "name": name(id)}))
            .collect::<Vec<_>>(),
        "amounts": report
            .amounts
            .iter()
            .map(|(id, amount)| json!({"appearance": id, "name": name(id), "amount": amount}))
            .collect::<Vec<_>>(),
        "triangles": report.triangles,
    });
    if query.mesh > 0 {
        value["mesh"] = mesh_json(doc, query.body, &report);
    }
    Ok(value)
}

/// The report's mesh for the view: in the body's coordinates, with the
/// placements that show it, its triangles (nine numbers each) by their
/// face's color and whether the face has relief, is left out or is not
/// among the picked.
fn mesh_json<K: Kernel>(doc: &Document<K>, body: BodyUid, report: &PrintAppearanceReport) -> Value {
    let mut placements: Vec<[f64; 12]> = doc
        .instances()
        .iter()
        .filter(|i| i.body == body && i.visible)
        .map(|i| rows(&i.transform))
        .collect();
    if placements.is_empty() {
        placements.push(rows(&doc.print_placements(&[body])[0]));
    }
    let state = |face: usize| match report.faces.get(face).copied().flatten() {
        None => "relief",
        Some(NoRelief::NotPicked) => "not_picked",
        Some(_) => "smooth",
    };
    type Group = (Vec<f64>, [f64; 3]);
    let mut groups: BTreeMap<(&str, [u64; 3]), Group> = BTreeMap::new();
    for (triangle, face) in report.mesh.triangles.iter().zip(&report.triangle_faces) {
        // A modelled thread's crests on a face with relief have none.
        let crest = (*face as usize)
            .checked_sub(report.faces.len())
            .and_then(|k| report.crests.get(k));
        let (state, face) = match crest {
            Some(face) => ("smooth", *face as usize),
            None => (state(*face as usize), *face as usize),
        };
        let color = report.colors.get(face).copied().unwrap_or([0.5; 3]);
        let group = groups
            .entry((state, color.map(f64::to_bits)))
            .or_insert_with(|| (Vec::new(), color));
        for corner in triangle {
            // Micrometres are more than a view shows.
            let point = report.mesh.vertices[*corner as usize];
            group.0.extend(point.map(|c| (c * 1e3).round() / 1e3));
        }
    }
    json!({
        "detail": report.shown_detail,
        "placements": placements.iter().map(|p| p.to_vec()).collect::<Vec<_>>(),
        "groups": groups
            .into_iter()
            .map(|((state, _), (positions, color))| {
                json!({"state": state, "color": color, "positions": positions})
            })
            .collect::<Vec<_>>(),
    })
}

/// A placement as three rows of four numbers, the translation last.
fn rows(t: &mitcad_model::transform::Transform) -> [f64; 12] {
    let mut out = [0.0; 12];
    for i in 0..3 {
        out[4 * i..4 * i + 3].copy_from_slice(&t.linear[i]);
        out[4 * i + 3] = t.translation[i];
    }
    out
}
