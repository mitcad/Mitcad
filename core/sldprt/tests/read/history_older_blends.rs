// SPDX-License-Identifier: MIT
//! The fillets, chamfer and shell of the reporter's parts of GitHub
//! mitcad/Mitcad#1840 (mitcad#5923), saved in 2006 (`_MO_VERSION_3100`)
//! with Japanese default names, their trees in their model streams
//! (mitcad#5441). In the reporter's ZIP attachment in `github-1840/` under
//! `MITCAD_MITCAD_REPORTED`, the archive and each part found by their
//! content ids. Skipped without the variable or the folder.
//!
//! - The first part: the block of 50 × 50 × 30 mm with its 20 mm through
//!   hole (GitHub #1657's), its four upright edges rounded with 10 mm, the
//!   loop of its front face's edges with 2 mm, the loop of its back face's
//!   edges chamfered 2 mm at 45°, then a sketch and a cut 10 mm deep.
//! - The second part: the first one shelled 2 mm inwards, its back face
//!   removed.
//! - The third part: a sheet metal base flange and a sketched bend
//!   (mitcad#6212).
//!
//! Before, the 2 mm fillet's straight edges, which ran into the circles
//! the 10 mm fillet left tangent to them, were not found on the stored
//! bodies, and no face record of a part of 2006 named a stored face (two
//! zero words between an entry's stamp and its place): the shell's removed
//! face was not found. The history was not replayed, and the stored bodies
//! came in alone. The import's replay of the three:
//! `cli.sldprt_history_older_blends`
//! (`tools/cli/sldprt-history-older-blends-test.py`).

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use serde_json::Value;

const FOLDER: &str = "github-1840";
const ARCHIVE_ID: &str = "2ca894ca";
const FILLETED_ID: &str = "cec3e2a4";
const SHELLED_ID: &str = "d680263b";
const SHEET_ID: &str = "7c50d4fe";

/// The part `id` from the reporter's ZIP attachment, or None after the
/// skip line.
fn reported_part(id: &str) -> Option<Vec<u8>> {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return None;
    };
    let folder = PathBuf::from(root).join(FOLDER);
    if !folder.is_dir() {
        eprintln!("no folder {}: skipped", folder.display());
        return None;
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        })
        .collect();
    files.sort();
    for path in files {
        let bytes = std::fs::read(&path).expect("the archive is readable");
        if !Sha256::of(&bytes).to_string().starts_with(ARCHIVE_ID) {
            continue;
        }
        let archive = mitcad_zip::Archive::new(bytes).expect("the report archive opens");
        for entry in archive
            .entries()
            .iter()
            .filter(|e| !e.is_dir() && mitcad_sldprt::is_part_path(Path::new(&e.name)))
        {
            let part = archive.read(entry).expect("the part entry is readable");
            if Sha256::of(&part).to_string().starts_with(id) {
                return Some(part);
            }
        }
        panic!("the archive {ARCHIVE_ID} holds no part {id}");
    }
    eprintln!("no archive {ARCHIVE_ID} in {}: skipped", folder.display());
    None
}

fn design(bytes: Vec<u8>) -> mitcad_sldprt::history::Design {
    let part = PartFile::parse(bytes).expect("the part opens");
    assert_eq!(part.container.version(), Some(3100));
    let active = part.active().expect("the part has a configuration");
    assert!(mitcad_sldprt::history::tree_stream(&part, active.id).is_some());
    mitcad_sldprt::history::design_of(&part, active.id, "part").expect("the part's tree is read")
}

fn listed(design: &mitcad_sldprt::history::Design) -> Vec<String> {
    design
        .features
        .iter()
        .map(|f| {
            format!(
                "{} ({}{}): {}",
                f.name,
                f.kind.name(),
                if f.translated { "" } else { ", not translated" },
                f.notes.join("; ")
            )
        })
        .collect()
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array()
        .expect("numbers")
        .iter()
        .map(|x| x.as_f64().expect("a number"))
        .collect()
}

/// Within a micrometre (the dump's lengths are in cm).
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4
}

fn parameter(v: &Value) -> f64 {
    v["value"].as_f64().expect("a parameter's value")
}

/// The edges of a blend item's one edge set: its straight edges' ends and
/// its arcs' centres and radii (cm).
#[allow(clippy::type_complexity)]
fn blend_edges(item: &Value) -> (Vec<([f64; 3], [f64; 3])>, Vec<([f64; 3], f64)>) {
    let sets = item["detail"]["edgeSets"].as_array().expect("edge sets");
    assert_eq!(sets.len(), 1, "{item:#}");
    let mut lines = Vec::new();
    let mut arcs = Vec::new();
    for e in sets[0]["edges"].as_array().expect("edges") {
        let g = &e["geometry"];
        let p = |v: &Value| {
            let n = numbers(v);
            [n[0], n[1], n[2]]
        };
        match g["type"].as_str() {
            Some("Line3D") => lines.push((p(&g["startPoint"]), p(&g["endPoint"]))),
            Some("Arc3D") => arcs.push((p(&g["center"]), g["radius"].as_f64().expect("a radius"))),
            other => panic!("an edge of type {other:?}: {e:#}"),
        }
    }
    (lines, arcs)
}

/// The block's corners (cm): the square of 50 mm from the origin.
fn corner(x: f64, y: f64) -> bool {
    [0.0, 5.0].iter().any(|c| near(x, *c)) && [0.0, 5.0].iter().any(|c| near(y, *c))
}

/// A loop of a face round the block at height `z` (cm) after its upright
/// edges were rounded with 10 mm: four straight edges of 30 mm between
/// the rounds, each on a side, and four quarter circles of 10 mm about
/// the rounds' axes.
fn assert_rounded_loop(lines: &[([f64; 3], [f64; 3])], arcs: &[([f64; 3], f64)], z: f64) {
    assert_eq!(lines.len(), 4, "{lines:?}");
    for (a, b) in lines {
        assert!(near(a[2], z) && near(b[2], z), "{a:?} {b:?}");
        let length = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
        assert!(near(length, 3.0), "{a:?} {b:?}");
        // On a side: x or y at 0 or 5 cm all along.
        let side = (near(a[0], b[0]) && [0.0, 5.0].iter().any(|c| near(a[0], *c)))
            || (near(a[1], b[1]) && [0.0, 5.0].iter().any(|c| near(a[1], *c)));
        assert!(side, "{a:?} {b:?}");
    }
    assert_eq!(arcs.len(), 4, "{arcs:?}");
    for (c, r) in arcs {
        assert!(near(*r, 1.0), "{c:?} {r}");
        assert!(near(c[2], z), "{c:?}");
        assert!(
            [1.0, 4.0].iter().any(|v| near(c[0], *v)) && [1.0, 4.0].iter().any(|v| near(c[1], *v)),
            "{c:?}"
        );
    }
}

/// The first part's blends and its later cut, as the second part keeps
/// them too; the items' names and order are the file's.
fn assert_blends(design: &mitcad_sldprt::history::Design, listed: &[String]) -> Vec<Value> {
    for name in ["ﾌｨﾚｯﾄ1", "ﾌｨﾚｯﾄ2", "面取り1"] {
        let f = design
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("{name} is not listed: {listed:#?}"));
        assert!(f.translated && f.notes.is_empty(), "{listed:#?}");
    }
    let counts = design.counts();
    assert_eq!(counts.get("sketch"), Some(&(3, 3)), "{listed:#?}");
    assert_eq!(counts.get("extrude"), Some(&(3, 3)), "{listed:#?}");
    assert_eq!(counts.get("fillet"), Some(&(2, 2)), "{listed:#?}");
    assert_eq!(counts.get("chamfer"), Some(&(1, 1)), "{listed:#?}");
    assert!(design.replayable(), "{listed:#?}");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let named: Vec<(&str, &str)> = items
        .iter()
        .map(|i| {
            (
                i["objectType"].as_str().unwrap_or_default(),
                i["name"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        named[..9],
        [
            ("Sketch", "ｽｹｯﾁ1"),
            ("ExtrudeFeature", "押し出し1"),
            ("Sketch", "ｽｹｯﾁ2"),
            ("ExtrudeFeature", "ｶｯﾄ - 押し出し1"),
            ("FilletFeature", "ﾌｨﾚｯﾄ1"),
            ("FilletFeature", "ﾌｨﾚｯﾄ2"),
            ("ChamferFeature", "面取り1"),
            ("Sketch", "ｽｹｯﾁ3"),
            ("ExtrudeFeature", "ｶｯﾄ - 押し出し2"),
        ],
        "{named:#?}"
    );
    for item in &items {
        assert!(item.get("isSuppressed").is_none(), "{item:#}");
    }
    // The 10 mm fillet: the four upright edges, from the back face (z = 0)
    // to the front face (z = 30 mm).
    let fillet = &items[4];
    let set = &fillet["detail"]["edgeSets"][0];
    assert_eq!(set["_type"], "ConstantRadiusFilletEdgeSet", "{fillet:#}");
    assert!(near(parameter(&set["radius"]), 1.0), "{fillet:#}");
    let (lines, arcs) = blend_edges(fillet);
    assert!(arcs.is_empty(), "{fillet:#}");
    assert_eq!(lines.len(), 4, "{fillet:#}");
    for (a, b) in &lines {
        assert!(
            corner(a[0], a[1]) && near(a[0], b[0]) && near(a[1], b[1]),
            "{fillet:#}"
        );
        let mut z = [a[2], b[2]];
        z.sort_by(f64::total_cmp);
        assert!(near(z[0], 0.0) && near(z[1], 3.0), "{fillet:#}");
    }
    // The 2 mm fillet round the front face's loop.
    let fillet = &items[5];
    let set = &fillet["detail"]["edgeSets"][0];
    assert_eq!(set["_type"], "ConstantRadiusFilletEdgeSet", "{fillet:#}");
    assert!(near(parameter(&set["radius"]), 0.2), "{fillet:#}");
    let (lines, arcs) = blend_edges(fillet);
    assert_rounded_loop(&lines, &arcs, 3.0);
    // The chamfer of 2 mm at 45° round the back face's loop.
    let chamfer = &items[6];
    let set = &chamfer["detail"]["edgeSets"][0];
    assert_eq!(
        set["_type"], "DistanceAndAngleChamferEdgeSet",
        "{chamfer:#}"
    );
    assert!(near(parameter(&set["distance"]), 0.2), "{chamfer:#}");
    assert!(
        (parameter(&set["angle"]) - std::f64::consts::FRAC_PI_4).abs() < 1e-9,
        "{chamfer:#}"
    );
    let (lines, arcs) = blend_edges(chamfer);
    assert_rounded_loop(&lines, &arcs, 0.0);
    // The later cut, 10 mm deep.
    let cut = &items[8]["detail"];
    assert_eq!(cut["operation"], "CutFeatureOperation", "{cut:#}");
    assert!(
        near(parameter(&cut["extentOne"]["distance"]), 1.0),
        "{cut:#}"
    );
    items
}

#[test]
fn a_2006_part_s_fillets_and_chamfer_are_read() {
    let Some(bytes) = reported_part(FILLETED_ID) else {
        return;
    };
    let design = design(bytes);
    let listed = listed(&design);
    eprintln!("{listed:#?}");
    assert_eq!(design.counts().len(), 4, "{listed:#?}");
    let items = assert_blends(&design, &listed);
    assert_eq!(items.len(), 9, "{items:#?}");
}

#[test]
fn a_2006_part_s_shell_opens_its_back_face() {
    let Some(bytes) = reported_part(SHELLED_ID) else {
        return;
    };
    let design = design(bytes);
    let listed = listed(&design);
    eprintln!("{listed:#?}");
    assert_eq!(design.counts().len(), 5, "{listed:#?}");
    assert_eq!(design.counts().get("shell"), Some(&(1, 1)), "{listed:#?}");
    let shell = design
        .features
        .iter()
        .find(|f| f.name == "ｼｪﾙ2")
        .unwrap_or_else(|| panic!("the shell is not listed: {listed:#?}"));
    // Its side seen on the stored bodies (no note that inwards is taken).
    assert!(shell.translated && shell.notes.is_empty(), "{listed:#?}");
    let items = assert_blends(&design, &listed);
    assert_eq!(items.len(), 10, "{items:#?}");
    let shell = &items[9];
    assert_eq!(shell["objectType"], "ShellFeature", "{shell:#}");
    assert_eq!(shell["name"], "ｼｪﾙ2", "{shell:#}");
    let detail = &shell["detail"];
    assert!(
        near(parameter(&detail["insideThickness"]), 0.2),
        "{shell:#}"
    );
    assert!(detail.get("outsideThickness").is_none(), "{shell:#}");
    assert_eq!(detail["isTangentChain"], false, "{shell:#}");
    // The back face only: every point it gives lies on the back plane
    // (z = 0), inside the block's square (its rim round the opening and
    // round the hole are pieces of that one face).
    let faces = detail["inputEntities"].as_array().expect("its faces");
    assert!(!faces.is_empty(), "{shell:#}");
    for f in faces {
        assert_eq!(f["kind"], "face", "{shell:#}");
        let p = numbers(&f["point_on_face"]);
        assert!(near(p[2], 0.0), "{shell:#}");
        assert!(
            (0.0..=5.0).contains(&p[0]) && (0.0..=5.0).contains(&p[1]),
            "{shell:#}"
        );
    }
}

/// The sheet metal part (mitcad#6212): its base flange, a plate of 100 x 20
/// mm, 1.5 mm thick (its underside renamed by the later bend, so that its
/// thickness was not read before), and its sketched bend, a fold of 90
/// degrees and 10 mm inside radius centred on the line from (30, 20) to
/// (40, 0) mm on the plate's top: the side towards the origin stays, the
/// other turns up. Its bend is part of it, no feature of its own.
#[test]
fn a_2006_sheet_metal_part_s_sketched_bend_is_a_fold() {
    let Some(bytes) = reported_part(SHEET_ID) else {
        return;
    };
    let design = design(bytes);
    let listed = listed(&design);
    eprintln!("{listed:#?}");
    let counts = design.counts();
    assert_eq!(counts.len(), 3, "{listed:#?}");
    assert_eq!(counts.get("sketch"), Some(&(2, 2)), "{listed:#?}");
    assert_eq!(counts.get("sheet metal"), Some(&(1, 1)), "{listed:#?}");
    assert_eq!(counts.get("sketched bend"), Some(&(1, 1)), "{listed:#?}");
    assert!(design.replayable(), "{listed:#?}");
    let items = design.dump["timeline"]["items"].as_array().expect("items");
    let types: Vec<&str> = items
        .iter()
        .map(|i| i["objectType"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        types,
        [
            "Sketch",
            "SheetMetalFaceFeature",
            "Sketch",
            "SheetMetalFoldFeature"
        ],
        "{listed:#?}"
    );
    for item in items {
        assert!(item.get("isSuppressed").is_none(), "{item:#}");
    }
    // The plate: 1.5 mm along its sketch's normal, the sheet metal node's
    // K-factor.
    let plate = &items[1]["detail"]["sheet"];
    assert_eq!(plate["kind"], "face", "{plate:#}");
    assert_eq!(plate["operation"], "NewBodyFeatureOperation", "{plate:#}");
    assert_eq!(plate["along_sketch_normal"], true, "{plate:#}");
    assert!(near(parameter(&plate["thickness"]), 0.15), "{plate:#}");
    let rules = &plate["rules"];
    assert!(near(parameter(&rules["thickness"]), 0.15), "{plate:#}");
    assert!(near(parameter(&rules["k_factor"]), 0.78), "{plate:#}");
    // The fold.
    let fold = &items[3]["detail"]["sheet"];
    assert_eq!(fold["kind"], "fold", "{fold:#}");
    assert_eq!(fold["position"], "bend_line", "{fold:#}");
    assert_eq!(fold["sketch"]["timeline_index"], 2, "{fold:#}");
    assert!(near(parameter(&fold["radius"]), 1.0), "{fold:#}");
    assert!(
        (parameter(&fold["angle"]) - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "{fold:#}"
    );
    // The bend's K-factor is the sheet's.
    assert!(fold.get("k_factor").is_none(), "{fold:#}");
    // Its line: through (30, 20) mm on the plate's top, towards (40, 0).
    let p = numbers(&fold["line"]["point"]);
    let d = numbers(&fold["line"]["direction"]);
    assert!(near(p[2], 0.15) && near(d[2], 0.0), "{fold:#}");
    let across = (3.0 - p[0]) * d[1] - (2.0 - p[1]) * d[0];
    assert!(near(across, 0.0), "{fold:#}");
    assert!(near(d[0] * -2.0, d[1]), "{fold:#}");
    let c = 1.0 / 5.0_f64.sqrt();
    let stays = numbers(&fold["stays"]);
    assert!(
        near(stays[0], -2.0 * c) && near(stays[1], -c) && near(stays[2], 0.0),
        "{fold:#}"
    );
    let turns = numbers(&fold["turns"]);
    assert!(
        near(turns[0], 0.0) && near(turns[1], 0.0) && near(turns[2], 1.0),
        "{fold:#}"
    );
}
