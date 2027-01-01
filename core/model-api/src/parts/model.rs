// SPDX-License-Identifier: MIT
//! The design's own things: sketches, parameters, tables, printing, forms, meshes,
//! scripts: a part of the api (`parts.rs`).

use crate::dispatch::CommandFamily;
use crate::*;

/// The families of commands run here; a new one is one row.
pub(super) fn families<K: Kernel>() -> Vec<CommandFamily<K>> {
    vec![
        // The general sketch (S1, `sketch.rs`).
        CommandFamily {
            names: crate::sketch::SketchCommand::NAMES,
            prefix: Some("sketch."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                // The same commands on a drawing sketch (mitcad#5837).
                if value.get("drawing_sketch").is_some() {
                    return doc.run_drawing_sketch_command(value);
                }
                // What its edits make is one work step of its kind
                // (mitcad#1750), named in the answer.
                let kind = crate::sketch::step_kind(&value);
                let changes = crate::sketch::step_changes(&value);
                let command = crate::sketch::parse_sketch_command(value)?;
                doc.set_sketch_step_kind(kind);
                doc.set_sketch_step_changes(changes);
                let result = doc.run_sketch_command(command);
                let step = doc.recorded_sketch_step();
                doc.set_sketch_step_kind(None);
                result
                    .map(|answer| crate::sketch::with_step(answer, step))
                    .map(crate::sketch::with_shown_texts)
            },
        },
        // Reorient Design (mitcad#502, `reorient.rs`).
        CommandFamily {
            names: crate::reorient::ReorientCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_reorient_command(parse(value, "command")?)
            },
        },
        // Print profiles, the print libraries and slicer files
        // (mitcad#640, `print_profiles.rs`).
        CommandFamily {
            names: crate::print_profiles::PrintProfileCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_print_profile_command(parse(value, "command")?)
            },
        },
        // The parameters as CSV (mitcad#666, `parameters_csv.rs`).
        CommandFamily {
            names: crate::parameters_csv::ParametersCsvCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_parameters_csv_command(parse(value, "command")?)
            },
        },
        // Purge volumes on filament changes (mitcad#705,
        // `purge_volumes.rs`).
        CommandFamily {
            names: crate::purge_volumes::PurgeCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_purge_command(parse(value, "command")?)
            },
        },
        // Image references (mitcad#782, `image_references.rs`).
        CommandFamily {
            names: crate::image_references::ImageReferenceCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_image_reference_command(parse(value, "command")?)
            },
        },
        // Tables of data that expressions look values up in (mitcad#667,
        // `tables.rs`).
        CommandFamily {
            names: crate::tables::TableCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_table_command(parse(value, "command")?)
            },
        },
        // A table as CSV (mitcad#804, `tables_csv.rs`).
        CommandFamily {
            names: crate::tables_csv::TableCsvCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_table_csv_command(parse(value, "command")?)
            },
        },
        // The design's summary (mitcad#1088, `design_properties.rs`).
        CommandFamily {
            names: crate::design_properties::DesignPropertiesCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_design_properties_command(parse(value, "command")?)
            },
        },
        // Print plates (mitcad#1050, `print_plates.rs`).
        CommandFamily {
            names: crate::print_plates::PlateCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_plate_command(parse(value, "command")?)
            },
        },
        // Auto Fix of references a warning found again (mitcad#1223,
        // `auto_fix.rs`).
        CommandFamily {
            names: crate::auto_fix::AutoFixCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::auto_fix::run_auto_fix_command(doc, parse(value, "command")?)
            },
        },
        // 3D sketches (mitcad#1522, `sketch3d.rs`): their own namespace,
        // so that an unknown `sketch3d.` command's error lists theirs.
        CommandFamily {
            names: crate::sketch3d::Sketch3dCommand::NAMES,
            prefix: Some("sketch3d."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                let command = crate::sketch3d::parse_sketch3d_command(value)?;
                // Its notes in plain words too, as a planar sketch's
                // (mitcad#1612).
                doc.run_sketch3d_command(command)
                    .map(crate::sketch::with_shown_texts)
            },
        },
        // Filament changes at print heights (mitcad#1596,
        // `filament_changes.rs`).
        CommandFamily {
            names: crate::filament_changes::FilamentChangeCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::filament_changes::run_filament_change_command(doc, parse(value, "command")?)
            },
        },
        // Forms: control cages edited and their limit surfaces
        // (mitcad#1757, `form.rs`): their own namespace, so that an
        // unknown `form.` command's error lists theirs.
        CommandFamily {
            names: crate::form::FormCommand::NAMES,
            prefix: Some("form."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                let command = crate::form::parse_form_command(value)?;
                crate::form::run_form_command(doc, command)
            },
        },
        // Mesh tools for reverse engineering (mitcad#1871, `mesh_tools.rs`).
        CommandFamily {
            names: crate::mesh_tools::MeshCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_mesh_command(parse(value, "command")?)
            },
        },
        // Sketch blocks of the design (mitcad#2110, `sketch_blocks.rs`);
        // `sketch.insert_block` and `sketch.explode_block` are the
        // sketch's.
        CommandFamily {
            names: crate::sketch_blocks::BlockCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::sketch_blocks::run(doc, parse(value, "command")?)
                    .map(crate::sketch::with_shown_texts)
            },
        },
        // Groups of user parameters (mitcad#2180, `parameter_groups.rs`).
        CommandFamily {
            names: crate::parameter_groups::GroupCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::parameter_groups::run(doc, parse(value, "command")?)
            },
        },
        // Selection sets of the design (mitcad#2192,
        // `selection_sets.rs`).
        CommandFamily {
            names: crate::selection_sets::SelectionSetCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::selection_sets::run(doc, parse(value, "command")?)
            },
        },
        // Scripts: the timeline as a script, a script run as one undo
        // step (mitcad#2245, `script_export.rs`).
        CommandFamily {
            names: crate::script_export::ScriptCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::script_export::run(doc, parse(value, "command")?)
            },
        },
        // Point clouds (mitcad#2240, `point_clouds.rs`).
        CommandFamily {
            names: crate::point_clouds::PointCloudCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::point_clouds::run(doc, parse(value, "command")?)
            },
        },
        // Decals: images put on faces of bodies (mitcad#2244,
        // `decals.rs`).
        CommandFamily {
            names: crate::decals::DecalCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::decals::run(doc, parse(value, "command")?)
            },
        },
        // Construction sets (mitcad#2514, `construction_sets.rs`).
        CommandFamily {
            names: crate::construction_sets::ConstructionSetCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::construction_sets::run(doc, parse(value, "command")?)
            },
        },
        // A planar sketch pasted as a sketch of its own (mitcad#2904,
        // `sketch_paste.rs`).
        CommandFamily {
            names: crate::sketch_paste::SketchPasteCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::sketch_paste::run(doc, parse(value, "command")?)
            },
        },
        // The design's decimals of masses, areas and volumes
        // (mitcad#3189, `physical_decimals.rs`).
        CommandFamily {
            names: crate::physical_decimals::PhysicalDecimalsCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::physical_decimals::run(doc, parse(value, "command")?)
            },
        },
        // How the design shows lengths (mitcad#3252,
        // `length_display.rs`).
        CommandFamily {
            names: crate::length_display::LengthDisplayCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::length_display::run(doc, parse(value, "command")?)
            },
        },
        // Discard History (mitcad#3720, `discard_history.rs`).
        CommandFamily {
            names: crate::discard_history::DiscardHistoryCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::discard_history::run(doc, parse(value, "command")?)
            },
        },
        // Clone Body (mitcad#3834, `body_clone.rs`).
        CommandFamily {
            names: crate::body_clone::CloneBodyCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::body_clone::run(doc, parse(value, "command")?)
            },
        },
        // Copied bodies pasted into this design (mitcad#4094,
        // `body_paste.rs`).
        CommandFamily {
            names: crate::body_paste::BodyPasteCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::body_paste::run(doc, parse(value, "command")?)
            },
        },
        // Thread libraries of one's own (mitcad#4520,
        // `thread_library.rs`): a namespace of their own.
        CommandFamily {
            names: crate::thread_library::ThreadLibraryCommand::NAMES,
            prefix: Some("thread_library."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::thread_library::run(doc, parse(value, "thread library command")?)
            },
        },
        // Where a sketch of a component placed several times was made
        // (mitcad#4478, `sketch_places.rs`).
        CommandFamily {
            names: crate::sketch_places::SketchPlaceCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::sketch_places::run(doc, parse(value, "command")?)
            },
        },
        // Move to User Parameters of any model parameter (mitcad#4788,
        // `parameter_moves.rs`).
        CommandFamily {
            names: crate::parameter_moves::ParameterMoveCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::parameter_moves::run(doc, parse(value, "command")?)
            },
        },
        // Optimize Design: the removal of unused resources (mitcad#5143,
        // `unused_resources.rs`).
        CommandFamily {
            names: crate::unused_resources::UnusedResourcesCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::unused_resources::run(doc, parse(value, "command")?)
            },
        },
        // Appearances that follow a feature's faces (mitcad#5754,
        // `feature_appearances.rs`).
        CommandFamily {
            names: crate::feature_appearances::FeatureAppearanceCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::feature_appearances::run(doc, parse(value, "command")?)
            },
        },
        // Recognize Threads' conversion (mitcad#5749,
        // `thread_recognition.rs`).
        CommandFamily {
            names: crate::thread_recognition::ThreadRecognitionCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::thread_recognition::run(doc, parse(value, "command")?)
            },
        },
        // Design Instructions for AI assistants (mitcad#5776,
        // `design_instructions.rs`).
        CommandFamily {
            names: crate::design_instructions::DesignInstructionsCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::design_instructions::run(doc, parse(value, "command")?)
            },
        },
        // The design's file name, the computed File name (mitcad#6006,
        // `file_names.rs`).
        CommandFamily {
            names: crate::file_names::FileNameCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::file_names::run(doc, parse(value, "command")?)
            },
        },
        // Asking before keeping a change that moves components off
        // assembly constraints (mitcad#5818, `constraint_questions.rs`).
        CommandFamily {
            names: crate::constraint_questions::ConstraintQuestionCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::constraint_questions::run(doc, parse(value, "command")?)
            },
        },
        // Print Appearance (mitcad#6169, `print_appearances.rs`).
        CommandFamily {
            names: crate::print_appearances::PrintAppearanceCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::print_appearances::run(doc, parse(value, "command")?)
            },
        },
        // Sheet rules kept in libraries (mitcad#6984,
        // `sheet_rules_library.rs`): a namespace of their own.
        CommandFamily {
            names: crate::sheet_rules_library::SheetRulesLibraryCommand::NAMES,
            prefix: Some("sheet_rules_library."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::sheet_rules_library::run(doc, parse(value, "sheet rules library command")?)
            },
        },
        // Several parameters set with one rebuild (mitcad#7909,
        // `parameters_together.rs`).
        CommandFamily {
            names: crate::parameters_together::TogetherCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::parameters_together::run(doc, parse(value, "command")?)
            },
        },
        // Several things deleted at once (mitcad#7845, `delete_set.rs`).
        CommandFamily {
            names: crate::delete_set::DeleteSetCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::delete_set::run(doc, parse(value, "command")?)
            },
        },
    ]
}
