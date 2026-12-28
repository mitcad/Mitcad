// SPDX-License-Identifier: MIT
//! Surface extrusions, surface cuts, scales, trims and extensions in a
//! feature stream laid out as the files lay them out (mitcad#6547): the
//! timeline items they become.

use serde_json::Value;

use super::design::{Design, StoredBody, StoredFaces, design_with};
use super::faces::StoredFace;
use super::testdata::{Segment, Stream, TOP, body_reference, kept_piece, scale_end};

/// The feature ids.
const BLOCK: u32 = 11;
const SHEET: u32 = 13;
const CUT: u32 = 14;

/// A block of 40 × 20 × 3 mm, then a sketch of one line across it, extruded
/// 20 mm to both sides as a surface.
fn block_and_sheet() -> Stream {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.named("Sketch1", 0x4000_0000, 10);
    s.sketch(
        &[(0.0, 0.0), (0.04, 0.0), (0.04, 0.02), (0.0, 0.02)],
        &[
            Segment::Line(0, 1),
            Segment::Line(1, 2),
            Segment::Line(2, 3),
            Segment::Line(3, 0),
        ],
        Some(TOP),
        [0.0; 3],
    );
    s.declare("moExtrusion_c");
    s.named("Boss-Extrude1", 0x4000_0140, BLOCK);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.003);
    s.reference(0x10);
    s.named("Sketch2", 0x4000_0000, 12);
    s.sketch(
        &[(0.02, -0.01), (0.02, 0.03)],
        &[Segment::Line(0, 1)],
        Some(TOP),
        [0.0; 3],
    );
    s.declare("moExtruRefSurface_c");
    s.named("Surface-Extrude1", 0x4000_0000, SHEET);
    s.end_condition(6, true);
    s.reference(0x60);
    s.dimension("D1", 0.02);
    s
}

fn item<'a>(design: &'a Design, name: &str) -> &'a Value {
    design.dump["timeline"]["items"]
        .as_array()
        .and_then(|items| items.iter().find(|i| i["name"] == name))
        .unwrap_or_else(|| panic!("no item {name}: {:?}", design.features))
}

fn notes(design: &Design, name: &str) -> String {
    let feature = design.features.iter().find(|f| f.name == name);
    feature.expect("a feature").notes.join("; ")
}

/// The stored block cut at x = 20 mm: the face the cut made faces what it
/// took away, towards +x.
fn stored() -> StoredFaces {
    StoredFaces {
        faces: vec![StoredFace {
            ids: vec![vec![52, i64::from(CUT), 1, 0, 1]],
            plane: Some(([0.02, 0.0, 0.0], [1.0, 0.0, 0.0])),
            loops: vec![vec![
                [0.02, 0.0, 0.0],
                [0.02, 0.003, 0.0],
                [0.02, 0.003, -0.02],
                [0.02, 0.0, -0.02],
            ]],
            ..StoredFace::default()
        }],
        bodies: vec![StoredBody::default()],
        ..StoredFaces::default()
    }
}

fn surface_cut(s: &mut Stream) {
    s.declare("moSurfCut_c");
    s.named("SurfaceCut1", 0x4000_0000, CUT);
    body_reference(&mut s.bytes, &[1, 0, 5, 0x82], 0, 134, &[BLOCK]);
    body_reference(&mut s.bytes, &[0xfd, 0x8b], 4, 135, &[SHEET]);
}

#[test]
fn a_surface_extrusion_and_the_cut_by_it() {
    let mut s = block_and_sheet();
    surface_cut(&mut s);
    let design = design_with(&s.bytes, "part", &stored());
    assert!(design.replayable(), "{:?}", design.features);
    assert_eq!(design.counts()["surface cut"], (1, 1));
    let sheet = item(&design, "Surface-Extrude1");
    let detail = &sheet["detail"];
    assert_eq!(detail["isSolid"], false, "{detail}");
    let curve = &detail["profile"][0];
    assert_eq!(curve["_type"], "PathEntity", "{detail}");
    assert_eq!(curve["entity"]["sketch_timeline_index"], 2, "{detail}");
    assert_eq!(detail["extentType"], "SymmetricFeatureExtentType");
    assert_eq!(detail["symmetricExtent"]["distance"]["value"], 2.0);
    assert_eq!(
        sheet["_f3d"]["extrude"]["direction_vector"][1], -1.0,
        "{sheet}"
    );
    let cut = item(&design, "SurfaceCut1");
    assert_eq!(cut["objectType"], "SurfaceCutFeature");
    let detail = &cut["detail"];
    // The block's item, and the sheet's.
    assert_eq!(detail["_solid"], serde_json::json!([1]), "{detail}");
    assert_eq!(detail["_surface"], serde_json::json!([3]), "{detail}");
    // Just under the cut's face, in the material that stayed.
    let points = detail["_keep_points"].as_array().expect("points");
    assert_eq!(points.len(), 1, "{detail}");
    let x = points[0][0].as_f64().expect("a number");
    assert!((x - 19.98).abs() < 1e-9, "{detail}");
    // Without a face of it on the stored bodies its side is not told.
    let design = design_with(&s.bytes, "part", &StoredFaces::default());
    assert!(!design.replayable());
    let why = notes(&design, "SurfaceCut1");
    assert!(why.contains("which side it takes away"), "{why}");
}

/// A scale to twice the size about the body's centre: where that lies is
/// known, the features before it see the stored faces as they lay then.
#[test]
fn a_scale_and_the_faces_before_it() {
    let mut s = block_and_sheet();
    surface_cut(&mut s);
    s.declare("moScale_c");
    s.named("Scale1", 0x4000_0000, 15);
    scale_end(&mut s.bytes, 1, [2.0; 3], 0, 0);
    s.bytes.extend_from_slice(&[0xba, 0x82]);
    let known = StoredFaces {
        centre: Some([0.01, 0.0, 0.0]),
        ..stored()
    };
    let design = design_with(&s.bytes, "part", &known);
    assert!(design.replayable(), "{:?}", design.features);
    let scale = item(&design, "Scale1");
    assert_eq!(scale["objectType"], "ScaleFeature");
    let detail = &scale["detail"];
    assert_eq!(detail["_about_centre"], true, "{detail}");
    assert_eq!(detail["isUniform"], true, "{detail}");
    assert_eq!(detail["scaleFactor"]["value"], 2.0, "{detail}");
    assert_eq!(detail["_whole_centre"][0], 10.0, "{detail}");
    // The cut's face lay at x = 15 mm.
    let point = |design: &Design| {
        item(design, "SurfaceCut1")["detail"]["_keep_points"][0][0]
            .as_f64()
            .expect("a number")
    };
    assert!((point(&design) - 14.98).abs() < 1e-9);
    // Its centre not known: the faces as they are stored.
    let design = design_with(&s.bytes, "part", &stored());
    assert!(design.replayable(), "{:?}", design.features);
    assert!(
        item(&design, "Scale1")["detail"]
            .get("_whole_centre")
            .is_none()
    );
    assert!((point(&design) - 19.98).abs() < 1e-9);
}

#[test]
fn a_trim_and_an_extension_of_a_surface() {
    let mut s = block_and_sheet();
    // A second sheet across the first.
    s.reference(0x10);
    s.named("Sketch3", 0x4000_0000, 16);
    s.sketch(
        &[(-0.01, 0.01), (0.05, 0.01)],
        &[Segment::Line(0, 1)],
        Some(TOP),
        [0.0; 3],
    );
    s.declare("moExtruRefSurface_c");
    s.named("Surface-Extrude2", 0x4000_0000, 17);
    s.end_condition(0, false);
    s.reference(0x60);
    s.dimension("D1", 0.01);
    s.declare("moTrimRefSurface_c");
    s.named("Surface-Trim1", 0x4000_0000, 18);
    body_reference(&mut s.bytes, &[1, 0, 0xfd, 0x8b], 4, 135, &[SHEET]);
    body_reference(&mut s.bytes, &[1, 0, 0xfd, 0x8b], 4, 140, &[17]);
    kept_piece(&mut s.bytes, [0.005, 0.005, -0.01], 0.0316, 1);
    s.declare("moExtendRefSurface_c");
    s.named("Surface-Extend1", 0x4000_0000, 19);
    s.declare("moExtendRefSurfaceData_c");
    for k in 0..4 {
        let count = if k == 0 { 4 } else { 0 };
        body_reference(&mut s.bytes, &[count, 0, 0xbf, 0x83], 4, 141, &[18, 17]);
    }
    for (k, v) in [0.0005, 0.0, 0.0, 0.0].into_iter().enumerate() {
        s.reference(0x60);
        s.dimension(&format!("D{}", k + 1), v);
    }
    let design = design_with(&s.bytes, "part", &StoredFaces::default());
    assert!(design.replayable(), "{:?}", design.features);
    let trim = item(&design, "Surface-Trim1");
    assert_eq!(trim["objectType"], "SurfaceTrimFeature");
    let detail = &trim["detail"];
    assert_eq!(detail["_tool"], serde_json::json!([3]), "{detail}");
    let kept = &detail["_trimmed"][0];
    assert_eq!(kept["body"], serde_json::json!([5]), "{detail}");
    assert_eq!(kept["centre"][2], -10.0, "{detail}");
    let extension = item(&design, "Surface-Extend1");
    assert_eq!(extension["objectType"], "SurfaceExtendFeature");
    let detail = &extension["detail"];
    // The trim kept the names of the surface's faces: it is the second
    // sheet's body.
    assert_eq!(detail["_body"], serde_json::json!([5]), "{detail}");
    assert_eq!(detail["edges"], 4, "{detail}");
    assert_eq!(detail["distance"]["value"], 0.05, "{detail}");
    let why = notes(&design, "Surface-Extend1");
    assert!(why.contains("past its edges"), "{why}");
}
