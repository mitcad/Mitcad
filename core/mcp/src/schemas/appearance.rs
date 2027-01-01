// SPDX-License-Identifier: MIT
//! The JSON Schemas of the appearance, render and material commands
//! (mitcad#1918): the document's appearances, render settings and lights,
//! the bodies' and faces' looks (`core/model-api/src/lib.rs`, with
//! `AppearanceChange` and `RenderSettingsChange` of `core/model-base`) and
//! the materials (`core/model-api/src/materials.rs`, `MaterialChange` of
//! `core/model-leaves/src/material.rs`), written as [`super`] writes the others.

use serde_json::{Value, json};

use super::{choice, flag, id, ids, number, object, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "set_body_material",
    "set_body_appearance",
    "set_face_appearance",
    "clear_face_appearances",
    "create_appearance",
    "edit_appearance",
    "delete_appearance",
    "set_render_settings",
    "reset_render_settings",
    "add_render_light",
    "edit_render_light",
    "delete_render_light",
    "add_render_shot",
    "edit_render_shot",
    "delete_render_shot",
    "create_material",
    "edit_material",
    "delete_material",
    "set_component_material",
    "merge_materials",
    "import_materials",
    "create_dataset_materials",
    // A texture set fetched for a library appearance (mitcad#4092).
    "embed_library_texture",
    // An appearance that follows a feature's faces (mitcad#5754).
    "set_feature_appearance",
    // The relief of a body's appearances in the 3D print (mitcad#6169).
    "set_print_appearance",
];

/// A body, `F<n>.b<n>`.
fn body(description: &str) -> Value {
    json!({"type": "string", "pattern": "^F(0|[1-9][0-9]*)\\.b(0|[1-9][0-9]*)$", "description": description})
}

/// An sRGB colour, each component in [0, 1].
fn color(description: &str) -> Value {
    json!({"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number", "minimum": 0, "maximum": 1},
           "description": format!("{description}: sRGB [r, g, b], each in [0, 1]")})
}

/// A value in [0, 1].
fn unit(description: &str) -> Value {
    json!({"type": "number", "minimum": 0, "maximum": 1, "description": description})
}

/// A binding's expression (Bindings, mitcad#800).
fn expression(description: &str) -> Value {
    json!({"type": "string", "description": format!("Instead of {description}: an expression whose text names it, which it then follows (model_reference {{\"section\": \"Bindings: values from expressions\"}}); \"\" removes it")})
}

/// The libraries an item is taken from, and those a command writes in.
const READ: &[&str] = &["base", "user", "project"];
const WRITTEN: &[&str] = &["user", "project"];

/// The ways a texture is put onto a body, as the model writes its
/// `Projection` (`core/model-base/src/appearance.rs`; mitcad#5361: every
/// one it takes, `grain` too).
const PROJECTIONS: &[&str] = &["box", "planar", "uv", "grain", "rings"];

fn project() -> Value {
    text("The project's folder, when the design is in one (the project library's place)")
}

/// What a material or profile starts from.
fn based_on(description: &str) -> Value {
    json!({
        "description": format!("{description}: an id of the design's (or a built-in one), or a library's item {{\"library\": \"base\" | \"user\" | \"project\", \"id\"}} (Duplicate)"),
        "oneOf": [
            {"type": "string"},
            {"type": "object", "properties": {"library": {"type": "string"}, "id": {"type": "string"}}, "required": ["library", "id"], "additionalProperties": false}
        ]
    })
}

/// A material's or an appearance's class.
fn class(description: &str) -> Value {
    json!({"type": "string", "enum": ["metal", "plastic", "fdm_plastic", "resin", "wood", "other"], "description": description})
}

/// A texture of an appearance.
fn texture() -> Value {
    json!({
        "type": ["object", "null"],
        "description": "The texture, or null for none: an image repeated over the body (path, or data: the image's bytes as base64 with path the file's name), size [width, height] in mm (default [100, 100]), rotation (radians), projection, and the set's other maps (normal, roughness, metalness, occlusion, displacement: each {path or data, channel, factor}; the displacement map's amount in mm, default 0.5), source, and tint (a color multiplying the image's); path may be left out when another map has an image",
        "properties": {
            "path": text("The base color image file, relative to the design file's folder or absolute; with data, the name of the file the image came from; left out: no base color image"),
            "data": text("The image's bytes as base64 (embedded: no file is read)"),
            "size": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "One repeat of the image on the body, [width, height] in mm"},
            "rotation": number("The image's rotation, radians"),
            "projection": choice(PROJECTIONS, "How it is put onto a body: box (from the three axes, the default), planar (along Z), uv (the body's own texture coordinates), grain (along each face's grain: each face from a plane of its own, the image's width along the face's longest side, as the built-in woods and panels lay it), rings (around the body's grain direction, set_body_grain, else its Z axis: the image's width round the axis, its height along a cylinder's side and outward on its ends, as the built-in turned metals lay it)"),
            "normal": object("The normal map"),
            "roughness": object("The roughness map"),
            "metalness": object("The metalness map"),
            "occlusion": object("The occlusion map"),
            "displacement": object("A gray height map rendered as surface relief: {path or data, amount (mm, white above black, default 0.5)}"),
            "source": object("Where the set came from: {id, asset, resolution, license, url}"),
            "tint": color("A color that multiplies the base color image's (default white: the image as it is), so one image gives several colors, for example a darker wood")
        }
    })
}

/// The fields of `create_appearance` and `edit_appearance`.
fn appearance_fields() -> Value {
    json!({
        "id": {"type": "string", "pattern": "^[A-Za-z0-9_-]+$", "description": "create: its id (letters, digits, _ and -; the next free custom<n> when left out); edit: the appearance changed (needed: the API refuses an edit without it)"},
        "based_on": text("create_appearance only: the library or document appearance whose parameters it starts from (the defaults without it)"),
        "name": text("Its name (Appearance<n> when left out)"),
        "base_color": color("The base color"),
        "metalness": unit("Metalness, 0 to 1"),
        "roughness": unit("Roughness, 0 to 1"),
        "specular": unit("Specular, 0 to 1"),
        "transmission": unit("Transmission (see-through like glass), 0 to 1"),
        "ior": {"type": "number", "minimum": 1, "maximum": 5, "description": "The index of refraction, 1 to 5"},
        "coat": unit("Clear coat, 0 to 1"),
        "coat_roughness": unit("The clear coat's roughness, 0 to 1"),
        "emission": {"type": "number", "minimum": 0, "maximum": 1000, "description": "Emitted light, 0 to 1000"},
        "emission_color": color("The emitted light's color"),
        "opacity": unit("Opacity, 0 to 1"),
        "filament_rgba": {"type": "boolean", "description": "Whether a Bambu-family slicer gets the filament's color with the opacity as its alpha (#RRGGBBAA); an imported #RRGGBBAA filament color sets it. Left out: as it is (false for a new one: #RRGGBB)"},
        "texture": texture(),
        "class": {"type": ["string", "null"], "enum": ["metal", "plastic", "fdm_plastic", "resin", "wood", "other", null], "description": "Its class; null or other: none"}
    })
}

/// A render settings section: the fields given change, a field's null
/// gives it its default.
fn section(description: &str, properties: Value) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}; the fields given change, null gives a field its default"),
        "properties": properties,
        "additionalProperties": false
    })
}

/// A light's fields, all optional.
fn light_fields(id_description: &str) -> Value {
    json!({
        "id": text(id_description),
        "name": text("Its name (Light<n> when left out)"),
        "type": choice(&["point", "spot", "area", "sun"], "Its kind (point, the default): sets the default power"),
        "enabled": flag(true, "Off: kept but not lighting"),
        "space": choice(&["world", "camera"], "Where position and direction are given: in the design (world, the default) or relative to the camera, following the view"),
        "position": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}, "description": "Where the light is, mm (not for sun)"},
        "direction": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}, "description": "Where it shines (spot, area, sun), a vector"},
        "color": color("Its color"),
        "power": number("Point, spot, area: watts; sun: W/m² where it falls straight"),
        "size": number("Point, spot: the ball's diameter (0: hard shadows); area: the rectangle's width or the disc's diameter, mm"),
        "size_y": number("Area: the rectangle's height, mm"),
        "shape": choice(&["rectangle", "disc"], "Area: a rectangle or a disc"),
        "spot_angle": number("Spot: the cone's full angle, radians"),
        "spot_blend": unit("Spot: how softly the cone's edge fades, 0 (sharp) to 1"),
        "angle": number("Sun: the angular diameter of the sun's disc, radians (0: sharp shadows)")
    })
}

/// The fields of a render shot (mitcad#2013).
fn shot_fields(id_description: &str) -> Value {
    let point = |description: &str| json!({"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}, "description": description});
    json!({
        "id": text(id_description),
        "name": text("Its name, unique among the shots (Shot<n> when left out)"),
        "eye": point("Where the camera is, mm"),
        "target": point("The point it looks at, mm"),
        "up": point("Upwards in the image, a vector not along the line of sight"),
        "perspective": flag(true, "A perspective projection; orthographic when false"),
        "height": number("How much of the design the image shows: its height at the target, mm"),
        // A Display State chosen without applying it (mitcad#5538).
        "display_state": {"type": ["string", "null"], "description": "The display state whose bodies the image shows, by name, without applying it; null or left out: the bodies the design shows"}
    })
}

/// A material's rubber law (mitcad#6434).
fn rubber() -> Value {
    let stress = |text: &str| json!({"type": "number", "description": text});
    json!({
        "type": ["object", "null"],
        "description": "The law of a rubber or a TPU, which nonlinear studies follow; the whole object replaces the material's, null takes it away. Give one of: the law's constants, curve, shore_a. The rubber_fit query tries values and gives the fit. MitCad brings no rubber values",
        "properties": {
            "law": {"type": "string", "enum": ["neo_hookean", "mooney_rivlin", "yeoh"], "default": "neo_hookean", "description": "neo_hookean takes c10, mooney_rivlin c10 and c01, yeoh c10, c20 and c30"},
            "c10": stress("MPa"),
            "c01": stress("MPa"),
            "c20": stress("MPa"),
            "c30": stress("MPa"),
            "curve": {"type": "array", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "A tensile test's [stretch, nominal stress in MPa] points the constants are fitted to: the stretch is the length over the undeformed length (2: twice as long), the stress the force over the undeformed section"},
            "shore_a": {"type": "number", "minimum": 20, "maximum": 95, "description": "The Shore A hardness: only a rough neo-Hookean estimate of the stiffness"},
            "bulk_modulus": stress("MPa; left out: from Poisson's ratio when it is below 0.5, else 2000"),
            "max_stretch": {"type": "number", "exclusiveMinimum": 1, "description": "The largest stretch typed constants hold for; the results warn past it"}
        },
        "additionalProperties": false
    })
}

/// How a material is machined (mitcad#7215).
fn machining() -> Value {
    let number = |description: &str| json!({"type": ["number", "null"], "exclusiveMinimum": 0, "description": description});
    json!({
        "type": ["object", "null"],
        "description": "How it is cut (null: not set): what it cuts like, and cutting values of its own, which go over the shop's and MitCad's",
        "properties": {
            "group": {"type": ["string", "null"], "enum": ["steel_1040", "steel_4140", "stainless_304", "stainless_316", "aluminium_6061", "aluminium_7075", "brass_c360", "copper_c110", "plastic", "softwood", "hardwood", "mdf", "plywood", "titanium_6al4v", "cast_iron_gray", null], "description": "What it cuts like; null: not set"},
            "numbers": {
                "type": ["object", "null"],
                "description": "Its own values; one that is null or left out in a change is cleared or kept, null for all clears them",
                "properties": {
                    "carbide_vc": number("Carbide end mills' cutting speed, m/min"),
                    "carbide_fz10": number("Carbide end mills' feed per tooth at 10 mm, mm"),
                    "hss_vc": number("HSS end mills' cutting speed, m/min"),
                    "hss_fz10": number("HSS end mills' feed per tooth at 10 mm, mm"),
                    "carbide_drill_vc": number("Carbide drills' cutting speed, m/min"),
                    "carbide_drill_f10": number("Carbide drills' feed per turn at 10 mm, mm"),
                    "hss_drill_vc": number("HSS drills' cutting speed, m/min"),
                    "hss_drill_f10": number("HSS drills' feed per turn at 10 mm, mm"),
                    "tap_vc": number("Taps' cutting speed, m/min")
                },
                "additionalProperties": false
            }
        },
        "additionalProperties": false
    })
}

/// The fields of `create_material` and `edit_material`.
fn material_fields() -> Value {
    json!({
        "id": text("create: its id (the next free custom<n> when left out); edit: the material changed (needed: the API refuses an edit without it)"),
        "name": text("Its name (Material <n> when left out on create)"),
        "density": number("Density, g/cm³"),
        "appearance": {"type": ["string", "null"], "description": "Its default appearance's id (null: none)"},
        "appearances": ids("Every appearance it offers, in order, in the place of its list"),
        "filament": object("Print Filament values by key in the key map's JSON form (model_reference {\"query\": \"print_keys\"}); in edit_material a key's null removes it"),
        "based_on": based_on("create_material only: the material whose fields it starts from"),
        "class": class("Its class"),
        "sheet_process": {"type": ["string", "null"], "enum": ["metal", "board", "laser_sheet", null], "description": "The sheet process its sheet parts default to (mitcad#1939); null: its class's"},
        "machining": machining(),
        "version": {"type": ["integer", "null"], "minimum": 0, "description": "The library version it was copied at (null: none)"},
        "origin": {"type": ["object", "null"], "description": "The library item it was copied from, {library, id, version, declined} (null: none)"},
        "library": choice(WRITTEN, "user or project: the command works on that library's item instead of the design's material (base is read-only)"),
        "project": project(),
        "slicer": object("A slicer's own keys by slicer id ({\"<slicer>\": {\"<key>\": value}}); a key's null removes it"),
        "variants": {"type": "array", "items": {"type": "object", "properties": {"printer": {"type": "string"}, "nozzle": {"type": "number"}, "filament": {"type": "object"}, "slicer": {"type": "object"}}, "required": ["printer"], "additionalProperties": false}, "description": "Every variant (values for one printer and nozzle), in the place of those it has"},
        "variant": {"type": "object", "properties": {"printer": {"type": "string"}, "nozzle": {"type": "number"}, "filament": {"type": "object"}, "remove": {"type": "boolean"}}, "required": ["printer"], "additionalProperties": false, "description": "One variant set (made when missing; a filament key's null removed) or removed (remove: true), after variants"},
        "properties": {"type": "object", "properties": {"youngs_modulus": {"type": ["number", "null"]}, "poissons_ratio": {"type": ["number", "null"]}, "yield_strength": {"type": ["number", "null"]}, "tensile_strength": {"type": ["number", "null"]}, "elongation": {"type": ["number", "null"], "description": "Elongation at break, %"}, "tensile_strength_xy": {"type": ["number", "null"], "description": "A printed part's tensile strength along its layers, MPa (a print strength study takes it before tensile_strength, the raw plastic's)"}, "tensile_strength_z": {"type": ["number", "null"], "description": "A printed part's tensile strength across its layers, MPa"}, "youngs_modulus_z": {"type": ["number", "null"], "description": "A printed part's Young's modulus across its layers, MPa"},"max_service_temperature": {"type": ["number", "null"]}, "thermal_expansion": {"type": ["number", "null"]}, "thermal_conductivity": {"type": ["number", "null"]}, "specific_heat": {"type": ["number", "null"], "description": "Specific heat capacity, J/(kg*K)"}, "loss_factor": {"type": ["number", "null"], "description": "Loss factor of a swing, twice its share of critical damping: above 0, at most 1"},"stress_strain_curve": {"type": ["array", "null"], "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "[strain, true stress in MPa] points from the yield point on; null or [] takes it away"}, "endurance_limit": {"type": ["number", "null"], "description": "Endurance limit of a smooth specimen, fully reversed, MPa"}, "sn_curve": {"type": ["array", "null"], "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "[cycles, fully reversed stress amplitude in MPa] points of a smooth specimen, for fatigue studies; null or [] takes it away"}, "rubber": rubber()}, "additionalProperties": false, "description": "Mechanical and thermal properties given (a null takes one away; model_reference {\"section\": \"Material properties\"})"},
        "reference": {"type": ["object", "null"], "properties": {"source": {"type": "string"}, "material": {"type": "string"}, "grade": {"type": "string"}, "revision": {"type": "string"}}, "required": ["source"], "description": "Where its values came from (null takes it away)"},
        "dataset": text("create_material only: the bundled material dataset's entry it starts from (aluminum/6061/t6)")
    })
}

/// A command's schema (fields without `cmd`).
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_body_material" => json!({
            "description": "Sets a body's material, from the design or a library, with its appearance or keeping the body's.",
            "properties": {
                "uid": body("The body"),
                "material": {"type": ["string", "null"], "description": "A built-in or design material's id (with library: that library's item); null: its component's default"},
                "appearance": choice(&["replace", "keep"], "replace: the material's appearance becomes the body's; keep: the body keeps its own; left out: replace unless set by hand"),
                "appearance_id": text("Instead of appearance: one of the material's appearances for the body (one it does not offer yet joins its list)"),
                "library": choice(READ, "The material is that library's item, copied into the design (or its copy reused) in the same undo step"),
                "project": project(),
                "expression": expression("material")
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_body_material", "uid": "F2.b0", "material": "pla"},
                         {"cmd": "set_body_material", "uid": "F2.b0", "material": null, "appearance": "keep"}]
        }),
        "set_body_appearance" => json!({
            "description": "Sets a body's appearance (an appearance outside its material's list joins it).",
            "properties": {
                "uid": body("The body"),
                "appearance": {"type": ["string", "null"], "description": "An appearance of the library or the document by id; null or left out: the default look"},
                "expression": expression("appearance")
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "paint_black"}]
        }),
        "set_face_appearance" => json!({
            "description": "Sets the appearance of faces of a body.",
            "properties": {
                "uid": body("The body"),
                "faces": ids("The faces' topological names at the marker (F2:side(c1[c4,c2]))"),
                "appearance": {"type": ["string", "null"], "description": "An appearance's id; null or left out: the faces show the body's again (and lose their filament material)"},
                "expression": expression("appearance"),
                "filament_material": {"type": ["string", "null"], "description": "The material the faces print in, in their appearance's color, in a slicer's project (a material id, given with appearance); null: the body's material again; left out: each face keeps its own. The bodies query lists it in face_appearances"}
            },
            "required": ["uid", "faces"],
            "examples": [
                {"cmd": "set_face_appearance", "uid": "F2.b0", "faces": ["F2:top"], "appearance": "paint_red"},
                {"cmd": "set_face_appearance", "uid": "F2.b0", "faces": ["F2:top"], "appearance": "pla_yellow", "filament_material": "pla_translucent"}
            ]
        }),
        "clear_face_appearances" => json!({
            "description": "Takes every face appearance of a body away.",
            "properties": {"uid": body("The body")},
            "required": ["uid"],
            "examples": [{"cmd": "clear_face_appearances", "uid": "F2.b0"}]
        }),
        "create_appearance" => json!({
            "description": "Adds an appearance to the document; the fields given set its parameters, the others are those of based_on or the defaults. Result: id.",
            "properties": appearance_fields(),
            "required": [],
            "examples": [{"cmd": "create_appearance", "id": "red_gloss", "name": "Red gloss", "base_color": [0.8, 0.05, 0.05], "roughness": 0.2}],
            "restrictions": ["MCP refuses a texture (or texture map) read from a file (path without data): give the image as data (base64)."]
        }),
        "edit_appearance" => json!({
            "description": "Changes the given parameters of a document appearance (id).",
            "properties": appearance_fields(),
            "required": [],
            "examples": [{"cmd": "edit_appearance", "id": "red_gloss", "roughness": 0.4, "texture": null}],
            "restrictions": ["id is needed.", "MCP refuses a texture (or texture map) read from a file (path without data): give the image as data (base64)."]
        }),
        "delete_appearance" => json!({
            "description": "Deletes a document appearance; bodies and faces that used it get the default look. Result: bodies, faces.",
            "properties": {"id": id("The appearance")},
            "required": ["id"],
            "examples": [{"cmd": "delete_appearance", "id": "red_gloss"}]
        }),
        "set_render_settings" => json!({
            "description": "Changes the given fields of the render settings, per section. Result: changed.",
            "properties": {
                "environment": section("The light around the design", json!({
                    "preset": choice(&["studio", "studio_white", "studio_dark", "outdoor", "image"], "The lighting"),
                    "strength": number("Its strength (at most 100)"),
                    "rotation": number("Its rotation about Z, radians"),
                    "sun_elevation": number("outdoor: the sun's elevation, radians"),
                    "sun_azimuth": number("outdoor: the sun's azimuth, radians"),
                    "image": {"type": ["string", "null"], "description": "image: the HDR image file"}
                })),
                "background": section("What the render shows behind the bodies", json!({
                    "mode": choice(&["view", "color", "environment"], "The view's background, a color, or the environment"),
                    "color": color("color: the color")
                })),
                "ground": section("The ground under the design", json!({
                    "shadows": {"type": "boolean", "description": "Shadows on the ground"},
                    "reflections": {"type": "boolean", "description": "Reflections on the ground"},
                    "height": {"type": ["number", "null"], "description": "The ground's height, mm (null: under the design)"}
                })),
                "film": section("The exposure", json!({
                    "exposure": number("Exposure in stops (-10 to 10)"),
                    "view_transform": choice(&["standard", "filmic", "neutral"], "How light becomes colors")
                })),
                "output": section("The image", json!({
                    "width": {"type": "integer", "description": "Width in pixels"},
                    "height": {"type": "integer", "description": "fixed: height in pixels"},
                    "aspect": choice(&["view", "fixed"], "The view's aspect or width x height"),
                    "samples": {"type": "integer", "description": "Samples per pixel"},
                    "time_limit": number("A time limit in seconds"),
                    "denoise": {"type": "boolean", "description": "Denoise"},
                    "transparent": {"type": "boolean", "description": "A transparent background"},
                    "format": choice(&["png", "png16", "jpeg", "exr"], "The file's format"),
                    "quality": {"type": "integer", "description": "jpeg: its quality"}
                }))
            },
            "required": [],
            "examples": [{"cmd": "set_render_settings", "film": {"exposure": 0.5, "view_transform": "filmic"}, "background": {"mode": "color", "color": [1, 1, 1]}}],
            "restrictions": ["MCP refuses environment.image (an image file read)."]
        }),
        "reset_render_settings" => json!({
            "description": "Gives the render settings their defaults. Result: changed.",
            "properties": {},
            "required": [],
            "examples": [{"cmd": "reset_render_settings"}]
        }),
        "add_render_light" => json!({
            "description": "Adds a light of the render settings with the fields given (all optional). Result: id.",
            "properties": light_fields("Its id (the next free light<n> when left out)"),
            "required": [],
            "examples": [{"cmd": "add_render_light", "type": "spot", "position": [0, 0, 300], "direction": [0, 0, -1], "power": 10}]
        }),
        "edit_render_light" => json!({
            "description": "Changes the given fields of a light (null: the field's default). Result: changed.",
            "properties": light_fields("The light (light1); needed"),
            "required": ["id"],
            "examples": [{"cmd": "edit_render_light", "id": "light1", "power": 20, "enabled": false}]
        }),
        "delete_render_light" => json!({
            "description": "Deletes a light of the render settings.",
            "properties": {"id": id("The light (light1)")},
            "required": ["id"],
            "examples": [{"cmd": "delete_render_light", "id": "light1"}]
        }),
        "add_render_shot" => json!({
            "description": "Adds a shot of the Render workspace: a named camera an image is rendered through. Result: id.",
            "properties": shot_fields("Its id (the next free shot<n> when left out)"),
            "required": [],
            "examples": [{"cmd": "add_render_shot", "name": "Hero", "eye": [300, -300, 200], "target": [0, 0, 0], "up": [0, 0, 1], "perspective": true, "height": 120}]
        }),
        "edit_render_shot" => json!({
            "description": "Changes the given fields of a shot: name renames it, the camera's fields move it (null: the field's default). Result: changed.",
            "properties": shot_fields("The shot (shot1); needed"),
            "required": ["id"],
            "examples": [{"cmd": "edit_render_shot", "id": "shot1", "name": "Front"}]
        }),
        "delete_render_shot" => json!({
            "description": "Deletes a shot of the Render workspace.",
            "properties": {"id": id("The shot (shot1)")},
            "required": ["id"],
            "examples": [{"cmd": "delete_render_shot", "id": "shot1"}]
        }),
        "create_material" => json!({
            "description": "Adds a material to the design (or, with library, to that library). Result: id (with library also library, version, path, warnings).",
            "properties": material_fields(),
            "required": [],
            "examples": [{"cmd": "create_material", "name": "Walnut", "density": 0.65, "class": "wood"},
                         {"cmd": "create_material", "dataset": "aluminum/6061/t6"}]
        }),
        "edit_material" => json!({
            "description": "Changes the given fields of the design's material (or, with library, that library's item). Result: {} (with library: version, path, warnings).",
            "properties": material_fields(),
            "required": [],
            "examples": [{"cmd": "edit_material", "id": "custom1", "density": 1.24, "appearance": null}],
            "restrictions": ["id is needed; dataset and based_on are refused."]
        }),
        "delete_material" => json!({
            "description": "Deletes the design's material (or, with library, that library's item). Result: bodies and components that named it (with library: path, kept, removed).",
            "properties": {
                "id": id("The material"),
                "library": choice(WRITTEN, "user or project: that library's item is deleted"),
                "project": project()
            },
            "required": ["id"],
            "examples": [{"cmd": "delete_material", "id": "custom1"}]
        }),
        "set_component_material" => json!({
            "description": "Sets a component's default material for its bodies without one of their own.",
            "properties": {
                "component": id("The component by uid (C0 the root) or name"),
                "material": {"type": ["string", "null"], "description": "A material's id (with library: that library's item); null or left out: none of its own"},
                "appearance_id": text("One of the material's appearances for its bodies without one of their own; left out: the material's default"),
                "library": choice(READ, "The material is that library's item, copied into the design (or its copy reused) in the same undo step"),
                "project": project()
            },
            "required": ["component"],
            "examples": [{"cmd": "set_component_material", "component": "C0", "material": "pla"}]
        }),
        "merge_materials" => json!({
            "description": "Merges one filament's separate materials into one with variants: the first takes the others. Result: id, warnings.",
            "properties": {
                "ids": {"type": "array", "minItems": 2, "items": {"type": "string"}, "description": "The materials, two or more: the first takes the others"},
                "library": choice(WRITTEN, "user or project: that library's items are merged"),
                "project": project()
            },
            "required": ["ids"],
            "examples": [{"cmd": "merge_materials", "ids": ["custom1", "custom2"]}]
        }),
        "import_materials" => json!({
            "description": "Imports materials from a JSON or CSV file's text as one undo step. Result: added, replaced, kept, conflicts, errors.",
            "properties": {
                "text": text("The file's text (the application reads the file)"),
                "format": choice(&["json", "csv"], "The file's format"),
                "conflict": choice(&["keep", "replace", "keep_both", "ask"], "On a name that is there already: keep (the default), replace, keep_both, or ask (nothing imported, conflicts named)"),
                "library": choice(WRITTEN, "user or project: into that library; the design when left out"),
                "project": project()
            },
            "required": ["text", "format"],
            "examples": [{"cmd": "import_materials", "text": "name,density [g/cm3]\nWalnut,0.65\n", "format": "csv"}]
        }),
        "create_dataset_materials" => json!({
            "description": "Adds a material of each of several entries of the bundled material dataset, one undo step; a name there already is skipped. Result: added, skipped.",
            "properties": {
                "entries": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The entries' ids (wood/walnut, panel/plywood_pine)"},
                "library": choice(WRITTEN, "user or project: into that library; the design when left out"),
                "project": project()
            },
            "required": ["entries"],
            "examples": [{"cmd": "create_dataset_materials", "entries": ["wood/walnut"]}]
        }),
        "embed_library_texture" => json!({
            "description": "Embeds a texture set in the design for a library appearance: the look then shows that texture in this design, which keeps it. Every image is embedded (data, or embedded with image_sha256 of an image the design has). No undo step: undo keeps it; the design is modified until saved. null takes it away. Result: changed.",
            "properties": {
                "appearance": id("The library appearance (the appearances query lists its online_texture)"),
                "texture": texture()
            },
            "required": ["appearance"],
            "examples": [{"cmd": "embed_library_texture", "appearance": "wood_walnut", "texture": null}]
        }),
        "set_feature_appearance" => json!({
            "description": "Gives features an appearance that follows their faces: the faces each feature makes or changes at the timeline marker (as the feature_faces query lists them) show it, found again after every edit; a face's own appearance still comes first. One undo step.",
            "properties": {
                "features": {"type": "array", "minItems": 1, "items": {"type": "string", "pattern": "^F(0|[1-9][0-9]*)$"}, "description": "The features (F7)"},
                "appearance": {"type": ["string", "null"], "description": "An appearance's id; null or left out: the features' faces no longer follow one (Default)"}
            },
            "required": ["features"],
            "examples": [{"cmd": "set_feature_appearance", "features": ["F4"], "appearance": "paint_red"}]
        }),
        "set_print_appearance" => json!({
            "description": "Gives a solid body a print appearance: the height images of its faces' appearances come into the 3D print as relief, outwards from planes and cylinders. It is kept with the body; the body's shape, volume and drawings stay as they are, and only an export with print_textures writes the relief. The print_appearance query tells what a setting does on each face first. One undo step. Result: print_appearance (the setting in force, null without one).",
            "properties": {
                "uid": body("The solid body"),
                "setting": {"type": ["object", "null"], "properties": {
                    "depth": {"type": "number", "minimum": 0, "maximum": 20, "description": "How far the height image's white stands above its black, mm; 0 takes the relief away"},
                    "detail": {"type": "number", "minimum": 0.05, "maximum": 10, "default": 0.4, "description": "The step of the triangles' grid, mm"},
                    "scope": {"type": "string", "enum": ["all_but", "only"], "default": "all_but", "description": "all_but: every face of the body but those in faces, also faces made later; only: those in faces"},
                    "faces": {"type": "array", "items": {"type": "string"}, "description": "Faces of the body by their topological names"},
                    "exclude": {"type": "array", "items": {"type": "string", "enum": ["holes", "threads", "machine_elements", "fits_and_joints", "print_bed_face", "fillets_and_chamfers", "emboss"]}, "description": "Kinds of faces that stay smooth; left out: the first five"}
                }, "required": ["depth"], "description": "The print appearance; null or left out takes the body's own away"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_print_appearance", "uid": "F2.b0", "setting": {"depth": 0.6}},
                         {"cmd": "set_print_appearance", "uid": "F2.b0", "setting": {"depth": 0.4, "detail": 0.3, "faces": ["F2:end(r{c1})"], "exclude": ["holes", "threads", "emboss"]}},
                         {"cmd": "set_print_appearance", "uid": "F2.b0", "setting": null}]
        }),
        _ => return None,
    };
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::appearance::Projection;

    /// Every `Projection` the model takes. The match has no wildcard, so a
    /// new one fails to compile here until it is listed.
    fn every_projection() -> Vec<Projection> {
        let all = vec![
            Projection::Box,
            Projection::Planar,
            Projection::Uv,
            Projection::Grain,
            Projection::Rings,
        ];
        for (index, projection) in all.iter().enumerate() {
            let listed_at = match projection {
                Projection::Box => 0,
                Projection::Planar => 1,
                Projection::Uv => 2,
                Projection::Grain => 3,
                Projection::Rings => 4,
            };
            assert_eq!(listed_at, index, "{projection:?}");
        }
        all
    }

    /// The texture's `projection` choice in a command's schema.
    fn projection_choice(command: &str, texture: &Value) -> Vec<String> {
        let choice = &texture["properties"]["projection"];
        let words = choice["enum"]
            .as_array()
            .unwrap_or_else(|| panic!("{command}: no projection choice"));
        let description = choice["description"].as_str().unwrap_or_default();
        words
            .iter()
            .map(|word| {
                let word = word.as_str().unwrap().to_string();
                // Each word is told in the description, so an agent learns
                // what it does.
                assert!(
                    description.contains(&format!("{word} (")),
                    "{command}: {word} is not described"
                );
                word
            })
            .collect()
    }

    // mitcad#5361: the schema offered box, planar and uv, but the model
    // takes grain too (the built-in woods and panels use it).
    #[test]
    fn texture_projection_lists_every_projection_the_model_takes() {
        let written: Vec<String> = every_projection()
            .into_iter()
            .map(|p| {
                serde_json::to_value(p)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert!(written.iter().any(|word| word == "grain"));
        for command in [
            "create_appearance",
            "edit_appearance",
            "embed_library_texture",
        ] {
            let spec = spec(command).unwrap_or_else(|| panic!("{command}"));
            let texture = &spec["properties"]["texture"];
            let offered = projection_choice(command, texture);
            assert_eq!(offered, written, "{command}");
            // Each word offered is one the model reads back.
            for word in &offered {
                let read: Projection = serde_json::from_value(Value::from(word.as_str()))
                    .unwrap_or_else(|e| panic!("{command}: {word}: {e}"));
                assert_eq!(
                    serde_json::to_value(read).unwrap(),
                    Value::from(word.as_str())
                );
            }
        }
    }
}
