// SPDX-License-Identifier: MIT
//! Survey point clouds (mitcad#3363), with the mock kernel, through the
//! API: a coloured binary PLY inserted from its path with All Points (every
//! point and colour kept in a point data file, the view given its display
//! sample) and with Most Points (thinned while it is streamed); the design
//! saved and opened again after the scan file has gone, its points found
//! beside the design; a crop of the full cloud into a new full cloud;
//! Terrain Volume and Extract Contours on the reopened design; a damaged
//! file and a cancelled import leaving the design and the point data folder
//! as they were; the refusals of the insert's settings.
//!
//! mitcad#3434: Terrain Volume and Extract Contours inside closed sketch
//! profiles (a ring: its hole is outside), refused in words for a profile
//! seen edge-on from above, one not found and a boundary given twice; a
//! full import closed without saving leaving no point data behind, a saved
//! one keeping its copy beside the design, and the orphans of the point
//! data folder swept unless recent, named by an autosaved design or held
//! by another process.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, RecomputeMonitor, point_cloud_store};
use mitcad_model_api::DocumentApi;

/// The point data folder is the process's: these tests take turns.
pub(crate) static DATA_DIR: Mutex<()> = Mutex::new(());

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

pub(crate) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A fresh folder of this test, set as the point data folder.
pub(crate) fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mitcad-survey-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    point_cloud_store::set_data_dir(Some(dir.join("point-data")));
    dir
}

/// The ground of a survey, 10 m by 10 m with points every 100 mm (written
/// in feet when asked): flat at 0, a mound 2 m by 2 m and 1 m high,
/// coloured by height.
fn survey(path: &Path, feet: bool) -> usize {
    let mut rows = Vec::new();
    for iy in 0..100 {
        for ix in 0..100 {
            let (x, y) = (f64::from(ix) * 100.0, f64::from(iy) * 100.0);
            let mound = (4000.0..6000.0).contains(&x) && (4000.0..6000.0).contains(&y);
            rows.push(([x, y, if mound { 1000.0 } else { 0.0 }], mound));
        }
    }
    let mut bytes = format!(
        "ply\nformat binary_little_endian 1.0\ncomment a survey\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n",
        rows.len()
    )
    .into_bytes();
    for (p, mound) in &rows {
        for c in p {
            // In feet: 304.8 mm each.
            let value = if feet { c / 304.8 } else { *c };
            bytes.extend_from_slice(&(value as f32).to_le_bytes());
        }
        bytes.extend_from_slice(if *mound {
            &[200, 120, 40]
        } else {
            &[40, 160, 40]
        });
    }
    std::fs::write(path, bytes).unwrap();
    rows.len()
}

pub(crate) fn files_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_full_import_keeps_every_point_and_reopens_without_its_scan() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("full");
    let scan = dir.join("scan.ply");
    let count = survey(&scan, false);
    let mut doc = Document::new(MockKernel::default());
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "mm",
               "all_points": true, "display_points": 1000}),
    );
    assert_eq!(inserted["count"], json!(count));
    assert_eq!(inserted["file_points"], json!(count));
    assert_eq!(inserted["stored"], json!(true));
    let name = inserted["name"].as_str().unwrap().to_owned();
    let listed = &query(&doc, json!({"query": "point_clouds"}))[0];
    assert_eq!(listed["count"], json!(count));
    assert_eq!(listed["colored"], json!(true));
    assert_eq!(listed["stored"], json!(true));
    // The box is 9900 mm wide, 1000 mm high.
    let bounds = &listed["bounds"];
    assert!(
        (bounds[1][0].as_f64().unwrap() - 9900.0).abs() < 0.01,
        "{bounds}"
    );
    assert!(
        (bounds[1][2].as_f64().unwrap() - 1000.0).abs() < 0.01,
        "{bounds}"
    );
    // The view gets the display sample, not the points kept.
    let shown = query(&doc, json!({"query": "point_cloud_points", "name": name}));
    let drawn = shown["count"].as_u64().unwrap();
    assert!(drawn <= 1000 && drawn > 500, "{drawn}");
    assert_eq!(shown["cloud_count"], json!(count));
    assert!(shown["colors"].is_string());
    let fewer = query(
        &doc,
        json!({"query": "point_cloud_points", "name": name, "max_points": 100}),
    );
    assert!(fewer["count"].as_u64().unwrap() <= 100);
    // The design file names the point data, not the points.
    let text = doc.to_json();
    assert!(text.contains("\"data\""));
    assert!(text.len() < 20_000, "{} bytes", text.len());

    // Saved: the points go beside the design. The scan file goes away.
    let design = dir.join("Survey.mitcad");
    doc.save_file(&design, FileFormat::Single).unwrap();
    let beside = dir.join("Survey.points");
    assert_eq!(files_in(&beside).len(), 1, "{:?}", files_in(&beside));
    std::fs::rename(&scan, dir.join("moved.ply")).unwrap();
    let mut back = Document::load_design(&design, MockKernel::default()).unwrap();
    back.recompute();
    assert!(
        back.load_warnings().is_empty(),
        "{:?}",
        back.load_warnings()
    );
    let cloud = &back.point_clouds()[0];
    assert_eq!(cloud.count(), count);
    let found = point_cloud_store::locate(cloud.data.as_ref().unwrap()).unwrap();
    assert!(found.starts_with(&beside), "{}", found.display());

    // Terrain Volume over every point: the mound's 4 m³, at cells of
    // 500 mm whose edges meet the mound's.
    let volume = query(
        &back,
        json!({"query": "terrain_volume", "name": name, "cell": 500, "datum": 0}),
    );
    let above = volume["above_mm3"].as_f64().unwrap();
    assert!((above - 4.0e9).abs() < 1e-3 * 1e9, "{volume}");
    assert!(
        volume["below_mm3"].as_f64().unwrap().abs() < 1e-3 * 1e9,
        "{volume}"
    );
    assert_eq!(volume["points"], json!(count));

    // Extract Contours: editable sketches at the interval, one undo step.
    let made = command(
        &mut back,
        json!({"cmd": "extract_contours", "name": name, "interval": 400, "cell": 500}),
    );
    let elevations: Vec<f64> = made["sketches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["elevation_mm"].as_f64().unwrap())
        .collect();
    assert_eq!(elevations, vec![400.0, 800.0]);
    assert!(made["segments"].as_u64().unwrap() >= 8, "{made}");

    // A crop of the full cloud: a new full cloud of the mound's points.
    let cropped = command(
        &mut back,
        json!({"cmd": "filter_point_cloud", "name": name, "new_name": "Mound",
               "crop_box": {"min": [3990, 3990, -10], "max": [5995, 5995, 1010]}}),
    );
    assert_eq!(cropped["count"], json!(400), "{cropped}");
    assert_eq!(cropped["from"], json!(count));
    let mound = back
        .point_clouds()
        .iter()
        .find(|c| c.name == "Mound")
        .unwrap();
    assert!(mound.is_stored());
    assert_eq!(mound.count(), 400);
}

#[test]
fn a_sampled_import_from_a_path_keeps_the_most_points() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("sampled");
    let scan = dir.join("scan.ply");
    let count = survey(&scan, true);
    let mut doc = Document::new(MockKernel::default());
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "ft",
               "max_points": 1000}),
    );
    assert_eq!(inserted["count"], json!(1000));
    assert_eq!(inserted["file_points"], json!(count));
    assert_eq!(inserted["stored"], json!(false));
    assert!(!doc.point_clouds()[0].is_stored());
    // Feet into millimetres: every 10th point kept (x up to 9000 mm, y up
    // to 9900 mm).
    let bounds = &query(&doc, json!({"query": "point_clouds"}))[0]["bounds"];
    assert!(
        (bounds[1][0].as_f64().unwrap() - 9000.0).abs() < 0.01,
        "{bounds}"
    );
    assert!(
        (bounds[1][1].as_f64().unwrap() - 9900.0).abs() < 0.01,
        "{bounds}"
    );
    assert!(
        (bounds[1][2].as_f64().unwrap() - 1000.0).abs() < 0.01,
        "{bounds}"
    );
    // Nothing was written to the point data folder.
    assert!(files_in(&dir.join("point-data")).is_empty());
}

#[test]
fn a_damaged_or_cancelled_import_leaves_everything_as_it_was() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("refused");
    let scan = dir.join("scan.ply");
    survey(&scan, false);
    // The file ends before its last vertex.
    let mut bytes = std::fs::read(&scan).unwrap();
    bytes.truncate(bytes.len() - 7);
    let cut = dir.join("cut.ply");
    std::fs::write(&cut, bytes).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": cut.to_string_lossy(), "all_points": true}),
    );
    assert!(error.contains("ends before its last vertex"), "{error}");
    assert_eq!(doc.to_json(), before);
    assert!(
        files_in(&dir.join("point-data")).is_empty(),
        "{:?}",
        files_in(&dir.join("point-data"))
    );
    // Cancelled: the monitor stops the read; nothing is kept.
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "all_points": true}),
    );
    assert!(error.to_lowercase().contains("cancel"), "{error}");
    doc.set_monitor(None);
    assert_eq!(doc.to_json(), before);
    assert!(files_in(&dir.join("point-data")).is_empty());
    // The settings refused in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "all_points": true,
               "max_points": 10}),
    );
    assert!(error.contains("not both"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "display_points": 10}),
    );
    assert!(error.contains("all_points"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": dir.join("none.ply").to_string_lossy()}),
    );
    assert!(error.contains("cannot read"), "{error}");
}

/// A design with the survey inserted with All Points, its name.
fn surveyed(dir: &Path) -> (Document<MockKernel>, String) {
    let scan = dir.join("scan.ply");
    survey(&scan, false);
    let mut doc = Document::new(MockKernel::default());
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "mm",
               "all_points": true, "display_points": 1000}),
    );
    let name = inserted["name"].as_str().unwrap().to_owned();
    (doc, name)
}

/// The region of a sketch's profiles whose area is `area` (mm²).
fn region_of_area(doc: &Document<MockKernel>, sketch: &str, area: f64) -> Value {
    let regions = query(
        doc,
        json!({"query": "profiles", "sketch": sketch, "measures": true}),
    );
    let found = regions
        .as_array()
        .unwrap()
        .iter()
        .find(|r| (r["area"].as_f64().unwrap() - area).abs() < 1.0)
        .unwrap_or_else(|| panic!("no region of {area} mm2 in {regions}"));
    json!({"sketch": sketch, "region": found["region"]})
}

#[test]
fn terrain_volume_and_contours_inside_sketch_profiles() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("profiles");
    let (mut doc, name) = surveyed(&dir);
    // A ring round the mound on the XY plane: 4 m square, a 1 m square
    // hole in the mound's middle.
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = sketch["uid"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [3000, 3000],
             "width": 4000, "height": 4000},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [4500, 4500],
             "width": 1000, "height": 1000}
        ]),
    );
    let ring = region_of_area(&doc, &sketch, 15.0e6);

    // The mound's 4 m³ less the 1 m³ inside the hole; the ring's 15 m².
    let volume = query(
        &doc,
        json!({"query": "terrain_volume", "name": name, "cell": 500, "datum": 0,
               "profiles": [ring]}),
    );
    let m3 = 1e9;
    let above = volume["above_mm3"].as_f64().unwrap();
    assert!((above - 3.0 * m3).abs() < 1e-6 * m3, "{volume}");
    assert!(
        volume["below_mm3"].as_f64().unwrap().abs() < 1e-6 * m3,
        "{volume}"
    );
    assert!(
        (volume["area_mm2"].as_f64().unwrap() - 15.0e6).abs() < 1.0,
        "{volume}"
    );
    assert_eq!(volume["cells"], json!(60), "{volume}");
    assert_eq!(volume["empty_cells"], json!(0), "{volume}");

    // Extract Contours inside the ring: the mound's edge at 400 and 800
    // mm, as sketches that recompute with the design. First cancelled when
    // the first of them is made: none stays (mitcad#6473).
    let contours = json!({"cmd": "extract_contours", "name": name, "interval": 400, "cell": 500,
                          "profiles": [ring]});
    let before = (doc.to_json(), doc.undo_depth());
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel_after(1);
    doc.set_monitor(Some(monitor));
    let error = refused(&mut doc, contours.clone());
    doc.set_monitor(None);
    assert!(error.to_lowercase().contains("cancel"), "{error}");
    assert_eq!((doc.to_json(), doc.undo_depth()), before);
    assert_eq!(doc.redo_label(), None);
    let made = command(&mut doc, contours);
    let elevations: Vec<f64> = made["sketches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["elevation_mm"].as_f64().unwrap())
        .collect();
    assert_eq!(elevations, vec![400.0, 800.0], "{made}");
    assert!(made["segments"].as_u64().unwrap() >= 4, "{made}");
    doc.recompute();
    let again = query(
        &doc,
        json!({"query": "terrain_volume", "name": name, "cell": 500, "profiles": [ring]}),
    );
    assert_eq!(again["above_mm3"], volume["above_mm3"]);

    // Refused in words: a profile seen edge-on from above, one its sketch
    // does not have, a boundary given both ways.
    let side = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let side = side["uid"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": side, "corner": [3000, 0],
               "width": 4000, "height": 1000}),
    );
    let edge_on = region_of_area(&doc, &side, 4.0e6);
    let refused_query = |doc: &Document<MockKernel>, request: Value| -> String {
        match doc.query(&request.to_string()) {
            Ok(answer) => panic!("{request} was answered: {answer}"),
            Err(e) => e.to_string(),
        }
    };
    let error = refused_query(
        &doc,
        json!({"query": "terrain_volume", "name": name, "cell": 500, "profiles": [edge_on]}),
    );
    assert!(error.contains("no area seen from above"), "{error}");
    let missing = json!({"sketch": sketch,
                         "region": "r{c91[c94,c92],c92[c91,c93],c93[c92,c94],c94[c93,c91]}"});
    let error = refused_query(
        &doc,
        json!({"query": "terrain_volume", "name": name, "cell": 500, "profiles": [missing]}),
    );
    assert!(error.contains("profile is not found"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "extract_contours", "name": name, "interval": 400, "cell": 500,
               "profiles": [ring], "boundary": [[0, 0], [1, 0], [1, 1]]}),
    );
    assert!(error.contains("not both"), "{error}");
}

/// A point data file of the folder written as another run would have left
/// it: a copy of `from` named by `id`, last written `age` ago.
fn left_file(data: &Path, from: &Path, name: &str, age: Duration) -> PathBuf {
    let path = data.join(name);
    std::fs::copy(from, &path).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
    path
}

#[test]
fn an_unsaved_full_import_leaves_no_point_data_behind() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("sweep");
    let data = dir.join("point-data");
    let grace = point_cloud_store::SWEEP_GRACE;

    // Open: the design holds its file, the sweep keeps it.
    let (mut doc, name) = surveyed(&dir);
    assert_eq!(files_in(&data).len(), 1, "{:?}", files_in(&data));
    let swept = point_cloud_store::sweep(None, grace);
    assert!(swept.removed.is_empty(), "{swept:?}");
    assert_eq!(swept.in_use, 1, "{swept:?}");
    // Deleted from the design, the undo step still holds it.
    command(&mut doc, json!({"cmd": "delete_point_cloud", "name": name}));
    assert!(point_cloud_store::sweep(None, grace).removed.is_empty());
    // Closed without saving: its file goes at once, without the grace.
    drop(doc);
    let swept = point_cloud_store::sweep(None, grace);
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    assert!(swept.bytes > 0, "{swept:?}");
    assert!(files_in(&data).is_empty(), "{:?}", files_in(&data));

    // Saved, then closed: the copy beside the design stays and opens.
    let (doc, _) = surveyed(&dir);
    let design = dir.join("Kept.mitcad");
    doc.save_file(&design, FileFormat::Single).unwrap();
    drop(doc);
    assert_eq!(point_cloud_store::sweep(None, grace).removed.len(), 1);
    assert!(files_in(&data).is_empty(), "{:?}", files_in(&data));
    let beside = files_in(&dir.join("Kept.points"));
    assert_eq!(beside.len(), 1, "{beside:?}");
    let mut back = Document::load_design(&design, MockKernel::default()).unwrap();
    back.recompute();
    assert!(
        back.load_warnings().is_empty(),
        "{:?}",
        back.load_warnings()
    );
    assert!(!back.point_clouds()[0].data_missing());
    let sample = dir.join("Kept.points").join(&beside[0]);

    // Orphans of earlier runs: an old one goes and so does an unfinished
    // one; a recent one stays (another process may have just written
    // it), as do one an autosaved design names and one another process
    // holds open with its lock.
    let long_ago = Duration::from_secs(2 * 60 * 60);
    let old = format!("{}.mcpoints", "a".repeat(32));
    let partial = format!("{}.mcpoints.partial", "e".repeat(32));
    left_file(&data, &sample, &old, long_ago);
    left_file(&data, &sample, &partial, long_ago);
    left_file(
        &data,
        &sample,
        &format!("{}.mcpoints", "b".repeat(32)),
        Duration::ZERO,
    );
    left_file(
        &data,
        &sample,
        &format!("{}.mcpoints", "c".repeat(32)),
        long_ago,
    );
    let locked = left_file(
        &data,
        &sample,
        &format!("{}.mcpoints", "d".repeat(32)),
        long_ago,
    );
    let recovery = dir.join("autosave");
    std::fs::create_dir_all(&recovery).unwrap();
    std::fs::write(
        recovery.join("session.generation.mitcad"),
        format!("{{\"data\": {{\"id\": \"{}\"}}}}", "c".repeat(32)),
    )
    .unwrap();
    let held = std::fs::File::open(&locked).unwrap();
    held.try_lock_shared().unwrap();
    // Another name in the folder is not MitCad's to remove.
    std::fs::write(data.join("notes.txt"), b"kept").unwrap();
    let swept = point_cloud_store::sweep(Some(&recovery), grace);
    let mut removed = swept.removed.clone();
    removed.sort();
    assert_eq!(removed, vec![old, partial], "{swept:?}");
    assert_eq!(
        (swept.recent, swept.recoverable, swept.in_use),
        (1, 1, 1),
        "{swept:?}"
    );
    drop(held);
    let mut left = files_in(&data);
    left.sort();
    assert_eq!(left.len(), 4, "{left:?}");
    assert!(left.contains(&"notes.txt".to_owned()), "{left:?}");
    // The design opened from its file still has its points.
    assert!(!back.point_clouds()[0].data_missing());
}
