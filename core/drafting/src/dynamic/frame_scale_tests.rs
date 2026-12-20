// SPDX-License-Identifier: MIT
//! Tests of a dynamic block's stretch by a polygonal frame and of its
//! scales by an XY parameter (mitcad#5326): a plate whose stretch frame is
//! an L of six corners, with lines inside, crossing and outside it and a
//! line with one end in the L's notch (inside the frame's bounding
//! rectangle, outside the frame); a sign whose XY parameter scales one
//! line by its diagonal (scale type 0), one by its horizontal distance (1)
//! and one by its vertical distance (2). Each reference is drawn as the
//! block's stored states give it: a value set, and a reference whose
//! records and stored block hold a state built again as stored.

use mitcad_dwg::Version;
use mitcad_dwg::bits::BitWriter;

use super::layout::ActionKind;
use super::state::{free_name, renew};
use super::tests::{dictionary, line};
use super::values::{build, in_polygon, prepared};
use super::values_tests::{Door, Out, node, number, placed, shown_lines, values_of};
use super::*;
use crate::blocks::Originals;
use crate::entity::{Entity, EntityKind, Line};
use crate::raw::{RawGroup, RawObject, XData};
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::BlockDef;

type Segment = [[f64; 2]; 2];

/// The plate's stretch frame: an L of six corners, its notch
/// (5..15, -2..6) inside the bounding rectangle but outside the frame.
const PLATE_FRAME: [[f64; 2]; 6] = [
    [15.0, -2.0],
    [25.0, -2.0],
    [25.0, 12.0],
    [5.0, 12.0],
    [5.0, 6.0],
    [15.0, 6.0],
];

/// A drawing with a block named `name` of these lines, and the block's
/// entities in their order.
fn drawing_of(name: &str, lines: &[Segment]) -> (Drafting, Handle, Vec<Handle>) {
    let mut d = Drafting::new();
    let made: Vec<Handle> = lines.iter().map(|l| line(&mut d, l[0], l[1])).collect();
    let (block, _) = d
        .define_block(&SpaceId::Model, name, [0.0, 0.0], &made, Originals::Delete)
        .unwrap();
    let e = d.tables.blocks.get(block).unwrap().entities.handles();
    (d, block, e)
}

/// The block's graph (`graph`, in the extension dictionary `xdic`) of
/// these nodes.
fn with_graph(d: &mut Drafting, block: Handle, xdic: Handle, graph: Handle, nodes: Vec<RawObject>) {
    d.objects
        .push(dictionary(xdic, block, &[(ENHANCED_BLOCK, graph)]));
    let owned: Vec<(u8, u64)> = nodes.iter().map(|o| (3, o.handle.0)).collect();
    let count = owned.len() as i32;
    let mut groups = vec![RawGroup::new(330, xdic.hex())];
    groups.extend(super::versions::fixture::object(
        Version::R2010,
        600,
        graph.0,
        xdic.0,
        &|w: &mut BitWriter| {
            w.bl(count);
        },
        &[],
        &owned,
    ));
    d.objects.push(RawObject {
        kind: GRAPH.to_string(),
        handle: graph,
        groups,
    });
    for o in nodes {
        d.objects.push(o);
    }
    d.tables_mut()
        .blocks
        .get_mut(block)
        .unwrap()
        .attached
        .xdictionary = xdic;
}

/// A plate of five lines: its bottom (0,0 to 20,0) and top (0,10 to
/// 20,10) crossing the frame, its right side (20,0 to 20,10) inside it, a
/// rib (10,4 to 18,4) from the frame's notch into it, its left side
/// (0,0 to 0,10) outside and not selected. The linear parameter Length
/// (0,0 to 20,0, any value) stretches the plate's right part by its
/// change: the bottom, the top and the rib by their ends (index 1 each),
/// the right side whole.
fn plate() -> Door {
    let (mut d, block, e) = drawing_of(
        "Plate",
        &[
            [[0.0, 0.0], [20.0, 0.0]],
            [[20.0, 0.0], [20.0, 10.0]],
            [[0.0, 10.0], [20.0, 10.0]],
            [[10.0, 4.0], [18.0, 4.0]],
            [[0.0, 0.0], [0.0, 10.0]],
        ],
    );
    let [xdic, graph, length, stretch] = [(); 4].map(|_| d.next_handle());
    let v = Version::R2010;
    let mut action = Out::in_version(v);
    action
        .action(2, "StretchRight", 4, &[])
        .conn(1, "EndXDelta")
        .conn(1, "EndYDelta")
        .bl(PLATE_FRAME.len() as i32);
    for c in PLATE_FRAME {
        action.rd(c[0]).rd(c[1]);
    }
    action
        .bl(3)
        .bl(1)
        .bl(1)
        .bl(1)
        .bl(1)
        .bl(1)
        .bl(1)
        .bl(0)
        .bd(1.0)
        .bd(0.0)
        .rc(0);
    let nodes = vec![
        node(
            "BLOCKLINEARPARAMETER",
            length,
            graph,
            Out::in_version(v)
                .parameter(1, "Length")
                .two_points([0.0, 0.0], [20.0, 0.0])
                .t("Length")
                .t("Sets the length")
                .bd(-5.0)
                .values(0, &[]),
            &[],
        ),
        node(
            "BLOCKSTRETCHACTION",
            stretch,
            graph,
            &action,
            &[e[0], e[1], e[2], e[3], e[0], e[2], e[3]],
        ),
    ];
    with_graph(&mut d, block, xdic, graph, nodes);
    Door { d, block, e }
}

/// A scale action of the parameter of id 1 on one entity: its own base,
/// or (`dependent`) the parameter's base plus `offset`.
fn scale(
    id: i32,
    name: &str,
    scale_type: u8,
    base: [f64; 2],
    dependent: bool,
    offset: [f64; 2],
) -> Out {
    let mut o = Out::in_version(Version::R2010);
    o.action(id, name, 1, &[])
        .p(base)
        .conn(1, "UpdatedBaseX")
        .conn(1, "UpdatedBaseY")
        .b(dependent)
        .p(offset)
        .conn(1, "Scale")
        .conn(1, "XScale")
        .conn(1, "YScale")
        .rc(scale_type);
    o
}

/// A sign of four lines and the XY parameter Size (0,0 to 6,8, any
/// values; its diagonal 10): the first line (0,-10 to 8,-6) scaled by the
/// diagonal's ratio about 0,-10, the second (0,-20 to 8,-16) by the
/// horizontal distance's about 0,-20, the third (0,-30 to 8,-26) by the
/// vertical distance's about the parameter's base plus 0,-30; the fourth
/// (0,0 to 6,8) in no action.
fn sign() -> Door {
    let (mut d, block, e) = drawing_of(
        "Sign",
        &[
            [[0.0, -10.0], [8.0, -6.0]],
            [[0.0, -20.0], [8.0, -16.0]],
            [[0.0, -30.0], [8.0, -26.0]],
            [[0.0, 0.0], [6.0, 8.0]],
        ],
    );
    let [xdic, graph, size, diagonal, by_x, by_y] = [(); 6].map(|_| d.next_handle());
    let v = Version::R2010;
    let nodes = vec![
        node(
            "BLOCKXYPARAMETER",
            size,
            graph,
            Out::in_version(v)
                .parameter(1, "Size")
                .two_points([0.0, 0.0], [6.0, 8.0])
                .t("Height")
                .t("Width")
                .t("Sets the height")
                .t("Sets the width")
                .bd(1.0)
                .bd(1.0)
                .values(0, &[])
                .values(0, &[]),
            &[],
        ),
        node(
            "BLOCKSCALEACTION",
            diagonal,
            graph,
            &scale(2, "ScaleByDiagonal", 0, [0.0, -10.0], false, [0.0, 0.0]),
            &[e[0]],
        ),
        node(
            "BLOCKSCALEACTION",
            by_x,
            graph,
            &scale(3, "ScaleByWidth", 1, [0.0, -20.0], false, [0.0, 0.0]),
            &[e[1]],
        ),
        node(
            "BLOCKSCALEACTION",
            by_y,
            graph,
            &scale(4, "ScaleByHeight", 2, [0.0, 0.0], true, [0.0, -30.0]),
            &[e[2]],
        ),
    ];
    with_graph(&mut d, block, xdic, graph, nodes);
    Door { d, block, e }
}

/// Lines as [`shown_lines`] gives them: each by its two ends in order of
/// x, then y, sorted.
fn sorted(lines: &[Segment]) -> Vec<Segment> {
    let round = |p: [f64; 2]| [(p[0] * 1e6).round() / 1e6, (p[1] * 1e6).round() / 1e6];
    let mut out: Vec<Segment> = lines
        .iter()
        .map(|l| {
            let (a, b) = (round(l[0]), round(l[1]));
            if a <= b { [a, b] } else { [b, a] }
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

/// The lines MitCad builds for a reference's current values.
fn built_lines(d: &Drafting, reference: Handle) -> Vec<Segment> {
    let (_, def, values) = prepared(d, &SpaceId::Model, reference).unwrap();
    let built = build(d, &def, &values).unwrap();
    assert!(built.lost.is_empty(), "{:?}", built.lost);
    let lines: Vec<Segment> = built
        .entities
        .iter()
        .filter_map(|x| match &x.kind {
            EntityKind::Line(l) => Some([l.start, l.end]),
            _ => None,
        })
        .collect();
    sorted(&lines)
}

/// A reference of the block at 100,100 as a drawing stores one with a
/// state of its own: its record of the parameter of id 1 (its base at
/// 0,0, its end at `end`) and its block of that state, whose lines are
/// `lines` in the block's order.
fn stored(f: &mut Door, end: [f64; 2], lines: &[Segment]) -> Handle {
    let r = placed(f);
    let dynamic = f.block;
    let d = &mut f.d;
    let (base, mut entities) = {
        let own = d.tables.blocks.get(dynamic).unwrap();
        let entities: Vec<Entity> = own.entities.iter().map(|x| (**x).clone()).collect();
        (own.base, entities)
    };
    assert_eq!(entities.len(), lines.len());
    for (x, l) in entities.iter_mut().zip(lines) {
        x.kind = EntityKind::Line(Line {
            start: l[0],
            end: l[1],
        });
        renew(x, d);
    }
    let representation_block = d.next_handle();
    let mut block = BlockDef::new(representation_block, &free_name(d), base);
    block.anonymous = true;
    block.attached.xdata.push(XData {
        app: REPRESENTATION_TAG.to_string(),
        groups: vec![RawGroup::new(1070, "1"), RawGroup::new(1005, dynamic.hex())],
    });
    block.entities = Store::from_items(entities)
        .map_err(|_| "the stored block's entities")
        .unwrap();
    d.tables_mut().blocks.insert(block);

    let [xdic, representation, cache, data, record] = [(); 5].map(|_| d.next_handle());
    let mut groups = vec![
        RawGroup::new(330, data.hex()),
        RawGroup::new(100, "AcDbXrecord"),
        RawGroup::new(280, "1"),
        RawGroup::new(1071, "18597260"),
        RawGroup::new(1071, "25303744"),
        RawGroup::new(70, "25"),
        RawGroup::new(70, "104"),
    ];
    for [x, y, z] in [[0.0, 0.0, 0.0], [end[0], end[1], 0.0], [0.0, 0.0, 1.0]] {
        groups.push(RawGroup::new(10, x.to_string()));
        groups.push(RawGroup::new(20, y.to_string()));
        groups.push(RawGroup::new(30, z.to_string()));
    }
    let objects = [
        dictionary(xdic, r, &[(REPRESENTATION, representation)]),
        dictionary(representation, xdic, &[(APP_DATA_CACHE, cache)]),
        dictionary(cache, representation, &[(ENHANCED_BLOCK_DATA, data)]),
        dictionary(data, cache, &[("1", record)]),
        RawObject {
            kind: "XRECORD".to_string(),
            handle: record,
            groups,
        },
    ];
    for o in objects {
        d.objects.push(o);
    }
    assert!(d.model.modify(r, |e| {
        e.common.attached.xdictionary = xdic;
        if let EntityKind::Insert(i) = &mut e.kind {
            i.block = representation_block;
        }
    }));
    r
}

/// The plate stretched to a length: what lay inside the frame moved by
/// `by`, the crossing lines' ends inside it too, the rib's end in the
/// notch and the left side kept; in the block's order.
fn plate_at(by: f64) -> Vec<Segment> {
    let x = 20.0 + by;
    vec![
        [[0.0, 0.0], [x, 0.0]],
        [[x, 0.0], [x, 10.0]],
        [[0.0, 10.0], [x, 10.0]],
        [[10.0, 4.0], [18.0 + by, 4.0]],
        [[0.0, 0.0], [0.0, 10.0]],
    ]
}

/// The sign scaled: the first line by `diagonal` about 0,-10, the second
/// by `x` about 0,-20, the third by `y` about 0,-30; in the block's order.
fn sign_at(diagonal: f64, x: f64, y: f64) -> Vec<Segment> {
    let scaled =
        |about: [f64; 2], k: f64| -> Segment { [about, [about[0] + 8.0 * k, about[1] + 4.0 * k]] };
    vec![
        scaled([0.0, -10.0], diagonal),
        scaled([0.0, -20.0], x),
        scaled([0.0, -30.0], y),
        [[0.0, 0.0], [6.0, 8.0]],
    ]
}

#[test]
fn a_point_is_in_a_polygonal_frame_by_the_frame_s_shape() {
    let frame = PLATE_FRAME.to_vec();
    // In the L's foot, in its upright, on an edge and on its inner corner.
    for p in [
        [20.0, 0.0],
        [18.0, 4.0],
        [20.0, 10.0],
        [5.0, 8.0],
        [15.0, 6.0],
    ] {
        assert!(in_polygon(p, &frame), "{p:?} is in the frame");
    }
    // In the notch (within the bounding rectangle), left of it, below it.
    for p in [[10.0, 4.0], [14.0, 0.0], [0.0, 10.0], [20.0, -3.0]] {
        assert!(!in_polygon(p, &frame), "{p:?} is not in the frame");
    }
    // The same frame closed by its first corner again.
    let mut closed = frame.clone();
    closed.push(frame[0]);
    assert!(in_polygon([18.0, 4.0], &closed) && !in_polygon([10.0, 4.0], &closed));
}

#[test]
fn the_frame_s_corners_and_the_scale_types_decode() {
    let f = plate();
    let b = dynamic_block(&f.d, f.block).unwrap();
    assert_eq!(b.actions.len(), 1);
    assert_eq!(b.actions[0].selection, f.e[..4].to_vec());
    match &b.actions[0].kind {
        ActionKind::Stretch {
            frame, stretched, ..
        } => {
            assert_eq!(frame, &PLATE_FRAME.to_vec());
            assert_eq!(
                stretched,
                &vec![(f.e[0], vec![1]), (f.e[2], vec![1]), (f.e[3], vec![1])]
            );
        }
        other => panic!("{other:?}"),
    }

    let f = sign();
    let b = dynamic_block(&f.d, f.block).unwrap();
    let scales: Vec<(u8, bool, u32)> = b
        .actions
        .iter()
        .map(|a| match &a.kind {
            ActionKind::Scale {
                scale_type,
                dependent,
                parameter,
                ..
            } => (*scale_type, *dependent, *parameter),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(scales, vec![(0, false, 1), (1, false, 1), (2, true, 1)]);
}

#[test]
fn a_polygonal_frame_stretches_what_lies_in_it() {
    let mut f = plate();
    let r = placed(&mut f);
    assert_eq!(values_of(&f.d, r)["Length"], (number(20.0), true));
    let set = set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Length", &number(26.0)).unwrap();
    assert!(!set.reset);
    // The rib's end in the frame moved, its start in the notch kept (a
    // frame taken as its bounding rectangle would move both).
    assert_eq!(shown_lines(&f.d, r), sorted(&plate_at(6.0)));
    assert_eq!(values_of(&f.d, r)["Length"].0, number(26.0));
    // Shorter: the same ends back past where they were.
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Length", &number(14.0)).unwrap();
    assert_eq!(shown_lines(&f.d, r), sorted(&plate_at(-6.0)));
    // The block's own lines are untouched.
    assert_eq!(f.d.tables.blocks.get(f.block).unwrap().entities.len(), 5);
}

#[test]
fn a_reference_stored_with_a_stretched_state_builds_as_stored() {
    let mut f = plate();
    let r = stored(&mut f, [26.0, 0.0], &plate_at(6.0));
    assert_eq!(values_of(&f.d, r)["Length"].0, number(26.0));
    // What MitCad builds of the record's value is the stored state.
    assert_eq!(shown_lines(&f.d, r), sorted(&plate_at(6.0)));
    assert_eq!(built_lines(&f.d, r), shown_lines(&f.d, r));
    // Another value goes into the record and is drawn.
    let set = set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Length", &number(14.0)).unwrap();
    assert!(set.record, "the record took the value");
    assert_eq!(shown_lines(&f.d, r), sorted(&plate_at(-6.0)));
    assert_eq!(values_of(&f.d, r)["Length"].0, number(14.0));
}

#[test]
fn an_xy_scale_takes_its_diagonal_its_horizontal_or_its_vertical_distance() {
    let mut f = sign();
    let r = placed(&mut f);
    assert_eq!(
        values_of(&f.d, r)["Size"],
        (DynamicValue::Pair([6.0, 8.0]), true)
    );
    // 24 by 7: the diagonal 25 (2.5 times 10), the width 4 times 6, the
    // height 7/8 of 8; each line scaled the same in both directions.
    let set = set_dynamic_value(
        &mut f.d,
        &SpaceId::Model,
        r,
        "Size",
        &DynamicValue::Pair([24.0, 7.0]),
    )
    .unwrap();
    assert!(!set.reset);
    assert_eq!(shown_lines(&f.d, r), sorted(&sign_at(2.5, 4.0, 0.875)));
    // 6 by 4.5: the diagonal 7.5, the width kept (its line too), the
    // height 4.5/8.
    set_dynamic_value(
        &mut f.d,
        &SpaceId::Model,
        r,
        "Size",
        &DynamicValue::Pair([6.0, 4.5]),
    )
    .unwrap();
    assert_eq!(shown_lines(&f.d, r), sorted(&sign_at(0.75, 1.0, 0.5625)));
    assert_eq!(values_of(&f.d, r)["Size"].0, DynamicValue::Pair([6.0, 4.5]));
}

#[test]
fn a_reference_stored_with_a_scaled_state_builds_as_stored() {
    let mut f = sign();
    let r = stored(&mut f, [24.0, 7.0], &sign_at(2.5, 4.0, 0.875));
    assert_eq!(
        values_of(&f.d, r)["Size"].0,
        DynamicValue::Pair([24.0, 7.0])
    );
    assert_eq!(shown_lines(&f.d, r), sorted(&sign_at(2.5, 4.0, 0.875)));
    assert_eq!(built_lines(&f.d, r), shown_lines(&f.d, r));
    // Its height alone set: the width's scale stays 4, the diagonal's
    // follows (24 by 10: 26, 2.6 times 10), the height's 10/8.
    let set = set_dynamic_value(
        &mut f.d,
        &SpaceId::Model,
        r,
        "Size",
        &DynamicValue::Pair([24.0, 10.0]),
    )
    .unwrap();
    assert!(set.record, "the record took the value");
    assert_eq!(shown_lines(&f.d, r), sorted(&sign_at(2.6, 4.0, 1.25)));
    assert_eq!(
        values_of(&f.d, r)["Size"].0,
        DynamicValue::Pair([24.0, 10.0])
    );
}
