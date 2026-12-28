// SPDX-License-Identifier: MIT
//! A part's feature history (mitcad#2930): the configuration's feature
//! stream (`Contents/Config-<id>-ResolvedFeatures`) read into the
//! import's dump IR, for `mitcad-import` to replay.
//!
//! - [`archive`]: the tree's named nodes and their classes.
//! - [`sketch`]: a sketch's points, lines, arcs, circles and plane.
//! - [`design`]: the timeline: sketches, extrusions, revolutions, and the
//!   other modelling features by type.
//! - [`edges`]: the edges fillets and chamfers were made on, from the
//!   stored bodies.
//! - [`mirror`]: the features a mirror copies and its plane.
//! - [`pattern`]: linear and circular patterns' counts, spacings and
//!   directions.
//!
//! What is read and how it was checked is in `core/sldprt/README.md`
//! ("The feature history").

pub mod archive;
pub mod design;
pub mod edges;
pub mod mirror;
pub mod pattern;
pub mod sketch;
// Shells and drafts, and the face references they use (mitcad#2930).
pub mod dressup;
pub mod faces;
// Thin extrusions (mitcad#2930).
pub mod thin;
// Helices, composite curves and the sweeps along them (mitcad#2930).
pub mod curves;
// Moves and copies of bodies (mitcad#2930).
pub mod moves;
// Sketch texts and their outlines, and the wraps of sketches onto faces
// (mitcad#2930).
pub mod text;
pub mod wrap;
// Sheet metal base flanges of closed profiles (mitcad#2930).
pub mod sheet;
// The contours a later use of a shared sketch chose, and an extrusion's
// start (mitcad#5199).
pub mod contours;
// Insert bends of a curved wall, as a conversion to sheet metal
// (mitcad#5444).
pub mod insert_bends;
// The dimensions and relations of the sketches of parts saved in 2006 or
// before (mitcad#5441).
pub mod dims;
// The sketch offsets named by the points their loop data stores
// (mitcad#5509).
pub mod offset_loop;
// Split lines and ribs, by their sketch and the stored faces they made
// (mitcad#2930).
pub mod on_faces;
// An extrusion's second side, drafts, offset start and direction
// (mitcad#6526).
pub mod extents;
// The faces an extrusion made, from its sketch (mitcad#6526).
pub mod made_faces;
// The moves of faces, by their own records (mitcad#6526).
pub mod move_face;
// Lofts, by the sketches they name (mitcad#6526).
pub mod lofts;
// 3D sketches as paths and guide curves (mitcad#6526).
pub mod sketch3d;
// Named dimensions, global variables and equations (mitcad#6526).
pub mod equations;
// The deletions of bodies (mitcad#6526).
pub mod remove_bodies;
// The bodies each feature made and took (mitcad#6526).
pub mod bodies;
// Cuts along an open profile, everything on one side of it (mitcad#6526).
pub mod open_cut;
// Surface cuts, scales, trimmed and extended surfaces, and boundary features
// (mitcad#6547).
pub mod boundary;
pub mod surface_ops;

#[cfg(test)]
mod dressup_tests;
// (Not only for this crate's tests: `write::layout_part` makes a file of it
// for the import's, mitcad#6674.)
#[doc(hidden)]
pub mod testdata;
#[cfg(test)]
mod tests;
// (mitcad#6547)
#[cfg(test)]
mod surface_ops_tests;

pub use design::{Design, Feature, Kind};

/// The feature stream of a configuration.
pub fn stream_name(configuration: u32) -> String {
    format!("Contents/Config-{configuration}-ResolvedFeatures")
}

/// The configuration's model stream, which parts saved before the feature
/// stream was kept hold their feature tree in (mitcad#5441).
pub fn model_stream_name(configuration: u32) -> String {
    format!("Contents/Config-{configuration}")
}

/// The bytes of a configuration's feature tree: its feature stream
/// ([`stream_name`]); in a part that keeps no feature stream at all (saved
/// before the format kept one, `_MO_VERSION_3100` and older), the tree its
/// model stream keeps, from the stream's start to the part's relations
/// ([`archive::model_stream`], [`archive::model_tree_end`]): the nodes
/// and their objects are laid out as in a feature stream, the differences
/// read where they lie (a sketch record's shorter header, a dimension's
/// value 4 bytes on, an extrusion's shorter start). None where neither is
/// found.
pub fn tree_stream(part: &crate::PartFile, configuration: u32) -> Option<&[u8]> {
    if let Some(stream) = part.container.get(&stream_name(configuration)) {
        return Some(stream);
    }
    if keeps_feature_streams(part) {
        return None;
    }
    let model = part.container.get(&model_stream_name(configuration))?;
    if !archive::model_stream(model) {
        return None;
    }
    let tree = &model[..archive::model_tree_end(model)];
    (!archive::nodes(tree).is_empty()).then_some(tree)
}

/// Whether the part keeps feature streams (for any configuration): parts
/// saved since the 2007 versions do.
fn keeps_feature_streams(part: &crate::PartFile) -> bool {
    part.container
        .names()
        .any(|n| n.to_ascii_lowercase().ends_with("-resolvedfeatures"))
}

/// Why a configuration's history was not read where [`design_of_read`]
/// gives none, in words: a part that keeps a model stream for it but no
/// tree read in it ([`tree_stream`]) keeps its tree in a form not read yet;
/// one without either keeps none for it (mitcad#5441).
pub fn tree_not_read_reason(part: &crate::PartFile, configuration: u32) -> &'static str {
    if part
        .container
        .get(&model_stream_name(configuration))
        .is_some()
        && !keeps_feature_streams(part)
    {
        TREE_NOT_READ_YET
    } else {
        "the part keeps no feature tree for its configuration"
    }
}

/// [`tree_not_read_reason`] of a part whose tree is kept in a form the
/// reader does not read yet.
pub const TREE_NOT_READ_YET: &str = "the feature tree of parts of this version is not read yet";

/// The design of a part's configuration; None when the part keeps no
/// feature tree for it that is read ([`tree_stream`]). The stored bodies'
/// cylindrical faces give the holes' centres.
pub fn design_of(part: &crate::PartFile, configuration: u32, label: &str) -> Option<Design> {
    design_of_read(part, configuration, label, None)
}

/// [`design_of`] with the configuration's bodies already read (`read`,
/// [`crate::PartFile::bodies`]): they are not read again (a large
/// partition takes long to convert, mitcad#2930).
pub fn design_of_read(
    part: &crate::PartFile,
    configuration: u32,
    label: &str,
    read: Option<&crate::PartBodies>,
) -> Option<Design> {
    design_of_measured(part, configuration, label, read, None)
}

/// Whether the configuration's history has a scale of a body, for which
/// [`design_of_measured`] takes the stored body's centre (mitcad#6547).
pub fn has_scale(part: &crate::PartFile, configuration: u32) -> bool {
    tree_stream(part, configuration)
        .is_some_and(|stream| archive::find(stream, b"moScale_c", 0).is_some())
}

/// [`design_of_read`] of a part that stores one body whose centre of volume
/// (`centre`, metres) the caller has measured: what a scale of it is about,
/// so that the features before the scale find the stored faces where they
/// lay then (mitcad#6547).
pub fn design_of_measured(
    part: &crate::PartFile,
    configuration: u32,
    label: &str,
    read: Option<&crate::PartBodies>,
    centre: Option<[f64; 3]>,
) -> Option<Design> {
    let stream = tree_stream(part, configuration)?;
    let mut faces = stored_faces(part, configuration, &design::feature_order(stream), read);
    faces.centre = centre;
    let mut design = design::design_with(stream, label, &faces);
    // The dimensions the user named, the global variables and the equations.
    equations::apply(
        &mut design.dump,
        stream,
        part.container.get(&model_stream_name(configuration)),
    );
    // A text without a character format is in the document's font.
    if let Some(font) = part
        .container
        .get(&model_stream_name(configuration))
        .and_then(text::document_font)
    {
        design::texts_in_font(&mut design.dump, &font);
    }
    Some(design)
}

/// A part's feature history not read, as the import reports it: `read`
/// false and why, in words (mitcad#4551).
pub fn not_read(reason: &str) -> serde_json::Value {
    serde_json::json!({"read": false, "reason": reason})
}

/// A part's feature history as read, as the import reports it
/// (mitcad#2930): the configuration, each feature with its kind, whether
/// it is translated and its notes, the features by kind (read and
/// translated), whether the history can be replayed, and (`reason`) why
/// not when it cannot (mitcad#4551). `replayed` is false here; the replay
/// sets it.
pub fn read_report(design: &Design, configuration: &str) -> serde_json::Value {
    use serde_json::json;
    let counts: serde_json::Map<String, serde_json::Value> = design
        .counts()
        .into_iter()
        .map(|(k, (read, translated))| {
            (
                k.to_owned(),
                json!({"read": read, "translated": translated}),
            )
        })
        .collect();
    let features: Vec<serde_json::Value> = design
        .features
        .iter()
        .map(|f| {
            json!({"name": f.name, "kind": f.kind.name(), "translated": f.translated,
                   "notes": f.notes})
        })
        .collect();
    let mut value = json!({
        "read": true,
        "configuration": configuration,
        "features": features,
        "counts": counts,
        "replayable": design.replayable(),
        "replayed": false,
    });
    if !design.replayable() {
        value["reason"] = json!(if design.last_modelling_item.is_none() {
            "the history holds no feature that makes a body"
        } else {
            "features that change the bodies are not translated yet"
        });
    }
    value
}

/// An item of a part's replayed history as [`outcomes_by_kind`] reads it:
/// its name, its object type (`Sketch` for a sketch) and its outcome
/// (`parametric`, `partial`, `fallback` or `skipped`).
pub struct ReplayedItem<'a> {
    pub name: &'a str,
    pub object_type: &'a str,
    pub outcome: &'a str,
}

/// The outcomes of a part's features in its replay, by kind (mitcad#2930):
/// for each kind the history read, how many of its features came in with
/// each outcome, and (`no item`) how many the replay has no item of. A
/// feature is its item of the same name; a feature that comes in as a
/// sketch and a feature of one name (a hole's slot, cut as its outline) is
/// its item that is not a sketch, a sketch its sketch. The import sums them
/// over a corpus, so that the share of parametric features is counted per
/// kind in every run.
pub fn outcomes_by_kind(design: &Design, items: &[ReplayedItem]) -> serde_json::Value {
    let mut out: std::collections::BTreeMap<&str, std::collections::BTreeMap<&str, usize>> =
        std::collections::BTreeMap::new();
    for f in &design.features {
        let kind = f.kind.name();
        let sketch = kind == "sketch";
        let own = items
            .iter()
            .rfind(|i| i.name == f.name && (i.object_type == "Sketch") == sketch)
            .or_else(|| items.iter().rfind(|i| i.name == f.name));
        let outcome = own.map_or("no item", |i| i.outcome);
        *out.entry(kind).or_default().entry(outcome).or_default() += 1;
    }
    serde_json::json!(out)
}

/// The warning a part's import gives when its feature history was looked
/// for and not kept (mitcad#4551: also when it was not read or holds
/// features not translated, not only when its replay was not kept), with
/// the reason; None when it was kept, or not looked for (`history` null:
/// no bodies, or the history turned off).
pub fn not_used_warning(history: &serde_json::Value) -> Option<String> {
    if history.is_null() || history["replayed"] == true {
        return None;
    }
    let reason = history["reason"]
        .as_str()
        .unwrap_or("the import gave no reason");
    Some(format!("the feature history is not used: {reason}"))
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (n > 0.0).then(|| v.map(|x| x / n))
}

/// A stored body for the moves of bodies ([`design::StoredBody`]): its
/// faces' ids, its edges' middle points placed where the body lies
/// (metres), and its own placement.
fn stored_body(body: &mitcad_asm::brep::Body, ids: &[Vec<Vec<i64>>]) -> design::StoredBody {
    let place = |p: [f64; 3]| match &body.transform {
        Some(t) => std::array::from_fn(|i| (0..3).map(|j| t.m[i][j] * p[j]).sum::<f64>() + t.t[i]),
        None => p,
    };
    let points = body
        .edges
        .iter()
        .filter_map(|e| {
            let curve = body.curves.get(e.curve)?;
            let p = curve.eval((e.t[0] + e.t[1]) / 2.0);
            let p = [p[0], p[1], p[2]];
            p.iter()
                .all(|v| v.is_finite())
                .then(|| place(p).map(|v| v / 1000.0))
        })
        .collect();
    design::StoredBody {
        ids: ids.iter().flatten().cloned().collect(),
        points,
        placed: body
            .transform
            .as_ref()
            .map(|t| (t.m, [t.t[0] / 1000.0, t.t[1] / 1000.0, t.t[2] / 1000.0])),
    }
}

/// The cylindrical and planar faces of a configuration's stored bodies
/// (metres); `order`, the history's features' ids in its order, tells
/// which faces a later feature made ([`edges::blend_edges_ordered`]).
fn stored_faces(
    part: &crate::PartFile,
    configuration: u32,
    order: &[u32],
    known: Option<&crate::PartBodies>,
) -> design::StoredFaces {
    let owned;
    let read = match known {
        Some(r) => r,
        None => {
            owned = part.bodies(configuration, &mitcad_xt::Options::default());
            &owned
        }
    };
    let mut out = design::StoredFaces::default();
    // The planes a mirror of bodies about a face may have been about, where
    // the stored bodies are the history's result (not the imported ones).
    if read.source == crate::BodySource::Partition {
        let imported = part.imported_bodies(configuration, &mitcad_xt::Options::default());
        let placed = |b: &&mitcad_xt::XtBody| b.body.transform.is_none();
        let first: Vec<&mitcad_asm::brep::Body> = imported
            .bodies
            .iter()
            .filter(placed)
            .map(|b| &b.body)
            .collect();
        let last: Vec<&mitcad_asm::brep::Body> =
            read.bodies.iter().filter(placed).map(|b| &b.body).collect();
        if !first.is_empty() {
            out.mirror_faces = mirror::mirror_faces(&first, &last);
        }
        for b in imported.bodies.iter().filter(placed) {
            out.imported_faces
                .extend(faces::stored_faces(&b.body, &b.face_ids));
            out.imported_points.extend(faces::surface_points(&b.body));
            let k = out.imported_bodies.len();
            out.imported_at
                .extend((0..b.body.faces.len()).map(|f| (k, f)));
            out.imported_bodies.push(b.body.clone());
        }
    }
    let m = |p: [f64; 3]| p.map(|v| v / 1000.0);
    for b in &read.bodies {
        out.bodies.push(stored_body(&b.body, &b.face_ids));
        // A body placed by a transform: its faces are not where they lie.
        if b.body.transform.is_some() {
            out.moved_bodies = true;
            continue;
        }
        let (fillets, chamfers, edgeless) =
            edges::blend_edges_and_rest(&b.body, &b.face_ids, order);
        out.edgeless.extend(edgeless);
        out.fillets.extend(fillets);
        out.chamfers.extend(chamfers);
        out.lost
            .extend(edges::lost_sides(&b.body, &b.face_ids, order));
        out.swallowed
            .extend(edges::swallowed_sides(&b.body, &b.face_ids, order));
        out.rolled_over
            .extend(edges::rolled_over(&b.body, &b.face_ids, order));
        out.faces.extend(faces::stored_faces(&b.body, &b.face_ids));
        out.surface_points.extend(faces::surface_points(&b.body));
        let k = out.final_bodies.len();
        out.final_at.extend((0..b.body.faces.len()).map(|f| (k, f)));
        out.final_bodies.push(b.body.clone());
        let described = edges::face_descriptions(&b.body);
        for (f, words) in described.into_iter().enumerate() {
            // Under each of its names' features.
            for name in b.face_ids.get(f).map(Vec::as_slice).unwrap_or_default() {
                if let Some(feature) = name.get(1).and_then(|&v| u32::try_from(v).ok()) {
                    out.face_kinds.push((feature, words.clone()));
                }
            }
        }
        for (k, f) in b.body.faces.iter().enumerate() {
            match b.body.surfaces.get(f.surface) {
                Some(mitcad_asm::brep::Surface::Cone {
                    origin,
                    axis,
                    radius,
                    half_angle,
                    ..
                }) if *half_angle == 0.0 => {
                    if let Some(axis) = unit([axis[0], axis[1], axis[2]]) {
                        let mut features = [None; 4];
                        for (slot, name) in features
                            .iter_mut()
                            .zip(b.face_ids.get(k).map(Vec::as_slice).unwrap_or_default())
                        {
                            *slot = name.get(1).and_then(|&v| u32::try_from(v).ok());
                        }
                        out.cylinders.push(design::Cylinder {
                            origin: m([origin[0], origin[1], origin[2]]),
                            axis,
                            radius: radius / 1000.0,
                            features,
                        });
                    }
                }
                Some(mitcad_asm::brep::Surface::Plane { origin, normal, .. }) => {
                    if let Some(normal) = unit([normal[0], normal[1], normal[2]]) {
                        out.planes.push(design::Plane {
                            origin: m([origin[0], origin[1], origin[2]]),
                            normal,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    // Pieces of a circular blend that later cuts split over bodies: once,
    // the whole circle.
    out.fillets = edges::whole_circles(std::mem::take(&mut out.fillets));
    out.chamfers = edges::whole_circles(std::mem::take(&mut out.chamfers));
    out
}
