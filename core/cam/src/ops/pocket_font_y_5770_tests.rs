// SPDX-License-Identifier: MIT
//! Pocket passes round the y of MitCad's default font (mitcad#5770, the
//! follow-up of mitcad#5747): the bundled Droid Sans draws its y as one
//! contour, which reaches Pocket as one island (the font's contour, the
//! sketch's region, the extruded letter's floor edges and the CAM outline
//! are one outline each; `tools/cli/cam-pocket-text-plaque-test.py` follows
//! it on the geometry kernel). Here that one outline, exactly as the font
//! draws it, between the L and the z it stands beside in "Lyz", is
//! pocketed at several text heights with end mills from 1 to 6 mm,
//! stepovers and stock to leave: every toolpath is made (none refused by
//! the check of mitcad#5747), keeps the tool off the y, its arm beside the
//! fork and its curved tail, and clears the middle of the fork where the
//! tool fits; Order by Depth as well.

use super::tests::assert_no_gouge_within;
use super::*;
use crate::toolpath::{Move, move_points};

/// The font's units per em.
const EM_UNITS: f64 = 2048.0;

/// The y of Droid Sans (`third_party/fonts/droid-sans/DroidSans.ttf`,
/// Apache-2.0) as the font file stores it: its one contour's points in font
/// units, `true` on the curve, `false` a quadratic curve's control point
/// (two of them in a row have an on-curve point halfway between them).
const Y: [(f64, f64, bool); 35] = [
    (10.0, 1098.0, true),
    (199.0, 1098.0, true),
    (414.0, 485.0, true),
    (428.0, 445.0, false),
    (457.0, 357.0, false),
    (482.0, 269.0, false),
    (500.0, 187.0, false),
    (504.0, 152.0, true),
    (510.0, 152.0, true),
    (515.0, 177.0, false),
    (537.0, 263.0, false),
    (564.0, 360.0, false),
    (593.0, 454.0, false),
    (604.0, 487.0, true),
    (803.0, 1098.0, true),
    (991.0, 1098.0, true),
    (557.0, -143.0, true),
    (529.0, -224.0, false),
    (464.0, -353.0, false),
    (378.0, -443.0, false),
    (262.0, -492.0, false),
    (182.0, -492.0, true),
    (130.0, -492.0, false),
    (54.0, -481.0, false),
    (27.0, -475.0, true),
    (27.0, -330.0, true),
    (48.0, -335.0, false),
    (112.0, -342.0, false),
    (147.0, -342.0, true),
    (195.0, -342.0, false),
    (265.0, -319.0, false),
    (317.0, -275.0, false),
    (354.0, -211.0, false),
    (369.0, -170.0, true),
    (426.0, -10.0, true),
];

/// The L and the z of the same font: lines only.
pub(super) const L: [[f64; 2]; 6] = [
    [199.0, 0.0],
    [199.0, 1462.0],
    [385.0, 1462.0],
    [385.0, 166.0],
    [958.0, 166.0],
    [958.0, 0.0],
];
pub(super) const Z: [[f64; 2]; 10] = [
    [821.0, 0.0],
    [82.0, 0.0],
    [82.0, 125.0],
    [618.0, 961.0],
    [115.0, 961.0],
    [115.0, 1098.0],
    [803.0, 1098.0],
    [803.0, 952.0],
    [279.0, 137.0],
    [821.0, 137.0],
];

/// The advances of the L and the y (font units).
pub(super) const L_ADVANCE: f64 = 1006.0;
pub(super) const Y_ADVANCE: f64 = 1001.0;

/// How much nearer than the wall the offsets and the links may come: half
/// a micrometre of their own, and the micrometre within which the offsets
/// take the y's finely sampled curves in fewer pieces
/// ([`islands::SIMPLIFY_TOLERANCE`]; a convex curve's chord lies up to that
/// much inside it).
pub(super) const NEAR: f64 = 5e-4 + islands::SIMPLIFY_TOLERANCE;

/// The text's baseline starts here.
const ORIGIN: [f64; 2] = [10.0, 10.0];

/// A point of the font placed: `pen` font units along the baseline, the
/// text `em` mm high.
pub(super) fn placed(p: [f64; 2], pen: f64, em: f64) -> [f64; 2] {
    let s = em / EM_UNITS;
    [ORIGIN[0] + (pen + p[0]) * s, ORIGIN[1] + p[1] * s]
}

/// The y's outline as the CAM reads the extruded letter's floor edges: a
/// line piece by its ends, a quadratic piece (a B-spline of three poles)
/// in 48 even steps of its parameter (`outline::piece_of_curve`).
pub(super) fn y_outline(em: f64) -> Contour {
    glyph_outline(&Y, 48, L_ADVANCE, em)
}

/// A contour of the font (its points as the font file stores them, see
/// [`Y`]) placed `pen` font units along the baseline of text `em` mm high,
/// each quadratic piece in `steps` even steps of its parameter.
pub(super) fn glyph_outline(
    contour: &[(f64, f64, bool)],
    steps: u32,
    pen: f64,
    em: f64,
) -> Contour {
    let first = contour.iter().position(|p| p.2).unwrap();
    let mut seq: Vec<(f64, f64, bool)> = contour[first..]
        .iter()
        .chain(&contour[..first])
        .copied()
        .collect();
    seq.push(seq[0]);
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut at = [seq[0].0, seq[0].1];
    let mut control: Option<[f64; 2]> = None;
    let quad = |a: [f64; 2], b: [f64; 2], c: [f64; 2], out: &mut Vec<[f64; 2]>| {
        for i in 0..steps {
            let t = f64::from(i) / f64::from(steps);
            let u = 1.0 - t;
            out.push([
                u * u * a[0] + 2.0 * u * t * b[0] + t * t * c[0],
                u * u * a[1] + 2.0 * u * t * b[1] + t * t * c[1],
            ]);
        }
    };
    for &(x, y, on) in &seq[1..] {
        let p = [x, y];
        match (on, control) {
            (true, None) => {
                points.push(at);
                at = p;
            }
            (true, Some(c)) => {
                quad(at, c, p, &mut points);
                at = p;
                control = None;
            }
            (false, None) => control = Some(p),
            (false, Some(c)) => {
                let joint = [(c[0] + x) / 2.0, (c[1] + y) / 2.0];
                quad(at, c, joint, &mut points);
                at = joint;
                control = Some(p);
            }
        }
    }
    let placed: Vec<[f64; 2]> = points.iter().map(|&p| placed(p, pen, em)).collect();
    Contour::polygon(&placed)
}

pub(super) fn letter(points: &[[f64; 2]], pen: f64, em: f64) -> Contour {
    let placed: Vec<[f64; 2]> = points.iter().map(|&p| placed(p, pen, em)).collect();
    Contour::polygon(&placed)
}

/// "Lyz" in a recess 4 mm (and the tool's diameter) round the letters.
pub(super) fn plaque(em: f64, diameter: f64) -> (Region, Contour) {
    let s = em / EM_UNITS;
    let margin = 4.0 + diameter;
    let lo = [ORIGIN[0] - margin, ORIGIN[1] - 492.0 * s - margin];
    let hi = [
        ORIGIN[0] + (L_ADVANCE + Y_ADVANCE + 903.0) * s + margin,
        ORIGIN[1] + 1462.0 * s + margin,
    ];
    let y = y_outline(em);
    let region = Region::new(
        Contour::rectangle(lo, hi),
        vec![
            letter(&L, 0.0, em),
            y.clone(),
            letter(&Z, L_ADVANCE + Y_ADVANCE, em),
        ],
    );
    (region, y)
}

pub(super) fn op(region: Region) -> PocketOp {
    PocketOp {
        region,
        stepover: None,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -2.5,
            step_down: 1.25,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        adaptive: None,
        finish: Default::default(),
    }
}

/// The cutting moves' points below the top, lines every 0.05 mm, arcs on
/// the arc.
fn cut_points(p: &Toolpath) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        if let (Some(from), Move::Line { .. } | Move::Arc { .. }) = (at, m) {
            let mut prev = from;
            for q in move_points(from, m, 1e-5) {
                let n = ((q[0] - prev[0]).hypot(q[1] - prev[1]) / 0.05)
                    .ceil()
                    .max(1.0) as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let s = [
                        prev[0] + (q[0] - prev[0]) * t,
                        prev[1] + (q[1] - prev[1]) * t,
                        prev[2] + (q[2] - prev[2]) * t,
                    ];
                    if s[2] < -1e-9 {
                        out.push(s);
                    }
                }
                prev = q;
            }
        }
        at = Some(m.to());
    }
    out
}

/// No cut below the top inside the y or nearer it than `wall`, and the
/// middle of its fork cut down to the bottom (-2.5) when the tool fits
/// there: a center at the bottom within the tool's `radius` of it.
pub(super) fn assert_y_kept(
    y: &Contour,
    em: f64,
    radius: f64,
    wall: f64,
    p: &Toolpath,
    what: &str,
) {
    let (lo, hi) = y.bounds().unwrap();
    let outline = path::RegionIndex::of(&Region::new(y.clone(), vec![]));
    let points = cut_points(p);
    assert!(!points.is_empty(), "{what}: nothing cut");
    for q in &points {
        let xy = [q[0], q[1]];
        if xy[0] < lo[0] - wall
            || xy[1] < lo[1] - wall
            || xy[0] > hi[0] + wall
            || xy[1] > hi[1] + wall
        {
            continue;
        }
        assert!(!outline.inside(xy), "{what}: a cut through the y at {q:?}");
        let d = outline.distance(xy);
        assert!(d >= wall - NEAR, "{what}: a cut {d} mm from the y at {q:?}");
    }
    // The fork's middle, 98 font units below the top of the y: 538 units
    // wide there.
    let fork = placed([502.0, 1000.0], L_ADVANCE, em);
    if y.distance_to(fork) >= wall + 0.05 {
        let reached = points.iter().any(|q| {
            (q[2] + 2.5).abs() < 1e-9 && (q[0] - fork[0]).hypot(q[1] - fork[1]) <= radius + 0.05
        });
        assert!(
            reached,
            "{what}: the middle of the fork at {fork:?} is not cut"
        );
    }
}

/// The y of the default font is one island to the offsets, and every
/// Pocket round it is made and keeps clear of it: text 8 to 20 mm high,
/// end mills of 1, 2, 1/8 inch and 6 mm, the default stepover with no
/// stock to leave and 40 % of the diameter with 0.2 mm.
#[test]
fn pockets_round_the_default_fonts_y_keep_its_arm_and_tail() {
    let mut refusals: Vec<String> = Vec::new();
    for em in [8.0, 12.0, 16.0, 20.0] {
        for diameter in [1.0, 2.0, 3.175, 6.0] {
            for (stepover, stock) in [(None, 0.0), (Some(0.4 * diameter), 0.2)] {
                let what = format!("{em} mm text, {diameter} mm tool, {stepover:?}, {stock}");
                let (region, y) = plaque(em, diameter);
                let shape = region_shape(&region);
                assert_eq!(shape.cw_plines.len(), 3, "{what}: the islands as offset");
                let tool = Tool::flat_end_mill(1, diameter);
                let mut o = op(region);
                o.stepover = stepover;
                o.stock_to_leave = stock;
                let wall = tool.radius() + stock;
                let p = match pocket(&o, &tool) {
                    Ok(p) => p,
                    Err(e) => {
                        refusals.push(refusal(&what, &o, &tool, &e, refusals.is_empty()));
                        continue;
                    }
                };
                if diameter <= 2.0 && em >= 16.0 && stepover.is_none() {
                    assert_no_gouge_within(&o.region, wall, &p, 0.0, NEAR);
                }
                assert_y_kept(&y, em, tool.radius(), wall, &p, &what);
            }
        }
    }
    assert!(
        refusals.is_empty(),
        "{} of 32 pockets round the y refused:\n{}",
        refusals.len(),
        refusals.join("\n")
    );
}

/// A refused pocket in words: what it was, the refusal and, for the
/// first one (`report`), what the offsets made of its region
/// (`offsets_detail`; outline 0 the outer one, then L, y, z).
fn refusal(what: &str, o: &PocketOp, tool: &Tool, e: &CamError, report: bool) -> String {
    let mut out = format!("{what}: {} at {:?}", e.message, e.at);
    if report {
        let wall = tool.radius() + o.stock_to_leave;
        let detail = offsets_detail::offsets_detail(&o.region, wall, o.stepover_for(tool), e.at);
        for line in detail.lines() {
            out.push_str("\n  ");
            out.push_str(line);
        }
    }
    out
}

/// Order by Depth of the same pockets: made and clear of the y.
#[test]
fn order_by_depth_round_the_default_fonts_y_keeps_it() {
    let mut refusals: Vec<String> = Vec::new();
    for (em, diameter) in [(12.0, 1.0), (16.0, 2.0), (20.0, 3.175)] {
        let what = format!("{em} mm text, {diameter} mm tool by depth");
        let (region, y) = plaque(em, diameter);
        let tool = Tool::flat_end_mill(1, diameter);
        let o = op(region);
        match pockets_by_depth(std::slice::from_ref(&o), &tool) {
            Ok(p) => assert_y_kept(&y, em, tool.radius(), tool.radius(), &p, &what),
            Err(e) => refusals.push(refusal(&what, &o, &tool, &e, refusals.is_empty())),
        }
    }
    assert!(
        refusals.is_empty(),
        "{} of 3 pockets by depth round the y refused:\n{}",
        refusals.len(),
        refusals.join("\n")
    );
}

/// The offsets take the y's finely sampled curves in fewer pieces, every
/// point of the y within a micrometre of them; a rectangle, a circle of
/// arcs and a polygon whose corners stand out more than that are taken as
/// they are.
#[test]
fn the_offsets_take_finely_sampled_curves_in_fewer_pieces_within_a_micrometre() {
    use cavalier_contours::polyline::PlineSource;
    for em in [8.0, 16.0] {
        let y = y_outline(em);
        let given = y.to_pline();
        let taken = islands::simplified(&given);
        assert!(
            taken.vertex_count() * 3 < given.vertex_count(),
            "{em} mm: {} points of {}",
            taken.vertex_count(),
            given.vertex_count()
        );
        let as_taken = Contour::from_pline(&taken);
        for v in &y.vertices {
            let d = as_taken.distance_to(v.pos());
            assert!(
                d <= islands::SIMPLIFY_TOLERANCE + 1e-12,
                "{em} mm: the y's point {:?} is {d} mm from the outline taken",
                v.pos()
            );
        }
        assert!((taken.area() - given.area()).abs() < 1e-3 * given.area().abs());
    }
    let n = 360;
    let polygon: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
            [10.0 * a.cos(), 10.0 * a.sin()]
        })
        .collect();
    for c in [
        Contour::rectangle([0.0, 0.0], [20.0, 10.0]),
        Contour::circle([5.0, 5.0], 3.0),
        Contour::polygon(&polygon),
    ] {
        let p = c.to_pline();
        let taken = islands::simplified(&p);
        assert_eq!(Contour::from_pline(&taken), c);
    }
}

/// The y's own ring at the distances where the upper curve of its tail
/// bends about as sharply as the ring is far from it (its tightest
/// radius, 168 font units, is 0.66 mm at 8 mm text, 0.98 mm at 12 mm and
/// 1.64 mm at 20 mm): one loop round the whole y, every point of it the
/// ring's distance from the y; the bundle check of mitcad#5770 found the
/// offsets' own step lost this ring at the first three of them.
#[test]
fn the_ys_own_ring_is_kept_where_its_tail_bends_as_sharply_as_the_ring_is_far() {
    use cavalier_contours::polyline::PlineSource;
    use cavalier_contours::shape_algorithms::ShapeOffsetOptions;
    let options = ShapeOffsetOptions::default();
    for (em, d) in [(8.0, 0.7), (12.0, 1.0), (20.0, 1.8), (20.0, 1.7)] {
        let y = y_outline(em);
        let (lo, hi) = y.bounds().unwrap();
        let outer = Contour::rectangle([lo[0] - 10.0, lo[1] - 10.0], [hi[0] + 10.0, hi[1] + 10.0]);
        let shape = region_shape(&Region::new(outer, vec![y.clone()]));
        assert_eq!(shape.cw_plines.len(), 1, "{em} mm: the y as offset");
        let (loops, how) = islands::own_offset_steps(&shape.cw_plines[0], d, &options);
        assert_eq!(
            loops.len(),
            1,
            "{em} mm text, {d} mm: {} loops round the y (areas {:?}); its raw offset has {} \
             folded pieces, {} crossings, {} stretches, {} kept, {} dead ends, {} loops, {} folds",
            loops.len(),
            loops.iter().map(|l| l.area()).collect::<Vec<_>>(),
            how.folded,
            how.cuts,
            how.stretches,
            how.kept,
            how.dead_ends,
            how.loops,
            how.folds
        );
        assert!(
            loops[0].area().abs() > y.to_pline().area().abs(),
            "{em} mm text, {d} mm: the loop does not go round the y"
        );
        for q in offsets_detail::samples(&Contour::from_pline(&loops[0])) {
            let e = y.distance_to(q);
            assert!(
                (e - d).abs() <= 1e-3 + islands::SIMPLIFY_TOLERANCE,
                "{em} mm text, {d} mm: the ring is {e} mm from the y at {q:?}"
            );
        }
        // The region's offset keeps it: an island ring round the y.
        let ring = islands::region_offset(&shape, d);
        assert_eq!(
            ring.cw_plines.len(),
            1,
            "{em} mm text, {d} mm: the region's offset"
        );
    }
}

/// The ring's stretches joined into one loop although, where they meet, a
/// fold's own stretches come first along the raw offset: one that ends
/// where nothing goes on (the bundle check of mitcad#5770 found the join
/// lost the y's whole ring to such a dead end) and one that makes a loop
/// of its own too small for a tool.
#[test]
fn the_rings_stretches_are_joined_past_a_folds_own_stretches() {
    use cavalier_contours::polyline::{PlineSource, PlineSourceMut, Polyline};
    use cavalier_contours::shape_algorithms::ShapeOffsetOptions;
    let open = |points: &[[f64; 2]]| {
        let mut p = Polyline::new();
        for q in points {
            p.add(q[0], q[1], 0.0);
        }
        p
    };
    let stretches = [
        open(&[[0.0, 0.0], [1.0, 0.0]]),
        // A fold's stretch that ends where no stretch goes on.
        open(&[[1.0, 0.0], [1.0, 0.5]]),
        open(&[[1.0, 0.0], [1.0, 1.0]]),
        // A fold's own small loop.
        open(&[[1.0, 1.0], [1.001, 1.0], [1.001, 1.001], [1.0, 1.0]]),
        open(&[[1.0, 1.0], [0.0, 0.0]]),
    ];
    let mut how = islands::OwnOffsetSteps::default();
    let loops = islands::joined_loops(&stretches, &ShapeOffsetOptions::default(), &mut how);
    assert_eq!(loops.len(), 1, "{how:?}");
    assert!((loops[0].area() - 0.5).abs() < 1e-9, "{}", loops[0].area());
    assert_eq!(loops[0].vertex_count(), 3);
    assert!(loops[0].is_closed());
    assert_eq!((how.dead_ends, how.loops, how.folds), (1, 1, 1), "{how:?}");
}

/// Two pieces a few micrometres long that cross at a small angle, as the
/// raw offset's pieces beside a fold do: the offsets' own intersection
/// takes them as parallel (its cross products stay under its absolute
/// tolerance) and so either as apart or, as here, as lying on one line and
/// overlapping, never as the one crossing; the ring step's
/// [`islands::crossings`] finds where they cross.
#[test]
fn pieces_a_few_micrometres_long_are_found_crossing() {
    use cavalier_contours::polyline::{PlineSegIntr, PlineVertex, pline_seg_intr};
    let v = |x: f64, y: f64| PlineVertex::new(x, y, 0.0);
    let (a1, a2) = (v(0.0, 0.0), v(0.008, 0.0));
    let (b1, b2) = (v(0.004, -0.0001), v(0.0045, 0.0001));
    let library = pline_seg_intr(a1, a2, b1, b2, 1e-5);
    assert!(
        matches!(
            library,
            PlineSegIntr::NoIntersect | PlineSegIntr::OverlappingLines { .. }
        ),
        "{library:?}"
    );
    let found = islands::crossings(a1, a2, b1, b2, 1e-5);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        (found[0].x - 0.00425).abs() < 1e-12 && found[0].y.abs() < 1e-12,
        "{found:?}"
    );
    // Two pieces of 3 um side by side, a micrometre apart: the offsets'
    // own intersection takes them as overlapping, they do not cross.
    let (c1, c2) = (v(0.0, 0.0), v(0.003, 0.0));
    let (e1, e2) = (v(0.001, 0.001), v(0.004, 0.001));
    assert!(!matches!(
        pline_seg_intr(c1, c2, e1, e2, 1e-5),
        PlineSegIntr::NoIntersect
    ));
    assert!(islands::crossings(c1, c2, e1, e2, 1e-5).is_empty());
    // Pieces that do not cross give none.
    assert!(islands::crossings(a1, a2, v(0.004, 0.0001), v(0.0045, 0.0002), 1e-5).is_empty());
    assert!(islands::crossings(a1, a2, v(0.009, -0.0001), v(0.0095, 0.0001), 1e-5).is_empty());
}

/// The counter of the default font's o (its inner contour, font units, as
/// [`Y`]).
pub(super) const O_COUNTER: [(f64, f64, bool); 12] = [
    (301.0, 551.0, true),
    (301.0, 342.0, false),
    (438.0, 131.0, false),
    (592.0, 131.0, true),
    (746.0, 131.0, false),
    (881.0, 342.0, false),
    (881.0, 551.0, true),
    (881.0, 760.0, false),
    (744.0, 967.0, false),
    (590.0, 967.0, true),
    (436.0, 967.0, false),
    (301.0, 760.0, false),
];

/// The counter of the o at 16 mm text, the room of a 3 mm end mill (its
/// ring 1.5 mm from it, where the counter's curves bend with radii from
/// 1.9 mm): the pieces the offsets take its curves in are of uneven
/// length, so its raw offset folds back by a micrometre or so beside the
/// shorter ones, and the offset's pieces there are a few micrometres long.
/// Pocket on a letter plaque found the tool did not fit (the bundle check
/// of mitcad#5770): the fold's crossing was not found and the ring was
/// left out. The counter sampled in 48 and in 150 steps per curve: one
/// ring, the ring's distance from the counter all round.
#[test]
fn the_os_counter_keeps_its_ring_where_the_offsets_pieces_are_micrometres_long() {
    use cavalier_contours::polyline::PlineSource;
    use cavalier_contours::shape_algorithms::ShapeOffsetOptions;
    let options = ShapeOffsetOptions::default();
    let d = 1.5;
    for steps in [48, 150, 400] {
        let counter = glyph_outline(&O_COUNTER, steps, 0.0, 16.0);
        let shape = region_shape(&Region::new(counter.clone(), Vec::new()));
        assert_eq!(shape.ccw_plines.len(), 1, "{steps} steps: the counter");
        let (loops, how) = islands::own_offset_steps(&shape.ccw_plines[0], d, &options);
        assert_eq!(
            loops.len(),
            1,
            "{steps} steps: {} loops in the counter (areas {:?}); {how:?}",
            loops.len(),
            loops.iter().map(|l| l.area()).collect::<Vec<_>>()
        );
        assert!(loops[0].area() > 0.0, "{steps} steps: {}", loops[0].area());
        for q in offsets_detail::samples(&Contour::from_pline(&loops[0])) {
            let e = counter.distance_to(q);
            assert!(
                (e - d).abs() <= 1e-3 + islands::SIMPLIFY_TOLERANCE,
                "{steps} steps: the ring is {e} mm from the counter at {q:?}; {how:?}"
            );
        }
        let ring = islands::region_offset(&shape, d);
        assert_eq!(
            ring.ccw_plines.len(),
            1,
            "{steps} steps: the region's offset"
        );
    }
}
