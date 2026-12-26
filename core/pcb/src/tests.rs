// SPDX-License-Identifier: MIT
//! The reader on the sample board (`testdata/sample.kicad_pcb`, written
//! for these tests) and on small boards of the older formats.

use std::path::{Path, PathBuf};

use crate::*;

fn sample() -> Board {
    parse_board(SAMPLE_BOARD).expect("the sample board reads")
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn footprint<'a>(board: &'a Board, reference: &str) -> &'a Footprint {
    board
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .unwrap_or_else(|| panic!("no footprint {reference}"))
}

#[test]
fn the_sample_board_s_outline_is_one_area_with_its_cutout() {
    let board = sample();
    assert!(near(board.thickness, 1.6));
    assert_eq!(board.version, 20240108);
    let (areas, open) = outline_areas(&board);
    assert_eq!(open, 0, "every outline curve closes");
    assert_eq!(areas.len(), 1, "{areas:?}");
    let area = &areas[0];
    // Four lines and the rounded corner, from the place origin (0, 30) of
    // the file, y up: the board lies in x 0..50, y 0..30.
    assert_eq!(area.outer.segs.len(), 5);
    let arcs = area
        .outer
        .segs
        .iter()
        .filter(|s| matches!(s, Seg::Arc { .. }))
        .count();
    assert_eq!(arcs, 1);
    let [lo, hi] = area.outer.bounds();
    assert!(near2(lo, [0.0, 0.0]) && (hi[0] - 50.0).abs() < 1e-3 && (hi[1] - 30.0).abs() < 1e-3);
    // The rounded corner is at the board's lower right, y up: x 50, y 0.
    let corner = area.outer.segs.iter().find_map(|s| match s {
        Seg::Arc { center, .. } => Some(*center),
        _ => None,
    });
    // The file gives the arc's middle point to 6 decimals, so its centre is
    // found within a few micrometres.
    let corner = corner.unwrap();
    assert!(
        (corner[0] - 47.0).abs() < 1e-5 && (corner[1] - 3.0).abs() < 1e-5,
        "{corner:?}"
    );
    // The corners meet: each curve starts where the one before ends.
    let n = area.outer.segs.len();
    for i in 0..n {
        let (_, end) = area.outer.segs[i].ends().unwrap();
        let (start, _) = area.outer.segs[(i + 1) % n].ends().unwrap();
        assert_eq!(end, start);
    }
    // The round cutout is its hole.
    assert_eq!(area.holes.len(), 1);
    match area.holes[0].segs.as_slice() {
        [Seg::Circle { center, radius }] => {
            assert!(near2(*center, [40.0, 10.0]) && near(*radius, 1.5));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn holes_are_drilled_as_chosen() {
    let board = sample();
    let all = holes(&board, HoleChoice::All);
    // Two header pins, two mounting holes, a via.
    assert_eq!(all.len(), 5, "{all:?}");
    let at = |p: P2| all.iter().find(|h| near2(h.center, p));
    let mounting = at([4.0, 26.0]).expect("H1 at (4, 4) in the file");
    assert!(near(mounting.width, 3.2) && mounting.is_round());
    assert!(at([4.0, 4.0]).is_some(), "H2");
    assert!(near(at([25.0, 8.0]).expect("the via").width, 0.3));
    assert!(near(at([10.0, 12.0]).expect("pin 1").width, 1.0));
    // Pin 2, 2.54 mm from pin 1 along the footprint turned 90 degrees on
    // the bottom.
    assert!(at([7.46, 12.0]).is_some(), "pin 2: {all:?}");

    let mounting: Vec<Drill> = holes(&board, HoleChoice::Mounting);
    assert_eq!(mounting.len(), 2, "{mounting:?}");
    assert!(mounting.iter().all(|h| near(h.width, 3.2)));
    assert!(holes(&board, HoleChoice::None).is_empty());
    // None of them overlaps another: one group.
    assert_eq!(separate_holes(&all).len(), 1);
}

#[test]
fn overlapping_holes_go_into_groups_of_their_own() {
    let hole = |x: f64, d: f64| Drill {
        center: [x, 0.0],
        width: d,
        height: d,
        angle: 0.0,
    };
    let groups = separate_holes(&[hole(0.0, 2.0), hole(1.5, 2.0), hole(10.0, 1.0)]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), 2);
    assert_eq!(groups[1].len(), 1);
}

#[test]
fn footprints_are_placed_with_their_properties() {
    let board = sample();
    assert_eq!(board.footprints.len(), 5);
    let r1 = footprint(&board, "R1");
    assert_eq!(r1.lib_id, "Resistor_SMD:R_0603_1608Metric");
    assert_eq!(r1.name(), "R_0603_1608Metric");
    assert_eq!(r1.value, "10k");
    assert!(near2(r1.position, [20.0, 15.0]) && near(r1.angle, 90.0) && !r1.bottom);
    assert!(r1.is_part() && !r1.is_mounting_hole());
    // The empty Datasheet is left out; Footprint, Description and MPN kept.
    let keys: Vec<&str> = r1.properties.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["Footprint", "Description", "MPN"]);
    assert_eq!(r1.models.len(), 1);
    assert_eq!(r1.models[0].path, "${KIPRJMOD}/3d/R_0603_1608Metric.wrl");

    let j1 = footprint(&board, "J1");
    assert!(j1.bottom && near2(j1.position, [10.0, 12.0]) && near(j1.angle, 90.0));
    assert_eq!(j1.value, "Conn_01x02");
    assert_eq!(j1.models[0].rotate, [0.0, 0.0, 90.0]);
    // Its courtyard in its own coordinates: the file's, as it is turned
    // over by its placement.
    let [lo, hi] = j1.footprint_box().unwrap();
    assert!(
        near2(lo, [-1.8, -4.35]) && near2(hi, [1.8, 1.8]),
        "{lo:?} {hi:?}"
    );

    // On the top, its own y is the file's negated.
    let [lo, hi] = r1.footprint_box().unwrap();
    assert!(near2(lo, [-1.48, -0.73]) && near2(hi, [1.48, 0.73]));

    let h1 = footprint(&board, "H1");
    assert!(h1.is_mounting_hole() && !h1.is_part());
    let parts = board.footprints.iter().filter(|f| f.is_part()).count();
    assert_eq!(parts, 3);
}

#[test]
fn copper_and_silkscreen_of_each_side() {
    let board = sample();
    // Top: four resistor pads, the header's two rings, H2's ring, the
    // via's ring and the track.
    let top = copper(&board, true);
    assert_eq!(top.len(), 9, "{top:?}");
    // Bottom: the header's rings, H2's ring, the via.
    let bottom = copper(&board, false);
    assert_eq!(bottom.len(), 4, "{bottom:?}");
    // The board's line, R1's line and the board's curve in 21 straight
    // pieces on the top; no drawn item below.
    assert_eq!(silkscreen(&board, true).len(), 2 + 21);
    assert!(silkscreen(&board, false).is_empty());
    // R1's and R2's references and the board's text on the top, J1's
    // reference on the bottom; hidden ones and those of other layers are
    // not read.
    let texts: Vec<(&str, &str)> = board
        .texts
        .iter()
        .map(|t| (t.text.as_str(), t.layer.as_str()))
        .collect();
    assert_eq!(
        texts,
        [
            ("R1", "F.SilkS"),
            ("R2", "F.SilkS"),
            ("J1", "B.SilkS"),
            ("SAMPLE", "F.SilkS")
        ]
    );
    assert!(board.texts.iter().all(|t| !t.knockout) && board.text_boxes.is_empty());
    assert!(board.texts.iter().all(|t| !t.names_variable()));
}

/// The lowest and highest corner of areas' outer loops.
fn bounds(areas: &[Area]) -> [P2; 2] {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for a in areas {
        let [l, h] = a.outer.bounds();
        for k in 0..2 {
            lo[k] = lo[k].min(l[k]);
            hi[k] = hi[k].max(h[k]);
        }
    }
    [lo, hi]
}

fn near_bounds(b: [P2; 2], lo: P2, hi: P2) -> bool {
    let close = |a: P2, b: P2| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
    close(b[0], lo) && close(b[1], hi)
}

#[test]
fn a_bezier_curve_s_stroke_is_drawn_along_it() {
    let board = sample();
    // The curve from (2, 12) to (10, 12) in the file, sagging to y 13.5 in
    // its middle: (2, 18) to (10, 18) and down to y 16.5 on the board, its
    // stroke 0.15 mm wide with round ends.
    let curve: Vec<Area> = silkscreen(&board, true)
        .into_iter()
        .filter(|a| {
            let [lo, hi] = a.outer.bounds();
            lo[1] > 16.0 && hi[1] < 18.5 && lo[0] > 1.0 && hi[0] < 11.0
        })
        .collect();
    assert_eq!(curve.len(), 21);
    // Its round ends where the curve's are; its lowest point within the
    // stroke tolerance (the pieces' corners lie on the curve, its lowest
    // point between two). Bounds of sampled round ends: within 1 µm.
    let [lo, hi] = bounds(&curve);
    let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
    assert!(
        close(hi[0], 10.075) && close(hi[1], 18.075) && close(lo[0], 1.925),
        "{lo:?} {hi:?}"
    );
    assert!(
        lo[1] >= 16.425 - 1e-3 && lo[1] < 16.425 + STROKE_TOLERANCE,
        "{lo:?}"
    );
    // Each piece within the tolerance of the curve: a stroke of the whole
    // curve, sampled, lies in the pieces.
    let seg = Seg::Bezier {
        points: [[2.0, 18.0], [4.0, 16.0], [8.0, 16.0], [10.0, 18.0]],
    };
    let mut points = Vec::new();
    seg.sample(&mut points);
    for p in points {
        assert!(
            curve.iter().any(|a| a.outer.contains(p)),
            "{p:?} is not in the stroke"
        );
    }
    // An arc wider than twice its radius is drawn as its points' stroke
    // too, not left out.
    let arc = Seg::Arc {
        center: [0.0, 0.0],
        start: [0.2, 0.0],
        end: [0.0, 0.2],
        ccw: true,
    };
    let wide = Area::stroke(&arc, 1.0);
    assert!(wide.len() > 1);
    let b = bounds(&wide);
    assert!(near_bounds(b, [-0.5, -0.5], [0.7, 0.7]), "{b:?}");
}

#[test]
fn the_sample_board_s_texts_are_placed_as_the_file_places_them() {
    let board = sample();
    let text = |s: &str| board.texts.iter().find(|t| t.text == s).unwrap();
    // R1's reference, 1.43 mm above it in its footprint turned 90 degrees:
    // to its left on the board, turned with it.
    let r1 = text("R1");
    assert!(
        near2(r1.at, [18.57, 15.0]) && near(r1.angle, 90.0),
        "{r1:?}"
    );
    assert_eq!((r1.halign, r1.valign), (HAlign::Center, VAlign::Center));
    assert!(near2(r1.size, [1.0, 1.0]) && !r1.mirrored && r1.face.is_none());
    let r2 = text("R2");
    assert!(near2(r2.at, [30.0, 16.43]) && near(r2.angle, 0.0));
    // J1's on the bottom, mirrored.
    let j1 = text("J1");
    assert!(near2(j1.at, [12.33, 12.0]) && near(j1.angle, 90.0) && j1.mirrored);
    let sample_text = text("SAMPLE");
    assert!(near2(sample_text.at, [25.0, 25.0]) && near2(sample_text.size, [1.5, 1.5]));
}

/// A font of box letters for the layout: each 0.5 wide and 1 high (its
/// capitals' height) with a 0.6 advance; `O` with a counter.
fn box_font(text: &str) -> TextGlyphs {
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64, ccw: bool| {
        let mut c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        if !ccw {
            c.reverse();
        }
        (0..4)
            .map(|i| vec![c[i], c[(i + 1) % 4]])
            .collect::<Vec<_>>()
    };
    TextGlyphs {
        cap_height: 1.0,
        strokes: false,
        glyphs: text
            .chars()
            .map(|c| match c {
                '\n' => GlyphOutline::default(),
                'O' => GlyphOutline {
                    advance: 0.6,
                    contours: vec![
                        rect(0.0, 0.0, 0.5, 1.0, true),
                        rect(0.1, 0.1, 0.4, 0.9, false),
                    ],
                },
                _ => GlyphOutline {
                    advance: 0.6,
                    contours: vec![rect(0.0, 0.0, 0.5, 1.0, true)],
                },
            })
            .collect(),
    }
}

fn board_text(s: &str, size: P2, halign: HAlign, valign: VAlign) -> BoardText {
    BoardText {
        text: s.to_owned(),
        layer: "F.SilkS".to_owned(),
        at: [10.0, 20.0],
        angle: 0.0,
        size,
        thickness: 0.0,
        bold: false,
        italic: false,
        face: None,
        halign,
        valign,
        mirrored: false,
        line_spacing: 1.0,
        knockout: false,
    }
}

#[test]
fn a_text_is_laid_out_by_its_justification_size_mirror_and_turn() {
    let lay = |t: &BoardText| text_areas(t, &box_font(&t.text));
    // In the board program's own font, without a pen: its capitals 2 mm
    // high, two letters 2.4 mm apart pen to pen. From the anchor at its
    // left; its block (1.17 heights) ending there, the baseline 0.17
    // heights above it and the font's own 1/21 of a height below that.
    let base = 0.34 - 2.0 / 21.0;
    let t = board_text("AB", [2.0, 2.0], HAlign::Left, VAlign::Bottom);
    let areas = lay(&t);
    assert_eq!(areas.len(), 2);
    let b = bounds(&areas);
    assert!(
        near_bounds(b, [10.0, 20.0 + base], [12.2, 22.0 + base]),
        "{b:?}"
    );
    assert!(near_bounds(
        bounds(&areas[..1]),
        [10.0, 20.0 + base],
        [11.0, 22.0 + base]
    ));
    // About the anchor: the block's middle there, the baseline 0.415
    // heights below it.
    let t = board_text("AB", [2.0, 2.0], HAlign::Center, VAlign::Center);
    let low = 20.0 - 0.83 - 2.0 / 21.0;
    assert!(near_bounds(bounds(&lay(&t)), [8.8, low], [11.0, low + 2.0]));
    // Ending at the anchor, the block's top there: the baseline a height
    // below it.
    let t = board_text("AB", [2.0, 2.0], HAlign::Right, VAlign::Top);
    let low = 18.0 - 2.0 / 21.0;
    assert!(near_bounds(bounds(&lay(&t)), [7.6, low], [9.8, low + 2.0]));
    // Mirrored: running to the left of its anchor, its first letter
    // nearest to it.
    let mut t = board_text("AB", [2.0, 2.0], HAlign::Left, VAlign::Bottom);
    t.mirrored = true;
    let areas = lay(&t);
    assert!(near_bounds(
        bounds(&areas),
        [7.8, 20.0 + base],
        [10.0, 22.0 + base]
    ));
    assert!(near_bounds(
        bounds(&areas[..1]),
        [9.0, 20.0 + base],
        [10.0, 22.0 + base]
    ));
    // Turned 90 degrees: reading upwards, its letters' feet to the right.
    let mut t = board_text("AB", [2.0, 2.0], HAlign::Left, VAlign::Bottom);
    t.angle = 90.0;
    assert!(near_bounds(
        bounds(&lay(&t)),
        [8.0 - base, 20.0],
        [10.0 - base, 22.2]
    ));
    // A width half its height: the letters half as wide.
    let t = board_text("AB", [2.0, 1.0], HAlign::Left, VAlign::Bottom);
    assert!(near_bounds(
        bounds(&lay(&t)),
        [10.0, 20.0 + base],
        [11.1, 22.0 + base]
    ));
    // Two lines 1.6099 heights apart, the first one's baseline a height
    // (and 1/21 of one) below the anchor.
    let t = board_text("A\nB", [1.0, 1.0], HAlign::Left, VAlign::Top);
    let areas = lay(&t);
    assert_eq!(areas.len(), 2);
    let first = 20.0 - 1.0 - 1.0 / 21.0;
    assert!(near_bounds(
        bounds(&areas[..1]),
        [10.0, first],
        [10.5, first + 1.0]
    ));
    let second = first - STROKE_LINE_PITCH;
    assert!(near_bounds(
        bounds(&areas[1..]),
        [10.0, second],
        [10.5, second + 1.0]
    ));
    // In a font the file names: its em 1.4 heights, the baseline on the
    // layout's, the lines 1.68 heights apart.
    let mut t = board_text("A\nB", [1.0, 1.0], HAlign::Left, VAlign::Top);
    t.face = Some("Some Face".to_owned());
    let areas = lay(&t);
    assert!(near_bounds(bounds(&areas[..1]), [10.0, 19.0], [10.7, 20.4]));
    assert!(near_bounds(
        bounds(&areas[1..]),
        [10.0, 19.0 - LINE_PITCH],
        [10.7, 20.4 - LINE_PITCH]
    ));
    // A letter's counter is a hole in it.
    let t = board_text("O", [1.0, 1.0], HAlign::Left, VAlign::Bottom);
    let areas = lay(&t);
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].holes.len(), 1);
}

/// The lowest y of each area's outline.
fn bottoms(areas: &[Area]) -> Vec<f64> {
    areas.iter().map(|a| a.outer.bounds()[0][1]).collect()
}

#[test]
fn the_layout_is_the_board_program_s_drawing() {
    // Measured in the board program (mitcad#3141): its own drawing of a
    // capital H of height 1 in texts of one, two and three lines, by
    // justification, line spacing, pen and font, each line's lowest ink
    // (mm, y up, from the anchor). In its own font a capital's strokes are
    // the height high and the pen rounds them, so the box font's capitals
    // (as high as its capitals' height) stand where its H's ink is.
    struct Case {
        text: &'static str,
        height: f64,
        pen: f64,
        face: bool,
        valign: VAlign,
        spacing: f64,
        lows: &'static [f64],
    }
    let cases = [
        Case {
            text: "H\nH",
            height: 1.0,
            pen: 0.0001,
            face: false,
            valign: VAlign::Top,
            spacing: 1.0,
            lows: &[-1.047659, -2.657603],
        },
        Case {
            text: "H\nH\nH",
            height: 1.0,
            pen: 0.0001,
            face: false,
            valign: VAlign::Top,
            spacing: 1.0,
            lows: &[-1.047659, -2.657603, -4.267547],
        },
        Case {
            text: "H\nH",
            height: 1.0,
            pen: 0.0001,
            face: false,
            valign: VAlign::Bottom,
            spacing: 1.0,
            lows: &[1.732277, 0.122341],
        },
        Case {
            text: "H\nH",
            height: 1.0,
            pen: 0.0001,
            face: false,
            valign: VAlign::Center,
            spacing: 1.0,
            lows: &[0.342305, -1.267631],
        },
        Case {
            text: "H\nH",
            height: 1.0,
            pen: 0.0001,
            face: false,
            valign: VAlign::Top,
            spacing: 2.0,
            lows: &[-1.047659, -4.267547],
        },
        Case {
            text: "H",
            height: 1.0,
            pen: 0.0001,
            face: false,
            valign: VAlign::Center,
            spacing: 1.0,
            lows: &[-0.462659],
        },
        Case {
            text: "H",
            height: 1.0,
            pen: 0.2,
            face: false,
            valign: VAlign::Top,
            spacing: 1.0,
            lows: &[-1.136363],
        },
        // A font the file names: its baseline where the layout puts it.
        Case {
            text: "H\nH",
            height: 1.0,
            pen: 0.15,
            face: true,
            valign: VAlign::Top,
            spacing: 1.0,
            lows: &[-1.0, -2.68],
        },
        Case {
            text: "H",
            height: 1.0,
            pen: 0.15,
            face: true,
            valign: VAlign::Bottom,
            spacing: 1.0,
            lows: &[0.17],
        },
        Case {
            text: "H",
            height: 2.0,
            pen: 0.15,
            face: true,
            valign: VAlign::Center,
            spacing: 1.0,
            lows: &[-0.83],
        },
    ];
    for c in &cases {
        let mut t = board_text(c.text, [c.height, c.height], HAlign::Left, c.valign);
        t.at = [0.0, 0.0];
        t.thickness = c.pen;
        t.line_spacing = c.spacing;
        if c.face {
            t.face = Some("A Face".to_owned());
        }
        let areas = text_areas(&t, &box_font(c.text));
        let lows = bottoms(&areas);
        assert_eq!(lows.len(), c.lows.len());
        for (got, want) in lows.iter().zip(c.lows) {
            // The board program draws round pen ends in pieces within
            // 1 µm inside them.
            assert!((got - want).abs() < 1e-3, "{}: {lows:?}", c.text);
        }
    }
    // The H of the pen 0.2: as high as the height and the pen, 1.2 mm.
    let mut t = board_text("H", [1.0, 1.0], HAlign::Left, VAlign::Top);
    t.thickness = 0.2;
    let [lo, hi] = bounds(&text_areas(&t, &box_font("H")));
    assert!((hi[1] - lo[1] - 1.2).abs() < 1e-9, "{lo:?} {hi:?}");
    assert!((hi[1] - 20.0 - 0.061925).abs() < 1e-3, "{hi:?}");
}

fn conventions() -> Board {
    parse_board(CONVENTIONS_BOARD).expect("the conventions board reads")
}

#[test]
fn a_pad_s_angle_is_its_angle_on_the_board() {
    // The footprint turned 30 degrees, its pad 45 degrees more in it: the
    // file writes the pad's 75, its angle on the board, the footprint's
    // turn included.
    let board = conventions();
    let u1 = footprint(&board, "U1");
    assert!(near(u1.angle, 30.0));
    let pad = &u1.pads[0];
    // The pad at (2, 0) in the footprint: 2 mm along the footprint's turn
    // from (10, 10), y up: (11.732, -9).
    let [lo, hi] = pad.copper[0].outer.bounds();
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    assert!(near2(center, [10.0 + 3f64.sqrt(), -9.0]), "{center:?}");
    // Its 2 mm side along 75 degrees: 1 mm each way along it, 0.5 mm
    // across.
    let along = [75f64.to_radians().cos(), 75f64.to_radians().sin()];
    let across = [-along[1], along[0]];
    let reach = |dir: P2| {
        pad.copper[0]
            .outer
            .points()
            .iter()
            .map(|p| (p[0] - center[0]) * dir[0] + (p[1] - center[1]) * dir[1])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    assert!(near(reach(along), 1.0), "{}", reach(along));
    assert!(near(reach(across), 0.5), "{}", reach(across));
}

#[test]
fn a_bottom_footprint_s_pad_is_where_the_file_puts_it() {
    // The bottom footprint at (30, 20) turned 30 degrees, written turned
    // over: its pad at (2, 1) of the file's footprint lies at
    // (30 + 2 cos 30 + sin 30, -(20 - 2 sin 30 + cos 30)) on the board.
    let board = conventions();
    let u2 = footprint(&board, "U2");
    assert!(u2.bottom && near(u2.angle, 30.0));
    let (s, c) = 30f64.to_radians().sin_cos();
    let hole = u2.pads[0].drill.unwrap();
    assert!(
        near2(hole.center, [30.0 + 2.0 * c + s, -(20.0 - 2.0 * s + c)]),
        "{:?}",
        hole.center
    );
    assert_eq!(u2.models[0].rotate, [90.0, 0.0, 90.0]);
    assert_eq!(u2.models[0].offset, [1.0, 2.0, 3.0]);
}

#[test]
fn texts_keep_upright_and_take_their_variables() {
    let board = conventions();
    let text = |s: &str| {
        board
            .texts
            .iter()
            .find(|t| t.text == s)
            .unwrap_or_else(|| panic!("no text {s}: {:?}", board.texts))
    };
    // The footprint's own text at 210 degrees reads the right way up: 30;
    // its variables are its reference and its MPN property.
    let own = text("U1-X-1");
    assert!(
        near(own.angle, 30.0) && own.halign == HAlign::Left,
        "{own:?}"
    );
    // The board's text of two lines, bold, letters half as wide as high
    // (the file writes the height first, as the board program reads it),
    // to the left of and above its anchor, its pen the file's.
    let two = text("A\nB");
    assert!(two.bold && near2(two.size, [2.0, 1.0]) && near(two.thickness, 0.3));
    assert_eq!((two.halign, two.valign), (HAlign::Right, VAlign::Bottom));
    // The title block's revision is put in; without its project file a
    // project's variable stays as written.
    text("REV C ${PROJECT_ONLY}");
    let unknown: Vec<&str> = board
        .texts
        .iter()
        .filter(|t| t.names_variable())
        .map(|t| t.text.as_str())
        .collect();
    assert_eq!(unknown, ["REV C ${PROJECT_ONLY}"]);
    // A text on the top copper is read for the copper.
    assert_eq!(text("On copper").layer, "F.Cu");
    // U2's reference on the bottom, mirrored, from its left.
    let u2 = text("U2");
    assert_eq!(u2.layer, "B.SilkS");
    assert!(u2.mirrored && u2.halign == HAlign::Left);
    // The knockout text is read as one, the text box as a box.
    let knocked: Vec<&str> = board
        .texts
        .iter()
        .filter(|t| t.knockout)
        .map(|t| t.text.as_str())
        .collect();
    assert_eq!(knocked, ["KNOCKOUT"]);
    assert_eq!(board.text_boxes.len(), 1);
    assert_eq!(board.texts.len(), 7);
}

#[test]
fn the_project_file_s_variables_are_put_in_after_the_board_s() {
    // The project file beside the conventions board gives PROJECT_ONLY and
    // REVISION; the board program draws `REV C P7`: the title block's
    // revision before the project's (mitcad#3141).
    let project = [
        ("PROJECT_ONLY".to_owned(), "P7".to_owned()),
        ("REVISION".to_owned(), "Z".to_owned()),
    ];
    assert!(CONVENTIONS_PROJECT.contains("\"PROJECT_ONLY\": \"P7\""));
    let board = parse_board_with(CONVENTIONS_BOARD, &project).unwrap();
    let rev = board
        .texts
        .iter()
        .find(|t| t.text.starts_with("REV"))
        .unwrap();
    assert_eq!(rev.text, "REV C P7");
    assert!(board.texts.iter().all(|t| !t.names_variable()));
    // Its outline: the eight characters of the text filled in (the box
    // font draws a space as a box too), about its anchor (20, -28):
    // 8 × 0.69 mm along the line, less the last box's 0.115 mm after it.
    let areas = text_areas(rev, &box_font(&rev.text));
    assert_eq!(areas.len(), 8);
    let [lo, hi] = bounds(&areas);
    assert!(
        near(lo[0], 20.0 - 2.76) && near(hi[0], 20.0 + 2.76 - 0.115),
        "{lo:?} {hi:?}"
    );
    // As the board program draws it, its ink 1.15 mm high (the height and
    // the pen), from 0.5298 mm below its anchor.
    assert!(
        (lo[1] - (-28.0 - 0.529819)).abs() < 1e-5 && (hi[1] - lo[1] - 1.15).abs() < 1e-9,
        "{lo:?} {hi:?}"
    );
}

#[test]
fn a_knockout_text_is_a_box_with_its_letters_cut_out() {
    // The conventions board's knockout text, centred at (5, -25), height 1,
    // pen 0.15: the box around its letters' ink in its own frame, wider
    // by the board program's margin, a ninth of the height (more than half
    // the pen). The board program's box spans y from 24.268708 to
    // 25.640930 (the file's y down): its letters' ink and the margin.
    let board = conventions();
    let t = board.texts.iter().find(|t| t.knockout).unwrap();
    let font = box_font(&t.text);
    let k = knockout(t, &font).expect("a knockout text");
    assert!(k.area.holes.is_empty());
    assert_eq!(k.area.outer.segs.len(), 4);
    let [lo, hi] = k.area.outer.bounds();
    assert!(
        (lo[1] + 25.640930).abs() < 1e-5 && (hi[1] + 24.268708).abs() < 1e-5,
        "{lo:?} {hi:?}"
    );
    // Its letters are the text's, inside the box by the margin all round.
    assert_eq!(k.letters, text_areas(t, &font));
    assert_eq!(k.letters.len(), 8);
    let [llo, lhi] = bounds(&k.letters);
    let margin = 1.0 / 9.0;
    assert!(
        near2(lo, [llo[0] - margin, llo[1] - margin]),
        "{lo:?} {llo:?}"
    );
    assert!(
        near2(hi, [lhi[0] + margin, lhi[1] + margin]),
        "{hi:?} {lhi:?}"
    );
    // A text that is not one has none.
    let plain = board.texts.iter().find(|t| !t.knockout).unwrap();
    assert!(knockout(plain, &box_font(&plain.text)).is_none());
    // Turned with its text: a knockout text at 30° has its box at 30°.
    let mut turned = t.clone();
    turned.angle = 30.0;
    let k = knockout(&turned, &font).unwrap();
    let p = k.area.outer.points();
    let edge = [p[1][0] - p[0][0], p[1][1] - p[0][1]];
    assert!(near(edge[1].atan2(edge[0]).to_degrees(), 30.0), "{edge:?}");
    // For its thin body: the box, its letters to be cut out, a point
    // inside it off the letters.
    let parts = knockout_parts(vec![knockout(t, &font).unwrap()], &[]);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].knocked_out.len(), 8);
    let probe = parts[0].probe.expect("a point inside");
    assert!(parts[0].area.outer.contains(probe));
    assert!(
        parts[0]
            .knocked_out
            .iter()
            .all(|l| !l.outer.contains(probe))
    );
}

#[test]
fn a_text_box_wraps_its_text_inside_its_margins_with_its_border() {
    // The conventions board's text box (30, 2) to (38, 6), margins 0.8,
    // border 0.1, its text from its top left: the board program anchors
    // the text at (30.75, 2.75), the margin less half the border in from
    // the corner, and breaks it into `In a` and `box` (mitcad#3141).
    let board = conventions();
    let b = &board.text_boxes[0];
    assert_eq!(b.text.text, "In a box");
    assert_eq!(b.text.layer, "F.SilkS");
    assert!(near2(b.text.at, [30.75, -2.75]), "{:?}", b.text.at);
    assert_eq!((b.text.halign, b.text.valign), (HAlign::Left, VAlign::Top));
    assert_eq!(b.border, Some(0.1));
    assert!(near(b.column, 8.0 - 1.6));
    assert!(near2(b.corners[0], [30.0, -2.0]) && near2(b.corners[2], [38.0, -6.0]));
    // In the box font the text fits the column on one line; in a column
    // of 3 mm (2.85 mm less the pen) it breaks where the board program
    // breaks it in its own font.
    let font = box_font(&b.text.text);
    assert_eq!(wrapped(b, &font).text, "In a box");
    let mut narrow = b.clone();
    narrow.column = 3.0;
    assert_eq!(wrapped(&narrow, &font).text, "In a\nbox");
    // A word longer than the column stays whole.
    narrow.column = 1.0;
    assert_eq!(wrapped(&narrow, &font).text, "In\na\nbox");
    // Drawn: its letters (seven, the box font drawing the space at the
    // break as none) and the border's four bands. The second line's
    // lowest ink where the board program's is, 5.474763 below the file's
    // origin.
    narrow.column = 3.0;
    let areas = text_box_areas(&narrow, &font);
    assert_eq!(areas.len(), 7 + 4);
    let letters = &areas[..7];
    let low = bottoms(letters).into_iter().fold(f64::INFINITY, f64::min);
    assert!((low + 5.474763).abs() < 1e-5, "{low}");
    let top = bounds(letters)[1][1];
    assert!((top + 2.714819).abs() < 1e-5, "{top}");
    let border = bounds(&areas[7..]);
    assert!(
        near_bounds(border, [29.95, -6.05], [38.05, -1.95]),
        "{border:?}"
    );
    // A box without its own margins takes half the border and three
    // quarters of the height; a turned box anchors its text in the text's
    // own frame; a hidden one or one on another layer is not read.
    let text = r#"(kicad_pcb (version 20241229)
  (gr_text_box "H" (start 60 10) (end 64 16) (layer "F.SilkS")
    (effects (font (size 1 1) (thickness 0.0001)) (justify left top)))
  (gr_text_box "H" (pts (xy 70 10) (xy 74 10) (xy 74 16) (xy 70 16))
    (margins 0.5 0.6 0.7 0.8) (angle 90) (layer "F.SilkS")
    (effects (font (size 1 1) (thickness 0.0001)) (justify left top))
    (border yes) (stroke (width 0.2) (type solid)))
  (gr_text_box "F" (start 0 0) (end 4 4) (layer "F.Fab")
    (effects (font (size 1 1))))
  (gr_text_box "G" (start 0 0) (end 4 4) (layer "F.SilkS")
    (effects (font (size 1 1)) hide)))"#;
    let board = parse_board(text).unwrap();
    assert_eq!(board.text_boxes.len(), 2);
    // The board program's anchors: (60.75, 10.75) and (70.5, 15.6).
    let plain = &board.text_boxes[0];
    assert!(near2(plain.text.at, [60.75, -10.75]), "{:?}", plain.text.at);
    assert_eq!(plain.border, None);
    let turned = &board.text_boxes[1];
    assert!(near2(turned.text.at, [70.5, -15.6]), "{:?}", turned.text.at);
    assert!(near(turned.text.angle, 90.0) && turned.border == Some(0.2));
    // Its lines along the box's long side, less the top and bottom
    // margins, as the board program takes them for a turned box.
    assert!(near(turned.column, 6.0 - 1.4), "{}", turned.column);
}

#[test]
fn an_older_arc_s_angle_runs_clockwise_as_the_board_is_seen() {
    // The version 5 arc: its centre (0, 0), its start (10, 0), 90 degrees:
    // clockwise on the screen, whose y points down, so to (0, 10) in the
    // file, (0, -10) on the board: a quarter disc below the x axis.
    let text = r#"(kicad_pcb (version 20171130) (host pcbnew 5.1)
  (gr_arc (start 0 0) (end 10 0) (angle 90) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 0 10) (end 0 0) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 0 0) (end 10 0) (layer Edge.Cuts) (width 0.1)))"#;
    let board = parse_board(text).unwrap();
    let (areas, open) = outline_areas(&board);
    assert_eq!((areas.len(), open), (1, 0), "{areas:?}");
    let [lo, hi] = areas[0].outer.bounds();
    assert!(
        near2(lo, [0.0, -10.0]) && near2(hi, [10.0, 0.0]),
        "{lo:?} {hi:?}"
    );
}

#[test]
fn a_rotated_pad_s_outline_turns_with_it() {
    let board = sample();
    let r1 = footprint(&board, "R1");
    // Pad 2 of R1 (0.8 × 0.95, turned 90 degrees with the footprint) lies
    // 0.825 mm towards +y on the board, y up, from (20, 15).
    let pad = r1.pads.iter().find(|p| p.number == "2").unwrap();
    let [lo, hi] = pad.copper[0].outer.bounds();
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    assert!(near2(center, [20.0, 15.825]), "{center:?}");
    assert!((hi[0] - lo[0] - 0.95).abs() < 1e-3, "{lo:?} {hi:?}");
    assert!((hi[1] - lo[1] - 0.8).abs() < 1e-3, "{lo:?} {hi:?}");
}

#[test]
fn model_paths_take_their_variables_and_a_step_file_beside_a_vrml_one() {
    let dir = Path::new("/boards/demo");
    let files: Vec<PathBuf> = vec![
        PathBuf::from("/boards/demo/3d/R_0603_1608Metric.step"),
        PathBuf::from("/lib/3d/Package.3dshapes/QFN.wrl"),
        PathBuf::from("/lib/3d/Package.3dshapes/SOT.step"),
        PathBuf::from("/boards/demo/part.stpz"),
    ];
    let exists = |p: &Path| files.iter().any(|f| f == p);
    let env = |name: &str| (name == "KICAD8_3DMODEL_DIR").then(|| "/lib/3d".to_owned());
    let none = |_: &Path| Vec::new();
    let find = |path: &str| find_model(path, dir, &env, &exists, &none);
    assert_eq!(
        find("${KIPRJMOD}/3d/R_0603_1608Metric.wrl"),
        ModelFile::Found(PathBuf::from("/boards/demo/3d/R_0603_1608Metric.step"))
    );
    assert_eq!(
        find("${KICAD8_3DMODEL_DIR}/Package.3dshapes/SOT.step"),
        ModelFile::Found(PathBuf::from("/lib/3d/Package.3dshapes/SOT.step"))
    );
    assert_eq!(
        find("$(KICAD8_3DMODEL_DIR)/Package.3dshapes/QFN.wrl"),
        ModelFile::Vrml(PathBuf::from("/lib/3d/Package.3dshapes/QFN.wrl"))
    );
    assert_eq!(
        find("part.stpz"),
        ModelFile::Unsupported(PathBuf::from("/boards/demo/part.stpz"))
    );
    assert_eq!(find("${KIPRJMOD}/3d/none.step"), ModelFile::Missing);
    assert_eq!(
        find("${MY_PARTS}/x.step"),
        ModelFile::Unset("MY_PARTS".to_owned())
    );
}

/// The model files of a computer, the installations found in the Windows
/// programs' folder (`installs`) and its environment (`set`).
fn find_on(
    files: &[&str],
    installs: &[&str],
    set: &[(&str, &str)],
) -> impl Fn(&str) -> ModelFile + use<> {
    let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
    let installs: Vec<String> = installs.iter().map(|s| (*s).to_owned()).collect();
    let set: Vec<(String, String)> = set
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |path: &str| {
        let exists = |p: &Path| files.iter().any(|f| f == p);
        let env = |name: &str| set.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
        let subfolders = |p: &Path| {
            if p == Path::new("C:/Program Files/KiCad") {
                installs.clone()
            } else {
                Vec::new()
            }
        };
        find_model(path, Path::new("/boards/demo"), &env, &exists, &subfolders)
    }
}

const WIN10: &str = "C:/Program Files/KiCad/10.0/share/kicad/3dmodels";

#[test]
fn older_library_variables_find_the_only_installed_newer_library() {
    // Version 10 alone, its library STEP files only, no variable set
    // (mitcad#3007): the older names and the unversioned ones find it, a
    // VRML reference its STEP file beside it.
    let cap = format!("{WIN10}/Capacitor_SMD.3dshapes/C_0603_1608Metric.step");
    let res = format!("{WIN10}/Resistor_SMD.3dshapes/R_0603_1608Metric.step");
    let find = find_on(&[&cap, &res], &["10.0", "share", "bin"], &[]);
    for name in [
        "KISYS3DMOD",
        "KICAD_3DMODEL_DIR",
        "KICAD6_3DMODEL_DIR",
        "KICAD9_3DMODEL_DIR",
        "KICAD10_3DMODEL_DIR",
    ] {
        assert_eq!(
            find(&format!(
                "${{{name}}}/Capacitor_SMD.3dshapes/C_0603_1608Metric.wrl"
            )),
            ModelFile::Found(PathBuf::from(&cap)),
            "{name}"
        );
    }
    assert_eq!(
        find("$(KICAD6_3DMODEL_DIR)/Resistor_SMD.3dshapes/R_0603_1608Metric.step"),
        ModelFile::Found(PathBuf::from(&res))
    );
    // A model the library does not have is still missing.
    assert_eq!(
        find("${KISYS3DMOD}/Resistor_SMD.3dshapes/R_0402.wrl"),
        ModelFile::Missing
    );
}

#[test]
fn a_named_installation_present_is_taken_first_and_the_newest_otherwise() {
    let lib =
        |v: &str| format!("C:/Program Files/KiCad/{v}/share/kicad/3dmodels/P.3dshapes/X.step");
    let files = [lib("8.0"), lib("9.0"), lib("10.0"), lib("11.0")];
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    // Listed in no order; a version this code does not know (11) too.
    let find = find_on(&files, &["9.0", "11.0", "8.0", "10.0"], &[]);
    assert_eq!(
        find("${KICAD8_3DMODEL_DIR}/P.3dshapes/X.step"),
        ModelFile::Found(PathBuf::from(lib("8.0")))
    );
    assert_eq!(
        find("${KICAD9_3DMODEL_DIR}/P.3dshapes/X.wrl"),
        ModelFile::Found(PathBuf::from(lib("9.0")))
    );
    assert_eq!(
        find("${KISYS3DMOD}/P.3dshapes/X.step"),
        ModelFile::Found(PathBuf::from(lib("11.0")))
    );
    // A version not installed: the newest installed.
    assert_eq!(
        find("${KICAD7_3DMODEL_DIR}/P.3dshapes/X.step"),
        ModelFile::Found(PathBuf::from(lib("11.0")))
    );
}

#[test]
fn a_set_variable_and_the_project_folder_come_before_the_installed_libraries() {
    let own = "/parts/3d/P.3dshapes/X.step";
    let installed = format!("{WIN10}/P.3dshapes/X.step");
    let project = "/boards/demo/3dmodels/X.step";
    let find = find_on(
        &[own, &installed, project],
        &["10.0"],
        &[
            ("KICAD6_3DMODEL_DIR", "/parts/3d"),
            ("KICAD10_3DMODEL_DIR", " "),
        ],
    );
    assert_eq!(
        find("${KICAD6_3DMODEL_DIR}/P.3dshapes/X.step"),
        ModelFile::Found(PathBuf::from(own))
    );
    // A blank value counts as not set.
    assert_eq!(
        find("${KICAD10_3DMODEL_DIR}/P.3dshapes/X.step"),
        ModelFile::Found(PathBuf::from(&installed))
    );
    assert_eq!(
        find("${KIPRJMOD}/3dmodels/X.wrl"),
        ModelFile::Found(PathBuf::from(project))
    );
}

#[test]
fn the_linux_and_macos_libraries_are_found_as_before() {
    let linux = "/usr/share/kicad/3dmodels/P.3dshapes/X.step";
    let find = find_on(&[linux], &[], &[]);
    assert_eq!(
        find("${KICAD9_3DMODEL_DIR}/P.3dshapes/X.wrl"),
        ModelFile::Found(PathBuf::from(linux))
    );
    let mac = "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels/P.3dshapes/X.step";
    let find = find_on(&[mac], &[], &[]);
    assert_eq!(
        find("${KISYS3DMOD}/P.3dshapes/X.wrl"),
        ModelFile::Found(PathBuf::from(mac))
    );
    let flatpak = "/home/u/.local/share/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad/3dmodels/P.3dshapes/X.step";
    let find = find_on(&[flatpak], &[], &[("HOME", "/home/u")]);
    assert_eq!(
        find("${KICAD8_3DMODEL_DIR}/P.3dshapes/X.step"),
        ModelFile::Found(PathBuf::from(flatpak))
    );
}

#[test]
fn the_older_format_reads_too() {
    // A module of the format before version 6: unquoted names, the older
    // arc (its centre and start, an angle), texts as fp_text, the model's
    // offset in inches as `at`.
    let text = r#"(kicad_pcb (version 20171130) (host pcbnew 5.1)
  (general (thickness 1.2))
  (module Lib:Part (layer F.Cu) (at 10 10 180)
    (fp_text reference U1 (at 0 0) (layer F.SilkS))
    (fp_text value LM358 (at 0 0) (layer F.Fab))
    (pad 1 thru_hole circle (at 1 0 180) (size 1.5 1.5) (drill oval 0.8 1.6) (layers *.Cu *.Mask))
    (model Lib.3dshapes/Part.wrl (at (xyz 0.1 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))
  (gr_line (start 0 0) (end 20 0) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 20 0) (end 20 20) (layer Edge.Cuts) (width 0.1))
  (gr_arc (start 10 20) (end 20 20) (angle 180) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 0 20) (end 0 0) (layer Edge.Cuts) (width 0.1)))"#;
    let board = parse_board(text).unwrap();
    assert!(near(board.thickness, 1.2));
    let u1 = footprint(&board, "U1");
    assert_eq!(u1.value, "LM358");
    assert!(near(u1.models[0].offset[0], 2.54));
    let (areas, open) = outline_areas(&board);
    assert_eq!((areas.len(), open), (1, 0), "{areas:?}");
    // The half circle bulges below the square (y down in the file).
    let [lo, _] = areas[0].outer.bounds();
    assert!((lo[1] + 30.0).abs() < 0.05, "{lo:?}");
    // The slot of pad 1: 0.8 × 1.6, its long side along y turned 180
    // degrees, so still along y.
    let d = u1.pads[0].drill.unwrap();
    assert!(!d.is_round() && near(d.width, 0.8) && near(d.height, 1.6));
    assert!(near2(d.center, [9.0, -10.0]), "{:?}", d.center);
}

#[test]
fn a_damaged_or_other_file_is_refused_in_words() {
    assert!(
        parse_board("(kicad_pcb (version 1)")
            .unwrap_err()
            .contains("a list is not closed")
    );
    assert!(
        parse_board("(kicad_sch (version 1))")
            .unwrap_err()
            .contains("not a printed circuit board")
    );
    assert!(parse_board("hello").is_err());
}

#[test]
fn an_outline_that_does_not_close_is_counted() {
    let text = r#"(kicad_pcb (version 20240108)
  (gr_line (start 0 0) (end 10 0) (layer "Edge.Cuts"))
  (gr_line (start 10 0) (end 10 10) (layer "Edge.Cuts"))
  (gr_rect (start 20 0) (end 30 10) (layer "Edge.Cuts")))"#;
    let board = parse_board(text).unwrap();
    let (areas, open) = outline_areas(&board);
    assert_eq!(areas.len(), 1);
    assert_eq!(open, 2);
}

/// The corners of an outline, each once.
fn corners(area: &Area) -> Vec<P2> {
    area.outer
        .segs
        .iter()
        .filter_map(|s| s.ends())
        .flat_map(|(a, b)| [a, b])
        .fold(Vec::new(), |mut points: Vec<P2>, p| {
            if !points.contains(&p) {
                points.push(p);
            }
            points
        })
}

/// The corners of different outlines that are one point, counted once per
/// pair of outlines, and those less than a micrometre apart (each pair and
/// its distance, mm).
fn meeting_corners(areas: &[&Area]) -> (usize, Vec<(P2, P2, f64)>) {
    let mut near_misses = Vec::new();
    let mut shared = 0;
    for (i, a) in areas.iter().enumerate() {
        for b in areas.iter().skip(i + 1) {
            for p in corners(a) {
                for q in corners(b) {
                    let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
                    if d == 0.0 {
                        shared += 1;
                    } else if d < 1e-6 {
                        near_misses.push((p, q, d));
                    }
                }
            }
        }
    }
    (shared, near_misses)
}

/// A track that bends through an arc track, as a rounded corner is drawn
/// (mitcad#3006; `testdata/arc_joint.kicad_pcb`, a synthetic board written
/// for MitCad, MIT, mitcad#3143: a 4 mm straight track, an arc track of
/// radius 0.8 mm bending it by 60° and a 2.5 mm straight track, 0.2 mm
/// wide): the band of the arc track and the bands of the two straight
/// tracks it joins meet at the same corner points. As the file gives them,
/// they differ by about 1e-7 mm at both joints; points that near made the
/// kernel's fuse of the copper drop a whole track, so corners that meet
/// must be equal, not merely near. The body made of them:
/// `core.board_layers.arc_joint`.
#[test]
fn an_arc_track_s_corners_meet_the_straight_tracks_it_joins_exactly() {
    let board = parse_board(ARC_JOINT_BOARD).expect("the arc joint board reads");
    // The bands as the file's points give them: the two corners at each
    // end of the arc track lie near the straight track's, not on them.
    let drawn: Vec<&Area> = board.drawn.iter().map(|d| &d.area).collect();
    let (shared, near_misses) = meeting_corners(&drawn);
    assert_eq!(shared, 0, "{near_misses:?}");
    assert_eq!(near_misses.len(), 4, "{near_misses:?}");
    let areas = copper(&board, true);
    assert_eq!(areas.len(), 3, "two straight tracks and the arc track");
    let (shared, near_misses) = meeting_corners(&areas.iter().collect::<Vec<_>>());
    assert!(
        near_misses.is_empty(),
        "corners that meet are apart by up to {:e} mm: {near_misses:?}",
        near_misses.iter().map(|m| m.2).fold(0.0, f64::max)
    );
    // Two corners at each end of the arc track.
    assert_eq!(shared, 4);
    // Moved along the round ends, by less than a micrometre: the straight
    // bands are where the file puts them.
    for (area, file) in areas.iter().zip(drawn) {
        for (p, q) in corners(area).iter().zip(corners(file)) {
            assert!(near2(*p, q), "{p:?} {q:?}");
        }
    }
}

/// Tracks that meet at an angle, and tracks a clearance apart, keep their
/// corners where the file's points put them.
#[test]
fn corners_of_tracks_apart_or_at_an_angle_stay() {
    let text = r#"(kicad_pcb (version 20240108)
  (segment (start 10 10) (end 20 10) (width 0.2) (layer "F.Cu") (net 1))
  (segment (start 20 10) (end 20 20) (width 0.2) (layer "F.Cu") (net 1))
  (segment (start 10 10.4) (end 20 10.4) (width 0.2) (layer "F.Cu") (net 2))
  (segment (start 10 10.1003) (end 20 10.1003) (width 0.0002) (layer "F.Cu") (net 3)))"#;
    // The last track's corners lie 2e-4 mm from the first's, beyond
    // CORNER_SNAP.
    let board = parse_board(text).unwrap();
    let areas = copper(&board, true);
    let file: Vec<Area> = board.drawn.iter().map(|d| d.area.clone()).collect();
    assert_eq!(areas, file);
}

/// The holes drilled through a side's copper: the via's, the header's and
/// the mounting hole's lie inside their rings and become holes of them;
/// the track that runs into the via's hole is cut by it; every outline
/// keeps a point inside what is left of it.
#[test]
fn holes_are_taken_out_of_the_copper_they_lie_in_or_cross() {
    let board = sample();
    let drills = holes(&board, HoleChoice::All);
    let parts = layer_parts(copper(&board, true), &drills);
    assert_eq!(parts.len(), 9, "{parts:?}");
    assert_eq!(
        parts.iter().filter(|p| p.area.holes.len() == 1).count(),
        4,
        "{parts:?}"
    );
    assert!(parts.iter().all(|p| p.area.holes.len() <= 1));
    let crossed: Vec<&LayerPart> = parts.iter().filter(|p| !p.cut_by.is_empty()).collect();
    assert_eq!(crossed.len(), 1, "the track: {parts:?}");
    assert_eq!(crossed[0].cut_by.len(), 1);
    assert!(near2(
        crossed[0].cut_by[0].outer.bounds()[0],
        [25.0 - 0.15, 8.0 - 0.15]
    ));
    for part in &parts {
        let p = part.probe.expect("a point inside each");
        assert!(part.area.outer.contains(p), "{p:?} {part:?}");
        let removed = part
            .area
            .holes
            .iter()
            .chain(part.cut_by.iter().map(|a| &a.outer));
        for hole in removed {
            assert!(!hole.contains(p), "{p:?} in a hole of {part:?}");
        }
    }
    // Without holes the outlines stay as they are.
    let plain = layer_parts(copper(&board, true), &[]);
    assert!(
        plain
            .iter()
            .all(|p| p.area.holes.is_empty() && p.cut_by.is_empty() && p.probe.is_some())
    );
}

/// An outline wholly inside a hole is drilled away; one beside a hole
/// stays as it is.
#[test]
fn an_outline_inside_a_hole_is_left_out() {
    let hole = Drill {
        center: [0.0, 0.0],
        width: 0.5,
        height: 0.5,
        angle: 0.0,
    };
    let inside = Area::circle([0.05, 0.0], 0.1);
    let beside = Area::circle([1.0, 0.0], 0.5);
    let parts = layer_parts(vec![inside, beside.clone()], &[hole]);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].area, beside);
    assert!(parts[0].cut_by.is_empty());
    let p = parts[0].probe.expect("a point inside");
    assert!(((p[0] - 1.0).powi(2) + p[1].powi(2)).sqrt() < 0.5 - 1e-3);
}

/// A board with zone fills: on the top one whose outline joins two holes
/// to it by cuts of no width (the first hole to the outline, the second
/// to the first, as the file writes a fill with holes) and a triangle
/// without holes; on the bottom a square (mitcad#3009).
const BRIDGED_FILLS: &str = r#"(kicad_pcb (version 20240108)
  (gr_rect (start -5 -5) (end 15 15) (layer "Edge.Cuts"))
  (zone (net 1) (net_name "GND") (layer "F.Cu")
    (polygon (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10)))
    (filled_polygon (layer "F.Cu")
      (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10) (xy 0 5) (xy 4 5) (xy 4 6) (xy 6 6)
           (xy 6 5) (xy 7 5) (xy 7 5.5) (xy 9 5.5) (xy 9 4.5) (xy 7 4.5) (xy 7 5) (xy 6 5)
           (xy 6 4) (xy 4 4) (xy 4 5) (xy 0 5)))
    (filled_polygon (layer "F.Cu") (island)
      (pts (xy 11 11) (xy 14 11) (xy 11 14))))
  (zone (net 1) (net_name "GND") (layer "B.Cu")
    (filled_polygon (layer "B.Cu")
      (pts (xy 0 0) (xy 2 0) (xy 2 2) (xy 0 2)))))"#;

#[test]
fn a_zone_fill_s_holes_joined_by_cuts_come_in_as_holes() {
    let board = parse_board(BRIDGED_FILLS).unwrap();
    let top: Vec<&Area> = board
        .fills
        .iter()
        .filter(|(l, _)| l == "F.Cu")
        .map(|(_, a)| a)
        .collect();
    assert_eq!(top.len(), 2, "{top:?}");
    // The fill with holes: its outline without the cuts (five sides, the
    // left one in two where the cut met it) and its two holes.
    let pour = top.iter().find(|a| !a.holes.is_empty()).unwrap();
    assert_eq!(pour.outer.segs.len(), 5, "{:?}", pour.outer);
    assert!(near(pour.outer.signed_area().abs(), 100.0));
    let mut holes: Vec<f64> = pour.holes.iter().map(|h| h.signed_area().abs()).collect();
    holes.sort_by(f64::total_cmp);
    assert_eq!(pour.holes.len(), 2);
    assert!(near(holes[0], 2.0) && near(holes[1], 4.0), "{holes:?}");
    // No curve of the outline or the holes runs along a cut (the cuts run
    // along y -5, y up; no side of the fill does).
    let along_cut = |s: &Seg| {
        let (a, b) = s.ends().unwrap();
        near(a[1], -5.0) && near(b[1], -5.0)
    };
    for l in std::iter::once(&pour.outer).chain(&pour.holes) {
        assert!(!l.segs.iter().any(along_cut), "{l:?}");
        // Each loop closes: every curve starts where the one before ends.
        let n = l.segs.len();
        for i in 0..n {
            let (_, end) = l.segs[i].ends().unwrap();
            let (start, _) = l.segs[(i + 1) % n].ends().unwrap();
            assert!(near2(end, start), "{l:?}");
        }
    }
    // The holes lie where the file has them (y up).
    let [lo, hi] = pour.holes.iter().map(|h| h.bounds()).fold(
        [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]],
        |[lo, hi], [l, h]| {
            [
                [lo[0].min(l[0]), lo[1].min(l[1])],
                [hi[0].max(h[0]), hi[1].max(h[1])],
            ]
        },
    );
    assert!(
        near2(lo, [4.0, -6.0]) && near2(hi, [9.0, -4.0]),
        "{lo:?} {hi:?}"
    );
    // A fill without holes is one area as written.
    let island = top.iter().find(|a| a.holes.is_empty()).unwrap();
    assert_eq!(island.outer.segs.len(), 3);
    assert!(near(island.outer.signed_area().abs(), 4.5));
    // Each side's copper has its fills.
    assert_eq!(copper(&board, true).len(), 2);
    let bottom = copper(&board, false);
    assert_eq!(bottom.len(), 1);
    assert!(bottom[0].holes.is_empty() && near(bottom[0].outer.signed_area().abs(), 4.0));
}

#[test]
fn an_outline_without_cuts_is_one_area_as_written() {
    let square = Loop::polygon(&[[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]]);
    assert_eq!(
        unbridged_areas(&square.segs),
        vec![Area::new(square.clone())]
    );
    assert!(unbridged_areas(&[]).is_empty());
}

#[test]
fn a_hole_touching_the_outline_at_a_corner_is_a_hole() {
    // The outline comes back to (0, 5) after a triangle inside it: that
    // triangle is a hole of the square, not part of one loop touching
    // itself (mitcad#3009).
    let outline = Loop::polygon(&[
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 5.0],
        [3.0, 6.0],
        [3.0, 4.0],
        [0.0, 5.0],
    ]);
    let areas = unbridged_areas(&outline.segs);
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert_eq!(areas[0].outer.segs.len(), 5);
    assert!(near(areas[0].outer.signed_area().abs(), 100.0));
    assert_eq!(areas[0].holes.len(), 1);
    assert!(near(areas[0].holes[0].signed_area().abs(), 3.0));
}

#[test]
fn a_cut_drawn_back_through_another_cut_s_corner_is_matched_piece_by_piece() {
    // A 10 x 10 fill with two holes (mitcad#3009): the cut out to the
    // first (2 x 2 at x 6..8) is one line from (0, 5) to (6, 5); the way
    // back stops at (3, 5), where the second hole's cut (to a 2 x 1 hole
    // below it) joins it, and goes on to (0, 5). The line out has no
    // corner at (3, 5): both its pieces are cuts all the same.
    let outline = Loop::polygon(&[
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 5.0],
        [6.0, 5.0],
        [6.0, 6.0],
        [8.0, 6.0],
        [8.0, 4.0],
        [6.0, 4.0],
        [6.0, 5.0],
        [3.0, 5.0],
        [3.0, 3.0],
        [4.0, 3.0],
        [4.0, 2.0],
        [2.0, 2.0],
        [2.0, 3.0],
        [3.0, 3.0],
        [3.0, 5.0],
        [0.0, 5.0],
    ]);
    let areas = unbridged_areas(&outline.segs);
    assert_eq!(areas.len(), 1, "{areas:?}");
    let fill = &areas[0];
    // The square's sides, the left one in two where the cut met it.
    assert_eq!(fill.outer.segs.len(), 5, "{:?}", fill.outer);
    assert!(near(fill.outer.signed_area().abs(), 100.0));
    let mut holes: Vec<f64> = fill.holes.iter().map(|h| h.signed_area().abs()).collect();
    holes.sort_by(f64::total_cmp);
    assert_eq!(holes.len(), 2, "{fill:?}");
    assert!(near(holes[0], 2.0) && near(holes[1], 4.0), "{holes:?}");
    // No loop runs along a cut: along y 5 inside the fill, or down x 3
    // between the cut and the second hole.
    let along_cut = |s: &Seg| {
        let (a, b) = s.ends().unwrap();
        (near(a[1], 5.0) && near(b[1], 5.0) && a[0].max(b[0]) > 1e-9)
            || (near(a[0], 3.0) && near(b[0], 3.0) && a[1].min(b[1]) >= 3.0 - 1e-9)
    };
    for l in std::iter::once(&fill.outer).chain(&fill.holes) {
        assert!(!l.segs.iter().any(along_cut), "{l:?}");
    }
}

#[test]
fn a_slanted_cut_whose_corner_lies_a_nanometre_off_is_matched_too() {
    // As above, the cuts slanted: the way back's corner (on the file's
    // grid of whole nanometres) lies some 1 nm off the line out.
    let outline = Loop::polygon(&[
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 5.0],
        [6.0, 7.0],
        [6.0, 8.0],
        [8.0, 8.0],
        [8.0, 6.0],
        [6.0, 6.0],
        [6.0, 7.0],
        [3.0, 6.000001],
        [3.0, 3.0],
        [4.0, 3.0],
        [4.0, 2.0],
        [2.0, 2.0],
        [2.0, 3.0],
        [3.0, 3.0],
        [3.0, 6.000001],
        [0.0, 5.0],
    ]);
    let areas = unbridged_areas(&outline.segs);
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert!(near(areas[0].outer.signed_area().abs(), 100.0));
    let mut holes: Vec<f64> = areas[0]
        .holes
        .iter()
        .map(|h| h.signed_area().abs())
        .collect();
    holes.sort_by(f64::total_cmp);
    assert_eq!(holes.len(), 2, "{areas:?}");
    assert!(near(holes[0], 2.0) && near(holes[1], 4.0), "{holes:?}");
}

/// A single-line font's letter, its strokes drawn out and back: once, as
/// wide as the text's pen, and no area of an outline.
#[test]
fn a_single_line_font_is_drawn_with_the_texts_pen() {
    let stroke = |points: &[P2]| -> Vec<Vec<P2>> {
        let out = points.windows(2).map(|w| vec![w[0], w[1]]);
        let back = points.windows(2).rev().map(|w| vec![w[1], w[0]]);
        out.chain(back).collect()
    };
    let font = TextGlyphs {
        cap_height: 0.7,
        strokes: true,
        glyphs: vec![GlyphOutline {
            advance: 0.5,
            // An L: 0.7 em down and 0.3 along.
            contours: vec![stroke(&[[0.0, 0.7], [0.0, 0.0], [0.3, 0.0]])],
        }],
    };
    let mut t = board_text("L", [1.0, 1.0], HAlign::Left, VAlign::Bottom);
    t.face = Some("Lines".to_owned());
    t.thickness = 0.2;
    let areas = text_areas(&t, &font);
    assert_eq!(areas.len(), 2, "{areas:?}");
    // The em 1.4 heights: 0.98 up and 0.42 along, half the pen round them.
    let [lo, hi] = bounds(&areas);
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    // (Bounds of points along the round ends.)
    assert!(
        (size[0] - 0.62).abs() < 0.01 && (size[1] - 1.18).abs() < 0.01,
        "{size:?}"
    );
    t.knockout = true;
    assert_eq!(knockout(&t, &font).unwrap().letters.len(), 2);
}
