// SPDX-License-Identifier: MIT
//! Annotative objects' context data through Move, Rotate, Scale, Copy
//! and a paste, and written back to DXF (mitcad#5015).

use std::f64::consts::FRAC_PI_6;

use super::{AnnoScale, Annotative, ScaleRep, context_object};
use crate::clipboard::{copy, paste};
use crate::dxf::{WriteOptions, read, write_bytes};
use crate::entity::{EntityKind, Text};
use crate::handle::Handle;
use crate::modify::transform;
use crate::raw::RawObject;
use crate::space::{Drafting, SpaceId};
use crate::transform::{Similarity, norm_angle};

const MODEL: SpaceId = SpaceId::Model;

/// The drawing written to DXF and read again.
fn read_back(d: &Drafting) -> Drafting {
    let bytes = write_bytes(d, &WriteOptions::default());
    read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
        .drafting
}

/// A text annotative at 1:1 and 1:2, read back from DXF so that both
/// representations have the file's context data objects.
fn annotative_note() -> (Drafting, Handle) {
    let mut d = Drafting::new();
    let mut common = d.new_common();
    common.annotative = Some(Box::new(Annotative {
        scales: vec![
            ScaleRep::new(AnnoScale::new("1:1", 1.0, 1.0)),
            ScaleRep::new(AnnoScale::new("1:2", 1.0, 2.0)),
        ],
    }));
    let note = EntityKind::Text(Text {
        at: [10.0, 20.0],
        align_at: None,
        height: 2.5,
        text: "NOTE".to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: d.tables.current_text_style,
        halign: 0,
        valign: 0,
        flags: 0,
    });
    let h = d.add(&MODEL, common, note).expect("the model space");
    let back = read_back(&d);
    assert!(
        !reps(&back, h).iter().any(|r| r.context.is_none()),
        "the file gave each representation its context data"
    );
    (back, h)
}

fn reps(d: &Drafting, h: Handle) -> Vec<ScaleRep> {
    let e = d.model.get(h).expect("the text");
    let a = e.common.annotative.as_deref().expect("annotative");
    a.scales.clone()
}

/// The context data object of the text's representation `i` as it is
/// written.
fn context(d: &Drafting, h: Handle, i: usize) -> RawObject {
    context_object(&d.objects, &reps(d, h)[i]).expect("its context data object")
}

/// A number of the object after its scale (DXF 340).
fn number(o: &RawObject, code: i32) -> f64 {
    let at = o.groups.iter().position(|g| g.0 == 340).expect("a scale");
    o.groups[at + 1..]
        .iter()
        .find(|g| g.0 == code)
        .and_then(|g| g.1.trim().parse().ok())
        .unwrap_or_else(|| panic!("no group {code} in {o:?}"))
}

fn point(o: &RawObject, code: i32) -> [f64; 2] {
    [number(o, code), number(o, code + 10)]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn near_p(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// What a text's context data says: its insertion point, height and
/// rotation.
type Shown = ([f64; 2], f64, f64);

/// The text's own height.
fn text_height(d: &Drafting, h: Handle) -> f64 {
    match &d.model.get(h).expect("the text").kind {
        EntityKind::Text(t) => t.height,
        other => panic!("not a text: {other:?}"),
    }
}

/// What the text's context data says, per representation. The writer's
/// context data has no height (DXF 140, which a strict reader refuses,
/// mitcad#5033): the text's own height stands for it then.
fn shown(d: &Drafting, h: Handle) -> Vec<Shown> {
    (0..reps(d, h).len())
        .map(|i| {
            let o = context(d, h, i);
            let height = if o.groups.iter().any(|g| g.0 == 140) {
                number(&o, 140)
            } else {
                text_height(d, h)
            };
            (point(&o, 10), height, number(&o, 50))
        })
        .collect()
}

/// Each representation's context data is `before` mapped by `m`.
fn assert_mapped(after: &[Shown], before: &[Shown], m: &Similarity) {
    assert_eq!(after.len(), before.len());
    for (a, b) in after.iter().zip(before) {
        assert!(near_p(a.0, m.apply(b.0)), "{a:?} from {b:?}");
        assert!(near(a.1, b.1 * m.factor()), "{a:?} from {b:?}");
        assert!(
            near(norm_angle(a.2), norm_angle(m.angle(b.2))),
            "{a:?} from {b:?}"
        );
    }
}

#[test]
fn a_moved_turned_and_scaled_text_s_context_data_follows_it() {
    let (mut d, h) = annotative_note();
    let before = shown(&d, h);
    let moved = Similarity::translation([5.0, -3.0]);
    let turned = Similarity::rotation([10.0, 20.0], FRAC_PI_6);
    let scaled = Similarity::scaling([0.0, 0.0], 2.0);
    for step in [&moved, &turned, &scaled] {
        transform(&mut d, &MODEL, &[h], step, false).unwrap();
    }
    let m = moved.then(&turned).then(&scaled);
    let after = shown(&d, h);
    assert_mapped(&after, &before, &m);
    // Rotated by 30 degrees: the rotation the file reads.
    assert!(near(norm_angle(after[1].2), FRAC_PI_6), "{after:?}");
    assert!(near(after[0].1, before[0].1 * 2.0), "{after:?}");

    // Written so: read again, the objects say the same with nothing left
    // to map.
    let back = read_back(&d);
    assert!(reps(&back, h).iter().all(|r| r.moved.is_none()));
    let again = shown(&back, h);
    for (a, b) in again.iter().zip(&after) {
        assert!(
            near_p(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2),
            "{a:?} {b:?}"
        );
    }
}

#[test]
fn moved_there_and_back_its_context_data_is_the_file_s() {
    let (mut d, h) = annotative_note();
    let there = Similarity::translation([7.0, 1.0]);
    let back = Similarity::translation([-7.0, -1.0]);
    transform(&mut d, &MODEL, &[h], &there, false).unwrap();
    assert!(reps(&d, h).iter().all(|r| r.moved.is_some()));
    transform(&mut d, &MODEL, &[h], &back, false).unwrap();
    assert!(reps(&d, h).iter().all(|r| r.moved.is_none()));
}

#[test]
fn a_copy_gets_its_own_context_data_moved_with_it() {
    let (mut d, h) = annotative_note();
    let before = shown(&d, h);
    let m = Similarity::translation([40.0, 0.0]);
    let made = transform(&mut d, &MODEL, &[h], &m, true).unwrap();
    let copy_h = *made.iter().find(|c| **c != h).expect("the copy");

    let own: Vec<Handle> = reps(&d, h).iter().map(|r| r.context).collect();
    let copied: Vec<Handle> = reps(&d, copy_h).iter().map(|r| r.context).collect();
    assert_eq!(own.len(), copied.len());
    for (a, b) in own.iter().zip(&copied) {
        assert!(!b.is_none() && a != b, "{own:?} {copied:?}");
        assert!(d.objects.contains(*b));
    }
    // The original's stays; the copy's is moved.
    assert_mapped(&shown(&d, h), &before, &Similarity::IDENTITY);
    assert_mapped(&shown(&d, copy_h), &before, &m);

    // Both written back, each with its own.
    let back = read_back(&d);
    assert_mapped(&shown(&back, h), &before, &Similarity::IDENTITY);
    assert_mapped(&shown(&back, copy_h), &before, &m);
    let again: Vec<Handle> = reps(&back, copy_h).iter().map(|r| r.context).collect();
    assert!(again.iter().all(|c| !own.contains(c)), "{again:?} {own:?}");
}

#[test]
fn a_pasted_text_gets_its_own_context_data_where_it_is_pasted() {
    let (mut d, h) = annotative_note();
    let before = shown(&d, h);
    let clip = copy(&d, &MODEL, &[h], [0.0, 0.0]).unwrap();
    assert_eq!(clip.context_data.len(), before.len());
    let pasted = paste(&mut d, &MODEL, &clip, [100.0, 50.0]).unwrap();
    let p = pasted[0];
    let own: Vec<Handle> = reps(&d, h).iter().map(|r| r.context).collect();
    let fresh = |r: &ScaleRep| !r.context.is_none() && !own.contains(&r.context);
    assert!(reps(&d, p).iter().all(fresh));
    assert_mapped(
        &shown(&d, p),
        &before,
        &Similarity::translation([100.0, 50.0]),
    );
    // An older clip, without context data, still pastes; its text gets
    // new context data from the writer.
    let mut old = clip.clone();
    old.context_data.clear();
    let pasted = paste(&mut d, &MODEL, &old, [0.0, 80.0]).unwrap();
    assert!(reps(&d, pasted[0]).iter().all(|r| r.context.is_none()));
}

#[test]
fn context_data_groups_map_by_their_class() {
    use crate::raw::RawGroup;
    let g = |c: i32, v: &str| RawGroup(c, v.to_string());
    let mut groups = vec![
        g(290, "1"),
        g(340, "A1"),
        g(10, "2"),
        g(90, "1"),
        g(53, "0"),
        g(43, "1"),
        g(44, "0"),
        g(45, "0"),
        g(46, "3"),
        g(49, "2"),
        g(10, "1"),
        g(20, "1"),
    ];
    let m = Similarity::rotation([0.0, 0.0], std::f64::consts::FRAC_PI_2)
        .then(&Similarity::scaling([0.0, 0.0], 2.0));
    super::map_context("ACDB_HATCHSCALECONTEXTDATA_CLASS", &mut groups, &m);
    let at = |i: usize| -> f64 { groups[i].1.parse().unwrap() };
    // The scale written alone doubles; the count stays.
    assert!(near(at(2), 4.0) && near(at(3), 1.0));
    // The pattern line: turned, its base point and offset mapped, its
    // dash doubled.
    assert!(near(norm_angle(at(4)), std::f64::consts::FRAC_PI_2));
    assert!(near(at(5), 0.0) && near(at(6), 2.0));
    assert!(near(at(7), -6.0) && near(at(8), 0.0));
    assert!(near(at(9), 4.0));
    // A point.
    assert!(near(at(10), -2.0) && near(at(11), 2.0));
    // The groups before the scale stay.
    assert_eq!(groups[0].1, "1");
}
