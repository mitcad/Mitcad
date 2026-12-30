// SPDX-License-Identifier: MIT
//! Tests of layers and the properties they drive (mitcad#4743): by-block
//! resolution, isolate and unisolate, and (mitcad#5224) a merge, the picked
//! layer tools, layer states in DXF and the layer commands. The layer
//! table's edits are tested in `drafting_layers_4743_tests.rs` and
//! `drafting_layers_5224_tests.rs` of the api tests.

use super::*;
use crate::tables::Linetype;

fn tables() -> (Tables, HandleSeed) {
    let mut seed = HandleSeed::starting_at(Handle(0x10));
    let tables = Tables::new(&mut seed);
    (tables, seed)
}

fn layer(tables: &Tables, name: &str) -> Handle {
    tables.layer_named(name).expect("the layer")
}

fn edit() -> LayerEdit {
    LayerEdit::default()
}

#[test]
fn by_block_takes_the_block_reference_s_properties() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    let dashed = t.linetype_named("DASHED").unwrap();
    // The reference: on Doors, its own color, its own line type.
    let mut reference = Common::on(doors);
    reference.color = Color::Index(5);
    reference.linetype = LinetypeRef::Handle(dashed);
    reference.lineweight = Lineweight::Hundredths(70);
    let block = resolve(&reference, &t, None);
    // An entity of the block on Walls, every property by block.
    let mut inner = Common::on(walls);
    inner.color = Color::ByBlock;
    inner.linetype = LinetypeRef::ByBlock;
    inner.lineweight = Lineweight::ByBlock;
    let r = resolve(&inner, &t, Some(&block));
    assert_eq!(r.layer, walls, "on a layer of its own it stays there");
    assert_eq!(r.color, Color::Index(5));
    assert_eq!(r.linetype, dashed);
    assert_eq!(r.lineweight, Lineweight::Hundredths(70));
}

#[test]
fn a_block_s_layer_0_entity_takes_the_reference_s_layer() {
    let (mut t, mut seed) = tables();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    t.edit_layer(
        doors,
        &LayerEdit {
            color: Some(Color::Index(2)),
            ..edit()
        },
    )
    .unwrap();
    let block = resolve(&Common::on(doors), &t, None);
    let zero = layer(&t, "0");
    let r = resolve(&Common::on(zero), &t, Some(&block));
    assert_eq!(r.layer, doors);
    assert_eq!(r.color, Color::Index(2), "by layer: the reference's layer");
}

#[test]
fn a_frozen_reference_hides_its_block_s_entities() {
    let (mut t, mut seed) = tables();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    t.edit_layer(
        doors,
        &LayerEdit {
            frozen: Some(true),
            ..edit()
        },
    )
    .unwrap();
    let block = resolve(&Common::on(doors), &t, None);
    assert!(block.frozen && !block.shown());
    let r = resolve(&Common::on(walls), &t, Some(&block));
    assert!(r.frozen && !r.shown());
}

#[test]
fn a_linetype_entry_named_bylayer_counts_as_by_layer() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let dashed = t.linetype_named("DASHED").unwrap();
    t.edit_layer(
        walls,
        &LayerEdit {
            linetype: Some(dashed),
            ..edit()
        },
    )
    .unwrap();
    let by_layer = seed.next_handle();
    t.linetypes.insert(Linetype {
        handle: by_layer,
        name: "ByLayer".to_string(),
        description: String::new(),
        pattern: Vec::new(),
        elements: Vec::new(),
        attached: Attached::default(),
    });
    let mut common = Common::on(walls);
    common.linetype = LinetypeRef::Handle(by_layer);
    assert_eq!(resolve(&common, &t, None).linetype, dashed);
}

#[test]
fn isolate_turns_the_other_layers_off_and_unisolate_gives_them_back() {
    let (mut t, mut seed) = tables();
    let zero = layer(&t, "0");
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    let grid = t.add_layer(&mut seed, "Grid").unwrap();
    t.edit_layer(
        grid,
        &LayerEdit {
            on: Some(false),
            ..edit()
        },
    )
    .unwrap();
    t.edit_layer(
        doors,
        &LayerEdit {
            frozen: Some(true),
            ..edit()
        },
    )
    .unwrap();
    assert!(!t.is_isolated());
    assert!(t.unisolate_layers().is_err());
    t.isolate_layers(&[walls, doors]).unwrap();
    assert!(t.is_isolated());
    let state = |t: &Tables, h: Handle| {
        let l = t.layers.get(h).unwrap();
        (l.off, l.frozen)
    };
    assert_eq!(state(&t, walls), (false, false));
    assert_eq!(state(&t, doors), (false, false), "isolated: thawed");
    assert_eq!(state(&t, zero), (true, false));
    assert_eq!(state(&t, grid), (true, false));
    assert_eq!(t.current_layer, walls, "the current layer one of them");
    // A second isolation keeps the first one's states to give back.
    t.isolate_layers(&[walls]).unwrap();
    assert_eq!(state(&t, doors), (true, false));
    t.unisolate_layers().unwrap();
    assert!(!t.is_isolated());
    assert_eq!(state(&t, walls), (false, false));
    assert_eq!(state(&t, doors), (false, true));
    assert_eq!(state(&t, zero), (false, false));
    assert_eq!(state(&t, grid), (true, false));
    assert_eq!(t.current_layer, zero);
    assert!(t.isolate_layers(&[]).is_err());
    assert!(t.isolate_layers(&[Handle(0xdead)]).is_err());
}

// --- Merge, states and the layer tools (mitcad#5224) -------------------------

mod managed {
    use std::collections::BTreeSet;

    use super::super::*;
    use crate::command::{CommandLine, Ending, Input, Registry, Response};
    use crate::dxf::{DxfVersion, WriteOptions, read, write_bytes};
    use crate::entity::{EntityKind, Line};
    use crate::space::{Drafting, SpaceId};
    use crate::store::Store;
    use crate::tables::BlockDef;

    fn sheet() -> SpaceId {
        SpaceId::Paper("S1".to_string())
    }

    /// A drawing with a sheet.
    fn drawing() -> Drafting {
        let mut d = Drafting::new();
        d.papers.insert("S1".to_string(), Store::new());
        d
    }

    fn new_layer(d: &mut Drafting, name: &str) -> Handle {
        let mut seed = d.seed;
        let h = d.tables_mut().add_layer(&mut seed, name).unwrap();
        d.seed = seed;
        h
    }

    fn kind() -> EntityKind {
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        })
    }

    fn add_line(d: &mut Drafting, space: &SpaceId, layer: Handle) -> Handle {
        d.add(space, Common::on(layer), kind()).unwrap()
    }

    /// A block holding a line on `layer`.
    fn add_block(d: &mut Drafting, name: &str, layer: Handle) -> Handle {
        let h = d.next_handle();
        let mut block = BlockDef::new(h, name, [0.0, 0.0]);
        let e = d.next_handle();
        block
            .entities
            .push(Entity::new(e, Common::on(layer), kind()));
        d.tables_mut().blocks.insert(block);
        h
    }

    fn layer_of(d: &Drafting, space: &SpaceId, h: Handle) -> Handle {
        d.space(space).unwrap().get(h).unwrap().common.layer
    }

    fn named(d: &Drafting, name: &str) -> Option<Handle> {
        d.tables.layers.by_name(name).map(|l| l.handle)
    }

    #[test]
    fn a_merge_moves_the_entities_of_every_space_and_block() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let b = new_layer(&mut d, "B");
        let into = new_layer(&mut d, "Into");
        let m = add_line(&mut d, &SpaceId::Model, a);
        let p = add_line(&mut d, &sheet(), b);
        let block = add_block(&mut d, "Door", b);
        // Forgotten by Layer Previous and Unisolate.
        d.tables_mut().isolate_layers(&[a]).unwrap();
        let removed = merge_layers(&mut d, &[a, b], into).unwrap();
        assert_eq!(removed.entities, 3);
        assert_eq!(removed.layers, ["A", "B"]);
        assert_eq!(layer_of(&d, &SpaceId::Model, m), into);
        assert_eq!(layer_of(&d, &sheet(), p), into);
        let def = d.tables.blocks.get(block).unwrap();
        assert!(def.entities.iter().all(|e| e.common.layer == into));
        assert!(named(&d, "A").is_none() && named(&d, "B").is_none());
        let isolation = d.tables.isolation.as_ref().unwrap();
        assert!(
            isolation
                .layers
                .iter()
                .all(|s| s.handle != a && s.handle != b)
        );
        assert!(
            d.tables
                .layer_history
                .iter()
                .all(|s| s.layers.iter().all(|l| l.handle != a && l.handle != b))
        );
        // A, isolated, was the current layer: Into is now.
        assert_eq!(d.tables.current_layer, into);
        assert_eq!(
            removed.merged_note(into, &d.tables),
            "Merged layers “A” and “B” into layer “Into”: 3 entities moved. \
             It is the current layer now."
        );
        // Not into itself.
        let c = new_layer(&mut d, "C");
        assert!(merge_layers(&mut d, &[c], c).is_err());
        assert_eq!(entities_on(&d, &BTreeSet::from([into])), 3);
    }

    #[test]
    fn the_picked_layer_tools_leave_the_current_layer_thawed() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let current = d.tables.current_layer;
        let t = d.tables_mut();
        let changed = t
            .picked_layers(&[a, current], PickedLayers::Freeze)
            .unwrap();
        assert_eq!(changed.changed, [a]);
        assert!(changed.current_kept);
        assert!(t.layers.get(a).unwrap().frozen);
        assert!(!t.layers.get(current).unwrap().frozen);
        assert_eq!(
            changed.note("frozen", t),
            "Layer “A” frozen. The current layer is not frozen."
        );
        assert!(t.picked_layers(&[current], PickedLayers::Freeze).is_err());
        for (tool, check) in [
            (PickedLayers::Off, (|l: &Layer| l.off) as fn(&Layer) -> bool),
            (PickedLayers::Lock, |l: &Layer| l.locked),
        ] {
            t.picked_layers(&[a], tool).unwrap();
            assert!(check(t.layers.get(a).unwrap()));
        }
        t.picked_layers(&[a], PickedLayers::Unlock).unwrap();
        assert!(!t.layers.get(a).unwrap().locked);
        t.layer_previous().unwrap();
        assert!(t.layers.get(a).unwrap().locked);
    }

    /// Keeps a file written for a strict reader's probe when
    /// `MITCAD_DXF_PROBE_DIR` is set (mitcad#5193): `5224/<version>/`
    /// with its line in `5224/manifest-layer-states.tsv`.
    fn probe(bytes: &[u8], version: DxfVersion) {
        let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
            return;
        };
        let root = std::path::PathBuf::from(dir).join("5224");
        let dir = root.join(version.name());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("layer-states.dxf"), bytes).unwrap();
        let mut text = String::from("file\tversion\tholds\n");
        for v in DxfVersion::ALL {
            let name = v.name();
            text.push_str(&format!(
                "{name}/layer-states.dxf\t{name}\ttwo saved layer states, two layers merged, a used layer deleted\n"
            ));
        }
        std::fs::write(root.join("manifest-layer-states.tsv"), text).unwrap();
    }

    #[test]
    fn layer_states_are_written_to_dxf_and_read_back() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let b = new_layer(&mut d, "B");
        add_line(&mut d, &SpaceId::Model, a);
        add_line(&mut d, &SpaceId::Model, b);
        d.tables_mut()
            .edit_layer(
                a,
                &LayerEdit {
                    color: Some(Color::Rgb([10, 20, 30])),
                    frozen: Some(true),
                    alpha: Some(alpha_of_percent(30)),
                    ..LayerEdit::default()
                },
            )
            .unwrap();
        save_layer_state(&mut d, "Plan", "For the plan", &[]).unwrap();
        // A layer merged and a used one deleted after the first state:
        // their entries leave it.
        let m1 = new_layer(&mut d, "M1");
        let m2 = new_layer(&mut d, "M2");
        let gone = new_layer(&mut d, "Gone");
        add_line(&mut d, &SpaceId::Model, m1);
        add_line(&mut d, &sheet(), m2);
        add_line(&mut d, &SpaceId::Model, gone);
        save_layer_state(&mut d, "Other", "", &[]).unwrap();
        merge_layers(&mut d, &[m1, m2], b).unwrap();
        delete_layers(&mut d, &[gone], Some(LayerEntities::MoveTo(a))).unwrap();
        let ours: Vec<SavedState> = layer_states(&d);
        assert_eq!(ours[1].layers.len(), 3, "0, A and B");
        for version in DxfVersion::ALL {
            let options = WriteOptions {
                version: Some(version),
                ..WriteOptions::default()
            };
            let bytes = write_bytes(&d, &options);
            probe(&bytes, version);
            let text = String::from_utf8_lossy(&bytes);
            assert!(text.contains("ACAD_LAYERSTATES"), "{}", version.name());
            let back = read(&bytes).unwrap().drafting;
            let theirs = layer_states(&back);
            assert_eq!(theirs.len(), 2, "{}", version.name());
            for (o, t) in ours.iter().zip(&theirs) {
                assert_eq!(o.name, t.name);
                assert_eq!(o.description, t.description);
                assert_eq!(o.current, t.current);
                assert_eq!(o.mask, t.mask);
                assert_eq!(o.layers, t.layers, "{}", version.name());
            }
            // Written again as read.
            let again = write_bytes(&back, &options);
            let back2 = read(&again).unwrap().drafting;
            assert_eq!(layer_states(&back2).len(), 2);
        }
    }

    #[test]
    fn layer_states_are_imported_from_another_drawing_by_layer_name() {
        let mut source = drawing();
        let sa = new_layer(&mut source, "A");
        new_layer(&mut source, "Only");
        let their_dashed = source.tables.linetype_named("DASHED").expect("DASHED");
        source
            .tables_mut()
            .edit_layer(
                sa,
                &LayerEdit {
                    color: Some(Color::Rgb([10, 20, 30])),
                    linetype: Some(their_dashed),
                    lineweight: Some(Lineweight::Hundredths(50)),
                    alpha: Some(alpha_of_percent(40)),
                    locked: Some(true),
                    ..LayerEdit::default()
                },
            )
            .unwrap();
        source.tables_mut().current_layer = sa;
        save_layer_state(&mut source, "Theirs", "Ground floor", &[sa]).unwrap();
        let mut d = drawing();
        // Another handle for A here, and for DASHED.
        new_layer(&mut d, "Spare");
        let a = new_layer(&mut d, "A");
        let dashed = d.next_handle();
        let old = d.tables.linetype_named("DASHED").expect("DASHED");
        let mut linetype = d.tables_mut().linetypes.remove(old).unwrap();
        linetype.handle = dashed;
        d.tables_mut().linetypes.insert(linetype);
        assert!(a != sa && dashed != their_dashed);
        save_layer_state(&mut d, "Theirs", "old", &[]).unwrap();
        let imported = import_layer_states(&mut d, &source, &[]).unwrap();
        assert_eq!(imported.states, ["Theirs"]);
        assert_eq!(imported.replaced, 1);
        assert_eq!(imported.layers_left_out, 1);
        assert_eq!(
            imported.note(),
            "Imported 1 layer state. 1 state of the same name replaced. 1 layer this drawing does not have left out."
        );
        // The state as theirs, A and DASHED by this drawing's handles.
        let state = layer_state(&d, "Theirs").unwrap();
        assert_eq!(state.description, "Ground floor");
        assert_eq!(state.current, "A");
        assert_eq!(state.mask, states::ALL_PROPERTIES);
        assert_eq!(state.layers.len(), 2, "0 and A");
        assert_eq!(
            state.layers.iter().find(|l| l.layer == a),
            Some(&StateLayer {
                layer: a,
                off: false,
                frozen: false,
                locked: true,
                plot: true,
                vp_frozen: true,
                color: Color::Rgb([10, 20, 30]),
                lineweight: Lineweight::Hundredths(50),
                linetype: Some(dashed),
                plot_style: None,
                alpha: alpha_of_percent(40),
            })
        );
        restore_layer_state(&mut d, "Theirs", None, false).unwrap();
        let layer = d.tables.layers.get(a).unwrap();
        assert!(layer.locked && layer.linetype == dashed);
        // One state of the drawing alone, by its name without case.
        save_layer_state(&mut source, "Walls off", "", &[]).unwrap();
        let one = import_layer_states(&mut d, &source, &["walls off".to_string()]).unwrap();
        assert_eq!(one.states, ["Walls off"]);
        assert_eq!(one.replaced, 0);
        assert_eq!(layer_states(&d).len(), 2);
        assert!(import_layer_states(&mut d, &source, &["Missing".to_string()]).is_err());
    }

    // --- The command line ------------------------------------------------------

    struct Bench {
        d: Drafting,
        cl: CommandLine,
    }

    impl Bench {
        fn new() -> Bench {
            Bench {
                d: drawing(),
                cl: CommandLine::new(Registry::standard()),
            }
        }

        fn give(&mut self, input: Input) -> Response {
            self.cl.input(&mut self.d, &SpaceId::Model, input)
        }

        fn typed(&mut self, text: &str) -> Response {
            self.give(Input::Text {
                text: text.to_string(),
                cursor: None,
            })
        }

        fn all(&mut self, texts: &[&str]) -> Response {
            let mut last = None;
            for t in texts {
                let r = if t.is_empty() {
                    self.give(Input::Enter)
                } else {
                    self.typed(t)
                };
                assert!(
                    r.message.as_deref().is_none_or(|m| !m.contains("Choose")
                        && !m.contains("no layer")
                        && !m.contains("Type")),
                    "{t}: {:?}",
                    r.message
                );
                last = Some(r);
            }
            last.unwrap()
        }

        fn layer(&self, name: &str) -> &Layer {
            let h = named(&self.d, name).expect("the layer");
            self.d.tables.layers.get(h).unwrap()
        }
    }

    #[test]
    fn the_layer_command_s_options_change_the_layers_they_name() {
        let mut b = Bench::new();
        b.all(&["layer", "new", "Walls,Doors,Win1"]);
        assert!(named(&b.d, "Doors").is_some());
        b.all(&["color", "red", "Walls"]);
        assert_eq!(b.layer("Walls").color, Color::Index(1));
        b.all(&["ltype", "DASHED", "Walls"]);
        let dashed = b.d.tables.linetype_named("DASHED").unwrap();
        assert_eq!(b.layer("Walls").linetype, dashed);
        b.all(&["lweight", "0.35", "Walls"]);
        assert_eq!(b.layer("Walls").lineweight, Lineweight::Hundredths(35));
        b.all(&["transparency", "40", "Walls"]);
        assert_eq!(percent_of_alpha(b.layer("Walls").alpha), 40);
        b.all(&["plot", "No", "Doors"]);
        assert!(!b.layer("Doors").plot);
        b.all(&["description", "Outer walls", "Walls"]);
        assert_eq!(b.layer("Walls").description, "Outer walls");
        // Wildcards.
        b.all(&["off", "W*"]);
        assert!(b.layer("Walls").off && b.layer("Win1").off && !b.layer("Doors").off);
        b.all(&["on", "*"]);
        assert!(!b.layer("Walls").off);
        b.all(&["freeze", "Win?"]);
        assert!(b.layer("Win1").frozen);
        b.all(&["thaw", "*"]);
        assert!(!b.layer("Win1").frozen);
        b.all(&["lock", "*"]);
        assert!(b.layer("Doors").locked && b.layer("0").locked);
        b.all(&["unlock", "*"]);
        assert!(!b.layer("Doors").locked);
        b.all(&["make", "Site"]);
        assert_eq!(b.d.tables.current_layer, named(&b.d, "Site").unwrap());
        b.all(&["set", "Walls"]);
        assert_eq!(b.d.tables.current_layer, named(&b.d, "Walls").unwrap());
        b.all(&["rename", "Doors", "Openings"]);
        assert!(named(&b.d, "Openings").is_some() && named(&b.d, "Doors").is_none());
        // A layer state saved, a layer changed, the state restored.
        b.all(&["state", "save", "Plan", "", "off", "Win1"]);
        assert!(b.layer("Win1").off);
        b.all(&["state", "restore", "Plan"]);
        assert!(!b.layer("Win1").off);
        let r = b.all(&["?", "*"]);
        let listed = r.message.unwrap();
        assert!(listed.starts_with("5 layers: 0 ("), "{listed}");
        assert!(listed.contains("Walls (current, Red, DASHED, 0.35 mm, 40% transparent)"));
        let r = b.typed("color");
        assert!(r.message.is_none());
        let r = b.typed("red");
        assert!(r.message.is_none());
        let r = b.typed("Nothing");
        assert_eq!(
            r.message.as_deref(),
            Some("The drawing has no layer “Nothing”.")
        );
        b.give(Input::Cancel);
    }

    #[test]
    fn the_picked_layer_commands_act_on_the_selected_entities_layers() {
        let mut b = Bench::new();
        let a = new_layer(&mut b.d, "A");
        let c = new_layer(&mut b.d, "C");
        let into = new_layer(&mut b.d, "Into");
        let la = add_line(&mut b.d, &SpaceId::Model, a);
        let lc = add_line(&mut b.d, &SpaceId::Model, c);
        let li = add_line(&mut b.d, &SpaceId::Model, into);
        for (command, check) in [
            ("layoff", (|l: &Layer| l.off) as fn(&Layer) -> bool),
            ("layfrz", |l: &Layer| l.frozen),
            ("laylck", |l: &Layer| l.locked),
        ] {
            b.typed(command);
            let r = b.give(Input::Selection { handles: vec![la] });
            assert_eq!(r.ended, Some(Ending::Finished), "{command}");
            assert!(check(b.layer("A")), "{command}");
            // Shown again for the next tool's selection.
            b.d.tables_mut().all_layers(AllLayers::On);
            b.d.tables_mut().all_layers(AllLayers::Thaw);
        }
        b.typed("layulk");
        let r = b.give(Input::Pick {
            handle: la,
            at: [0.0, 0.0],
        });
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(!b.layer("A").locked);
        // Layer Freeze in a model space viewport: that viewport's own.
        b.d.tables_mut().all_layers(AllLayers::Thaw);
        b.cl.set_viewport(Some(1));
        b.typed("layfrz");
        let r = b.give(Input::Selection { handles: vec![lc] });
        assert!(!b.layer("C").frozen);
        let vp = r.viewport_layers.expect("the viewport's freeze");
        assert_eq!(vp.freeze, [c]);
        b.cl.set_viewport(None);
        // Change to Current Layer.
        b.typed("laycur");
        b.give(Input::Selection { handles: vec![lc] });
        assert_eq!(
            layer_of(&b.d, &SpaceId::Model, lc),
            b.d.tables.current_layer
        );
        // Layer Merge: into the layer of an entity picked, after Yes.
        let lc2 = add_line(&mut b.d, &SpaceId::Model, c);
        b.typed("laymrg");
        b.give(Input::Selection { handles: vec![lc2] });
        b.give(Input::Pick {
            handle: li,
            at: [0.0, 0.0],
        });
        let r = b.typed("Yes");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(named(&b.d, "C").is_none());
        assert_eq!(layer_of(&b.d, &SpaceId::Model, lc2), into);
        // Layer Delete: its entities erased after Yes; No keeps it.
        b.typed("laydel");
        b.give(Input::Selection { handles: vec![la] });
        let r = b.typed("No");
        assert_eq!(r.message.as_deref(), Some("No layer deleted."));
        assert!(named(&b.d, "A").is_some());
        b.typed("laydel");
        b.give(Input::Selection { handles: vec![la] });
        let r = b.typed("Yes");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(named(&b.d, "A").is_none());
        assert!(b.d.model.get(la).is_none());
        assert!(r.before.is_some(), "one undo step");
    }
}
