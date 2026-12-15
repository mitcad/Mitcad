// SPDX-License-Identifier: MIT
//! A Flat Pattern view's blank turned and moved by another fixed panel
//! (mitcad#4827): how the blank moves in the view, worked out from where
//! the new fixed panel lies in the blank before and after, and what the
//! view and its details keep in their coordinates carried with it.
//!
//! The blank of an L: panel A (F3, slot 0) and panel B (F4, slot 0) laid
//! 40 mm to its right. With A fixed the blank lies on the XY plane, seen
//! from +Z; with B fixed it lies on the plane x = 40, seen from -X with
//! its x axis along +Y, B's chart turned a quarter turn in it. A view point
//! (x, y) of the blank before then lies at (-y, x - 40): a quarter turn
//! counter-clockwise and 40 down.

use std::f64::consts::{FRAC_PI_2, PI};

use serde_json::{Value, json};

use super::{Blank, BlankMove, blank_moved, follow_blank};
use crate::DocumentApi;
use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::profile::SketchFrame;
use mitcad_model::sheet::flat::FlatDomain;
use mitcad_model::sheet::{Isometry2, PanelId, SheetDomainRef};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::SketchItem;
use mitcad_model_drawing::def::{BreakDirection, DrawingSheet, ViewDirection, ViewKind};
use mitcad_model_drawing::sheet::text_width;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const NEAR: f64 = 1e-9;

fn panel(feature: u64) -> PanelId {
    PanelId {
        feature: FeatureUid(feature),
        slot: 0,
    }
}

fn domain(feature: u64, origin: P2, x_axis: P2, y_axis: P2) -> FlatDomain {
    FlatDomain {
        domain: SheetDomainRef::Panel(panel(feature)),
        to_flat: Isometry2 {
            origin,
            x_axis,
            y_axis,
        },
    }
}

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < NEAR && (a[1] - b[1]).abs() < NEAR
}

fn near3(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < NEAR)
}

/// The quarter turn and the move of the L's blank from A fixed to B
/// fixed.
fn quarter() -> BlankMove {
    BlankMove {
        turn: [[0.0, -1.0], [1.0, 0.0]],
        shift: [0.0, -40.0],
    }
}

#[test]
fn the_blank_moves_as_the_new_fixed_panel_lies_before_and_after() {
    let before_frame = SketchFrame::XY;
    let before_domains = [
        domain(3, [0.0, 0.0], [1.0, 0.0], [0.0, 1.0]),
        domain(4, [40.0, 0.0], [1.0, 0.0], [0.0, 1.0]),
    ];
    let after_frame = SketchFrame {
        origin: [40.0, 0.0, 0.0],
        x_axis: [0.0, 1.0, 0.0],
        y_axis: [0.0, 0.0, -1.0],
    };
    let after_domains = [
        domain(4, [0.0, 0.0], [0.0, 1.0], [-1.0, 0.0]),
        domain(3, [0.0, -40.0], [0.0, 1.0], [-1.0, 0.0]),
    ];
    let before = Blank {
        frame: &before_frame,
        domains: &before_domains,
    };
    let after = Blank {
        frame: &after_frame,
        domains: &after_domains,
    };
    let (moved, eye, x) =
        blank_moved(before, after, panel(4), &Transform::IDENTITY).expect("the blank moves");
    let want = quarter();
    for r in 0..2 {
        assert!(near(moved.turn[r], want.turn[r]), "{moved:?}");
    }
    assert!(near(moved.shift, want.shift), "{moved:?}");
    assert!((moved.angle() - FRAC_PI_2).abs() < NEAR, "{moved:?}");
    // Seen from -X, its x axis along +Y.
    assert!(
        near3(eye, [-1.0, 0.0, 0.0]) && near3(x, [0.0, 1.0, 0.0]),
        "{eye:?} {x:?}"
    );
    // B's corner (40, 0) of the view before is its chart's origin after.
    assert!(near(moved.at([40.0, 0.0]), [0.0, 0.0]));
    assert!(near(moved.at([50.0, 5.0]), [-5.0, 10.0]));

    // The panel kept: nothing moves.
    assert!(blank_moved(before, before, panel(4), &Transform::IDENTITY).is_none());
    // A panel that is not in the blank: nothing worked out.
    assert!(blank_moved(before, after, panel(9), &Transform::IDENTITY).is_none());
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

/// A 40 x 20 sheet Face at the origin (F3.b0), an A3 drawing with its
/// Flat Pattern view (1) whose origin lies at (150, 150) at 1:1: a view
/// point (x, y) on the sheet at (150 + x, 150 + y).
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "front"},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
             "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150], "scale": "1:1"},
            {"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "place": [150, 150]},
        ]),
    );
    doc
}

fn first_sheet(doc: &Document<MockKernel>) -> DrawingSheet {
    (*doc.drawings()[0].sheets[0]).clone()
}

#[test]
fn what_the_view_keeps_follows_the_blank() {
    let mut doc = plate();
    let item = |kind: &str, fields: Value| {
        let mut cmd = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                             "type": kind});
        for (k, v) in fields.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        cmd
    };
    command(
        &mut doc,
        item("line", json!({"points": [[160, 155], [170, 155]]})),
    );
    command(
        &mut doc,
        item(
            "arc",
            json!({"points": [[170, 160], [172, 160], [170, 162]]}),
        ),
    );
    command(
        &mut doc,
        item("text", json!({"text": "A", "at": [155, 155]})),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[152, 152], [162, 152], [162, 158], [152, 158]],
                                     "depth": 0.5}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [175, 155], "radius": 3, "at": [150, 60]}),
    );
    let mut sheet = first_sheet(&doc);
    let letters = doc.drawings()[0].defaults.text(None);
    follow_blank(
        &mut sheet,
        1,
        quarter(),
        letters,
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    )
    .expect("no breaks");
    let view = sheet.view(1).expect("the view");
    assert_eq!(
        view.kind,
        ViewKind::Base {
            direction: ViewDirection::Given {
                toward_eye: [-1.0, 0.0, 0.0],
                x_axis: [0.0, 1.0, 0.0],
            }
        }
    );
    let mut lines = 0;
    for drawn in &view.sketch {
        match drawn {
            SketchItem::Line { from, to, .. } => {
                lines += 1;
                assert!(
                    near(*from, [-5.0, -30.0]) && near(*to, [-5.0, -20.0]),
                    "{drawn:?}"
                );
            }
            SketchItem::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                assert!(
                    near(*center, [-10.0, -20.0]) && (radius - 2.0).abs() < NEAR,
                    "{drawn:?}"
                );
                assert!(
                    (start - FRAC_PI_2).abs() < NEAR && (end - PI).abs() < NEAR,
                    "{drawn:?}"
                );
            }
            SketchItem::Text { at, .. } => {
                // Its letters' box about where the move takes its middle.
                let middle = [text_width("A", letters) / 2.0, letters / 2.0];
                let moved = quarter().at([5.0 + middle[0], 5.0 + middle[1]]);
                assert!(
                    near(*at, [moved[0] - middle[0], moved[1] - middle[1]]),
                    "{drawn:?}"
                );
            }
            SketchItem::Hatch { .. } => panic!("no hatch was drawn"),
        }
    }
    assert_eq!(lines, 1);
    let corners = &view.local_sections[0].boundary;
    let want: [P2; 4] = [[-2.0, -38.0], [-2.0, -28.0], [-8.0, -28.0], [-8.0, -38.0]];
    assert!(
        corners.len() == 4 && corners.iter().zip(&want).all(|(a, b)| near(*a, *b)),
        "{corners:?}"
    );
    // The detail's circle on the same place of the blank.
    let detail = sheet
        .views
        .iter()
        .find(|v| matches!(v.kind, ViewKind::Detail { .. }))
        .expect("the detail");
    let ViewKind::Detail { center, .. } = &detail.kind else {
        unreachable!()
    };
    assert!(near(*center, [-5.0, -15.0]), "{center:?}");
}

/// The real kernel's L of the fixed panel test: a Face (F3) and a Flange
/// (F4) folded up at x = 5. With the Face fixed the Flange's chart lies
/// turned over in the blank (its y axis down), with the Flange fixed the
/// blank lies in the plane x = 5 seen from +X: the blank is laid
/// mirrored, a view point (x, y) before at (x + 5 - d, -y) after.
#[test]
fn a_blank_laid_mirrored_is_a_mirror_and_a_move() {
    let d = 5.654_866_776_461_628_5;
    let before_frame = SketchFrame::XY;
    let before_domains = [
        domain(3, [0.0, 0.0], [1.0, 0.0], [0.0, 1.0]),
        domain(4, [d, 20.0], [1.0, 0.0], [0.0, -1.0]),
    ];
    let after_frame = SketchFrame {
        origin: [5.0, 20.0, 5.0],
        x_axis: [0.0, 0.0, 1.0],
        y_axis: [0.0, -1.0, 0.0],
    };
    let after_domains = [
        domain(3, [-d, 20.0], [1.0, 0.0], [0.0, -1.0]),
        domain(4, [0.0, 0.0], [1.0, 0.0], [0.0, 1.0]),
    ];
    let before = Blank {
        frame: &before_frame,
        domains: &before_domains,
    };
    let after = Blank {
        frame: &after_frame,
        domains: &after_domains,
    };
    let (moved, eye, x) =
        blank_moved(before, after, panel(4), &Transform::IDENTITY).expect("the blank moves");
    assert!(moved.mirrors(), "{moved:?}");
    assert!(
        near(moved.turn[0], [1.0, 0.0]) && near(moved.turn[1], [0.0, -1.0]),
        "{moved:?}"
    );
    assert!(near(moved.shift, [5.0 - d, 0.0]), "{moved:?}");
    assert!(
        near3(eye, [1.0, 0.0, 0.0]) && near3(x, [0.0, 0.0, 1.0]),
        "{eye:?} {x:?}"
    );
    // The hole of the Face at (-15, 10) where the Face's chart lies after.
    assert!(near(moved.at([-15.0, 10.0]), [-10.0 - d, -10.0]));
    // Laid mirrored where it was: still a mirror to carry.
    let still = BlankMove {
        turn: [[1.0, 0.0], [0.0, -1.0]],
        shift: [0.0, 0.0],
    };
    assert!(still.mirrors() && near(still.at([3.0, 4.0]), [3.0, -4.0]));
}

#[test]
fn what_the_view_keeps_follows_a_blank_laid_mirrored() {
    let mut doc = plate();
    let item = |kind: &str, fields: Value| {
        let mut cmd = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                             "type": kind});
        for (k, v) in fields.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        cmd
    };
    command(
        &mut doc,
        item("line", json!({"points": [[160, 155], [170, 155]]})),
    );
    command(
        &mut doc,
        item(
            "arc",
            json!({"points": [[170, 160], [172, 160], [170, 162]]}),
        ),
    );
    command(
        &mut doc,
        item("text", json!({"text": "A", "at": [155, 155]})),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[152, 152], [162, 152], [162, 158], [152, 158]],
                                     "depth": 0.5}}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_break": {"direction": "vertical", "from": [160, 155], "to": [160, 165]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [175, 155], "radius": 3, "at": [150, 60]}),
    );
    // The y axis turned over, then 1 mm to the left.
    let moved = BlankMove {
        turn: [[1.0, 0.0], [0.0, -1.0]],
        shift: [-1.0, 0.0],
    };
    let mut sheet = first_sheet(&doc);
    let letters = doc.drawings()[0].defaults.text(None);
    follow_blank(
        &mut sheet,
        1,
        moved,
        letters,
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    )
    .expect("the breaks follow a mirror along the view's axes");
    let view = sheet.view(1).expect("the view");
    assert_eq!(
        view.kind,
        ViewKind::Base {
            direction: ViewDirection::Given {
                toward_eye: [1.0, 0.0, 0.0],
                x_axis: [0.0, 0.0, 1.0],
            }
        }
    );
    let mut lines = 0;
    for drawn in &view.sketch {
        match drawn {
            SketchItem::Line { from, to, .. } => {
                lines += 1;
                assert!(
                    near(*from, [9.0, -5.0]) && near(*to, [19.0, -5.0]),
                    "{drawn:?}"
                );
            }
            SketchItem::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                // From where its end went to where its start went.
                assert!(
                    near(*center, [19.0, -10.0]) && (radius - 2.0).abs() < NEAR,
                    "{drawn:?}"
                );
                assert!(
                    (start - 1.5 * PI).abs() < NEAR && (end - 2.0 * PI).abs() < NEAR,
                    "{drawn:?}"
                );
            }
            SketchItem::Text { at, .. } => {
                let middle = [text_width("A", letters) / 2.0, letters / 2.0];
                let carried = moved.at([5.0 + middle[0], 5.0 + middle[1]]);
                assert!(
                    near(*at, [carried[0] - middle[0], carried[1] - middle[1]]),
                    "{drawn:?}"
                );
            }
            SketchItem::Hatch { .. } => panic!("no hatch was drawn"),
        }
    }
    assert_eq!(lines, 1);
    let corners = &view.local_sections[0].boundary;
    let want: [P2; 4] = [[1.0, -2.0], [11.0, -2.0], [11.0, -8.0], [1.0, -8.0]];
    assert!(
        corners.len() == 4 && corners.iter().zip(&want).all(|(a, b)| near(*a, *b)),
        "{corners:?}"
    );
    // The band across y 5..15 across y -15..-5.
    let band = &view.breaks[0];
    assert_eq!(band.direction, BreakDirection::Vertical);
    assert!(
        (band.from + 15.0).abs() < NEAR && (band.to + 5.0).abs() < NEAR,
        "{band:?}"
    );
    let detail = sheet
        .views
        .iter()
        .find(|v| matches!(v.kind, ViewKind::Detail { .. }))
        .expect("the detail");
    let ViewKind::Detail { center, .. } = &detail.kind else {
        unreachable!()
    };
    assert!(near(*center, [24.0, -5.0]), "{center:?}");
}

#[test]
fn breaks_follow_a_quarter_turn_and_refuse_any_other() {
    let mut doc = plate();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_break": {"direction": "horizontal", "from": [155, 160], "to": [165, 160]}}),
    );
    let placed = first_sheet(&doc);
    let band = &placed.view(1).expect("the view").breaks[0];
    assert_eq!(band.direction, BreakDirection::Horizontal);
    assert!(
        (band.from - 5.0).abs() < NEAR && (band.to - 15.0).abs() < NEAR,
        "{band:?}"
    );

    // A quarter turn: the band across x 5..15 is one across y -35..-25.
    let mut sheet = placed.clone();
    follow_blank(
        &mut sheet,
        1,
        quarter(),
        3.5,
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    )
    .expect("a quarter turn");
    let band = &sheet.view(1).expect("the view").breaks[0];
    assert_eq!(band.direction, BreakDirection::Vertical);
    assert!(
        (band.from + 35.0).abs() < NEAR && (band.to + 25.0).abs() < NEAR,
        "{band:?}"
    );

    // A turn of 30 degrees: refused in words, the breaks named.
    let (s, c) = 30f64.to_radians().sin_cos();
    let mut sheet = placed.clone();
    let error = follow_blank(
        &mut sheet,
        1,
        BlankMove {
            turn: [[c, -s], [s, c]],
            shift: [0.0, 0.0],
        },
        3.5,
        [0.0, 0.0, 1.0],
        [c, s, 0.0],
    )
    .expect_err("not a quarter turn");
    assert!(error.0.contains("Remove Breaks"), "{}", error.0);
    assert!(
        !error.0.chars().any(|ch| ch.is_ascii_digit()),
        "{}",
        error.0
    );
}
