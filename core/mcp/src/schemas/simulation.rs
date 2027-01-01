// SPDX-License-Identifier: MIT
//! The JSON Schemas of the simulation studies' commands (mitcad#1335,
//! mitcad#2630): `add_simulation_study`, `edit_simulation_study`,
//! `delete_simulation_study`, `solve_simulation_study`,
//! `find_simulation_contacts` (mitcad#3283), `find_simulation_bolts`
//! (mitcad#3355) and `make_simulation_topology_body` (mitcad#3281) of
//! `core/model-api/src/simulation.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use mitcad_appinfo::unfinished;
use serde_json::{Map, Value, json};

use super::{ids, number, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_simulation_study",
    "edit_simulation_study",
    "delete_simulation_study",
    "copy_simulation_study",
    "solve_simulation_study",
    "find_simulation_contacts",
    "find_simulation_bolts",
    "make_simulation_topology_body",
    "use_simulation_infill",
    "use_simulation_cooling",
];

fn point(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": description})
}

fn axis() -> Value {
    json!({
        "type": "object",
        "description": "An axis: a point on it and its direction (mm)",
        "properties": {"origin": point("A point on the axis"), "direction": point("Its direction")},
        "required": ["origin", "direction"],
        "additionalProperties": false
    })
}

/// The faces, edges and vertices a support or load acts on, by their
/// topological names.
fn entities(properties: &mut Map<String, Value>) {
    properties.insert(
        "faces".to_owned(),
        ids("Faces by their topological names (F1:top)"),
    );
    properties.insert(
        "edges".to_owned(),
        ids("Edges by their topological names (E{F1:top|F1:side0})"),
    );
    properties.insert(
        "vertices".to_owned(),
        ids("Vertices by their topological names (V{F1:side0|F1:side1|F1:top})"),
    );
}

/// The geometry an axis follows.
fn axis_reference() -> Value {
    json!({
        "type": "object",
        "description": "A pin's, moment's, bearing load's or rotation's axis taken from the design's geometry, so that it follows when the design changes; axis then only keeps the numbers of the pick. Give it whenever there is such geometry",
        "properties": {
            "reference": {"description": "A round face (its axis), an axis, a straight or a circular edge, in a feature's form: {\"body\": \"F1.b0\", \"face\": \"F1:side0\"}, {\"body\": \"F1.b0\", \"edge\": \"E{F1:top|F1:side0}\"}, \"z\", \"F5\""},
            "occurrence": text("The occurrence path the reference is in (O1/O4), when its component is placed more than once")
        },
        "required": ["reference"],
        "additionalProperties": false
    })
}

/// A pressure's liquid (mitcad#6151).
fn liquid() -> Value {
    json!({
        "type": "object",
        "description": "pressure: a liquid standing against the faces: the pressure grows with the depth below its surface along gravity (the study's first gravity load, else standard gravity along -Z), none above it; the load's pressure is that of the gas on it and acts on the whole faces. Its surface is given by surface or by height",
        "properties": {
            "density": {"type": "number", "default": 1.0, "description": "g/cm³; water by default"},
            "surface": {"description": "A flat face or a plane its surface lies in, square to gravity: {\"body\": \"F1.b0\", \"face\": \"F1:top\"}, a construction plane \"F5\" or \"xy\""},
            "occurrence": text("The occurrence path surface is in; needed when its component is placed more than once"),
            "height": number("Or its height above the design's origin, against gravity (mm)")
        },
        "additionalProperties": false
    })
}

/// A load's area (mitcad#6151).
fn area() -> Value {
    json!({
        "type": "object",
        "description": "force, pressure: the part of the faces the load acts on: profiles of a sketch that lies on them. faces may then be left out: they are those the profiles lie on. A total force is spread over the area; the mesh is finer there unless the study gives the faces a size. In place of sketch and regions an outline: what a load keeps when its sketch went with its component's features",
        "properties": {
            "sketch": text("The sketch's uid (F3)"),
            "regions": ids("The profiles' region keys, as the sketch's regions list them"),
            "outline": {
                "type": "object",
                "description": "In place of a sketch: closed curves on a plane, in the coordinates of the component occurrence places (the design's without one)",
                "properties": {
                    "origin": point("The plane's origin (mm)"),
                    "x_axis": point("The curves' x axis"),
                    "y_axis": point("The curves' y axis"),
                    "loops": {"type": "array", "minItems": 1, "description": "The closed boundaries, holes among them, each its curves in order as a sketch profile's segments: line (start, end), arc (center, radius, start_angle, end_angle), circle (center, radius), ellipse, ellipse_arc, b_spline; angles in radians", "items": {"type": "array", "minItems": 1, "items": {"type": "object"}}}
                },
                "required": ["origin", "x_axis", "y_axis", "loops"], "additionalProperties": false
            },
            "occurrence": text("The occurrence path of the sketch; needed when its component is placed more than once")
        },
        "additionalProperties": false
    })
}

/// The parts of a study, as add_simulation_study and edit_simulation_study
/// take them (each in the study's file form).
fn parts() -> Map<String, Value> {
    let mut support = Map::new();
    support.insert(
        "name".to_owned(),
        text("The support's name, unique in the study"),
    );
    entities(&mut support);
    support.insert(
        "type".to_owned(),
        json!({"type": "string", "enum": ["fixed", "displacement", "frictionless", "pin", "elastic"], "description": "fixed: every component held; displacement: the components x, y, z given (mm) along axes (three unit vectors, the global ones by default), the others free; frictionless: the faces' normal held (symmetry planes); pin: a cylindrical face about axis, radial and tangential held by default, axial free; elastic: faces resting on something that gives, with a stiffness"}),
    );
    for (field, value) in [
        (
            "axes",
            json!({"type": "array", "description": "displacement: the coordinate system's three axes"}),
        ),
        (
            "x",
            number("displacement: along the first axis (mm); left out: free"),
        ),
        ("y", number("displacement: along the second axis (mm)")),
        ("z", number("displacement: along the third axis (mm)")),
        ("axis", axis()),
        (
            "radial",
            json!({"type": "boolean", "default": true, "description": "pin: the radial displacement held"}),
        ),
        (
            "tangential",
            json!({"type": "boolean", "default": true, "description": "pin: the turn about the axis held"}),
        ),
        (
            "axial",
            json!({"type": "boolean", "default": false, "description": "pin: the axial displacement held"}),
        ),
        // mitcad#6151.
        (
            "stiffness",
            number(
                "elastic: the stiffness over all the faces together (N/mm), or per area (N/mm³) with per_area; positive",
            ),
        ),
        (
            "per_area",
            json!({"type": "boolean", "default": false, "description": "elastic: the stiffness is per area"}),
        ),
        (
            "along",
            json!({"type": "string", "enum": ["normal", "all"], "default": "normal", "description": "elastic: normal: along the faces' normal, they slide freely; all: alike in every direction"}),
        ),
    ] {
        support.insert(field.to_owned(), value);
    }
    let mut load = Map::new();
    load.insert(
        "name".to_owned(),
        text("The load's name, unique in the study"),
    );
    entities(&mut load);
    load.insert(
        "type".to_owned(),
        json!({"type": "string", "enum": ["force", "pressure", "moment", "gravity", "remote", "bearing", "rotation", "propeller", "aircraft", "point_mass"], "description": "force: a total force (N) over faces by area, edges by length or vertices equally; pressure (MPa, positive pushing in) on faces; moment (N·mm) about axis over faces; gravity: acceleration (mm/s², default [0, 0, -9806.65]) on the bodies' mass, no entities; remote: force and moment at point, carried onto the faces by a distributing coupling; bearing: force (perpendicular to axis) as a cosine pressure over a cylindrical face's loaded half; rotation: every body turning steadily about axis at speed (rpm), its centrifugal force, no entities; propeller: what the air does to the blades at the operating point of the propeller study named in study, on the bodies the two studies share, no entities; that study is solved first when it is not; aircraft: what the air does to the wings, tailplanes and fins of the aircraft study (kind aerodynamics) named in study, strip by strip, on the bodies the two studies share, no entities; that study is solved first when it is not, and speed and angle give the load a flight of its own; point_mass: a mass (kg) at point carried by the faces as a remote load is: it weighs under gravity, pulls under rotation and counts in a modal study, in every load case without being listed"}),
    );
    for (field, value) in [
        ("force", point("force, remote, bearing: the force (N)")),
        (
            "pressure",
            number(
                "pressure: MPa; with liquid the pressure of the gas on it, on all the faces, 0 when left out",
            ),
        ),
        (
            "moment",
            json!({"type": ["number", "array"], "description": "moment: its size (N·mm) about axis; remote: the moment vector (N·mm)"}),
        ),
        ("axis", axis()),
        ("acceleration", point("gravity: mm/s²")),
        (
            "point",
            point("remote: the point of application; point_mass: where its center is (mm)"),
        ),
        // mitcad#6074.
        (
            "speed",
            number(
                "rotation: the rotation speed (rpm); aircraft: the flight speed (m/s), left out: the solved flight's",
            ),
        ),
        (
            "angle",
            number("aircraft: the angle of attack (degrees), left out: the solved flight's"),
        ),
        (
            "study",
            text("propeller: the propeller study; aircraft: the aircraft study"),
        ),
        // mitcad#6151.
        ("mass", number("point_mass: the mass (kg), positive")),
        (
            "inertia",
            point(
                "point_mass: its own moments of inertia about its center, about X, Y and Z (kg·mm²); left out: 0",
            ),
        ),
        ("liquid", liquid()),
        ("area", area()),
    ] {
        load.insert(field.to_owned(), value);
    }
    // Directions in a chosen coordinate system (mitcad#5178).
    let frame = json!({
        "type": "object",
        "description": "The coordinate system the item's typed directions (and a remote load's point) are given in: a Coordinate System feature, or a component's axes where an occurrence places it; one of the two. Not for a pressure, a moment, a fixed, frictionless, pin or elastic support",
        "properties": {
            "coordinate_system": text("A Coordinate System feature's uid (F12)"),
            "occurrence": text("An occurrence path from the root (O1/O4)")
        },
        "additionalProperties": false
    });
    // A force that points by geometry (mitcad#6149).
    load.insert("direction".to_owned(), super::simulation_mesh::direction());
    load.insert("frame".to_owned(), frame.clone());
    support.insert("frame".to_owned(), frame);
    // An axis that follows the design.
    load.insert("axis_reference".to_owned(), axis_reference());
    support.insert("axis_reference".to_owned(), axis_reference());
    let mut parts = Map::new();
    parts.insert(
        "bodies".to_owned(),
        ids("The study's bodies by uid (F1.b0) or name"),
    );
    parts.insert(
        "materials".to_owned(),
        json!({"type": "array", "description": "Material overrides: a body by uid or name and a material id of the design", "items": {
            "type": "object",
            "properties": {"body": text("The body"), "material": text("The material's id")},
            "required": ["body", "material"], "additionalProperties": false}}),
    );
    parts.insert(
        "supports".to_owned(),
        json!({"type": "array", "description": "The supports", "items": {"type": "object", "properties": support, "required": ["name", "type"], "additionalProperties": false}}),
    );
    parts.insert(
        "loads".to_owned(),
        json!({"type": "array", "description": "The loads", "items": {"type": "object", "properties": load, "required": ["name", "type"], "additionalProperties": false}}),
    );
    parts.insert(
        "load_cases".to_owned(),
        json!({"type": "array", "description": "Load cases: loads with factors; none: one case of every load", "items": {
            "type": "object",
            "properties": {
                "name": text("The case's name"),
                "loads": {"type": "array", "description": "[load name, factor] pairs", "items": {"type": "array", "prefixItems": [{"type": "string"}, {"type": "number"}], "minItems": 2, "maxItems": 2}}
            },
            "required": ["name", "loads"], "additionalProperties": false}}),
    );
    parts.insert(
        "mesh".to_owned(),
        json!({"type": "object", "description": "The mesh's sizes (the analysis mesher, mitcad#2630)", "properties": {
            "max_size": number("The largest element (mm); left out: a twentieth of each body's box diagonal"),
            "min_size": number("The smallest element (mm)"),
            "curvature": {"type": "number", "default": 4, "description": "Elements per 90° of a curved face's arc"},
            "growth": {"type": "number", "default": 1.3, "description": "The largest size ratio of neighboring elements (above 1)"},
            "local": {"type": "array", "description": "Local sizes: faces, edges or vertices (as a support names them) or whole bodies (bodies: their uids, each one of the study's bodies) and size (mm); a whole body's size is its element size in place of max_size", "items": {"type": "object"}}
        }, "additionalProperties": false}),
    );
    parts.insert(
        "solver".to_owned(),
        json!({"type": "object", "description": "The linear solver", "properties": {
            "method": {"type": "string", "enum": ["auto", "direct", "iterative"], "default": "auto", "description": "auto: direct when its factor fits in memory, iterative otherwise"},
            "tolerance": number("The iterative solver's relative tolerance (default 1e-10)"),
            "load_steps": {"type": "integer", "minimum": 1, "maximum": 1000, "description": "The load steps of a study with contacts that open and slide or with bolts (mitcad#3278); left out: 1 without friction, 4 with"}
        }, "additionalProperties": false}),
    );
    parts.insert(
        "contact_tolerance".to_owned(),
        json!({"type": "number", "default": 0.1, "description": "The distance (mm) within which faces of different bodies count as touching"}),
    );
    // Modal and buckling studies (mitcad#3276).
    parts.insert(
        "eigen".to_owned(),
        json!({"type": "object", "description": "A modal or buckling study's settings; left out: the defaults", "properties": {
            "modes": {"type": "integer", "minimum": 1, "maximum": 200, "description": "How many modes (modal, default 8) or load multipliers (buckling, default 4)"},
            "min_frequency": number("Modal: the frequency range's lowest frequency (Hz, default 0; needs max_frequency)"),
            "max_frequency": number("Modal: every mode up to this frequency (Hz) instead of a number of modes"),
            "load_case": text("Modal: the load case that prestresses it; buckling: the one that buckles it (default its first)")
        }, "additionalProperties": false}),
    );
    // Thermal and thermal stress studies (mitcad#3277).
    let mut condition = Map::new();
    condition.insert(
        "name".to_owned(),
        text("The condition's name, unique in the study"),
    );
    entities(&mut condition);
    condition.insert(
        "type".to_owned(),
        json!({"type": "string", "enum": ["temperature", "heat_flux", "heat_generation", "convection", "radiation"], "description": "temperature: faces, edges or vertices held at temperature (°C); heat_flux: flux (W/m², negative out) into faces; heat_generation: power (W/m³) in bodies (none: every body of the study), no entities; convection: coefficient (W/(m²·K)) to a fluid at ambient (°C) from faces or whole bodies; radiation: emissivity (above 0, at most 1) to surroundings at ambient (°C) from faces or whole bodies"}),
    );
    for (field, value) in [
        (
            "bodies",
            ids(
                "heat_generation: the bodies by uid, none: every body of the study; convection and radiation: whole bodies by uid, each all its outer faces, with or instead of faces",
            ),
        ),
        ("temperature", number("temperature: °C")),
        ("flux", number("heat_flux: W/m²")),
        ("power", number("heat_generation: W/m³")),
        ("coefficient", number("convection: W/(m²·K)")),
        ("emissivity", number("radiation: above 0 and at most 1")),
        (
            "ambient",
            number("convection, radiation: the fluid's or surroundings' temperature (°C)"),
        ),
        // Over time (mitcad#6152).
        (
            "time_table",
            json!({"type": "array", "maxItems": 1000, "description": "In a study over time (over_time) the condition's factor over time: rows of a time (s, never falling) and a factor (0 or more), linear between the rows, the first and last held before and after; two rows of one time are a jump, so 1 and 0 switch it on and off. The factor multiplies a flux, a power, a coefficient or an emissivity; a temperature goes from the starting temperature (0) to its own (1) and lets its place go while the factor stays 0. Left out: constant", "items": {"type": "array", "items": {"type": "number", "minimum": 0}, "minItems": 2, "maxItems": 2}}),
        ),
    ] {
        condition.insert(field.to_owned(), value);
    }
    parts.insert(
        "thermal".to_owned(),
        json!({"type": "array", "description": "A thermal study's conditions", "items": {"type": "object", "properties": condition, "required": ["name", "type"], "additionalProperties": false}}),
    );
    parts.insert(
        "temperatures".to_owned(),
        json!({"type": "object", "description": "A thermal stress study's temperatures: a thermal study's (study) or one for every body (uniform)", "properties": {
            "study": text("The thermal study whose temperatures it takes"),
            "time": number("The time (s) whose temperatures it takes when that study goes over time; left out: its end time"),
            "uniform": number("One temperature for every body (°C)"),
            "reference": {"type": "number", "default": 20, "description": "The temperature without thermal strain (°C)"}
        }, "additionalProperties": false}),
    );
    // Bonded contacts between bodies (mitcad#3283).
    parts.insert(
        "contacts".to_owned(),
        json!({"type": "array", "description": "Contacts between the bodies; each given list replaces the study's", "items": {
            "type": "object",
            "properties": {
                "name": text("The contact's name, unique in the study"),
                "type": {"type": "string", "enum": ["bonded", "separating", "frictionless", "friction"], "default": "bonded", "description": "bonded: the sides move together; separating: they may open, and do not slide while touching; frictionless: they may open and slide freely; friction: they may open, and slide once the friction (friction times the pressure) gives way (mitcad#3278)"},
                "sides": {"type": "array", "description": "The faces of each side by their topological names, each side on one body; the same faces on both sides of a nonlinear study's contact: the body touches itself there; left out with itself", "items": {"type": "array", "items": {"type": "string"}}, "minItems": 2, "maxItems": 2},
                "itself": text("In a nonlinear study, instead of sides: the uid of a study body that touches itself with every outer face it has when the study is solved; not bonded"),
                "automatic": {"type": "boolean", "default": false, "description": "Found by the detection"},
                "suppressed": {"type": "boolean", "default": false, "description": "Kept as a row, not used in the solve"},
                "tolerance": number("mm; left out: the study's contact_tolerance"),
                "friction": number("A friction contact's coefficient of friction (not negative)")
            },
            "required": ["name"], "additionalProperties": false}}),
    );
    parts.insert(
        "auto_contacts".to_owned(),
        json!({"type": "boolean", "default": true, "description": "Whether touching faces are found again when the study's bodies or contact tolerance change"}),
    );
    parts.insert(
        "convergence".to_owned(),
        json!({"description": "A static study's mesh convergence: true for the defaults, false to turn it off, or its settings",
            "anyOf": [
                {"type": "boolean"},
                {"type": "object", "properties": {
                    "refinement": {"type": "string", "enum": ["global", "local"], "default": "global",
                        "description": "Refine every element, or where the estimated error is large"},
                    "watch": {"type": "string", "enum": ["max_von_mises", "max_displacement", "probe"], "default": "max_von_mises",
                        "description": "The result whose change decides convergence"},
                    "probe": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3,
                        "description": "The point (mm) a watched probe reads"},
                    "tolerance": {"type": "number", "default": 0.02,
                        "description": "Converged when the watched value changes less than this share between two solves"},
                    "max_solves": {"type": "integer", "minimum": 2, "maximum": 10, "default": 5}},
                 "additionalProperties": false}
            ]}),
    );
    // Nonlinear studies: large displacements and plasticity (mitcad#3279).
    parts.insert(
        "nonlinear".to_owned(),
        json!({"type": "object", "description": "A nonlinear study's load steps, displacements and plastic bodies; the whole object replaces the study's. A body whose material has a rubber law (properties.rubber) follows it, and contacts that open and slide are paired anew as the bodies move; both need large displacements", "properties": {
            "large_displacements": {"type": "boolean", "default": true, "description": "Large displacements and rotations (pressures follow the deformed faces); false: small ones"},
            "steps": {"type": "integer", "minimum": 1, "maximum": 100, "default": 10, "description": "Equal load steps from nothing to the full load"},
            "max_iterations": {"type": "integer", "minimum": 1, "maximum": 200, "default": 25, "description": "Newton iterations a step may take before it is halved"},
            "max_bisections": {"type": "integer", "minimum": 0, "maximum": 20, "default": 8, "description": "How many times a step may be halved before the study stops"},
            "tolerance": {"type": "number", "default": 1e-6, "description": "The relative out-of-balance force a step converges to"},
            "load_case": text("The load case applied; left out: the first, or every load when there are no load cases"),
            "plastic": {"type": "array", "description": "The plastic bodies (von Mises, isotropic hardening); the others stay elastic. An entry with neither a tangent modulus nor a curve takes its material's stress–strain curve", "items": {
                "type": "object",
                "properties": {
                    "body": text("The body's uid"),
                    "yield_strength": number("MPa; left out: the material's yield strength (bilinear hardening only: goes with a tangent modulus)"),
                    "tangent_modulus": number("MPa: the slope of the stress–strain line past yield (bilinear; 0: perfectly plastic)"),
                    "curve": {"type": "array", "description": "A stress–strain curve instead: [strain, stress in MPa] points from the yield point on", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}}
                },
                "required": ["body"], "additionalProperties": false}}
        }, "additionalProperties": false}),
    );
    // Bolts preloaded before the loads (mitcad#3278).
    parts.insert(
        "bolts".to_owned(),
        json!({"type": "array", "description": "Bolts preloaded before the loads: the solve's first case is the preload, every load case follows it with the bolts locked; each given list replaces the study's", "items": {
            "type": "object",
            "properties": {
                "name": text("The bolt's name, unique in the study"),
                "bolt": {"type": "string", "enum": ["body", "connector"], "description": "body: a bolt body of the study with a pretension section across its shank; connector: a bolt between two holes' faces with no modeled bolt"},
                "body": text("body: the bolt body's uid"),
                "section": {"type": "object", "description": "body: the pretension section, a plane through origin across direction (along the shank); left out: the middle of the body's longest outer cylindrical face", "properties": {"origin": point("A point on the section (mm)"), "direction": point("Along the shank")}, "required": ["origin", "direction"], "additionalProperties": false},
                "ends": {"type": "array", "description": "connector: the faces of each end by their topological names: the hole's wall at the head and at the nut (one hole through every part: its wall in both), over which a head and a nut 1.5 diameters across press; or faces no larger than the head, pressed evenly all over", "items": {"type": "array", "items": {"type": "string"}}, "minItems": 2, "maxItems": 2},
                "diameter": number("connector: the bolt's stressed diameter (mm)"),
                "material": text("connector: a material id of the design; left out: steel (210000 MPa)"),
                "preload": {"type": "string", "enum": ["force", "shortening"], "description": "force: the bolt's tension after the preload (force, N); shortening: across the section, or of a connector's free length (shortening, mm)"},
                "force": number("preload force: N"),
                "shortening": number("preload shortening: mm"),
                "suppressed": {"type": "boolean", "default": false, "description": "Kept, left out of the solve"},
                "automatic": {"type": "boolean", "default": false, "description": "Found by find_simulation_bolts (mitcad#3355): a fresh finding updates its section and size or drops it"},
                "nominal": {"type": "object", "description": "A found bolt's nominal size", "properties": {
                    "source": {"type": "string", "enum": ["library", "thread"], "description": "library: an inserted library fastener; thread: a body with a modeled thread"},
                    "designation": text("The size as people read it (M5x20, M8x1.25)"),
                    "diameter": number("The nominal diameter (mm)"),
                    "length": number("A library fastener's nominal length (mm)"),
                    "pitch": number("The thread's pitch (mm)")
                }, "required": ["source", "designation", "diameter", "pitch"], "additionalProperties": false}
            },
            "required": ["name", "bolt", "preload"], "additionalProperties": false}}),
    );
    // Topology studies (mitcad#3281).
    // A direction along an axis by name, or any other as a vector
    // (mitcad#4810).
    let direction = |description: &str| {
        json!({"description": description, "oneOf": [
            {"type": "string", "enum": ["x", "-x", "y", "-y", "z", "-z"]},
            {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "A vector in the design's coordinates; its length does not matter"}
        ]})
    };
    let axis_name = |description: &str| json!({"type": "string", "enum": ["x", "y", "z"], "description": description});
    // A body by uid, or in the placement an occurrence path gives
    // (mitcad#4810).
    let placed = |description: &str| {
        json!({"type": "array", "description": description, "items": {"oneOf": [
            {"type": "string", "description": "The body's uid"},
            {"type": "object", "properties": {"body": text("The body's uid"), "occurrence": text("The occurrence path that places it, \"O1/O4\"")}, "required": ["body"], "additionalProperties": false}
        ]}})
    };
    parts.insert(
        "topology".to_owned(),
        json!({"type": "object", "description": "A topology optimization's settings: minimum compliance for a target share of the design space's volume (or a target mass), or the lightest shape that carries the loads (target), with kept regions, obstacles and manufacturing constraints; the whole object replaces the study's", "properties": {
            "volume_fraction": {"type": "number", "exclusiveMinimum": 0, "exclusiveMaximum": 1, "default": 0.3, "description": "The share of the design space's volume the result keeps (the kept regions count)"},
            "mass": number("A target mass (kg) instead of the volume fraction"),
            "target": {"type": "string", "enum": ["lightest"], "description": "lightest: the least volume whose checked body has min_safety_factor in every load case and, when given, max_displacement; not with volume_fraction, mass or verify false. Left out: the stiffest shape of the target volume or mass"},
            "max_displacement": number("Only with target lightest: the largest displacement (mm) the loaded faces may have in any load case; left out: not limited"),
            "voxel_size": number("The voxels' side (mm); left out: the box in about 60 000 voxels, a whole number of them across its thinnest side. A given size that does not divide a thin side makes it thicker or thinner on the voxels: the results' design_space tells by how much"),
            "filter_radius": number("The density filter's radius (mm): the thinnest members come out about as thick, some down to half of it; left out: 1.5 voxels"),
            "keep_offset": number("How far around the faces of the supports and loads the material is kept beyond the voxels the faces pass through (mm; a frictionless support's faces are not kept); left out: 0"),
            "keep_faces": ids("More faces kept, by their topological names"),
            "keep_bodies": placed("The study's bodies kept whole: without an occurrence in every placement the study has them in"),
            "obstacles": placed("Bodies of the design whose volume stays empty, each where its occurrence places it (left out: its component's first placement); not a placement the study analyses"),
            "symmetry": {"type": "array", "description": "Symmetry planes, at most one across each axis", "items": {"type": "object", "properties": {"axis": axis_name("The axis the plane lies across"), "at": number("The plane's coordinate along the axis (mm)")}, "required": ["axis", "at"], "additionalProperties": false}},
            "extrusion": direction("The result is the same along this direction"),
            "milling": direction("The direction a milling tool moves into the part: every void opens towards the tool"),
            "two_sided_milling": {"type": "boolean", "default": false, "description": "The tool also comes from the opposite side: every void opens towards one of the two"},
            "overhang": {"type": "object", "description": "3D printing: no overhang flatter than the angle", "properties": {"build": direction("The build direction"), "angle": {"type": "number", "default": 45, "description": "The smallest angle from the build plate an overhang may have (degrees)"}}, "required": ["build"], "additionalProperties": false},
            "max_iterations": {"type": "integer", "minimum": 1, "maximum": 2000, "default": 200, "description": "The most design iterations"},
            "tolerance": {"type": "number", "default": 0.01, "description": "The largest change of a density at which the design is done"},
            "threshold": {"type": "number", "default": 0.5, "description": "The density at which the shape's surface lies"},
            "smoothing": {"type": "integer", "minimum": 0, "maximum": 200, "default": 10, "description": "Smoothing steps of the shape"},
            "verify": {"type": "boolean", "default": true, "description": "Whether the shape is checked with a static analysis after the optimization"},
            "min_safety_factor": number("The lowest safety factor (yield strength over von Mises stress) the result may have: a stress constraint during the optimization (the method of moving asymptotes); needs the material's yield strength. With target lightest the factor the checked body must have; left out: 2")
        }, "additionalProperties": false}),
    );
    // Beams and shells (mitcad#3280).
    parts.insert(
        "idealisations".to_owned(),
        json!({"type": "array", "description": "Bodies of a static study modeled as beams (along their long axis, their section the body cut across its middle) or shells (on their mid-surface, of the given thickness) instead of solids; the list given replaces the study's, an empty one makes every body solid again", "items": {
            "type": "object",
            "properties": {
                "body": text("The body's uid, one of the study's bodies"),
                "as": {"type": "string", "enum": ["beam", "shell"], "description": "beam: a member along the body's long axis; shell: a shell on its mid-surface"},
                "pinned": {"type": "boolean", "default": false, "description": "beam: its ends pinned (no bending moment into its joints); an end at a joint of BUILD is joined as that joint says instead"},
                "elements": {"type": "integer", "minimum": 1, "maximum": 100, "default": 10, "description": "beam: the elements it is divided into"},
                "thickness": number("shell: the thickness (mm); left out or 0 for a sheet metal body, which takes its Sheet Rules' thickness")
            },
            "required": ["body", "as"], "additionalProperties": false}}),
    );
    // Probes in the results view and the report (mitcad#3881).
    parts.insert(
        "probes".to_owned(),
        json!({"type": "array", "description": "Points whose values the results view labels and the report lists; the list given replaces the study's, an empty one clears them; changing them keeps the results current", "items": {
            "type": "object",
            "properties": {
                "name": text("The probe's name, unique in the study"),
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "The point in the design's coordinates (mm)"}
            },
            "required": ["name", "at"], "additionalProperties": false}}),
    );
    // A print strength study's own print values (mitcad#5986).
    parts.insert(
        "print".to_owned(),
        json!({"type": "object", "description": "A print strength study's own print values; each one left out comes from the first body's print settings (the build direction from its print orientation, else +Z); the whole object replaces the study's, {} takes every value from the print settings again", "properties": {
            "layer_height": number("The layer height (mm)"),
            "line_width": number("The line width (mm)"),
            "wall_loops": {"type": "integer", "minimum": 0, "description": "The walls' lines"},
            "top_layers": {"type": "integer", "minimum": 0, "description": "The top shell's layers"},
            "bottom_layers": {"type": "integer", "minimum": 0, "description": "The bottom shell's layers"},
            "infill_density": {"type": "number", "minimum": 0, "maximum": 100, "description": "The infill density (%)"},
            "infill_pattern": text("The infill pattern by its print settings name: its stiffness and strength follow the density by laws from the literature, a pattern with a weak direction (grid, rectilinear, line, honeycomb) by that direction's; concentric and lightning carry nothing"),
            "build_direction": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "The direction the layers stack along, in the design's coordinates; its length does not matter"},
            "shear_strength_z": number("The shear strength along the layers (MPa); left out: an estimate, 0.6 times the material's tensile strength across the layers")
        }, "additionalProperties": false}),
    );
    // Its infill optimisation (mitcad#6068).
    parts.insert(
        "infill".to_owned(),
        json!({"description": "A print strength study's infill optimization: the wall loops and the infill in zones that make the part stiffest for its loads at the mass its own print has, or the lightest print that carries them (target lightest). Takes a study of one body without gravity. true: the defaults (or the settings it has); false: off; the whole object replaces the study's", "oneOf": [
            {"type": "boolean"},
            {"type": "object", "properties": {
                "target": {"description": "What it aims at", "oneOf": [
                    number("The stiffest print: the mean infill density aimed at with the study's own wall loops (%), with the shell the mass kept; left out: the study's infill density"),
                    {"type": "string", "enum": ["lightest"], "description": "The lightest print whose material and layer adhesion safety factors reach min_safety_factor in every load case and, when given, whose loaded faces keep within max_displacement"}
                ]},
                "min_safety_factor": number("Only with target lightest: the lowest safety factor the print may have; left out: 2"),
                "max_displacement": number("Only with target lightest: the largest displacement (mm) the loaded faces may have in any load case; left out: not limited"),
                "levels": {"type": "integer", "minimum": 2, "maximum": 5, "default": 3, "description": "The densities the infill is printed in"},
                "floor": {"type": "number", "default": 10, "description": "The lowest infill density (%)"},
                "cap": {"type": "number", "default": 70, "description": "The highest infill density (%)"},
                "member_size": number("The smallest member (mm); left out: twice the line width"),
                "wall_loops": {"type": "array", "items": {"type": "integer", "minimum": 0}, "minItems": 2, "maxItems": 2, "description": "The fewest and the most wall loops tried; the same twice keeps them; left out: the study's own count to twice it"},
                "voxel_size": number("The voxels' side (mm); left out: the box in about 60 000 voxels"),
                "max_iterations": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 100, "description": "The most design iterations per wall loop count"}
            }, "additionalProperties": false}
        ]}),
    );
    // A propeller study's operating point (mitcad#6074).
    parts.insert(
        "propeller".to_owned(),
        json!({"type": "object", "description": "A propeller study's operating point and what may be set right about the blades found; the whole object replaces the study's", "properties": {
            "axis": axis(),
            "reverse": {"type": "boolean", "default": false, "description": "It turns the other way than its blades' edges tell"},
            "blade_start": {"type": "number", "exclusiveMinimum": 0, "description": "Where the blades begin (mm from the axis); left out: found"},
            "rotation_speed": {"type": "number", "minimum": 0, "maximum": 200000, "description": "The rotation speed (rpm); needed to solve"},
            "flight_speed": {"type": "number", "minimum": 0, "maximum": 240, "default": 0, "description": "The flight speed along the axis (m/s); 0: standing still"},
            "height": {"type": "number", "minimum": -500, "maximum": 20000, "default": 0, "description": "The height above the sea (m)"},
            "temperature": {"type": "number", "minimum": -90, "maximum": 60, "default": 15, "description": "The air's temperature there (°C)"}
        }, "additionalProperties": false}),
    );
    // A wind turbine study's operating point (mitcad#8139).
    parts.insert(
        "wind_turbine".to_owned(),
        json!({"type": "object", "description": "A wind turbine study's operating point and what may be set right about the rotor found; the whole object replaces the study's", "properties": {
            "axis": axis(),
            "reverse": {"type": "boolean", "default": false, "description": "It turns the other way than its blades' edges tell"},
            "blade_start": {"type": "number", "exclusiveMinimum": 0, "description": "Where the blades begin (mm from the axis); left out: found"},
            "wind_from_other_side": {"type": "boolean", "default": false, "description": "The wind comes from the other side than the one from which it gives the rotor more power"},
            "wind_speed": {"type": "number", "minimum": 0, "maximum": 100, "description": "The wind along the axis (m/s); needed to solve"},
            "rotation_speed": {"type": "number", "minimum": 0, "maximum": 200000, "description": "The rotation speed (rpm); needed to solve; the results name the best one"},
            "height": {"type": "number", "minimum": -500, "maximum": 20000, "default": 0, "description": "The height above the sea (m)"},
            "temperature": {"type": "number", "minimum": -90, "maximum": 60, "default": 15, "description": "The air's temperature there (°C)"}
        }, "additionalProperties": false}),
    );
    // A fan study's operating point (mitcad#8138).
    parts.insert(
        "fan".to_owned(),
        json!({"type": "object", "description": "A fan study's operating point and what may be set right about the fan found; the whole object replaces the study's. The study needs the rotor and its housing, a blower's lid too", "properties": {
            "axis": axis(),
            "reverse": {"type": "boolean", "default": false, "description": "It turns the other way than found"},
            "gap": {"type": "number", "exclusiveMinimum": 0, "description": "The gap (mm) round an axial rotor's tips, or at the inlet of a blower's wheel; left out: read off the housing"},
            "rotation_speed": {"type": "number", "minimum": 0, "maximum": 200000, "description": "The rotation speed (rpm); needed to solve"},
            "height": {"type": "number", "minimum": -500, "maximum": 20000, "default": 0, "description": "The height above the sea (m)"},
            "temperature": {"type": "number", "minimum": -90, "maximum": 60, "default": 15, "description": "The air's temperature there (°C)"}
        }, "additionalProperties": false}),
    );
    // An airflow study's wind (mitcad#6076).
    parts.insert(
        "airflow".to_owned(),
        json!({"type": "object", "description": "The incoming flow of a study of kind airflow, External Flow in the app; the whole object replaces the study's, each value left out takes its default", "properties": {
            "direction": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "default": [1, 0, 0], "description": "Where the flow goes to, in the design's coordinates; its length does not matter"},
            "speed": {"type": "number", "exclusiveMinimum": 0, "default": 10, "description": "The flow's speed (m/s); at most 0.3 times the speed of sound"},
            "fluid": {"default": "air", "description": "What flows: air, water, or a fluid by its density and viscosity", "oneOf": [
                {"type": "string", "enum": ["air", "water"]},
                {"type": "object", "properties": {"density": number("kg/m³"), "viscosity": number("Pa·s")}, "required": ["density", "viscosity"], "additionalProperties": false}
            ]},
            "temperature": {"type": "number", "default": 15, "description": "The air's or the water's temperature (°C)"},
            "height": {"type": "number", "default": 0, "description": "The height above the sea (m), which thins the air"},
            "ground": number("The gap from the bodies down to a ground that moves with the flow (mm); left out: none"),
            "detail": {"type": "string", "enum": ["quick", "normal", "fine"], "default": "normal", "description": "The cells across the bodies' middle dimension: 40, 64 or 100"},
            "cell_size": number("The cells' size at the bodies (mm) in place of the detail's")
        }, "additionalProperties": false}),
    );
    // A cooling study's heat, air, fans and vents (mitcad#6431).
    parts.insert("cooling".to_owned(), cooling());
    // A loudspeaker study's ports, crossover and what it solves (mitcad#7998).
    // An unfinished feature: only where the program shows it.
    if !unfinished::is_hidden("loudspeaker") {
        parts.insert("loudspeaker".to_owned(), super::loudspeaker::values());
    }
    // A pump study's operating point (mitcad#6075).
    parts.insert(
        "pump".to_owned(),
        json!({"type": "object", "description": "A pump study's operating point; the whole object replaces the study's", "properties": {
            "axis": axis(),
            "rotation_speed": {"type": "number", "minimum": 0, "maximum": 100000, "description": "The rotation speed (rpm); needed to solve"},
            "liquid": {"type": "object", "description": "The liquid; left out: water at 20 °C", "properties": {
                "type": {"type": "string", "enum": ["water", "other"], "description": "water: at a temperature; other: by its density and viscosity"},
                "temperature": {"type": "number", "minimum": 0, "maximum": 100, "default": 20, "description": "water: its temperature (°C)"},
                "density": {"type": "number", "exclusiveMinimum": 0, "description": "other: its density (g/cm³)"},
                "viscosity": {"type": "number", "exclusiveMinimum": 0, "maximum": 255, "description": "other: its kinematic viscosity (mm²/s)"}
            }, "required": ["type"], "additionalProperties": false},
            "ring_gap": {"type": "number", "exclusiveMinimum": 0, "default": 0.25, "description": "The gap of the wear ring at the suction opening (mm)"},
            "roughness": {"type": "number", "minimum": 0, "default": 0.05, "description": "The equivalent sand roughness of the walls (mm)"},
            "throat_area": {"type": "number", "exclusiveMinimum": 0, "description": "The smallest section of the casing's volute (mm²); left out: a casing that suits the impeller"}
        }, "additionalProperties": false}),
    );
    parts.insert("aerodynamics".to_owned(), aerodynamics());
    // How a test flight starts (mitcad#6077).
    parts.insert(
        "flight".to_owned(),
        json!({"type": "object", "description": "How an aircraft study's test flight starts; the whole object replaces the study's and changing it keeps the results current", "properties": {
            "height": {"type": "number", "exclusiveMinimum": 0, "maximum": 1000, "default": 30, "description": "The start height over the ground (m)"},
            "speed": {"type": "number", "exclusiveMinimum": 0, "maximum": 100, "description": "The start speed through the air (m/s); left out: the speed at which the aircraft balances hands off"},
            "wind_speed": {"type": "number", "minimum": 0, "maximum": 100, "default": 0, "description": "The wind 2 m over the ground (m/s); it grows with the height"},
            "wind_direction": {"type": "number", "minimum": -360, "maximum": 360, "default": 0, "description": "Where the wind blows from, in degrees clockwise from the start heading: 0 a head wind, 90 from the right"},
            "throttle": {"type": "number", "minimum": 0, "maximum": 1, "default": 0, "description": "The throttle at the start: the share of the propeller study's rotation speed"},
            "propeller": {"type": "string", "description": "The solved propeller study whose propeller pulls the aircraft, at its place in the design; left out: a glider"}
        }, "additionalProperties": false}),
    );
    // A thermal study over time (mitcad#6152).
    parts.insert(
        "over_time".to_owned(),
        json!({"description": "A thermal study's warming up and cooling down over time, or false: steady (the default); the whole object replaces the study's. Each body's material then needs its density and specific heat", "anyOf": [
            {"type": "boolean", "enum": [false]},
            {"type": "object", "properties": {
                "end": {"type": "number", "exclusiveMinimum": 0, "description": "The end time (s)"},
                "step": {"type": "number", "exclusiveMinimum": 0, "description": "A fixed time step (s); left out: chosen by an error estimate"},
                "start": {"type": "number", "default": 20, "description": "The temperature every body starts from (°C)"},
                "start_study": text("A steady thermal study whose temperatures the bodies start from, instead of start")
            }, "required": ["end"], "additionalProperties": false}
        ]}),
    );
    parts.insert("fatigue".to_owned(), fatigue());
    parts.insert("vibration".to_owned(), vibration());
    parts.insert("drop".to_owned(), drop_part());
    parts
}

/// What shakes a vibration study's bodies, its frequencies and its damping
/// (mitcad#6433).
fn vibration() -> Value {
    let direction = json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "The direction the supports move in"});
    json!({"type": "object", "description": "A vibration study's shaking, frequencies and damping; the whole object replaces the study's, each value left out takes its default. The bodies, materials, supports, bonded contacts, point masses and mesh are the study's own", "properties": {
        "shaking": {"description": "What shakes the bodies (default: the loads)", "anyOf": [
            {"type": "object", "description": "The study's forces, pressures and moments, all at the same frequency, each between its size and its opposite", "properties": {
                "type": {"type": "string", "enum": ["loads"]},
                "phases": {"type": "array", "description": "The loads that are ahead of the others", "items": {"type": "object", "properties": {
                    "load": text("The load's name"),
                    "phase": number("How far it is ahead (degrees)")
                }, "required": ["load", "phase"], "additionalProperties": false}}
            }, "required": ["type"], "additionalProperties": false},
            {"type": "object", "description": "The supports, all together, with the same amplitude at every frequency", "properties": {
                "type": {"type": "string", "enum": ["supports"]},
                "direction": direction.clone(),
                "motion": {"type": "string", "enum": ["acceleration", "displacement", "speed"], "default": "acceleration", "description": "What size is: acceleration in g, displacement in mm, speed in mm/s"},
                "size": {"type": "number", "exclusiveMinimum": 0, "description": "The amplitude: from the middle to the end of the swing"}
            }, "required": ["type", "direction", "size"], "additionalProperties": false},
            {"type": "object", "description": "The supports at random, by the power spectral density of their acceleration", "properties": {
                "type": {"type": "string", "enum": ["random"]},
                "direction": direction,
                "spectrum": {"type": "array", "minItems": 2, "maxItems": 200, "description": "[frequency (Hz), density (g²/Hz)] with rising frequencies, straight lines between them on logarithmic scales; its ends are the study's range", "items": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 2, "maxItems": 2}}
            }, "required": ["type", "direction", "spectrum"], "additionalProperties": false}
        ]},
        "from": {"type": "number", "exclusiveMinimum": 0, "default": 10, "description": "The lowest frequency (Hz)"},
        "to": {"type": "number", "exclusiveMinimum": 0, "default": 1000, "description": "The highest frequency (Hz)"},
        "damping": {"type": "number", "minimum": 0.0001, "maximum": 0.5, "default": 0.02, "description": "The share of critical damping of every mode; at a natural frequency half of it doubles the result. Usual: one piece of metal 0.002 to 0.01, bolted or riveted metal 0.02 to 0.05, printed or molded plastic 0.01 to 0.04"},
        "mode_damping": {"type": "array", "description": "Modes with a damping of their own", "items": {"type": "object", "properties": {
            "mode": {"type": "integer", "minimum": 1, "description": "1 is the lowest"},
            "damping": {"type": "number", "minimum": 0.0001, "maximum": 0.5, "description": "Its share of critical damping"}
        }, "required": ["mode", "damping"], "additionalProperties": false}}
    }, "additionalProperties": false})
}

/// A drop study's fall or knock (mitcad#6432).
fn drop_part() -> Value {
    let above = |description: &str| json!({"type": "number", "exclusiveMinimum": 0, "description": description});
    let direction = |description: &str| json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": description});
    let place = |description: &str| {
        json!({"type": "object", "description": description, "properties": {
            "faces": {"type": "array", "items": {"type": "string"}, "maxItems": 1},
            "edges": {"type": "array", "items": {"type": "string"}, "maxItems": 1},
            "vertices": {"type": "array", "items": {"type": "string"}, "maxItems": 1}
        }, "additionalProperties": false})
    };
    json!({"type": "object", "description": "A drop test's fall on a hard floor or a hard ball's knock, solved in time; the whole object replaces the study's. It needs a height or a speed, and each body's material its density. A falling study takes no supports, and no drop study uses its loads", "properties": {
        "height": above("The height the bodies, or the ball, fall from (mm)"),
        "speed": above("The speed at the impact (m/s, at most 1000), instead of a height"),
        "direction": direction("The way down to the floor; left out: -Z, or as first tells"),
        "first": place("The one face, edge or corner that hits the floor first, instead of a direction: square onto a face, the center of mass above an edge or a corner. With a ball: what lies on the floor (without it and a direction there is no floor)"),
        "friction": {"type": "number", "minimum": 0, "default": 0.3, "description": "The coefficient of friction on the floor and between bodies without a contact of their own"},
        "ball": {"type": "object", "description": "A hard ball that strikes the bodies, which rest; left out: the bodies fall", "properties": {
            "mass": above("kg"),
            "diameter": above("mm; left out: a steel ball's of that mass"),
            "at": place("The one face, edge or corner it hits, in its middle"),
            "point": direction("The point (mm) it flies towards; with a face the face's nearest point to it"),
            "direction": direction("The way it flies; left out: square into the surface")
        }, "required": ["mass"], "additionalProperties": false},
        "time": above("The time solved (s); left out: found from the size, the speed and the materials, and ended when the impact is over"),
        "mass_scaling": above("Elements that need a shorter time step than this (s) are made heavier, which solves faster and less exactly; left out: no mass is added"),
        "frames": {"type": "integer", "minimum": 1, "maximum": 400, "default": 40, "description": "The moments kept"},
        "bodies": {"type": "array", "description": "What bodies do past their elastic limit where it is not their material's own: by default a body yields along its material's stress-strain curve and breaks at its elongation at break, and one without a curve stays elastic", "items": {"type": "object", "properties": {
            "body": text("The body's uid"),
            "elastic": {"type": "boolean", "default": false, "description": "It stays elastic"},
            "yield_strength": above("MPa, with a tangent modulus; left out: the material's"),
            "tangent_modulus": {"type": "number", "minimum": 0, "description": "The slope past yield (MPa; 0: perfectly plastic)"},
            "curve": {"type": "array", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "Its own stress-strain curve: [strain, stress in MPa] from the yield point on"},
            "breaking_strain": above("The plastic strain it breaks at"),
            "never_breaks": {"type": "boolean", "default": false, "description": "It does not break, whatever its material gives"},
            "rate": {"type": "object", "description": "How fast straining strengthens it (Johnson and Cook); left out: not at all", "properties": {
                "coefficient": {"type": "number", "minimum": 0, "description": "The share the yield stress grows by for each e-fold of the strain rate"},
                "reference": {"type": "number", "exclusiveMinimum": 0, "default": 0.001, "description": "The strain rate its curve was measured at (1/s)"}
            }, "required": ["coefficient"], "additionalProperties": false}
        }, "required": ["body"], "additionalProperties": false}}
    }, "additionalProperties": false})
}

/// A fatigue study's static study, load cycles and part (mitcad#6150).
fn fatigue() -> Value {
    json!({"type": "object", "description": "A fatigue study's static study, how its loads repeat and what makes the part weaker than the material's smooth specimen; the whole object replaces the study's, each value left out takes its default. A fatigue study has no bodies, supports, loads or mesh of its own", "properties": {
        "study": text("The static study whose stresses repeat, or the vibration study whose stress swings (its load cycles are reversed); it is solved first when its results are not current"),
        "frequency": {"type": "number", "exclusiveMinimum": 0, "description": "Of a vibration study: the frequency its stress is taken at (Hz); left out: that of its largest stress"},
        "events": {"type": "array", "maxItems": 50, "description": "The load cycles; the damage of all of them adds up, counted as if they took turns. At least one is needed to solve", "items": {"type": "object", "properties": {
            "name": text("What happens: a start, a braking"),
            "cycles": {"type": "number", "exclusiveMinimum": 0, "description": "How many times: cycles, or passes of a history"},
            "type": {"type": "string", "enum": ["reversed", "zero_to_full", "ratio", "between", "history"], "description": "reversed: the load case one way and the other; zero_to_full: from no load to the load case; ratio: from the load case to ratio times it; between: from one load case to another; history: factors of the load case one after another, counted by the rainflow method"},
            "load_case": text("The static study's load case, every load of which comes and goes together (for one that stays on: between a case with all loads and one with only that); left out: its only one"),
            "other": text("between: the other load case"),
            "ratio": {"type": "number", "exclusiveMaximum": 1, "description": "ratio: the lowest load over the highest"},
            "factors": {"type": "array", "items": {"type": "number"}, "description": "history: what the load case is multiplied by, in time order"},
            "file": text("history: the name of the file the factors came from")
        }, "required": ["cycles", "type"]}},
        "criterion": {"type": "string", "enum": ["signed_von_mises", "largest_principal"], "default": "signed_von_mises", "description": "The stress that is counted: the von Mises stress, tension where the mean of the normal stresses pulls and compression where it presses, or the principal stress largest in size"},
        "mean_stress": {"type": "string", "enum": ["goodman", "gerber", "soderberg", "none"], "default": "goodman", "description": "How a mean tension lowers what the part stands"},
        "finish": {"type": "string", "enum": ["polished", "ground", "machined", "hot_rolled", "as_forged"], "default": "machined", "description": "The surface finish"},
        "diameter": {"type": "number", "exclusiveMinimum": 0, "maximum": 254, "description": "The diameter of the loaded section (mm), for the size's effect; left out: not counted"},
        "loading": {"type": "string", "enum": ["bending", "axial", "torsion"], "default": "axial", "description": "The kind of loading of the critical section; axial is the careful choice up to 34 mm thick, over that bending with its diameter"},
        "reliability": {"type": "number", "enum": [50, 90, 95, 99, 99.9, 99.99], "default": 99, "description": "The share of parts that stand the endurance limit (%); fewer live as long as told at short lives"},
        "notch": {"type": "number", "minimum": 1, "maximum": 10, "default": 1, "description": "The fatigue notch factor of a notch that is not modeled; divides the curve"}
    }, "additionalProperties": false})
}

/// An aerodynamics study's aircraft and flight (mitcad#6073).
fn aerodynamics() -> Value {
    let bodies = |description: &str| {
        json!({"type": "array", "description": description, "items": {
            "description": "A body by uid or name, or with the occurrence that places it",
            "type": ["string", "object"]
        }})
    };
    let share = |description: &str| json!({"type": "number", "minimum": 0, "maximum": 1, "description": description});
    json!({"type": "object", "description": "An aircraft study's aircraft, its flight and its mass; the whole object replaces the study's. A body named here that the study does not have joins it; the study's other bodies (a battery, a motor) count in the mass", "properties": {
        "surfaces": {"type": "array", "description": "The wings, tailplanes and fins; at least one wing", "items": {"type": "object", "properties": {
            "name": text("Its name, unique in the study"),
            "role": {"type": "string", "enum": ["wing", "tailplane", "fin"], "description": "What it is"},
            "bodies": bodies("Its bodies, without its control surfaces; left out with wing: the linked wing's bodies are found by themselves"),
            "wing": {"type": ["string", "object", "null"], "description": "The Wing or the Wing Structure it is linked to, by uid or name: its stations, twist, dihedral and sections are the evaluated wing's instead of read off the bodies, a structure's parts are its bodies and the structure's ailerons and flaps the aircraft's", "properties": {
                "feature": text("The Wing or the Wing Structure, by uid or name"),
                "occurrence": text("The placement of its component (O1/O4); left out: the first"),
                "controls": {"type": "boolean", "default": true, "description": "The structure's control surfaces are the aircraft's; one of controls with the same name takes its place value by value"}
            }, "required": ["feature"], "additionalProperties": false},
            "mirror": {"type": "boolean", "default": false, "description": "Only one half is modeled; the other is its mirror image"},
            "stations": {"type": "array", "description": "Values typed over the ones read off the bodies", "items": {"type": "object", "properties": {
                "at": share("The place from the root (0) to the tip (1)"),
                "chord": number("The chord there (mm)"),
                "twist": number("The twist there (degrees, nose up positive)")
            }, "required": ["at"], "additionalProperties": false}},
            "section": {"type": "array", "description": "A table of its section's lift, drag and moment coefficients; left out: from the outlines by section_source", "items": {"type": "object", "properties": {
                "reynolds": number("The Reynolds number"),
                "angle": number("The angle of attack (degrees)"),
                "lift": number("The lift coefficient"),
                "drag": number("The drag coefficient"),
                "moment": number("The moment coefficient about the quarter chord, nose up positive (default 0)")
            }, "required": ["reynolds", "angle", "lift", "drag"], "additionalProperties": false}},
            "section_source": {"type": "string", "enum": ["model", "estimate"], "description": "What gives its sections' data from the outlines: the trained section model (left out: a wing's) or an estimate by formulas (left out: a tailplane's and a fin's)"}
        }, "required": ["name", "role"], "additionalProperties": false}},
        "controls": {"type": "array", "description": "The control surfaces, each with bodies of its own, or a part of its surface given by from, to and hinge; on a linked surface, what is left out of one named as the wing's own is the wing's", "items": {"type": "object", "properties": {
            "name": text("Its name, unique in the study"),
            "kind": {"type": "string", "enum": ["elevator", "aileron", "rudder", "flap"], "description": "What it does; a rudder is on a fin, the others are not. The flaps on both halves go down together, and stay up in a test flight"},
            "surface": text("The name of the surface it is on"),
            "bodies": bodies("Its bodies: one, or the left and the right one"),
            "from": share("Where it begins, from the root (0) to the tip (1)"),
            "to": share("Where it ends"),
            "hinge": share("The hinge's place along the chord (0.3 to 0.98), or 0 when the whole section turns")
        }, "required": ["name", "kind", "surface"], "additionalProperties": false}},
        "fuselage": bodies("The fuselage's bodies"),
        "forward": point("The direction of flight in the design; left out: found from the bodies"),
        "up": point("The direction up in the design; left out: found from the bodies"),
        "speed": {"type": "number", "exclusiveMinimum": 0, "maximum": 100, "description": "The speed of the results (m/s); left out: the flight with the highest lift-to-drag ratio"},
        "height": {"type": "number", "minimum": -500, "maximum": 20000, "default": 0, "description": "The height above the sea (m)"},
        "temperature": {"type": "number", "minimum": -90, "maximum": 60, "default": 15, "description": "The air's temperature there (°C)"},
        "mass": {"type": "number", "exclusiveMinimum": 0, "description": "The whole flying aircraft's mass (kg); left out: the bodies' by their materials and the added masses"},
        "center_of_gravity": point("The center of gravity in the design (mm); left out: from the masses"),
        "added_masses": {"type": "array", "description": "Masses that are not modeled", "items": {"type": "object", "properties": {
            "name": text("What it is: a battery, a motor"),
            "mass": {"type": "number", "exclusiveMinimum": 0, "description": "kg"},
            "at": point("Its place in the design (mm)")
        }, "required": ["name", "mass", "at"], "additionalProperties": false}},
        "rough_surface": {"type": "boolean", "default": false, "description": "The skin is rough from the nose on, as a 3D printed one"},
        "extra_drag_area": {"type": "number", "minimum": 0, "default": 0, "description": "The drag of what is not modeled as an area (mm²): a landing gear, wires"},
        "target_margin": {"type": "number", "minimum": 0, "maximum": 0.5, "default": 0.1, "description": "The stability margin wanted, by the mean chord: the results say which added mass to move how far for it; changing it keeps the results current"}
    }, "additionalProperties": false})
}

/// A cooling study's values (mitcad#6431).
fn cooling() -> Value {
    let place = |what: &str| {
        json!({
            "name": text("Its name, no other fan's or vent's of the study"),
            "face": text(what),
            "occurrence": text("The placement of the face's body when the study has it in several (O1/O4); left out: the first")
        })
    };
    let mut fan =
        place("The flat face it blows through, by name; what lies behind it in its body is opened");
    fan["curve"] = json!({"type": "array", "minItems": 2, "items": {"type": "array", "items": {"type": "number", "minimum": 0}, "minItems": 2, "maxItems": 2}, "description": "Its curve: rows of a flow (m³/h) and the pressure there (Pa), the flow rising, the pressure not; or study in its place"});
    fan["study"] = text("The fan study that gives the curve, in place of curve");
    fan["inward"] = json!({"type": "boolean", "default": false, "description": "It blows into the face, not out of it"});
    let mut vent =
        place("The flat face with the holes, by name; what lies behind it in its body is opened");
    vent["open"] = json!({"type": "number", "exclusiveMinimum": 0, "maximum": 1, "description": "The open share of the face"});
    json!({"type": "object", "description": "A cooling study's heat, air, fans and vents; the whole object replaces the study's, each value left out takes its default. The bodies conduct by their materials", "properties": {
        "ambient": {"type": "number", "default": 20, "description": "The temperature of the surrounding air and of the walls and things around (°C)"},
        "height": {"type": "number", "default": 0, "description": "The height above the sea (m), which thins the air"},
        "wind": {"type": "object", "description": "A steady wind; left out: still air, which rises by its own warmth", "properties": {
            "direction": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Where it blows to, in the design's coordinates; its length does not matter"},
            "speed": {"type": "number", "exclusiveMinimum": 0, "description": "m/s"}
        }, "required": ["direction", "speed"], "additionalProperties": false},
        "down": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "default": [0, 0, -1], "description": "Where things fall to, in the design's coordinates; warm air rises the other way"},
        "heat": {"type": "array", "description": "The bodies that are heated or held at a temperature; at least one is needed to solve", "items": {"type": "object", "properties": {
            "body": text("The body, by uid or name"),
            "occurrence": text("Its placement when the study has it in several (O1/O4); left out: each of them"),
            "power": number("The heat made evenly in it (W)"),
            "temperature": number("Held at this temperature (°C) in place of a heat")
        }, "required": ["body"], "additionalProperties": false}},
        "emissivities": {"type": "array", "description": "The share of a black surface's heat bodies radiate; a body left out has 0.2 when its material is a metal, else 0.9", "items": {"type": "object", "properties": {
            "body": text("The body, by uid or name"),
            "emissivity": {"type": "number", "minimum": 0, "maximum": 1, "description": "Bare metal 0.05 to 0.3, anodized or painted 0.8 to 0.95"}
        }, "required": ["body", "emissivity"], "additionalProperties": false}},
        "fans": {"type": "array", "items": {"type": "object", "properties": fan, "required": ["name", "face"], "additionalProperties": false}},
        "vents": {"type": "array", "items": {"type": "object", "properties": vent, "required": ["name", "face", "open"], "additionalProperties": false}},
        "detail": {"type": "string", "enum": ["quick", "normal", "fine"], "default": "normal", "description": "The cells across the bodies' middle dimension: 40, 64 or 100"},
        "cell_size": number("The cells' size at the bodies (mm) in place of the detail's; a gap between fins needs four")
    }, "additionalProperties": false})
}

/// A study's kinds (mitcad#3276, mitcad#3277, mitcad#3279, mitcad#3281,
/// mitcad#5986, mitcad#6074, mitcad#6076, mitcad#6075, mitcad#6073,
/// mitcad#6150, mitcad#6433, mitcad#6432).
fn kind(description: &str) -> Value {
    let kinds: Vec<&str> = [
        "static",
        "modal",
        "buckling",
        "thermal",
        "thermal_stress",
        "nonlinear",
        "topology",
        "print_strength",
        "propeller",
        "wind_turbine",
        "fan",
        "airflow",
        "pump",
        "aerodynamics",
        "fatigue",
        "vibration",
        "drop",
        "cooling",
        "loudspeaker",
    ]
    .into_iter()
    // Without an unfinished one the program hides (mitcad#7998).
    .filter(|kind| !unfinished::study_kind_hidden(kind))
    .collect();
    json!({"type": "string", "enum": kinds, "description": description})
}

fn example_parts() -> Value {
    json!({
        "bodies": ["Body1"],
        "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -100]}],
        "mesh": {"max_size": 2.5}
    })
}

/// A simulation command's schema as [`super`] writes its own.
pub(super) fn spec(name: &str) -> Option<Value> {
    let with = |head: Value| {
        let mut example = head;
        for (field, value) in example_parts().as_object().into_iter().flatten() {
            example[field] = value.clone();
        }
        example
    };
    let mut spec = match name {
        "add_simulation_study" => {
            let mut properties = parts();
            properties.insert(
                "name".to_owned(),
                text("The study's name; left out: its type's next free name, Static1, Modal1, Thermal2 when Thermal1 exists"),
            );
            properties.insert(
                "kind".to_owned(),
                kind("The analysis (default static): linear static, modal, buckling, thermal, thermal stress, nonlinear, topology (Topology Optimization in the app), print strength, a propeller's performance, what a wind turbine's rotor takes from the wind, a fan's pressure over its flow (axial, ducted or a blower, with its housing), airflow: the flow of air, water or another fluid around the bodies (External Flow in the app), a pump impeller's performance, how a fixed-wing aircraft flies (aerodynamics; Aircraft in the app), the fatigue of a static study's bodies under repeated loads, the vibration of the bodies over a range of frequencies (a harmonic response or a random vibration), a drop (Drop Test in the app): the bodies fall on a floor or are struck by a ball, or the temperatures of bodies cooled by still or moving air"),
            );
            if !unfinished::is_hidden("loudspeaker") {
                let text = properties["kind"]["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                properties["kind"]["description"] = json!(format!(
                    "{text}; and a loudspeaker: the response of its box, the air and the walls inside it, the sound around it and its crossover"
                ));
            }
            json!({
                "description": "Adds a simulation study of bodies of the design: their supports, loads, load cases, material overrides and mesh and solver settings, kept with the design. One undo step that recomputes nothing. Result: name.",
                "properties": properties,
                "required": [],
                "examples": [with(json!({"cmd": "add_simulation_study", "name": "Bracket"}))]
            })
        }
        "edit_simulation_study" => {
            let mut properties = parts();
            properties.insert("name".to_owned(), text("The study"));
            properties.insert("new_name".to_owned(), text("Its new name"));
            properties.insert(
                "kind".to_owned(),
                kind("Another analysis; the study's parts must suit it"),
            );
            json!({
                "description": "Changes a simulation study: each part given replaces the study's. A body that bodies leaves out takes its own settings (its study material, mesh size, bolt and the like) off the study with it. One undo step (none when nothing changes). Result: name, and settings_off, the settings that went with their bodies.",
                "properties": properties,
                "required": ["name"],
                "examples": [with(json!({"cmd": "edit_simulation_study", "name": "Bracket"}))]
            })
        }
        "delete_simulation_study" => json!({
            "description": "Deletes a simulation study. One undo step.",
            "properties": {"name": text("The study")},
            "required": ["name"],
            "examples": [{"cmd": "delete_simulation_study", "name": "Bracket"}]
        }),
        "copy_simulation_study" => json!({
            "description": "Copies a simulation study (mitcad#5178): a new study with the same type, bodies, settings, materials, supports, loads, contacts and probes, without its mesh and results. One undo step. Result: name.",
            "properties": {
                "name": text("The study to copy"),
                "new_name": text("The copy's name; \"<name> Copy\" (numbered when taken) when left out")
            },
            "required": ["name"],
            "examples": [{"cmd": "copy_simulation_study", "name": "Bracket", "new_name": "Bracket thicker"}]
        }),
        "solve_simulation_study" => json!({
            "description": "Solves a simulation study once its check finds nothing (simulation_check): each body meshed by the analysis mesher (quadratic tetrahedra; a body that cannot be meshed is named with the reason), then solved by MitCad's solver for every load case. Result: study, from_cache, file, vtk, report, and the results in brief as simulation_results gives them (the mesh with each body's checks, the solver, per load case the largest displacement and von Mises stress, the lowest safety factor and the reactions). An external flow study (kind airflow) is not meshed: the fluid around its bodies is solved in cells until the drag settles, minutes on a GPU, and its result has the airflow part. Nor is a cooling study: its air is solved in cells until the temperatures settle, minutes to hours, and its result has the cooling part.",
            "properties": {
                "name": text("The study"),
                "cache": text("A results folder: current results are taken from it and new ones written to it (writes files)"),
                "vtk": text("A .vtu file to write a load case's results to (writes a file); an external flow or cooling study's .vtm file, its boxes of cells and its surface beside it"),
                "load_case": text("The VTK file's load case; the first when left out"),
                "time": number("The VTK file's time (s) in a thermal study over time (the last one solved when left out) or in a drop test (the highest stress of the whole time when left out)"),
                "report": text("An HTML file to write the study's report to: its set-up, mesh and results in millimeters, newtons and megapascals (writes a file)"),
                "gpu": json!({"type": "boolean", "default": true, "description": "Whether the solver may run on the GPU (a large model or an external flow, a GPU that computes); false: the CPU only"})
            },
            "required": ["name"],
            "examples": [{"cmd": "solve_simulation_study", "name": "Bracket"}]
        }),
        "find_simulation_contacts" => json!({
            "description": "Finds a simulation study's bonded contacts again (mitcad#3283): the faces of different bodies within the contact tolerance of each other, one row per pair of bodies that touch; rows added by hand are kept. One undo step (none when nothing changes). Result: contacts.",
            "properties": {"name": text("The study")},
            "required": ["name"],
            "examples": [{"cmd": "find_simulation_contacts", "name": "Bracket"}]
        }),
        "find_simulation_bolts" => json!({
            "description": "Finds a simulation study's bolts (mitcad#3355): each study body that is an inserted library fastener with a nominal diameter and length (M5x20) or has a modeled external thread, and whose shank passes through holes of at least two other study bodies, becomes a bolt body with its pretension section in the middle of the clamped body under the head and a proposed force preload (70 % of a property class 8.8 bolt's yield strength over its stress area); bolts added by hand stay, a found bolt keeps its name, preload and suppression. One undo step (none when nothing changes). Result: bolts.",
            "properties": {"name": text("The study")},
            "required": ["name"],
            "examples": [{"cmd": "find_simulation_bolts", "name": "Bracket"}]
        }),
        // A topology study's optimised shape made a body (mitcad#3281).
        "make_simulation_topology_body" => json!({
            "description": "Makes a topology optimization's shape a solid body of the design: its current results' densities as a surface at the threshold, smoothed, added as a mesh body and converted to a solid (Convert Mesh, Faceted solid), which hides the mesh body. One undo step. Result: mesh_feature, feature, body, body_name, triangles, volume, dropped.",
            "properties": {
                "name": text("The topology optimization"),
                "threshold": number("The density of the shape's surface (0 to 1); the study's when left out"),
                "smoothing": {"type": "integer", "minimum": 0, "maximum": 200, "description": "Smoothing steps; the study's when left out"}
            },
            "required": ["name"],
            "examples": [{"cmd": "make_simulation_topology_body", "name": "Bracket"}]
        }),
        // A print strength study's optimised infill used (mitcad#6068).
        "use_simulation_infill" => json!({
            "description": "Uses a print strength study's optimized infill in the design: its own print values and the wall loops chosen go into its body's print settings, and the zones become the body's Infill Zones feature (infill_zones), or replace those of the one it has. Slicer 3MF exports write the zones as modifier volumes. Needs current results of a study with infill set. One undo step. Result: feature, feature_name, replaced, body, wall_loops, zones (density in %, share, triangles).",
            "properties": {"name": text("The print strength study")},
            "required": ["name"],
            "examples": [{"cmd": "use_simulation_infill", "name": "PrintStrength1"}]
        }),
        "use_simulation_cooling" => json!({
            "description": "Gives a thermal study the heat transfer coefficients a solved cooling study found: one convection for each face that gives heat to the air, on the bodies both studies have. What an earlier use of the same cooling study put in is replaced. One undo step. Result: study, conditions (the convections put in), replaced, faces, left_out (faces without one).",
            "properties": {
                "name": text("The cooling study; its results must be current"),
                "thermal": text("The thermal study that takes the convections"),
                "radiation": {"type": "boolean", "default": true, "description": "Whether what the faces radiate is counted in their coefficients; false: the air's part only, for a thermal study with radiation of its own"}
            },
            "required": ["name", "thermal"],
            "examples": [{"cmd": "use_simulation_cooling", "name": "Cooling1", "thermal": "Thermal1"}]
        }),
        _ => return None,
    };
    // Only a loudspeaker study solves in parts (mitcad#7998).
    if name == "solve_simulation_study" && !unfinished::is_hidden("loudspeaker") {
        spec["properties"]["stop_after"] = number(
            "Seconds after which the radiation of a loudspeaker study ends at its next solved frequency (stopped true, solved of wanted); the next solve goes on from there. loudspeaker_estimate tells how long the whole takes",
        );
    }
    Some(spec)
}
