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
