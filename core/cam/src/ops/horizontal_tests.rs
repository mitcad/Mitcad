// SPDX-License-Identifier: MIT
//! Horizontal finishing on synthetic parts (mitcad#6015): a block with two
//! pockets and a shelf at three heights after 3D roughing, a floor with a
//! fillet at its edge, a boundary and picked floors that limit it, a slot
//! the tool does not fit into, and the tools and values it refuses.

use super::*;
use crate::collision::TriMesh;
use crate::geom::Contour;
use crate::ops::roughing::{Roughing3dOp, roughing};
use crate::stock::{self, Cutter, HeightMap, RAPID_TOLERANCE};
use crate::tool::ToolShape;
use crate::toolpath::{Move, P3, move_points};

type Solid = (P3, P3);

/// A closed box between two corners, its triangles facing out.
fn cuboid(mesh: &mut TriMesh, (lo, hi): Solid) {
    let base = mesh.vertices.len() as u32;
    for i in 0..8 {
        mesh.vertices.push([
            if i & 1 == 1 { hi[0] } else { lo[0] },
            if i & 2 == 2 { hi[1] } else { lo[1] },
            if i & 4 == 4 { hi[2] } else { lo[2] },
        ]);
    }
    for q in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        mesh.triangles.push([base + q[0], base + q[1], base + q[2]]);
        mesh.triangles.push([base + q[0], base + q[2], base + q[3]]);
    }
}

fn mesh_of(solids: &[Solid]) -> TriMesh {
    let mut mesh = TriMesh::default();
    for s in solids {
        cuboid(&mut mesh, *s);
    }
    mesh
}

/// A rectangle in the plane: its lowest and highest corner.
type Rect = ([f64; 2], [f64; 2]);

/// The first pocket's floor at -6, the second's at -9 and the shelf at
/// -12, open on three sides, of [`block`].
const POCKET_A: Rect = ([5.0, 5.0], [25.0, 35.0]);
const POCKET_B: Rect = ([29.0, 8.0], [43.0, 32.0]);
const SHELF: Rect = ([48.0, 0.0], [60.0, 40.0]);
const TOP: f64 = -1.0;

/// A 60 x 40 block from -20 up to [`TOP`] with two pockets and a shelf, as
/// the solids that fill it.
fn block() -> Vec<Solid> {
    [
        ([0.0, 0.0], [5.0, 40.0], TOP),
        ([5.0, 0.0], [25.0, 5.0], TOP),
        (POCKET_A.0, POCKET_A.1, -6.0),
        ([5.0, 35.0], [25.0, 40.0], TOP),
        ([25.0, 0.0], [29.0, 40.0], TOP),
        ([29.0, 0.0], [43.0, 8.0], TOP),
        (POCKET_B.0, POCKET_B.1, -9.0),
        ([29.0, 32.0], [43.0, 40.0], TOP),
        ([43.0, 0.0], [48.0, 40.0], TOP),
        (SHELF.0, SHELF.1, -12.0),
    ]
    .map(|(lo, hi, z): ([f64; 2], [f64; 2], f64)| ([lo[0], lo[1], -20.0], [hi[0], hi[1], z]))
    .to_vec()
}

fn heights() -> Heights {
    Heights {
        clearance: 10.0,
        retract: 2.0,
        feed: None,
    }
}

fn cutting() -> Cutting {
    Cutting {
        spindle_rpm: 18000.0,
        feed: 1200.0,
        plunge_feed: 300.0,
        ramp_feed: None,
    }
}

fn finishing() -> HorizontalOp {
    HorizontalOp {
        boundary: None,
        floors: Vec::new(),
        stepover: None,
        direction: Direction::Climb,
        top: 0.0,
        bottom: -20.0,
        heights: heights(),
        stock_to_leave: 0.0,
        floor_stock: 0.0,
        cutting: cutting(),
        tolerance: None,
    }
}

fn rectangle((lo, hi): Rect) -> Region {
    Region::new(Contour::rectangle(lo, hi), Vec::new())
}

/// The points of the cuts at one height (from a point at it to another at
/// it), at most 0.1 mm apart.
fn level_points(p: &Toolpath) -> Vec<P3> {
    let mut out = Vec::new();
    let mut at: Option<P3> = None;
    for m in &p.moves {
        if let (Some(from), Move::Line { .. } | Move::Arc { .. }) = (at, m)
            && (from[2] - m.to()[2]).abs() < 1e-9
        {
            let mut prev = from;
            for q in move_points(from, m, 0.001) {
                let n = (((q[0] - prev[0]).hypot(q[1] - prev[1]) / 0.1).ceil() as usize).max(1);
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    out.push([
                        prev[0] + (q[0] - prev[0]) * t,
                        prev[1] + (q[1] - prev[1]) * t,
                        q[2],
                    ]);
                }
                prev = q;
            }
        }
        at = Some(m.to());
    }
    out
}

/// The heights cut at, highest first, each once.
fn levels(points: &[P3]) -> Vec<f64> {
    let mut out: Vec<f64> = points.iter().map(|p| p[2]).collect();
    out.sort_by(|a, b| b.total_cmp(a));
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    out
}

fn same_levels(found: &[f64], want: &[f64]) {
    assert!(
        found.len() == want.len() && found.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9),
        "cut at {found:?}, not {want:?}"
    );
}

/// How far `p` is from a rectangle seen from above; 0 inside.
fn off(p: [f64; 2], (lo, hi): Rect) -> f64 {
    let dx = (lo[0] - p[0]).max(p[0] - hi[0]).max(0.0);
    let dy = (lo[1] - p[1]).max(p[1] - hi[1]).max(0.0);
    dx.hypot(dy)
}

/// Cuts `stock` by a toolpath; no rapid takes anything off it.
fn cut(stock: &mut HeightMap, tool: &Tool, path: &Toolpath) {
    let cutter = Cutter::of(tool);
    let first = path.moves[0].to();
    let mut at = [first[0], first[1], 10.0];
    for m in &path.moves {
        let removed = stock.cut_move(&cutter, at, m);
        if matches!(m, Move::Rapid { .. }) {
            assert!(
                removed.iter().all(|r| !r.cut(RAPID_TOLERANCE)),
                "a rapid cuts at {m:?}"
            );
        }
        at = m.to();
    }
}

/// The block roughed with 0.5 mm left on its walls and floors, then its
/// level areas finished with 0.1 mm left on the walls: every area at its
/// own height, the tool never nearer a wall than the wall stock and as near
/// as that, the shelf's open edge run over by the tool's radius, and
/// nothing left on the floors nor cut into the part.
#[test]
fn every_level_area_of_a_block_is_finished_at_its_height() {
    let solids = block();
    let mesh = mesh_of(&solids);
    let surface = Surface::new(&mesh).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    let wall = 0.1;
    let rough = roughing(
        &Roughing3dOp {
            boundary: Some(rectangle(([-5.0, -5.0], [65.0, 45.0]))),
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -13.0,
                step_down: 6.0,
            },
            heights: heights(),
            stock_to_leave: 0.5,
            floor_stock: None,
            cutting: cutting(),
            entry: Entry::Plunge,
            adaptive: None,
            tolerance: None,
            stock_contours: None,
            stock_offset: None,
            fine_step_down: None,
            deep_first: false,
            wide_where_shallow: false,
        },
        &surface,
        &tool,
    )
    .unwrap();
    let mut op = finishing();
    op.stock_to_leave = wall;
    let done = horizontal(&op, &surface, &tool).unwrap();
    assert!(!done.left);
    let points = level_points(&done.toolpath);
    same_levels(&levels(&points), &[TOP, -6.0, -9.0, -12.0]);
    // Off every wall above the floor cut.
    let mut nearest = f64::INFINITY;
    for p in &points {
        for (lo, hi) in &solids {
            if hi[2] <= p[2] + 1e-9 {
                continue;
            }
            let d = off([p[0], p[1]], ([lo[0], lo[1]], [hi[0], hi[1]]));
            assert!(d >= 3.0 + wall - 1e-6, "{d} from a wall at {p:?}");
            nearest = nearest.min(d);
        }
    }
    assert!(
        nearest <= 3.0 + wall + 0.03,
        "the tool keeps {nearest} off the walls"
    );
    // Out over the shelf's open edge by the tool's radius (less twice the
    // tolerance and the margin).
    let out = points
        .iter()
        .filter(|p| (p[2] + 12.0).abs() < 1e-9)
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((62.9..=63.0).contains(&out), "the shelf run over to {out}");
    // What the two leave of the stock over the part.
    let grid = stock::Grid::covering([-4.0, -4.0], [64.0, 44.0], 0.5);
    let mut left = HeightMap::flat(grid, -20.0, 0.0);
    cut(&mut left, &tool, &rough);
    let node = |x: f64, y: f64| left.height_at(x, y).unwrap();
    assert!((node(15.0, 20.0) + 5.5).abs() < 1e-6, "roughed to 0.5 mm");
    cut(&mut left, &tool, &done.toolpath);
    let part = HeightMap::top_of_mesh(grid, -20.0, &mesh);
    let over = stock::remaining(&left, &part, 1e-3, 5.0);
    assert_eq!(over.gouge, 0.0, "{:?}", over.gouges);
    // Every floor bare, except along its walls (the wall stock and the
    // tool's round in the corners).
    let mut bare = 0;
    for (floor, z, sharp) in [
        (POCKET_A, -6.0, true),
        (POCKET_B, -9.0, true),
        (SHELF, -12.0, false),
        (([0.5, 0.5], [47.5, 4.5]), TOP, false),
    ] {
        let (lo, hi) = floor;
        // Where the tool's center goes in a closed pocket.
        let center = (
            [lo[0] + 3.0 + wall, lo[1] + 3.0 + wall],
            [hi[0] - 3.0 - wall, hi[1] - 3.0 - wall],
        );
        for j in 0..grid.ny {
            for i in 0..grid.nx {
                let q = [grid.x(i), grid.y(j)];
                let covered = if sharp {
                    off(q, center) <= 3.0 - 0.05
                } else {
                    off(q, floor) == 0.0 && (z == TOP || q[0] >= lo[0] + wall + 0.05)
                };
                if covered {
                    let h = left.at(i, j);
                    assert!((h - z).abs() <= 1e-6, "the floor at {z} is at {h} at {q:?}");
                    bare += 1;
                }
            }
        }
    }
    assert!(bare > 4000, "{bare} nodes looked at");
}

/// The floors' own stock to leave: finished, the floors keep it while the
/// walls keep theirs; roughed, the shelf keeps 0.2 mm and the walls 0.5.
#[test]
fn the_floors_keep_a_stock_to_leave_of_their_own() {
    let solids = [
        ([0.0, 0.0, -20.0], [20.0, 30.0, -4.0]),
        ([20.0, 0.0, -20.0], [40.0, 30.0, -12.0]),
    ];
    let surface = Surface::new(&mesh_of(&solids)).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    let mut op = finishing();
    op.floor_stock = 0.2;
    op.stock_to_leave = 0.3;
    let done = horizontal(&op, &surface, &tool).unwrap();
    let finished = level_points(&done.toolpath);
    same_levels(&levels(&finished), &[-3.8, -11.8]);
    let rough = roughing(
        &Roughing3dOp {
            boundary: Some(rectangle(([-6.0, -6.0], [46.0, 36.0]))),
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -12.5,
                step_down: 6.0,
            },
            heights: heights(),
            stock_to_leave: 0.5,
            floor_stock: Some(0.2),
            cutting: cutting(),
            entry: Entry::Plunge,
            adaptive: None,
            tolerance: None,
            stock_contours: None,
            stock_offset: None,
            fine_step_down: None,
            deep_first: false,
            wide_where_shallow: false,
        },
        &surface,
        &tool,
    )
    .unwrap();
    let roughed = level_points(&rough);
    for (points, wall) in [(&finished, 0.3), (&roughed, 0.5)] {
        let on_shelf = points
            .iter()
            .filter(|p| p[0] > 20.0 && p[0] < 40.0 && p[1] > 0.0 && p[1] < 30.0);
        let lowest = on_shelf.clone().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        assert!((lowest + 11.8).abs() < 1e-9, "the shelf cut to {lowest}");
        let near = on_shelf
            .filter(|p| p[2] < -4.5)
            .map(|p| p[0] - 23.0)
            .fold(f64::INFINITY, f64::min);
        assert!(
            near >= wall - 1e-6 && near <= wall + 0.03,
            "the wall keeps {near}, not {wall}"
        );
    }
}

/// A profile's top surface along Y from 0 to 30: a strip of two triangles
/// facing up for each two points of it (X growing).
fn swept(profile: &[[f64; 2]]) -> TriMesh {
    let mut mesh = TriMesh::default();
    for p in profile {
        mesh.vertices.push([p[0], 0.0, p[1]]);
        mesh.vertices.push([p[0], 30.0, p[1]]);
    }
    for k in 0..profile.len() as u32 - 1 {
        let (a, b) = (2 * k, 2 * k + 1);
        let (c, d) = (2 * k + 2, 2 * k + 3);
        mesh.triangles.push([a, c, d]);
        mesh.triangles.push([a, d, b]);
    }
    mesh
}

/// A floor at -10 from X 0 to 20, a 4 mm fillet at its edge up to a wall,
/// and the wall's level top at -2 from X 24 to 34: only the floor's level
/// part is cut, a flat end mill's rim up to where the fillet begins, a bull
/// nose as far as its corner has room in the fillet. Past the part's open
/// ends the center may go farther, as less of the tool is over the part
/// there (mitcad#6215): there and beside the part nothing is cut into it.
#[test]
fn only_the_level_part_of_a_floor_with_a_fillet_is_cut() {
    let mut profile = vec![[0.0, -10.0]];
    for k in 0..=32 {
        let t = f64::from(k) / 32.0 * std::f64::consts::FRAC_PI_2;
        profile.push([20.0 + 4.0 * t.sin(), -6.0 - 4.0 * t.cos()]);
    }
    profile.push([24.0, -2.0]);
    profile.push([34.0, -2.0]);
    let mesh = swept(&profile);
    let surface = Surface::new(&mesh).unwrap();
    let grid = stock::Grid::covering([-4.0, -4.0], [38.0, 34.0], 0.25);
    let part = HeightMap::top_of_mesh(grid, -20.0, &mesh);
    let mut tool = Tool::flat_end_mill(1, 6.0);
    // The bull nose's corner circle, 1 mm, inside the fillet's, 4 mm, both
    // 3 mm apart in height: its center no farther than the fillet's.
    for (corner, edge) in [(None, 17.0), (Some(1.0), 18.0)] {
        if let Some(corner_radius) = corner {
            tool.shape = ToolShape::BullNose { corner_radius };
        }
        let done = horizontal(&finishing(), &surface, &tool).unwrap();
        assert!(!done.left);
        let points = level_points(&done.toolpath);
        same_levels(&levels(&points), &[-2.0, -10.0]);
        let farthest = points
            .iter()
            .filter(|p| p[2] < -9.0 && (0.0..=30.0).contains(&p[1]))
            .map(|p| p[0])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            farthest <= edge + 1e-3 && farthest >= edge - 0.1,
            "corner {corner:?}: the center to {farthest}, not {edge}"
        );
        let mut left = HeightMap::flat(grid, -20.0, 0.0);
        cut(&mut left, &tool, &done.toolpath);
        let floor = left.height_at(10.0, 15.0).unwrap();
        assert!((floor + 10.0).abs() < 1e-6, "the floor is at {floor}");
        let over = stock::remaining(&left, &part, 1e-3, 5.0);
        assert_eq!(over.gouge, 0.0, "corner {corner:?}: {:?}", over.gouges);
        // The comparison does see a center that goes as far beside the part
        // as it may past the ends.
        let x = edge + 2.47;
        left.cut_line(&Cutter::of(&tool), [x, 10.0, -10.0], [x, 20.0, -10.0]);
        let over = stock::remaining(&left, &part, 1e-3, 5.0);
        assert!(over.gouge > 0.5, "corner {corner:?}: {}", over.gouge);
    }
}

/// The level strip along the top of a round is a piece of the round, not a
/// level area; the floor beside the round is one.
#[test]
fn a_rounds_top_is_no_level_area() {
    let mut profile = Vec::new();
    for k in 0..=51 {
        // An odd number of strips: the middle one is level.
        let t = std::f64::consts::PI * (1.0 - f64::from(k) / 51.0);
        profile.push([10.0 + 10.0 * t.cos(), -12.0 + 10.0 * t.sin()]);
    }
    profile.push([20.0, -12.0]);
    profile.push([40.0, -12.0]);
    let surface = Surface::new(&swept(&profile)).unwrap();
    assert!(surface.flats().len() >= 2, "the strip is level");
    let areas = surface.level_areas();
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert!((areas[0].z + 12.0).abs() < 1e-9);
}

/// A boundary round one pocket finishes that pocket alone, the tool's
/// center inside it; the block's top, which the boundary only touches,
/// is not brushed. A picked floor finishes that floor alone.
#[test]
fn a_boundary_or_a_picked_floor_limits_it_to_one_area() {
    let surface = Surface::new(&mesh_of(&block())).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    let mut op = finishing();
    op.boundary = Some(rectangle(POCKET_A));
    let done = horizontal(&op, &surface, &tool).unwrap();
    assert!(!done.left);
    let points = level_points(&done.toolpath);
    same_levels(&levels(&points), &[-6.0]);
    for p in &points {
        assert_eq!(off([p[0], p[1]], POCKET_A), 0.0, "outside at {p:?}");
    }
    let mut op = finishing();
    op.floors = vec![Floor {
        region: rectangle(SHELF),
        z: -12.0,
    }];
    let done = horizontal(&op, &surface, &tool).unwrap();
    let points = level_points(&done.toolpath);
    same_levels(&levels(&points), &[-12.0]);
    // A picked floor does not keep the center inside it: its open edges are
    // run over.
    assert!(points.iter().any(|p| p[0] > 62.9));
    // A boundary where nothing is level.
    let mut op = finishing();
    op.boundary = Some(rectangle(([70.0, 0.0], [80.0, 40.0])));
    let e = horizontal(&op, &surface, &tool).unwrap_err();
    assert!(e.message.contains("no level area"), "{e}");
}

/// A slot narrower than the tool is left as it is and said; alone, the
/// operation is refused. A shelf narrower than the tool's radius beside a
/// wall is finished from over its open edge.
#[test]
fn a_slot_narrower_than_the_tool_is_left_and_a_narrow_shelf_is_not() {
    let slotted = [
        ([0.0, 0.0, -20.0], [20.0, 30.0, -1.0]),
        // The slot, closed at its ends.
        ([20.0, 0.0, -20.0], [25.0, 3.0, -1.0]),
        ([20.0, 3.0, -20.0], [25.0, 27.0, -6.0]),
        ([20.0, 27.0, -20.0], [25.0, 30.0, -1.0]),
        ([25.0, 0.0, -20.0], [45.0, 30.0, -1.0]),
        // The narrow shelf.
        ([45.0, 0.0, -20.0], [46.5, 30.0, -10.0]),
    ];
    let surface = Surface::new(&mesh_of(&slotted)).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    let mut op = finishing();
    let done = horizontal(&op, &surface, &tool).unwrap();
    assert!(done.left, "the slot is left");
    let points = level_points(&done.toolpath);
    same_levels(&levels(&points), &[-1.0, -10.0]);
    let nearest = points
        .iter()
        .filter(|p| p[2] < -9.0 && p[1] > 5.0 && p[1] < 25.0)
        .map(|p| p[0])
        .fold(f64::INFINITY, f64::min);
    assert!(
        (48.0 - 1e-6..48.03).contains(&nearest),
        "the shelf from {nearest}"
    );
    op.floors = vec![Floor {
        region: rectangle(([20.0, 3.0], [25.0, 27.0])),
        z: -6.0,
    }];
    let e = horizontal(&op, &surface, &tool).unwrap_err();
    assert!(e.message.contains("does not fit"), "{e}");
}

/// A ball end mill, a bull nose without a flat, passes wider than the
/// flat, a stock to leave below zero and a part without level areas are
/// refused in words.
#[test]
fn it_refuses_round_ends_and_parts_without_level_areas() {
    let surface = Surface::new(&mesh_of(&block())).unwrap();
    let mut tool = Tool::flat_end_mill(1, 6.0);
    let op = finishing();
    tool.shape = ToolShape::BallEndMill;
    let e = horizontal(&op, &surface, &tool).unwrap_err();
    assert!(e.message.contains("flat or bull nose end mill"), "{e}");
    tool.shape = ToolShape::BullNose { corner_radius: 3.0 };
    let e = horizontal(&op, &surface, &tool).unwrap_err();
    assert!(e.message.contains("round like a ball"), "{e}");
    tool.shape = ToolShape::BullNose { corner_radius: 1.0 };
    let mut wide = finishing();
    wide.stepover = Some(5.0);
    let e = horizontal(&wide, &surface, &tool).unwrap_err();
    assert!(e.message.contains("stepover"), "{e}");
    tool.shape = ToolShape::FlatEndMill;
    let mut below = finishing();
    below.floor_stock = -0.1;
    let e = horizontal(&below, &surface, &tool).unwrap_err();
    assert!(e.message.contains("zero or more"), "{e}");
    let slope = Surface::new(&swept(&[[0.0, -10.0], [30.0, -5.0]])).unwrap();
    let e = horizontal(&op, &slope, &tool).unwrap_err();
    assert!(e.message.contains("no level areas"), "{e}");
}
