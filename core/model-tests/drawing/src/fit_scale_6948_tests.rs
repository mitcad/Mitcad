// SPDX-License-Identifier: MIT
//! Fit the Sheet takes the largest standard scale at which the model fits
//! (mitcad#6948, GitHub mitcad/Mitcad#1973) on the mock kernel, never 1:1000
//! because something has no size or leaves no room: a body without bounds
//! beside the part, a body far away that the view hides, a title block as
//! high as its sheet, an explode view, a view that hides all it would draw;
//! and an export's layout whose hole callouts or hole table take the whole
//! sheet. What fits at no scale is said.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::compose::{
    Bounds, HoleInput, ViewInput, layout, view_scale, without_unbounded,
};
use mitcad_model_drawing::convention::simplified;
use mitcad_model_drawing::{
    DrawingOptions, P2, RoundHole, Units, ViewCurve, ViewEdge, ViewEdgeKind, ViewName,
    ViewProjection, ViewSpec, scale_text,
};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// What `scale_text` view `id` of D1's first sheet has.
fn scale_of(doc: &Document<MockKernel>, id: u32) -> String {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let views = answer["sheets"][0]["views"].as_array().unwrap();
    let view = views.iter().find(|v| v["id"] == id).unwrap();
    view["scale_text"].as_str().unwrap().to_owned()
}

/// A block `size` large with its lower left corner at `corner`, on the
/// sketch `sketch` the design makes next.
fn block(doc: &mut Document<MockKernel>, sketch: &str, corner: P2, size: [f64; 3]) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
             "width": size[0], "height": size[1]},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": size[2]}, "operation": "new_body"}},
        ]),
    );
}

/// The part: a 100 x 60 x 40 block (F2.b0), which an A3 sheet's front view
/// takes at 1:1.
fn part() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, "F1", [0.0, 0.0], [100.0, 60.0, 40.0]);
    doc
}

/// Adds a base view from the front at the scale that fits; the answer.
fn place(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": "front", "at": [150, 25], "scale": "fit"}),
    )
}

/// Scales view 1 to `scale`; the answer.
fn scale(doc: &mut Document<MockKernel>, scale: &str) -> Value {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": scale}),
    )
}

#[test]
fn a_body_without_bounds_does_not_shrink_the_part_beside_it() {
    let mut doc = part();
    // A swept body whose box is open on every side, as the geometry kernel
    // gives an unbounded shape's.
    doc.kernel().swept_bounds.set(Some(BoundingBox {
        min: [-1e100; 3],
        max: [1e100; 3],
    }));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 5, "height": 5},
            {"cmd": "sketch.create", "plane": "xz"},
        ]),
    );
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F4", "start": [0, 0], "end": [0, 30]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sweep",
               "profiles": [{"sketch": "F3", "region": R}],
               "path": {"sketch": "F4", "curves": [line["made"][0]]},
               "operation": "new_body"}}),
    );
    assert_eq!(doc.bodies().len(), 2);

    // Placed, scaled, and laid out by Create Drawing.
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let placed = place(&mut doc);
    assert_eq!(scale_of(&doc, 1), "1:1");
    assert!(placed["warnings"].is_null(), "{placed}");
    scale(&mut doc, "1:10");
    let fitted = scale(&mut doc, "fit");
    assert_eq!(scale_of(&doc, 1), "1:1");
    assert!(fitted["warnings"].is_null(), "{fitted}");
    command(&mut doc, json!({"cmd": "delete_drawing", "drawing": "D1"}));
    let laid_out = command(
        &mut doc,
        json!({"cmd": "add_drawing", "layout": {"sheet": "A3", "views": ["front"]}}),
    );
    assert_eq!(laid_out["warnings"], json!([]), "{laid_out}");
    let id = laid_out["drawing"].as_str().unwrap();
    let sheet = &doc.find_drawing(id).unwrap().sheets[0];
    // One view with its dimensions has more room than a view of several.
    assert_eq!(scale_text(sheet.scale(sheet.views[0].id)), "2:1");
}

#[test]
fn a_body_far_away_counts_only_where_the_view_draws_it() {
    let mut doc = part();
    block(&mut doc, "F3", [500_000.0, 0.0], [100.0, 60.0, 40.0]);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    // Half a kilometre fits an A3 sheet at no scale, which is said.
    let told = json!(["at 1:1000 the views do not fit on the sheet"]);
    let placed = place(&mut doc);
    assert_eq!(scale_of(&doc, 1), "1:1000");
    assert_eq!(placed["warnings"], told, "{placed}");
    let fitted = scale(&mut doc, "fit");
    assert_eq!(fitted["warnings"], told, "{fitted}");
    // A chosen ratio is the user's: kept, and nothing said.
    let chosen = scale(&mut doc, "1:20");
    assert_eq!(scale_of(&doc, 1), "1:20");
    assert!(chosen["warnings"].is_null(), "{chosen}");
    // The far body hidden in the view: the part's own scale.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "hide_placements": [{"body": "F4.b0"}]}),
    );
    let fitted = scale(&mut doc, "fit");
    assert_eq!(scale_of(&doc, 1), "1:1");
    assert!(fitted["warnings"].is_null(), "{fitted}");
    // The part hidden too: nothing to measure, the scale stays.
    scale(&mut doc, "1:2");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "hide_placements": [{"body": "F2.b0"}]}),
    );
    scale(&mut doc, "fit");
    assert_eq!(scale_of(&doc, 1), "1:2");
}

#[test]
fn a_title_block_as_high_as_its_sheet_does_not_choose_the_scale() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": {"width": 400, "height": 50}}),
    );
    // Nothing is left above the title block: the view's box has the sheet,
    // 40 mm high on its 50, and the user is told.
    let told = json!(["at 1:1 the views do not fit on the sheet"]);
    let placed = place(&mut doc);
    assert_eq!(scale_of(&doc, 1), "1:1");
    assert_eq!(placed["warnings"], told, "{placed}");
    scale(&mut doc, "1:10");
    let fitted = scale(&mut doc, "fit");
    assert_eq!(scale_of(&doc, 1), "1:1");
    assert_eq!(fitted["warnings"], told, "{fitted}");
}

#[test]
fn a_view_of_an_explode_view_fits_as_it_is_drawn() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "create_component", "name": "Pin"}));
    block(&mut doc, "F1", [0.0, 0.0], [20.0, 20.0, 20.0]);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    block(&mut doc, "F3", [0.0, 0.0], [40.0, 30.0, 20.0]);
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Pin:1"], "distance": 300, "direction": "x"}]}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    // Exploded it is 320 wide, assembled 40.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "explode": "Explode1"}),
    );
    assert_eq!(scale_of(&doc, 1), "1:5");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 80]}),
    );
    assert_eq!(scale_of(&doc, 2), "2:1");
}

/// A view that draws a rectangle `size` large.
fn rectangle(name: ViewName, size: P2) -> ViewInput {
    let [w, h] = size;
    let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let edges = (0..4)
        .map(|i| ViewEdge {
            visible: true,
            kind: ViewEdgeKind::Sharp,
            curve: ViewCurve::Line(corners[i], corners[(i + 1) % 4]),
            source: None,
        })
        .collect();
    let (toward_eye, x_axis) = name.axes();
    ViewInput {
        name: Some(name),
        spec: ViewSpec {
            toward_eye,
            x_axis,
            hidden: false,
            smooth: false,
            exact: true,
            quick: false,
            section: None,
            deflection: 0.01,
            scale: None,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path: None,
        },
        projection: ViewProjection {
            edges,
            cuts: Vec::new(),
            cut_sources: Vec::new(),
            polygonal: false,
        },
    }
}

/// The front, top and right views of a block.
fn three_views([x, y, z]: [f64; 3]) -> Vec<ViewInput> {
    vec![
        rectangle(ViewName::Front, [x, z]),
        rectangle(ViewName::Top, [x, y]),
        rectangle(ViewName::Right, [y, z]),
    ]
}

/// A hole through the block from above at `at`.
fn hole(at: P2, diameter: f64, counterbore: Option<(f64, f64)>) -> HoleInput {
    HoleInput {
        hole: RoundHole {
            face: None,
            opening: [at[0], at[1], 20.0],
            direction: [0.0, 0.0, -1.0],
            diameter,
            through: true,
            depth: 20.0,
            counterbore,
            countersink: None,
        },
        thread: None,
        thread_depth: None,
    }
}

/// The scale and the warnings of a layout, and the box its views take on
/// the sheet.
fn laid_out(
    options: Value,
    views: &[ViewInput],
    holes: &[HoleInput],
) -> (String, Vec<String>, Bounds) {
    let options: DrawingOptions = serde_json::from_value(options).unwrap();
    let mut warnings = Vec::new();
    let shown = mitcad_model_drawing::compose::shown_views(views, &mut warnings);
    let laid = layout(&options, Units::MM, &shown, holes);
    let mut on_sheet = Bounds::empty();
    for ((_, b), map) in shown.iter().zip(&laid.maps) {
        let map = map.as_ref().unwrap();
        for p in [b.min, b.max] {
            on_sheet.add(std::array::from_fn(|k| {
                map.place[k] + laid.scale * (p[k] - map.anchor[k])
            }));
        }
    }
    warnings.extend(laid.warnings);
    (scale_text(laid.scale), warnings, on_sheet)
}

fn inside(b: &Bounds, min: P2, max: P2) -> bool {
    (0..2).all(|k| b.min[k] >= min[k] - 1e-6 && b.max[k] <= max[k] + 1e-6)
}

#[test]
fn an_exports_hole_callouts_leave_its_views_their_scale() {
    let views = three_views([100.0, 80.0, 20.0]);
    let a4 = json!({"sheet": "A4", "orientation": "landscape", "hole_table": false});
    // Without holes as before: 1:2, and nothing to say.
    let (scale, warnings, _) = laid_out(a4.clone(), &views, &[]);
    assert_eq!(scale, "1:2");
    assert!(warnings.is_empty(), "{warnings:?}");
    // Sixteen sizes of hole: their callouts above the top view are higher
    // than the sheet's room. The views' own boxes fit at 1:1, inside the
    // frame and above the title block.
    let holes: Vec<HoleInput> = (0..16)
        .map(|i| {
            hole(
                [5.0 + 6.0 * f64::from(i), 40.0],
                2.0 + 0.1 * f64::from(i),
                None,
            )
        })
        .collect();
    let told = ["at 1:1 the views do not fit on the sheet"];
    let (scale, warnings, on_sheet) = laid_out(a4.clone(), &views, &holes);
    assert_eq!(scale, "1:1");
    assert_eq!(warnings, told);
    assert!(
        inside(&on_sheet, [24.0, 46.0], [283.0, 196.0]),
        "{on_sheet:?}"
    );
    // A chosen scale is kept.
    let mut fixed = a4;
    fixed["scale"] = json!("1:5");
    assert_eq!(laid_out(fixed, &views, &holes).0, "1:5");
}

#[test]
fn an_exports_hole_table_leaves_its_views_their_scale() {
    // The table and the dimensions' room are wider than an upright A4.
    let views = three_views([40.0, 30.0, 20.0]);
    let holes = [hole([10.5, 10.5], 10.5, Some((20.5, 12.5)))];
    let (scale, warnings, on_sheet) = laid_out(
        json!({"sheet": "A4", "orientation": "portrait"}),
        &views,
        &holes,
    );
    assert_eq!(scale, "1:2");
    assert_eq!(warnings, ["at 1:2 the views do not fit on the sheet"]);
    assert!(
        inside(&on_sheet, [24.0, 46.0], [196.0, 283.0]),
        "{on_sheet:?}"
    );
}

#[test]
fn an_export_larger_than_its_sheet_at_every_scale_says_so() {
    let views = three_views([500_000.0, 400_000.0, 20_000.0]);
    let (scale, warnings, _) = laid_out(json!({"sheet": "A4"}), &views, &[]);
    assert_eq!(scale, "1:1000");
    assert_eq!(warnings, ["at 1:1000 the views do not fit on the sheet"]);
}

#[test]
fn a_views_scale_from_its_box() {
    // An A3 sheet's area for views, 382 x 237.
    let fitted = |width: f64, height: f64| {
        let mut b = Bounds::empty();
        b.add([0.0, 0.0]);
        b.add([width, height]);
        // Points without a place widen nothing.
        for p in [[f64::NAN, 0.0], [0.0, f64::INFINITY], [-1e100, 1e100]] {
            b.add(p);
        }
        let fit = view_scale([420.0, 297.0], ([24.0, 46.0], [406.0, 283.0]), &b).unwrap();
        (scale_text(fit.scale), fit.warning().is_some())
    };
    let shown = |text: &str, told: bool| (text.to_owned(), told);
    // Two fifths of the area each way while a scale gives that.
    assert_eq!(fitted(100.0, 40.0), shown("1:1", false));
    assert_eq!(fitted(300.0, 40.0), shown("1:2", false));
    assert_eq!(fitted(100_000.0, 40.0), shown("1:1000", false));
    // Then the whole area, and past that nothing fits.
    assert_eq!(fitted(170_000.0, 40.0), shown("1:500", false));
    assert_eq!(fitted(300_000.0, 40.0), shown("1:1000", false));
    assert_eq!(fitted(400_000.0, 40.0), shown("1:1000", true));
    // A box of nothing has no scale.
    let nothing = Bounds::empty();
    assert_eq!(
        view_scale([420.0, 297.0], ([24.0, 46.0], [406.0, 283.0]), &nothing),
        None
    );
}

#[test]
fn an_unbounded_bodys_lines_are_left_out_of_the_view() {
    let part = rectangle(ViewName::Front, [100.0, 40.0]).projection;
    let square = |far: f64| vec![vec![[0.0, 0.0], [far, 0.0], [far, far]]];
    let mut seen = part.clone();
    seen.cuts = vec![square(1e100), square(10.0)];
    seen.cut_sources = vec![Some(1), Some(0)];
    let line = |curve: ViewCurve| ViewEdge {
        visible: true,
        kind: ViewEdgeKind::Sharp,
        curve,
        source: Some(1),
    };
    seen.edges.extend([
        line(ViewCurve::Line([-1e100, 0.0], [1e100, 0.0])),
        line(ViewCurve::Line([0.0, f64::NAN], [1.0, 0.0])),
        line(ViewCurve::Arc {
            center: [0.0, 0.0],
            radius: f64::INFINITY,
            start: 0.0,
            end: 1.0,
        }),
        line(ViewCurve::Polyline(vec![[0.0, 0.0], [5.0, 1e100]])),
    ]);
    let left = without_unbounded(seen);
    assert_eq!(left.edges, part.edges);
    // The cut face left keeps the body it is of.
    assert_eq!(left.cuts, [square(10.0)]);
    assert_eq!(left.cut_sources, [Some(0)]);

    // Lines too far away for the drawing's grids to count their cells, but
    // bounded: one seen end on, a point, is left out as a near one is.
    let long = line(ViewCurve::Line([-1e30, 0.0], [1e30, 0.0]));
    let end_on = |at: P2| line(ViewCurve::Line(at, at));
    let far = [long.clone(), end_on([1e30, 1e30]), end_on([-1e30, -1e30])];
    assert_eq!(simplified(&far, 1.0), [long]);
}
