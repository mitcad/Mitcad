// SPDX-License-Identifier: MIT
//! The feature history reader (mitcad#2930) on NIST's public FTC test
//! model 9 in the `.sldprt` format: its linear patterns LPattern1 and
//! LPattern2 and its circular pattern CirPattern1, each read with the
//! hole it copies, its counts, spacings and directions, and every copy
//! of the hole the decoded pattern makes is a hole of the bodies the part
//! stores (the part as a whole is not replayed yet: three of its chamfers
//! and a datum node are not translated). The NIST models are read from
//! `MITCAD_SLDPRT_NIST` (a folder), else from the folder `sldprt-nist`
//! beside each folder `MITCAD_SLDPRT_CORPUS` names; skipped without them.

use std::path::PathBuf;

use serde_json::Value;

/// The NIST model whose file name holds `key`, if a folder has it.
fn nist_model(key: &str) -> Option<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    if let Some(f) = std::env::var_os("MITCAD_SLDPRT_NIST") {
        folders.push(f.into());
    }
    if let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") {
        for root in std::env::split_paths(&roots) {
            if let Some(parent) = root.parent() {
                folders.push(parent.join("sldprt-nist"));
            }
        }
    }
    folders.into_iter().find_map(|folder| {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        entries.into_iter().find(|p| {
            mitcad_sldprt::is_part_path(p)
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().to_lowercase().contains(key))
        })
    })
}

/// A cylindrical face of the stored bodies (mm): a point of its axis,
/// the axis and the radius.
type Cylinder = ([f64; 3], [f64; 3], f64);

/// FTC 9's design, its timeline items and its stored bodies' cylindrical
/// faces, or None (skipped).
fn ftc_9() -> Option<(mitcad_sldprt::history::Design, Vec<Value>, Vec<Cylinder>)> {
    let Some(path) = nist_model("nist_ftc_09") else {
        eprintln!("NIST FTC 9 not found (MITCAD_SLDPRT_NIST, MITCAD_SLDPRT_CORPUS): skipped");
        return None;
    };
    let part = mitcad_sldprt::PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("a configuration");
    let design =
        mitcad_sldprt::history::design_of(&part, active.id, "ftc 9").expect("a feature tree");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let mut cylinders = Vec::new();
    for b in &part
        .bodies(active.id, &mitcad_xt::Options::default())
        .bodies
    {
        assert!(b.body.transform.is_none());
        for f in &b.body.faces {
            if let Some(mitcad_asm::brep::Surface::Cone {
                origin,
                axis,
                radius,
                half_angle,
                ..
            }) = b.body.surfaces.get(f.surface)
                && *half_angle == 0.0
            {
                let a = [axis[0], axis[1], axis[2]];
                let n = dot(a, a).sqrt();
                cylinders.push(([origin[0], origin[1], origin[2]], a.map(|v| v / n), *radius));
            }
        }
    }
    Some((design, items, cylinders))
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn numbers(v: &Value) -> [f64; 3] {
    let a = v.as_array().expect("three numbers");
    std::array::from_fn(|i| a[i].as_f64().expect("a number"))
}

/// The seed hole's centres (mm), its radius (mm) and its axis.
fn hole(seed: &Value) -> (Vec<[f64; 3]>, f64, [f64; 3]) {
    let d = &seed["detail"];
    let centres = d["_f3d_positions"]
        .as_array()
        .expect("positions")
        .iter()
        .map(|p| numbers(p).map(|v| v * 10.0))
        .collect();
    let radius = d["holeDiameter"]["value"].as_f64().expect("a diameter") * 5.0;
    (centres, radius, numbers(&d["_ipt_direction"]))
}

/// Every point is the centre of a hole of the stored bodies: on the axis
/// of a stored cylindrical face of `radius` along `axis` (within 1 µm).
fn on_stored_holes(points: &[[f64; 3]], radius: f64, axis: [f64; 3], cylinders: &[Cylinder]) {
    for p in points {
        let found = cylinders.iter().any(|(o, a, r)| {
            let w: [f64; 3] = std::array::from_fn(|i| p[i] - o[i]);
            (r - radius).abs() < 1e-3
                && dot(*a, axis).abs() > 1.0 - 1e-9
                && dot(cross(w, *a), cross(w, *a)).sqrt() < 1e-3
        });
        assert!(found, "no stored hole of radius {radius} mm at {p:?}");
    }
}

/// A linear pattern's copies (mm) of `centres`.
fn linear_copies(d: &Value, centres: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let step = |q: &str, s: &str, v: &str| {
        let n = d[q]["value"].as_f64().map_or(1, |n| n as usize);
        let s = d[s]["value"].as_f64().unwrap_or(0.0) * 10.0;
        let v = if d[v].is_null() {
            [0.0; 3]
        } else {
            numbers(&d[v])
        };
        (n, v.map(|x| x * s))
    };
    let (n1, s1) = step("quantityOne", "distanceOne", "directionOne");
    let (n2, s2) = step("quantityTwo", "distanceTwo", "directionTwo");
    let mut out = Vec::new();
    for c in centres {
        for i in 0..n1 {
            for j in 0..n2 {
                out.push(std::array::from_fn(|k| {
                    c[k] + i as f64 * s1[k] + j as f64 * s2[k]
                }));
            }
        }
    }
    out
}

/// A circular pattern's copies (mm) of `centres`: turned the positive way
/// about its axis.
fn circular_copies(d: &Value, centres: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let n = d["quantity"]["value"].as_f64().expect("a count") as usize;
    let total = d["totalAngle"]["value"].as_f64().expect("an angle");
    let step = if (total - std::f64::consts::TAU).abs() < 1e-9 {
        total / n as f64
    } else {
        total / (n - 1) as f64
    };
    let g = &d["axis"]["geometry"];
    let o = numbers(&g["origin"]).map(|v| v * 10.0);
    let a = numbers(&g["direction"]);
    let mut out = Vec::new();
    for c in centres {
        let w: [f64; 3] = std::array::from_fn(|i| c[i] - o[i]);
        let along = dot(w, a);
        let r: [f64; 3] = std::array::from_fn(|i| w[i] - along * a[i]);
        let t = cross(a, r);
        for k in 0..n {
            let (s, cs) = (k as f64 * step).sin_cos();
            out.push(std::array::from_fn(|i| {
                o[i] + along * a[i] + cs * r[i] + s * t[i]
            }));
        }
    }
    out
}

/// The timeline item named `name`, translated.
fn item<'a>(design: &mitcad_sldprt::history::Design, items: &'a [Value], name: &str) -> &'a Value {
    let feature = design
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("{name} read"));
    assert!(feature.translated, "{name}: {:?}", feature.notes);
    items
        .iter()
        .find(|i| i["name"] == name)
        .unwrap_or_else(|| panic!("{name} on the timeline"))
}

/// The one feature a pattern copies: its name and type, on the timeline
/// before it.
fn copies(items: &[Value], pattern: &Value) -> (String, String) {
    let inputs = pattern["detail"]["inputEntities"]
        .as_array()
        .expect("inputs");
    assert_eq!(inputs.len(), 1, "{inputs:?}");
    let index = inputs[0]["timeline_index"].as_i64().expect("an index");
    assert!(index < pattern["index"].as_i64().expect("its index"));
    let seed = &items[usize::try_from(index).expect("an index")];
    assert_eq!(seed["name"], inputs[0]["name"]);
    (
        seed["name"].as_str().expect("a name").to_owned(),
        seed["objectType"].as_str().expect("a type").to_owned(),
    )
}

/// The item a pattern copies (its one input).
fn seed<'a>(items: &'a [Value], pattern: &Value) -> &'a Value {
    let index = pattern["detail"]["inputEntities"][0]["timeline_index"]
        .as_i64()
        .expect("an index");
    &items[usize::try_from(index).expect("an index")]
}

/// The pattern's copies of its seed hole are holes of the stored bodies.
fn copies_on_stored_holes(items: &[Value], pattern: &Value, cylinders: &[Cylinder]) {
    let (centres, radius, axis) = hole(seed(items, pattern));
    let d = &pattern["detail"];
    let copies = if pattern["objectType"] == "CircularPatternFeature" {
        circular_copies(d, &centres)
    } else {
        linear_copies(d, &centres)
    };
    assert!(copies.len() > centres.len());
    on_stored_holes(&copies, radius, axis, cylinders);
}

fn close(v: &Value, want: f64) {
    let got = v.as_f64().unwrap_or(f64::NAN);
    assert!((got - want).abs() < 1e-9, "{got} is not {want}");
}

fn vector(v: &Value, want: [f64; 3]) {
    let got = v.as_array().expect("a vector");
    assert_eq!(got.len(), 3);
    for (g, w) in got.iter().zip(want) {
        close(g, w);
    }
}

/// LPattern1: the 15/64 in hole in the plate's corner, 2 × 2 at 165.1 mm
/// along x and 215.9 mm against z (its second direction's edge reversed).
#[test]
fn ftc_9_lpattern1() {
    let Some((design, items, cylinders)) = ftc_9() else {
        return;
    };
    let p = item(&design, &items, "LPattern1");
    copies_on_stored_holes(&items, p, &cylinders);
    assert_eq!(p["objectType"], "RectangularPatternFeature");
    assert_eq!(
        copies(&items, p),
        (
            "15/64 (0.23438) Diameter Hole1".to_owned(),
            "HoleFeature".to_owned()
        )
    );
    let d = &p["detail"];
    close(&d["quantityOne"]["value"], 2.0);
    close(&d["distanceOne"]["value"], 16.51);
    vector(&d["directionOne"], [1.0, 0.0, 0.0]);
    close(&d["quantityTwo"]["value"], 2.0);
    close(&d["distanceTwo"]["value"], 21.59);
    vector(&d["directionTwo"], [0.0, 0.0, -1.0]);
}

/// LPattern2: the first 1/4 in hole, three along x at 19.05 mm.
#[test]
fn ftc_9_lpattern2() {
    let Some((design, items, cylinders)) = ftc_9() else {
        return;
    };
    let p = item(&design, &items, "LPattern2");
    copies_on_stored_holes(&items, p, &cylinders);
    assert_eq!(p["objectType"], "RectangularPatternFeature");
    assert_eq!(
        copies(&items, p),
        (
            "1/4 (0.25) Diameter Hole2".to_owned(),
            "HoleFeature".to_owned()
        )
    );
    let d = &p["detail"];
    close(&d["quantityOne"]["value"], 3.0);
    close(&d["distanceOne"]["value"], 1.905);
    vector(&d["directionOne"], [1.0, 0.0, 0.0]);
    assert!(d.get("quantityTwo").is_none());
}

/// CirPattern1: the first 5/32 in hole, three at 45° about the vertical
/// line through (50.8, 12.7) mm, turning from -z towards +x.
#[test]
fn ftc_9_cirpattern1() {
    let Some((design, items, cylinders)) = ftc_9() else {
        return;
    };
    let p = item(&design, &items, "CirPattern1");
    copies_on_stored_holes(&items, p, &cylinders);
    assert_eq!(p["objectType"], "CircularPatternFeature");
    assert_eq!(
        copies(&items, p),
        (
            "5/32 (0.15625) Diameter Hole1".to_owned(),
            "HoleFeature".to_owned()
        )
    );
    let d = &p["detail"];
    close(&d["quantity"]["value"], 3.0);
    close(&d["totalAngle"]["value"], std::f64::consts::FRAC_PI_2);
    let axis = &d["axis"]["geometry"];
    let origin = axis["origin"].as_array().expect("an origin");
    close(&origin[0], 5.08);
    close(&origin[2], 1.27);
    // The positive way about -y: from -z towards +x.
    vector(&axis["direction"], [0.0, -1.0, 0.0]);
}

/// CTC 2's first sketch (mitcad#5448): the lines its right and top planes
/// project into it come in as construction lines that stay where the
/// planes are (reference curves), and the sketch carries its side walls'
/// distances to the vertical one (250 and 175 mm); no entity of the sketch
/// is left not read.
#[test]
fn ctc_2_sketch_keeps_its_distances_to_the_projected_axis() {
    let Some(path) = nist_model("nist_ctc_02") else {
        eprintln!("NIST CTC 2 not found (MITCAD_SLDPRT_NIST, MITCAD_SLDPRT_CORPUS): skipped");
        return;
    };
    let part = mitcad_sldprt::PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("a configuration");
    let design =
        mitcad_sldprt::history::design_of(&part, active.id, "ctc 2").expect("a feature tree");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let sketch = item(&design, &items, "Sketch1");
    let detail = &sketch["detail"];
    let curves = detail["curves"].as_array().expect("curves");
    // The projected lines: the vertical one between (0, -5.5) and (0, 5.5)
    // cm, the horizontal one between (5.5, 0) and (-5.5, 0) cm.
    let projected: Vec<&Value> = curves.iter().filter(|c| c["isReference"] == true).collect();
    assert_eq!(projected.len(), 2, "{curves:#?}");
    for c in &projected {
        assert_eq!(c["type"], "SketchLine", "{c:#}");
        assert_eq!(c["isConstruction"], true, "{c:#}");
    }
    let x = |c: &Value, end: &str| c["geometry"][end][0].as_f64().expect("x");
    let vertical = projected
        .iter()
        .find(|c| x(c, "startPoint").abs() < 1e-9 && x(c, "endPoint").abs() < 1e-9)
        .unwrap_or_else(|| panic!("no vertical projected line: {projected:#?}"));
    let axis = vertical["id"].as_str().expect("an id");
    // The dimensions that name it, in the dump's centimetres.
    let dims = detail["dimensions"].as_array().expect("dimensions");
    let to_axis: Vec<f64> = dims
        .iter()
        .filter(|d| {
            d["refs"]
                .as_object()
                .is_some_and(|r| r.values().any(|v| v == axis))
        })
        .map(|d| d["value"].as_f64().expect("a value"))
        .collect();
    for want in [25.0, 17.5] {
        assert!(
            to_axis.iter().any(|v| (v - want).abs() < 1e-9),
            "no {want} cm to the axis {axis}: {to_axis:?} of {dims:#?}"
        );
    }
    let feature = design
        .features
        .iter()
        .find(|f| f.name == "Sketch1")
        .expect("the sketch's feature");
    assert!(
        feature.notes.iter().all(|n| !n.contains("not read")),
        "{:?}",
        feature.notes
    );
}

/// CTC 5's 29.21 mm sketch offset (mitcad#5533): its loop data keeps no
/// chains, and it comes in with its sources read by the points the data
/// stores. Its sources are the drawn line x = -25.4 mm between the two
/// construction lines y = ±69.85 mm (curves 3, 6 and 9 of Sketch3), its
/// results the U of construction lines 29.21 mm inside them (4, 7 and 8),
/// held by its dimension; the model edge's line converted into the sketch
/// under the drawn one (1) is a reference construction curve.
#[test]
fn ctc_5_offset_comes_in_with_its_sources() {
    let Some(path) = nist_model("nist_ctc_05") else {
        eprintln!("NIST CTC 5 not found (MITCAD_SLDPRT_NIST, MITCAD_SLDPRT_CORPUS): skipped");
        return;
    };
    let part = mitcad_sldprt::PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("a configuration");
    let design =
        mitcad_sldprt::history::design_of(&part, active.id, "ctc 5").expect("a feature tree");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let sketch = item(&design, &items, "Sketch3");
    let detail = &sketch["detail"];
    let curves = detail["curves"].as_array().expect("curves");
    assert_eq!(curves[1]["type"], "SketchLine", "{:#}", curves[1]);
    assert_eq!(curves[1]["isReference"], true, "{:#}", curves[1]);
    assert_eq!(curves[1]["isConstruction"], true, "{:#}", curves[1]);
    let constraints = detail["constraints"].as_array().expect("constraints");
    let offsets: Vec<&Value> = constraints
        .iter()
        .filter(|c| c["type"] == "OffsetConstraint")
        .collect();
    assert_eq!(offsets.len(), 1, "{constraints:#?}");
    let props = &offsets[0]["props"];
    let names = |key: &str| -> Vec<String> {
        let mut list: Vec<String> = props[key]
            .as_array()
            .expect("curves")
            .iter()
            .map(|v| v.as_str().expect("a curve").to_owned())
            .collect();
        list.sort();
        list
    };
    assert_eq!(names("parentCurves"), ["c3", "c6", "c9"]);
    assert_eq!(names("childCurves"), ["c4", "c7", "c8"]);
    let dimension = props["dimension"].as_str().expect("its dimension");
    let dims = detail["dimensions"].as_array().expect("dimensions");
    let d = dims
        .iter()
        .find(|d| d["id"] == dimension)
        .unwrap_or_else(|| panic!("{dimension} among {dims:#?}"));
    assert_eq!(d["type"], "SketchOffsetCurvesDimension");
    assert_eq!(d["isDriving"], true);
    let value = d["value"].as_f64().expect("a value");
    assert!((value - 2.921).abs() < 1e-9, "{value}");
}

/// A NIST model's design and timeline items, or None (skipped).
fn design_of(key: &str) -> Option<(mitcad_sldprt::history::Design, Vec<Value>)> {
    let Some(path) = nist_model(key) else {
        eprintln!("{key} not found (MITCAD_SLDPRT_NIST, MITCAD_SLDPRT_CORPUS): skipped");
        return None;
    };
    let part = mitcad_sldprt::PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, key).expect("a feature tree");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    Some((design, items))
}

/// Every edge reference under a feature's detail.
fn edges_in(v: &Value, out: &mut Vec<Value>) {
    match v {
        Value::Object(m) if m.get("kind") == Some(&Value::from("edge")) => out.push(v.clone()),
        Value::Object(m) => m.values().for_each(|v| edges_in(v, out)),
        Value::Array(a) => a.iter().for_each(|v| edges_in(v, out)),
        _ => {}
    }
}

/// The edges a fillet rounds (cm).
fn fillet_edges(key: &str, name: &str) -> Option<Vec<Value>> {
    let (design, items) = design_of(key)?;
    let mut out = Vec::new();
    edges_in(&item(&design, &items, name)["detail"], &mut out);
    Some(out)
}

/// Whether the edges' lengths (cm) are these (each with how many times).
fn assert_lengths(edges: &[Value], want: &[(f64, usize)]) {
    let lengths: Vec<f64> = edges
        .iter()
        .map(|e| e["length"].as_f64().expect("a length"))
        .collect();
    for &(l, n) in want {
        let found = lengths.iter().filter(|x| (*x - l).abs() < 1e-4).count();
        assert_eq!(found, n, "{l} cm: {lengths:?}");
    }
    let total: usize = want.iter().map(|w| w.1).sum();
    assert_eq!(lengths.len(), total, "{lengths:?}");
}

/// CTC 1's Fillet1 (mitcad#2930): the eight edges of its four corner
/// pockets' floors, each short one from the pocket's rounded corner an
/// earlier feature made (25 mm; they had no length) to the long one.
#[test]
fn ctc_1_fillet1_starts_on_the_rounded_corners() {
    if let Some(edges) = fillet_edges("nist_ctc_01", "Fillet1") {
        assert_lengths(&edges, &[(2.5, 4), (15.0, 4)]);
    }
}

/// FTC 10's Fillet2 (mitcad#2930): the plate's four upright edges from its
/// foot to its corners and the four round its top, a ball in each corner.
#[test]
fn ftc_10_fillet2_runs_to_the_plate_s_corners() {
    if let Some(edges) = fillet_edges("nist_ftc_10", "Fillet2") {
        assert_lengths(&edges, &[(1.7, 4), (5.0, 2), (7.8, 2)]);
    }
}

/// The ends of edges that no other edge ends at (cm).
fn loose_ends(edges: &[Value]) -> Vec<[f64; 3]> {
    let point = |e: &Value, end: &str| -> [f64; 3] {
        std::array::from_fn(|i| e[end][i].as_f64().expect("a point"))
    };
    let ends: Vec<(usize, [f64; 3])> = edges
        .iter()
        .enumerate()
        .flat_map(|(k, e)| [(k, point(e, "start_point")), (k, point(e, "end_point"))])
        .collect();
    ends.iter()
        .filter(|(k, p)| {
            !ends
                .iter()
                .any(|(j, q)| j != k && (0..3).all(|i| (p[i] - q[i]).abs() < 1e-4))
        })
        .map(|(_, p)| *p)
        .collect()
}

/// FTC 10's Fillet1 (mitcad#2930): 57 edges, four of them the upright inner
/// corners of its ends, rounded together with the loops round them. The
/// loops ran to those corners, not to the uprights' own blends, and the 14
/// pieces the blend runs round another one of its own rounded no edge. The
/// edges end where another of them does, but for the uprights' feet and the
/// two that run out into a notch.
#[test]
fn ftc_10_fillet1_runs_to_the_corners_its_own_uprights_filled() {
    let Some(edges) = fillet_edges("nist_ftc_10", "Fillet1") else {
        return;
    };
    assert_eq!(edges.len(), 57, "{edges:#?}");
    let loose = loose_ends(&edges);
    let want = [
        [-7.0, 0.0, -1.95],
        [-7.0, 0.0, 1.95],
        [4.0, 2.3, 3.75],
        [5.5, 2.3, 3.75],
        [7.0, 0.0, -1.95],
        [7.0, 0.0, 1.95],
    ];
    assert_eq!(loose.len(), want.len(), "{loose:?}");
    for q in want {
        let near = |p: &[f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-3);
        assert!(loose.iter().any(near), "{q:?}: {loose:?}");
    }
    let of_length = |cm: f64| {
        let near = |e: &&Value| (e["length"].as_f64().expect("a length") - cm).abs() < 1e-3;
        edges.iter().filter(near).count()
    };
    // The straight top edges of its ends, the half circles beside them, and
    // the curve two crossing cylinders meet in, over their upper side.
    assert_eq!(of_length(3.9), 2, "{edges:#?}");
    assert_eq!(of_length(0.9 * std::f64::consts::PI), 4, "{edges:#?}");
    assert_eq!(of_length(1.9776), 1, "{edges:#?}");
    let over = |e: &&Value| {
        let mid = |i: usize| e["mid_point"][i].as_f64().expect("a point");
        (mid(0) - 1.92907).abs() < 1e-3 && (mid(1) - 2.9).abs() < 1e-3 && mid(2).abs() < 1e-3
    };
    assert_eq!(edges.iter().filter(over).count(), 1, "{edges:#?}");
}

/// FTC 6's Fillet2 (mitcad#2930): 22 edges, two of them the circles in which
/// a rod runs into a ball (1.143 cm of radius, as at the rods' feet).
#[test]
fn ftc_6_fillet2_has_the_circles_of_its_rods_on_the_balls() {
    if let Some(edges) = fillet_edges("nist_ftc_06", "Fillet2") {
        let round = |radius: f64| radius * std::f64::consts::TAU;
        assert_lengths(
            &edges,
            &[
                (round(1.143), 4),
                (round(1.5875), 2),
                (2.54, 9),
                (30.48, 1),
                (6.604, 2),
                (13.97, 2),
                (10.16, 2),
            ],
        );
    }
}

/// FTC 6's Revolve2 (mitcad#2930) turns a ball that touches no body before
/// it, which the next extrusion joins to the plate: the part's additions
/// say that they make a body of their own then, its first one is a new
/// body anyway.
#[test]
fn ftc_6_s_additions_make_a_body_where_they_touch_none() {
    let Some((design, items)) = design_of("nist_ftc_06") else {
        return;
    };
    for name in ["Revolve2", "Boss-Extrude5"] {
        let detail = &item(&design, &items, name)["detail"];
        assert_eq!(detail["operation"], "JoinFeatureOperation", "{detail:#}");
        assert_eq!(detail["_join_or_new_body"], true, "{detail:#}");
    }
    let first = &item(&design, &items, "Boss-Extrude1")["detail"];
    assert_eq!(first["operation"], "NewBodyFeatureOperation", "{first:#}");
    assert!(first["_join_or_new_body"].is_null(), "{first:#}");
}

/// FTC 8's Fillet8 (mitcad#2930): a pocket's four upright edges and the
/// four round its floor, a ball in each corner.
#[test]
fn ftc_8_fillet8_runs_to_the_pocket_s_corners() {
    if let Some(edges) = fillet_edges("nist_ftc_08", "Fillet8") {
        assert_lengths(&edges, &[(1.016, 4), (22.27072, 2), (31.16072, 2)]);
    }
}

/// CTC 5's Fillet1 (mitcad#2930): 25 edges in chains of straight, circular
/// and curved ones (where its cylinders cross) with mitres and balls in
/// their corners. Every edge ends where another one of them does, but for
/// the four that run out on the part's end faces.
#[test]
fn ctc_5_fillet1_s_edges_meet_in_its_corners() {
    let Some(edges) = fillet_edges("nist_ctc_05", "Fillet1") else {
        return;
    };
    assert_eq!(edges.len(), 25, "{edges:#?}");
    let point = |e: &Value, end: &str| -> [f64; 3] {
        std::array::from_fn(|i| e[end][i].as_f64().expect("a point"))
    };
    let ends: Vec<(usize, [f64; 3])> = edges
        .iter()
        .enumerate()
        .flat_map(|(k, e)| [(k, point(e, "start_point")), (k, point(e, "end_point"))])
        .collect();
    let meets = |k: usize, p: [f64; 3]| {
        ends.iter().any(|&(j, q)| {
            (j != k || edges[k]["geometry"]["type"] == "Circle3D")
                && (0..3).all(|i| (p[i] - q[i]).abs() < 1e-4)
        })
    };
    let loose: Vec<_> = ends.iter().filter(|(k, p)| !meets(*k, *p)).collect();
    assert_eq!(loose.len(), 4, "{loose:?}");
    for (_, p) in loose {
        assert!((p[0].abs() - 26.3525).abs() < 1e-4, "{p:?}");
    }
}

/// FTC 9's base sketch (mitcad#2930): the thin line from (-95.25, -117.475)
/// to (74.6125, -139.7) mm it was laid out with, which cut a sliver off
/// the outline at the corner its Fillet1 rounds, is construction geometry;
/// the outline is not.
#[test]
fn ftc_9_sketch1_s_drawing_aids_are_construction_lines() {
    let Some((design, items, _)) = ftc_9() else {
        return;
    };
    let curves = item(&design, &items, "Sketch1")["detail"]["curves"]
        .as_array()
        .expect("curves")
        .clone();
    let at = |c: &Value, end: &str, p: [f64; 2]| {
        (0..2).all(|i| {
            c["geometry"][end][i]
                .as_f64()
                .is_some_and(|x| (x - p[i]).abs() < 1e-6)
        })
    };
    let (a, b) = ([-9.525, -11.7475], [7.46125, -13.97]);
    let aid = curves
        .iter()
        .find(|c| {
            (at(c, "startPoint", a) && at(c, "endPoint", b))
                || (at(c, "startPoint", b) && at(c, "endPoint", a))
        })
        .unwrap_or_else(|| panic!("no such line: {curves:#?}"));
    assert_eq!(aid["isConstruction"], true, "{aid:#}");
    let drawn = curves
        .iter()
        .filter(|c| c["isConstruction"] != true)
        .count();
    assert!(drawn >= 4, "{curves:#?}");
}

/// The split lines of CTC 2, CTC 4 and FTC 8 (mitcad#2930): the faces they
/// split, a point on each piece, and the sketch whose circle (or lines) lies
/// along the edges they made; and no feature of an unknown type left.
#[test]
fn split_lines_take_their_sketch_and_faces() {
    for (key, sketch, pieces) in [
        ("nist_ctc_02", "Sketch38", 2),
        ("nist_ctc_04", "Sketch27", 2),
        ("nist_ftc_08", "Sketch28", 3),
    ] {
        let Some((design, items)) = design_of(key) else {
            continue;
        };
        let split = item(&design, &items, "Split Line1");
        assert_eq!(split["objectType"], "SplitFaceFeature", "{key}: {split:#}");
        let detail = &split["detail"];
        assert_eq!(detail["splittingTool"][0]["sketch"], sketch, "{key}");
        assert_eq!(
            detail["facesToSplit"].as_array().map(Vec::len),
            Some(pieces),
            "{key}: {detail:#}"
        );
        let unknown: Vec<&str> = design
            .features
            .iter()
            .filter(|f| f.notes.iter().any(|n| n.contains("unknown type")))
            .map(|f| f.name.as_str())
            .collect();
        assert!(unknown.is_empty(), "{key}: {unknown:?}");
    }
}

/// FTC 6's Rib1 (mitcad#2930): two lines of the sketch before it, 25.4 mm
/// thick about the sketch's plane, up to the body, its ends as drawn.
#[test]
fn ftc_6_rib1_grows_from_its_sketch() {
    let Some((design, items)) = design_of("nist_ftc_06") else {
        return;
    };
    let rib = item(&design, &items, "Rib1");
    assert_eq!(rib["objectType"], "RibFeature", "{rib:#}");
    let detail = &rib["detail"];
    let curves = detail["ribCurves"].as_array().expect("curves");
    assert_eq!(curves.len(), 2, "{detail:#}");
    let sketch = curves[0]["entity"]["sketch_timeline_index"].as_i64();
    let named = items.iter().find(|i| i["index"].as_i64() == sketch);
    assert_eq!(named.expect("its sketch")["name"], "Sketch3");
    close(&detail["thickness"]["value"], 2.54);
    assert_eq!(detail["thicknessLocation"], "symmetric");
    assert_eq!(detail["extent"]["type"], "to_next");
    assert_eq!(detail["extendEnds"], false);
}

/// CTC 2's and FTC 7's stored bodies (mitcad#2930): every face's surface is
/// read (CTC 2: fillets round two whole ellipses, whose extent was not
/// known).
#[test]
fn ctc_2_and_ftc_7_s_stored_bodies_are_read_whole() {
    for (key, faces) in [("nist_ctc_02", Some(488)), ("nist_ftc_07", None)] {
        let Some(path) = nist_model(key) else {
            eprintln!("{key} not found (MITCAD_SLDPRT_NIST, MITCAD_SLDPRT_CORPUS): skipped");
            continue;
        };
        let part = mitcad_sldprt::PartFile::open(&path).expect("the part opens");
        let active = part.active().expect("a configuration");
        let read = part.bodies(active.id, &mitcad_xt::Options::default());
        assert!(read.errors.is_empty(), "{key}: {:?}", read.errors);
        assert_eq!(read.bodies.len(), 1, "{key}");
        let body = &read.bodies[0];
        assert!(body.issues.is_empty(), "{key}: {:?}", body.issues);
        // (Two of CTC 2's were left out before.)
        if let Some(faces) = faces {
            assert_eq!(body.body.faces.len(), faces, "{key}");
        }
    }
}

/// CTC 3's Move Face2 (mitcad#2930): two walls of Cut-Extrude1, on
/// z = 111.125 mm by its sketch, moved 5.08 mm along z.
#[test]
fn ctc_3_move_face2_moves_two_walls_of_the_cut() {
    let Some((design, items)) = design_of("nist_ctc_03") else {
        return;
    };
    let moved = item(&design, &items, "Move Face2");
    assert_eq!(moved["objectType"], "MoveFaceFeature", "{moved:#}");
    let detail = &moved["detail"];
    let faces = detail["faces"].as_array().expect("faces");
    assert_eq!(faces.len(), 2, "{detail:#}");
    for f in faces {
        let z = f["point_on_face"][2].as_f64().expect("a point");
        assert!((z - 11.1125).abs() < 1e-6, "{detail:#}");
    }
    for (row, want) in [(0, 0.0), (1, 0.0), (2, 0.508)] {
        let got = detail["transform"][row][3].as_f64().expect("a motion");
        assert!((got - want).abs() < 1e-6, "{detail:#}");
    }
}

/// FTC 6's Boss-Extrude1 and CTC 2's Boss-Extrude7 (mitcad#2930) run both
/// ways from their sketches, 152.4 mm and 40 mm each way, as their stored
/// end faces lie; FTC 6's Boss-Extrude2 runs one way.
#[test]
fn extrusions_both_ways_keep_their_second_depth() {
    for (key, name, depth) in [
        ("nist_ftc_06", "Boss-Extrude1", 15.24),
        ("nist_ctc_02", "Boss-Extrude7", 4.0),
    ] {
        let Some((design, items)) = design_of(key) else {
            continue;
        };
        let detail = &item(&design, &items, name)["detail"];
        assert_eq!(
            detail["extentType"], "TwoSidesFeatureExtentType",
            "{key}: {detail:#}"
        );
        for side in ["extentOne", "extentTwo"] {
            close(&detail[side]["distance"]["value"], depth);
        }
        if key == "nist_ftc_06" {
            let one_way = &item(&design, &items, "Boss-Extrude2")["detail"];
            assert_eq!(one_way["extentType"], "OneSideFeatureExtentType");
        }
    }
}

/// FTC 10's Sketch4 holds the outlines of two bosses (mitcad#2930): its
/// first use, Boss-Extrude4, lists the slot (8 mm high), its later one,
/// Boss-Extrude5, the rectangle (4 mm). Cut-Extrude2's span keeps two lists,
/// the first with one of the two slots it cuts, the last with both.
#[test]
fn ftc_10_s_extrusions_list_their_own_outlines() {
    let Some((design, items)) = design_of("nist_ftc_10") else {
        return;
    };
    let curves = |profiles: &Value| -> Vec<Vec<u64>> {
        let profiles = profiles.as_array().expect("profiles");
        profiles
            .iter()
            .map(|p| {
                let loops = p["loops"].as_array().expect("loops");
                assert_eq!(loops.len(), 1, "{p:#}");
                let mut of: Vec<u64> = loops[0]["curves"]
                    .as_array()
                    .expect("curves")
                    .iter()
                    .map(|c| c["primary"].as_u64().expect("a curve"))
                    .collect();
                of.sort_unstable();
                of
            })
            .collect()
    };
    let first = &item(&design, &items, "Boss-Extrude4")["detail"];
    let check = &first["_profile_listed_check"];
    assert_eq!(check["kind"], "regions", "{first:#}");
    assert_eq!(curves(&check["value"]), [[1, 2, 12, 13]], "{first:#}");
    let later = &item(&design, &items, "Boss-Extrude5")["detail"];
    assert_eq!(later["_profile_listed"], "regions", "{later:#}");
    assert_eq!(
        curves(&later["_f3d_profile_loops"]),
        [[7, 8, 9, 10]],
        "{later:#}"
    );
    let cut = &item(&design, &items, "Cut-Extrude2")["detail"];
    let regions = |key: &str| cut[key]["value"].as_array().map(Vec::len);
    assert_eq!(regions("_profile_listed_check"), Some(1), "{cut:#}");
    assert_eq!(regions("_profile_listed_fuller"), Some(2), "{cut:#}");
}

/// FTC 10's through holes (mitcad#2930): three of its features end in a
/// bore across them, each hole cut to that bore's middle, past the depth its
/// size gives (where its axis meets the bore), without a drill point; the
/// counterbored ones leave by a flat face at their size. Its blind holes
/// keep their size and their drill point.
#[test]
fn ftc_10_s_through_holes_run_into_the_bores_across_them() {
    let Some((design, items)) = design_of("nist_ftc_10") else {
        return;
    };
    for (name, holes, depth) in [
        ("#2 Clearance Hole1", 8, 0.6),
        ("#5 Clearance Hole1", 3, 1.3),
        ("#5 Clearance Hole2", 3, 1.2),
        ("CBORE for #00 Binding Head Machine Screw1", 4, 7.5),
    ] {
        let hole = &item(&design, &items, name)["detail"];
        let read = hole["extentDefinition"]["distance"]["value"].as_f64();
        assert!(
            read.is_some_and(|d| (d - depth).abs() < 1e-5),
            "{name}: {read:?}, not {depth}"
        );
        close(&hole["tipAngle"]["value"], std::f64::consts::PI);
        let centres = hole["_f3d_positions"].as_array().map(Vec::len);
        assert_eq!(centres, Some(holes), "{name}: {hole:#}");
    }
    for (name, depth) in [("#10 Clearance Hole1", 3.5), ("#2 Clearance Hole2", 1.2)] {
        let hole = &item(&design, &items, name)["detail"];
        close(&hole["extentDefinition"]["distance"]["value"], depth);
        close(&hole["tipAngle"]["value"], 118f64.to_radians());
    }
}

/// FTC 10's Body-Move/Copy1 (mitcad#2930) moves the body Boss-Extrude1 made
/// 62.5 mm along x: its record names that extrusion's faces, while the
/// stored body's corners are later features'.
#[test]
fn ftc_10_s_moved_body_is_its_first_extrusion_s() {
    let Some((design, items)) = design_of("nist_ftc_10") else {
        return;
    };
    let extrusion = item(&design, &items, "Boss-Extrude1");
    let moved = item(&design, &items, "Body-Move/Copy1");
    let detail = &moved["detail"];
    assert_eq!(detail["_copy"], false, "{detail:#}");
    let body = &detail["inputEntities"][0]["_f3d"];
    assert_eq!(body["producer"], extrusion["index"], "{detail:#}");
    close(&detail["transform"][0][3], 6.25);
}
