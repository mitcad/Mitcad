// SPDX-License-Identifier: MIT
//! The snap query (mitcad#4738): each object snap on a small drawing, an
//! override alone, the guides (polar, ortho, tracking from two acquired
//! points, the grid) in the world's and a turned user coordinate system,
//! acquiring and releasing points, and the time a pointer move takes on a
//! drawing of a hundred thousand entities.

use std::f64::consts::FRAC_PI_4;
use std::time::Instant;

use mitcad_geom2d::geometry::{P2, dist};

use super::*;
use crate::entity::{Arc, Circle, Common, InfiniteLine, Line, Point, Text};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::store::Store;

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-9
}

fn entity(h: u64, kind: EntityKind) -> Entity {
    Entity::new(Handle(h), Common::on(Handle(0x10)), kind)
}

fn line(h: u64, start: P2, end: P2) -> Entity {
    entity(h, EntityKind::Line(Line { start, end }))
}

fn circle(h: u64, center: P2, radius: f64) -> Entity {
    entity(h, EntityKind::Circle(Circle { center, radius }))
}

fn arc(h: u64, center: P2, radius: f64, start: f64, end: f64) -> Entity {
    entity(
        h,
        EntityKind::Arc(Arc {
            center,
            radius,
            start_angle: start.to_radians(),
            end_angle: end.to_radians(),
        }),
    )
}

fn text(h: u64, at: P2) -> Entity {
    entity(
        h,
        EntityKind::Text(Text {
            at,
            align_at: None,
            height: 2.5,
            text: "A".to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style: Handle(3),
            halign: 0,
            valign: 0,
            flags: 0,
        }),
    )
}

fn store(entities: Vec<Entity>) -> Store<Entity> {
    Store::from_items(entities).unwrap()
}

/// Settings with these running object snaps and no guides.
fn only(running: &[SnapKind]) -> SnapSettings {
    SnapSettings {
        running: running.to_vec(),
        tracking: false,
        polar: false,
        ..SnapSettings::default()
    }
}

fn ask<'a>(cursor: P2, settings: &'a SnapSettings) -> SnapAsk<'a> {
    SnapAsk {
        cursor,
        aperture: 1.0,
        base: None,
        only: None,
        acquired: &[],
        ucs: Ucs::WORLD,
        settings,
    }
}

/// Where the pointer snaps with these running snaps.
fn snapped(s: &Store<Entity>, cursor: P2, running: &[SnapKind]) -> Snapped {
    snap(s, &ask(cursor, &only(running)))
}

#[test]
fn ends_middles_centres_and_quadrants() {
    let s = store(vec![
        line(1, [0.0, 0.0], [10.0, 0.0]),
        circle(2, [20.0, 0.0], 5.0),
        arc(3, [40.0, 0.0], 5.0, 0.0, 90.0),
    ]);
    let r = snapped(&s, [9.8, 0.3], &[SnapKind::Endpoint]);
    assert_eq!(r.snap, Some(SnapKind::Endpoint));
    assert!(near(r.point, [10.0, 0.0]), "{r:?}");
    assert_eq!(r.entities, vec![Handle(1)]);
    // The line it lies on, for acquiring an extension.
    assert_eq!(
        r.on,
        Some(OnCurve::Line {
            a: [0.0, 0.0],
            b: [10.0, 0.0]
        })
    );
    // An arc's end.
    let r = snapped(&s, [40.3, 4.8], &[SnapKind::Endpoint]);
    assert!(near(r.point, [40.0, 5.0]), "{r:?}");

    let r = snapped(&s, [5.2, 0.1], &[SnapKind::Midpoint]);
    assert_eq!(r.snap, Some(SnapKind::Midpoint));
    assert!(near(r.point, [5.0, 0.0]));
    // An arc's middle, at 45°.
    let r = snapped(&s, [43.4, 3.7], &[SnapKind::Midpoint]);
    let m = [40.0 + 5.0 * FRAC_PI_4.cos(), 5.0 * FRAC_PI_4.sin()];
    assert!(near(r.point, m), "{r:?}");

    // A centre near the pointer, or with the pointer on its circle.
    let r = snapped(&s, [20.3, 0.2], &[SnapKind::Center]);
    assert_eq!(r.snap, Some(SnapKind::Center));
    assert!(near(r.point, [20.0, 0.0]));
    let r = snapped(&s, [20.0, -5.2], &[SnapKind::Center]);
    assert!(near(r.point, [20.0, 0.0]), "{r:?}");

    let r = snapped(&s, [20.2, 5.1], &[SnapKind::Quadrant]);
    assert_eq!(r.snap, Some(SnapKind::Quadrant));
    assert!(near(r.point, [20.0, 5.0]));
    // An arc's quadrants only on the arc: 180° is not.
    let r = snapped(&s, [35.2, 0.0], &[SnapKind::Quadrant]);
    assert_eq!(r.snap, None, "{r:?}");
}

#[test]
fn nodes_insertions_and_nearest() {
    let s = store(vec![
        entity(
            1,
            EntityKind::Point(Point {
                at: [3.0, 3.0],
                angle: 0.0,
            }),
        ),
        text(2, [30.0, 30.0]),
        line(3, [0.0, -10.0], [10.0, -10.0]),
    ]);
    let r = snapped(&s, [3.4, 2.8], &[SnapKind::Node]);
    assert_eq!(r.snap, Some(SnapKind::Node));
    assert!(near(r.point, [3.0, 3.0]));
    let r = snapped(&s, [30.2, 29.9], &[SnapKind::Insertion]);
    assert_eq!(r.snap, Some(SnapKind::Insertion));
    assert!(near(r.point, [30.0, 30.0]));
    let r = snapped(&s, [3.3, -9.6], &[SnapKind::Nearest]);
    assert_eq!(r.snap, Some(SnapKind::Nearest));
    assert!(near(r.point, [3.3, -10.0]), "{r:?}");
}

#[test]
fn intersections_real_and_apparent() {
    let s = store(vec![
        line(1, [0.0, 0.0], [10.0, 10.0]),
        line(2, [0.0, 10.0], [10.0, 0.0]),
        line(3, [20.0, 0.0], [24.0, 0.0]),
        line(4, [26.0, -5.0], [26.0, -1.0]),
        entity(
            5,
            EntityKind::XLine(InfiniteLine {
                base: [0.0, 40.0],
                direction: [1.0, 0.0],
            }),
        ),
        circle(6, [100.0, 40.0], 10.0),
    ]);
    let r = snapped(&s, [5.3, 4.8], &[SnapKind::Intersection]);
    assert_eq!(r.snap, Some(SnapKind::Intersection));
    assert!(near(r.point, [5.0, 5.0]), "{r:?}");
    let mut both = r.entities.clone();
    both.sort();
    assert_eq!(both, vec![Handle(1), Handle(2)]);
    // Where the two lines would meet extended.
    let settings = only(&[SnapKind::ApparentIntersection]);
    let mut a = ask([26.2, 0.3], &settings);
    a.aperture = 3.0;
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::ApparentIntersection), "{r:?}");
    assert!(near(r.point, [26.0, 0.0]));
    // The real one does not see it.
    let real = only(&[SnapKind::Intersection]);
    let a = SnapAsk {
        settings: &real,
        ..a
    };
    assert_eq!(snap(&s, &a).snap, None);
    // A construction line crossing a circle, far from its base.
    let r = snapped(&s, [90.4, 40.2], &[SnapKind::Intersection]);
    assert!(near(r.point, [90.0, 40.0]), "{r:?}");
}

#[test]
fn perpendicular_and_tangent_from_the_base_point() {
    let s = store(vec![
        line(1, [0.0, 0.0], [10.0, 0.0]),
        circle(2, [30.0, 0.0], 5.0),
    ]);
    let settings = only(&[SnapKind::Perpendicular]);
    let mut a = ask([5.2, 0.3], &settings);
    a.base = Some([5.0, 5.0]);
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Perpendicular));
    assert!(near(r.point, [5.0, 0.0]));
    assert_eq!(
        r.lines,
        vec![GuideLine {
            from: [5.0, 5.0],
            to: [5.0, 0.0]
        }]
    );
    // The pointer anywhere on the line finds the foot.
    a.cursor = [8.0, 0.1];
    assert!(near(snap(&s, &a).point, [5.0, 0.0]));

    // From (20, 0) to the circle at (30, 0) of radius 5: the tangents
    // touch it 60° either side of the line back to the base point.
    let settings = only(&[SnapKind::Tangent]);
    let mut a = ask([27.6, 4.2], &settings);
    a.base = Some([20.0, 0.0]);
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Tangent), "{r:?}");
    let t = [
        30.0 + 5.0 * 120f64.to_radians().cos(),
        5.0 * 120f64.to_radians().sin(),
    ];
    assert!(near(r.point, t), "{r:?}");
}

#[test]
fn extension_and_parallel_through_acquired_points() {
    let s = store(vec![line(1, [0.0, 0.0], [10.0, 0.0])]);
    let on = Some(OnCurve::Line {
        a: [0.0, 0.0],
        b: [10.0, 0.0],
    });
    let acquired = [Acquired {
        at: [10.0, 0.0],
        snap: Some(SnapKind::Endpoint),
        on,
    }];
    let settings = only(&[SnapKind::Extension]);
    let mut a = ask([15.0, 0.3], &settings);
    a.acquired = &acquired;
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Extension));
    assert!(near(r.point, [15.0, 0.0]));
    assert_eq!(r.lines[0].from, [10.0, 0.0]);
    // Not back over the line.
    a.cursor = [-3.0, 0.3];
    assert_eq!(snap(&s, &a).snap, None);

    let acquired = [Acquired {
        at: [4.0, 0.0],
        snap: Some(SnapKind::Parallel),
        on,
    }];
    let settings = only(&[SnapKind::Parallel]);
    let mut a = ask([7.0, 5.3], &settings);
    a.acquired = &acquired;
    a.base = Some([0.0, 5.0]);
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Parallel));
    assert!(near(r.point, [7.0, 5.0]), "{r:?}");
}

#[test]
fn an_override_snaps_to_its_kind_alone() {
    let s = store(vec![line(1, [0.0, 0.0], [10.0, 0.0])]);
    let settings = only(&[SnapKind::Midpoint]);
    let mut a = ask([9.8, 0.2], &settings);
    a.aperture = 6.0;
    // The middle alone, though the end is nearer.
    a.only = Some(SnapOverride::Midpoint);
    assert!(near(snap(&s, &a).point, [5.0, 0.0]));
    a.only = Some(SnapOverride::Endpoint);
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Endpoint));
    assert!(near(r.point, [10.0, 0.0]));
    // `NON`: no object snap at all.
    a.only = Some(SnapOverride::None);
    let r = snap(&s, &a);
    assert_eq!(r.snap, None);
    assert!(near(r.point, [9.8, 0.2]));
    // `TT` clicks with the running snaps.
    a.only = Some(SnapOverride::Tracking);
    assert_eq!(snap(&s, &a).snap, Some(SnapKind::Midpoint));
    // Running snaps off: none but an override.
    let mut off = only(&[SnapKind::Endpoint]);
    off.object_snaps = false;
    let mut a = ask([9.8, 0.2], &off);
    assert_eq!(snap(&s, &a).snap, None);
    a.only = Some(SnapOverride::Endpoint);
    assert_eq!(snap(&s, &a).snap, Some(SnapKind::Endpoint));
}

#[test]
fn polar_tracking_and_ortho_from_the_base_point() {
    let s = store(Vec::new());
    let settings = SnapSettings {
        object_snaps: false,
        tracking: false,
        polar_angle: FRAC_PI_4,
        ..SnapSettings::default()
    };
    let mut a = ask([10.0, 10.3], &settings);
    a.base = Some([0.0, 0.0]);
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Polar));
    assert!(near(r.point, [10.15, 10.15]), "{r:?}");
    assert!((r.angle.unwrap() - FRAC_PI_4).abs() < 1e-12);
    let hint = r.hint(&DrawingUnits::default(), Ucs::WORLD);
    assert!(
        hint.starts_with("Polar: 14.3") && hint.ends_with("< 45°"),
        "{hint}"
    );
    // Off every ray: the pointer itself.
    a.cursor = [10.0, 4.0];
    let r = snap(&s, &a);
    assert_eq!(r.guide, None);
    assert!(near(r.point, [10.0, 4.0]));

    // Ortho holds the point to the nearer axis wherever the pointer is.
    let ortho = SnapSettings {
        ortho: true,
        ..settings.clone()
    };
    let mut a = ask([10.0, 3.0], &ortho);
    a.base = Some([0.0, 0.0]);
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Ortho));
    assert!(near(r.point, [10.0, 0.0]));
    a.cursor = [-2.0, -9.0];
    assert!(near(snap(&s, &a).point, [0.0, -9.0]));
    // In a user coordinate system turned 30°: along its x axis.
    a.ucs = Ucs {
        origin: [5.0, 5.0],
        angle: 30f64.to_radians(),
    };
    a.cursor = [10.0, 3.0];
    let r = snap(&s, &a);
    let x = [30f64.to_radians().cos(), 30f64.to_radians().sin()];
    let along = 10.0 * x[0] + 3.0 * x[1];
    assert!(near(r.point, [along * x[0], along * x[1]]), "{r:?}");
    // Polar tracking from the turned axis: its 45° is the world's 75°.
    let mut a = ask([0.0, 0.0], &settings);
    a.base = Some([0.0, 0.0]);
    a.ucs = Ucs {
        origin: [0.0, 0.0],
        angle: 30f64.to_radians(),
    };
    let w = 75f64.to_radians();
    a.cursor = [10.0 * w.cos() + 0.2, 10.0 * w.sin()];
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Polar));
    assert!((r.angle.unwrap() - w).abs() < 1e-12, "{r:?}");
    assert!(r.hint(&DrawingUnits::default(), a.ucs).ends_with("< 45°"));
}

#[test]
fn tracking_from_two_acquired_points_and_the_grid() {
    let s = store(Vec::new());
    let settings = SnapSettings {
        object_snaps: false,
        polar: false,
        ..SnapSettings::default()
    };
    let acquired = [
        Acquired {
            at: [0.0, 0.0],
            snap: Some(SnapKind::Endpoint),
            on: None,
        },
        Acquired {
            at: [10.0, 10.0],
            snap: Some(SnapKind::Endpoint),
            on: None,
        },
    ];
    let mut a = ask([0.2, 9.7], &settings);
    a.acquired = &acquired;
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Tracking));
    assert!(near(r.point, [0.0, 10.0]), "{r:?}");
    assert_eq!(r.lines.len(), 2);
    assert_eq!(r.hint(&DrawingUnits::default(), Ucs::WORLD), "Tracking");
    // On one path: its point nearest the pointer, with the length from
    // the acquired point.
    a.cursor = [6.0, 10.4];
    let r = snap(&s, &a);
    assert!(near(r.point, [6.0, 10.0]));
    assert!((r.distance.unwrap() - 4.0).abs() < 1e-12);
    // With tracking off, only a temporary tracking point tracks.
    let off = SnapSettings {
        tracking: false,
        ..settings.clone()
    };
    a.settings = &off;
    assert_eq!(snap(&s, &a).guide, None);
    let temporary = [Acquired::temporary([0.0, 0.0])];
    a.acquired = &temporary;
    a.cursor = [0.3, 7.0];
    assert!(near(snap(&s, &a).point, [0.0, 7.0]));

    // Polar tracking crossing an acquired point's path.
    let polar = SnapSettings {
        polar: true,
        ..settings.clone()
    };
    let mut a = ask([10.2, 0.3], &polar);
    a.base = Some([0.0, 0.0]);
    a.acquired = &acquired[1..];
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Tracking));
    assert!(near(r.point, [10.0, 0.0]), "{r:?}");

    // The grid where no guide holds, from the user coordinate system's
    // origin.
    let grid = SnapSettings {
        grid_snap: true,
        tracking: false,
        ..settings.clone()
    };
    let mut a = ask([12.3, 18.9], &grid);
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Grid));
    assert!(near(r.point, [10.0, 20.0]));
    a.ucs = Ucs {
        origin: [1.0, 1.0],
        angle: 0.0,
    };
    assert!(near(snap(&s, &a).point, [11.0, 21.0]));
}

#[test]
fn an_object_snap_wins_over_the_guides() {
    let s = store(vec![line(1, [0.0, 0.0], [10.0, 0.0])]);
    let settings = SnapSettings {
        grid_snap: true,
        ..SnapSettings::default()
    };
    let mut a = ask([9.8, 0.3], &settings);
    a.base = Some([0.0, 5.0]);
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Endpoint));
    assert_eq!(r.guide, None);
    assert_eq!(r.hint(&DrawingUnits::default(), Ucs::WORLD), "Endpoint");
}

#[test]
fn resting_acquires_a_point_and_resting_again_releases_it() {
    let s = store(vec![line(1, [0.0, 0.0], [10.0, 0.0])]);
    let settings = only(&[SnapKind::Endpoint]);
    let at_end = snap(&s, &ask([9.9, 0.1], &settings));
    let elsewhere = Snapped::free([50.0, 50.0]);
    let mut t = Tracker::default();
    assert!(!t.rest(&at_end, 0.0));
    assert!(!t.rest(&at_end, DWELL / 2.0));
    assert!(t.rest(&at_end, DWELL));
    assert_eq!(t.acquired().len(), 1);
    assert_eq!(t.acquired()[0].at, [10.0, 0.0]);
    assert_eq!(t.acquired()[0].snap, Some(SnapKind::Endpoint));
    assert!(t.acquired()[0].on.is_some());
    // Resting on longer does nothing more.
    assert!(!t.rest(&at_end, 5.0));
    // Away and back, resting again: released.
    assert!(!t.rest(&elsewhere, 6.0));
    assert!(!t.rest(&at_end, 7.0));
    assert!(t.rest(&at_end, 8.0));
    assert!(t.acquired().is_empty());

    // The oldest goes past the most kept.
    let mut t = Tracker::default();
    for i in 0..=MAX_ACQUIRED {
        let mut p = at_end.clone();
        p.point = [i as f64, 0.0];
        t.rest(&p, 0.0);
        assert!(t.rest(&p, DWELL));
    }
    assert_eq!(t.acquired().len(), MAX_ACQUIRED);
    assert_eq!(t.acquired()[0].at, [1.0, 0.0]);
    t.clear();
    assert!(t.acquired().is_empty());
}

#[test]
fn the_settings_are_checked_and_round_trip() {
    let s = SnapSettings::default();
    assert!(s.is_default() && s.check().is_ok());
    let text = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<SnapSettings>(&text).unwrap(), s);
    assert_eq!(serde_json::from_str::<SnapSettings>("{}").unwrap(), s);
    let bad = SnapSettings {
        polar_angle: 0.0,
        ..SnapSettings::default()
    };
    assert!(bad.check().is_err());
    let bad = SnapSettings {
        grid: [0.0, 1.0],
        ..SnapSettings::default()
    };
    assert!(bad.check().is_err());
    // Every override but `NON` and `TT` names its snap.
    for o in SnapOverride::all() {
        let kind = SnapKind::of_override(o);
        assert_eq!(
            kind.is_none(),
            matches!(o, SnapOverride::None | SnapOverride::Tracking),
            "{o:?}"
        );
    }
}

/// The time one pointer move may take on a drawing of a hundred thousand
/// entities, milliseconds on average: release builds, and debug builds
/// (the tests' own).
const MOVE_BUDGET_MS: f64 = 2.0;
const MOVE_BUDGET_DEBUG_MS: f64 = 25.0;

#[test]
fn a_pointer_move_on_a_hundred_thousand_entities_stays_short() {
    let read = crate::dxf::read(crate::dxf::sample_drawing(100_000).as_bytes()).unwrap();
    let model = &read.drafting.model;
    assert_eq!(model.len(), 100_000);
    let settings = SnapSettings {
        running: SnapKind::ALL.to_vec(),
        grid_snap: true,
        ..SnapSettings::default()
    };
    let acquired = [
        Acquired::temporary([5000.0, 5000.0]),
        Acquired::temporary([250_000.0, 250_000.0]),
    ];
    // Pointers over the plan: room corners, wall middles, the rooms'
    // circles, and empty floor, in a fixed order.
    let mut seed: u64 = 0x4738;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as f64) / f64::from(1u32 << 31)
    };
    let moves = 2000;
    let mut most = 0;
    let mut snapped_some = 0;
    let started = Instant::now();
    for _ in 0..moves {
        let room = [(next() * 110.0).floor(), (next() * 110.0).floor()];
        let offset = [next() * 5000.0, next() * 5000.0];
        let cursor = [room[0] * 5000.0 + offset[0], room[1] * 5000.0 + offset[1]];
        let mut a = ask(cursor, &settings);
        a.aperture = 60.0;
        a.base = Some([room[0] * 5000.0 + 100.0, room[1] * 5000.0 + 100.0]);
        a.acquired = &acquired;
        let r = snap(model, &a);
        most = most.max(r.looked_at);
        snapped_some += usize::from(r.snap.is_some() || r.guide.is_some());
    }
    let per_move = started.elapsed().as_secs_f64() * 1000.0 / f64::from(moves);
    // Only the entities near the pointer are looked at.
    assert!(most <= 64, "{most} entities looked at in one move");
    assert!(snapped_some > 0);
    let budget = if cfg!(debug_assertions) {
        MOVE_BUDGET_DEBUG_MS
    } else {
        MOVE_BUDGET_MS
    };
    assert!(
        per_move <= budget,
        "{per_move:.3} ms per move, the budget {budget} ms"
    );
    // At a room's corner: its walls' common end.
    let mut a = ask([5000.0 * 7.0 + 20.0, 5000.0 * 3.0 + 15.0], &settings);
    a.aperture = 60.0;
    let r = snap(model, &a);
    assert!(near(r.point, [35000.0, 15000.0]), "{r:?}");
    assert!(matches!(
        r.snap,
        Some(SnapKind::Endpoint | SnapKind::Intersection)
    ));
}

// --- The Origin snap (mitcad#5932) ----------------------------------------------

#[test]
fn the_origin_snaps_by_default_with_nothing_drawn() {
    let settings = SnapSettings::default();
    assert!(settings.running.contains(&SnapKind::Origin));
    let s = store(Vec::new());
    let r = snap(&s, &ask([0.3, -0.2], &settings));
    assert_eq!(r.snap, Some(SnapKind::Origin), "{r:?}");
    assert_eq!(r.point, [0.0, 0.0]);
    assert!(r.entities.is_empty());
    assert_eq!(r.looked_at, 0);
    assert_eq!(r.hint(&DrawingUnits::default(), Ucs::WORLD), "Origin");
    // With a step's base point elsewhere: the origin over polar tracking.
    let mut a = ask([0.3, 0.2], &settings);
    a.base = Some([-20.0, 0.0]);
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Origin), "{r:?}");
    assert_eq!(r.point, [0.0, 0.0]);
    // Outside the aperture: nothing.
    let r = snap(&s, &ask([1.5, 0.0], &settings));
    assert_eq!(r.snap, None, "{r:?}");
    assert!(near(r.point, [1.5, 0.0]));
    // Not running, or the running snaps off: nothing.
    let r = snapped(&s, [0.3, -0.2], &[SnapKind::Endpoint]);
    assert_eq!(r.snap, None, "{r:?}");
    let off = SnapSettings {
        object_snaps: false,
        ..SnapSettings::default()
    };
    assert_eq!(snap(&s, &ask([0.3, -0.2], &off)).snap, None);
    // Its name in the API.
    assert_eq!(
        serde_json::to_string(&SnapKind::Origin).unwrap(),
        "\"origin\""
    );
    // A drawing saved with a running list of its own keeps it.
    let saved: SnapSettings = serde_json::from_str(r#"{"running": ["endpoint"]}"#).unwrap();
    assert_eq!(saved.running, vec![SnapKind::Endpoint]);
    assert!(!saved.is_default());
    let r = snap(&s, &ask([0.3, -0.2], &saved));
    assert_eq!(r.snap, None, "{r:?}");
}

#[test]
fn a_moved_and_turned_ucs_snaps_to_its_origin_and_the_worlds() {
    let s = store(Vec::new());
    let settings = only(&[SnapKind::Origin]);
    let mut a = ask([20.4, 9.8], &settings);
    a.ucs = Ucs {
        origin: [20.0, 10.0],
        angle: 30f64.to_radians(),
    };
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Origin), "{r:?}");
    assert_eq!(r.point, [20.0, 10.0]);
    // The world's origin as well.
    a.cursor = [0.2, -0.3];
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Origin), "{r:?}");
    assert_eq!(r.point, [0.0, 0.0]);
    // Between them: nothing.
    a.cursor = [10.0, 5.0];
    assert_eq!(snap(&s, &a).snap, None);
    // Turned only: the one origin.
    a.ucs = Ucs {
        origin: [0.0, 0.0],
        angle: 30f64.to_radians(),
    };
    a.cursor = [0.2, -0.3];
    assert_eq!(snap(&s, &a).point, [0.0, 0.0]);
}

#[test]
fn the_origin_ranks_with_the_other_points_near_the_pointer() {
    // An entity's point on the origin is that entity's snap.
    let s = store(vec![
        line(1, [0.0, 0.0], [10.0, 0.0]),
        circle(2, [0.0, 0.0], 3.0),
    ]);
    let r = snap(&s, &ask([0.2, 0.1], &SnapSettings::default()));
    assert_eq!(r.snap, Some(SnapKind::Endpoint), "{r:?}");
    assert_eq!(r.entities, vec![Handle(1)]);
    let r = snapped(&s, [0.1, 0.1], &[SnapKind::Center, SnapKind::Origin]);
    assert_eq!(r.snap, Some(SnapKind::Center), "{r:?}");
    // The nearer of a middle and the origin.
    let s = store(vec![line(1, [-2.0, 0.6], [2.0, 0.6])]);
    let running = [SnapKind::Midpoint, SnapKind::Origin];
    let r = snapped(&s, [0.0, 0.5], &running);
    assert_eq!(r.snap, Some(SnapKind::Midpoint), "{r:?}");
    let r = snapped(&s, [0.0, 0.1], &running);
    assert_eq!(r.snap, Some(SnapKind::Origin), "{r:?}");
    assert_eq!(r.point, [0.0, 0.0]);
    // An end a little farther than the origin still wins (its bonus).
    let s = store(vec![line(1, [0.5, 0.0], [10.0, 0.0])]);
    let r = snap(&s, &ask([0.2, 0.0], &SnapSettings::default()));
    assert_eq!(r.snap, Some(SnapKind::Endpoint), "{r:?}");
}

#[test]
fn ori_typed_holds_the_origin_alone() {
    let s = store(vec![line(1, [0.5, 0.0], [10.0, 0.0])]);
    let settings = only(&[SnapKind::Endpoint]);
    let mut a = ask([0.4, 0.1], &settings);
    a.only = SnapOverride::typed("ORI");
    assert_eq!(a.only, Some(SnapOverride::Origin));
    // The origin, though an end is nearer.
    let r = snap(&s, &a);
    assert_eq!(r.snap, Some(SnapKind::Origin), "{r:?}");
    assert_eq!(r.point, [0.0, 0.0]);
    // Also with the running snaps off.
    let off = SnapSettings {
        object_snaps: false,
        ..settings.clone()
    };
    a.settings = &off;
    assert_eq!(snap(&s, &a).snap, Some(SnapKind::Origin));
    // Away from the origin: no end either.
    a.cursor = [9.9, 0.1];
    assert_eq!(snap(&s, &a).snap, None);
    assert_eq!(
        SnapKind::of_override(SnapOverride::Origin),
        Some(SnapKind::Origin)
    );
}

#[test]
fn resting_on_the_origin_acquires_it_for_tracking() {
    let s = store(Vec::new());
    let settings = SnapSettings::default();
    let at_origin = snap(&s, &ask([0.2, 0.2], &settings));
    assert_eq!(at_origin.snap, Some(SnapKind::Origin));
    let mut t = Tracker::default();
    assert!(!t.rest(&at_origin, 0.0));
    assert!(t.rest(&at_origin, DWELL));
    assert_eq!(t.acquired().len(), 1);
    assert_eq!(t.acquired()[0].at, [0.0, 0.0]);
    assert_eq!(t.acquired()[0].snap, Some(SnapKind::Origin));
    // Its horizontal and vertical paths.
    let mut a = ask([7.0, 0.3], &settings);
    a.acquired = t.acquired();
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Tracking), "{r:?}");
    assert!(near(r.point, [7.0, 0.0]), "{r:?}");
    a.cursor = [0.4, -6.0];
    let r = snap(&s, &a);
    assert_eq!(r.guide, Some(Guide::Tracking), "{r:?}");
    assert!(near(r.point, [0.0, -6.0]), "{r:?}");
}

/// What a view does not draw is not snapped to (mitcad#6468): a line on a
/// layer off or frozen, an invisible one, one on a layer the viewport
/// freezes; a locked layer's is drawn, and snapped to.
#[test]
fn only_what_is_drawn_is_snapped_to() {
    use crate::layers::LayerEdit;
    use crate::space::{Drafting, SpaceId};

    let mut d = Drafting::new();
    let edits = [
        LayerEdit {
            on: Some(false),
            ..LayerEdit::default()
        },
        LayerEdit {
            frozen: Some(true),
            ..LayerEdit::default()
        },
        LayerEdit {
            locked: Some(true),
            ..LayerEdit::default()
        },
        LayerEdit::default(),
    ];
    let mut layers = Vec::new();
    for (i, edit) in edits.iter().enumerate() {
        let Drafting { tables, seed, .. } = &mut d;
        let tables = std::sync::Arc::make_mut(tables);
        let h = tables.add_layer(seed, &format!("L{i}")).unwrap();
        tables.edit_layer(h, edit).unwrap();
        layers.push(h);
    }
    let [off, frozen, locked, plain] = layers[..] else {
        panic!("four layers");
    };
    let mut invisible = Common::on(plain);
    invisible.visible = false;
    let commons = [
        Common::on(off),
        Common::on(frozen),
        invisible,
        Common::on(locked),
        Common::on(plain),
    ];
    let mut lines = Vec::new();
    for (i, common) in commons.into_iter().enumerate() {
        let y = 10.0 * i as f64;
        let kind = EntityKind::Line(Line {
            start: [0.0, y],
            end: [50.0, y],
        });
        lines.push(d.add(&SpaceId::Model, common, kind).unwrap());
    }
    let settings = only(&[SnapKind::Endpoint, SnapKind::Nearest]);
    let at = |i: usize| ask([50.2, 10.0 * i as f64], &settings);
    for hidden in 0..3 {
        let r = snap_in(&d.tables, &d.model, &at(hidden));
        assert!(r.snap.is_none() && r.entities.is_empty(), "{hidden}: {r:?}");
    }
    for (shown, line) in lines.iter().enumerate().skip(3) {
        let r = snap_in(&d.tables, &d.model, &at(shown));
        assert_eq!(r.snap, Some(SnapKind::Endpoint), "{shown}: {r:?}");
        assert_eq!(r.entities, [*line]);
    }
    // Through a viewport that freezes the last one's layer.
    let through = |i: usize| snap_in_viewport(&d.tables, &[plain], &d.model, &at(i));
    assert_eq!(through(3).entities, [lines[3]]);
    assert!(through(4).snap.is_none(), "{:?}", through(4));
}
