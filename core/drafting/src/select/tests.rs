// SPDX-License-Identifier: MIT
//! Tests of selection (mitcad#4739): windows and crossings against a scan
//! of every entity, the two click rules, cycling, previous, and locked or
//! hidden layers left out.

use super::*;
use crate::entity::{Circle, Common, EntityKind, Line};
use crate::layers::LayerEdit;
use crate::test_shapes::Rng;

/// A layer added to the drawing with this edit.
fn layer(d: &mut Drafting, name: &str, edit: LayerEdit) -> Handle {
    let Drafting { tables, seed, .. } = d;
    let tables = std::sync::Arc::make_mut(tables);
    let h = tables.add_layer(seed, name).unwrap();
    tables.edit_layer(h, &edit).unwrap();
    h
}

fn line(d: &mut Drafting, layer: Handle, a: P2, b: P2) -> Handle {
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Line(Line { start: a, end: b }),
    )
    .unwrap()
}

/// A drawing of `count` random lines and circles on three layers: one
/// plain, one locked, one turned off.
fn random_drawing(seed: u64, count: usize, size: f64) -> Drafting {
    let mut d = Drafting::new();
    let plain = layer(&mut d, "Plain", LayerEdit::default());
    let locked = layer(
        &mut d,
        "Locked",
        LayerEdit {
            locked: Some(true),
            ..LayerEdit::default()
        },
    );
    let off = layer(
        &mut d,
        "Off",
        LayerEdit {
            on: Some(false),
            ..LayerEdit::default()
        },
    );
    let layers = [plain, plain, locked, off];
    let mut rng = Rng::new(seed);
    for i in 0..count {
        let on = layers[i % layers.len()];
        let a = rng.point(size);
        let kind = if i % 3 == 0 {
            EntityKind::Circle(Circle {
                center: a,
                radius: rng.range(0.5, size / 50.0),
            })
        } else {
            let b = [
                a[0] + rng.range(-size / 20.0, size / 20.0),
                a[1] + rng.range(-size / 20.0, size / 20.0),
            ];
            EntityKind::Line(Line { start: a, end: b })
        };
        d.add(&SpaceId::Model, Common::on(on), kind).unwrap();
    }
    d
}

/// What a scan of every entity finds in the window, in draw order.
fn scan(d: &Drafting, a: P2, b: P2, kind: WindowKind) -> Vec<Handle> {
    use crate::query::Spatial;
    let r = Rect::new(a, b);
    d.model
        .iter()
        .filter(|e| match kind {
            WindowKind::Window => e.inside(&r),
            WindowKind::Crossing => e.touches(&r),
        })
        .filter(|e| selectable(e, &d.tables))
        .map(|e| e.handle)
        .collect()
}

#[test]
fn windows_and_crossings_find_what_a_scan_finds() {
    let size = 1000.0;
    for seed in [5u64, 23] {
        let d = random_drawing(seed, 6000, size);
        let mut rng = Rng::new(seed + 100);
        let mut found = 0;
        for _ in 0..60 {
            let a = rng.point(size);
            let w = rng.range(1.0, size / 4.0);
            let h = rng.range(1.0, size / 4.0);
            let b = [a[0] + w, a[1] + h];
            for kind in [WindowKind::Window, WindowKind::Crossing] {
                let index = in_window(&d, &SpaceId::Model, a, b, kind);
                assert_eq!(index, scan(&d, a, b, kind), "{kind:?} {a:?} {b:?}");
                // Corners given the other way round find the same.
                assert_eq!(index, in_window(&d, &SpaceId::Model, b, a, kind));
                found += index.len();
            }
        }
        assert!(found > 100, "the windows found too little: {found}");
    }
}

#[test]
fn a_crossing_finds_at_least_what_a_window_finds() {
    let d = random_drawing(41, 2000, 500.0);
    let window = in_window(
        &d,
        &SpaceId::Model,
        [100.0, 100.0],
        [300.0, 250.0],
        WindowKind::Window,
    );
    let crossing = in_window(
        &d,
        &SpaceId::Model,
        [100.0, 100.0],
        [300.0, 250.0],
        WindowKind::Crossing,
    );
    assert!(window.len() < crossing.len());
    assert!(window.iter().all(|h| crossing.contains(h)));
}

#[test]
fn the_drag_direction_gives_window_or_crossing() {
    assert_eq!(
        WindowKind::of_drag([0.0, 0.0], [10.0, -5.0]),
        WindowKind::Window
    );
    assert_eq!(
        WindowKind::of_drag([10.0, 0.0], [0.0, 5.0]),
        WindowKind::Crossing
    );
}

#[test]
fn locked_and_hidden_layers_are_not_selected() {
    let mut d = Drafting::new();
    let plain = layer(&mut d, "Plain", LayerEdit::default());
    let locked = layer(
        &mut d,
        "Locked",
        LayerEdit {
            locked: Some(true),
            ..LayerEdit::default()
        },
    );
    let frozen = layer(
        &mut d,
        "Frozen",
        LayerEdit {
            frozen: Some(true),
            ..LayerEdit::default()
        },
    );
    let a = line(&mut d, plain, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, locked, [0.0, 0.0], [10.0, 0.0]);
    let c = line(&mut d, frozen, [0.0, 0.0], [10.0, 0.0]);
    assert_eq!(all(&d, &SpaceId::Model), vec![a]);
    assert_eq!(under(&d, &SpaceId::Model, [5.0, 0.0], 1.0), vec![a]);
    assert_eq!(
        in_window(
            &d,
            &SpaceId::Model,
            [-1.0, -1.0],
            [11.0, 1.0],
            WindowKind::Window
        ),
        vec![a]
    );
    // An entity selected before its layer was locked leaves the selection.
    let mut s = Selection::default();
    s.set([a, b, c]);
    s.retain_in(&d, &SpaceId::Model);
    assert_eq!(s.handles(), &[a]);
}

#[test]
fn overlapping_entities_are_cycled_nearest_first() {
    let mut d = Drafting::new();
    let l0 = d.tables.current_layer;
    let far = line(&mut d, l0, [0.0, 0.4], [10.0, 0.4]);
    let near = line(&mut d, l0, [0.0, 0.1], [10.0, 0.1]);
    let p = [5.0, 0.0];
    assert_eq!(under(&d, &SpaceId::Model, p, 1.0), vec![near, far]);
    assert_eq!(picked(&d, &SpaceId::Model, p, 1.0, 0), Some(near));
    assert_eq!(picked(&d, &SpaceId::Model, p, 1.0, 1), Some(far));
    // Around again past the last.
    assert_eq!(picked(&d, &SpaceId::Model, p, 1.0, 2), Some(near));
    assert_eq!(picked(&d, &SpaceId::Model, [50.0, 50.0], 1.0, 0), None);
}

const NONE: Modifiers = Modifiers {
    ctrl: false,
    shift: false,
};
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    shift: false,
};
const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    shift: true,
};

#[test]
fn mitcad_s_click_replaces_and_ctrl_or_shift_toggles() {
    let (a, b) = (Handle(0x100), Handle(0x101));
    let mut s = Selection::default();
    s.click(ClickRule::Mitcad, Some(a), NONE);
    s.click(ClickRule::Mitcad, Some(b), NONE);
    assert_eq!(s.handles(), &[b]);
    s.click(ClickRule::Mitcad, Some(a), CTRL);
    assert_eq!(s.handles(), &[b, a]);
    s.click(ClickRule::Mitcad, Some(b), SHIFT);
    assert_eq!(s.handles(), &[a]);
    // On empty space with a key held nothing changes; without, it clears.
    s.click(ClickRule::Mitcad, None, CTRL);
    assert_eq!(s.handles(), &[a]);
    s.click(ClickRule::Mitcad, None, NONE);
    assert!(s.is_empty());
    // A window replaces, with Ctrl or Shift adds.
    s.window(ClickRule::Mitcad, vec![a], NONE);
    s.window(ClickRule::Mitcad, vec![b], NONE);
    assert_eq!(s.handles(), &[b]);
    s.window(ClickRule::Mitcad, vec![a, b], SHIFT);
    assert_eq!(s.handles(), &[b, a]);
}

#[test]
fn the_classic_click_adds_and_shift_removes() {
    let (a, b) = (Handle(0x100), Handle(0x101));
    let mut s = Selection::default();
    s.click(ClickRule::Classic, Some(a), NONE);
    s.click(ClickRule::Classic, Some(b), NONE);
    // Clicked again it stays (no toggle).
    s.click(ClickRule::Classic, Some(a), NONE);
    assert_eq!(s.handles(), &[a, b]);
    s.click(ClickRule::Classic, Some(a), SHIFT);
    assert_eq!(s.handles(), &[b]);
    // Empty space leaves it as it is.
    s.click(ClickRule::Classic, None, NONE);
    assert_eq!(s.handles(), &[b]);
    // A window adds; with Shift it takes out.
    s.window(ClickRule::Classic, vec![a], NONE);
    assert_eq!(s.handles(), &[b, a]);
    s.window(ClickRule::Classic, vec![a, b], SHIFT);
    assert!(s.is_empty());
}

#[test]
fn previous_is_what_the_last_command_took() {
    let (a, b, c) = (Handle(0x100), Handle(0x101), Handle(0x102));
    let mut s = Selection::default();
    s.set([a, b]);
    s.taken(vec![a, b]);
    assert!(s.is_empty());
    assert_eq!(s.previous(), &[a, b]);
    s.set([c]);
    s.select_previous(ClickRule::Mitcad);
    assert_eq!(s.handles(), &[a, b]);
    s.set([c]);
    s.select_previous(ClickRule::Classic);
    assert_eq!(s.handles(), &[c, a, b]);
}

#[test]
fn erased_entities_leave_the_selection_and_previous() {
    let mut d = Drafting::new();
    let l0 = d.tables.current_layer;
    let a = line(&mut d, l0, [0.0, 0.0], [1.0, 0.0]);
    let b = line(&mut d, l0, [0.0, 1.0], [1.0, 1.0]);
    let mut s = Selection::default();
    s.taken(vec![a, b]);
    s.set([a, b]);
    d.model.remove_many(&[a]);
    s.retain_in(&d, &SpaceId::Model);
    assert_eq!(s.handles(), &[b]);
    assert_eq!(s.previous(), &[b]);
    assert!(!s.contains(a));
}

#[test]
fn a_highlight_draws_the_selected_entities_the_window_shows() {
    use crate::render::{ViewSpec, render_selected};
    let mut d = Drafting::new();
    let l0 = d.tables.current_layer;
    let a = line(&mut d, l0, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, l0, [100.0, 0.0], [110.0, 0.0]);
    line(&mut d, l0, [0.0, 5.0], [10.0, 5.0]);
    let mut s = Selection::default();
    s.set([a, b]);
    let spec = |min: P2, max: P2| ViewSpec {
        window: Rect::new(min, max),
        pixel: 0.1,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let all = render_selected(&d, &SpaceId::Model, &spec([-1.0, -1.0], [120.0, 10.0]), &s).unwrap();
    assert_eq!(all.drawn, 2);
    assert_eq!(all.group.lines.len(), 2);
    assert!(!all.more);
    let one = render_selected(&d, &SpaceId::Model, &spec([-1.0, -1.0], [20.0, 10.0]), &s).unwrap();
    assert_eq!(one.drawn, 1);
}
