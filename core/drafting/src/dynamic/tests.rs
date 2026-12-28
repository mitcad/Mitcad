// SPDX-License-Identifier: MIT
//! Dynamic blocks read (mitcad#4755): a block's graph with a linear
//! parameter, a stretch action, a grip and a visibility parameter read
//! from their stored bytes in the layout of the sample drawings; a
//! reference's anonymous block and visibility state; a graph without
//! stored bytes read by class only; the sample drawings' visibility
//! parameters when `MITCAD_DWG_SAMPLES` is set.
//!
//! The fixture's objects are written as `mitcad-dwg` keeps an object it
//! does not decode (its `{MITCAD_DWG` group), their data in the layout
//! `core/drafting/README.md` ("Dynamic blocks") describes; the data a
//! sample does not settle is made up and skipped by the reader.

use mitcad_dwg::bits::BitWriter;

use super::*;
use crate::blocks::{InsertSpec, Originals};
use crate::dxf::native_constraints::fixture;
use crate::entity::{EntityKind, Line};
use crate::raw::{RawGroup, RawObject, XData};
use crate::space::{Drafting, SpaceId};
use crate::tables::BlockDef;

/// An object kept as stored: its owner, then its `{MITCAD_DWG` group.
pub(super) fn stored_object(
    kind: &str,
    handle: Handle,
    owner: Handle,
    data: impl FnOnce(&mut BitWriter),
    strings: &[&str],
    handles: &[(u8, u64)],
) -> RawObject {
    let mut groups = vec![RawGroup::new(330, owner.hex())];
    groups.extend(fixture::object(
        600, handle.0, owner.0, data, strings, handles,
    ));
    RawObject {
        kind: kind.to_string(),
        handle,
        groups,
    }
}

/// A dictionary of hard owned entries.
pub(super) fn dictionary(handle: Handle, owner: Handle, entries: &[(&str, Handle)]) -> RawObject {
    let mut groups = vec![
        RawGroup::new(330, owner.hex()),
        RawGroup::new(100, "AcDbDictionary"),
        RawGroup::new(280, "1"),
        RawGroup::new(281, "1"),
    ];
    for (name, h) in entries {
        groups.push(RawGroup::new(3, *name));
        groups.push(RawGroup::new(360, h.hex()));
    }
    RawObject {
        kind: "DICTIONARY".to_string(),
        handle,
        groups,
    }
}

pub(super) fn line(d: &mut Drafting, start: [f64; 2], end: [f64; 2]) -> Handle {
    let common = d.new_common();
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

/// What the fixture made: the block, its entities, the graph's nodes.
struct Door {
    d: Drafting,
    block: Handle,
    entities: Vec<Handle>,
    graph: Handle,
    linear: Handle,
    stretch: Handle,
    grip: Handle,
    visibility: Handle,
}

/// A door block of three lines whose graph has a linear parameter, a
/// stretch action acting on the first line and the parameter, a grip and
/// a visibility parameter with the states Open (the first two lines) and
/// Closed (the third line and the grip).
fn door() -> Door {
    let mut d = Drafting::new();
    let lines = [
        line(&mut d, [0.0, 0.0], [10.0, 0.0]),
        line(&mut d, [10.0, 0.0], [10.0, 20.0]),
        line(&mut d, [0.0, 0.0], [0.0, 20.0]),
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
    let entities = d.tables.blocks.get(block).unwrap().entities.handles();
    let [xdic, graph, linear, stretch, grip, visibility] = [(); 6].map(|_| d.next_handle());
    let e = |i: usize| entities[i].0;
    let objects = [
        dictionary(xdic, block, &[(ENHANCED_BLOCK, graph)]),
        stored_object(
            GRAPH,
            graph,
            xdic,
            |w| {
                w.bl(4);
            },
            &[],
            &[
                (3, linear.0),
                (3, stretch.0),
                (3, grip.0),
                (3, visibility.0),
            ],
        ),
        stored_object(
            "BLOCKLINEARPARAMETER",
            linear,
            graph,
            |w| {
                w.bd(1.5);
            },
            &["Linear", "DisplacementX", "DisplacementY", "Door Size", ""],
            &[],
        ),
        stored_object(
            "BLOCKSTRETCHACTION",
            stretch,
            graph,
            |w| {
                w.bl(2);
            },
            &["Stretch0"],
            &[(4, e(0)), (4, linear.0)],
        ),
        stored_object(
            "BLOCKLINEARGRIP",
            grip,
            graph,
            |w| {
                w.bl(0);
            },
            &["End Grip"],
            &[],
        ),
        // Made-up data the reader skips, then the end it reads: 3
        // entities, 2 states, (2 entities, 0 nodes), (1 entity, 1 node).
        stored_object(
            VISIBILITY,
            visibility,
            graph,
            |w| {
                w.bl(42).bit(true);
                for v in [3, 2, 2, 0, 1, 1] {
                    w.bl(v);
                }
            },
            &[
                "Visibility1",
                "Visibility State",
                "Shows the door",
                "Open",
                "Closed",
            ],
            &[
                (4, e(0)),
                (4, e(1)),
                (4, e(2)),
                (4, e(0)),
                (4, e(1)),
                (4, e(2)),
                (4, grip.0),
            ],
        ),
    ];
    for o in objects {
        d.objects.push(o);
    }
    let def = d.tables_mut().blocks.get_mut(block).unwrap();
    def.attached.xdictionary = xdic;
    def.attached.xdata.push(XData {
        app: TRUE_NAME.to_string(),
        groups: vec![RawGroup::new(1000, "Door")],
    });
    def.attached.xdata.push(XData {
        app: GUID.to_string(),
        groups: vec![RawGroup::new(
            1000,
            "{0E2A6C4B-0000-0000-0000-000000000001}",
        )],
    });
    Door {
        d,
        block,
        entities,
        graph,
        linear,
        stretch,
        grip,
        visibility,
    }
}

#[test]
fn a_dynamic_blocks_nodes_and_visibility_states_are_read_from_their_stored_bytes() {
    let f = door();
    let all = dynamic_blocks(&f.d);
    assert_eq!(all.len(), 1);
    let b = &all[0];
    assert_eq!((b.block, b.graph, b.read), (f.block, f.graph, true));
    assert_eq!(b.name, "Door");
    assert_eq!(
        b.guid.as_deref(),
        Some("{0E2A6C4B-0000-0000-0000-000000000001}")
    );
    let names: Vec<(Option<&str>, NodeKind)> = b
        .nodes
        .iter()
        .map(|n| (n.name.as_deref(), n.kind))
        .collect();
    assert_eq!(
        names,
        vec![
            (Some("Linear"), NodeKind::Parameter),
            (Some("Stretch0"), NodeKind::Action),
            (Some("End Grip"), NodeKind::Grip),
            (Some("Visibility1"), NodeKind::Parameter),
        ]
    );
    assert_eq!(b.nodes[0].strings[3], "Door Size");
    // The action names what it acts on: an entity of the block and the
    // parameter.
    let stretch = b.nodes.iter().find(|n| n.handle == f.stretch).unwrap();
    assert_eq!(stretch.entities, vec![f.entities[0]]);
    assert_eq!(stretch.nodes, vec![f.linear]);
    assert_eq!(b.of_kind(NodeKind::Parameter).count(), 2);
    assert_eq!(b.kept.get("BLOCKSTRETCHACTION"), Some(&1));

    let v = b
        .visibility
        .as_ref()
        .expect("the visibility parameter reads");
    assert_eq!(v.node, f.visibility);
    assert_eq!(
        (v.name.as_str(), v.label.as_str(), v.description.as_str()),
        ("Visibility1", "Visibility State", "Shows the door")
    );
    assert_eq!(v.entities, f.entities);
    assert_eq!(v.states.len(), 2);
    assert_eq!(v.states[0].name, "Open");
    assert_eq!(v.states[0].entities, f.entities[..2].to_vec());
    assert!(v.states[0].nodes.is_empty());
    assert_eq!(v.states[1].name, "Closed");
    assert_eq!(v.states[1].entities, vec![f.entities[2]]);
    assert_eq!(v.states[1].nodes, vec![f.grip]);
}

#[test]
fn a_visibility_parameter_whose_counts_do_not_add_up_is_not_read() {
    let mut f = door();
    // Its handles one short of its counts.
    let graph = f.graph;
    let visibility = f.visibility;
    f.d.objects.remove(visibility);
    f.d.objects.push(stored_object(
        VISIBILITY,
        visibility,
        graph,
        |w| {
            for v in [3, 2, 2, 0, 1, 1] {
                w.bl(v);
            }
        },
        &["Visibility1", "Visibility State", "", "Open", "Closed"],
        &[(4, 1), (4, 2)],
    ));
    let b = dynamic_block(&f.d, f.block).unwrap();
    assert!(b.visibility.is_none());
    // The node itself is still listed, by its name.
    assert!(
        b.nodes
            .iter()
            .any(|n| n.handle == visibility && n.name.as_deref() == Some("Visibility1"))
    );
}

#[test]
fn a_reference_shows_its_anonymous_blocks_dynamic_block_and_state() {
    let mut f = door();
    let d = &mut f.d;
    // The anonymous block the reference shows, tagged with the dynamic
    // block.
    let u = d.next_handle();
    let mut rep = BlockDef::new(u, "*U2", [0.0, 0.0]);
    rep.anonymous = true;
    rep.attached.xdata.push(XData {
        app: REPRESENTATION_TAG.to_string(),
        groups: vec![RawGroup::new(1070, "1"), RawGroup::new(1005, f.block.hex())],
    });
    d.tables_mut().blocks.insert(rep);
    let common = d.new_common();
    let reference = d
        .insert_block(&SpaceId::Model, common, &InsertSpec::at(u, [5.0, 5.0]))
        .unwrap();
    // Its records: the dictionaries down to a record per node, one naming
    // the state.
    let [xdic, representation, cache, data, record, other] = [(); 6].map(|_| d.next_handle());
    let objects = [
        dictionary(xdic, reference, &[(REPRESENTATION, representation)]),
        dictionary(representation, xdic, &[(APP_DATA_CACHE, cache)]),
        dictionary(cache, representation, &[(ENHANCED_BLOCK_DATA, data)]),
        dictionary(data, cache, &[("1", other), ("46", record)]),
        RawObject {
            kind: "XRECORD".to_string(),
            handle: other,
            groups: vec![
                RawGroup::new(330, data.hex()),
                RawGroup::new(100, "AcDbXrecord"),
                RawGroup::new(1, "Left"),
            ],
        },
        RawObject {
            kind: "XRECORD".to_string(),
            handle: record,
            groups: vec![
                RawGroup::new(330, data.hex()),
                RawGroup::new(100, "AcDbXrecord"),
                RawGroup::new(70, "25"),
                RawGroup::new(1, "Closed"),
            ],
        },
    ];
    for o in objects {
        d.objects.push(o);
    }
    assert!(d.model.modify(reference, |e| {
        e.common.attached.xdictionary = xdic;
    }));
    assert_eq!(definition_of(d, u), Some(f.block));
    assert_eq!(definition_of(d, f.block), Some(f.block));
    let e = d.model.get(reference).unwrap().clone();
    let r = super::reference(d, &e).expect("a dynamic block's reference");
    assert_eq!(r.block, f.block);
    assert_eq!(r.name, "Door");
    assert_eq!(r.representation, Some(u));
    assert_eq!(r.visibility_state.as_deref(), Some("Closed"));

    // A reference of the dynamic block itself, without records: no state.
    let common = d.new_common();
    let plain = d
        .insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(f.block, [0.0, 0.0]),
        )
        .unwrap();
    let e = d.model.get(plain).unwrap().clone();
    let r = super::reference(d, &e).unwrap();
    assert_eq!(r.representation, None);
    assert_eq!(r.visibility_state, None);
}

#[test]
fn a_graph_without_stored_bytes_gives_its_nodes_by_class_only() {
    let mut d = Drafting::new();
    let l = line(&mut d, [0.0, 0.0], [1.0, 0.0]);
    let (block, _) = d
        .define_block(
            &SpaceId::Model,
            "Valve",
            [0.0, 0.0],
            &[l],
            Originals::Delete,
        )
        .unwrap();
    let [xdic, graph, flip, reactor] = [(); 4].map(|_| d.next_handle());
    d.objects
        .push(dictionary(xdic, block, &[(ENHANCED_BLOCK, graph)]));
    d.objects.push(RawObject {
        kind: GRAPH.to_string(),
        handle: graph,
        groups: vec![RawGroup::new(330, xdic.hex())],
    });
    d.objects.push(RawObject {
        kind: "BLOCKFLIPPARAMETER".to_string(),
        handle: flip,
        groups: vec![
            // A reactor naming the graph is no owner.
            RawGroup::new(102, "{ACAD_REACTORS"),
            RawGroup::new(330, reactor.hex()),
            RawGroup::new(102, "}"),
            RawGroup::new(330, graph.hex()),
        ],
    });
    d.objects.push(RawObject {
        kind: "BLOCKFLIPACTION".to_string(),
        handle: reactor,
        groups: vec![
            RawGroup::new(102, "{ACAD_REACTORS"),
            RawGroup::new(330, graph.hex()),
            RawGroup::new(102, "}"),
            RawGroup::new(330, xdic.hex()),
        ],
    });
    d.tables_mut()
        .blocks
        .get_mut(block)
        .unwrap()
        .attached
        .xdictionary = xdic;
    let b = dynamic_block(&d, block).unwrap();
    assert!(!b.read);
    assert_eq!(b.name, "Valve");
    assert_eq!(b.nodes.len(), 1);
    assert_eq!(b.nodes[0].handle, flip);
    assert_eq!(b.nodes[0].kind, NodeKind::Parameter);
    assert_eq!(b.nodes[0].name, None);
    assert!(b.visibility.is_none());
}

#[test]
fn a_block_without_a_graph_is_no_dynamic_block() {
    let mut f = door();
    assert_eq!(NodeKind::of("BLOCKGRIPLOCATIONCOMPONENT"), NodeKind::Grip);
    assert_eq!(NodeKind::of("ACDB_DYNAMICBLOCKPROXYNODE"), NodeKind::Other);
    assert_eq!(NodeKind::of("BLOCKPARAMDEPENDENCYBODY"), NodeKind::Other);
    // Its graph entry names an object of another class.
    let graph = f.graph;
    assert!(
        f.d.objects
            .modify(graph, |o| o.kind = "XRECORD".to_string())
    );
    assert!(dynamic_blocks(&f.d).is_empty());
    assert_eq!(definition_of(&f.d, f.block), None);
}

/// The sample drawings' visibility parameters
/// (`mitcad_testfiles/dwg/samples` in `MITCAD_DWG_SAMPLES`): their
/// entities and states as the files hold them, and a title block
/// reference showing one of its states.
#[test]
#[ignore = "needs the drawings of MITCAD_DWG_SAMPLES (the ctest core.drafting-samples)"]
fn the_sample_drawings_visibility_parameters_read() {
    let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
        eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
        return;
    };
    let root = std::path::PathBuf::from(root).join("a");
    for (file, total, states) in [
        (
            "architectural_example-imperial.dwg",
            11,
            vec![(4, 21), (4, 21), (4, 21), (4, 21), (3, 21)],
        ),
        (
            "title_block-iso.dwg",
            117,
            vec![(29, 0), (29, 0), (32, 0), (29, 0)],
        ),
        (
            "title_block-ansi.dwg",
            116,
            vec![(29, 0), (29, 0), (31, 0), (29, 0)],
        ),
        (
            "title_block-arch.dwg",
            117,
            vec![(29, 0), (29, 0), (29, 0), (29, 0)],
        ),
    ] {
        let dwg = crate::dwg::read_file(root.join(file)).unwrap_or_else(|e| panic!("{e}"));
        let d = &dwg.dxf.drafting;
        let blocks = dynamic_blocks(d);
        assert!(blocks.iter().all(|b| b.read), "{file}");
        let found = blocks
            .iter()
            .filter_map(|b| b.visibility.as_ref())
            .any(|v| {
                v.entities.len() == total
                    && v.states
                        .iter()
                        .map(|s| (s.entities.len(), s.nodes.len()))
                        .collect::<Vec<_>>()
                        == states
            });
        assert!(found, "{file}: {blocks:?}");
    }
    let dwg = crate::dwg::read_file(root.join("title_block-iso.dwg")).unwrap();
    let d = &dwg.dxf.drafting;
    let shows_a_state = d
        .model
        .iter()
        .chain(d.papers.values().flat_map(|p| p.iter()))
        .filter_map(|e| super::reference(d, e))
        .any(|r| r.visibility_state.is_some());
    assert!(shows_a_state);
}

/// The door with a reference of an anonymous block of it whose records
/// name the state Closed; the reference and the records' handles.
fn door_shown_closed(f: &mut Door) -> (Handle, Handle, Handle) {
    let d = &mut f.d;
    let u = d.next_handle();
    let mut rep = BlockDef::new(u, "*U2", [0.0, 0.0]);
    rep.anonymous = true;
    rep.attached.xdata.push(XData {
        app: REPRESENTATION_TAG.to_string(),
        groups: vec![RawGroup::new(1070, "1"), RawGroup::new(1005, f.block.hex())],
    });
    d.tables_mut().blocks.insert(rep);
    let common = d.new_common();
    let reference = d
        .insert_block(&SpaceId::Model, common, &InsertSpec::at(u, [5.0, 5.0]))
        .unwrap();
    let [xdic, representation, cache, data, record, other] = [(); 6].map(|_| d.next_handle());
    let xrecord = |handle: Handle, text: &str| RawObject {
        kind: "XRECORD".to_string(),
        handle,
        groups: vec![
            RawGroup::new(330, data.hex()),
            RawGroup::new(100, "AcDbXrecord"),
            RawGroup::new(1, text),
        ],
    };
    let objects = [
        dictionary(xdic, reference, &[(REPRESENTATION, representation)]),
        dictionary(representation, xdic, &[(APP_DATA_CACHE, cache)]),
        dictionary(cache, representation, &[(ENHANCED_BLOCK_DATA, data)]),
        dictionary(data, cache, &[("1", other), ("46", record)]),
        xrecord(other, "Left"),
        xrecord(record, "Closed"),
    ];
    for o in objects {
        d.objects.push(o);
    }
    assert!(d.model.modify(reference, |e| {
        e.common.attached.xdictionary = xdic;
    }));
    (reference, record, other)
}

/// The block a reference shows and its entities' count.
fn shown(d: &Drafting, reference: Handle) -> (Handle, usize) {
    let e = d.model.get(reference).unwrap();
    let EntityKind::Insert(i) = &e.kind else {
        panic!("no reference");
    };
    let count = d.tables.blocks.get(i.block).unwrap().entities.len();
    (i.block, count)
}

#[test]
fn a_reference_s_state_is_set_in_its_records() {
    let mut f = door();
    let (reference, record, other) = door_shown_closed(&mut f);
    let e = f.d.model.get(reference).unwrap().clone();
    assert_eq!(
        visibility_states(&f.d, &e),
        Some(vec!["Open".to_string(), "Closed".to_string()])
    );

    let set = set_visibility_state(&mut f.d, &SpaceId::Model, reference, "open").unwrap();
    assert_eq!(set.state, "Open");
    assert!(set.record, "its record took the state");
    // Its other values are built again (mitcad#5191): nothing gave way.
    assert!(!set.reset);
    // The new anonymous block: the state's two lines, tagged with the
    // dynamic block.
    let (block, count) = shown(&f.d, reference);
    assert_eq!(block, set.representation);
    assert_eq!(count, 2);
    let def = f.d.tables.blocks.get(block).unwrap();
    assert!(def.anonymous && def.name.starts_with("*U"));
    assert_eq!(definition_of(&f.d, block), Some(f.block));
    let e = f.d.model.get(reference).unwrap().clone();
    let r = super::reference(&f.d, &e).unwrap();
    assert_eq!(r.visibility_state.as_deref(), Some("Open"));
    assert_eq!(r.representation, Some(block));
    assert!(e.common.attached.xdata_of(STATE_APP).is_none());
    let text = |h: Handle| {
        let o = f.d.objects.get(h).unwrap();
        o.groups.iter().find(|g| g.0 == 1).unwrap().1.clone()
    };
    assert_eq!(text(record), "Open");
    assert_eq!(text(other), "Left");
    // The block's own entities are untouched.
    assert_eq!(f.d.tables.blocks.get(f.block).unwrap().entities.len(), 3);
}

#[test]
fn a_reference_without_records_keeps_its_state_in_mitcad_s_data() {
    let mut f = door();
    let d = &mut f.d;
    let common = d.new_common();
    let plain = d
        .insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(f.block, [0.0, 0.0]),
        )
        .unwrap();
    let set = set_visibility_state(d, &SpaceId::Model, plain, "Closed").unwrap();
    assert!(!set.record);
    assert!(!set.reset);
    assert_eq!(shown(d, plain).1, 1);
    let e = d.model.get(plain).unwrap().clone();
    assert!(e.common.attached.xdata_of(STATE_APP).is_some());
    assert_eq!(
        super::reference(d, &e).unwrap().visibility_state.as_deref(),
        Some("Closed")
    );
    // And back: one state's data, never two.
    set_visibility_state(d, &SpaceId::Model, plain, "Open").unwrap();
    let e = d.model.get(plain).unwrap().clone();
    let own: Vec<_> = e
        .common
        .attached
        .xdata
        .iter()
        .filter(|x| x.app == STATE_APP)
        .collect();
    assert_eq!(own.len(), 1);
    assert_eq!(shown(d, plain).1, 2);

    // Refused in words, nothing changed.
    let before = d.clone();
    let why = set_visibility_state(d, &SpaceId::Model, plain, "Ajar").unwrap_err();
    assert_eq!(why, "The block has no visibility state “Ajar”.");
    assert!(*d == before, "nothing changed");
    let l = line(d, [50.0, 0.0], [60.0, 0.0]);
    let before = d.clone();
    let why = set_visibility_state(d, &SpaceId::Model, l, "Open").unwrap_err();
    assert_eq!(why, "The entity is no dynamic block's reference.");
    assert!(*d == before, "nothing changed");
}

#[test]
fn the_command_line_sets_a_reference_s_visibility_state() {
    use crate::command::{CommandLine, Input};
    let mut f = door();
    let common = f.d.new_common();
    let plain =
        f.d.insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(f.block, [100.0, 100.0]),
        )
        .unwrap();
    let mut line = CommandLine::default();
    let text = |t: &str| Input::Text {
        text: t.to_string(),
        cursor: None,
    };
    let r = line.input(&mut f.d, &SpaceId::Model, text("visibility_state"));
    assert_eq!(r.prompt.unwrap().prompt, "Select a dynamic block reference");
    // Where no reference is, then on the door's first line.
    let r = line.input(&mut f.d, &SpaceId::Model, Input::Point { at: [0.0, -50.0] });
    assert!(r.message.is_some());
    let r = line.input(
        &mut f.d,
        &SpaceId::Model,
        Input::Point { at: [105.0, 100.0] },
    );
    assert!(r.message.is_none(), "{:?}", r.message);
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Visibility state");
    let names: Vec<&str> = prompt.options.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Open", "Closed"]);
    let r = line.input(&mut f.d, &SpaceId::Model, text("closed"));
    assert!(r.message.is_none(), "{:?}", r.message);
    let e = f.d.model.get(plain).unwrap().clone();
    assert_eq!(
        super::reference(&f.d, &e)
            .unwrap()
            .visibility_state
            .as_deref(),
        Some("Closed")
    );
    // Again: the state it shows is offered.
    // (Its anonymous block holds the closed door's one line now.)
    line.input(&mut f.d, &SpaceId::Model, text("visibility_state"));
    let r = line.input(
        &mut f.d,
        &SpaceId::Model,
        Input::Point { at: [100.0, 110.0] },
    );
    assert_eq!(r.prompt.unwrap().default.as_deref(), Some("Closed"));
}
