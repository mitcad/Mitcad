// SPDX-License-Identifier: MIT
//! The world of the warning about instructions for AI assistants in a
//! project of MitCad Cloud (mitcad#5776, mitcad#6100; `cloud test-server
//! --scenario instructions`, tools/ui-agent-content-cloud-test.sh).

use mitcad_model::file::empty_design;
use serde_json::{Value, json};

use super::World;

/// An empty design file with the design's own instructions (none: "").
fn design_with(instructions: &str) -> String {
    let design = empty_design();
    if instructions.is_empty() {
        return design;
    }
    let mut design: Value = serde_json::from_str(&design).expect("an empty design is JSON");
    design["design_instructions"] = json!(instructions);
    design.to_string()
}

/// The seeded world (`seeded`) with three more projects by Ben Example in
/// the organization's folder "Drivetrain", which Ada edits:
///
/// - "Machine guards" with the project's instructions "Use the shop's hole
///   table.", `bracket.mitcad` ("Keep the four mounting holes.") and
///   `cover.mitcad` ("Keep the cover 2 mm thick."): a link opens one of its
///   designs;
/// - "Welding jigs" with the project's instructions "Weld from the
///   outside.", `base.mitcad` ("Keep the base square.") and `arm.mitcad`
///   (none): opened as a whole project;
/// - "Own plates" with `plate.mitcad` ("Keep the plate flat.") and no
///   project's instructions: a text the test writes on this computer first.
///
/// "Gearbox" has no instructions.
pub fn seeded_instructions() -> World {
    let mut world = super::seeded();
    let ben = world.accounts[1].id.clone();
    let folder = world
        .resources
        .values()
        .find(|r| r.kind == "folder" && r.name == "Drivetrain")
        .map(|r| r.id.clone())
        .expect("seeded");
    let projects = [
        (
            "Machine guards",
            "Use the shop's hole table.",
            &[
                ("bracket.mitcad", "Keep the four mounting holes."),
                ("cover.mitcad", "Keep the cover 2 mm thick."),
            ][..],
        ),
        (
            "Welding jigs",
            "Weld from the outside.",
            &[("base.mitcad", "Keep the base square."), ("arm.mitcad", "")][..],
        ),
        (
            "Own plates",
            "",
            &[("plate.mitcad", "Keep the plate flat.")][..],
        ),
    ];
    for (name, instructions, designs) in projects {
        let project = world.add_resource(&folder, "project", name);
        let mut marker = json!({"format": "mitcad-project", "version": 1});
        if !instructions.is_empty() {
            marker["instructions"] = json!(instructions);
        }
        let marker_file = world.add_resource(&project, "file", ".mitcad/project.json");
        world.put_version(&marker_file, &ben, marker.to_string().as_bytes(), &[]);
        for (file, instructions) in designs {
            let id = world.add_resource(&project, "file", file);
            world.put_version(&id, &ben, design_with(instructions).as_bytes(), &[]);
        }
    }
    world.log.clear();
    world
}
