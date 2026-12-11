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

#[cfg(test)]
mod dressup_tests;
#[cfg(test)]
pub(crate) mod testdata;
#[cfg(test)]
mod tests;

pub use design::{Design, Feature, Kind};

/// The feature stream of a configuration.
pub fn stream_name(configuration: u32) -> String {
    format!("Contents/Config-{configuration}-ResolvedFeatures")
}

/// The design of a part's configuration; None when the part keeps no
/// feature stream for it. The stored bodies' cylindrical faces give the
/// holes' centres.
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
    let stream = part.container.get(&stream_name(configuration))?;
    let faces = stored_faces(part, configuration, &design::feature_order(stream), read);
    let mut design = design::design_with(stream, label, &faces);
    // A text without a character format is in the document's font.
    if let Some(font) = part
        .container
        .get(&format!("Contents/Config-{configuration}"))
        .and_then(text::document_font)
    {
        design::texts_in_font(&mut design.dump, &font);
    }
    Some(design)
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
        let (fillets, chamfers) = edges::blend_edges_ordered(&b.body, &b.face_ids, order);
        out.fillets.extend(fillets);
        out.chamfers.extend(chamfers);
        out.lost
            .extend(edges::lost_sides(&b.body, &b.face_ids, order));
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
