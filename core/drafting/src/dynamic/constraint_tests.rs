// SPDX-License-Identifier: MIT
//! Tests of a value the block's own constraints drive (mitcad#5230): the
//! synthetic door's vertical constraint parameter H made the dimension of
//! a distance in a constraint group of the door's right jamb and head
//! (its bytes in the layout `dxf/native_constraints.rs` reads, mitcad#5117),
//! set and solved by the drafting solver; a group MitCad does not take
//! leaves the value refused in words. A parameter node held but not read
//! (an aligned constraint parameter, a rotation parameter) is refused by
//! its name (mitcad#5327).

use super::values_tests::{Door, door, number, placed, shown_lines, values_of};
use super::*;
use crate::dxf::native_constraint_tests::{N, group_object, rel};
use crate::dxf::native_constraints::fixture;
use crate::raw::RawObject;
use crate::space::SpaceId;

/// The format's dependency classes' numbers, as the fixtures write them.
const GEOMETRY: u16 = 503;
const DEPENDENCY: u16 = 505;

/// The door with a constraint group: its right jamb (30,0 to 30,5)
/// vertical, its start fixed, its end on the head's end, and the distance
/// of its ends upwards H's dimension. `rigid` adds a rigid set, which
/// MitCad's constraints do not take.
fn constrained(rigid: bool) -> Door {
    let mut f = door();
    let def = dynamic_block(&f.d, f.block).unwrap();
    let h = def.parameters.iter().find(|p| p.name == "H").unwrap().node;
    let (jamb, head) = (f.e[1], f.e[3]);
    let [network, group, on_jamb, on_head, value, dimension] = [(); 6].map(|_| f.d.next_handle());
    let mut vertical = rel(10, "AcVerticalConstraint", &[1, 3]);
    if let N::Rel { datum, .. } = &mut vertical {
        *datum = Some(3);
    }
    let mut nodes = vec![
        N::Line(1, on_jamb.0, [30.0, 0.0], [30.0, 5.0]),
        N::Line(2, on_head.0, [0.0, 5.0], [30.0, 5.0]),
        N::Datum(3),
        N::Point(4, 0, 1),
        N::Point(5, 1, 1),
        N::Point(6, 1, 2),
        vertical,
        rel(11, "AcFixedConstraint", &[4]),
        rel(12, "AcPointCoincidenceConstraint", &[5, 6]),
        N::Rel {
            id: 13,
            class: "AcDistanceConstraint",
            links: vec![4, 5],
            implied: false,
            datum: None,
            dependencies: Some((value.0, dimension.0)),
            direction: Some([0.0, 1.0, 0.0]),
        },
    ];
    if rigid {
        nodes.push(N::Rigid(14, vec![2]));
    }
    let dependencies = [on_jamb.0, on_head.0, value.0, dimension.0];
    f.d.objects.push(RawObject {
        kind: "ACDBASSOC2DCONSTRAINTGROUP".to_string(),
        handle: group,
        groups: group_object(group.0, network.0, &dependencies, &nodes),
    });
    for (dep, class, target) in [
        (on_jamb, GEOMETRY, jamb),
        (on_head, GEOMETRY, head),
        (dimension, DEPENDENCY, h),
    ] {
        f.d.objects.push(RawObject {
            kind: "ACDBASSOCDEPENDENCY".to_string(),
            handle: dep,
            groups: fixture::object(class, dep.0, group.0, |_| {}, &[], &[(4, target.0)]),
        });
    }
    f
}

#[test]
fn a_value_the_block_s_constraints_drive_is_solved() {
    let mut f = constrained(false);
    let r = placed(&mut f);
    // H is settable now; W, whose dimension no group names, is not.
    let values = values_of(&f.d, r);
    assert_eq!(values["H"], (number(5.0), true));
    assert_eq!(values["W"], (number(30.0), false));

    let set = set_dynamic_value(&mut f.d, &SpaceId::Model, r, "H", &number(6.0)).unwrap();
    assert_eq!(set.value, number(6.0));
    assert!(!set.reset);
    // The jamb 6 high, the head's end on its end; the rest as it was.
    let lines = shown_lines(&f.d, r);
    assert!(lines.contains(&[[30.0, 0.0], [30.0, 6.0]]), "{lines:?}");
    assert!(lines.contains(&[[0.0, 5.0], [30.0, 6.0]]), "{lines:?}");
    assert!(lines.contains(&[[0.0, 0.0], [30.0, 0.0]]), "{lines:?}");
    assert!(lines.contains(&[[0.0, 0.0], [0.0, 5.0]]), "{lines:?}");
    assert_eq!(values_of(&f.d, r)["H"].0, number(6.0));
    // The block's own entities are untouched.
    let own = &f.d.tables.blocks.get(f.block).unwrap().entities;
    match &own.get(f.e[1]).unwrap().kind {
        crate::entity::EntityKind::Line(l) => assert_eq!(l.end, [30.0, 5.0]),
        other => panic!("{other:?}"),
    }
    // H's grip follows: the end of its parameter at 6 from its base.
    let e = f.d.model.get(r).unwrap().clone();
    let grip = dynamic_grips(&f.d, &e)
        .into_iter()
        .find(|g| g.parameter == "H")
        .unwrap();
    assert_eq!(grip.shape, GripShape::ArrowPair);
    assert!((grip.at[0] - 98.0).abs() < 1e-9 && (grip.at[1] - 106.0).abs() < 1e-9);
}

#[test]
fn a_constraint_value_outside_its_list_or_a_group_not_taken_is_refused() {
    let mut f = constrained(false);
    let r = placed(&mut f);
    assert_eq!(
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, "H", &number(7.0)).unwrap_err(),
        "The value is not one of those “H” takes."
    );

    let mut f = constrained(true);
    let r = placed(&mut f);
    let before = f.d.clone();
    assert_eq!(values_of(&f.d, r)["H"], (number(5.0), false));
    assert_eq!(
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, "H", &number(6.0)).unwrap_err(),
        "The block's constraints drive “H”: MitCad does not set it."
    );
    assert!(f.d == before, "nothing changed");
}

/// The door with two more parameter nodes in its graph, of classes whose
/// layouts no file MitCad may use has shown (mitcad#5327): an aligned
/// constraint parameter D1 and a rotation parameter Turn, each with only
/// the head every node has (their own data is not decoded).
fn with_unread_parameters() -> Door {
    use super::values_tests::{Out, node};
    use crate::raw::RawGroup;
    use mitcad_dwg::Version;
    use mitcad_dwg::bits::BitWriter;

    let mut f = door();
    let def = dynamic_block(&f.d, f.block).unwrap();
    let graph = def.graph;
    let xdic = f.d.tables.blocks.get(f.block).unwrap().attached.xdictionary;
    let [aligned, rotation] = [(); 2].map(|_| f.d.next_handle());
    f.d.objects.push(node(
        "BLOCKALIGNEDCONSTRAINTPARAMETER",
        aligned,
        graph,
        Out::in_version(Version::R2010).parameter(16, "D1"),
        &[],
    ));
    f.d.objects.push(node(
        "BLOCKROTATIONPARAMETER",
        rotation,
        graph,
        Out::in_version(Version::R2010).parameter(17, "Turn"),
        &[],
    ));
    let owned: Vec<(u8, u64)> = def
        .nodes
        .iter()
        .map(|n| n.handle)
        .chain([aligned, rotation])
        .map(|h| (3, h.0))
        .collect();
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
    assert!(f.d.objects.modify(graph, |o| o.groups = groups));
    f
}

#[test]
fn a_parameter_held_but_not_read_is_refused_by_its_name() {
    let mut f = with_unread_parameters();
    let def = dynamic_block(&f.d, f.block).unwrap();
    // Held by class, not decoded; the decoded ones as before.
    assert_eq!(def.kept.get("BLOCKALIGNEDCONSTRAINTPARAMETER"), Some(&1));
    assert_eq!(def.kept.get("BLOCKROTATIONPARAMETER"), Some(&1));
    assert!(
        def.parameters
            .iter()
            .all(|p| p.name != "D1" && p.name != "Turn")
    );
    assert!(def.parameters.iter().any(|p| p.name == "H"));

    let r = placed(&mut f);
    let before = f.d.clone();
    assert_eq!(
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, "d1", &number(6.0)).unwrap_err(),
        "The block's constraints drive “D1” in a form MitCad does not read: it is not set."
    );
    assert_eq!(
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, " Turn ", &number(0.5)).unwrap_err(),
        "MitCad does not read the block's parameter “Turn”: it is not set."
    );
    assert_eq!(
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Depth", &number(6.0)).unwrap_err(),
        "The block has no parameter “Depth”."
    );
    assert!(f.d == before, "nothing changed");
    // A decoded parameter is set as before.
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(36.0)).unwrap();
}
