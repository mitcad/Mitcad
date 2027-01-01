// SPDX-License-Identifier: MIT
//! Texture (GitHub #2036): one stroke's cut in the stock simulation, the
//! layout of the reporter's example, walls, curves, surfaces and air.

use super::*;
use crate::machine::Bounds;
use crate::spindle::SpindleModel;
use crate::stock::Cutter;
use crate::toolpath::Move;

fn tool(shape: ToolShape) -> Tool {
    let mut t = Tool::flat_end_mill(1, 6.0);
    t.shape = shape;
    t
}

fn ball() -> Tool {
    tool(ToolShape::BallEndMill)
}

/// The reporter's example.
fn example(area: Region) -> TextureOp {
    TextureOp {
        areas: vec![area],
        curves: Vec::new(),
        top: 0.0,
        depth: [DEFAULT_MIN_DEPTH, DEFAULT_MAX_DEPTH],
        length: [DEFAULT_MIN_LENGTH, DEFAULT_MAX_LENGTH],
        max_overlap: DEFAULT_MAX_OVERLAP,
        variation: DEFAULT_VARIATION,
        stepover: 2.4,
        angle: 0.0,
        boundary_offset: 0.0,
        seed: DEFAULT_SEED,
        step_down: 3.0,
        stock_bottom: -20.0,
        edge_walls: 0.0,
        heights: Heights {
            clearance: 15.0,
            retract: 5.0,
            feed: Some(1.5),
        },
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1500.0,
            plunge_feed: 500.0,
            ramp_feed: None,
        },
        tolerance: DEFAULT_TOLERANCE,
    }
}

fn square(size: f64) -> Region {
    Region::new(Contour::rectangle([0.0, 0.0], [size, size]), Vec::new())
}

fn line(points: &[[f64; 2]]) -> Contour {
    use crate::geom::Vertex;
    Contour::open(points.iter().map(|p| Vertex::line(p[0], p[1])).collect())
}

fn made(op: &TextureOp) -> Textured {
    texture(op, &TextureSite::default(), &ball()).unwrap()
}

/// The cutting lines from the surface down: `(from, to, feed)`.
fn cuts(path: &Toolpath, top: f64) -> Vec<(P3, P3, f64)> {
    let mut at: Option<P3> = None;
    let mut out = Vec::new();
    for m in &path.moves {
        if let (Some(from), Move::Line { to, feed }) = (at, m)
            && from[2] <= top + 1e-9
        {
            out.push((from, *to, *feed));
        }
        at = Some(m.to());
    }
    out
}

/// A block's triangles, its foot left out.
fn block(lo: P3, hi: P3) -> TriMesh {
    let c =
        |x: usize, y: usize, z: usize| [[lo[0], hi[0]][x], [lo[1], hi[1]][y], [lo[2], hi[2]][z]];
    let mut mesh = TriMesh::default();
    for q in [
        [c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1)],
        [c(0, 0, 0), c(1, 0, 0), c(1, 0, 1), c(0, 0, 1)],
        [c(1, 0, 0), c(1, 1, 0), c(1, 1, 1), c(1, 0, 1)],
        [c(1, 1, 0), c(0, 1, 0), c(0, 1, 1), c(1, 1, 1)],
        [c(0, 1, 0), c(0, 0, 0), c(0, 0, 1), c(0, 1, 1)],
    ] {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(q);
        mesh.triangles
            .extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
    }
    mesh
}

fn triangles(mesh: &TriMesh) -> Vec<[P3; 3]> {
    mesh.triangles
        .iter()
        .map(|t| t.map(|i| mesh.vertices[i as usize]))
        .collect()
}

/// One stroke cut in the stock simulation is as wide and as long as the
/// report's table says for a 6 mm ball, and as wide as the cone of a V-bit
/// with a flat tip; its steep way down keeps to the plunge feed.
#[test]
fn a_stroke_cuts_the_width_and_length_of_the_table() {
    let v = tool(ToolShape::VBit {
        angle: 60.0,
        tip_diameter: 0.4,
    });
    let cone = 2.0 * 1.5 * 30.0_f64.to_radians().tan() + 0.4;
    for (tool, len, depth, width, long) in [
        (ball(), 10.0, 0.5, 3.32, Some(10.58)),
        (ball(), 10.0, 1.5, 5.20, Some(11.66)),
        (ball(), 20.0, 1.0, 4.47, Some(20.59)),
        (ball(), 30.0, 1.5, 5.20, Some(30.59)),
        (v, 20.0, 1.5, cone, None),
    ] {
        let mut op = example(Region::default());
        op.areas.clear();
        op.curves = vec![line(&[[0.0, 0.0], [len, 0.0]])];
        op.depth = [depth; 2];
        op.length = [len; 2];
        let out = texture(&op, &TextureSite::default(), &tool).unwrap();
        let step = 0.05;
        let mut stock = HeightMap::of_box(
            &Bounds {
                min: [-2.0, -4.0, -5.0],
                max: [len + 2.0, 4.0, 0.0],
            },
            step,
            4_000_000,
        );
        let cutter = Cutter::of(&tool);
        for (from, to, feed) in cuts(&out.toolpath, 0.0) {
            let down = from[2] - to[2];
            let way = dist2([from[0], from[1]], [to[0], to[1]]).hypot(down);
            assert!(feed * down / way <= 500.0 + 1e-9, "{len} {depth}: {feed}");
            stock.cut_line(&cutter, from, to);
        }
        assert!((stock.lowest() + depth).abs() < 1e-6, "{len} {depth}");
        let g = stock.grid;
        let lowered = |i: usize, j: usize| stock.at(i, j) < -1e-6;
        let (i, j) = g.nearest(len / 2.0, 0.0).unwrap();
        let across = (0..g.ny).filter(|&j| lowered(i, j)).count() as f64 * g.step[1];
        assert!((across - width).abs() <= 3.0 * step, "{across} not {width}");
        if let Some(long) = long {
            let along = (0..g.nx).filter(|&i| lowered(i, j)).count() as f64 * g.step[0];
            assert!((along - long).abs() <= 3.0 * step, "{along} not {long}");
        }
    }
}

/// The reporter's example on 300 x 300 mm: the numbers are the generator's
/// as it is specified, the same input gives the same moves and another seed
/// others; full strokes keep to both ranges and none goes below the deepest;
/// at 0.01 mm it stays some 30,000 lines with short ways between them.
#[test]
fn the_example_repeats_and_keeps_to_its_ranges() {
    let mut draw = Draw::of(1, 0, 0);
    let drawn: Vec<u32> = (0..4)
        .map(|_| (draw.unit() * f64::from(u32::MAX)).round() as u32)
        .collect();
    assert_eq!(drawn, [25014016, 3655631911, 700256475, 210829479]);

    let op = example(square(300.0));
    let out = made(&op);
    assert_eq!(out, made(&op));
    let mut other = op.clone();
    other.seed = 2;
    assert_ne!(out.toolpath, made(&other).toolpath);

    let full = out.strokes.iter().filter(|s| s.full).count();
    assert!(full * 10 > out.strokes.len() * 7, "{full}");
    for s in &out.strokes {
        assert!(s.length <= 30.0 && s.depth <= 1.5, "{s:?}");
        assert!(!s.full || (s.length >= 10.0 && s.depth >= 0.5), "{s:?}");
        assert!(s.from[2] == 0.0 && s.to[2] == 0.0, "{s:?}");
    }
    let lines = cuts(&out.toolpath, 0.0);
    assert!(lines.iter().all(|(_, to, _)| to[2] >= -1.5));
    let count = out.strokes.len();
    assert!((2_400..3_200).contains(&count), "{count}");
    assert!(lines.len() < 13 * count, "{} lines", lines.len());
    // Between strokes at the Feed Height, never up to the clearance height.
    let high = |m: &&Move| m.to()[2] > 1.5;
    assert_eq!(out.toolpath.moves.iter().filter(high).count(), 2);
}

/// Equal limits and no Variation: full strokes all alike and evenly spaced
/// along each row, at an angle too.
#[test]
fn equal_limits_give_an_even_pattern() {
    let mut op = example(square(100.0));
    op.depth = [1.0; 2];
    op.length = [12.0; 2];
    op.variation = 0.0;
    op.angle = 30.0;
    let out = made(&op);
    let mut pairs = 0;
    for w in out.strokes.windows(2) {
        assert!(!w[0].full || (w[0].length == 12.0 && w[0].depth == 1.0));
        let on = |p: P3, q: P3| dist2([p[0], p[1]], [q[0], q[1]]);
        // (Two of one row, not of the next.)
        if w[0].full && w[1].full && on(w[0].from, w[1].to) < 20.0 {
            assert!((on(w[0].from, w[1].from) - 6.0).abs() < 1e-5, "{w:?}");
            pairs += 1;
        }
    }
    assert!(pairs > 100, "{pairs}");
}

/// In a concave area with an island, with and without an offset, what is cut
/// (its ends too) stays that far inside every outline, a stroke that does not
/// fit is a smaller one of the same entry angle, and no rapid cuts.
#[test]
fn the_edge_of_the_cut_stays_inside_the_area() {
    let mut l = line(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 25.0],
        [25.0, 25.0],
        [25.0, 60.0],
        [0.0, 60.0],
    ]);
    l.closed = true;
    let area = Region::new(l, vec![Contour::circle([12.0, 12.0], 4.0)]);
    for (offset, angle) in [(0.0, 0.0), (1.0, 37.0)] {
        let mut op = example(area.clone());
        op.boundary_offset = offset;
        op.angle = angle;
        let out = made(&op);
        assert!(out.strokes.iter().any(|s| !s.full) && out.strokes.iter().any(|s| s.full));
        for (from, to, _) in cuts(&out.toolpath, 0.0) {
            for k in 0..=8 {
                let t = f64::from(k) / 8.0;
                let p: P3 = std::array::from_fn(|n| from[n] + (to[n] - from[n]) * t);
                let half = End::Ball { r: 3.0 }.half_width(-p[2]);
                let edge = crate::ops::path::region_distance(&area, [p[0], p[1]]);
                assert!(edge >= half + offset - 0.005, "{p:?}: {edge} < {half}");
                assert!(crate::ops::path::inside_region(&area, [p[0], p[1]]));
            }
        }
        let mut at: Option<P3> = None;
        for m in &out.toolpath.moves {
            let to = m.to();
            if let (Some(from), Move::Rapid { .. }) = (at, m) {
                let straight_up = from[0] == to[0] && from[1] == to[1] && to[2] > from[2];
                assert!(straight_up || from[2].min(to[2]) >= 1.5, "{from:?} {to:?}");
            }
            at = Some(to);
        }
    }
}

/// A boss 8 mm high inside the area that nobody excluded: the whole ball
/// keeps off its walls, and the ways cross it at the clearance height. One
/// that stands over that is reported and not driven into.
#[test]
fn raised_walls_and_blocked_ways_are_kept_clear_of() {
    let op = example(square(60.0));
    let boss = block([20.0, 20.0, -5.0], [40.0, 40.0, 8.0]);
    let walls = raised(&boss, 0.0).unwrap().unwrap();
    let ways = HopCheck::new(triangles(&boss), &SpindleModel::default(), &ball());
    let site = TextureSite {
        walls: Some(&walls),
        ways: Some(&ways),
        ..Default::default()
    };
    let out = texture(&op, &site, &ball()).unwrap();
    let off = |p: P3| {
        let d = |v: f64| (20.0 - v).max(v - 40.0).max(0.0);
        d(p[0]).hypot(d(p[1]))
    };
    for (_, to, _) in cuts(&out.toolpath, 0.0) {
        assert!(off(to) >= 3.0 - 1e-3, "{to:?}");
    }
    let over = |m: &&Move| off(m.to()) < 3.0;
    assert_eq!(out.toolpath.moves.iter().filter(over).count(), 0);
    assert!(
        out.toolpath
            .moves
            .iter()
            .filter(|m| m.to()[2] == 15.0)
            .count()
            > 4
    );

    let tall = block([20.0, -5.0, -5.0], [40.0, 65.0, 30.0]);
    let walls = raised(&tall, 0.0).unwrap().unwrap();
    let ways = HopCheck::new(triangles(&tall), &SpindleModel::default(), &ball());
    let site = TextureSite {
        walls: Some(&walls),
        ways: Some(&ways),
        ..Default::default()
    };
    let refused = texture(&op, &site, &ball()).unwrap_err();
    assert_eq!(refused.message, NO_WAY);
    assert!(refused.at.is_some());
}

/// A thin pin or fixture, or an island as small, on a row and beside rows of
/// strokes of 100 and 200 mm, level and on a surface: the whole tool keeps off
/// the pin and the cut off the island all along the path, and long strokes
/// stay beside them. A picked curve is not let past a corner that it would
/// touch by some hundredths, and is past one it clears.
#[test]
fn long_strokes_keep_off_thin_things_all_along() {
    let plate = Surface::new(&block([-10.0, -10.0, -20.0], [410.0, 30.0, 0.0])).unwrap();
    // The strokes' length, the thing's width, and where it stands: under the
    // middle of a stroke, where places by the stroke's length are far apart.
    for (length, wide, x) in [
        (100.0, 1.0, 172.0),
        (200.0, 4.0, 132.0),
        (200.0, 4.0, 180.0),
    ] {
        let (lo, hi) = (
            [x - wide / 2.0, 10.0 - wide / 2.0],
            [x + wide / 2.0, 10.0 + wide / 2.0],
        );
        let off = |p: P3| {
            let d = |k: usize| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0);
            d(0).hypot(d(1))
        };
        let pin = block([lo[0], lo[1], -5.0], [hi[0], hi[1], 8.0]);
        let raised = raised(&pin, 0.0).unwrap().unwrap();
        let fixture = Surface::new(&pin).unwrap();
        for k in 0..4 {
            let (island, follow) = (k >= 2, k % 2 == 1);
            let outer = Contour::rectangle([0.0, 0.0], [400.0, 20.0]);
            let mut area = Region::new(outer, Vec::new());
            if island {
                area.islands.push(Contour::rectangle(lo, hi));
            }
            let mut op = example(area);
            (op.depth, op.length) = ([1.5; 2], [length; 2]);
            (op.max_overlap, op.stepover) = (0.0, 4.0);
            let walls = if follow { &fixture } else { &raised };
            let site = TextureSite {
                surface: follow.then_some(&plate),
                walls: (!island).then_some(walls),
                ..Default::default()
            };
            let out = texture(&op, &site, &ball()).unwrap();
            let case = format!("{length} {x} {island} {follow}");
            assert!(out.strokes.iter().any(|s| s.full), "{case}");
            for (from, to, _) in cuts(&out.toolpath, 0.0) {
                let n = (dist2([from[0], from[1]], [to[0], to[1]]) / 0.1).ceil() as u32;
                for k in 0..=n {
                    let t = f64::from(k) / f64::from(n.max(1));
                    let p: P3 = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
                    let need = if island {
                        End::Ball { r: 3.0 }.half_width(-p[2])
                    } else {
                        3.0
                    };
                    assert!(off(p) >= need - 1e-3, "{case}: {p:?} {}", off(p));
                }
            }
        }
    }

    let mut op = example(Region::default());
    op.areas.clear();
    op.length = [20.0; 2];
    op.curves = vec![line(&[[0.0, 0.0], [100.0, 0.0]])];
    for (beside, clears) in [(2.98, false), (3.01, true)] {
        let pin = block([50.45, beside, -5.0], [50.55, beside + 1.0, 8.0]);
        let walls = raised(&pin, 0.0).unwrap();
        let site = TextureSite {
            walls: walls.as_ref(),
            ..Default::default()
        };
        assert_eq!(texture(&op, &site, &ball()).is_ok(), clears, "{beside}");
    }
}

/// Picked curves as flutes: a long one goes in and out along the halves of
/// a scoop and on at its depth between them, a short one is a smaller scoop
/// of the same entry angle, a closed one is at its depth all round.
#[test]
fn a_curve_is_entered_and_left_along_itself() {
    let mut op = example(Region::default());
    op.areas.clear();
    op.depth = [1.0; 2];
    op.length = [20.0; 2];
    op.curves = vec![
        line(&[[0.0, 0.0], [30.0, 0.0], [30.0, 40.0]]),
        line(&[[0.0, 50.0], [10.0, 50.0]]),
    ];
    let out = made(&op);
    let scoop = Scoop::new(20.0, 1.0);
    let long = |p: P3| if p[0] < 30.0 { p[0] } else { 30.0 + p[1] };
    for (from, to, _) in cuts(&out.toolpath, 0.0) {
        for p in [from, to] {
            if p[1] < 49.0 {
                let s = long(p).min(70.0 - long(p)).min(10.0);
                assert!((p[2] + scoop.below(s)).abs() < 1e-5, "{p:?}");
            } else {
                assert!(p[2] >= -0.5 - 1e-6, "{p:?}");
            }
        }
    }
    assert_eq!(out.strokes.iter().filter(|s| s.full).count(), 1);
    assert!(
        out.strokes
            .iter()
            .any(|s| s.length == 10.0 && s.depth == 0.5)
    );

    op.curves = vec![Contour::circle([0.0, 0.0], 15.0)];
    let out = made(&op);
    let mut deep = [false; 72];
    for (from, to, _) in cuts(&out.toolpath, 0.0) {
        if from[2] == -1.0 && to[2] == -1.0 {
            for k in 0..=20 {
                let t = f64::from(k) / 20.0;
                let p = [0, 1].map(|n| from[n] + (to[n] - from[n]) * t);
                let turn = p[1].atan2(p[0]).to_degrees().rem_euclid(360.0);
                deep[(turn / 5.0) as usize % 72] = true;
            }
        }
    }
    assert!(deep.iter().all(|d| *d));
}

/// On a surface that slopes and bends down, a stroke lies under the height
/// the ball rests at by its own depth, and none is laid on the steep part.
#[test]
fn strokes_follow_a_surface() {
    // A slope of 20 degrees, then a wall of 70.
    let rise = |deg: f64| deg.to_radians().tan();
    let quad = |a: [f64; 2], b: [f64; 2]| {
        let p = [
            [a[0], -30.0, a[1]],
            [b[0], -30.0, b[1]],
            [b[0], 30.0, b[1]],
            [a[0], 30.0, a[1]],
        ];
        [[p[0], p[1], p[2]], [p[0], p[2], p[3]]]
    };
    let foot = -40.0 * rise(20.0);
    let mesh = crate::ops::surface::tests::mesh_of(
        &[
            quad([0.0, 0.0], [40.0, foot]),
            quad([40.0, foot], [45.0, foot - 5.0 * rise(70.0)]),
        ]
        .concat(),
    );
    let surface = Surface::new(&mesh).unwrap();
    let site = TextureSite {
        surface: Some(&surface),
        ..Default::default()
    };
    let mut op = example(Region::new(
        Contour::rectangle([0.0, -20.0], [45.0, 20.0]),
        Vec::new(),
    ));
    op.stock_bottom = -60.0;
    let out = texture(&op, &site, &ball()).unwrap();
    assert!(out.strokes.iter().any(|s| s.full));
    let cutter = SurfaceCutter::ball(3.0);
    let mut deepest = 0.0_f64;
    for s in &out.strokes {
        for p in [s.from, s.to] {
            let rests = surface.drop_cutter(&cutter, [p[0], p[1]]).unwrap();
            assert!(
                (p[2] - rests.z).abs() < 1e-5 && rests.slope() < 45.0,
                "{s:?}"
            );
        }
    }
    for m in &out.toolpath.moves {
        if let Move::Line { to, .. } = m {
            let rests = surface.drop_cutter(&cutter, [to[0], to[1]]).unwrap();
            assert!(
                rests.z - to[2] <= 1.5 + 0.01 && rests.slope() < 45.1,
                "{to:?}"
            );
            deepest = deepest.max(rests.z - to[2]);
        }
    }
    assert!(deepest > 1.0, "{deepest}");
}

/// Stock cleared on one side: the strokes that cut only air there are left
/// out and all the others are the ones of the whole pattern.
#[test]
fn strokes_in_air_are_left_out_and_the_others_stay() {
    let op = example(square(60.0));
    let whole = made(&op);
    let mut stock = HeightMap::of_box(
        &Bounds {
            min: [0.0, 0.0, -20.0],
            max: [60.0, 60.0, 0.0],
        },
        0.25,
        4_000_000,
    );
    let g = stock.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            if g.x(i) > 30.0 {
                stock.z[g.index(i, j)] = -4.0;
            }
        }
    }
    let site = TextureSite {
        stock: Some(&stock),
        skip_air: true,
        ..Default::default()
    };
    let left = texture(&op, &site, &ball()).unwrap();
    assert!(left.strokes.iter().all(|s| whole.strokes.contains(s)));
    for s in &whole.strokes {
        let (lo, hi) = (s.from[0].min(s.to[0]), s.from[0].max(s.to[0]));
        if lo > 34.0 {
            assert!(!left.strokes.contains(s), "{s:?}");
        } else if lo < 30.0 && hi > 0.0 {
            assert!(left.strokes.contains(s), "{s:?}");
        }
    }
    assert_eq!(left.notes.len(), 1);
}

/// What cannot be cut as asked is refused, and inputs that would run on are
/// bounded.
#[test]
fn inputs_that_cannot_be_cut_are_refused() {
    let op = example(square(100.0));
    let refused = |change: &dyn Fn(&mut TextureOp)| {
        let mut op = op.clone();
        change(&mut op);
        texture(&op, &TextureSite::default(), &ball())
            .expect_err("refused")
            .message
    };
    assert!(refused(&|o| o.step_down = 1.0).contains("Step Down"));
    assert!(refused(&|o| o.stock_bottom = -1.5).contains("through the stock"));
    assert!(refused(&|o| o.depth = [2.0, 1.0]).contains("Min Cut Depth"));
    assert!(refused(&|o| o.length = [2.9, 30.0]).contains("half"));
    assert!(refused(&|o| o.length = [f64::NAN, 30.0]).contains("Cut Length"));
    assert!(refused(&|o| o.max_overlap = 100.0).contains("Max Overlap"));
    assert!(refused(&|o| o.max_overlap = 99.99).contains("Max Overlap"));
    assert!(refused(&|o| o.stepover = 0.0).contains("Stepover"));
    assert_eq!(refused(&|o| o.stepover = 1e-6), TOO_MANY);
    assert_eq!(refused(&|o| o.areas = vec![square(1e5)]), TOO_MANY);
    let mut deep = op.clone();
    (deep.depth, deep.length, deep.step_down) = ([19.0; 2], [40.0; 2], 50.0);
    deep.stock_bottom = -60.0;
    let why = texture(&deep, &TextureSite::default(), &ball()).unwrap_err();
    assert!(why.message.contains("flutes"), "{}", why.message);
    for shape in [
        ToolShape::FlatEndMill,
        ToolShape::BullNose { corner_radius: 1.0 },
    ] {
        assert!(texture(&op, &TextureSite::default(), &tool(shape)).is_err());
    }
}
