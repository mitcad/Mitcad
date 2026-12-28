// SPDX-License-Identifier: MIT
//! A dynamic block's parameters and actions decoded and a reference's
//! values set (mitcad#5191): a door block whose graph holds every kind
//! `layout.rs` decodes, written in the samples' layouts; its values read
//! and set (a stretch, a move, a scale, a flip, a lookup row), a
//! visibility state set on a stretched reference, the values in the
//! reference's records, a drawing with a changed reference written as DXF
//! and read back; the sample drawings' parameters and actions when
//! `MITCAD_DWG_SAMPLES` is set.

use std::collections::BTreeMap;

use mitcad_dwg::Version;
use mitcad_dwg::bits::BitWriter;

use super::layout::{ActionKind, ParameterKind};
use super::tests::{dictionary, line};
use super::*;
use crate::blocks::{InsertSpec, Originals};
use crate::entity::EntityKind;
use crate::raw::{RawGroup, RawObject};
use crate::space::{Drafting, SpaceId};

/// A node's data and strings, written in the layouts of `layout.rs`, in
/// a version (its texts inline before R2007, mitcad#5230).
pub(super) struct Out {
    w: BitWriter,
    s: Vec<String>,
    v: Version,
}

impl Out {
    pub(super) fn in_version(v: Version) -> Out {
        Out {
            w: BitWriter::new(v),
            s: Vec::new(),
            v,
        }
    }

    pub(super) fn t(&mut self, s: &str) -> &mut Out {
        if self.v < Version::R2007 {
            self.w.text8(s);
        } else {
            self.s.push(s.to_string());
        }
        self
    }

    pub(super) fn bl(&mut self, v: i32) -> &mut Out {
        self.w.bl(v);
        self
    }

    pub(super) fn bs(&mut self, v: i16) -> &mut Out {
        self.w.bs(v);
        self
    }

    pub(super) fn bd(&mut self, v: f64) -> &mut Out {
        self.w.bd(v);
        self
    }

    pub(super) fn b(&mut self, v: bool) -> &mut Out {
        self.w.bit(v);
        self
    }

    pub(super) fn rc(&mut self, v: u8) -> &mut Out {
        self.w.rc(v);
        self
    }

    pub(super) fn rd(&mut self, v: f64) -> &mut Out {
        self.w.rd(v);
        self
    }

    pub(super) fn p(&mut self, p: [f64; 2]) -> &mut Out {
        self.w.bd3([p[0], p[1], 0.0]);
        self
    }

    pub(super) fn conn(&mut self, node: i32, name: &str) -> &mut Out {
        self.bl(node).t(name)
    }

    /// The head of every node: its evaluation expression and element.
    pub(super) fn head(&mut self, id: i32, name: &str) -> &mut Out {
        self.bl(-1).bl(29).bl(2).bs(-9999).bl(id);
        self.t(name).bl(29).bl(2).bl(0)
    }

    /// A parameter's head and flags.
    pub(super) fn parameter(&mut self, id: i32, name: &str) -> &mut Out {
        self.head(id, name).b(true).b(false)
    }

    pub(super) fn one_point(&mut self, p: [f64; 2]) -> &mut Out {
        self.p(p).bl(0).bl(0).bl(0)
    }

    pub(super) fn two_points(&mut self, base: [f64; 2], end: [f64; 2]) -> &mut Out {
        self.p(base).p(end);
        for _ in 0..8 {
            self.bl(0);
        }
        self.bs(0)
    }

    pub(super) fn values(&mut self, flags: i32, list: &[f64]) -> &mut Out {
        self.bl(flags).bd(0.0).bd(0.0).bd(0.0).bl(list.len() as i32);
        for v in list {
            self.bd(*v);
        }
        self
    }

    /// An action's head: its display location, selection's count and
    /// dependencies.
    pub(super) fn action(
        &mut self,
        id: i32,
        name: &str,
        selected: usize,
        depends: &[i32],
    ) -> &mut Out {
        self.head(id, name)
            .p([0.0, 0.0])
            .bl(selected as i32)
            .bl(depends.len() as i32);
        for d in depends {
            self.bl(*d);
        }
        self
    }
}

/// A node kept as stored with what `out` wrote, in its version's frame.
pub(super) fn node(
    kind: &str,
    handle: Handle,
    graph: Handle,
    out: &Out,
    handles: &[Handle],
) -> RawObject {
    let strings: Vec<&str> = out.s.iter().map(String::as_str).collect();
    let handles: Vec<(u8, u64)> = handles.iter().map(|h| (4, h.0)).collect();
    let mut groups = vec![RawGroup::new(330, graph.hex())];
    groups.extend(super::versions::fixture::object(
        out.v,
        600,
        handle.0,
        graph.0,
        &|w: &mut BitWriter| {
            w.append(&out.w);
        },
        &strings,
        &handles,
    ));
    RawObject {
        kind: kind.to_string(),
        handle,
        groups,
    }
}

/// The door's entities (threshold, right jamb, left jamb, head, open
/// leaf, closed leaf) and nodes.
pub(super) struct Door {
    pub d: Drafting,
    pub block: Handle,
    pub e: Vec<Handle>,
}

/// A door of six lines whose graph holds: the linear parameter Width
/// (Door Size, 0,0 to 30,0, listed 24, 28, 32, 36) with a stretch of the
/// door's right side, a move of the hinge's line by half its change and a
/// scale of the open leaf; the flip parameter Hinge (Left, Right) on the
/// line x = 15 with its flip of the whole door; a base point at 0,0; the
/// visibility parameter Opening (Open: the open leaf, Closed: the closed
/// one); an XY parameter, an alignment, a lookup parameter Sizes (Narrow:
/// 24, Wide: 36) with its table, a horizontal and a vertical constraint
/// parameter; and a grip, kept as stored.
pub(super) fn door() -> Door {
    door_in(Version::R2010)
}

/// The door with its nodes kept in a version's frame (mitcad#5230), the
/// drawing's `$ACADVER` that version's (none for R2010, as a drawing made
/// in MitCad has).
pub(super) fn door_in(v: Version) -> Door {
    let mut d = Drafting::new();
    if v != Version::R2010 {
        d.header_mut().others.push(crate::header::HeaderVar {
            name: "$ACADVER".to_string(),
            groups: vec![RawGroup::new(1, v.id())],
        });
    }
    let lines = [
        line(&mut d, [0.0, 0.0], [30.0, 0.0]),
        line(&mut d, [30.0, 0.0], [30.0, 5.0]),
        line(&mut d, [0.0, 0.0], [0.0, 5.0]),
        line(&mut d, [0.0, 5.0], [30.0, 5.0]),
        line(&mut d, [0.0, 0.0], [0.0, 30.0]),
        line(&mut d, [0.0, 1.0], [30.0, 1.0]),
    ];
    let (block, _) = d
        .define_block(
            &SpaceId::Model,
            "Door",
            [0.0, 0.0],
            &lines,
            Originals::Delete,
        )
        .unwrap();
    let e = d.tables.blocks.get(block).unwrap().entities.handles();
    let [xdic, graph] = [(); 2].map(|_| d.next_handle());
    let n: Vec<Handle> = (0..15).map(|_| d.next_handle()).collect();
    // The nodes' handles by id: 1 to 9 the parameters, 10 to 14 the
    // actions, 0 the grip.
    let (width, hinge, base_point, opening) = (n[1], n[2], n[3], n[4]);
    let objects = [
        node(
            "BLOCKLINEARPARAMETER",
            width,
            graph,
            Out::in_version(v)
                .parameter(1, "Width")
                .two_points([0.0, 0.0], [30.0, 0.0])
                .t("Door Size")
                .t("Sets the door size")
                .bd(-15.0)
                .values(8, &[24.0, 28.0, 32.0, 36.0]),
            &[],
        ),
        node(
            "BLOCKFLIPPARAMETER",
            hinge,
            graph,
            Out::in_version(v)
                .parameter(2, "Hinge")
                .two_points([15.0, -5.0], [15.0, 10.0])
                .t("Hinge")
                .t("Sets the hinge side")
                .t("Left")
                .t("Right")
                .p([15.0, 12.0])
                .conn(20, "UpdatedFlip"),
            &[],
        ),
        node(
            "BLOCKBASEPOINTPARAMETER",
            base_point,
            graph,
            Out::in_version(v)
                .parameter(3, "Base Point")
                .one_point([0.0, 0.0])
                .p([0.0, 0.0]),
            &[],
        ),
        node(
            VISIBILITY,
            opening,
            graph,
            Out::in_version(v)
                .parameter(4, "Visibility State")
                .one_point([-5.0, 15.0])
                .b(true)
                .b(false)
                .bl(2)
                .bl(2)
                .bl(1)
                .bl(0)
                .bl(1)
                .bl(0)
                .t("Opening")
                .t("Shows the door open or closed")
                .t("Open")
                .t("Closed"),
            &[e[4], e[5], e[4], e[5]],
        ),
        node(
            "BLOCKXYPARAMETER",
            n[5],
            graph,
            Out::in_version(v)
                .parameter(5, "Size")
                .two_points([0.0, 0.0], [30.0, 5.0])
                .t("Height")
                .t("Width")
                .t("Sets the height")
                .t("Sets the width")
                .bd(1.0)
                .bd(1.0)
                .values(8, &[30.0, 36.0])
                .values(8, &[5.0, 6.0]),
            &[],
        ),
        node(
            "BLOCKALIGNMENTPARAMETER",
            n[6],
            graph,
            Out::in_version(v)
                .parameter(6, "Alignment")
                .two_points([0.0, 0.0], [30.0, 0.0])
                .b(true),
            &[],
        ),
        node(
            "BLOCKLOOKUPPARAMETER",
            n[7],
            graph,
            Out::in_version(v)
                .parameter(7, "Sizes")
                .one_point([40.0, 0.0])
                .t("Door Sizes")
                .t("Sets the door size by name")
                .bl(14),
            &[],
        ),
        node(
            "BLOCKHORIZONTALCONSTRAINTPARAMETER",
            n[8],
            graph,
            Out::in_version(v)
                .parameter(8, "W")
                .two_points([0.0, -2.0], [30.0, -2.0])
                .bd(-10.0)
                .values(1, &[])
                .t("W1")
                .t("W2")
                .t("W"),
            &[],
        ),
        node(
            "BLOCKVERTICALCONSTRAINTPARAMETER",
            n[9],
            graph,
            Out::in_version(v)
                .parameter(9, "H")
                .two_points([-2.0, 0.0], [-2.0, 5.0])
                .bd(-10.0)
                .values(8, &[4.0, 5.0, 6.0]),
            &[],
        ),
        // The stretch: the threshold, the head and the closed leaf partly
        // (their right ends), the right jamb whole.
        node(
            "BLOCKSTRETCHACTION",
            n[10],
            graph,
            Out::in_version(v)
                .action(10, "Stretch", 4, &[])
                .conn(1, "EndXDelta")
                .conn(1, "EndYDelta")
                .bl(2)
                .rd(34.0)
                .rd(7.0)
                .rd(26.0)
                .rd(-2.0)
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
                .rc(0),
            &[e[0], e[1], e[3], e[5], e[0], e[3], e[5]],
        ),
        node(
            "BLOCKMOVEACTION",
            n[11],
            graph,
            Out::in_version(v)
                .action(11, "MoveHinge", 1, &[2])
                .conn(1, "EndXDelta")
                .conn(1, "EndYDelta")
                .bd(0.5)
                .bd(0.0)
                .rc(0),
            &[hinge],
        ),
        node(
            "BLOCKFLIPACTION",
            n[12],
            graph,
            Out::in_version(v)
                .action(12, "FlipHinge", 8, &[3, 1])
                .conn(2, "Flip")
                .conn(2, "UpdatedFlip")
                .conn(2, "UpdatedBase")
                .conn(2, "UpdatedEnd"),
            &[e[0], e[1], e[2], e[3], e[4], e[5], base_point, width],
        ),
        node(
            "BLOCKSCALEACTION",
            n[13],
            graph,
            Out::in_version(v)
                .action(13, "ScaleLeaf", 1, &[])
                .p([0.0, 0.0])
                .conn(1, "UpdatedBaseX")
                .conn(1, "UpdatedBaseY")
                .b(true)
                .p([0.0, 0.0])
                .conn(1, "Scale")
                .conn(1, "XScale")
                .conn(1, "YScale")
                .rc(0),
            &[e[4]],
        ),
        node(
            "BLOCKLOOKUPACTION",
            n[14],
            graph,
            Out::in_version(v)
                .action(14, "SizeLookup", 0, &[])
                .bl(2)
                .bl(2)
                .t("24")
                .t("Narrow")
                .t("36")
                .t("Wide")
                .bl(1)
                .bl(40)
                .bl(2)
                .b(false)
                .b(false)
                .t("Custom")
                .t("UpdatedDistance")
                .bl(7)
                .bl(1)
                .bl(0)
                .b(true)
                .b(true)
                .t("Unlisted")
                .t("lookupString")
                .b(true),
            &[],
        ),
        node(
            "BLOCKLINEARGRIP",
            n[0],
            graph,
            Out::in_version(v).bl(0).t("Grip"),
            &[],
        ),
    ];
    d.objects
        .push(dictionary(xdic, block, &[(ENHANCED_BLOCK, graph)]));
    let owned: Vec<(u8, u64)> = n.iter().map(|h| (3, h.0)).collect();
    let mut groups = vec![RawGroup::new(330, xdic.hex())];
    groups.extend(super::versions::fixture::object(
        v,
        600,
        graph.0,
        xdic.0,
        &|w: &mut BitWriter| {
            w.bl(15);
        },
        &[],
        &owned,
    ));
    d.objects.push(RawObject {
        kind: GRAPH.to_string(),
        handle: graph,
        groups,
    });
    for o in objects {
        d.objects.push(o);
    }
    d.tables_mut()
        .blocks
        .get_mut(block)
        .unwrap()
        .attached
        .xdictionary = xdic;
    Door { d, block, e }
}

/// A reference of the door itself at 100,100.
pub(super) fn placed(f: &mut Door) -> Handle {
    let common = f.d.new_common();
    f.d.insert_block(
        &SpaceId::Model,
        common,
        &InsertSpec::at(f.block, [100.0, 100.0]),
    )
    .unwrap()
}

/// The lines of the block a reference shows, each as its two ends in
/// order of x, then y.
pub(super) fn shown_lines(d: &Drafting, reference: Handle) -> Vec<[[f64; 2]; 2]> {
    let e = d.model.get(reference).unwrap();
    let EntityKind::Insert(i) = &e.kind else {
        panic!("no reference");
    };
    let round = |p: [f64; 2]| [(p[0] * 1e6).round() / 1e6, (p[1] * 1e6).round() / 1e6];
    let mut out: Vec<[[f64; 2]; 2]> = d
        .tables
        .blocks
        .get(i.block)
        .unwrap()
        .entities
        .iter()
        .filter_map(|x| match &x.kind {
            EntityKind::Line(l) => {
                let (a, b) = (round(l.start), round(l.end));
                Some(if a <= b { [a, b] } else { [b, a] })
            }
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

/// A reference's values by parameter name.
pub(super) fn values_of(d: &Drafting, reference: Handle) -> BTreeMap<String, (DynamicValue, bool)> {
    let e = d.model.get(reference).unwrap();
    super::reference(d, e)
        .unwrap()
        .values
        .into_iter()
        .map(|v| (v.parameter, (v.value, v.settable)))
        .collect()
}

pub(super) fn number(v: f64) -> DynamicValue {
    DynamicValue::Number(v)
}

pub(super) fn text(t: &str) -> DynamicValue {
    DynamicValue::Text(t.to_string())
}

#[test]
fn every_decoded_kind_reads_from_a_synthetic_block() {
    let f = door();
    let b = dynamic_block(&f.d, f.block).unwrap();
    let kinds: Vec<(u32, ParameterKind)> = b.parameters.iter().map(|p| (p.id, p.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            (1, ParameterKind::Linear),
            (2, ParameterKind::Flip),
            (3, ParameterKind::BasePoint),
            (4, ParameterKind::Visibility),
            (5, ParameterKind::Xy),
            (6, ParameterKind::Alignment),
            (7, ParameterKind::Lookup),
            (8, ParameterKind::HorizontalConstraint),
            (9, ParameterKind::VerticalConstraint),
        ]
    );
    let width = &b.parameters[0];
    assert_eq!(
        (width.name.as_str(), width.label.as_str()),
        ("Width", "Door Size")
    );
    assert_eq!(width.points, vec![[0.0, 0.0], [30.0, 0.0]]);
    let values = width.values.as_ref().unwrap();
    assert_eq!(values.allowed(), Some(&[24.0, 28.0, 32.0, 36.0][..]));
    assert_eq!(b.parameters[1].states, vec!["Left", "Right"]);
    assert_eq!(b.parameters[3].states, vec!["Open", "Closed"]);
    let xy = &b.parameters[4];
    assert_eq!(xy.label, "Width");
    assert_eq!(xy.y_label.as_deref(), Some("Height"));
    assert_eq!(xy.values.as_ref().unwrap().list, vec![30.0, 36.0]);
    assert_eq!(xy.y_values.as_ref().unwrap().list, vec![5.0, 6.0]);
    assert_eq!(b.parameters[6].lookup_action, Some(14));
    assert_eq!(b.parameters[7].values.as_ref().unwrap().allowed(), None);
    assert_eq!(
        b.parameters[8].values.as_ref().unwrap().list,
        vec![4.0, 5.0, 6.0]
    );

    let names: Vec<&str> = b.actions.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Stretch",
            "MoveHinge",
            "FlipHinge",
            "ScaleLeaf",
            "SizeLookup"
        ]
    );
    match &b.actions[0].kind {
        ActionKind::Stretch {
            frame, stretched, ..
        } => {
            assert_eq!(frame, &vec![[34.0, 7.0], [26.0, -2.0]]);
            let partly: Vec<Handle> = stretched.iter().map(|(h, _)| *h).collect();
            assert_eq!(partly, vec![f.e[0], f.e[3], f.e[5]]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(b.actions[0].selection, vec![f.e[0], f.e[1], f.e[3], f.e[5]]);
    match &b.actions[1].kind {
        ActionKind::Move { multiplier, .. } => assert_eq!(*multiplier, 0.5),
        other => panic!("{other:?}"),
    }
    assert_eq!(b.actions[1].depends, vec![2]);
    assert!(matches!(
        b.actions[2].kind,
        ActionKind::Flip { parameter: 2 }
    ));
    assert!(matches!(
        b.actions[3].kind,
        ActionKind::Scale {
            dependent: true,
            parameter: 1,
            scale_type: 0,
            ..
        }
    ));
    match &b.actions[4].kind {
        ActionKind::Lookup { columns, rows } => {
            assert_eq!(rows, &vec![vec!["24", "Narrow"], vec!["36", "Wide"]]);
            assert!(columns[1].property && columns[1].reverse);
        }
        other => panic!("{other:?}"),
    }
    // The grip stays as stored; the visibility states read in their
    // whole layout.
    assert_eq!(b.kept, BTreeMap::from([("BLOCKLINEARGRIP".to_string(), 1)]));
    let v = b.visibility.as_ref().unwrap();
    assert_eq!(v.entities, vec![f.e[4], f.e[5]]);
    assert_eq!(v.states[1].entities, vec![f.e[5]]);
}

#[test]
fn a_reference_s_values_are_its_block_s_own_until_set() {
    let mut f = door();
    let r = placed(&mut f);
    let values = values_of(&f.d, r);
    assert_eq!(values["Width"], (number(30.0), true));
    assert_eq!(values["Hinge"], (text("Left"), true));
    assert_eq!(values["Visibility State"], (text("Open"), true));
    assert_eq!(values["Size"], (DynamicValue::Pair([30.0, 5.0]), true));
    // 30 is in no row of the table.
    assert_eq!(values["Sizes"], (text("Unlisted"), true));
    // The constraints' values are shown, not set.
    assert_eq!(values["W"], (number(30.0), false));
    assert_eq!(values["H"], (number(5.0), false));
    assert!(!values.contains_key("Base Point") && !values.contains_key("Alignment"));
}

#[test]
fn a_value_set_applies_its_parameter_s_actions() {
    let mut f = door();
    let r = placed(&mut f);
    let set = set_dynamic_value(&mut f.d, &SpaceId::Model, r, "door size", &number(36.0)).unwrap();
    assert_eq!(set.parameter, "Width");
    assert_eq!(set.value, number(36.0));
    assert!(!set.record && !set.reset);
    // Stretched: the threshold, the head and the right jamb; the open
    // leaf scaled by 36 / 30; the closed leaf hidden.
    assert_eq!(
        shown_lines(&f.d, r),
        vec![
            [[0.0, 0.0], [0.0, 5.0]],
            [[0.0, 0.0], [0.0, 36.0]],
            [[0.0, 0.0], [36.0, 0.0]],
            [[0.0, 5.0], [36.0, 5.0]],
            [[36.0, 0.0], [36.0, 5.0]],
        ]
    );
    let e = f.d.model.get(r).unwrap().clone();
    let own = e.common.attached.xdata_of(VALUES_APP).unwrap();
    assert_eq!(
        own.groups,
        vec![RawGroup::new(1071, "1"), RawGroup::new(1040, "36")]
    );
    let values = values_of(&f.d, r);
    assert_eq!(values["Width"].0, number(36.0));
    // The table's row now matches.
    assert_eq!(values["Sizes"].0, text("Wide"));
    // The block's own entities are untouched.
    assert_eq!(f.d.tables.blocks.get(f.block).unwrap().entities.len(), 6);
}

#[test]
fn a_visibility_state_set_on_a_stretched_reference_keeps_the_stretch() {
    let mut f = door();
    let r = placed(&mut f);
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(36.0)).unwrap();
    let set = set_visibility_state(&mut f.d, &SpaceId::Model, r, "closed").unwrap();
    assert!(!set.reset);
    // Still 36 wide; the closed leaf shown, stretched with the door.
    assert_eq!(
        shown_lines(&f.d, r),
        vec![
            [[0.0, 0.0], [0.0, 5.0]],
            [[0.0, 0.0], [36.0, 0.0]],
            [[0.0, 1.0], [36.0, 1.0]],
            [[0.0, 5.0], [36.0, 5.0]],
            [[36.0, 0.0], [36.0, 5.0]],
        ]
    );
    let values = values_of(&f.d, r);
    assert_eq!(values["Width"].0, number(36.0));
    assert_eq!(values["Visibility State"].0, text("Closed"));
    // And another value keeps the state.
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(28.0)).unwrap();
    let values = values_of(&f.d, r);
    assert_eq!(values["Visibility State"].0, text("Closed"));
    assert!(shown_lines(&f.d, r).contains(&[[0.0, 1.0], [28.0, 1.0]]));
}

#[test]
fn a_flip_mirrors_the_door_about_its_moved_line() {
    let mut f = door();
    let r = placed(&mut f);
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(36.0)).unwrap();
    let set = set_dynamic_value(&mut f.d, &SpaceId::Model, r, "hinge", &text("right")).unwrap();
    assert_eq!(set.value, text("Right"));
    // The hinge's line moved to x = 18 with half the stretch; the door
    // mirrored about it, then taken back to its base point.
    assert_eq!(
        shown_lines(&f.d, r),
        vec![
            [[-36.0, 0.0], [-36.0, 5.0]],
            [[-36.0, 0.0], [0.0, 0.0]],
            [[-36.0, 5.0], [0.0, 5.0]],
            [[0.0, 0.0], [0.0, 5.0]],
            [[0.0, 0.0], [0.0, 36.0]],
        ]
    );
    let e = f.d.model.get(r).unwrap().clone();
    let own = &e.common.attached.xdata_of(VALUES_APP).unwrap().groups;
    assert_eq!(
        own,
        &vec![
            RawGroup::new(1071, "1"),
            RawGroup::new(1040, "36"),
            RawGroup::new(1071, "2"),
            RawGroup::new(1000, "Right"),
        ]
    );
}

#[test]
fn a_lookup_row_sets_the_parameters_its_table_names() {
    let mut f = door();
    let r = placed(&mut f);
    let set =
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Door Sizes", &text("narrow")).unwrap();
    assert_eq!(set.value, text("Narrow"));
    let values = values_of(&f.d, r);
    assert_eq!(values["Width"].0, number(24.0));
    assert_eq!(values["Sizes"].0, text("Narrow"));
    assert!(shown_lines(&f.d, r).contains(&[[0.0, 0.0], [24.0, 0.0]]));
}

#[test]
fn a_value_the_parameter_does_not_take_is_refused_in_words() {
    let mut f = door();
    let r = placed(&mut f);
    let before = f.d.clone();
    let space = SpaceId::Model;
    let refused = |d: &mut Drafting, name: &str, v: DynamicValue| {
        set_dynamic_value(d, &space, r, name, &v).unwrap_err()
    };
    assert_eq!(
        refused(&mut f.d, "Width", number(25.0)),
        "The value is not one of those “Door Size” takes."
    );
    assert_eq!(
        refused(&mut f.d, "Width", number(-1.0)),
        "The value of “Door Size” must be more than zero."
    );
    assert_eq!(
        refused(&mut f.d, "W", number(20.0)),
        "The block's constraints drive “W”: MitCad does not set it."
    );
    assert_eq!(
        refused(&mut f.d, "Depth", number(20.0)),
        "The block has no parameter “Depth”."
    );
    assert_eq!(
        refused(&mut f.d, "Hinge", text("Up")),
        "“Hinge” has no state “Up”."
    );
    assert_eq!(
        refused(&mut f.d, "Sizes", text("Huge")),
        "“Door Sizes” has no row “Huge”."
    );
    assert!(f.d == before, "nothing changed");
    // The block's own value is taken though no list holds it.
    set_dynamic_value(&mut f.d, &space, r, "Width", &number(30.0)).unwrap();
}

/// A record of a reference's node in `data`, its groups after the two
/// 70 groups the samples' records start with.
fn record(handle: Handle, data: Handle, tail: &[(i32, &str)]) -> RawObject {
    let mut groups = vec![
        RawGroup::new(330, data.hex()),
        RawGroup::new(100, "AcDbXrecord"),
        RawGroup::new(280, "1"),
        RawGroup::new(1071, "18597260"),
        RawGroup::new(1071, "25303744"),
        RawGroup::new(70, "25"),
        RawGroup::new(70, "104"),
    ];
    groups.extend(tail.iter().map(|(c, v)| RawGroup::new(*c, *v)));
    RawObject {
        kind: "XRECORD".to_string(),
        handle,
        groups,
    }
}

/// A two-point parameter's record: its base at 0,0, its end at `end`,0.
fn points_to(end: &str) -> Vec<(i32, &str)> {
    vec![
        (10, "0"),
        (20, "0"),
        (30, "0"),
        (10, end),
        (20, "0"),
        (30, "0"),
        (10, "0"),
        (20, "0"),
        (30, "1"),
    ]
}

/// The door's reference with records of its width (28 wide) and its
/// hinge (not flipped) as the samples' references have them.
fn with_records(f: &mut Door) -> (Handle, Handle, Handle) {
    let r = placed(f);
    let d = &mut f.d;
    let [xdic, representation, cache, data, width, hinge] = [(); 6].map(|_| d.next_handle());
    let flip = [
        (10, "15"),
        (20, "-5"),
        (30, "0"),
        (10, "15"),
        (20, "10"),
        (30, "0"),
        (10, "0"),
        (20, "0"),
        (30, "1"),
        (70, "0"),
    ];
    let objects = [
        dictionary(xdic, r, &[(REPRESENTATION, representation)]),
        dictionary(representation, xdic, &[(APP_DATA_CACHE, cache)]),
        dictionary(cache, representation, &[(ENHANCED_BLOCK_DATA, data)]),
        dictionary(data, cache, &[("1", width), ("2", hinge)]),
        record(width, data, &points_to("28")),
        record(hinge, data, &flip),
    ];
    for o in objects {
        d.objects.push(o);
    }
    assert!(d.model.modify(r, |e| {
        e.common.attached.xdictionary = xdic;
    }));
    (r, width, hinge)
}

#[test]
fn a_reference_s_records_hold_its_values() {
    let mut f = door();
    let (r, width, hinge) = with_records(&mut f);
    let values = values_of(&f.d, r);
    assert_eq!(values["Width"].0, number(28.0));
    assert_eq!(values["Hinge"].0, text("Left"));

    let set = set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(32.0)).unwrap();
    assert!(set.record, "the record took the value");
    let e = f.d.model.get(r).unwrap().clone();
    assert!(e.common.attached.xdata_of(VALUES_APP).is_none());
    let o = f.d.objects.get(width).unwrap();
    let x: Vec<&str> = o
        .groups
        .iter()
        .filter(|g| g.0 == 10)
        .map(|g| g.1.as_str())
        .collect();
    assert_eq!(x, ["0", "32", "0"]);
    assert_eq!(values_of(&f.d, r)["Width"].0, number(32.0));

    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Hinge", &text("Right")).unwrap();
    let o = f.d.objects.get(hinge).unwrap();
    assert_eq!(o.groups.iter().rev().find(|g| g.0 == 70).unwrap().1, "1");
    let values = values_of(&f.d, r);
    assert_eq!(values["Hinge"].0, text("Right"));
    assert_eq!(values["Width"].0, number(32.0));
}

#[test]
fn a_changed_reference_is_written_as_dxf_and_read_back_with_its_values() {
    let mut f = door();
    let r = placed(&mut f);
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(36.0)).unwrap();
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Hinge", &text("Right")).unwrap();
    set_visibility_state(&mut f.d, &SpaceId::Model, r, "Closed").unwrap();
    let before = values_of(&f.d, r);
    let lines = shown_lines(&f.d, r);

    let bytes = crate::dxf::write_bytes(&f.d, &crate::dxf::WriteOptions::default());
    let back = crate::dxf::read(&bytes)
        .unwrap_or_else(|e| panic!("{e}"))
        .drafting;
    assert_eq!(values_of(&back, r), before);
    assert_eq!(shown_lines(&back, r), lines);
    let b = dynamic_block(&back, f.block).unwrap();
    assert_eq!(b.parameters.len(), 9);
    assert_eq!(b.actions.len(), 5);
}

#[test]
fn the_command_line_sets_a_reference_s_value() {
    use crate::command::{CommandLine, Ending, Input, Registry, Response};
    let mut f = door();
    let r = placed(&mut f);
    let model = SpaceId::Model;
    let typed = |t: &str| Input::Text {
        text: t.to_string(),
        cursor: None,
    };
    let prompt = |reply: &Response| reply.prompt.clone().expect("a prompt");
    let names = |reply: &Response| -> Vec<String> {
        prompt(reply).options.into_iter().map(|o| o.name).collect()
    };
    // Within the door.
    let on_the_door = || Input::Point { at: [110.0, 102.0] };
    let mut cl = CommandLine::new(Registry::standard());
    let reply = cl.input(&mut f.d, &model, typed("Dynamic Value"));
    assert_eq!(reply.command.as_deref(), Some("dynamic_value"));
    assert_eq!(prompt(&reply).prompt, "Select a dynamic block reference");
    let reply = cl.input(&mut f.d, &model, on_the_door());
    assert_eq!(prompt(&reply).prompt, "Parameter");
    assert_eq!(
        names(&reply),
        ["Door Size", "Hinge", "Opening", "Width", "Door Sizes"]
    );
    let reply = cl.input(&mut f.d, &model, typed("door size"));
    assert_eq!(prompt(&reply).prompt, "Door Size");
    assert_eq!(names(&reply), ["24", "28", "32", "36"]);
    let reply = cl.input(&mut f.d, &model, typed("36"));
    assert_eq!(reply.ended, Some(Ending::Finished), "{:?}", reply.message);
    assert!(reply.before.is_some(), "one undo step");
    assert_eq!(values_of(&f.d, r)["Width"].0, number(36.0));

    // A flip by its state's name, the one it holds offered.
    cl.input(&mut f.d, &model, typed("dynamic_value"));
    cl.input(&mut f.d, &model, on_the_door());
    let reply = cl.input(&mut f.d, &model, typed("hinge"));
    assert_eq!(prompt(&reply).prompt, "Hinge");
    assert_eq!(prompt(&reply).default.as_deref(), Some("Left"));
    let reply = cl.input(&mut f.d, &model, typed("right"));
    assert_eq!(reply.ended, Some(Ending::Finished), "{:?}", reply.message);
    let values = values_of(&f.d, r);
    assert_eq!(values["Hinge"].0, text("Right"));
    assert_eq!(values["Width"].0, number(36.0));

    // An XY parameter's two distances, one step each, each one of its
    // list.
    cl.input(&mut f.d, &model, typed("dynamic_value"));
    // The flipped door lies left of its base point now.
    cl.input(&mut f.d, &model, Input::Point { at: [90.0, 102.0] });
    let reply = cl.input(&mut f.d, &model, typed("size"));
    assert_eq!(prompt(&reply).prompt, "Width");
    assert_eq!(names(&reply), ["30", "36"]);
    assert_eq!(prompt(&reply).default.as_deref(), Some("30"));
    let reply = cl.input(&mut f.d, &model, typed("36"));
    assert_eq!(prompt(&reply).prompt, "Height");
    assert_eq!(names(&reply), ["5", "6"]);
    let reply = cl.input(&mut f.d, &model, typed("6"));
    assert_eq!(reply.ended, Some(Ending::Finished), "{:?}", reply.message);
    let values = values_of(&f.d, r);
    assert_eq!(values["Size"].0, DynamicValue::Pair([36.0, 6.0]));
    assert_eq!(values["Hinge"].0, text("Right"));
}

/// The checked-in synthetic drawing of the model-API and UI tests
/// (`tools/ui-scripts/drafting-dynamic-door.dxf`, written by its
/// `drafting-dynamic-door.py`) read as a DXF file: its door's graph is
/// this file's, its reference (handle 28) takes a value.
#[test]
fn the_door_file_of_the_ui_test_holds_the_same_graph() {
    let bytes = include_bytes!("../../../../tools/ui-scripts/drafting-dynamic-door.dxf");
    let mut d = crate::dxf::read(bytes)
        .unwrap_or_else(|e| panic!("{e}"))
        .drafting;
    let f = door();
    let ours = dynamic_block(&f.d, f.block).unwrap();
    let blocks = dynamic_blocks(&d);
    assert_eq!(blocks.len(), 1);
    let theirs = &blocks[0];
    assert_eq!(theirs.name, "Door");
    let kinds = |b: &DynamicBlock| -> Vec<(u32, String, ParameterKind)> {
        b.parameters
            .iter()
            .map(|p| (p.id, p.name.clone(), p.kind))
            .collect()
    };
    assert_eq!(kinds(theirs), kinds(&ours));
    let actions =
        |b: &DynamicBlock| -> Vec<String> { b.actions.iter().map(|a| a.name.clone()).collect() };
    assert_eq!(actions(theirs), actions(&ours));
    assert_eq!(theirs.kept, ours.kept);
    let r = Handle(0x28);
    set_dynamic_value(&mut d, &SpaceId::Model, r, "Door Size", &number(36.0)).unwrap();
    assert_eq!(values_of(&d, r)["Width"].0, number(36.0));
    assert!(shown_lines(&d, r).contains(&[[0.0, 0.0], [36.0, 0.0]]));
}

/// The sample drawings' parameters and actions
/// (`mitcad_testfiles/dwg/samples` in `MITCAD_DWG_SAMPLES`), each decoded
/// kind with what the files hold, and references' values from their
/// records.
#[test]
#[ignore = "needs the drawings of MITCAD_DWG_SAMPLES (the ctest core.drafting-samples)"]
fn the_sample_drawings_parameters_and_actions_read() {
    let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
        eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
        return;
    };
    let root = std::path::PathBuf::from(root).join("a");
    let read = |file: &str| {
        crate::dwg::read_file(root.join(file))
            .unwrap_or_else(|e| panic!("{file}: {e}"))
            .dxf
            .drafting
    };
    let all_references = |d: &Drafting| -> Vec<DynamicReference> {
        d.model
            .iter()
            .chain(d.papers.values().flat_map(|p| p.iter()))
            .filter_map(|e| super::reference(d, e))
            .collect()
    };

    // The architectural sample: the door's and the wall's lengths, the
    // flips, the visibility states, an alignment, a base point and the
    // constraint parameters; flip, move, scale and stretch actions.
    let d = read("architectural_example-imperial.dwg");
    let blocks = dynamic_blocks(&d);
    let parameters: Vec<&layout::Parameter> =
        blocks.iter().flat_map(|b| b.parameters.iter()).collect();
    let named = |name: &str| {
        parameters
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let door = named("doorsize");
    assert_eq!(door.kind, ParameterKind::Linear);
    assert_eq!(door.label, "Door Size");
    // As the file holds them, to its rounding (its end's y is -1.8e-15).
    let rounded: Vec<[f64; 2]> = door
        .points
        .iter()
        .map(|p| p.map(|c| (c * 1e9).round() / 1e9 + 0.0))
        .collect();
    assert_eq!(rounded, vec![[0.0, 0.0], [30.0, 0.0]]);
    assert_eq!(
        door.values.as_ref().unwrap().allowed(),
        Some(&[24.0, 28.0, 32.0, 36.0, 40.0][..])
    );
    assert_eq!(named("wall").values.as_ref().unwrap().list, vec![4.0, 6.0]);
    assert_eq!(named("hinge").states, vec!["Left", "Right"]);
    for kind in [
        ParameterKind::Flip,
        ParameterKind::Visibility,
        ParameterKind::Alignment,
        ParameterKind::BasePoint,
        ParameterKind::HorizontalConstraint,
        ParameterKind::VerticalConstraint,
    ] {
        assert!(parameters.iter().any(|p| p.kind == kind), "{kind:?}");
    }
    let actions: Vec<&layout::Action> = blocks.iter().flat_map(|b| b.actions.iter()).collect();
    let has = |f: fn(&ActionKind) -> bool| actions.iter().any(|a| f(&a.kind));
    assert!(has(|k| matches!(k, ActionKind::Flip { .. })));
    assert!(has(|k| matches!(k, ActionKind::Move { .. })));
    assert!(has(|k| matches!(k, ActionKind::Scale { .. })));
    assert!(has(
        |k| matches!(k, ActionKind::Stretch { frame, .. } if frame.len() == 2)
    ));
    // A wall reference 6 thick, by its record.
    let references = all_references(&d);
    assert!(references.iter().any(|r| {
        r.values
            .iter()
            .any(|v| v.parameter == "wall" && v.value == DynamicValue::Number(6.0))
    }));

    // The visualization sample: an XY parameter with its two lists, a
    // lookup parameter with its table of 41 rows of 7 columns.
    let d = read("visualization_-_sun_and_sky_demo.dwg");
    let blocks = dynamic_blocks(&d);
    let xy = blocks
        .iter()
        .flat_map(|b| b.parameters.iter())
        .find(|p| p.kind == ParameterKind::Xy)
        .unwrap();
    assert_eq!(xy.values.as_ref().unwrap().list.len(), 33);
    assert_eq!(xy.y_values.as_ref().unwrap().list.len(), 37);
    let lookup = blocks
        .iter()
        .flat_map(|b| b.parameters.iter())
        .find(|p| p.kind == ParameterKind::Lookup && p.label == "Beam Sizes")
        .unwrap();
    assert!(lookup.lookup_action.is_some());
    let table = blocks.iter().flat_map(|b| b.actions.iter()).any(|a| {
        matches!(&a.kind, ActionKind::Lookup { columns, rows }
                if columns.len() == 7 && rows.len() == 41)
    });
    assert!(table);

    // The civil sample: constraint parameters, a reference's value read
    // from its record (settable when its block's constraint group reads,
    // mitcad#5230).
    let d = read("civil_example-imperial.dwg");
    let references = all_references(&d);
    assert!(references.iter().any(|r| {
        r.values.iter().any(|v| {
            // 69.99999999999997 as the record holds it.
            let near = matches!(v.value, DynamicValue::Number(n) if (n - 70.0).abs() < 1e-9);
            v.parameter == "HEIGHT" && near
        })
    }));

    // The title blocks: their visibility parameters decoded whole.
    for file in [
        "title_block-iso.dwg",
        "title_block-ansi.dwg",
        "title_block-arch.dwg",
    ] {
        let d = read(file);
        let found = dynamic_blocks(&d)
            .iter()
            .flat_map(|b| b.parameters.iter())
            .any(|p| p.kind == ParameterKind::Visibility && p.states.len() == 4);
        assert!(found, "{file}");
    }
}

/// The Properties palette's rows of a reference's dynamic properties
/// (mitcad#5217): each parameter with a value by its key, the values it
/// takes as choices, and a typed value set as the palette sets it.
#[test]
fn the_palette_shows_and_sets_a_reference_s_dynamic_properties() {
    use crate::properties::palette::{DYNAMIC, dynamic_value, rows};
    use crate::units::DrawingUnits;
    let mut f = door();
    let r = placed(&mut f);
    let units = DrawingUnits::default();
    let row_of = |d: &Drafting, key: &str| {
        let e = d.model.get(r).unwrap();
        rows(d, e, &units, true)
            .into_iter()
            .find(|x| x.key == format!("{DYNAMIC}{key}"))
            .unwrap_or_else(|| panic!("no row {key}"))
    };
    let width = row_of(&f.d, "Width");
    assert!(width.editable);
    let listed: Vec<String> = [24.0, 28.0, 32.0, 36.0]
        .iter()
        .map(|v| units.show_length(*v))
        .collect();
    assert_eq!(width.choices, listed);
    assert_eq!(row_of(&f.d, "Hinge").choices, ["Left", "Right"]);
    assert_eq!(row_of(&f.d, "Visibility State").choices, ["Open", "Closed"]);
    assert!(
        !row_of(&f.d, "W").editable,
        "a constraint's value is shown only"
    );

    let value = dynamic_value(ParameterKind::Linear, "36", &units).unwrap();
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &value).unwrap();
    let state = dynamic_value(ParameterKind::Visibility, "closed", &units).unwrap();
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Visibility State", &state).unwrap();
    assert_eq!(row_of(&f.d, "Width").shown, units.show_length(36.0));
    assert_eq!(row_of(&f.d, "Visibility State").shown, "Closed");
}

/// The door's nodes kept in each version's frame (mitcad#5230): R2004 and
/// R2007 with their texts inline or in the string stream, R2013 and R2018
/// with their extra flag; every node decodes as in R2010 and a value set
/// draws the same door. A drawing of R2000 has no dynamic blocks' bytes
/// to read: its nodes are counted by class only.
#[test]
fn the_nodes_read_in_every_version_as_in_r2010() {
    let ours = door();
    let own = dynamic_block(&ours.d, ours.block).unwrap();
    for v in [
        Version::R2004,
        Version::R2007,
        Version::R2010,
        Version::R2013,
        Version::R2018,
    ] {
        let mut f = door_in(v);
        let b = dynamic_block(&f.d, f.block).unwrap();
        assert!(b.read, "{v:?}");
        assert_eq!(b.parameters, own.parameters, "{v:?}");
        assert_eq!(b.actions, own.actions, "{v:?}");
        assert_eq!(b.kept, own.kept, "{v:?}");
        assert_eq!(b.visibility, own.visibility, "{v:?}");
        let r = placed(&mut f);
        set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(36.0))
            .unwrap_or_else(|e| panic!("{v:?}: {e}"));
        assert!(
            shown_lines(&f.d, r).contains(&[[0.0, 0.0], [36.0, 0.0]]),
            "{v:?}"
        );
    }
    let mut old = door_in(Version::R2004);
    old.d.header_mut().others.retain(|h| h.name != "$ACADVER");
    old.d.header_mut().others.push(crate::header::HeaderVar {
        name: "$ACADVER".to_string(),
        groups: vec![RawGroup::new(1, Version::R2000.id())],
    });
    let b = dynamic_block(&old.d, old.block).unwrap();
    assert!(b.parameters.is_empty() && b.actions.is_empty());
}
