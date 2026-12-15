// SPDX-License-Identifier: MIT
//! A view's automatic centrelines of round faces seen from the side
//! (mitcad#3526, ISO 128): a stepped shaft with a coaxial bore and
//! counterbore draws one long-dash dotted centreline, run on past the part,
//! its pattern fitted to it (starting and ending on a long dash, the gaps
//! and dots between drawn where they are), so that even a short axis shows
//! its gaps and no stroke paints over another's gaps, in the sheet's
//! items, the SVG and the DXF; coincident and partly overlapping spans
//! join, axes on other lines and spans far apart stay apart.

use crate::annotate::{
    CENTER_BEYOND, FITTED_DASH_MIN, automatic_centerline_ends, automatic_centerlines, fitted_chain,
    join_axes,
};
use crate::clip::ViewMap;
use crate::sheet::{Group, Item, Pen, Sheet};
use crate::{P2, dxf, svg};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn length(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// View (55, 0) at sheet (200, 150), 1:2 (the reported sheet's scale).
fn map() -> ViewMap {
    ViewMap::new(0.5, [55.0, 0.0], [200.0, 150.0])
}

/// A stepped shaft seen from the side along view x, its axis at y 0: three
/// steps (0–40, 40–80, 80–110), a bore through it (0–110, the whole
/// length once more) and a counterbore (0–25), and the bore's face split
/// in two by a seam (15–60 and 60–110), each a round face's axis as the
/// view sees it; some of them run backwards.
fn stepped_shaft() -> Vec<(P2, P2)> {
    vec![
        ([0.0, 0.0], [40.0, 0.0]),
        ([80.0, 0.0], [40.0, 0.0]),
        ([80.0, 0.0], [110.0, 0.0]),
        ([0.0, 0.0], [110.0, 0.0]),
        ([25.0, 0.0], [0.0, 0.0]),
        ([15.0, 0.0], [60.0, 0.0]),
        ([60.0, 0.0], [110.0, 0.0]),
    ]
}

/// Every long-dash dotted line of the groups.
fn chain_lines(groups: &[Group]) -> Vec<(P2, P2)> {
    groups
        .iter()
        .flat_map(|g| &g.items)
        .filter_map(|i| match i {
            Item::Line {
                pen: Pen::Chain,
                a,
                b,
            } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// How long two lines run over one another (0 unless they lie on one line
/// and share more than a point).
fn overlap(p: (P2, P2), q: (P2, P2)) -> f64 {
    let d = [p.1[0] - p.0[0], p.1[1] - p.0[1]];
    let length = d[0].hypot(d[1]);
    let d = [d[0] / length, d[1] / length];
    let cross = |v: P2| d[0] * (v[1] - p.0[1]) - d[1] * (v[0] - p.0[0]);
    if cross(q.0).abs() > 1e-6 || cross(q.1).abs() > 1e-6 {
        return 0.0;
    }
    let t = |v: P2| d[0] * (v[0] - p.0[0]) + d[1] * (v[1] - p.0[1]);
    let (q0, q1) = (t(q.0).min(t(q.1)), t(q.0).max(t(q.1)));
    (length.min(q1) - q0.max(0.0)).max(0.0)
}

/// No two strokes of the groups paint over one another.
fn assert_no_overlap(groups: &[Group]) {
    let lines = chain_lines(groups);
    for (i, p) in lines.iter().enumerate() {
        for q in &lines[i + 1..] {
            assert!(
                overlap(*p, *q) < 1e-9,
                "strokes {p:?} and {q:?} paint over one another: {groups:?}"
            );
        }
    }
}

/// The pieces of one fitted chain line in order: long dashes of one length
/// (no longer than the pen's long dash, so each is drawn whole), each two
/// parted by the pen's gap, dot and gap, starting and ending on a long
/// dash. Its long dashes' count and length.
fn assert_fitted(lines: &[(P2, P2)]) -> (usize, f64) {
    let [long, before, dot, after] = [12.0, 1.5, 0.5, 1.5];
    assert_eq!(Pen::Chain.dashes(), &[long, before, dot, after]);
    assert!(lines.len() % 2 == 1, "not dash, dot, …, dash: {lines:?}");
    let dash = length(lines[0].0, lines[0].1);
    for (i, (a, b)) in lines.iter().enumerate() {
        let want = if i % 2 == 0 { dash } else { dot };
        assert!(near(length(*a, *b), want), "piece {i} of {lines:?}");
        if i + 1 < lines.len() {
            let gap = if i % 2 == 0 { before } else { after };
            assert!(
                near(length(*b, lines[i + 1].0), gap),
                "gap after piece {i} of {lines:?}"
            );
        }
    }
    assert!(
        dash <= long + 1e-9,
        "a dash longer than the pen's: {lines:?}"
    );
    if lines.len() > 1 {
        assert!(dash >= FITTED_DASH_MIN - 1e-9, "{lines:?}");
    }
    (lines.len().div_ceil(2), dash)
}

#[test]
fn a_stepped_shaft_with_its_bore_draws_one_chain_line_past_the_part() {
    let map = map();
    let groups = automatic_centerlines(&stepped_shaft(), &map);
    // One centreline, not one per face: every span lies on one axis.
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].class, "center-mark");
    assert_no_overlap(&groups);
    let lines = chain_lines(&groups);
    // 55 mm of axis on the sheet and 2.5 past each end: five long dashes
    // of 9.2 and four dots between.
    let (dashes, dash) = assert_fitted(&lines);
    assert_eq!(dashes, 5, "{lines:?}");
    assert!(near(dash, 9.2), "{lines:?}");
    let (from, to) = (map.at([0.0, 0.0]), map.at([110.0, 0.0]));
    assert!(
        near2(lines[0].0, [from[0] - CENTER_BEYOND, from[1]]),
        "{lines:?}"
    );
    assert!(
        near2(lines[lines.len() - 1].1, [to[0] + CENTER_BEYOND, to[1]]),
        "{lines:?}"
    );
    // What a pick takes as the whole centreline: from its first dash's
    // start to its last dash's end, over its gaps and dots.
    let ends = automatic_centerline_ends(&stepped_shaft(), &map);
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert!(near2(ends[0].0, lines[0].0) && near2(ends[0].1, lines[lines.len() - 1].1));
    // ISO 128's long-dash dotted narrow line.
    assert_eq!(Pen::Chain.width(), 0.18);
}

#[test]
fn a_short_axis_shows_its_gaps_at_every_scale() {
    // The 20 mm axis of the review at 1:1 (25 mm drawn, which from its
    // middle out in the pen's pattern drew two strokes of 12.5 with no
    // gap) and at 1:2: two long dashes and a dot between.
    for (scale, dash) in [(1.0, 10.75), (0.5, 5.75)] {
        let map = ViewMap::new(scale, [0.0, 0.0], [100.0, 100.0]);
        let groups = automatic_centerlines(&[([0.0, 0.0], [0.0, 20.0])], &map);
        let lines = chain_lines(&groups);
        let (count, length) = assert_fitted(&lines);
        assert_eq!(count, 2, "at {scale}: {lines:?}");
        assert!(near(length, dash), "at {scale}: {lines:?}");
        assert!(near2(lines[0].0, [100.0, 100.0 - CENTER_BEYOND]));
        assert!(near2(
            lines[2].1,
            [100.0, 100.0 + 20.0 * scale + CENTER_BEYOND]
        ));
    }
    // Every length from 5 mm to 300 mm: a gap wherever two dashes of the
    // shortest length and a dot fit, every dash drawn whole.
    let mut drawn = 5.0;
    while drawn < 300.0 {
        let mut g = Group::new("center-mark");
        fitted_chain(&mut g, Pen::Chain, [0.0, 0.0], [drawn, 0.0]);
        let lines = chain_lines(std::slice::from_ref(&g));
        let (count, _) = assert_fitted(&lines);
        assert_eq!(count >= 2, drawn >= 2.0 * FITTED_DASH_MIN + 3.5, "{drawn}");
        assert!(near2(lines[lines.len() - 1].1, [drawn, 0.0]), "{drawn}");
        drawn += 0.7;
    }
    // A pen without a dot draws one line.
    let mut g = Group::new("line");
    fitted_chain(&mut g, Pen::Thin, [0.0, 0.0], [30.0, 0.0]);
    assert_eq!(g.items.len(), 1);
}

#[test]
fn the_files_draw_the_one_chain_line_the_sheet_draws() {
    let groups = automatic_centerlines(&stepped_shaft(), &map());
    let pieces = chain_lines(&groups).len();
    assert_eq!(pieces, 9);
    let sheet = Sheet {
        width: 420.0,
        height: 297.0,
        title: "Centerline".to_owned(),
        groups,
        widths: Default::default(),
    };
    // The SVG (and the print): its pieces in the long-dash dotted pen,
    // each no longer than the pen's first dash, so drawn whole.
    let svg = svg::write(&sheet);
    let chained = svg
        .lines()
        .filter(|l| l.starts_with("<line ") && l.contains(r#"stroke-dasharray="12 1.5 0.5 1.5""#))
        .count();
    assert_eq!(chained, pieces, "{svg}");
    // The DXF: the same pieces on the long-dash dotted layer.
    let drawing = dxf::drawing(&sheet);
    let lines: Vec<(P2, P2)> = drawing
        .entities
        .iter()
        .filter(|e| e.layer == Pen::Chain.layer())
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Line { start, end } => Some(([start.x, start.y], [end.x, end.y])),
            _ => None,
        })
        .collect();
    assert_eq!(lines, chain_lines(&sheet.groups));
    assert_eq!(Pen::Chain.line_type(), "CHAIN");
}

#[test]
fn coincident_and_partly_overlapping_spans_join() {
    // One span twice, once backwards: one axis.
    let same = join_axes(&[([0.0, 0.0], [10.0, 0.0]), ([10.0, 0.0], [0.0, 0.0])], 0.0);
    assert_eq!(same.len(), 1, "{same:?}");
    assert!(near2(same[0].0, [0.0, 0.0]) && near2(same[0].1, [10.0, 0.0]));
    // Spans overlapping in part, on a slanted line: from the lowest to the
    // highest, the way the first runs.
    let d = [0.6, 0.8];
    let at = |t: f64| [5.0 + d[0] * t, -3.0 + d[1] * t];
    let joined = join_axes(
        &[
            (at(10.0), at(30.0)),
            (at(20.0), at(45.0)),
            (at(5.0), at(12.0)),
        ],
        0.0,
    );
    assert_eq!(joined.len(), 1, "{joined:?}");
    assert!(near2(joined[0].0, at(5.0)), "{joined:?}");
    assert!(near2(joined[0].1, at(45.0)), "{joined:?}");
    // Spans that touch end to end join too.
    let touching = join_axes(
        &[([0.0, 0.0], [0.0, 10.0]), ([0.0, 10.0], [0.0, 25.0])],
        0.0,
    );
    assert_eq!(touching.len(), 1, "{touching:?}");
    assert!(near2(touching[0].1, [0.0, 25.0]));
}

#[test]
fn axes_on_other_lines_and_spans_far_apart_stay_apart() {
    let map = map();
    // At 1:2 the run-ons (2.5 paper mm each) meet across 10 view mm.
    let axes = [
        // A shaft on y 0 and one parallel to it on y 30.
        ([0.0, 0.0], [40.0, 0.0]),
        ([0.0, 30.0], [40.0, 30.0]),
        // On the shaft's line 20 beyond it: apart.
        ([60.0, 0.0], [80.0, 0.0]),
        // On the parallel line 6 beyond it: its run-ons would meet, joined.
        ([46.0, 30.0], [70.0, 30.0]),
        // Crossing the shaft upright: apart.
        ([20.0, -15.0], [20.0, 15.0]),
    ];
    let joined = join_axes(&axes, 2.0 * CENTER_BEYOND / map.scale);
    assert_eq!(joined.len(), 4, "{joined:?}");
    let has = |a: P2, b: P2| joined.iter().any(|(p, q)| near2(*p, a) && near2(*q, b));
    assert!(has([0.0, 0.0], [40.0, 0.0]), "{joined:?}");
    assert!(has([60.0, 0.0], [80.0, 0.0]), "{joined:?}");
    assert!(has([0.0, 30.0], [70.0, 30.0]), "{joined:?}");
    assert!(has([20.0, -15.0], [20.0, 15.0]), "{joined:?}");
    // Each its own centreline in its own fitted pattern, none painting
    // over another.
    let groups = automatic_centerlines(&axes, &map);
    assert_eq!(groups.len(), 4, "{groups:?}");
    for g in &groups {
        let (count, _) = assert_fitted(&chain_lines(std::slice::from_ref(g)));
        assert!(count >= 2, "{g:?}");
    }
    assert_no_overlap(&groups);
    // A span of no length draws nothing.
    assert!(join_axes(&[([1.0, 1.0], [1.0, 1.0])], 0.0).is_empty());
}
