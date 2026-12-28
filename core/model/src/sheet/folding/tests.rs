// SPDX-License-Identifier: MIT
//! The stages of sheets built by hand (mitcad#6759): their ends against the
//! flat and the folded sheet the development gives, the volume between them
//! against the bend's formula, the collision of a sheet that hits itself at
//! an angle worked out here on its own, and the work of a slider's step.
//! Real bodies are covered by `cli.sheet_folding`.

use std::f64::consts::FRAC_PI_2;
use std::time::Duration;

use super::*;
use crate::ids::ComponentUid;
use crate::sheet::folded::develop::reconfigure;
use crate::sheet::folded::generated;
use mitcad_test_time::ThreadClock;
use mitcad_vec3::dot;

type P2 = [f64; 2];

/// How near the ends lie to the flat pattern and the part (mm).
const EXACT: f64 = 1e-6;

/// A sheet put together flat: panels joined by bends, each panel's chart
/// with its outline.
struct Blank {
    thickness: f64,
    k: f64,
    charts: Vec<SheetPatch>,
    bends: Vec<BendDomain>,
    joins: Vec<ShapePort>,
}

fn panel_id(feature: u64) -> PanelId {
    PanelId {
        feature: FeatureUid(feature),
        slot: 0,
    }
}

fn bend_id(feature: u64) -> BendId {
    BendId {
        feature: FeatureUid(feature),
        slot: 0,
    }
}

/// A closed outline of lines, counter-clockwise, its sides numbered from
/// `slot`.
fn outline(feature: u64, slot: u32, points: &[P2]) -> MaterialLoop {
    MaterialLoop {
        edges: (0..points.len())
            .map(|i| MaterialEdge {
                piece: generated(FeatureUid(feature), slot + i as u32),
                curve: BoundedCurve2::from_geometry(SegmentGeometry::Line {
                    start: points[i],
                    end: points[(i + 1) % points.len()],
                })
                .unwrap(),
            })
            .collect(),
    }
}

fn rectangle(feature: u64, slot: u32, width: f64, height: f64) -> MaterialLoop {
    outline(
        feature,
        slot,
        &[[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]],
    )
}

fn hole(feature: u64, slot: u32, center: P2, radius: f64) -> MaterialLoop {
    MaterialLoop {
        edges: vec![MaterialEdge {
            piece: generated(FeatureUid(feature), slot),
            curve: BoundedCurve2::from_geometry(SegmentGeometry::Circle {
                center,
                radius,
                start: 0.0,
            })
            .unwrap(),
        }],
    }
}

impl Blank {
    /// The base in the plane z = 0, its front up and its material below.
    fn new(thickness: f64, k: f64, points: &[P2]) -> Self {
        Self {
            thickness,
            k,
            charts: vec![SheetPatch {
                domain: SheetDomainRef::Panel(panel_id(3)),
                regions: vec![MaterialRegion {
                    loops: vec![outline(3, 0, points)],
                }],
                embedding: SheetEmbedding::Plane {
                    front_frame: SketchFrame::XY,
                    front_to_back_sign: MaterialParity::Negative,
                },
            }],
            bends: Vec::new(),
            joins: Vec::new(),
        }
    }

    fn side(&self, domain: SheetDomainRef, side: usize) -> ShapePortSide {
        let patch = self.charts.iter().find(|p| p.domain == domain).unwrap();
        let edge = &patch.regions[0].loops[0].edges[side];
        let (a, b) = edge.curve.ends().unwrap();
        ShapePortSide {
            boundary: BoundaryPieceRef {
                domain,
                piece: edge.piece.clone(),
            },
            span: edge.curve.range,
            axial: AxialMap {
                offset: a[1],
                scale: b[1] - a[1],
            },
        }
    }

    fn join(&mut self, a: (SheetDomainRef, usize), b: (SheetDomainRef, usize)) {
        let port = ShapePort {
            token: self.joins.len() as u32,
            axial_interval: ParamSpan {
                first: 0.0,
                last: 1.0,
            },
            first: self.side(a.0, a.1),
            second: self.side(b.0, b.1),
        };
        self.joins.push(port);
    }

    /// A wall `length` long bent by `degrees` (positive: towards the back)
    /// at the side `side` of the wall `on`, as the feature `feature`.
    fn flange(
        &mut self,
        feature: u64,
        on: u64,
        side: usize,
        degrees: f64,
        radius: f64,
        length: f64,
    ) {
        let base = SheetDomainRef::Panel(panel_id(on));
        let patch = self.charts.iter().find(|p| p.domain == base).unwrap();
        let (from, to) = patch.regions[0].loops[0].edges[side].curve.ends().unwrap();
        let SheetEmbedding::Plane {
            front_frame: frame, ..
        } = &patch.embedding
        else {
            panic!("a flat wall")
        };
        let width = (to[0] - from[0]).hypot(to[1] - from[1]);
        let along = [(to[0] - from[0]) / width, (to[1] - from[1]) / width];
        let vector = |v: P2| add(scale(frame.x_axis, v[0]), scale(frame.y_axis, v[1]));
        let (x_axis, y_axis) = (vector([along[1], -along[0]]), vector(along));
        let start = frame.point(from);
        let angle = degrees.to_radians();
        let neutral_radius = radius + self.k * self.thickness;
        let allowance = neutral_radius * angle.abs();
        let plane = |origin: V3| SheetEmbedding::Plane {
            front_frame: SketchFrame {
                origin,
                x_axis,
                y_axis,
            },
            front_to_back_sign: MaterialParity::Negative,
        };
        let (bend, wall) = (
            SheetDomainRef::Bend(bend_id(feature)),
            SheetDomainRef::Panel(panel_id(feature)),
        );
        self.charts.push(SheetPatch {
            domain: bend,
            regions: vec![MaterialRegion {
                loops: vec![rectangle(feature, 10, allowance, width)],
            }],
            embedding: plane(start),
        });
        self.charts.push(SheetPatch {
            domain: wall,
            regions: vec![MaterialRegion {
                loops: vec![rectangle(feature, 0, length, width)],
            }],
            embedding: plane(add(start, scale(x_axis, allowance))),
        });
        self.join((base, side), (bend, 3));
        self.join((bend, 1), (wall, 3));
        let dummy = BoundaryPieceRef {
            domain: wall,
            piece: generated(FeatureUid(feature), 3),
        };
        self.bends.push(BendDomain {
            id: bend_id(feature),
            stationary: dummy.clone(),
            moving: dummy,
            // Its place is worked out when it is folded.
            folded_embedding: CylinderEmbedding {
                centre: [0.0; 3],
                axis: [0.0, 1.0, 0.0],
                radial_start: [0.0, 0.0, 1.0],
                angular_direction: [1.0, 0.0, 0.0],
                inside_radius: radius,
                neutral_radius,
                angle_extent: angle.abs(),
                inner_is_front: angle < 0.0,
            },
            signed_angle: angle,
            k_factor: self.k,
            radius,
            allowance,
            axial_interval: ParamSpan {
                first: 0.0,
                last: width,
            },
            rules: FeatureUid(1),
            rules_version: String::new(),
            lattice: None,
        });
    }

    fn cut(&mut self, domain: SheetDomainRef, l: MaterialLoop) {
        let patch = self.charts.iter_mut().find(|p| p.domain == domain).unwrap();
        patch.regions[0].loops.push(l);
    }

    fn sheet(self) -> Sheet {
        let flat = state(self.charts, self.bends, self.joins);
        let mut folded = flat.clone();
        let all: BTreeMap<BendId, bool> = flat.bends.iter().map(|b| (b.id, false)).collect();
        reconfigure(&mut folded, self.thickness, panel_id(3), &all).unwrap();
        let mut again = folded.clone();
        let all: BTreeMap<BendId, bool> = flat.bends.iter().map(|b| (b.id, true)).collect();
        reconfigure(&mut again, self.thickness, panel_id(3), &all).unwrap();
        Sheet {
            thickness: self.thickness,
            folded,
            flat: again,
        }
    }
}

fn state(charts: Vec<SheetPatch>, bends: Vec<BendDomain>, joins: Vec<ShapePort>) -> SheetState {
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(FeatureUid(3), 0),
        owner: ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: FeatureUid(1),
        rules_version: String::new(),
        panels: Vec::new(),
        charts,
        bends,
        joins,
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    }
}

struct Sheet {
    thickness: f64,
    folded: SheetState,
    flat: SheetState,
}

impl Sheet {
    fn plan(&self, order: &[u64]) -> FoldingPlan {
        let order: Vec<BendId> = order.iter().map(|f| bend_id(*f)).collect();
        FoldingPlan::new(&Source {
            state: &self.folded,
            thickness: self.thickness,
            developed: &self.flat,
            stationary: panel_id(3),
            angles: self
                .folded
                .bends
                .iter()
                .map(|b| (b.id, b.signed_angle))
                .collect(),
            order: &order,
            picked: None,
        })
        .unwrap()
    }
}

/// An L: a 30 x 20 base with a wall up at its right side.
fn l_sheet() -> Sheet {
    let mut blank = Blank::new(
        2.0,
        0.3,
        &[[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0]],
    );
    blank.flange(4, 3, 1, -90.0, 3.0, 15.0);
    blank.sheet()
}

/// A U with a hole over its right bend.
fn u_sheet() -> Sheet {
    let mut blank = Blank::new(
        1.5,
        0.44,
        &[[0.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0]],
    );
    blank.flange(4, 3, 1, -90.0, 2.0, 20.0);
    blank.flange(5, 3, 3, -90.0, 2.0, 20.0);
    let bend = SheetDomainRef::Bend(bend_id(4));
    let middle = blank.bends[0].allowance / 2.0;
    blank.cut(bend, hole(4, 30, [middle, 15.0], middle * 0.8));
    blank.sheet()
}

/// A tray whose corners are cut out as a corner relief does.
fn box_sheet() -> Sheet {
    let mut blank = Blank::new(
        1.0,
        0.44,
        &[
            [4.0, 0.0],
            [56.0, 0.0],
            [56.0, 4.0],
            [60.0, 4.0],
            [60.0, 36.0],
            [56.0, 36.0],
            [56.0, 40.0],
            [4.0, 40.0],
            [4.0, 36.0],
            [0.0, 36.0],
            [0.0, 4.0],
            [4.0, 4.0],
        ],
    );
    for (feature, side) in [(4, 0), (5, 3), (6, 6), (7, 9)] {
        blank.flange(feature, 3, side, -90.0, 1.5, 12.0);
    }
    blank.sheet()
}

/// A board carton: four walls in a row with a glue flap, a bottom flap on
/// each wall, creased with almost no radius.
fn carton() -> Sheet {
    let mut blank = Blank::new(
        1.5,
        0.5,
        &[[0.0, 0.0], [60.0, 0.0], [60.0, 90.0], [0.0, 90.0]],
    );
    let r = 0.05;
    blank.flange(4, 3, 1, 90.0, r, 40.0);
    blank.flange(5, 4, 1, 90.0, r, 60.0);
    blank.flange(6, 5, 1, 90.0, r, 40.0);
    blank.flange(7, 6, 1, 80.0, r, 10.0);
    blank.flange(8, 3, 0, 90.0, r, 18.0);
    blank.flange(9, 4, 0, 90.0, r, 18.0);
    blank.flange(10, 5, 0, 90.0, r, 18.0);
    blank.flange(11, 6, 0, 90.0, r, 18.0);
    blank.sheet()
}

fn progress(share: f64) -> Progress {
    Progress {
        share,
        together: false,
    }
}

fn together(share: f64) -> Progress {
    Progress {
        share,
        together: true,
    }
}

/// The most the stage's faces lie off a sheet's, over points of every
/// domain's outline and through the thickness.
fn off(stage: &Stage<'_>, sheet: &SheetState, thickness: f64) -> f64 {
    let mut most = 0.0_f64;
    for patch in &sheet.charts {
        for edge in patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            for at in mesh::curve_points(&edge.curve).unwrap() {
                for depth in [0.0, thickness / 3.0, thickness] {
                    let own = stage.chart_point(patch.domain, at, depth).unwrap();
                    let there = chart_point(&patch.embedding, at, depth, thickness);
                    most = most.max(distance(own, there));
                }
            }
        }
    }
    most
}

/// The drawing's points lie where their material does, its triangles face
/// out and its area at 0 is the flat pattern's.
fn drawn_right(plan: &FoldingPlan, sheet: &Sheet) {
    for share in [0.0, 0.17, 0.5, 0.83, 1.0] {
        let stage = plan.stage(progress(share));
        let drawn = stage.drawn();
        let mut inward = 0;
        for t in &plan.mesh().triangles {
            let [a, b, c] = t.map(|i| drawn.points[i as usize]);
            let normal = cross(sub(b, a), sub(c, a));
            let told = drawn.normals[t[0] as usize];
            if dot(normal, told) < -1e-9 {
                inward += 1;
            }
        }
        assert_eq!(inward, 0, "triangles facing in at {share}");
    }
    let start = plan.stage(progress(0.0));
    let volume: f64 = (0..plan.domains.len())
        .map(|i| plan.mesh().volume_of(&start, i))
        .sum();
    let area: f64 = plan.domains.iter().map(|d| d.area).sum();
    // (A round hole is drawn as a polygon.)
    assert!((volume / sheet.thickness - area).abs() < 1e-3 * area);
}

#[test]
fn both_ends_are_the_flat_pattern_and_the_part() {
    for (name, sheet, order) in [
        ("L", l_sheet(), vec![4]),
        ("U", u_sheet(), vec![5, 4]),
        ("box with corner reliefs", box_sheet(), vec![4, 6, 5, 7]),
        ("board carton", carton(), vec![7, 11, 4, 8, 5, 9, 6, 10]),
    ] {
        let plan = sheet.plan(&order);
        let t = sheet.thickness;
        assert_eq!(plan.steps.len(), order.len(), "{name}");
        for at in [progress(0.0), together(0.0)] {
            assert!(off(&plan.stage(at), &sheet.flat, t) < EXACT, "{name} flat");
        }
        for at in [progress(1.0), together(1.0)] {
            let most = off(&plan.stage(at), &sheet.folded, t);
            assert!(most < EXACT, "{name} finished: {most}");
        }
        // Nothing jumps beside either end.
        for at in [progress, together] {
            assert!(off(&plan.stage(at(1e-8)), &sheet.flat, t) < 1e-4, "{name}");
            assert!(
                off(&plan.stage(at(1.0 - 1e-8)), &sheet.folded, t) < 1e-4,
                "{name}"
            );
        }
        drawn_right(&plan, &sheet);
    }
}

/// The folds go one after the other in the order given, each from 0 to its
/// angle in its own part of the way; together all at once.
#[test]
fn folds_turn_in_their_order() {
    let sheet = box_sheet();
    let plan = sheet.plan(&[6, 4, 7, 5]);
    let share_of = |at: Progress, feature: u64| {
        let i = plan
            .folds
            .iter()
            .position(|f| f.bend == Some(bend_id(feature)))
            .unwrap();
        plan.shares(at)[i]
    };
    let at = progress(0.375);
    assert_eq!([6, 4, 7, 5].map(|f| share_of(at, f)), [1.0, 0.5, 0.0, 0.0]);
    assert_eq!(plan.step_at(at), Some((1, 0.5)));
    assert_eq!(
        [6, 4, 7, 5].map(|f| share_of(together(0.375), f)),
        [0.375; 4]
    );
    assert_eq!(plan.step_at(together(0.375)), None);
    // Where a step ends it is the one told, not the next.
    assert_eq!(plan.step_at(progress(0.5)), Some((1, 1.0)));
    assert_eq!(plan.step_at(progress(0.0)), Some((0, 0.0)));
    assert_eq!(plan.step_at(progress(1.0)), Some((3, 1.0)));
    let numbers: Vec<Option<usize>> = [6, 4, 7, 5]
        .iter()
        .map(|f| {
            plan.folds
                .iter()
                .find(|x| x.bend == Some(bend_id(*f)))
                .unwrap()
                .number
        })
        .collect();
    assert_eq!(numbers, [Some(1), Some(2), Some(3), Some(4)]);
    // A fold by its number and a share of its angle.
    let step = plan.step_of(3).unwrap();
    assert_eq!(plan.step_at(plan.progress_in(step, 0.25)), Some((2, 0.25)));
}

/// Between its ends a stage's volume is the part's but for what the bends'
/// own curvature gives: a bend's strip is `BA · width · t · (1 + s (t/2 -
/// Kt) / Rn)`.
#[test]
fn a_stages_volume_differs_only_by_the_bends_method() {
    for (sheet, order) in [
        (l_sheet(), vec![4]),
        (box_sheet(), vec![4, 5, 6, 7]),
        (carton(), vec![4, 5, 6, 7, 8, 9, 10, 11]),
    ] {
        let plan = sheet.plan(&order);
        let t = sheet.thickness;
        let panels: f64 = sheet
            .folded
            .charts
            .iter()
            .filter(|p| matches!(p.domain, SheetDomainRef::Panel(_)))
            .map(|p| region_area(&p.regions[0]).unwrap())
            .sum();
        // The part's by the rings its bends are.
        let rings: f64 = sheet
            .folded
            .bends
            .iter()
            .map(|b| {
                let width = b.axial_interval.last;
                let (r, o) = (b.radius, b.radius + t);
                b.signed_angle.abs() / 2.0 * (o * o - r * r) * width
            })
            .sum();
        let strips: f64 = sheet
            .folded
            .bends
            .iter()
            .map(|b| b.allowance * b.axial_interval.last)
            .sum();
        let part = panels * t + rings;
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b;
        assert!(near(plan.stage(progress(1.0)).volume(), part));
        assert!(near(
            plan.stage(progress(0.0)).volume(),
            (panels + strips) * t
        ));
        for share in [0.1, 0.4, 0.77] {
            let explained: f64 = sheet
                .folded
                .bends
                .iter()
                .map(|b| {
                    let own = b.allowance * b.axial_interval.last * t;
                    let radius = b.radius + b.k_factor * t;
                    own * (t / 2.0 - b.k_factor * t) / radius * (1.0 - share)
                })
                .sum();
            let volume = plan.stage(together(share)).volume();
            assert!(
                near(volume, part - explained),
                "{volume} {part} {explained}"
            );
        }
    }
}

/// Half folded, a bend's neutral surface is as long as its flat strip and
/// the wall beyond it stands at half the angle.
#[test]
fn a_bend_keeps_its_developed_length() {
    let sheet = l_sheet();
    let plan = sheet.plan(&[4]);
    let stage = plan.stage(progress(0.5));
    let bend = &sheet.folded.bends[0];
    let neutral = bend.k_factor * 2.0;
    let at = |u: f64| {
        stage
            .chart_point(SheetDomainRef::Bend(bend.id), [u, 5.0], neutral)
            .unwrap()
    };
    let n = 2000;
    let length: f64 = (0..n)
        .map(|k| {
            let u = |k: usize| bend.allowance * k as f64 / n as f64;
            distance(at(u(k)), at(u(k + 1)))
        })
        .sum();
    assert!((length - bend.allowance).abs() < 1e-6);
    let wall = SheetDomainRef::Panel(panel_id(4));
    let (a, b) = (
        stage.chart_point(wall, [0.0, 0.0], 0.0).unwrap(),
        stage.chart_point(wall, [15.0, 0.0], 0.0).unwrap(),
    );
    let s = 15.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!(distance(sub(b, a), [s, 0.0, s]) < 1e-9);
}

/// A base 100 long with a wall 30 high whose lip, turned in by 150 degrees
/// first, comes down on the base while the wall is folded up.
fn curling() -> Sheet {
    let mut blank = Blank::new(
        1.0,
        0.4,
        &[[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [0.0, 20.0]],
    );
    blank.flange(4, 3, 1, -90.0, 2.0, 30.0);
    blank.flange(5, 4, 1, -150.0, 2.0, 60.0);
    blank.sheet()
}

/// The height of the lip's front corner over the base when the wall has
/// made the share `s` of its 90 degrees, from the bends' own circles in the
/// plane across them.
fn lip_height(s: f64) -> f64 {
    let (r, kt) = (2.0, 0.4);
    let wide = (r + kt) / s - kt;
    let wall = FRAC_PI_2 * s;
    let lip = wall + 150.0_f64.to_radians();
    // Up the first bend, up the wall, round the second bend, along the lip.
    wide * (1.0 - wall.cos()) + 30.0 * wall.sin() + r * (wall.cos() - lip.cos()) + 60.0 * lip.sin()
}

#[test]
fn a_lip_that_comes_down_on_its_base_is_found() {
    let plan = curling().plan(&[5, 4]);
    let (mut up, mut down) = (0.1, 1.0);
    assert!(lip_height(up) > 0.0 && lip_height(down) < 0.0);
    for _ in 0..60 {
        let middle = (up + down) / 2.0;
        if lip_height(middle) > 0.0 {
            up = middle;
        } else {
            down = middle;
        }
    }
    let found = plan
        .first_collision(progress(1.0), &|| false)
        .unwrap()
        .expect("the lip meets the base");
    let (step, share) = found.step.unwrap();
    assert_eq!(step, 1, "the second fold");
    let fold = &plan.folds[plan.steps[step].folds[0]];
    assert_eq!(fold.number, Some(2));
    let (angle, expected) = (90.0 * share, 90.0 * up);
    assert!((angle - expected).abs() < 0.1, "{angle} is not {expected}");
    let mut walls = found.places.map(|p| p.domain);
    walls.sort();
    let mut met = [panel_id(3), panel_id(5)].map(SheetDomainRef::Panel);
    met.sort();
    assert_eq!(walls, met);
    // Just before it nothing meets.
    let before = plan.progress_in(1, share - 0.01);
    assert_eq!(plan.first_collision(before, &|| false).unwrap(), None);
    // Folded all at once it meets too, somewhere else on the way.
    let all = plan.first_collision(together(1.0), &|| false).unwrap();
    assert!(all.is_some_and(|c| c.step.is_none() && c.progress.share > 0.3));
    // A search given up says so.
    assert!(plan.first_collision(progress(1.0), &|| true).is_err());
}

#[test]
fn sheets_that_pass_themselves_meet_nothing() {
    // A hem pressed flat: its walls lie on each other at the end.
    let mut hem = Blank::new(
        1.0,
        0.4,
        &[[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]],
    );
    hem.flange(4, 3, 1, -180.0, 0.01, 10.0);
    // Walls side by side on one edge, with no gap between them.
    let mut row = Blank::new(
        1.0,
        0.4,
        &[
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 10.0],
            [40.0, 20.0],
            [0.0, 20.0],
        ],
    );
    row.flange(4, 3, 1, -90.0, 1.0, 10.0);
    row.flange(5, 3, 2, -90.0, 1.0, 10.0);
    for (name, sheet, order) in [
        ("L", l_sheet(), vec![4]),
        ("U", u_sheet(), vec![4, 5]),
        ("box", box_sheet(), vec![4, 5, 6, 7]),
        ("hem", hem.sheet(), vec![4]),
        ("row", row.sheet(), vec![4, 5]),
    ] {
        let plan = sheet.plan(&order);
        for way in [progress(1.0), together(1.0)] {
            let found = plan.first_collision(way, &|| false).unwrap();
            assert_eq!(found, None, "{name}");
        }
    }
}

/// Rolled and formed faces: both ends are the flat layout and the finished
/// face, and the area drawn at 0 is the chart's.
#[test]
fn curved_faces_roll_from_their_flat_layout() {
    let cylinder = SheetEmbedding::Cylinder(CylinderEmbedding {
        centre: [5.0, 0.0, 40.0],
        axis: [0.0, 1.0, 0.0],
        radial_start: [0.0, 0.0, -1.0],
        angular_direction: [-1.0, 0.0, 0.0],
        inside_radius: 30.0,
        neutral_radius: 30.8,
        angle_extent: 2.0,
        inner_is_front: true,
    });
    let cone = SheetEmbedding::Cone(ConeEmbedding {
        apex: [0.0, 0.0, 0.0],
        axis: [0.0, 0.0, 1.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 1.0, 0.0],
        half_angle: 0.5,
        neutral_depth: 0.8,
        angle_extent: 1.6,
        inner_is_front: false,
    });
    let straight = |start, end, from, to| RolledPiece {
        start,
        end,
        centre: None,
        sweep: 0.0,
        from,
        to,
    };
    let arc = FRAC_PI_2 * 5.8;
    let roll = SheetEmbedding::Rolled(RolledEmbedding {
        centre: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 1.0, 0.0],
        angle_extent: 1.0,
        neutral_radius: 105.0,
        pieces: vec![
            straight([100.0, 0.0], [100.0, 20.0], 0.0, 20.0),
            RolledPiece {
                start: [100.0, 20.0],
                end: [105.0, 25.0],
                centre: Some([105.0, 20.0]),
                sweep: -FRAC_PI_2,
                from: 20.0,
                to: 20.0 + arc,
            },
            straight([105.0, 25.0], [120.0, 25.0], 20.0 + arc, 35.0 + arc),
        ],
        // Away from the arc's centre: its inside is the front.
        material_left: true,
        k_factor: 0.4,
        path: Vec::new(),
        opened: Vec::new(),
    });
    // The cone's chart lies between two radii about its apex.
    let sector: Vec<P2> = {
        let at = |radius: f64, angle: f64| [radius * angle.cos(), radius * angle.sin()];
        let n = 24;
        let angle = |k: usize| 1.6 * k as f64 / n as f64;
        (0..=n)
            .map(|k| at(60.0, angle(k)))
            .chain((0..=n).rev().map(|k| at(30.0, angle(k))))
            .collect()
    };
    let sheet_of = |points: &[P2]| {
        vec![MaterialRegion {
            loops: vec![outline(3, 0, points)],
        }]
    };
    let box_of = |w: f64, h: f64| sheet_of(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
    for (name, embedding, regions, steps) in [
        ("cylinder", cylinder, box_of(61.6, 25.0), 1),
        ("cone", cone, sheet_of(&sector), 1),
        ("roll", roll, box_of(105.0, 35.0 + arc), 2),
    ] {
        let folded = state(
            vec![SheetPatch {
                domain: SheetDomainRef::Panel(panel_id(3)),
                regions,
                embedding,
            }],
            Vec::new(),
            Vec::new(),
        );
        let flat = curved::developed(&folded, panel_id(3), 2.0, None)
            .unwrap()
            .unwrap();
        let sheet = Sheet {
            thickness: 2.0,
            folded,
            flat,
        };
        let plan = sheet.plan(if name == "roll" { &[3] } else { &[] });
        assert_eq!(plan.steps.len(), steps, "{name}");
        let start = off(&plan.stage(progress(0.0)), &sheet.flat, 2.0);
        let end = off(&plan.stage(progress(1.0)), &sheet.folded, 2.0);
        assert!(start < EXACT && end < EXACT, "{name}: {start} {end}");
        drawn_right(&plan, &sheet);
    }
}

/// Two bends on one line that hold the same two walls (the flange's edge
/// cut away between them) turn together: neither turns alone.
#[test]
fn bends_on_one_line_turn_together() {
    let mut blank = Blank::new(
        1.0,
        0.4,
        &[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 8.0],
            [30.0, 12.0],
            [30.0, 20.0],
            [0.0, 20.0],
        ],
    );
    blank.flange(4, 3, 1, -90.0, 2.0, 15.0);
    blank.flange(5, 3, 3, -90.0, 2.0, 15.0);
    // One wall over both bends, in the place of their own two.
    let wall = SheetDomainRef::Panel(panel_id(4));
    let other = SheetDomainRef::Panel(panel_id(5));
    blank.charts.retain(|p| p.domain != other);
    let patch = blank.charts.iter_mut().find(|p| p.domain == wall).unwrap();
    patch.regions[0].loops = vec![outline(
        4,
        0,
        &[
            [15.0, 0.0],
            [15.0, 20.0],
            [0.0, 20.0],
            [0.0, 12.0],
            [0.0, 8.0],
            [0.0, 0.0],
        ],
    )];
    blank.joins.retain(|j| {
        [&j.first, &j.second]
            .iter()
            .all(|s| s.boundary.domain != wall && s.boundary.domain != other)
    });
    blank.join((SheetDomainRef::Bend(bend_id(4)), 1), (wall, 4));
    blank.join((SheetDomainRef::Bend(bend_id(5)), 1), (wall, 2));
    let sheet = blank.sheet();
    let plan = sheet.plan(&[4, 5]);
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].folds.len(), 2);
    assert!(
        plan.notes
            .iter()
            .any(|n| n == "Folds on one line that hold the same walls turn together.")
    );
    assert!(off(&plan.stage(progress(1.0)), &sheet.folded, 1.0) < EXACT);
}

/// A sheet with no folds and one laid flat by triangles say so in words.
#[test]
fn what_cannot_be_folded_is_told() {
    let flat = Blank::new(1.0, 0.4, &[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0]]).sheet();
    let source = |state| Source {
        state,
        thickness: 1.0,
        developed: &flat.flat,
        stationary: panel_id(3),
        angles: BTreeMap::new(),
        order: &[],
        picked: None,
    };
    let refused = FoldingPlan::new(&source(&flat.folded)).unwrap_err();
    assert_eq!(refused.diagnostics, [NO_FOLDS]);
    let mut rough = flat.folded.clone();
    rough.approximation = Some(SheetApproximation {
        triangles: 12,
        edges: 0.1,
        across: 0.1,
        seam: false,
        folds: Vec::new(),
    });
    let refused = FoldingPlan::new(&source(&rough)).unwrap_err();
    assert_eq!(refused.diagnostics, [APPROXIMATE]);
}

/// A base with `n` tabs folded up along each of its long sides, those of one
/// side with a hole, and the tabs' Bend Order.
fn tabs(n: usize) -> (Sheet, Vec<u64>) {
    let pitch = 20.0;
    let place = |i: usize| pitch * i as f64;
    // Tabs along both long sides, 2 apart.
    let mut points: Vec<P2> = Vec::new();
    for i in 0..n {
        points.extend([[place(i), 0.0], [place(i + 1) - 2.0, 0.0]]);
    }
    points.push([place(n), 0.0]);
    for i in (0..n).rev() {
        points.extend([[place(i + 1), 80.0], [place(i) + 2.0, 80.0]]);
    }
    points.push([0.0, 80.0]);
    let mut blank = Blank::new(1.0, 0.44, &points);
    let mut order = Vec::new();
    for i in 0..n {
        let feature = 10 + i as u64;
        blank.flange(feature, 3, 2 * i, -90.0, 1.0, 12.0);
        blank.cut(
            SheetDomainRef::Panel(panel_id(feature)),
            hole(feature, 30, [6.0, 9.0], 3.0),
        );
        order.push(feature);
        let feature = 100 + i as u64;
        blank.flange(feature, 3, 2 * n + 1 + 2 * i, -90.0, 1.0, 12.0);
        order.push(feature);
    }
    (blank.sheet(), order)
}

/// A line of the check's log (docs/development.md, "The numbers a test
/// measures"): straight to the process's standard error, past the test
/// harness's capture, which keeps a passing test's output to itself.
fn measured(text: &str) {
    use std::io::Write as _;
    let line = format!("measured: {text}\n");
    let _ = std::io::stderr().lock().write_all(line.as_bytes());
}

/// A slider's step on a part with 50 folds (goal: at most 50 ms,
/// mitcad#7144): the plan is made once, and 20 steps after it only move its
/// points. The check's log has the time of a step.
///
/// The limit is the goal in an optimised build. The checks compile the model
/// without optimisation (core/Cargo.toml, `profile.test.package.mitcad-model`)
/// and run on loaded machines, where the same work takes more than twice the
/// processor time (mitcad#4671), so theirs is ten times the goal. What that
/// room could hide, a step whose work grows faster than what it draws, is
/// held by the time per point against a part with a fifth of the folds,
/// stepped in turns with it: about the same when each step moves each point
/// once, five times as long when it goes through the folds for each point.
#[test]
fn a_slider_step_moves_fifty_folds() {
    const GOAL: Duration = Duration::from_millis(50);
    let limit = if cfg!(debug_assertions) {
        GOAL * 10
    } else {
        GOAL
    };
    let (small, order) = tabs(5);
    let small = small.plan(&order);
    assert_eq!(small.steps.len(), 10);
    let (sheet, order) = tabs(25);
    let plan = sheet.plan(&order);
    assert_eq!(plan.steps.len(), 50);
    let points = plan.mesh().points();
    // What a step moves is what is drawn: a bend a strip each 10 degrees.
    assert!(points < 60_000, "{points} points");

    // A step's processor time and its time on the wall clock.
    let step = |plan: &FoldingPlan, share: f64| {
        let clock = ThreadClock::start();
        let drawn = plan.stage(progress(share)).drawn();
        let took = (clock.took(), clock.wall());
        assert_eq!(drawn.points.len(), plan.mesh().points());
        took
    };
    let steps = 20_u32;
    let mut total = Duration::ZERO;
    // The fastest steps, which waited for no processor.
    let (mut fastest, mut fastest_small) = (Duration::MAX, Duration::MAX);
    for k in 0..steps {
        let share = (f64::from(k) + 0.5) / f64::from(steps);
        let (took, wall) = step(&plan, share);
        total += took;
        fastest = fastest.min(wall);
        fastest_small = fastest_small.min(step(&small, share).1);
    }
    let took = total / steps;
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    let per_point = |time: Duration, plan: &FoldingPlan| ms(time) / plan.mesh().points() as f64;
    let growth = per_point(fastest, &plan) / per_point(fastest_small, &small);
    measured(&format!(
        "a slider step on 50 folds: {:.2} ms of processor time ({points} points, {}; goal {} ms, \
         limit {} ms), {growth:.2} times the time per point on 10 folds",
        ms(took),
        if cfg!(debug_assertions) {
            "debug build"
        } else {
            "optimised build"
        },
        ms(GOAL),
        ms(mitcad_test_time::limit(limit)),
    ));
    mitcad_test_time::assert_within("a slider step on 50 folds", took, limit);
    assert!(
        growth < 3.0,
        "a step takes {growth:.2} times as long per point on 50 folds as on 10"
    );
    assert!(off(&plan.stage(progress(1.0)), &sheet.folded, 1.0) < EXACT);
}
