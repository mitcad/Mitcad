// SPDX-License-Identifier: MIT
//! Which method runs a JSON command (mitcad#585). The enums of commands
//! and queries are declared with the name of each variant
//! (`named_enum!`), and the families of commands are one table of those
//! names and the method that runs them (`Document::command_families`): a
//! new family is one row there, and a command its enum does not list
//! cannot be sent elsewhere.

use serde_json::Value;

use super::prelude::*;
use super::{ApiError, parse};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

/// Declares an internally tagged enum of commands or queries with the
/// name of each variant on the wire written before it:
///
/// ```text
/// named_enum! {
///     #[derive(Debug, Deserialize)]
///     #[serde(tag = "cmd", deny_unknown_fields)]
///     pub(crate) enum ExampleCommand {
///         "do_this" => DoThis { value: f64 },
///         "do_that" => DoThat(Box<That>),
///         "stop" => Stop,
///     }
/// }
/// ```
///
/// Each variant gets `#[serde(rename = "<name>")]`, and the enum's `NAMES`
/// lists the names in the variants' order (the order serde's error for an
/// unknown name lists them in). The enum's other attributes and the
/// variants' own (documentation, the fields and their attributes) are kept
/// as they are; a variant must not have a `rename` of its own.
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $(#[$variant_meta:meta])*
                $wire:literal => $variant:ident
                $({ $($fields:tt)* })?
                $(( $($tuple:tt)* ))?
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis enum $name {
            $(
                $(#[$variant_meta])*
                #[serde(rename = $wire)]
                $variant $({ $($fields)* })? $(( $($tuple)* ))?,
            )*
        }

        impl $name {
            /// The variants' names on the wire (the `cmd` or `query` of the
            /// JSON), in the variants' order.
            // The document's own commands and the queries are listed only
            // by the tests.
            #[allow(dead_code)]
            pub(crate) const NAMES: &'static [&'static str] = &[$($wire),*];
        }
    };
}
pub(crate) use named_enum;

/// A family of commands and the method that runs them.
pub(super) struct CommandFamily<K: Kernel> {
    /// Its commands' names (its enum's `NAMES`).
    pub(super) names: &'static [&'static str],
    /// Also every other name with this prefix, so that the family's own
    /// error lists its commands for an unknown one.
    pub(super) prefix: Option<&'static str>,
    /// Reads the command and runs it.
    pub(super) run: fn(&mut Document<K>, Value) -> Result<Value, ApiError>,
}

impl<K: Kernel> CommandFamily<K> {
    /// Whether the family runs the command of this name.
    pub(super) fn runs(&self, cmd: &str) -> bool {
        self.names.contains(&cmd) || self.prefix.is_some_and(|prefix| cmd.starts_with(prefix))
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DispatchOps<K: Kernel> {
    /// The families of commands besides the document's own (`Command`,
    /// which takes every other name, so that its error lists its commands
    /// for an unknown one). A new family is one row here.
    fn command_families() -> [CommandFamily<K>; 122];
}

impl<K: Kernel> DispatchOps<K> for Document<K> {
    fn command_families() -> [CommandFamily<K>; 122] {
        [
            // Gears: the motion link of a mesh (mitcad#472, `gears.rs`),
            // run as the `add_motion_link` worked out from the gears. It has
            // no enum: `link_gears_json` reads its fields.
            CommandFamily {
                names: &["link_gears"],
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    let link = doc.link_gears_json(&value)?;
                    doc.run_joint_command(parse(link, "command")?)
                },
            },
            // The general sketch (S1, `sketch.rs`).
            CommandFamily {
                names: super::sketch::SketchCommand::NAMES,
                prefix: Some("sketch."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    // The same commands on a drawing sketch (mitcad#5837).
                    if value.get("drawing_sketch").is_some() {
                        return doc.run_drawing_sketch_command(value);
                    }
                    // What its edits make is one work step of its kind
                    // (mitcad#1750), named in the answer.
                    let kind = super::sketch::step_kind(&value);
                    let changes = super::sketch::step_changes(&value);
                    let command = super::sketch::parse_sketch_command(value)?;
                    doc.set_sketch_step_kind(kind);
                    doc.set_sketch_step_changes(changes);
                    let result = doc.run_sketch_command(command);
                    let step = doc.recorded_sketch_step();
                    doc.set_sketch_step_kind(None);
                    result
                        .map(|answer| super::sketch::with_step(answer, step))
                        .map(super::sketch::with_shown_texts)
                },
            },
            // Components and occurrences (F6, `components.rs`).
            CommandFamily {
                names: super::components::ComponentCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_component_command(parse(value, "command")?)
                },
            },
            // Joints between occurrences (mitcad#55, `joints.rs`).
            CommandFamily {
                names: super::joints::JointCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_joint_command(parse(value, "command")?)
                },
            },
            // Configuration tables and library parts (mitcad#64,
            // `libraries.rs`).
            CommandFamily {
                names: super::libraries::LibraryCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_library_command(parse(value, "command")?)
                },
            },
            // Move Features into a Component (mitcad#171, `move_features.rs`).
            CommandFamily {
                names: super::move_features::MoveCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_move_command(parse(value, "command")?)
                },
            },
            // Design policy (mitcad#220, `policy.rs`).
            CommandFamily {
                names: super::policy::PolicyCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_policy_command(parse(value, "command")?)
                },
            },
            // The BUILD tab (mitcad#375, `build.rs`). Its commands, Gear
            // Drive and Casework among them (below), ground what they place
            // by their own rule, not Ground first component (mitcad#6108).
            CommandFamily {
                names: super::build::BuildCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    let command: super::build::BuildCommand = parse(value, "command")?;
                    doc.with_own_grounding(|doc| doc.run_build_command(command))
                },
            },
            // Motion studies and contact sets (mitcad#454, `motion.rs`).
            CommandFamily {
                names: super::motion::MotionCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_motion_command(parse(value, "command")?)
                },
            },
            // Typed property sets (mitcad#496, `properties.rs`).
            CommandFamily {
                names: super::properties::PropertyCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_property_command(parse(value, "command")?)
                },
            },
            // Reorient Design (mitcad#502, `reorient.rs`).
            CommandFamily {
                names: super::reorient::ReorientCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_reorient_command(parse(value, "command")?)
                },
            },
            // Materials and components' default materials (mitcad#640,
            // `materials.rs`).
            CommandFamily {
                names: super::materials::MaterialCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_material_command(parse(value, "command")?)
                },
            },
            // Print profiles, the print libraries and slicer files
            // (mitcad#640, `print_profiles.rs`).
            CommandFamily {
                names: super::print_profiles::PrintProfileCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_print_profile_command(parse(value, "command")?)
                },
            },
            // Gear pairs and belt drives on two placements (mitcad#656,
            // `drives.rs`).
            CommandFamily {
                names: super::drives::DriveCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_drive_command(parse(value, "command")?)
                },
            },
            // Measurement objects (mitcad#649, `measurements.rs`).
            CommandFamily {
                names: super::measurements::MeasurementCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_measurement_command(parse(value, "command")?)
                },
            },
            // The parameters as CSV (mitcad#666, `parameters_csv.rs`).
            CommandFamily {
                names: super::parameters_csv::ParametersCsvCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_parameters_csv_command(parse(value, "command")?)
                },
            },
            // Purge volumes on filament changes (mitcad#705,
            // `purge_volumes.rs`).
            CommandFamily {
                names: super::purge_volumes::PurgeCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_purge_command(parse(value, "command")?)
                },
            },
            // Drawings kept in the design (mitcad#707, `drawings.rs`).
            CommandFamily {
                names: super::drawings::DrawingCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_drawing_command(parse(value, "command")?)
                },
            },
            // Image references (mitcad#782, `image_references.rs`).
            CommandFamily {
                names: super::image_references::ImageReferenceCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_image_reference_command(parse(value, "command")?)
                },
            },
            // Tables of data that expressions look values up in (mitcad#667,
            // `tables.rs`).
            CommandFamily {
                names: super::tables::TableCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_table_command(parse(value, "command")?)
                },
            },
            // A table as CSV (mitcad#804, `tables_csv.rs`).
            CommandFamily {
                names: super::tables_csv::TableCsvCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_table_csv_command(parse(value, "command")?)
                },
            },
            // Cut sheets (mitcad#853, `cut_sheets.rs`).
            CommandFamily {
                names: super::cut_sheets::CutSheetCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_cut_sheet_command(parse(value, "command")?)
                },
            },
            // A configuration table's rows as CSV (mitcad#1044,
            // `configuration_rows_csv.rs`).
            CommandFamily {
                names: super::configuration_rows_csv::RowsCsvCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_rows_csv_command(parse(value, "command")?)
                },
            },
            // The design's summary (mitcad#1088, `design_properties.rs`).
            CommandFamily {
                names: super::design_properties::DesignPropertiesCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_design_properties_command(parse(value, "command")?)
                },
            },
            // Comments pinned to the model for an AI agent (mitcad#1119,
            // `comments.rs`).
            CommandFamily {
                names: super::comments::CommentCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_comment_command(parse(value, "command")?)
                },
            },
            // Print plates (mitcad#1050, `print_plates.rs`).
            CommandFamily {
                names: super::print_plates::PlateCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_plate_command(parse(value, "command")?)
                },
            },
            // Auto Fix of references a warning found again (mitcad#1223,
            // `auto_fix.rs`).
            CommandFamily {
                names: super::auto_fix::AutoFixCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::auto_fix::run_auto_fix_command(doc, parse(value, "command")?)
                },
            },
            // 3D sketches (mitcad#1522, `sketch3d.rs`): their own namespace,
            // so that an unknown `sketch3d.` command's error lists theirs.
            CommandFamily {
                names: super::sketch3d::Sketch3dCommand::NAMES,
                prefix: Some("sketch3d."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    let command = super::sketch3d::parse_sketch3d_command(value)?;
                    // Its notes in plain words too, as a planar sketch's
                    // (mitcad#1612).
                    doc.run_sketch3d_command(command)
                        .map(super::sketch::with_shown_texts)
                },
            },
            // Filament changes at print heights (mitcad#1596,
            // `filament_changes.rs`).
            CommandFamily {
                names: super::filament_changes::FilamentChangeCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::filament_changes::run_filament_change_command(
                        doc,
                        parse(value, "command")?,
                    )
                },
            },
            // Flex items (mitcad#1713, `flex.rs`): a namespace of their own,
            // so that the error of an unknown `flex.` command lists theirs.
            CommandFamily {
                names: super::flex::FlexCommand::NAMES,
                prefix: Some("flex."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::flex::run_flex_command(doc, parse(value, "flex command")?)
                },
            },
            // The gravity tool (mitcad#1713, Part B, `gravity.rs`): a
            // namespace of its own, as Flex's.
            CommandFamily {
                names: super::gravity::GravityCommand::NAMES,
                prefix: Some("gravity."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::gravity::run_gravity_command(doc, parse(value, "gravity command")?)
                },
            },
            // CAM setups, operations and machines (mitcad#1013, `cam.rs`).
            CommandFamily {
                names: super::cam::CamCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::cam::run_cam_command(doc, parse(value, "command")?)
                },
            },
            // Forms: control cages edited and their limit surfaces
            // (mitcad#1757, `form.rs`): their own namespace, so that an
            // unknown `form.` command's error lists theirs.
            CommandFamily {
                names: super::form::FormCommand::NAMES,
                prefix: Some("form."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    let command = super::form::parse_form_command(value)?;
                    super::form::run_form_command(doc, command)
                },
            },
            // Convert to Features (mitcad#1815, `convert_derived.rs`).
            CommandFamily {
                names: super::convert_derived::ConvertCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_convert_command(parse(value, "command")?)
                },
            },
            // Mesh tools for reverse engineering (mitcad#1871, `mesh_tools.rs`).
            CommandFamily {
                names: super::mesh_tools::MeshCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    doc.run_mesh_command(parse(value, "command")?)
                },
            },
            // Sketch blocks of the design (mitcad#2110, `sketch_blocks.rs`);
            // `sketch.insert_block` and `sketch.explode_block` are the
            // sketch's.
            CommandFamily {
                names: super::sketch_blocks::BlockCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::sketch_blocks::run(doc, parse(value, "command")?)
                        .map(super::sketch::with_shown_texts)
                },
            },
            // Groups of user parameters (mitcad#2180, `parameter_groups.rs`).
            CommandFamily {
                names: super::parameter_groups::GroupCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::parameter_groups::run(doc, parse(value, "command")?)
                },
            },
            // Selection sets of the design (mitcad#2192,
            // `selection_sets.rs`).
            CommandFamily {
                names: super::selection_sets::SelectionSetCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::selection_sets::run(doc, parse(value, "command")?)
                },
            },
            // Scripts: the timeline as a script, a script run as one undo
            // step (mitcad#2245, `script_export.rs`).
            CommandFamily {
                names: super::script_export::ScriptCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::script_export::run(doc, parse(value, "command")?)
                },
            },
            // Point clouds (mitcad#2240, `point_clouds.rs`).
            CommandFamily {
                names: super::point_clouds::PointCloudCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::point_clouds::run(doc, parse(value, "command")?)
                },
            },
            // Decals: images put on faces of bodies (mitcad#2244,
            // `decals.rs`).
            CommandFamily {
                names: super::decals::DecalCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::decals::run(doc, parse(value, "command")?)
                },
            },
            // Exploded views of assemblies (mitcad#2113, `explode.rs`).
            CommandFamily {
                names: super::explode::ExplodeCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::explode::run(doc, parse(value, "command")?)
                },
            },
            // The drawing book (mitcad#2448, `drawing_book.rs`).
            CommandFamily {
                names: super::drawing_book::DrawingBookCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drawing_book::run(doc, parse(value, "command")?)
                },
            },
            // Construction sets (mitcad#2514, `construction_sets.rs`).
            CommandFamily {
                names: super::construction_sets::ConstructionSetCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::construction_sets::run(doc, parse(value, "command")?)
                },
            },
            // Gear Drive: placed drives of gears with their joints and
            // motion links (mitcad#2608, `gear_drives.rs`).
            CommandFamily {
                names: super::gear_drives::GearDriveCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    let command: super::gear_drives::GearDriveCommand = parse(value, "command")?;
                    doc.with_own_grounding(|doc| super::gear_drives::run(doc, command))
                },
            },
            // Simulation studies (mitcad#1335, `simulation.rs`).
            CommandFamily {
                names: super::simulation::SimulationCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::simulation::run_simulation_command(doc, parse(value, "command")?)
                },
            },
            // Circuit boards linked from their .kicad_pcb files
            // (mitcad#2648, `boards.rs`).
            CommandFamily {
                names: super::boards::BoardCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::boards::run(doc, parse(value, "command")?)
                },
            },
            // A planar sketch pasted as a sketch of its own (mitcad#2904,
            // `sketch_paste.rs`).
            CommandFamily {
                names: super::sketch_paste::SketchPasteCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::sketch_paste::run(doc, parse(value, "command")?)
                },
            },
            // Purchased items of a design (mitcad#2913,
            // `purchased_items.rs`).
            CommandFamily {
                names: super::purchased_items::PurchasedItemCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::purchased_items::run(doc, parse(value, "command")?)
                },
            },
            // Casework: a cabinet, a box or a drawer of panels joined by
            // Wood Joints (mitcad#2604, `casework.rs`).
            CommandFamily {
                names: super::casework::CaseworkCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    let command: super::casework::CaseworkCommand = parse(value, "command")?;
                    doc.with_own_grounding(|doc| super::casework::run(doc, command))
                },
            },
            // The design's decimals of masses, areas and volumes
            // (mitcad#3189, `physical_decimals.rs`).
            CommandFamily {
                names: super::physical_decimals::PhysicalDecimalsCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::physical_decimals::run(doc, parse(value, "command")?)
                },
            },
            // A Reference Faces' or Reference Edges' link to its sources
            // (mitcad#3200, `reference_links.rs`).
            CommandFamily {
                names: super::reference_links::ReferenceLinkCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::reference_links::run(doc, parse(value, "command")?)
                },
            },
            // Property forms (mitcad#3247, `property_forms.rs`).
            CommandFamily {
                names: super::property_forms::PropertyFormCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::property_forms::run(doc, parse(value, "command")?)
                },
            },
            // How the design shows lengths (mitcad#3252,
            // `length_display.rs`).
            CommandFamily {
                names: super::length_display::LengthDisplayCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::length_display::run(doc, parse(value, "command")?)
                },
            },
            // Save as Single Body (mitcad#3421, `single_body.rs`).
            CommandFamily {
                names: super::single_body::SingleBodyCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::single_body::run(doc, parse(value, "command")?)
                },
            },
            // An assembly's datums and patterns of components (mitcad#3657,
            // `assembly_policy.rs`).
            CommandFamily {
                names: super::assembly_policy::AssemblyPolicyCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::assembly_policy::run(doc, parse(value, "command")?)
                },
            },
            // Assembly Pose (mitcad#3494, `assembly_poses.rs`).
            CommandFamily {
                names: super::assembly_poses::AssemblyPoseCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::assembly_poses::run(doc, parse(value, "command")?)
                },
            },
            // Parts nested on stock sheets, a setup per sheet and the job's
            // PDF (mitcad#3362, `cut_sheets/nest.rs`).
            CommandFamily {
                names: super::cut_sheets::nest::NestCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::cut_sheets::nest::run(doc, parse(value, "command")?)
                },
            },
            // Positions of an assembly (mitcad#3395,
            // `assembly_positions.rs`).
            CommandFamily {
                names: super::assembly_positions::PositionCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::assembly_positions::run(doc, parse(value, "command")?)
                },
            },
            // Discard History (mitcad#3720, `discard_history.rs`).
            CommandFamily {
                names: super::discard_history::DiscardHistoryCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::discard_history::run(doc, parse(value, "command")?)
                },
            },
            // Clone Body (mitcad#3834, `body_clone.rs`).
            CommandFamily {
                names: super::body_clone::CloneBodyCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::body_clone::run(doc, parse(value, "command")?)
                },
            },
            // The texture sets fetched for library appearances
            // (mitcad#4092, `library_textures.rs`).
            CommandFamily {
                names: super::library_textures::LibraryTextureCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::library_textures::run(doc, parse(value, "command")?)
                },
            },
            // Copied bodies pasted into this design (mitcad#4094,
            // `body_paste.rs`).
            CommandFamily {
                names: super::body_paste::BodyPasteCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::body_paste::run(doc, parse(value, "command")?)
                },
            },
            // Thread libraries of one's own (mitcad#4520,
            // `thread_library.rs`): a namespace of their own.
            CommandFamily {
                names: super::thread_library::ThreadLibraryCommand::NAMES,
                prefix: Some("thread_library."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::thread_library::run(doc, parse(value, "thread library command")?)
                },
            },
            // Where a sketch of a component placed several times was made
            // (mitcad#4478, `sketch_places.rs`).
            CommandFamily {
                names: super::sketch_places::SketchPlaceCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::sketch_places::run(doc, parse(value, "command")?)
                },
            },
            // Move to User Parameters of any model parameter (mitcad#4788,
            // `parameter_moves.rs`).
            CommandFamily {
                names: super::parameter_moves::ParameterMoveCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::parameter_moves::run(doc, parse(value, "command")?)
                },
            },
            // A project's design policy in an open design (mitcad#4973,
            // `project_policy.rs`).
            CommandFamily {
                names: super::project_policy::ProjectPolicyCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::project_policy::run(doc, parse(value, "command")?)
                },
            },
            // Optimize Design: the removal of unused resources (mitcad#5143,
            // `unused_resources.rs`).
            CommandFamily {
                names: super::unused_resources::UnusedResourcesCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::unused_resources::run(doc, parse(value, "command")?)
                },
            },
            // The window's movement level of components (mitcad#5279,
            // `movement_levels.rs`).
            CommandFamily {
                names: super::movement_levels::MovementLevelCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::movement_levels::run(doc, parse(value, "command")?)
                },
            },
            // 2D drafting in a drawing's spaces (mitcad#4734, `drafting.rs`).
            CommandFamily {
                names: super::drafting::DraftingCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting::run(doc, parse(value, "command")?)
                },
            },
            // The drafting command line on a drawing's spaces (mitcad#4735,
            // `drafting_line.rs`).
            CommandFamily {
                names: super::drafting_line::DraftingLineCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_line::run(doc, parse(value, "command")?)
                },
            },
            // A DXF file's 2D content as a drawing (mitcad#4736,
            // `drafting_dxf.rs`).
            CommandFamily {
                names: super::drafting_dxf::DraftingDxfCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_dxf::run(doc, parse(value, "command")?)
                },
            },
            // A drawing's snaps and tracking (mitcad#4738,
            // `drafting_snap.rs`).
            CommandFamily {
                names: super::drafting_snap::DraftingSnapCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_snap::run(doc, parse(value, "command")?)
                },
            },
            // Layers and the Properties palette of 2D drafting (mitcad#4743,
            // `drafting_layers.rs`).
            CommandFamily {
                names: super::drafting_layers::DraftingLayerCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_layers::run(doc, parse(value, "command")?)
                },
            },
            // Selection in a drawing's spaces (mitcad#4739,
            // `drafting_select.rs`).
            CommandFamily {
                names: super::drafting_select::DraftingSelectCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_select::run(doc, parse(value, "command")?)
                },
            },
            // Text styles of 2D drafting (mitcad#4744, `drafting_text.rs`).
            CommandFamily {
                names: super::drafting_text::DraftingTextCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_text::run(doc, parse(value, "command")?)
                },
            },
            // Blocks of 2D drafting (mitcad#4747, `drafting_blocks.rs`).
            CommandFamily {
                names: super::drafting_blocks::DraftingBlockCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_blocks::run(doc, parse(value, "command")?)
                },
            },
            // The drafting clipboard (mitcad#4750, `drafting_clip.rs`).
            CommandFamily {
                names: super::drafting_clip::DraftingClipCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_clip::run(doc, parse(value, "command")?)
                },
            },
            // Annotation scaling of 2D drafting (mitcad#4901,
            // `drafting_annotation.rs`).
            CommandFamily {
                names: super::drafting_annotation::DraftingAnnotationCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_annotation::run(doc, parse(value, "command")?)
                },
            },
            // The font folders and font map of 2D drafting's shape fonts
            // (mitcad#4903, `drafting_fonts.rs`).
            CommandFamily {
                names: super::drafting_fonts::DraftingFontCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_fonts::run(doc, parse(value, "command")?)
                },
            },
            // Plotting of 2D drafting: a sheet's plot settings and plot
            // style tables (mitcad#4749, `drafting_plot.rs`).
            CommandFamily {
                names: super::drafting_plot::DraftingPlotCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_plot::run(doc, parse(value, "command")?)
                },
            },
            // A dimension style's own variables in 2D drafting
            // (mitcad#5031, `drafting_dim_styles.rs`).
            CommandFamily {
                names: super::drafting_dim_styles::DraftingDimStyleCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_dim_styles::run(doc, parse(value, "command")?)
                },
            },
            // A `.dwg` drawing's 2D content as a drawing (mitcad#4752,
            // `drafting_dwg.rs`).
            CommandFamily {
                names: super::drafting_dwg::DraftingDwgCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_dwg::run(doc, parse(value, "command")?)
                },
            },
            // Optional constraints of 2D drafting (mitcad#4753,
            // `drafting_constraints.rs`).
            CommandFamily {
                names: super::drafting_constraints::DraftingConstraintCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_constraints::run(doc, parse(value, "command")?)
                },
            },
            // Sketch interop of 2D drafting (mitcad#4754,
            // `drafting_sketch.rs`).
            CommandFamily {
                names: super::drafting_sketch::DraftingSketchCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_sketch::run(doc, parse(value, "command")?)
                },
            },
            // External references of 2D drafting (mitcad#4755,
            // `drafting_xref.rs`).
            CommandFamily {
                names: super::drafting_xref::DraftingXrefCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_xref::run(doc, parse(value, "command")?)
                },
            },
            // Purge, Audit and Overkill of 2D drafting (mitcad#4757,
            // `drafting_purge.rs`).
            CommandFamily {
                names: super::drafting_purge::DraftingPurgeCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_purge::run(doc, parse(value, "command")?)
                },
            },
            // A dynamic block reference's values of 2D drafting
            // (mitcad#5191, `drafting_dynamic.rs`).
            CommandFamily {
                names: super::drafting_dynamic::DraftingDynamicCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_dynamic::run(doc, parse(value, "command")?)
                },
            },
            // Regions of 2D drafting (mitcad#5218, `drafting_region.rs`).
            CommandFamily {
                names: super::drafting_region::DraftingRegionCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_region::run(doc, parse(value, "command")?)
                },
            },
            // Raster images and PDF underlays of 2D drafting (mitcad#5219,
            // `drafting_images.rs`).
            CommandFamily {
                names: super::drafting_images::DraftingImageCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_images::run(doc, parse(value, "command")?)
                },
            },
            // Edit Spline of 2D drafting (mitcad#5220,
            // `drafting_spline.rs`).
            CommandFamily {
                names: super::drafting_spline::DraftingSplineCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_spline::run(doc, parse(value, "command")?)
                },
            },
            // Edit Polyline of 2D drafting (mitcad#5221,
            // `drafting_pedit.rs`).
            CommandFamily {
                names: super::drafting_pedit::DraftingPeditCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_pedit::run(doc, parse(value, "command")?)
                },
            },
            // External references clipped, opened and edited in place in 2D
            // drafting (mitcad#5215, `drafting_xref_edit.rs`).
            CommandFamily {
                names: super::drafting_xref_edit::DraftingXrefEditCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_xref_edit::run(doc, parse(value, "command")?)
                },
            },
            // Named views of 2D drafting (mitcad#5226, `drafting_views.rs`).
            CommandFamily {
                names: super::drafting_views::DraftingViewsCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_views::run(doc, parse(value, "command")?)
                },
            },
            // The model space put on a sheet (mitcad#5584,
            // `drafting_viewports.rs`).
            CommandFamily {
                names: super::drafting_viewports::DraftingViewportCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::drafting_viewports::run(doc, parse(value, "command")?)
                },
            },
            // Display States (mitcad#5530, `display_states.rs`).
            CommandFamily {
                names: super::display_states::DisplayStateCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::display_states::run(doc, parse(value, "command")?)
                },
            },
            // Appearances that follow a feature's faces (mitcad#5754,
            // `feature_appearances.rs`).
            CommandFamily {
                names: super::feature_appearances::FeatureAppearanceCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::feature_appearances::run(doc, parse(value, "command")?)
                },
            },
            // Recognize Threads' conversion (mitcad#5749,
            // `thread_recognition.rs`).
            CommandFamily {
                names: super::thread_recognition::ThreadRecognitionCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::thread_recognition::run(doc, parse(value, "command")?)
                },
            },
            // The eye of an occurrence's Origin folder (mitcad#6001,
            // `occurrence_origins.rs`).
            CommandFamily {
                names: super::occurrence_origins::OccurrenceOriginCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::occurrence_origins::run(doc, parse(value, "command")?)
                },
            },
            // Design Instructions for AI assistants (mitcad#5776,
            // `design_instructions.rs`).
            CommandFamily {
                names: super::design_instructions::DesignInstructionsCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::design_instructions::run(doc, parse(value, "command")?)
                },
            },
            // Insert Sheet Parts (mitcad#5795, `sheet_parts.rs`).
            CommandFamily {
                names: super::sheet_parts::SheetPartsCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::sheet_parts::run(doc, parse(value, "command")?)
                },
            },
            // The design's file name, the computed File name (mitcad#6006,
            // `file_names.rs`).
            CommandFamily {
                names: super::file_names::FileNameCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::file_names::run(doc, parse(value, "command")?)
                },
            },
            // Leaders and offsets between a sheet's views (mitcad#5816,
            // `view_links.rs`).
            CommandFamily {
                names: super::view_links::DrawingLinkCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::view_links::run(doc, parse(value, "command")?)
                },
            },
            // Mass property overrides (mitcad#5822, `mass_overrides.rs`).
            CommandFamily {
                names: super::mass_overrides::MassOverrideCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::mass_overrides::run(doc, parse(value, "command")?)
                },
            },
            // Asking before keeping a change that moves components off
            // assembly constraints (mitcad#5818, `constraint_questions.rs`).
            CommandFamily {
                names: super::constraint_questions::ConstraintQuestionCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::constraint_questions::run(doc, parse(value, "command")?)
                },
            },
            // My Part Numbers, the user's own list (mitcad#6168,
            // `part_numbers.rs`).
            CommandFamily {
                names: super::part_numbers::PartNumberCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::part_numbers::run(doc, parse(value, "command")?)
                },
            },
            // Flow studies' parameters, kept results and ranges (mitcad#6123,
            // `simulation_kept.rs`).
            CommandFamily {
                names: super::simulation_kept::SimulationKeptCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::simulation_kept::run(doc, parse(value, "command")?)
                },
            },
            // Loudspeaker studies' box and crossover (mitcad#7998,
            // `simulation_loudspeaker.rs`).
            CommandFamily {
                names: super::simulation_loudspeaker::LoudspeakerCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::simulation_loudspeaker::run(doc, parse(value, "command")?)
                },
            },
            // A study meshed without solving it (mitcad#6149,
            // `simulation_mesh.rs`).
            CommandFamily {
                names: super::simulation_mesh::SimulationMeshCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::simulation_mesh::run(doc, parse(value, "command")?)
                },
            },
            // The Symbol Library (mitcad#6225, `symbols.rs`).
            CommandFamily {
                names: super::symbols::SymbolCommand::NAMES,
                prefix: Some("symbol."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::symbols::run(doc, parse(value, "command")?)
                },
            },
            // Print Appearance (mitcad#6169, `print_appearances.rs`).
            CommandFamily {
                names: super::print_appearances::PrintAppearanceCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::print_appearances::run(doc, parse(value, "command")?)
                },
            },
            // Sheet rules kept in libraries (mitcad#6984,
            // `sheet_rules_library.rs`): a namespace of their own.
            CommandFamily {
                names: super::sheet_rules_library::SheetRulesLibraryCommand::NAMES,
                prefix: Some("sheet_rules_library."),
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::sheet_rules_library::run(
                        doc,
                        parse(value, "sheet rules library command")?,
                    )
                },
            },
            // A wing's sections (mitcad#7196, `wings.rs`).
            CommandFamily {
                names: super::wings::WingCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::wings::run(doc, parse(value, "command")?)
                },
            },
            // Flow data of components (mitcad#7193, `flow_data.rs`).
            CommandFamily {
                names: super::flow_data::FlowDataCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::flow_data::run(doc, parse(value, "command")?)
                },
            },
            // Export on Save (mitcad#7241, `export_on_save.rs`).
            CommandFamily {
                names: super::export_on_save::ExportOnSaveCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::export_on_save::run(doc, parse(value, "command")?)
                },
            },
            // Accepted overlaps (mitcad#7242, `accepted_overlaps.rs`).
            CommandFamily {
                names: super::accepted_overlaps::AcceptedOverlapCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::accepted_overlaps::run(doc, parse(value, "command")?)
                },
            },
            // Assembly instructions made of an exploded view (mitcad#7285,
            // `assembly_instructions.rs`).
            CommandFamily {
                names: super::assembly_instructions::InstructionsCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::assembly_instructions::run(doc, parse(value, "command")?)
                },
            },
            // Convert Solids to Sheet Parts (`plates.rs`).
            CommandFamily {
                names: super::plates::PlatesCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::plates::run(doc, parse(value, "command")?)
                },
            },
            // Saw plans (`cut_sheets/saw.rs`).
            CommandFamily {
                names: super::cut_sheets::saw::SawCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::cut_sheets::saw::run(doc, parse(value, "command")?)
                },
            },
            // Several parameters set with one rebuild (mitcad#7909,
            // `parameters_together.rs`).
            CommandFamily {
                names: super::parameters_together::TogetherCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::parameters_together::run(doc, parse(value, "command")?)
                },
            },
            // Several things deleted at once (mitcad#7845, `delete_set.rs`).
            CommandFamily {
                names: super::delete_set::DeleteSetCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::delete_set::run(doc, parse(value, "command")?)
                },
            },
            // Loudspeaker drivers' data of components (mitcad#7998,
            // `driver_data.rs`).
            CommandFamily {
                names: super::driver_data::DriverDataCommand::NAMES,
                prefix: None,
                run: |doc: &mut Self, value: Value| -> Result<Value, ApiError> {
                    super::driver_data::run(doc, parse(value, "command")?)
                },
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde::Deserialize;
    use serde_json::{Value, json};

    use super::DispatchOps;
    use crate::{Command, DocumentApi};
    use mitcad_model::Document;
    use mitcad_model::testing::MockKernel;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Inner {
        name: String,
    }

    named_enum! {
        /// Every kind of variant the macro takes.
        #[derive(Debug, Deserialize)]
        #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
        enum Example {
            /// A unit variant, with a name its own would not give.
            "first.one" => First,
            // A struct variant whose fields have attributes of their own.
            "second" => Second {
                value: f64,
                #[serde(default)]
                flag: bool,
            },
            "third_one" => Third(Inner),
        }
    }

    fn example(value: Value) -> Result<Example, String> {
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    #[test]
    fn named_enum_variants_take_their_names() {
        assert!(matches!(
            example(json!({"cmd": "first.one"})),
            Ok(Example::First)
        ));
        match example(json!({"cmd": "second", "value": 2.5})) {
            Ok(Example::Second { value, flag }) => assert_eq!((value, flag), (2.5, false)),
            other => panic!("{other:?}"),
        }
        match example(json!({"cmd": "third_one", "name": "x"})) {
            Ok(Example::Third(inner)) => assert_eq!(inner.name, "x"),
            other => panic!("{other:?}"),
        }
        // The fields' attributes are kept.
        let error = example(json!({"cmd": "second", "value": 1, "other": 0})).unwrap_err();
        assert!(error.contains("unknown field `other`"), "{error}");
        // The variants' own names (and `rename_all`'s) are not names on the
        // wire, and an unknown name's error lists the names in order.
        for name in ["First", "first", "third"] {
            let error = example(json!({"cmd": name})).unwrap_err();
            assert!(
                error.contains(&format!(
                    "unknown variant `{name}`, expected one of `first.one`, `second`, `third_one`"
                )),
                "{error}"
            );
        }
    }

    /// Every command of every family's enum reaches the family's method,
    /// each of the document's own (`Command`) reaches
    /// `run_document_command`, and no name is in two lists.
    #[test]
    fn every_command_reaches_its_family() {
        let families = Document::<MockKernel>::command_families();
        let family_of = |cmd: &str| families.iter().position(|family| family.runs(cmd));
        let mut all: Vec<&str> = Command::NAMES.to_vec();
        for (index, family) in families.iter().enumerate() {
            assert!(!family.names.is_empty(), "family {index} has no commands");
            for &name in family.names {
                assert_eq!(family_of(name), Some(index), "{name}");
                if let Some(prefix) = family.prefix {
                    assert!(name.starts_with(prefix), "{name} is not {prefix}…");
                }
            }
            all.extend(family.names);
        }
        for &name in Command::NAMES {
            assert_eq!(family_of(name), None, "{name} is taken by a family");
        }
        let unique: BTreeSet<&str> = all.iter().copied().collect();
        assert_eq!(unique.len(), all.len(), "a command name in two lists");
        // Unknown names: the sketch's own error, else the document's.
        assert_eq!(family_of("sketch.no_such_command"), Some(1));
        assert_eq!(family_of("no_such_command"), None);
        // 3D sketches' own (mitcad#1522): not the planar sketch's.
        assert_eq!(family_of("sketch3d.no_such_command"), Some(27));
        assert_eq!(family_of("sketch3d.add_line"), Some(27));
        assert_eq!(family_of("sketch.add_line"), Some(1));
    }

    /// Every family's command, sent through `Document::command`, is read by
    /// its own enum: with a field no command has, each is refused for that
    /// field (or, `link_gears`, for its missing gear), never as an unknown
    /// command, and nothing runs.
    #[test]
    fn every_family_command_is_read_by_its_own_enum() {
        let mut doc = Document::new(MockKernel::default());
        for family in Document::<MockKernel>::command_families() {
            for &name in family.names {
                let command = json!({"cmd": name, "no_such_field": 0});
                let error = doc
                    .command(&command.to_string())
                    .expect_err(name)
                    .to_string();
                assert!(!error.contains("unknown variant"), "{name}: {error}");
                assert!(
                    error.contains("no_such_field") || error == "link_gears needs a gear",
                    "{name}: {error}"
                );
            }
        }
        // An unknown command is refused with all of the document's commands,
        // in their order (the enum's own list, so that a new command needs
        // no change here); an unknown sketch command with the sketch's.
        let error = doc.command(r#"{"cmd": "fly"}"#).unwrap_err().to_string();
        assert_eq!(Command::NAMES.first(), Some(&"begin_command"));
        assert_eq!(
            error,
            format!(
                "invalid command: unknown variant `fly`, expected one of `{}`",
                Command::NAMES.join("`, `")
            )
        );
        assert_eq!(Command::NAMES[0], "begin_command");
        let error = doc
            .command(r#"{"cmd": "sketch.fly"}"#)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "invalid sketch command: unknown variant `sketch.fly`, expected one of \
                 `sketch.create`, "
            ),
            "{error}"
        );
        let error = doc
            .command(r#"{"cmd": "sketch3d.fly"}"#)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "invalid 3D sketch command: unknown variant `sketch3d.fly`, expected one of \
                 `sketch3d.create`, "
            ),
            "{error}"
        );
    }
}
