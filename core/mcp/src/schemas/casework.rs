// SPDX-License-Identifier: MIT
//! The JSON Schema of `add_casework` (mitcad#2604): a cabinet, a box or a
//! drawer of wooden panels joined by Wood Joints, the command of
//! `core/model-api/src/casework.rs`, written from its fields as [`super`]
//! writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

use super::{choice, flag, text, value_input};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["add_casework", "add_shop_drawings"];

/// A whole count.
fn count(description: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": description})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "add_casework" => json!({
            "description": "Makes a cabinet, a box or a drawer of wooden panels in one undo step (Casework Cabinet, Box or Drawer): each panel a Box feature and a body named after the part (Left Side, Shelf 1, Back, Lid, Drawer Front, ...), joined by wood_joint features (dados, rabbets, box joints, dovetails) that grow each panel into the other part and cut the other part. Its sizes are parameters of its own in a parameter group (Cabinet1_Width, Cabinet1_Thickness, ...), which the panels and joints use: set_parameter of one updates every panel and joint. The width runs along x, the depth along y (the front at y = 0), the height along z from z = 0. Nothing stays when it is refused (in words: a size too small for the panels, a field the type does not use). Result: type, component, occurrence, name, group, parameters (field: parameter name), panels [{name, feature, body}], joints [{feature, kind, panel, into}], pins (a cabinet's shelf-pin pattern), slides (a drawer's slide planes), features. model_reference {\"section\": \"Casework\"}.",
            "properties": {
                "type": choice(&["cabinet", "box", "drawer"], "cabinet: sides, top, bottom, shelves, a back and doors; box: four sides on a bottom, with a lid; drawer: a box without a lid, with a front over it and room for its slides"),
                "width": value_input("Outside, along x"),
                "depth": value_input("Outside, along y, front to back"),
                "height": value_input("Outside, along z"),
                "thickness": value_input("The panels' (default 18 mm a cabinet's, 10 mm a box's, 12 mm a drawer's)"),
                "joint_depth": value_input("The dados', rabbets' and grooves' depth (default a third of the thickness)"),
                "name": text("Its component's name (default Cabinet, Box or Drawer, made free)"),
                "component": flag(true, "In a component of its own; false: in the active component"),
                "material": text("Every panel's material, as set_body_material takes it (wood_birch, plywood_birch, mdf_raw, ...)"),
                "shelves": count("cabinet: how many shelves, spaced evenly between the bottom and the top (default 2, at most 50)"),
                "shelf_joint": choice(&["dado", "pins"], "cabinet: dado (fixed shelves, each end in a dado; default) or pins (loose shelves on pins in System 32 rows of 5 mm holes in the sides)"),
                "back": choice(&["rabbet", "none"], "cabinet: a back between the sides in rabbets (default) or none"),
                "back_thickness": value_input("cabinet: the back's thickness (default 6 mm)"),
                "doors": count("cabinet: 0 (default), 1 or 2 doors over the front"),
                "door_gap": value_input("cabinet with doors or drawers: the gap round each door or drawer front (default 2 mm)"),
                "drawers": count("cabinet: drawers stacked in the opening instead of shelves and doors (default 0, at most 20): each a drawer box between the sides less slide_clearance on each side, with a face over the front"),
                "corner": choice(&["box_joint", "dovetail_through", "dovetail_half_blind", "rabbet", "butt"], "box or drawer: how the front and the back meet the sides (default box_joint)"),
                "bottom": choice(&["groove", "rabbet"], "box or drawer: the bottom in a groove round the inside (default) or in a rabbet round the bottom edge"),
                "bottom_thickness": value_input("box or drawer: the bottom's thickness (default 6 mm)"),
                "bottom_offset": value_input("box or drawer with the bottom in a groove: the groove's distance above the bottom edge (default half the thickness)"),
                "lid": choice(&["none", "lift_off", "hinged", "sliding"], "box: none (default), lift_off or hinged (a panel on top), sliding (in grooves of the sides and the back, sliding out over the lower front)"),
                "lid_thickness": value_input("box with a lid: its thickness (default 6 mm sliding, else the panels' thickness)"),
                "lid_offset": value_input("box with a sliding lid: its groove's distance below the top edge (default half the thickness)"),
                "front_thickness": value_input("drawer: the front's thickness (default the panels' thickness)"),
                "front_overlay": value_input("drawer: how far the front reaches past the box on each side, at the top and the bottom (default 10 mm)"),
                "slide_clearance": value_input("drawer, or cabinet with drawers: the room for a slide on each side (default 12.7 mm); a drawer's slides' outer faces are construction planes"),
                "hinges": {"type": "object", "description": "cabinet with doors: a library's hinge placed by its first mount frame on each door's back (insert_component's library: id, url, rev, component, config), two to four per door by its height", "properties": {"id": {"type": "string"}, "url": {"type": "string"}, "rev": {"type": "string"}, "component": {"type": "string"}, "config": {"type": "string"}}, "required": ["id", "component"]},
                "slides": {"type": "object", "description": "drawer, or cabinet with drawers: a library's drawer slide placed by its first mount frame on each side of each drawer, at the front and halfway up the drawer (insert_component's library)", "properties": {"id": {"type": "string"}, "url": {"type": "string"}, "rev": {"type": "string"}, "component": {"type": "string"}, "config": {"type": "string"}}, "required": ["id", "component"]}
            },
            "required": ["type", "width", "depth", "height"],
            "examples": [
                {"cmd": "add_casework", "type": "cabinet", "width": 800, "depth": 300, "height": 1200, "shelves": 3, "material": "plywood_birch"},
                {"cmd": "add_casework", "type": "box", "width": 200, "depth": 120, "height": 80, "lid": "sliding"},
                {"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450, "height": 150, "corner": "dovetail_half_blind"}
            ]
        }),
        "add_shop_drawings" => json!({
            "description": "Makes shop drawings of the wooden parts in one undo step (Shop Drawings Drawing1): a drawing with a sheet per part, named after it, with a base view looking at its largest face, the views right of it and above it (the dados, grooves and tongues on its edges), the drawing's automatic dimensions, and notes: its size (a Build panel's as cut, from the cut list), material, grain, edge banding and size before banding, and the joints it is in. The parts: the bodies given, else every Build panel and every body a Wood Joint joins (a casework's panels too). Refused in words without parts. Result: drawing, name, sheets [{sheet, body, name, views, notes}]. model_reference {\"section\": \"Shop drawings of the wooden parts\"}.",
            "properties": {
                "bodies": {"type": "array", "items": {"type": "string"}, "description": "The parts' body uids; left out: every panel and every body a wood joint joins"},
                "name": text("The drawing's name; default the next free Drawing<n>")
            },
            "examples": [
                {"cmd": "add_shop_drawings"},
                {"cmd": "add_shop_drawings", "bodies": ["F2.b0", "F5.b0"], "name": "Bookshelf"}
            ]
        }),
        _ => return None,
    };
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_here_has_its_spec() {
        for name in COMMANDS {
            assert!(spec(name).is_some(), "{name}");
        }
    }
}
