// SPDX-License-Identifier: MIT
//! Assemblies: components, joints, motion, libraries, materials and properties, and
//! what the BUILD tab places: a part of the api (`parts.rs`).

use crate::dispatch::CommandFamily;
use crate::*;

/// The queries answered here.
macro_rules! assembly_queries {
    () => {
        Query::BuildPreview { .. }
            | Query::BuildParts { .. }
            | Query::BuildJunctions { .. }
            | Query::BuildCutList { .. }
            | Query::BuildEndMeets { .. }
            | Query::BuildHost { .. }
            | Query::GearValues { .. }
            | Query::GearLink { .. }
            | Query::MountFrames { .. }
            | Query::MountPreview { .. }
            | Query::PulleyValues { .. }
            | Query::BearingValues { .. }
            | Query::BearingSizes { .. }
            | Query::SeatFrame { .. }
            | Query::PlaceFrame { .. }
            | Query::GearPair { .. }
            | Query::BeltDrive { .. }
            | Query::BeltCheck { .. }
            | Query::BuildEndCaps { .. }
            | Query::BuildPipingChoices { .. }
            | Query::BuildPipingEnds { .. }
            | Query::BuildPipingCells { .. }
            | Query::BuildPipingPart { .. }
            | Query::BuildClashes { .. }
            | Query::GearDriveValues { .. }
            | Query::GearDrive { .. }
            | Query::BuildMountPreview { .. }
            | Query::BuildMountHoles { .. }
            | Query::BuildMounts { .. }
            | Query::BuildMountShaftPreview { .. }
            | Query::BuildFramePlates { .. }
            | Query::BuildFrameWelds { .. }
            | Query::CopeTemplate { .. }
            | Query::BuildTrims { .. }
    };
}
pub(crate) use assembly_queries;

pub(super) fn answer<K: Kernel>(doc: &Document<K>, query: Query) -> Result<Value, ApiError> {
    Ok(match query {
        // The BUILD tab (mitcad#375).
        Query::BuildPreview(fields) => doc.build_preview_json(fields)?,
        Query::BuildParts => doc.build_parts_json(),
        Query::BuildJunctions(query) => doc.build_junctions_json(&query)?,
        Query::BuildCutList(query) => doc.build_cut_list_json(&query)?,
        Query::BuildEndMeets(query) => doc.build_end_meets_json(&query)?,
        Query::BuildHost => doc.host_json(),
        // Gears (mitcad#472).
        Query::GearValues(query) => doc.gear_values_json(&query)?,
        Query::GearLink(query) => doc.gear_link_json(&query),
        // Mount frames (mitcad#525).
        Query::MountFrames(query) => doc.mount_frames_json(&query)?,
        Query::MountPreview(query) => doc.mount_preview_json(*query)?,
        // Pulleys (mitcad#562).
        Query::PulleyValues(query) => doc.pulley_values_json(&query)?,
        // Printable bearings (mitcad#577).
        Query::BearingValues(query) => doc.bearing_values_json(&query)?,
        Query::BearingSizes(query) => doc.bearing_sizes_json(&query)?,
        // Seats on shafts (mitcad#578).
        Query::SeatFrame(query) => doc.seat_frame_json(&query)?,
        // Placement by picked geometry, Gear Pair and Belt Drive (mitcad#656).
        Query::PlaceFrame(query) => doc.place_frame_json(&query)?,
        Query::GearPair(query) => doc.gear_pair_json(&query)?,
        Query::BeltDrive(query) => doc.belt_drive_json(&query)?,
        Query::BeltCheck(query) => doc.belt_check_json(&query)?,
        // End caps (mitcad#2243).
        Query::BuildEndCaps(query) => doc.build_end_caps_json(&query)?,
        // Piping (mitcad#7161).
        Query::BuildPipingChoices(query) => doc.piping_choices_json(*query)?,
        Query::BuildPipingEnds => doc.piping_ends_json(),
        Query::BuildPipingCells => doc.piping_cells_json(),
        Query::BuildPipingPart { occurrence } => doc.piping_part_json(&occurrence)?,
        // Fasteners that touch (mitcad#6316).
        Query::BuildClashes(query) => doc.build_clashes_json(&query)?,
        // Gear Drive (mitcad#2608).
        Query::GearDriveValues(query) => gear_drives::values_query(&query),
        Query::GearDrive(query) => gear_drives::drive_query(doc, &query)?,
        // Mount Component (mitcad#4345).
        Query::BuildMountPreview(input) => build::mount_preview_json(doc, &input)?,
        Query::BuildMountHoles(query) => build::mount_holes_json(doc, &query)?,
        Query::BuildMounts => build::mounts_json(doc),
        // A shaft mounted into a hole (mitcad#4605).
        Query::BuildMountShaftPreview(input) => build::mount_shaft_preview_json(doc, &input)?,
        // Steel frames' plates, welds and coped ends (mitcad#7286).
        Query::BuildFramePlates(query) => frame_plates::plates_json(doc, &query)?,
        Query::BuildFrameWelds(query) => frame_plates::welds_json(doc, &query)?,
        Query::CopeTemplate(query) => frame_plates::template_json(doc, &query)?,
        // Ends trimmed to a face (mitcad#8196).
        Query::BuildTrims(query) => build_trims::trims_json(doc, &query)?,
        _ => return Err(super::no_arm("assembly")),
    })
}

/// The families of commands run here; a new one is one row.
pub(super) fn families<K: Kernel>() -> Vec<CommandFamily<K>> {
    vec![
        // Gears: the motion link of a mesh (mitcad#472, `gears.rs`),
        // run as the `add_motion_link` worked out from the gears. It has
        // no enum: `link_gears_json` reads its fields.
        CommandFamily {
            names: &["link_gears"],
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                let link = doc.link_gears_json(&value)?;
                doc.run_joint_command(parse(link, "command")?)
            },
        },
        // Components and occurrences (F6, `components.rs`).
        CommandFamily {
            names: crate::components::ComponentCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_component_command(parse(value, "command")?)
            },
        },
        // Joints between occurrences (mitcad#55, `joints.rs`).
        CommandFamily {
            names: crate::joints::JointCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_joint_command(parse(value, "command")?)
            },
        },
        // Configuration tables and library parts (mitcad#64,
        // `libraries.rs`).
        CommandFamily {
            names: crate::libraries::LibraryCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_library_command(parse(value, "command")?)
            },
        },
        // Move Features into a Component (mitcad#171, `move_features.rs`).
        CommandFamily {
            names: crate::move_features::MoveCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_move_command(parse(value, "command")?)
            },
        },
        // Design policy (mitcad#220, `policy.rs`).
        CommandFamily {
            names: crate::policy::PolicyCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_policy_command(parse(value, "command")?)
            },
        },
        // The BUILD tab (mitcad#375, `build.rs`). Its commands, Gear
        // Drive and Casework among them (below), ground what they place
        // by their own rule, not Ground first component (mitcad#6108).
        CommandFamily {
            names: crate::build::BuildCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                let command: crate::build::BuildCommand = parse(value, "command")?;
                doc.with_own_grounding(|doc| doc.run_build_command(command))
            },
        },
        // Motion studies and contact sets (mitcad#454, `motion.rs`).
        CommandFamily {
            names: crate::motion::MotionCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_motion_command(parse(value, "command")?)
            },
        },
        // Typed property sets (mitcad#496, `properties.rs`).
        CommandFamily {
            names: crate::properties::PropertyCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_property_command(parse(value, "command")?)
            },
        },
        // Materials and components' default materials (mitcad#640,
        // `materials.rs`).
        CommandFamily {
            names: crate::materials::MaterialCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_material_command(parse(value, "command")?)
            },
        },
        // Gear pairs and belt drives on two placements (mitcad#656,
        // `drives.rs`).
        CommandFamily {
            names: crate::drives::DriveCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_drive_command(parse(value, "command")?)
            },
        },
        // A configuration table's rows as CSV (mitcad#1044,
        // `configuration_rows_csv.rs`).
        CommandFamily {
            names: crate::configuration_rows_csv::RowsCsvCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_rows_csv_command(parse(value, "command")?)
            },
        },
        // Comments pinned to the model for an AI agent (mitcad#1119,
        // `comments.rs`).
        CommandFamily {
            names: crate::comments::CommentCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_comment_command(parse(value, "command")?)
            },
        },
        // Flex items (mitcad#1713, `flex.rs`): a namespace of their own,
        // so that the error of an unknown `flex.` command lists theirs.
        CommandFamily {
            names: crate::flex::FlexCommand::NAMES,
            prefix: Some("flex."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::flex::run_flex_command(doc, parse(value, "flex command")?)
            },
        },
        // The gravity tool (mitcad#1713, Part B, `gravity.rs`): a
        // namespace of its own, as Flex's.
        CommandFamily {
            names: crate::gravity::GravityCommand::NAMES,
            prefix: Some("gravity."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::gravity::run_gravity_command(doc, parse(value, "gravity command")?)
            },
        },
        // Convert to Features (mitcad#1815, `convert_derived.rs`).
        CommandFamily {
            names: crate::convert_derived::ConvertCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_convert_command(parse(value, "command")?)
            },
        },
        // Gear Drive: placed drives of gears with their joints and
        // motion links (mitcad#2608, `gear_drives.rs`).
        CommandFamily {
            names: crate::gear_drives::GearDriveCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                let command: crate::gear_drives::GearDriveCommand = parse(value, "command")?;
                doc.with_own_grounding(|doc| crate::gear_drives::run(doc, command))
            },
        },
        // Circuit boards linked from their .kicad_pcb files
        // (mitcad#2648, `boards.rs`).
        CommandFamily {
            names: crate::boards::BoardCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::boards::run(doc, parse(value, "command")?)
            },
        },
        // Purchased items of a design (mitcad#2913,
        // `purchased_items.rs`).
        CommandFamily {
            names: crate::purchased_items::PurchasedItemCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::purchased_items::run(doc, parse(value, "command")?)
            },
        },
        // Casework: a cabinet, a box or a drawer of panels joined by
        // Wood Joints (mitcad#2604, `casework.rs`).
        CommandFamily {
            names: crate::casework::CaseworkCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                let command: crate::casework::CaseworkCommand = parse(value, "command")?;
                doc.with_own_grounding(|doc| crate::casework::run(doc, command))
            },
        },
        // A Reference Faces' or Reference Edges' link to its sources
        // (mitcad#3200, `reference_links.rs`).
        CommandFamily {
            names: crate::reference_links::ReferenceLinkCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::reference_links::run(doc, parse(value, "command")?)
            },
        },
        // Property forms (mitcad#3247, `property_forms.rs`).
        CommandFamily {
            names: crate::property_forms::PropertyFormCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::property_forms::run(doc, parse(value, "command")?)
            },
        },
        // Save as Single Body (mitcad#3421, `single_body.rs`).
        CommandFamily {
            names: crate::single_body::SingleBodyCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::single_body::run(doc, parse(value, "command")?)
            },
        },
        // An assembly's datums and patterns of components (mitcad#3657,
        // `assembly_policy.rs`).
        CommandFamily {
            names: crate::assembly_policy::AssemblyPolicyCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::assembly_policy::run(doc, parse(value, "command")?)
            },
        },
        // Assembly Pose (mitcad#3494, `assembly_poses.rs`).
        CommandFamily {
            names: crate::assembly_poses::AssemblyPoseCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::assembly_poses::run(doc, parse(value, "command")?)
            },
        },
        // Positions of an assembly (mitcad#3395,
        // `assembly_positions.rs`).
        CommandFamily {
            names: crate::assembly_positions::PositionCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::assembly_positions::run(doc, parse(value, "command")?)
            },
        },
        // The texture sets fetched for library appearances
        // (mitcad#4092, `library_textures.rs`).
        CommandFamily {
            names: crate::library_textures::LibraryTextureCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::library_textures::run(doc, parse(value, "command")?)
            },
        },
        // A project's design policy in an open design (mitcad#4973,
        // `project_policy.rs`).
        CommandFamily {
            names: crate::project_policy::ProjectPolicyCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::project_policy::run(doc, parse(value, "command")?)
            },
        },
        // The window's movement level of components (mitcad#5279,
        // `movement_levels.rs`).
        CommandFamily {
            names: crate::movement_levels::MovementLevelCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::movement_levels::run(doc, parse(value, "command")?)
            },
        },
        // Display States (mitcad#5530, `display_states.rs`).
        CommandFamily {
            names: crate::display_states::DisplayStateCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::display_states::run(doc, parse(value, "command")?)
            },
        },
        // The eye of an occurrence's Origin folder (mitcad#6001,
        // `occurrence_origins.rs`).
        CommandFamily {
            names: crate::occurrence_origins::OccurrenceOriginCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::occurrence_origins::run(doc, parse(value, "command")?)
            },
        },
        // Mass property overrides (mitcad#5822, `mass_overrides.rs`).
        CommandFamily {
            names: crate::mass_overrides::MassOverrideCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::mass_overrides::run(doc, parse(value, "command")?)
            },
        },
        // My Part Numbers, the user's own list (mitcad#6168,
        // `part_numbers.rs`).
        CommandFamily {
            names: crate::part_numbers::PartNumberCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::part_numbers::run(doc, parse(value, "command")?)
            },
        },
        // Accepted overlaps (mitcad#7242, `accepted_overlaps.rs`).
        CommandFamily {
            names: crate::accepted_overlaps::AcceptedOverlapCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::accepted_overlaps::run(doc, parse(value, "command")?)
            },
        },
    ]
}
