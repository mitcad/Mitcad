// SPDX-License-Identifier: MIT
//! Saved layer states through a `.dwg` (mitcad#5323): a drawing's states
//! written by the DWG writer in R2000 and R2018 are the file's own states
//! when it is read again, and import into another drawing from the file
//! with each state's name, description and layers' properties as saved.

use mitcad_dwg::Version;

use super::{read, write, write_file};
use crate::dxf::WriteOptions;
use crate::entity::{Color, Common, EntityKind, Line, Lineweight};
use crate::handle::Handle;
use crate::layers::states::ALL_PROPERTIES;
use crate::layers::{
    LayerEdit, SavedState, alpha_of_percent, import_layer_states, layer_state, layer_states,
    restore_layer_state, save_layer_state,
};
use crate::space::{Drafting, SpaceId};

/// The versions the states are written in: the oldest written and the
/// newest.
const VERSIONS: [Version; 2] = [Version::R2000, Version::R2018];

fn new_layer(d: &mut Drafting, name: &str) -> Handle {
    let mut seed = d.seed;
    let h = d.tables_mut().add_layer(&mut seed, name).unwrap();
    d.seed = seed;
    h
}

fn edit(d: &mut Drafting, layer: Handle, edit: &LayerEdit) {
    d.tables_mut().edit_layer(layer, edit).unwrap();
}

fn named(d: &Drafting, name: &str) -> Handle {
    d.tables
        .layers
        .by_name(name)
        .map(|l| l.handle)
        .unwrap_or_else(|| panic!("no layer {name}"))
}

/// A drawing with two saved states: "Plan" (Walls locked, a true color,
/// dashed, 0.50 mm, 40 % transparent; Doors frozen, not plotted, frozen
/// in the viewport) and "Walls off" (Walls off too), and a line on Walls.
fn source() -> Drafting {
    let mut d = Drafting::new();
    let walls = new_layer(&mut d, "Walls");
    let doors = new_layer(&mut d, "Doors");
    let dashed = d.tables.linetype_named("DASHED").expect("DASHED");
    edit(
        &mut d,
        walls,
        &LayerEdit {
            color: Some(Color::Rgb([10, 20, 30])),
            linetype: Some(dashed),
            lineweight: Some(Lineweight::Hundredths(50)),
            alpha: Some(alpha_of_percent(40)),
            locked: Some(true),
            ..LayerEdit::default()
        },
    );
    edit(
        &mut d,
        doors,
        &LayerEdit {
            color: Some(Color::Index(3)),
            frozen: Some(true),
            plot: Some(false),
            ..LayerEdit::default()
        },
    );
    d.add(
        &SpaceId::Model,
        Common::on(walls),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [100.0, 0.0],
        }),
    )
    .unwrap();
    save_layer_state(&mut d, "Plan", "Ground floor", &[doors]).unwrap();
    edit(
        &mut d,
        walls,
        &LayerEdit {
            on: Some(false),
            ..LayerEdit::default()
        },
    );
    save_layer_state(&mut d, "Walls off", "", &[]).unwrap();
    d
}

/// The states as saved: names, descriptions, the current layer, the
/// properties a restore sets and each layer's settings.
fn same_states(v: Version, ours: &[SavedState], theirs: &[SavedState]) {
    let names = |s: &[SavedState]| s.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(theirs), names(ours), "{v}");
    for (o, t) in ours.iter().zip(theirs) {
        assert_eq!(t.description, o.description, "{v}: {}", o.name);
        assert_eq!(t.current, o.current, "{v}: {}", o.name);
        assert_eq!(t.mask, o.mask, "{v}: {}", o.name);
        assert_eq!(t.layers, o.layers, "{v}: {}", o.name);
    }
}

/// A `.dwg` file's own layer states are read when it is opened (the DWG
/// reader, as `drafting_import_dwg` reads a file), as they were saved,
/// in R2000 and R2018; restored there they give the layers their saved
/// settings; written again from what was read, the same.
#[test]
fn a_dwg_files_own_layer_states_are_read_when_it_is_opened() {
    let d = source();
    let ours = layer_states(&d);
    assert_eq!(ours.len(), 2);
    for v in VERSIONS {
        let written =
            write(&d, &WriteOptions::default(), Some(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(written.version, v);
        let back = read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(back.version, v);
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        let mut opened = back.dxf.drafting;
        let theirs = layer_states(&opened);
        same_states(v, &ours, &theirs);
        let plan = &theirs[0];
        assert_eq!(plan.description, "Ground floor", "{v}");
        assert_eq!(plan.mask, ALL_PROPERTIES, "{v}");
        let walls = named(&opened, "Walls");
        let doors = named(&opened, "Doors");
        let w = plan.layers.iter().find(|l| l.layer == walls).unwrap();
        assert!(w.locked && !w.off && !w.frozen, "{v}: {w:?}");
        assert_eq!(w.color, Color::Rgb([10, 20, 30]), "{v}");
        assert_eq!(w.lineweight, Lineweight::Hundredths(50), "{v}");
        assert_eq!(w.alpha, alpha_of_percent(40), "{v}");
        assert_eq!(w.linetype, opened.tables.linetype_named("DASHED"), "{v}");
        let dr = plan.layers.iter().find(|l| l.layer == doors).unwrap();
        assert!(dr.frozen && !dr.plot && dr.vp_frozen, "{v}: {dr:?}");
        assert_eq!(dr.color, Color::Index(3), "{v}");
        // Walls is off in the file; Plan turns it on again.
        assert!(opened.tables.layers.get(walls).unwrap().off, "{v}");
        restore_layer_state(&mut opened, "Plan", None, false).unwrap();
        let layer = opened.tables.layers.get(walls).unwrap();
        assert!(!layer.off && layer.locked, "{v}");
        assert_eq!(layer.color, Color::Rgb([10, 20, 30]), "{v}");
        // Written again as read, read again: the same states.
        let again = write(&opened, &WriteOptions::default(), Some(v))
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        let back2 = read(&again.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        same_states(v, &ours, &layer_states(&back2.dxf.drafting));
    }
}

/// The layer states of a `.dwg` file written in R2000 and R2018 import
/// into another drawing, read as an import reads the file
/// (`xref::read_drawing`): each state's name, description and layers'
/// properties as saved, its layers and line types matched by name, the
/// layer this drawing lacks left out; one state by name too.
#[test]
fn layer_states_are_imported_from_a_dwg_file() {
    let dir = std::env::temp_dir().join(format!("mitcad-layer-states-5323-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let d = source();
    for v in VERSIONS {
        let file = dir.join(format!("states-{}.dwg", v.name()));
        write_file(&d, &WriteOptions::default(), Some(v), &file)
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        let (from_file, _) =
            crate::xref::read_drawing(&file).unwrap_or_else(|e| panic!("{v}: {e}"));
        let mut ours = Drafting::new();
        // Other handles for the layers here.
        new_layer(&mut ours, "Spare");
        let walls = new_layer(&mut ours, "Walls");
        let imported =
            import_layer_states(&mut ours, &from_file, &[]).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(imported.states, ["Plan", "Walls off"], "{v}");
        assert_eq!(imported.replaced, 0, "{v}");
        // Doors, in each state.
        assert_eq!(imported.layers_left_out, 2, "{v}");
        let plan = layer_state(&ours, "Plan").unwrap();
        assert_eq!(plan.description, "Ground floor", "{v}");
        assert_eq!(plan.current, "0", "{v}");
        assert_eq!(plan.mask, ALL_PROPERTIES, "{v}");
        assert_eq!(plan.layers.len(), 2, "{v}: 0 and Walls");
        let w = plan.layers.iter().find(|l| l.layer == walls).unwrap();
        assert!(w.locked && !w.off && !w.frozen && w.plot, "{v}: {w:?}");
        assert_eq!(w.color, Color::Rgb([10, 20, 30]), "{v}");
        assert_eq!(w.lineweight, Lineweight::Hundredths(50), "{v}");
        assert_eq!(w.alpha, alpha_of_percent(40), "{v}");
        assert_eq!(w.linetype, ours.tables.linetype_named("DASHED"), "{v}");
        let off = layer_state(&ours, "Walls off").unwrap();
        assert_eq!(off.description, "", "{v}");
        assert!(
            off.layers.iter().any(|l| l.layer == walls && l.off),
            "{v}: {off:?}"
        );
        // Restored here: the layers take the saved settings.
        restore_layer_state(&mut ours, "Plan", None, false).unwrap();
        let layer = ours.tables.layers.get(walls).unwrap();
        assert!(layer.locked && !layer.off, "{v}");
        assert_eq!(layer.color, Color::Rgb([10, 20, 30]), "{v}");
        assert_eq!(layer.lineweight, Lineweight::Hundredths(50), "{v}");
        assert_eq!(Some(layer.linetype), ours.tables.linetype_named("DASHED"));
        restore_layer_state(&mut ours, "Walls off", None, false).unwrap();
        assert!(ours.tables.layers.get(walls).unwrap().off, "{v}");
        // One state by name.
        let mut one = Drafting::new();
        new_layer(&mut one, "Walls");
        let imported = import_layer_states(&mut one, &from_file, &["walls off".to_string()])
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(imported.states, ["Walls off"], "{v}");
        assert_eq!(layer_states(&one).len(), 1, "{v}");
    }
}
