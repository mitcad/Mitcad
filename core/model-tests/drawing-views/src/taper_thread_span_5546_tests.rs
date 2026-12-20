// SPDX-License-Identifier: MIT
//! A partial cosmetic taper pipe thread in a drawing view (mitcad#5546),
//! on the mock kernel: an Rc 3/4 20 long in a bore 22 deep. The view draws
//! its lines over the thread's span, the cone the thread cut (the
//! `threads` query's `start` and `end`, mitcad#5137), not over the bore
//! past it; it draws them from the end the thread starts at (the query's
//! `taper_from_end`), where its diameters are the start ones, and its
//! dimension measures the major diameter at the gauge plane there. The
//! view's own lines here tell nothing of the start (a straight bore, no
//! face across an end of the thread), so a thread that starts at the
//! query's `end` (Thread Location High End) is drawn from there only by
//! what the query says.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::ThreadStandard;
use mitcad_model::features::thread_table;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;

use crate::thread_dimension_tests::{BORE, added, command, near, query};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Where a model point (x, z) of the block lies on the sheet: the base
/// view at 1:1 draws the block's middle (x 50, z 30) at [200, 150].
fn on_sheet(x: f64, z: f64) -> [f64; 2] {
    [150.0 + x, 120.0 + z]
}

/// Rc 3/4's diameters where it starts (an internal thread's at its gauge
/// plane): its major and its minor one.
fn rc_start() -> (f64, f64) {
    let data = thread_table::lookup(ThreadStandard::IsoTaper, "Rc 3/4").unwrap();
    let (major, minor, _) = data.taper_start(true).unwrap();
    (major, minor)
}

/// A 100 x 60 x 60 block (F2.b0) whose side `BORE` stands for a bore 22
/// deep along x about the axis at y 30, z 24, from its opening at x 0 to
/// x 22, as wide as Rc 3/4's minor diameter where it starts (the crest the
/// thread's cone starts from); the kernel's projection draws its outlines
/// along x from x 0 to 22 and nothing across it. A cosmetic tapering
/// Rc 3/4 20 long from `location` (Thread3, F3), and a drawing on A3 with
/// one base view at 1:1 looking from the front.
fn bored(location: &str) -> Document<MockKernel> {
    let (_, minor) = rc_start();
    let radius = minor / 2.0;
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 60}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    doc.kernel().surfaces.borrow_mut().insert(
        BORE.to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 30.0, 24.0],
            axis: [1.0, 0.0, 0.0],
            radius,
        },
    );
    doc.kernel().face_cylinders.borrow_mut().insert(
        BORE.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 30.0, 24.0],
                direction: [1.0, 0.0, 0.0],
            },
            radius,
            length: 22.0,
            internal: true,
        },
    );
    {
        let mut drawn = doc.kernel().drawn_curves.borrow_mut();
        for z in [24.0 + radius, 24.0 - radius] {
            drawn.push(vec![[0.0, 30.0, z], [22.0, 30.0, z]]);
        }
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "thread",
               "faces": [{"body": "F2.b0", "face": BORE}],
               "thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
               "taper": true, "length": 20, "location": location}}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:1"}),
    );
    doc
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The thin straight lines the view draws (sheet mm), each from its end
/// with the smaller x: the thread's roots seen from the side.
fn thin_lines(doc: &Document<MockKernel>) -> Vec<([f64; 2], [f64; 2])> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == "thin")
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            Some(if a[0] <= b[0] { (a, b) } else { (b, a) })
        })
        .collect()
}

/// The one thread of the `threads` query: where along x it starts and
/// ends, and whether it starts at its `end`.
fn listed(doc: &Document<MockKernel>) -> (f64, f64, bool) {
    let threads = query(doc, json!({"query": "threads"}));
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    let thread = &threads[0];
    let (major, minor) = rc_start();
    assert!(
        near(thread["start_major_diameter"].as_f64().unwrap(), major),
        "{thread}"
    );
    assert!(
        near(thread["start_minor_diameter"].as_f64().unwrap(), minor),
        "{thread}"
    );
    (
        thread["start"][0].as_f64().unwrap(),
        thread["end"][0].as_f64().unwrap(),
        thread["taper_from_end"].as_bool().unwrap(),
    )
}

#[test]
fn a_partial_cosmetic_taper_threads_lines_and_dimension_start_where_it_starts() {
    let (major, _) = rc_start();
    let axis_z = 24.0;
    // (location, where the thread starts and where it ends along x, and
    // whether the query's `end` is where it starts.)
    for (location, from, to, from_end) in
        [("low_end", 0.0, 20.0, false), ("high_end", 22.0, 2.0, true)]
    {
        let mut doc = bored(location);
        let (start, end, starts_at_end) = listed(&doc);
        assert_eq!(starts_at_end, from_end, "{location}");
        let (at_start, at_end) = if from_end { (end, start) } else { (start, end) };
        assert!(
            near(at_start, from) && near(at_end, to),
            "{location}: {start} to {end}"
        );

        // Its roots, thin, over the thread's 20 and not the bore's 2 past
        // it: from the major diameter where it starts, narrowing by 1/16
        // along it.
        let roots = thin_lines(&doc);
        assert_eq!(roots.len(), 2, "{location}: {roots:?}");
        let (lo, hi) = (from.min(to), from.max(to));
        for (a, b) in &roots {
            assert!(
                near(a[0], on_sheet(lo, 0.0)[0]) && near(b[0], on_sheet(hi, 0.0)[0]),
                "{location}: the roots run from x {} to {}: {roots:?}",
                a[0] - 150.0,
                b[0] - 150.0
            );
        }
        let (upper, lower) = if roots[0].0[1] > roots[1].0[1] {
            (roots[0], roots[1])
        } else {
            (roots[1], roots[0])
        };
        // Across the roots at the thread's low and high x.
        let (across_lo, across_hi) = (upper.0[1] - lower.0[1], upper.1[1] - lower.1[1]);
        let (wide, narrow) = if from < to {
            (across_lo, across_hi)
        } else {
            (across_hi, across_lo)
        };
        assert!(
            (wide - major).abs() < 1e-4 && (wide - narrow - 20.0 / 16.0).abs() < 1e-4,
            "{location}: {wide} where it starts, {narrow} where it ends, not {major}"
        );

        // Auto on its upper root near where it starts: the thread's
        // designation, its major diameter at the gauge plane its value,
        // which is where an internal thread starts.
        let start_x = on_sheet(from, 0.0)[0];
        let end_x = on_sheet(to, 0.0)[0];
        let root_y = on_sheet(0.0, axis_z + major / 2.0)[1];
        let on = [
            start_x + 0.25 * (end_x - start_x),
            root_y - 0.25 * 20.0 / 32.0,
        ];
        // Away from the thread beyond where it starts.
        let beyond = (start_x - end_x).signum();
        let entry = added(
            &mut doc,
            "dimension",
            json!([on]),
            [start_x + beyond * 20.0, on_sheet(0.0, axis_z + 20.0)[1]],
        );
        assert_eq!(entry["type"], "diameter", "{location}: {entry}");
        assert_eq!(entry["label"], "Rc 3/4", "{location}: {entry}");
        assert!(
            near(entry["value"].as_f64().unwrap(), major),
            "{location}: {entry}"
        );
        assert_eq!(
            entry["picks"][0]["drawn"],
            json!({"kind": "thread"}),
            "{location}: {entry}"
        );

        // Its extension lines run along the axis on the gauge diameter,
        // from where the thread starts out beyond it.
        let id = entry["id"].as_u64().unwrap();
        let group = sheet(&doc)["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == format!("A{id}").as_str())
            .cloned()
            .unwrap_or_else(|| panic!("no group of the dimension"));
        let along: Vec<([f64; 2], [f64; 2])> = group["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| {
                let line = i.get("line")?;
                let (a, b) = (point(&line[0]), point(&line[1]));
                ((a[1] - b[1]).abs() < 1e-9 && (a[0] - b[0]).abs() > 1e-6).then_some((a, b))
            })
            .collect();
        for side in [-1.0, 1.0] {
            let y = on_sheet(0.0, axis_z + side * major / 2.0)[1];
            assert!(
                along.iter().any(|(a, b)| (a[1] - y).abs() < 1e-6
                    && (a[0] - start_x) * beyond >= -1e-6
                    && (b[0] - start_x) * beyond >= -1e-6),
                "{location}: no extension line at {y} beyond x {start_x}: {along:?} in {group}"
            );
        }
    }
}
