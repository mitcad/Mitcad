// SPDX-License-Identifier: MIT
//! Slope finishing: the split, the cusp height it leaves, its links.

use super::*;
use crate::collision::TriMesh;
use crate::ops::raster::tests::{ball, cutting, hemisphere};
use crate::tool::ToolShape;
use crate::toolpath::{Move, move_points};

/// A profile (radius, height) turned round the Z axis.
fn turned(profile: &[(f64, f64)], segments: usize) -> TriMesh {
    let mut mesh = TriMesh::default();
    for &(r, z) in profile {
        for k in 0..segments {
            let a = std::f64::consts::TAU * k as f64 / segments as f64;
            mesh.vertices.push([r * a.cos(), r * a.sin(), z]);
        }
    }
    let at = |i: usize, k: usize| (i * segments + k % segments) as u32;
    for i in 0..profile.len() - 1 {
        for k in 0..segments {
            // Facing up where the radius grows downwards or outwards alike:
            // the drop-cutter turns normals up by itself.
            mesh.triangles
                .push([at(i, k), at(i + 1, k), at(i + 1, k + 1)]);
            mesh.triangles
                .push([at(i, k), at(i + 1, k + 1), at(i, k + 1)]);
        }
    }
    mesh
}

/// A profile (x, z) from left to right drawn along Y from `y0` to `y1`.
fn drawn(profile: &[(f64, f64)], y0: f64, y1: f64) -> TriMesh {
    let mut mesh = TriMesh::default();
    for &(x, z) in profile {
        mesh.vertices.push([x, y0, z]);
        mesh.vertices.push([x, y1, z]);
    }
    for i in 0..profile.len() - 1 {
        let k = 2 * i as u32;
        mesh.triangles.push([k, k + 2, k + 3]);
        mesh.triangles.push([k, k + 3, k + 1]);
    }
    mesh
}

fn op(top: f64, bottom: f64) -> SlopeOp {
    SlopeOp {
        boundary: None,
        shallow: ShallowPasses::Scallop,
        angle: 0.0,
        split: Some(45.0),
        cusp: Some(0.05),
        stepover: None,
        step_down: None,
        overlap: None,
        floors: false,
        contact_only: false,
        areas: SlopeAreas::Both,
        slope_from: None,
        slope_to: None,
        order: SlopeOrder::SteepFirst,
        by_depth: false,
        spiral_steep: false,
        spiral_shallow: false,
        direction: Direction::Climb,
        both_ways: false,
        top,
        bottom,
        heights: Heights {
            clearance: top + 15.0,
            retract: top + 5.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: cutting(),
        no_engagement_feed: None,
        fast_feed: None,
        lowest_way: None,
        tolerance: None,
    }
}

/// The places of a path's cutting moves, `step` apart, with their feeds.
fn places(path: &Toolpath, step: f64) -> Vec<P3> {
    let mut out = Vec::new();
    let mut at: Option<P3> = None;
    for m in &path.moves {
        let to = m.to();
        if let Some(mut a) = at
            && !matches!(m, Move::Rapid { .. })
        {
            for to in move_points(a, m, 1e-4) {
                let n = (dist3(a, to) / step).ceil().max(1.0) as usize;
                for i in 0..=n {
                    let t = i as f64 / n as f64;
                    out.push([
                        a[0] + (to[0] - a[0]) * t,
                        a[1] + (to[1] - a[1]) * t,
                        a[2] + (to[2] - a[2]) * t,
                    ]);
                }
                a = to;
            }
        }
        at = Some(to);
    }
    out
}

/// The most material a tool of `r` with corners of `round` leaves over the surface at the places
/// `inside` says, square to it, and where.
fn cusp_left(
    path: &Toolpath,
    surface: &Surface,
    r: f64,
    round: f64,
    (lo, hi): (P2, P2),
    inside: impl Fn(P2) -> bool,
) -> (f64, P2) {
    let g = 0.1;
    let nx = ((hi[0] - lo[0]) / g) as usize + 1;
    let ny = ((hi[1] - lo[1]) / g) as usize + 1;
    let mut low = vec![f64::INFINITY; nx * ny];
    for p in places(path, 0.05) {
        let at = |v: f64, o: f64, n: usize| (((v - o) / g).max(0.0) as usize).min(n - 1);
        let (i0, i1) = (at(p[0] - r, lo[0], nx), at(p[0] + r, lo[0], nx));
        let (j0, j1) = (at(p[1] - r, lo[1], ny), at(p[1] + r, lo[1], ny));
        for j in j0..=j1 {
            for i in i0..=i1 {
                let (x, y) = (lo[0] + i as f64 * g, lo[1] + j as f64 * g);
                let d2 = (x - p[0]).powi(2) + (y - p[1]).powi(2);
                if d2 < r * r {
                    let e = (d2.sqrt() - (r - round)).max(0.0);
                    let z = p[2] + round - (round * round - e * e).sqrt();
                    let cell = &mut low[j * nx + i];
                    *cell = cell.min(z);
                }
            }
        }
    }
    let needle = SurfaceCutter::flat(1e-6);
    let mut worst = (f64::NEG_INFINITY, [0.0; 2]);
    for j in 0..ny {
        for i in 0..nx {
            let p = [lo[0] + i as f64 * g, lo[1] + j as f64 * g];
            if !inside(p) {
                continue;
            }
            // On the facets, not on their edges.
            if let Some(c) = surface.drop_cutter(&needle, p) {
                let n = surface
                    .drop_cutter(&SurfaceCutter::ball(1e-4), p)
                    .map_or(1.0, |c| c.normal[2]);
                let left = (low[j * nx + i] - c.z) * n;
                if left > worst.0 {
                    worst = (left, p);
                }
            }
        }
    }
    worst
}

/// Whether a ball of `r` that much smaller all round, on the same center,
/// stays clear of the surface all along a path's cutting moves; else where
/// it does not and how far below.
fn dug(path: &Toolpath, surface: &Surface, r: f64, less: f64) -> Option<(P3, f64)> {
    let cutter = SurfaceCutter::ball(r - less);
    places(path, 0.1)
        .into_iter()
        .filter_map(|p| {
            let rest = surface.drop_cutter(&cutter, xy(p))?.z;
            Some((p, rest - (p[2] + less)))
        })
        .filter(|(_, d)| *d > 1e-6)
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Where the tool cuts into the part by more than 0.012 mm square to its
/// surface, seen every `step` along the path's cutting moves, and how deep:
/// the worst of each 2 mm.
fn cuts_into(path: &Toolpath, surface: &Surface, tool: &Tool, step: f64) -> Vec<(P3, f64)> {
    let whole = SurfaceCutter::of_tool(tool).unwrap();
    let all = places(path, step);
    let into = |p: P3, deep: f64| {
        let less = SurfaceCutter::bull(whole.radius - deep, (whole.corner - deep).max(0.0));
        surface.rests_above(&less, xy(p), p[2] + deep)
    };
    let deep = spread(all.len(), |k| {
        let steps = [0.012, 0.02, 0.03, 0.05, 0.08, 0.12, 0.2, 0.3, 0.5, 1.0];
        steps.into_iter().take_while(|&d| into(all[k], d)).last()
    })
    .unwrap();
    let mut worst: BTreeMap<[i64; 3], (P3, f64)> = BTreeMap::new();
    for (&p, deep) in all.iter().zip(deep) {
        let Some(deep) = deep else { continue };
        let cell = p.map(|v| (v / 2.0).floor() as i64);
        let most = worst.entry(cell).or_insert((p, deep));
        if deep > most.1 {
            *most = (p, deep);
        }
    }
    let mut out: Vec<(P3, f64)> = worst.into_values().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// No rapid but straight up or down under the retract height, and none of
/// those down under the height the feed starts at.
fn check_rapids(path: &Toolpath, op: &SlopeOp) {
    let mut at: Option<P3> = None;
    for m in &path.moves {
        let to = m.to();
        if let (Some(a), Move::Rapid { .. }) = (at, m) {
            if to[2] < a[2] {
                assert!(to[2] >= op.heights.approach() - 1e-9, "down to {to:?}");
            }
            if dist2(xy(a), xy(to)) > 1e-9 {
                assert!(
                    a[2].min(to[2]) >= op.heights.retract - 1e-9,
                    "across at {a:?} to {to:?}"
                );
            }
        }
        at = Some(to);
    }
}

/// The shapes the passes are measured on: a dome, a hollow, a cone of 20
/// degrees on a wall of 80, and a roof with faces of exactly 45 degrees;
/// each with its lowest height and how far out it is measured.
fn dome() -> (TriMesh, f64) {
    let phis: Vec<f64> = (0..=36)
        .map(|i| (f64::from(i) * 2.5).to_radians())
        .collect();
    (hemisphere([0.0, 0.0, -15.0], 15.0, &phis, 96), -15.0)
}

fn bowl() -> (TriMesh, f64) {
    let rim = 72.0_f64.to_radians();
    let profile: Vec<(f64, f64)> = (0..=36)
        .map(|i| {
            let a = (f64::from(i) * 2.0).to_radians();
            (20.0 * a.sin(), -20.0 * a.cos())
        })
        .chain([(30.0, -20.0 * rim.cos())])
        .collect();
    (turned(&profile, 96), -20.0)
}

fn hat() -> (TriMesh, f64) {
    let edge = -12.0 * 20.0_f64.to_radians().tan();
    let foot = edge - 2.0 * 80.0_f64.to_radians().tan();
    (
        turned(&[(0.0, 0.0), (12.0, edge), (14.0, foot), (25.0, foot)], 96),
        foot,
    )
}

fn roof() -> TriMesh {
    drawn(
        &[(-20.0, -10.0), (-10.0, 0.0), (10.0, 0.0), (20.0, -10.0)],
        -15.0,
        15.0,
    )
}

/// A bull nose end mill 6 mm wide with corners of 1.5 mm.
fn bull() -> Tool {
    Tool {
        shape: ToolShape::BullNose { corner_radius: 1.5 },
        ..ball(1, 6.0)
    }
}

#[test]
fn one_cusp_height_gives_both_spacings() {
    let mut op = op(0.0, -10.0);
    // None set: 2 √(2 · 3 · 0.005 - 0.005²) = 0.34627 along the surface.
    (op.cusp, op.split) = (None, None);
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert!((s.stepover - 0.34627).abs() < 1e-4, "{s:?}");
    assert!((s.step_down - 0.29987).abs() < 1e-4, "{s:?}");
    assert!((op.overlap_for(s) - 1.0388).abs() < 1e-4);
    (op.cusp, op.split) = (Some(0.05), Some(45.0));
    // The loops are as far apart along the surface.
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert!((s.stepover - 1.0909).abs() < 1e-4, "{s:?}");
    assert!((s.step_down - 0.94473).abs() < 1e-4, "{s:?}");
    assert!((op.overlap_for(s) - 3.2726).abs() < 1e-4);
    op.shallow = ShallowPasses::Parallel;
    // 2 √(2 · 3 · 0.05 - 0.05²) = 1.0909 along the surface.
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert!((s.stepover - 0.77136).abs() < 1e-4, "{s:?}");
    assert!((s.step_down - 0.94473).abs() < 1e-4, "{s:?}");
    op.split = Some(30.0);
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert!((s.stepover - 0.94473).abs() < 1e-4, "{s:?}");
    assert!((s.step_down - 0.94473).abs() < 1e-4, "{s:?}");
    assert!((op.overlap_for(s) - 3.2726).abs() < 1e-4);
    // A steeper split: its own shallowest levels leave the cusp height.
    op.split = Some(70.0);
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert!((s.step_down - 1.02509).abs() < 1e-4, "{s:?}");
    // Levels far apart run on as far as they are apart at the split.
    (op.split, op.step_down) = (Some(30.0), Some(2.0));
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert!((op.overlap_for(s) - 4.0).abs() < 1e-9);
    op.step_down = None;
    // A bull nose counts with its corners.
    op.split = Some(45.0);
    let s = op.spacing(&bull()).unwrap();
    assert!((s.stepover - 0.54314).abs() < 1e-4, "{s:?}");
    // What is typed counts as typed.
    op.stepover = Some(0.3);
    op.step_down = Some(0.4);
    op.overlap = Some(0.0);
    let s = op.spacing(&ball(1, 6.0)).unwrap();
    assert_eq!((s.stepover, s.step_down), (0.3, 0.4));
    assert_eq!(op.overlap_for(s), 0.0);
}

#[test]
fn refusals_in_words() {
    let surface = Surface::new(&dome().0).unwrap();
    let refused = |change: &dyn Fn(&mut SlopeOp), tool: &Tool| {
        let mut op = op(0.0, -15.0);
        change(&mut op);
        slope_finish(&op, &surface, tool).unwrap_err().message
    };
    let d6 = ball(1, 6.0);
    let flat = Tool {
        shape: ToolShape::FlatEndMill,
        ..ball(1, 6.0)
    };
    assert!(refused(&|_| {}, &flat).contains("leaves steps, not cusps"));
    assert!(refused(&|o| o.stepover = Some(0.5), &flat).contains("leaves steps"));
    assert!(refused(&|o| o.split = Some(3.0), &d6).contains("5 to 85"));
    assert!(refused(&|o| o.split = Some(f64::NAN), &d6).contains("5 to 85"));
    assert!(refused(&|o| o.cusp = Some(0.0), &d6).contains("more than zero"));
    assert!(refused(&|o| o.cusp = Some(3.0), &d6).contains("less than the radius"));
    assert!(refused(&|o| o.stepover = Some(7.0), &d6).contains("tool's diameter"));
    assert!(refused(&|o| o.step_down = Some(-1.0), &d6).contains("step down"));
    assert!(refused(&|o| o.overlap = Some(-0.1), &d6).contains("overlap"));
    assert!(refused(&|o| o.no_engagement_feed = Some(0.0), &d6).contains("feeds"));
    assert!(refused(&|o| o.top = -20.0, &d6).contains("bottom"));
    // More passes than there is time and room for.
    let fine = |o: &mut SlopeOp| o.stepover = Some(0.0005);
    assert!(refused(&fine, &d6).contains("stepover is too small for this area"));
    assert!(refused(&|o| o.step_down = Some(5e-4), &d6).contains("too small for the depth"));
    // A flat end mill with both spacings typed.
    let mut typed = op(0.0, -15.0);
    typed.stepover = Some(0.5);
    typed.step_down = Some(0.5);
    slope_finish(&typed, &surface, &flat).unwrap();
}

/// Slope finishing of `mesh`: no gouge, no rapid low down, and what it
/// leaves within `out` of the middle; the path too.
fn measured(mesh: &TriMesh, op: &SlopeOp, tool: &Tool, out: f64) -> (f64, SlopePath) {
    let surface = Surface::new(mesh).unwrap();
    let made = slope_finish(op, &surface, tool).unwrap();
    check_rapids(&made.toolpath, op);
    let r = tool.diameter / 2.0;
    let round = SurfaceCutter::of_tool(tool).unwrap().corner;
    if (round - r).abs() < 1e-9 {
        // 0.03 all round: the points between those of the path, too.
        let deep = dug(&made.toolpath, &surface, r, 0.03);
        assert!(deep.is_none(), "{deep:?}");
    }
    let (left, at) = cusp_left(
        &made.toolpath,
        &surface,
        r,
        round,
        ([-out; 2], [out; 2]),
        |p| p[0].hypot(p[1]) < out,
    );
    println!("left {left:.4} at {at:.1?}, {} lifts", made.lifts);
    (left, made)
}

#[test]
fn cusps_stay_under_the_set_height() {
    for cusp in [0.03, 0.1] {
        for tool in [ball(1, 4.0), ball(1, 6.0), bull()] {
            let r = SurfaceCutter::of_tool(&tool).unwrap().corner;
            // A little farther apart where the loops step over to the
            // next, and the tolerance of the path and of the measuring grid.
            let most = 1.15 * cusp + 0.008;
            let (mesh, bottom) = dome();
            let mut op = op(0.0, bottom);
            op.cusp = Some(cusp);
            let (left, made) = measured(&mesh, &op, &tool, 14.0);
            assert!(left <= most, "dome {}: {left}", tool.diameter);
            assert!(made.lifts <= 2, "dome: {} lifts", made.lifts);
            assert!(!made.floors_left);
            let (mesh, bottom) = hat();
            op.bottom = bottom;
            // Up to where the corner at the wall's foot begins.
            let (left, _) = measured(&mesh, &op, &tool, 13.4);
            assert!(left <= most, "hat {}: {left}", tool.diameter);
            if tool.shape != ball(1, 6.0).shape {
                // Its flat does not reach into the hollow.
                continue;
            }
            let (mesh, bottom) = bowl();
            op.bottom = bottom;
            let (left, made) = measured(&mesh, &op, &tool, 18.0);
            // Higher in a hollow, the more the ball fills it, and round the
            // last small loops, where the steps over are short.
            let hollow = 1.4 * cusp / (1.0 - r / 20.0) + 0.008;
            assert!(
                left <= hollow,
                "bowl {}: {left} over {hollow}",
                tool.diameter
            );
            assert!(made.lifts <= 8, "bowl: {} lifts", made.lifts);
        }
    }
    // The wall of a hole 7 mm wide, the ball's center round it on 1 mm, is
    // cut with a large overlap too.
    let hole = [(0.0, -10.0), (3.49, -10.0), (3.5, 0.0), (20.0, 0.0)];
    let surface = Surface::new(&turned(&hole, 96)).unwrap();
    let mut op = op(0.0, -9.0);
    op.overlap = Some(10.0);
    let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
    let down = places(&made.toolpath, 0.1)
        .into_iter()
        .filter(|p| p[2] < -5.0 && (p[0].hypot(p[1]) - 0.5).abs() < 0.05)
        .count();
    assert!(down > 50, "{down} places on the wall");
}

/// The longest cutting move across the roof's faces (along X) and along
/// them (Y, level), away from their edges.
fn on_the_faces(path: &Toolpath) -> (f64, f64) {
    let mut at: Option<P3> = None;
    let (mut across, mut along) = (0.0_f64, 0.0_f64);
    for m in &path.moves {
        let to = m.to();
        if let (Some(a), Move::Line { .. }) = (at, m) {
            let (lo, hi) = (a[2].min(to[2]), a[2].max(to[2]));
            // The part of it between these heights.
            let (from, till) = (lo.max(-7.0), hi.min(-3.0));
            let down = dist2(xy(a), xy(to)) < 1e-6;
            if from <= till && !down && xy(a)[1].abs().max(to[1].abs()) < 15.0 + 1e-6 {
                if hi - lo > 1e-6 {
                    across = across.max(till - from);
                } else {
                    along = along.max((to[1] - a[1]).abs());
                }
            }
        }
        at = Some(to);
    }
    (across, along)
}

#[test]
fn a_face_at_the_split_angle_gets_one_kind_of_pass() {
    // The same with the mesh's points off by a hair either way.
    for noise in [0.0, 2e-6, -2e-6] {
        let mut mesh = roof();
        for (k, v) in mesh.vertices.iter_mut().enumerate() {
            v[2] += if k % 3 == 0 { noise } else { -noise };
        }
        let surface = Surface::new(&mesh).unwrap();
        let mut op = op(0.0, -10.0);
        op.cusp = Some(0.05);
        let tool = ball(1, 6.0);
        let made = slope_finish(&op, &surface, &tool).unwrap();
        let (across, along) = on_the_faces(&made.toolpath);
        assert!(across < 1.0, "rows on the face: {across}");
        assert!(along > 25.0, "no levels on the face: {along}");
        assert!(made.floors_left);
        op.split = Some(46.5);
        op.shallow = ShallowPasses::Parallel;
        let made = slope_finish(&op, &surface, &tool).unwrap();
        let (across, along) = on_the_faces(&made.toolpath);
        assert!(across > 3.9, "no rows on the face: {across}");
        assert!(along < 2.0, "levels on the face: {along}");
        // The loops go round both ways, one cusp width apart along it.
        op.shallow = ShallowPasses::Scallop;
        let made = slope_finish(&op, &surface, &tool).unwrap();
        assert!(on_the_faces(&made.toolpath).0 > 1.0, "no loops on the face");
    }
}

#[test]
fn no_way_in_or_out_cuts_the_corner_of_a_wall() {
    // Bores with upright walls and a sharp rim in shallow ground, some
    // hardly wider than the tool, the ground round them tilted so that the
    // loops and rows run over the rims at every angle.
    let tool = ball(1, 6.0);
    for bore in [3.1, 3.6, 5.0] {
        for tilt in [0.0, 0.15] {
            let mut mesh = turned(
                &[(0.0, -12.0), (bore, -12.0), (bore, 0.0), (14.0, -1.5)],
                48,
            );
            for v in &mut mesh.vertices {
                if v[2] > -11.0 {
                    v[2] += tilt * v[0] - 14.0 * tilt;
                }
            }
            let surface = Surface::new(&mesh).unwrap();
            for (shallow, spiral, both_ways) in [
                (ShallowPasses::Scallop, false, false),
                (ShallowPasses::Scallop, true, false),
                (ShallowPasses::Parallel, false, true),
            ] {
                let mut op = op(0.0, -12.0);
                op.cusp = Some(0.05);
                op.floors = true;
                op.shallow = shallow;
                op.spiral_shallow = spiral;
                op.spiral_steep = spiral;
                op.both_ways = both_ways;
                op.angle = 20.0;
                for areas in [SlopeAreas::Both, SlopeAreas::Shallow] {
                    op.areas = areas;
                    let made = slope_finish(&op, &surface, &tool).unwrap();
                    let into = cuts_into(&made.toolpath, &surface, &tool, 0.05);
                    let deep = into.first().map_or(0.0, |w| w.1);
                    assert!(
                        deep < 0.02,
                        "bore {bore} tilt {tilt} {shallow:?} {areas:?}: {:?}",
                        into.first()
                    );
                }
            }
        }
    }
}

#[test]
fn a_groove_too_narrow_for_the_ball_is_cut_as_deep_as_it_goes() {
    // 3 mm wide with walls 60 degrees steep, in a level top.
    let deep = 1.5 * 60.0_f64.to_radians().tan();
    let mesh = drawn(
        &[
            (-20.0, 0.0),
            (-1.5, 0.0),
            (0.0, -deep),
            (1.5, 0.0),
            (20.0, 0.0),
        ],
        -15.0,
        15.0,
    );
    let surface = Surface::new(&mesh).unwrap();
    let mut op = op(1.0, -5.0);
    op.cusp = Some(0.05);
    op.overlap = Some(1.09);
    op.shallow = ShallowPasses::Parallel;
    let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
    // On both edges: 3 - √(3² - 1.5²) down.
    let low = 3.0 - (9.0_f64 - 2.25).sqrt();
    let ground: Vec<P3> = places(&made.toolpath, 0.1)
        .into_iter()
        .filter(|p| p[1].abs() < 14.0 && p[2] < 0.5)
        .collect();
    assert!(ground.iter().all(|p| p[0].abs() < 2.5), "off the groove");
    for y in -13..=13 {
        let reached = ground
            .iter()
            .filter(|p| (p[1] - f64::from(y)).abs() < 0.6)
            .fold(f64::INFINITY, |m, p| m.min(p[2]));
        assert!((reached + low).abs() < 0.01, "at {y}: {reached}");
    }
    // Along the edge of a plain wall there is nothing of the kind.
    let mesh = drawn(&[(-20.0, 0.0), (0.0, 0.0), (0.001, -10.0)], -15.0, 15.0);
    let surface = Surface::new(&mesh).unwrap();
    op.bottom = -10.0;
    let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
    let high = places(&made.toolpath, 0.1)
        .into_iter()
        .filter(|p| p[1].abs() < 14.0 && p[2] < 0.5 && p[2] > -1.8)
        .count();
    let down = made
        .toolpath
        .moves
        .windows(2)
        .filter(|w| dist2(xy(w[0].to()), xy(w[1].to())) < 1e-9)
        .count();
    assert!(high <= 25 * down, "{high} places round the edge");
}

#[test]
fn stays_inside_the_boundary_and_over_the_stock_to_leave() {
    let (mesh, bottom) = dome();
    let surface = Surface::new(&mesh).unwrap();
    let mut op = op(0.0, bottom);
    op.stock_to_leave = 0.3;
    let island = Contour::rectangle([-3.0, -3.0], [3.0, 3.0]);
    op.boundary = Some(Region::new(
        Contour::rectangle([-9.0, -13.0], [11.0, 12.0]),
        vec![island],
    ));
    let made = slope_finish(&op, &surface, &ball(1, 4.0)).unwrap();
    check_rapids(&made.toolpath, &op);
    let cut: Vec<P3> = places(&made.toolpath, 0.1);
    assert!(cut.len() > 1000);
    let grown = SurfaceCutter::ball(2.3);
    let e = 0.02;
    for p in cut {
        assert!(
            p[0] > -9.0 - e && p[0] < 11.0 + e && p[1] > -13.0 - e && p[1] < 12.0 + e,
            "outside at {p:?}"
        );
        assert!(
            p[0].abs() > 3.0 - e || p[1].abs() > 3.0 - e,
            "in the island at {p:?}"
        );
        let rest = surface.drop_cutter(&grown, xy(p)).unwrap().z + 0.3;
        // Square to the surface; up to 4 times as much straight up.
        assert!(p[2] > rest - 0.05, "{p:?} rests at {rest}");
    }
}

/// The heights of the level passes in the order they are cut, with the
/// side of X they are on.
fn passes_down(path: &Toolpath) -> Vec<(bool, f64)> {
    let mut out: Vec<(bool, f64)> = Vec::new();
    let mut at: Option<P3> = None;
    for m in &path.moves {
        let to = m.to();
        if let (Some(a), Move::Line { .. }) = (at, m)
            && (a[2] - to[2]).abs() < 1e-9
            && (to[1] - a[1]).abs() > 5.0
        {
            let pass = (to[0] > 0.0, to[2]);
            if out.last() != Some(&pass) {
                out.push(pass);
            }
        }
        at = Some(to);
    }
    out
}

#[test]
fn open_passes_go_back_one_way_or_to_and_fro() {
    let surface = Surface::new(&roof()).unwrap();
    let tool = ball(1, 6.0);
    let mut op = op(0.0, -10.0);
    op.cusp = Some(0.05);
    // One way: every long level pass on a face runs the same way.
    let ways = |path: &Toolpath| {
        let mut at: Option<P3> = None;
        let mut ways = [0usize; 2];
        for m in &path.moves {
            let to = m.to();
            if let (Some(a), Move::Line { .. }) = (at, m)
                && (a[2] - to[2]).abs() < 1e-9
                && to[0] > 11.0
                && (to[1] - a[1]).abs() > 20.0
                && surface
                    .drop_cutter(&SurfaceCutter::ball(3.0), [to[0], 0.0])
                    .is_some_and(|c| (c.z - to[2]).abs() < 0.05)
            {
                ways[usize::from(to[1] > a[1])] += 1;
            }
            at = Some(to);
        }
        ways
    };
    let one = slope_finish(&op, &surface, &tool).unwrap();
    let [a, b] = ways(&one.toolpath);
    assert!(a.min(b) == 0 && a.max(b) > 5, "{a} and {b}");
    // A fast feed back beats lifting.
    op.no_engagement_feed = Some(8000.0);
    let back = slope_finish(&op, &surface, &tool).unwrap();
    assert_eq!(ways(&back.toolpath), [a, b]);
    assert!(back.lifts < one.lifts, "{} {}", back.lifts, one.lifts);
    check_rapids(&back.toolpath, &op);
    assert!(dug(&back.toolpath, &surface, 3.0, 0.03).is_none());
    op.direction = Direction::Conventional;
    let other = slope_finish(&op, &surface, &tool).unwrap();
    assert_eq!(ways(&other.toolpath), [b, a]);
    op.both_ways = true;
    let both = slope_finish(&op, &surface, &tool).unwrap();
    let [a, b] = ways(&both.toolpath);
    assert!(a.min(b) > 2, "{a} and {b}");
    let ups = |made: &SlopePath| made.lifts + made.low_lifts;
    assert!(ups(&both) <= ups(&back));
}

/// The cutting places over the dome of [`dome`] with how steep the ball's
/// contact is there (degrees), the ones on its surface only.
fn steepness_on_the_dome(path: &Toolpath, r: f64) -> Vec<f64> {
    places(path, 0.3)
        .into_iter()
        .filter_map(|p| {
            let (out, up) = (p[0].hypot(p[1]), p[2] + r + 15.0);
            let on = (out.hypot(up) - 15.0 - r).abs() < 0.03;
            on.then(|| out.atan2(up).to_degrees())
        })
        .collect()
}

#[test]
fn a_slope_range_leaves_out_the_rest() {
    let (mesh, bottom) = dome();
    let surface = Surface::new(&mesh).unwrap();
    let tool = ball(1, 6.0);
    for shallow in [ShallowPasses::Scallop, ShallowPasses::Parallel] {
        let mut op = op(0.0, bottom);
        op.overlap = Some(1.09);
        op.shallow = shallow;
        op.slope_from = Some(20.0);
        op.slope_to = Some(70.0);
        let made = slope_finish(&op, &surface, &tool).unwrap();
        check_rapids(&made.toolpath, &op);
        assert!(dug(&made.toolpath, &surface, 3.0, 0.03).is_none());
        let on = steepness_on_the_dome(&made.toolpath, 3.0);
        let (low, high) = on
            .iter()
            .fold((90.0_f64, 0.0_f64), |(a, b), &s| (a.min(s), b.max(s)));
        // A row stays down where it comes back within one more spacing at
        // the split, 1.34 mm: 5.1 degrees.
        let least = match shallow {
            ShallowPasses::Scallop => 15.5,
            ShallowPasses::Parallel => 10.7,
        };
        assert!(low > least && low < 21.0, "{shallow:?} from {low}");
        assert!(high < 76.0 && high > 69.0, "{shallow:?} to {high}");
    }
    let mut op = op(0.0, bottom);
    op.slope_from = Some(60.0);
    op.slope_to = Some(20.0);
    let why = slope_finish(&op, &surface, &tool).unwrap_err().message;
    assert!(why.contains("the first less than the second"), "{why}");
    op.slope_from = None;
    op.slope_to = None;
    // The steep foot of the dome or its shallow top first.
    for (order, foot_first) in [
        (SlopeOrder::SteepFirst, true),
        (SlopeOrder::ShallowFirst, false),
        (SlopeOrder::TopFirst, false),
    ] {
        op.order = order;
        let all = places(&slope_finish(&op, &surface, &tool).unwrap().toolpath, 0.5);
        let foot = all.iter().position(|p| p[2] < -14.0).unwrap();
        let top = all
            .iter()
            .position(|p| p[0].hypot(p[1]) < 3.0 && p[2] < 0.0)
            .unwrap();
        assert_eq!(foot < top, foot_first, "{order:?}");
    }
    // One kind of ground only, 5.5 degrees past the split with the overlap.
    op.order = SlopeOrder::SteepFirst;
    op.overlap = Some(1.09);
    for areas in [SlopeAreas::Steep, SlopeAreas::Shallow] {
        op.areas = areas;
        let made = slope_finish(&op, &surface, &tool).unwrap();
        let on = steepness_on_the_dome(&made.toolpath, 3.0);
        assert!(on.len() > 100, "{areas:?}");
        assert!(
            on.iter().all(|&s| match areas {
                SlopeAreas::Steep => s > 39.5,
                _ => s < 50.5,
            }),
            "{areas:?} only"
        );
    }
}

/// The flattest and the steepest ground the levels round a dome or in a bowl
/// touch, the center of its sphere at `middle`.
fn levels_on(path: &Toolpath, middle: f64) -> (f64, f64) {
    let mut runs: Vec<Vec<P3>> = vec![Vec::new()];
    for p in places(path, 0.3) {
        let run = runs.last_mut().unwrap();
        match run.last() {
            Some(q) if (q[2] - p[2]).abs() > 1e-6 || dist3(*q, p) > 0.5 => runs.push(vec![p]),
            _ => run.push(p),
        }
    }
    let round = |run: &&Vec<P3>| run.windows(2).map(|w| dist3(w[0], w[1])).sum::<f64>() > 30.0;
    let on = |p: &P3| (p[0].hypot(p[1]).atan2((p[2] + 3.0 - middle).abs())).to_degrees();
    (runs.iter().filter(round).flatten().map(on))
        .fold((90.0, 0.0), |(a, b), s| (a.min(s), b.max(s)))
}

/// Over the top of a wall the shallow passes run on and the levels end at the
/// border: on a flat top beside a rounded edge they left lines and marks
/// across the rows. At the foot of a wall both run on.
#[test]
fn levels_do_not_run_on_over_the_top_of_a_wall() {
    let (mesh, bottom) = dome();
    let surface = Surface::new(&mesh).unwrap();
    let tool = ball(1, 6.0);
    let mut op = op(0.0, bottom);
    op.shallow = ShallowPasses::Parallel;
    op.overlap = Some(4.0);
    let (left, both) = measured(&mesh, &op, &tool, 13.0);
    let (low, high) = levels_on(&both.toolpath, -15.0);
    assert!(low > 44.5 && low < 51.0, "the levels end at {low}");
    assert!(high > 80.0, "the levels go down to {high}");
    assert!(left < 0.06, "{left} is left");
    // With nothing else cut there they run on over it.
    op.areas = SlopeAreas::Steep;
    let alone = slope_finish(&op, &surface, &tool).unwrap();
    let (low, _) = levels_on(&alone.toolpath, -15.0);
    assert!(low < 36.0, "the levels alone end at {low}");
    let (mesh, bottom) = bowl();
    op.areas = SlopeAreas::Both;
    op.bottom = bottom;
    let made = slope_finish(&op, &Surface::new(&mesh).unwrap(), &tool).unwrap();
    let (low, _) = levels_on(&made.toolpath, 0.0);
    assert!(low < 36.0, "the levels in the bowl end at {low}");
}

/// Order by Depth takes the walls of two ribs far apart level by level: no
/// rib is finished down to its foot before the other is begun.
#[test]
fn order_by_depth_takes_the_walls_level_by_level() {
    let (h, w) = (12.0, 12.0 / 85.0_f64.to_radians().tan());
    let ribs: Vec<(f64, f64)> = [-30.0, 30.0]
        .into_iter()
        .flat_map(|x: f64| {
            [
                (x - w - 1.0, -h),
                (x - 1.0, 0.0),
                (x + 1.0, 0.0),
                (x + w + 1.0, -h),
            ]
        })
        .collect();
    let surface = Surface::new(&drawn(&ribs, -15.0, 15.0)).unwrap();
    let mut op = op(0.0, -h);
    op.step_down = Some(1.5);
    op.stepover = Some(1.0);
    op.by_depth = true;
    let made = slope_finish(&op, &surface, &ball(1, 4.0)).unwrap();
    check_rapids(&made.toolpath, &op);
    let passes = passes_down(&made.toolpath);
    let up = passes.windows(2).filter(|w| w[1].1 > w[0].1 + 1e-6).count();
    assert_eq!(up, 0, "{passes:?}");
    let changes = passes.windows(2).filter(|w| w[0].0 != w[1].0).count();
    assert!(changes >= 5, "{passes:?}");
}

#[test]
fn spirals_leave_no_more_than_the_loops_do() {
    let tool = ball(1, 6.0);
    for (name, (mesh, bottom), out) in [("dome", dome(), 14.0), ("bowl", bowl(), 18.0)] {
        let mut op = op(0.0, bottom);
        op.cusp = Some(0.05);
        let (plain, loops) = measured(&mesh, &op, &tool, out);
        op.spiral_steep = true;
        op.spiral_shallow = true;
        let (spiral, made) = measured(&mesh, &op, &tool, out);
        assert!(
            spiral <= plain.max(0.05) * 1.15 + 0.008,
            "{name}: {spiral} against {plain}"
        );
        let ups = |made: &SlopePath| made.lifts + made.low_lifts;
        // (One low lift from the bowl's last level over to its bottom.)
        let most = ups(&loops).max(1);
        assert!(ups(&made) <= most, "{name}: {} lifts", ups(&made));
        // Down round the walls it stays level nowhere.
        let long = |p: &Toolpath| places(p, 0.05).len() as f64;
        let more = long(&made.toolpath) / long(&loops.toolpath);
        assert!((0.9..1.15).contains(&more), "{name}: {more} times as long");
    }
}

/// A square pit 10 mm deep in a level plate, 16 mm wide at its bottom, its
/// sides `slope` degrees steep.
fn pit(slope: f64) -> TriMesh {
    let side = |half: f64, z: f64| {
        [
            [-half, -half, z],
            [half, -half, z],
            [half, half, z],
            [-half, half, z],
        ]
    };
    let rim = 8.0 + 10.0 / slope.to_radians().tan();
    let mut mesh = TriMesh::default();
    for ring in [side(8.0, -10.0), side(rim, 0.0), side(rim + 10.0, 0.0)] {
        mesh.vertices.extend(ring);
    }
    mesh.triangles.extend([[0, 1, 2], [0, 2, 3]]);
    for ring in 0..2u32 {
        for k in 0..4u32 {
            let (a, b) = (ring * 4 + k, ring * 4 + (k + 1) % 4);
            mesh.triangles.extend([[a, a + 4, b + 4], [a, b + 4, b]]);
        }
    }
    mesh
}

#[test]
fn spirals_go_all_the_way_into_inside_corners() {
    let tool = ball(1, 6.0);
    let cutter = SurfaceCutter::of_tool(&tool).unwrap();
    for slope in [55.0, 65.0, 80.0] {
        let surface = Surface::new(&pit(slope)).unwrap();
        let mut op = op(0.0, -10.0);
        op.cusp = Some(0.05);
        op.spiral_steep = true;
        let made = slope_finish(&op, &surface, &tool).unwrap();
        check_rapids(&made.toolpath, &op);
        let deep = dug(&made.toolpath, &surface, 3.0, 0.03);
        assert!(deep.is_none(), "{deep:?}");
        // On its way down the walls the tool is on them, but where it comes
        // down to them.
        let down: Vec<P3> = (places(&made.toolpath, 0.1).into_iter())
            .filter(|p| (-9.0..-3.0).contains(&p[2]))
            .collect();
        let off = (down.iter())
            .filter(|p| {
                let c = surface.drop_cutter(&cutter, [p[0], p[1]]).unwrap();
                (p[2] - c.z) * c.normal[2] > 0.04
            })
            .count();
        println!("{slope} degrees: {off} of {} off the wall", down.len());
        assert!(off * 50 < down.len(), "{slope} degrees: {off}");
    }
}

/// A level plate with a square block `high` on it, 10 mm wide, its sides 85
/// degrees steep.
fn block(high: f64) -> TriMesh {
    let side = |half: f64, z: f64| {
        [
            [-half, -half, z],
            [half, -half, z],
            [half, half, z],
            [-half, half, z],
        ]
    };
    let w = high / 85.0_f64.to_radians().tan();
    let mut mesh = TriMesh::default();
    for ring in [side(5.0, high), side(5.0 + w, 0.0), side(20.0, 0.0)] {
        mesh.vertices.extend(ring);
    }
    mesh.triangles.extend([[0, 1, 2], [0, 2, 3]]);
    for ring in 0..2u32 {
        for k in 0..4u32 {
            let (a, b) = (ring * 4 + k, ring * 4 + (k + 1) % 4);
            mesh.triangles.extend([[a, a + 4, b + 4], [a, b + 4, b]]);
        }
    }
    mesh
}

#[test]
fn a_low_step_is_traced_without_level_passes() {
    let tool = ball(1, 6.0);
    let mut op = op(5.0, 0.0);
    op.cusp = Some(0.05);
    op.split = None;
    // As low as a letter: the loops follow it over its edge.
    let surface = Surface::new(&block(0.4)).unwrap();
    for floors in [false, true] {
        op.floors = floors;
        let made = slope_finish(&op, &surface, &tool).unwrap();
        check_rapids(&made.toolpath, &op);
        let deep = dug(&made.toolpath, &surface, 3.0, 0.03);
        assert!(deep.is_none(), "{deep:?}");
        assert!(made.lifts <= 2, "floors {floors}: {} lifts", made.lifts);
        let all = places(&made.toolpath, 0.2);
        // All round it, near the block's sides.
        for side in [[8.0, 0.0], [-8.0, 0.0], [0.0, 8.0], [0.0, -8.0]] {
            let near = all.iter().any(|&p| dist2(xy(p), side) < 1.5);
            assert!(near, "floors {floors}: nothing near {side:?}");
        }
        // The level plate far from it only when asked for.
        let far = all.iter().any(|p| p[0].abs() > 14.0 && p[2] < 0.01);
        assert_eq!(far, floors);
    }
    // A tall one gets levels round it.
    let surface = Surface::new(&block(6.0)).unwrap();
    op.top = 8.0;
    op.floors = false;
    let made = slope_finish(&op, &surface, &tool).unwrap();
    let levels = passes_down(&made.toolpath);
    assert!(levels.len() > 5, "{levels:?}");
}

/// The foot of a step lower than the ball is round gets a pass of its own,
/// where the ball is as far down as beside it.
#[test]
fn a_low_step_gets_a_pass_at_its_foot() {
    let mut op = op(3.0, 0.0);
    op.cusp = Some(0.02);
    let surface = Surface::new(&block(2.5)).unwrap();
    for floors in [false, true] {
        op.floors = floors;
        let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
        // The ball touches the top edge, half a millimetre under its middle.
        let beside = 5.0 + (9.0_f64 - 0.25).sqrt();
        let all = places(&made.toolpath, 0.2);
        for y in [-4.0, 0.0, 4.0] {
            let there = |p: &P3| dist3(*p, [beside, y, 0.0]) < 0.15 && p[0] < beside + 0.02;
            assert!(all.iter().any(there), "floors {floors}: none at Y{y}");
        }
    }
}

/// A round post with an upright wall, its middle at `x`, on a plate.
fn upright(x: f64) -> TriMesh {
    let mut mesh = turned(&[(0.0, 0.0), (4.0, 0.0), (4.0, -12.0), (9.0, -12.0)], 41);
    mesh.vertices.iter_mut().for_each(|v| v[0] += x);
    mesh
}

#[test]
fn a_spiral_down_an_upright_wall_never_goes_up() {
    let surface = Surface::new(&upright(0.0)).unwrap();
    let mut op = op(0.0, -12.0);
    op.spiral_steep = true;
    op.areas = SlopeAreas::Steep;
    let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
    assert!(dug(&made.toolpath, &surface, 3.0, 0.03).is_none());
    let wall = |p: &P3| p[2] < -3.1 && (p[0].hypot(p[1]) - 7.0).abs() < 0.03;
    let all = places(&made.toolpath, 0.1);
    // All it goes up on the wall, the ball's middle below the wall's top.
    let up: f64 = (all.windows(2).filter(|w| wall(&w[0]) && wall(&w[1])))
        .map(|w| (w[1][2] - w[0][2]).max(0.0))
        .sum();
    assert!(up < 0.05, "{up}");
}

/// Two walls farther apart than the tool is wide are cut one after the
/// other, nearer ones side by side.
#[test]
fn walls_that_do_not_touch_are_cut_one_by_one() {
    let changes = |apart: f64| {
        let mut mesh = upright(-apart / 2.0 - 7.0);
        let other = upright(apart / 2.0 + 7.0);
        let n = mesh.vertices.len() as u32;
        mesh.vertices.extend(other.vertices);
        let more = other.triangles.iter().map(|t| t.map(|k| k + n));
        mesh.triangles.extend(more);
        let surface = Surface::new(&mesh).unwrap();
        let mut op = op(0.0, -12.0);
        op.areas = SlopeAreas::Steep;
        let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
        let sides = places(&made.toolpath, 0.5).into_iter().map(|p| p[0] > 0.0);
        let sides: Vec<bool> = sides.collect();
        sides.windows(2).filter(|w| w[0] != w[1]).count()
    };
    assert_eq!(changes(6.5), 1);
    assert!(changes(4.0) > 5);
}

/// Slope finishing of the right face of a roof (45 degrees, its top edge at
/// X10), the boundary along that edge: by levels or by shallow passes.
fn beside_a_flat_top(contact_only: bool, levels: bool, shallow: ShallowPasses) -> SlopePath {
    let surface = Surface::new(&roof()).unwrap();
    let mut op = op(0.0, -10.0);
    op.boundary = Some(Region::new(
        Contour::rectangle([10.2, -14.0], [26.0, 14.0]),
        Vec::new(),
    ));
    op.split = Some(if levels { 30.0 } else { 60.0 });
    op.shallow = shallow;
    op.floors = true;
    op.contact_only = contact_only;
    let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
    check_rapids(&made.toolpath, &op);
    let deep = dug(&made.toolpath, &surface, 3.0, 0.03);
    assert!(deep.is_none(), "{deep:?}");
    made
}

/// How far the tool goes while it only rolls over the edge at X10, off the
/// face by more than the edge's own finish needs.
fn rolling(path: &Toolpath) -> f64 {
    let step = 0.1;
    let on = places(path, step).into_iter().filter(|p| {
        // From lying on the top (X10) to lying on the face (X12.12), but for
        // the half step (0.6) the edge needs.
        p[2] > -3.0 && (10.0..11.45).contains(&p[0]) && p[1].abs() < 12.0
    });
    on.count() as f64 * step
}

#[test]
fn contact_only_leaves_out_what_rolls_over_a_rim() {
    let kinds = [
        (true, ShallowPasses::Scallop),
        (false, ShallowPasses::Scallop),
        (false, ShallowPasses::Parallel),
    ];
    for (levels, shallow) in kinds {
        let [all, less] = [false, true].map(|on| beside_a_flat_top(on, levels, shallow));
        let far = [&all, &less].map(|made| rolling(&made.toolpath));
        println!("levels {levels}, {shallow:?}: rolls {far:.0?} mm");
        assert!(far[0] > 20.0 && far[1] < 2.0, "{far:?}");
        // Nothing more is left on the face, up to its edge.
        let surface = Surface::new(&roof()).unwrap();
        let left = [&all, &less].map(|made| {
            let area = ([10.05, -10.0], [17.0, 10.0]);
            cusp_left(&made.toolpath, &surface, 3.0, 3.0, area, |_| true).0
        });
        // (Loops leave a little where one steps over to the next, on the edge
        // or elsewhere.)
        assert!(left[1] <= left[0].max(0.05) + 0.02, "{left:?}");
    }
}

/// An edge both sides of which are cut is no rim: the same passes with
/// Contact Only as without.
#[test]
fn contact_only_changes_nothing_where_both_sides_are_cut() {
    for (mesh, bottom) in [dome(), hat()] {
        let surface = Surface::new(&mesh).unwrap();
        let [all, less] = [false, true].map(|on| {
            let mut op = op(0.0, bottom);
            op.floors = true;
            op.contact_only = on;
            slope_finish(&op, &surface, &ball(1, 6.0)).unwrap()
        });
        assert_eq!(all.toolpath, less.toolpath);
    }
}

/// Where the ground only turns through the split angle the loops do not
/// follow the triangles from one to the next: a slope that gets steeper
/// along X from 20 to 40 degrees, its triangles' edges going to and fro
/// along Y.
#[test]
fn loops_beside_an_uneven_border_do_not_wave() {
    // 20 degrees at X0, 40 at X40.
    let height = |x: f64| {
        let lean = |x: f64| (20.0 + x / 2.0).to_radians();
        (lean(x).cos() / lean(0.0).cos()).ln() / 0.5_f64.to_radians()
    };
    let mut mesh = TriMesh::default();
    let (nx, ny) = (11u32, 11u32);
    for j in 0..ny {
        for i in 0..nx {
            let to_and_fro = if i == 0 || i + 1 == nx { 0.0 } else { 1.5 };
            let side = if j % 2 == 0 { to_and_fro } else { -to_and_fro };
            let x = 4.0 * f64::from(i) + side;
            mesh.vertices.push([x, 5.0 * f64::from(j), height(x)]);
        }
    }
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let k = j * nx + i;
            mesh.triangles.push([k, k + 1, k + nx + 1]);
            mesh.triangles.push([k, k + nx + 1, k + nx]);
        }
    }
    let surface = Surface::new(&mesh).unwrap();
    let mut op = op(0.0, height(40.0));
    op.split = Some(30.0);
    op.areas = SlopeAreas::Shallow;
    let made = slope_finish(&op, &surface, &ball(1, 6.0)).unwrap();
    // How far each loop near the border goes to and fro across it.
    let all = places(&made.toolpath, 0.5);
    let there = |p: &P3| p[0] > 14.0 && (12.0..38.0).contains(&p[1]);
    let across = |v: &[P3], k: usize| {
        let ends = v.iter().map(|p| p[k]);
        let (lo, hi) = ends.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        hi - lo
    };
    let sides = all.split(|p| !there(p)).filter(|v| !v.is_empty());
    let waves: Vec<f64> = sides
        .filter(|v| across(v, 1) > 20.0)
        .map(|v| across(v, 0))
        .collect();
    let worst = waves.iter().copied().fold(0.0, f64::max);
    assert!(waves.len() > 5, "{waves:?}");
    println!("waves {worst:.3}");
    assert!(worst < 0.4, "{worst}");
}

/// The triangles of a mesh whose middles `is` says.
fn some_of(mesh: &TriMesh, is: impl Fn(P3) -> bool) -> TriMesh {
    let middle = |t: &[u32; 3]| -> P3 {
        std::array::from_fn(|i| t.iter().map(|&v| mesh.vertices[v as usize][i]).sum::<f64>() / 3.0)
    };
    TriMesh {
        vertices: mesh.vertices.clone(),
        triangles: mesh
            .triangles
            .iter()
            .copied()
            .filter(|t| is(middle(t)))
            .collect(),
    }
}

/// Slope finishing of `mesh` clear of the faces `is` says: no gouge, no
/// rapid low down, nowhere nearer to them than `clearance`; the places it
/// cuts.
fn kept_clear(
    mesh: &TriMesh,
    op: &SlopeOp,
    clearance: f64,
    is: impl Fn(P3) -> bool,
) -> (Vec<P3>, SlopePath) {
    let tool = ball(1, 6.0);
    let surface = Surface::new(mesh).unwrap();
    let faces = Surface::new(&some_of(mesh, is)).unwrap();
    let avoid = Avoid {
        faces: &faces,
        clearance,
    };
    let made = slope_finish_clear_of(op, &surface, &tool, Some(avoid)).unwrap();
    check_rapids(&made.toolpath, op);
    let deep = dug(&made.toolpath, &surface, 3.0, 0.03);
    assert!(deep.is_none(), "{deep:?}");
    let near = dug(&made.toolpath, &faces, 3.0, 0.02 - clearance);
    assert!(near.is_none(), "too near by {near:?}");
    (places(&made.toolpath, 0.1), made)
}

#[test]
fn faces_to_avoid_keep_their_clearance() {
    let mesh = block(6.0);
    let mut op = op(8.0, 0.0);
    op.split = None;
    op.floors = true;
    let on_plate = |p: P3| p[2] < 1e-6;
    let deep = |all: &[P3]| all.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    for shallow in [ShallowPasses::Scallop, ShallowPasses::Parallel] {
        op.shallow = shallow;
        for clearance in [0.0, 0.3, 1.0] {
            let what = format!("{shallow:?}, {clearance}");
            // The plate avoided: down the block's walls to the clearance.
            let (all, made) = kept_clear(&mesh, &op, clearance, on_plate);
            let low = deep(&all);
            assert!((low - clearance).abs() < 0.02, "{what}: down to {low}");
            assert!(all.iter().any(|p| (p[2] - 6.0).abs() < 1e-3), "{what}");
            assert!(made.lifts <= 3, "{what}: {} lifts", made.lifts);
            // The block avoided: the plate up to the clearance from it.
            let (all, made) = kept_clear(&mesh, &op, clearance, |p| !on_plate(p));
            assert!(
                all.iter()
                    .all(|p| p[2] < 1e-3 || dist2(xy(*p), [0.0; 2]) > 8.0)
            );
            let near = |p: &&P3| p[2] < 1e-3 && p[1].abs() < 3.0;
            let nearest = all
                .iter()
                .filter(near)
                .map(|p| p[0].abs())
                .fold(f64::INFINITY, f64::min);
            // The foot of the wall, the ball beside its 85 degrees.
            let foot = 5.0 + 6.0 / 85.0_f64.to_radians().tan();
            let beside =
                (3.0 + clearance) / 85.0_f64.to_radians().sin() - 3.0 / 85.0_f64.to_radians().tan();
            let gap = nearest - (foot + beside);
            assert!((-0.03..0.1).contains(&gap), "{what}: {gap} from the wall");
            // Rows end one after the other round the corners of the clearance.
            let most = if shallow == ShallowPasses::Parallel {
                10
            } else {
                4
            };
            assert!(made.lifts <= most, "{what}: {} lifts", made.lifts);
        }
    }
    // Every face avoided leaves nothing.
    let surface = Surface::new(&mesh).unwrap();
    let avoid = Avoid {
        faces: &surface,
        clearance: 0.0,
    };
    let why = slope_finish_clear_of(&op, &surface, &ball(1, 6.0), Some(avoid)).unwrap_err();
    assert!(why.message.contains("nothing to cut"), "{}", why.message);
    let avoid = Avoid {
        faces: &surface,
        clearance: -1.0,
    };
    let why = slope_finish_clear_of(&op, &surface, &ball(1, 6.0), Some(avoid)).unwrap_err();
    assert!(why.message.contains("clearance"), "{}", why.message);
}

/// A clamp beside the block, no part of the bodies, up to Z 30.
#[test]
fn a_clamp_to_avoid_higher_than_the_retract_height_is_refused() {
    let surface = Surface::new(&block(6.0)).unwrap();
    let mut clamp = turned(&[(0.001, 30.0), (2.0, 30.0), (2.0, 0.0)], 24);
    for v in &mut clamp.vertices {
        v[0] += 12.0;
    }
    let clamp = Surface::new(&clamp).unwrap();
    let avoid = Avoid {
        faces: &clamp,
        clearance: 1.0,
    };
    let tool = ball(1, 6.0);
    let mut op = op(8.0, 0.0);
    op.floors = true;
    for retract in [13.0, 30.5] {
        op.heights.retract = retract;
        op.heights.clearance = 40.0;
        let why = slope_finish_clear_of(&op, &surface, &tool, Some(avoid)).unwrap_err();
        assert_eq!(
            why.message,
            "The faces to avoid reach up to the retract height with their clearance: raise it above them."
        );
    }
    op.heights.retract = 32.0;
    let made = slope_finish_clear_of(&op, &surface, &tool, Some(avoid)).unwrap();
    check_rapids(&made.toolpath, &op);
    let near = dug(&made.toolpath, &clamp, 3.0, 0.02 - 1.0);
    assert!(near.is_none(), "too near by {near:?}");
}

/// A ledge before a tall wall: a shank wider than the ball stays off the
/// wall, on the rows of the ledge as on the levels down the wall.
#[test]
fn a_wide_shank_stays_off_the_wall() {
    let mesh = drawn(
        &[(-10.0, 0.0), (0.0, 0.0), (0.0, -20.0), (20.0, -20.0)],
        0.0,
        10.0,
    );
    let surface = Surface::new(&mesh).unwrap();
    let mut op = op(0.0, -20.0);
    (op.floors, op.cusp) = (true, Some(0.1));
    let mut tool = ball(1, 2.0);
    (tool.flute_length, tool.length) = (4.0, 40.0);
    let held = |path: &Toolpath, tool: &Tool| {
        crate::ops::held_by_shank(&surface, tool, [0.0; 2], path).unwrap()
    };
    // How near the wall the tool comes, across the middle of it.
    let near = |path: &Toolpath| {
        let ends: Vec<P3> = path.moves.iter().map(Move::to).collect();
        let across = ends.windows(2).filter_map(|w| {
            let t = (5.0 - w[0][1]) / (w[1][1] - w[0][1]);
            let on = |k: usize| w[0][k] + (w[1][k] - w[0][k]) * t;
            ((0.0..=1.0).contains(&t) && on(2) < -6.0).then(|| on(0))
        });
        across.fold(f64::INFINITY, f64::min)
    };
    let path = slope_finish(&op, &surface, &tool).unwrap().toolpath;
    assert!((near(&path) - 1.0).abs() < 0.02, "{}", near(&path));
    assert_eq!(held(&path, &tool), 0.0);
    tool.shank = Some(crate::tool::Shank {
        diameter: 6.0,
        neck: None,
    });
    // The shank starts 4 mm over the tip, 3 mm wide and 0.2 clear.
    let path = slope_finish(&op, &surface, &tool).unwrap().toolpath;
    assert!(near(&path) > 3.19, "{}", near(&path));
    assert!(held(&path, &tool) > 1.0);
}

/// Typed under the top of the part, the Feed Height is no place to rapid
/// down to over it.
#[test]
fn no_rapid_goes_into_the_part_with_a_feed_height_below_its_top() {
    let (mesh, bottom) = dome();
    let surface = Surface::new(&mesh).unwrap();
    let tool = ball(1, 6.0);
    let cutter = SurfaceCutter::of_tool(&tool).unwrap();
    let mut op = op(-10.0, bottom);
    op.heights = Heights {
        clearance: 15.0,
        retract: 5.0,
        feed: Some(-8.0),
    };
    let rows = crate::ops::RasterOp {
        boundary: None,
        angle: 0.0,
        stepover: Some(2.0),
        top: op.top,
        bottom,
        heights: op.heights,
        stock_to_leave: 0.0,
        max_slope: None,
        cutting: cutting(),
        tolerance: None,
    };
    let slope = slope_finish(&op, &surface, &tool).unwrap().toolpath;
    let raster = crate::ops::raster(&rows, &surface, &tool).unwrap();
    for (name, path) in [("slope", slope), ("raster", raster)] {
        // The dome's top is cut, so the tool came down over it.
        assert!(places(&path, 0.5).iter().any(|p| p[2] > -1.0), "{name}");
        for m in &path.moves {
            if let Move::Rapid { to } = *m {
                let into = surface.rests_above(&cutter, xy(to), to[2] + 1e-6);
                assert!(!into, "{name}: a rapid to {to:?}");
            }
        }
    }
}

/// The most (mm) that the fast ways of `path` (over the cutting feed, and
/// the rapids) take off a whole block round `surface`, never roughed, and
/// where.
fn fast_through(
    path: &Toolpath,
    op: &SlopeOp,
    surface: &Surface,
    tool: &Tool,
    step: f64,
) -> (f64, P3) {
    use crate::stock::{Cutter, HeightMap};
    let (lo, hi) = surface.bounds();
    let block = crate::machine::Bounds {
        min: [lo[0] - 1.0, lo[1] - 1.0, op.bottom - 1.0],
        max: [hi[0] + 1.0, hi[1] + 1.0, op.top],
    };
    let mut stock = HeightMap::of_box(&block, step, 60_000_000);
    let cutter = Cutter::of(tool);
    let mut worst = (0.0, [0.0; 3]);
    let mut at: Option<P3> = None;
    for m in &path.moves {
        let to = m.to();
        if let Some(mut a) = at {
            let fast = match m {
                Move::Line { feed, .. } | Move::Arc { feed, .. } => *feed > op.cutting.feed,
                Move::Rapid { .. } => true,
            };
            for to in move_points(a, m, 1e-3) {
                let taken = stock.cut_line(&cutter, a, to);
                if fast && taken.depth > worst.0 {
                    worst = (taken.depth, taken.at.unwrap_or(to));
                }
                a = to;
            }
        }
        at = Some(to);
    }
    worst
}

/// The ways between the cuts that run fast take nothing off, neither the low
/// ones nor the rapids.
#[test]
fn the_low_ways_touch_no_stock() {
    let tool = ball(1, 6.0);
    let mut low = 0;
    for (name, (mesh, bottom)) in [("bowl", bowl()), ("hat", hat()), ("dome", dome())] {
        let surface = Surface::new(&mesh).unwrap();
        for shallow in [ShallowPasses::Scallop, ShallowPasses::Parallel] {
            let mut op = op(0.0, bottom);
            op.shallow = shallow;
            op.cusp = Some(0.05);
            op.fast_feed = Some(9000.0);
            let made = slope_finish(&op, &surface, &tool).unwrap();
            check_rapids(&made.toolpath, &op);
            low += made.low_lifts;
            let (deep, at) = fast_through(&made.toolpath, &op, &surface, &tool, 0.2);
            assert!(deep < 0.01, "{name}, {shallow:?}: {deep:.3} mm at {at:?}");
            // No way across is below the clamps' height.
            op.lowest_way = Some(-0.5);
            let over = slope_finish(&op, &surface, &tool).unwrap();
            let mut at: Option<P3> = None;
            for m in &over.toolpath.moves {
                let to = m.to();
                if let (Some(a), Move::Line { feed, .. }) = (at, m)
                    && *feed > op.cutting.feed
                    && dist2(xy(a), xy(to)) > 1e-9
                {
                    assert!(a[2].min(to[2]) >= -0.5 - 1e-9, "{a:?} {to:?}");
                }
                at = Some(to);
            }
        }
    }
    assert!(low > 0);
}

/// Over a face to avoid the stock still stands, a narrow one or a wide one:
/// the low ways touch none of it.
#[test]
fn the_low_ways_keep_off_what_stands_on_a_face_to_avoid() {
    let tool = ball(1, 6.0);
    let mut low = 0;
    for (name, (mesh, bottom)) in [("bowl", bowl()), ("dome", dome())] {
        let surface = Surface::new(&mesh).unwrap();
        for half in [1.0, 3.0, 7.0] {
            let patch = some_of(&mesh, |m| m[0].abs() < half && m[1].abs() < 2.0 * half);
            assert!(!patch.triangles.is_empty(), "{name}, {half}");
            let faces = Surface::new(&patch).unwrap();
            let mut op = op(0.0, bottom);
            op.cusp = Some(0.05);
            op.fast_feed = Some(9000.0);
            let avoid = Avoid {
                faces: &faces,
                clearance: 0.0,
            };
            let made = slope_finish_clear_of(&op, &surface, &tool, Some(avoid)).unwrap();
            check_rapids(&made.toolpath, &op);
            low += made.low_lifts;
            let (deep, at) = fast_through(&made.toolpath, &op, &surface, &tool, 0.2);
            assert!(deep < 0.01, "{name}, {half}: {deep:.3} mm at {at:?}");
        }
    }
    assert!(low > 0);
}

/// A round post in the middle, no part of the bodies: 16 mm across, its top
/// at Z 10.
fn post() -> TriMesh {
    turned(&[(0.001, 10.0), (8.0, 10.0), (8.0, 0.0)], 96)
}

/// A level plate of 40 mm at Z 0, the post on it.
fn plate() -> TriMesh {
    drawn(&[(-20.0, 0.0), (20.0, 0.0)], -20.0, 20.0)
}

/// The ground of the plate, the post avoided or not looked at.
fn ground_by_the_post<'a>(plate: &'a Surface, post: &'a Surface, avoided: bool) -> Ground<'a> {
    let grown = SurfaceCutter::of_tool(&ball(1, 6.0)).unwrap();
    let kept_off = avoided.then(|| KeptOff {
        faces: post,
        grown: grown.grown(OFF),
        off: OFF,
    });
    let grid = Grid::covering([-23.0; 2], [23.0; 2], 0.5).unwrap();
    Ground::new(
        plate,
        grown,
        0.0,
        kept_off,
        0.0,
        DEFAULT_SPLIT,
        [0.0, 90.0],
        false,
        1.0,
        false,
        0.35,
        None,
        None,
        grid,
    )
    .unwrap()
}

/// An arc bulges past the lines it stands for: not towards a clamp.
#[test]
fn no_arc_goes_nearer_to_the_faces_to_avoid() {
    let (plate, post) = (
        Surface::new(&plate()).unwrap(),
        Surface::new(&post()).unwrap(),
    );
    // The ball of 3 mm beside the post's 8 mm: a hair off it, and half a
    // millimetre.
    for (x, off) in [(11.002, false), (11.5, true)] {
        for avoided in [true, false] {
            let ground = ground_by_the_post(&plate, &post, avoided);
            let takes = ground.takes_an_arc([x, 0.0, 0.0], TOLERANCE);
            assert_eq!(takes, off || !avoided, "X{x}, avoided: {avoided}");
        }
    }
}

/// The low way from `from` to `to` on the plate cut as near to the post as
/// the tool's side comes: how high it is; none when there is none.
fn low_way_by_the_post(from: P2, to: P2, avoided: bool, within: Option<&Area>) -> Option<f64> {
    let tool = ball(1, 6.0);
    let (plate, post) = (
        Surface::new(&plate()).unwrap(),
        Surface::new(&post()).unwrap(),
    );
    let ground = ground_by_the_post(&plate, &post, avoided);
    let cutting = cutting();
    let mut b = PathBuilder::new();
    let mut around = 11.02;
    while around < 18.0 {
        b.rapid([around, 0.0, 15.0]);
        for k in 0..=96 {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / 96.0).sin_cos();
            b.line([around * cos, around * sin, 0.0], cutting.feed);
        }
        let end = b.at().unwrap();
        b.rapid([end[0], end[1], 15.0]);
        around += 0.3;
    }
    b.rapid([from[0], from[1], 15.0]);
    b.line([from[0], from[1], 0.0], cutting.plunge_feed);
    let mut maker = Maker {
        b,
        ground: &ground,
        heights: Heights {
            clearance: 25.0,
            retract: 15.0,
            feed: None,
        },
        cutting: &cutting,
        no_engagement_feed: cutting.feed,
        fast_feed: 9000.0,
        tolerance: TOLERANCE,
        been: Been::new(Cutter::of(&tool), [-26.0; 2], [26.0; 2], 0.346),
        lowest_way: f64::NEG_INFINITY,
        lifts: 0,
        low_lifts: 0,
        round: 0.6,
        off: Vec::new(),
        area: within,
    };
    maker.been.follow(maker.b.moves());
    maker.low_way([to[0], to[1], 0.0]).map(|(_, hop)| hop.z)
}

/// Beside a clamp the stock map lets anything stand in the tool's rim, half
/// a millimeter of the clamp too.
#[test]
fn a_low_way_does_not_cut_the_corner_of_a_clamp_or_of_the_boundary() {
    // Past the post's side: the tool's own side would be 0.5 mm into it.
    let past = ([-3.4, 10.5], [3.4, 10.5]);
    let clear = ([-3.4, 14.0], [3.4, 14.0]);
    // By the ground alone there is a way there, under the post's top.
    let low = low_way_by_the_post(past.0, past.1, false, None);
    assert!(low.is_some_and(|z| z < 10.0), "{low:?}");
    assert_eq!(low_way_by_the_post(past.0, past.1, true, None), None);
    // A Boundary drawn round the post, for the tool's center.
    let ring = Area::of_region(&Region::new(
        Contour::rectangle([-19.0, -19.0], [19.0, 19.0]),
        vec![Contour::circle([0.0, 0.0], 11.01)],
    ));
    assert_eq!(
        low_way_by_the_post(past.0, past.1, false, Some(&ring)),
        None
    );
    // Farther out it stays low.
    for (avoided, within) in [(true, None), (false, Some(&ring))] {
        let low = low_way_by_the_post(clear.0, clear.1, avoided, within);
        assert!(low.is_some_and(|z| z < 10.0), "{avoided}: {low:?}");
    }
}
