// SPDX-License-Identifier: MIT
//! Commands and queries of components and occurrences (F6, see
//! `reference/assemblies.md`).

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::prelude::*;
use super::wing_structures::WingStructuresOps;
use mitcad_model::assembly::{Occurrence, from_rows, matrix_rows, matrix4};
use mitcad_model::features::OccurrencePath;
use mitcad_model::features::ValueInput;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{
    Document, FeatureFolderKind, FolderListKind, InsertOptions, OptionsOnce, VariantFamily,
};

/// `replace_component`'s `mount_setup` (mitcad#4374): a mounted
/// component's replacement without a mount setup set up later, or by these
/// picks on it.
enum ReplaceMountSetup {
    Later,
    Picks(Box<ReplaceMountPicks>),
}

/// The mount setup's picks on a replacement, as `build_mount_setup`'s.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplaceMountPicks {
    face: mitcad_model::features::GeomRef,
    holes: Vec<mitcad_model::features::GeomRef>,
    #[serde(default)]
    name: Option<String>,
}

/// A placement in a command: rows of a rotation and a translation (3 or 4
/// rows of 4 numbers), or a translation with an optional rotation about an
/// axis through the origin (applied first).
#[derive(Debug)]
pub(crate) enum TransformInput {
    Rows(Vec<Vec<f64>>),
    Parts(Parts),
}

/// Read by hand and not as an untagged enum, whose one error for every
/// refused value says nothing of what is wrong with it (mitcad#4403, as
/// mitcad#1732's `Refinement`): an array is the rows form and an object the
/// parts form, each refusal naming its field and the form it takes.
impl<'de> Deserialize<'de> for TransformInput {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_placement(deserializer, "transform")
    }
}

/// `pose_occurrence`'s `by` ([`TransformInput`]), whose refusals name `by`.
pub(crate) fn placement_by<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<TransformInput, D::Error> {
    read_placement(deserializer, "by")
}

fn read_placement<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
    field: &str,
) -> Result<TransformInput, D::Error> {
    let value = Value::deserialize(deserializer)?;
    TransformInput::from_value(&value, field).map_err(serde::de::Error::custom)
}

/// The forms of a placement, as its refusals name them.
const PLACEMENT_FORMS: &str =
    "3 or 4 rows of 4 numbers, or an object with translation and rotation";
const ROWS_FORM: &str = "3 or 4 rows of 4 numbers";
const TRANSLATION_FORM: &str = "3 numbers in millimeters";
const ROTATION_FORM: &str = "an object with axis and angle";
const AXIS_FORM: &str = "3 numbers, not all zero";
const ANGLE_FORM: &str = "a number in radians or an angle with its unit (\"90 deg\")";

impl TransformInput {
    /// The placement in `value`; a refusal names the field (`field`, then
    /// `field.rotation.angle` and so on) and the form it takes.
    fn from_value(value: &Value, field: &str) -> Result<Self, String> {
        match value {
            Value::Array(rows) => placement_rows(rows)
                .map(Self::Rows)
                .ok_or_else(|| format!("{field}: {ROWS_FORM}")),
            Value::Object(parts) => placement_parts(parts, field).map(Self::Parts),
            _ => Err(format!("{field}: {PLACEMENT_FORMS}")),
        }
    }
}

/// 3 or 4 rows of 4 numbers (what they make is checked by
/// [`TransformInput::transform`]).
fn placement_rows(rows: &[Value]) -> Option<Vec<Vec<f64>>> {
    if !(3..=4).contains(&rows.len()) {
        return None;
    }
    rows.iter()
        .map(|row| match row {
            Value::Array(numbers) if numbers.len() == 4 => {
                numbers.iter().map(Value::as_f64).collect()
            }
            _ => None,
        })
        .collect()
}

/// Exactly three numbers.
fn three_numbers(value: &Value) -> Option<[f64; 3]> {
    match value.as_array()?.as_slice() {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

fn placement_parts(parts: &Map<String, Value>, field: &str) -> Result<Parts, String> {
    let mut read = Parts {
        translation: [0.0; 3],
        rotation: None,
    };
    for (key, value) in parts {
        match key.as_str() {
            "translation" => {
                read.translation = three_numbers(value)
                    .ok_or_else(|| format!("{field}.translation: {TRANSLATION_FORM}"))?;
            }
            "rotation" => read.rotation = placement_rotation(value, &format!("{field}.rotation"))?,
            other => {
                return Err(format!(
                    "{field}: unknown field `{other}`; a placement is {PLACEMENT_FORMS}"
                ));
            }
        }
    }
    Ok(read)
}

/// A rotation's axis and angle; null is none.
fn placement_rotation(value: &Value, field: &str) -> Result<Option<Rotation>, String> {
    let fields = match value {
        Value::Null => return Ok(None),
        Value::Object(fields) => fields,
        _ => return Err(format!("{field}: {ROTATION_FORM}")),
    };
    if let Some(other) = fields.keys().find(|key| *key != "axis" && *key != "angle") {
        return Err(format!(
            "{field}: unknown field `{other}`; a rotation is {ROTATION_FORM}"
        ));
    }
    let axis = fields
        .get("axis")
        .and_then(three_numbers)
        .filter(|axis| Transform::rotation([0.0; 3], *axis, 0.0).is_some())
        .ok_or_else(|| format!("{field}.axis: {AXIS_FORM}"))?;
    let angle = match fields.get("angle") {
        Some(Value::Number(radians)) => radians.as_f64(),
        Some(Value::String(text)) => {
            Some(angle_text(text).map_err(|why| format!("{field}.angle: {why}; {ANGLE_FORM}"))?)
        }
        _ => None,
    }
    .ok_or_else(|| format!("{field}.angle: {ANGLE_FORM}"))?;
    Ok(Some(Rotation { axis, angle }))
}

/// An angle written with its unit (`"90 deg"`, `"1.5 rad"`, `"45 deg * 2"`)
/// in radians, evaluated once as a value field reads an angle with its
/// unit; it is not kept as a parameter, so it names none. A text without an
/// angle unit, or of another quantity, is refused.
fn angle_text(text: &str) -> Result<f64, String> {
    use mitcad_model::expr::{Dims, EvalContext, Expr};
    let shown = text.trim();
    let expression = Expr::parse(shown)
        .map_err(|e| format!("\u{201c}{shown}\u{201d} cannot be read: {}", e.message()))?;
    let quantity = expression.eval(&(), &EvalContext::default()).map_err(|e| {
        format!(
            "\u{201c}{shown}\u{201d} is not a value here: {}",
            e.message()
        )
    })?;
    if quantity.dims != Dims::ANGLE {
        return Err(if quantity.is_dimensionless() {
            format!("\u{201c}{shown}\u{201d} has no angle unit")
        } else {
            format!("\u{201c}{shown}\u{201d} is not an angle")
        });
    }
    if !quantity.value.is_finite() {
        return Err(format!("\u{201c}{shown}\u{201d} is not a finite angle"));
    }
    Ok(quantity.value)
}

/// An option's value in `insert_component`'s and
/// `set_component_parameters`' `parameters`: a number or an expression, or
/// a boolean option's true or false, written 1 or 0 as `configure` writes
/// it (mitcad#2691).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum OptionInput {
    Flag(bool),
    Value(ValueInput),
}

impl From<OptionInput> for ValueInput {
    fn from(input: OptionInput) -> Self {
        match input {
            OptionInput::Flag(on) => ValueInput::Name(if on { "1" } else { "0" }.to_owned()),
            OptionInput::Value(value) => value,
        }
    }
}

/// `insert_component`'s `parameters` ([`OptionInput`]); also the `form`
/// query's `values` (mitcad#2691).
pub(crate) fn option_values<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, ValueInput>>, D::Error> {
    let given: Option<BTreeMap<String, OptionInput>> = Option::deserialize(deserializer)?;
    Ok(given.map(|values| {
        values
            .into_iter()
            .map(|(option, value)| (option, value.into()))
            .collect()
    }))
}

/// `set_component_parameters`' `parameters` ([`OptionInput`]; null
/// removes a value); also the `form` query's with `component`.
pub(crate) fn changed_option_values<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Option<ValueInput>>, D::Error> {
    let given: BTreeMap<String, Option<OptionInput>> = BTreeMap::deserialize(deserializer)?;
    Ok(given
        .into_iter()
        .map(|(option, value)| (option, value.map(ValueInput::from)))
        .collect())
}

/// The parts form of a [`TransformInput`]: a translation (default 0) and an
/// optional rotation.
#[derive(Debug)]
pub(crate) struct Parts {
    translation: [f64; 3],
    rotation: Option<Rotation>,
}

#[derive(Debug)]
pub(crate) struct Rotation {
    axis: [f64; 3],
    /// Radians, right-handed.
    angle: f64,
}

impl TransformInput {
    pub(crate) fn transform(&self) -> Result<Transform, ApiError> {
        match self {
            Self::Rows(rows) => from_rows(rows).map_err(ApiError),
            Self::Parts(parts) => {
                let turn = match &parts.rotation {
                    Some(r) => Transform::rotation([0.0; 3], r.axis, r.angle)
                        .ok_or_else(|| ApiError("the rotation axis is zero".to_owned()))?,
                    None => Transform::IDENTITY,
                };
                Ok(Transform::translation(parts.translation).after(&turn))
            }
        }
    }
}

fn optional(input: Option<&TransformInput>) -> Result<Option<Transform>, ApiError> {
    input.map(TransformInput::transform).transpose()
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ComponentCommand {
        "create_component" => CreateComponent {
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            transform: Option<TransformInput>,
            #[serde(default = "yes")]
            activate: bool,
            /// Its design policy (mitcad#220): a preset name (a built-in
            /// preset, one the project's design policy stores, or the user's
            /// own, mitcad#5176) or settings over the general defaults; the
            /// general defaults when left out.
            #[serde(default)]
            policy: Option<Value>,
        },
        "components_from_bodies" => ComponentsFromBodies {
            bodies: Vec<BodyUid>,
        },
        "activate_component" => ActivateComponent {
            component: String,
            /// As the document opens (mitcad#426): no undo step, no new revision.
            #[serde(default)]
            opening: bool,
        },
        "rename_component" => RenameComponent {
            component: String,
            #[serde(default)]
            name: String,
            /// A text formula whose value is the name, which follows it
            /// (mitcad#3861), instead of `name`.
            #[serde(default)]
            formula: Option<String>,
        },
        "ground_occurrence" => GroundOccurrence {
            occurrence: String,
            #[serde(default = "yes")]
            grounded: bool,
        },
        "set_occurrence_visible" => SetOccurrenceVisible {
            occurrence: String,
            #[serde(default)]
            visible: Option<bool>,
            /// A condition the visibility follows instead (mitcad#800); ""
            /// removes it.
            #[serde(default)]
            expression: Option<String>,
        },
        "set_occurrence_transform" => SetOccurrenceTransform {
            occurrence: String,
            transform: TransformInput,
            #[serde(default)]
            capture: bool,
        },
        "copy_occurrence" => CopyOccurrence {
            occurrence: String,
            #[serde(default)]
            transform: Option<TransformInput>,
        },
        "paste_new" => PasteNew {
            occurrence: String,
            #[serde(default)]
            transform: Option<TransformInput>,
        },
        "delete_occurrence" => DeleteOccurrence {
            occurrence: String,
        },
        /// Ends one placement at the timeline marker (mitcad#8216).
        "remove_component" => RemoveComponent {
            /// The occurrence path from the root, by uids or names.
            occurrence: String,
        },
        "insert_component" => InsertComponent {
            /// A design file; or `library` (mitcad#64).
            #[serde(default)]
            path: Option<String>,
            // Boxed: the command enum stays small (clippy large_enum_variant).
            #[serde(default)]
            library: Option<Box<super::libraries::LibraryInput>>,
            #[serde(default = "yes")]
            link: bool,
            #[serde(default)]
            transform: Option<TransformInput>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            base: Option<String>,
            /// Placed by a mount frame (mitcad#525).
            #[serde(default)]
            mount: Option<Box<mitcad_model::MountInput>>,
            /// Linked with options (mitcad#801): values of the source's
            /// user parameters, expressions of this design's parameters;
            /// a boolean option's true or false is 1 or 0 (mitcad#2691).
            #[serde(default, deserialize_with = "option_values")]
            parameters: Option<BTreeMap<String, ValueInput>>,
            /// Linked in a configuration row of the design (mitcad#2695),
            /// with `parameters` or alone.
            #[serde(default)]
            config: Option<String>,
            /// Linked from outside the project (mitcad#1719): the file,
            /// and the designs it links outside too, are copied into the
            /// project's `parts/` folder first and the copy is linked.
            #[serde(default)]
            copy_into_project: bool,
            /// Linked parts of the design only (mitcad#2130): occurrence
            /// paths from its root and body uids of its root.
            #[serde(default)]
            parts: Option<mitcad_model::LinkPartsInput>,
            /// The new component's origin and joint origins shown
            /// (mitcad#3997); left out: hidden for a library component,
            /// shown for a design file's.
            #[serde(default)]
            show_origins: Option<bool>,
            /// An interactive insert (mitcad#5831): placed freely (no
            /// `mount`) in an active component with no occurrences yet, its
            /// occurrence is grounded as the base in the insert's undo step.
            #[serde(default)]
            ground_first: bool,
            /// A library component's threads modeled (mitcad#6716, Modeled
            /// Threads); thread data only when left out.
            #[serde(default)]
            modeled_threads: bool,
        },
        "update_links" => UpdateLinks {
            #[serde(default)]
            base: Option<String>,
        },
        // Moving an occurrence to another parent (mitcad#219).
        "reparent_occurrence" => ReparentOccurrence {
            /// Its path from the root.
            occurrence: String,
            /// The path of the new parent's occurrence; empty: the root.
            #[serde(default)]
            parent: String,
            /// Other occurrences of the same parent that go with it in the
            /// same step (mitcad#1847), by their paths from the root.
            #[serde(default)]
            with: Vec<String>,
        },
        // Options of an inserted component (mitcad#801).
        "set_component_parameters" => SetComponentParameters {
            /// Left out with `occurrence`: its component.
            #[serde(default)]
            component: Option<String>,
            /// {option: expression or number, or true or false for 1 or
            /// 0 (mitcad#2691)}; null removes the component's own value.
            #[serde(default, deserialize_with = "changed_option_values")]
            parameters: BTreeMap<String, Option<ValueInput>>,
            #[serde(default)]
            config: Option<String>,
            /// One occurrence of the component only (mitcad#2691): it
            /// moves to a component of the source in the new values.
            #[serde(default)]
            occurrence: Option<String>,
            /// A library component's threads modeled or thread data only
            /// (mitcad#6716); left out: as they are.
            #[serde(default)]
            modeled_threads: Option<bool>,
        },
        // Save Component as Design (mitcad#1057): the component written as
        // a design of its own, optionally replaced by a link to it.
        "save_component_as_design" => SaveComponentAsDesign {
            component: String,
            /// The design file to write.
            path: String,
            /// The component becomes a linked component of the file.
            #[serde(default)]
            replace: bool,
            /// The folder of this design's file (relative link paths).
            #[serde(default)]
            base: Option<String>,
        },
        // An occurrence drawn see-through with what it contains (mitcad#1093).
        "set_occurrence_transparent" => SetOccurrenceTransparent {
            occurrence: String,
            transparent: bool,
        },
        // A linked component shown by its envelope (mitcad#1271).
        "set_link_envelope" => SetLinkEnvelope {
            occurrence: String,
            /// The envelope, or the linked design's bodies again.
            #[serde(default = "yes")]
            envelope: bool,
            /// mm; left out: the size it, or another component of the
            /// file, is shown at, else 1 % of the design's diagonal, at
            /// least 5 mm.
            #[serde(default)]
            detail: Option<f64>,
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
            /// Every occurrence of its component (mitcad#1271); left out: only
            /// this occurrence (mitcad#1276).
            #[serde(default)]
            all: bool,
        },
        // Find Repeated Parts (mitcad#1277): a base feature's copies of one
        // body as occurrences of one component.
        "find_repeated_parts" => FindRepeatedParts {
            feature: FeatureUid,
            /// mm; the design's join tolerance, else 0.01 mm.
            #[serde(default)]
            tolerance: Option<f64>,
        },
        // Linked designs read again while the design is open (mitcad#1416):
        // Update Link and Update All Links, one undo step.
        "update_link" => UpdateLink {
            /// The linked component (uid or name); left out: every linked
            /// design.
            #[serde(default)]
            component: Option<String>,
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
            /// Not made when it would leave items broken (mitcad#3643):
            /// the answer lists them with `held`, nothing changes.
            #[serde(default)]
            hold_if_breaking: bool,
        },
        // Re-attach's Use Proposed (mitcad#3643): a feature takes the faces
        // proposed for those a linked design read again could not find.
        "reattach_feature" => ReattachFeature { uid: FeatureUid },
        // An occurrence whose component's joints move in its parent
        // (mitcad#1793).
        "set_occurrence_flexible" => SetOccurrenceFlexible {
            occurrence: String,
            #[serde(default = "yes")]
            flexible: bool,
        },
        // Folders of a component's occurrences and of its Bodies folder in
        // the browser (mitcad#2103): organization only.
        "set_occurrence_folder" => SetOccurrenceFolder {
            occurrence: String,
            /// The folder's name; null or left out: in no folder.
            #[serde(default)]
            folder: Option<String>,
        },
        "rename_occurrence_folder" => RenameOccurrenceFolder {
            /// The component whose occurrences are in it (uid or name).
            component: String,
            folder: String,
            name: String,
        },
        "rename_body_folder" => RenameBodyFolder {
            /// The component whose bodies are in it (uid or name).
            component: String,
            folder: String,
            name: String,
        },
        // Folders of a component's Sketches and Construction folders in the
        // browser (mitcad#7754): organization only.
        "set_sketch_folder" => SetSketchFolder {
            /// A sketch or a 3D sketch.
            uid: FeatureUid,
            /// The folder's name; null or left out: the Sketches folder
            /// itself.
            #[serde(default)]
            folder: Option<String>,
        },
        "rename_sketch_folder" => RenameSketchFolder {
            /// The component whose sketches are in it (uid or name).
            component: String,
            folder: String,
            name: String,
        },
        "set_construction_folder" => SetConstructionFolder {
            /// A feature of the Construction folder.
            uid: FeatureUid,
            /// The folder's name; null or left out: the Construction folder
            /// itself.
            #[serde(default)]
            folder: Option<String>,
        },
        "rename_construction_folder" => RenameConstructionFolder {
            /// The component whose construction geometry is in it (uid or
            /// name).
            component: String,
            folder: String,
            name: String,
        },
        // An occurrence's place among its siblings (mitcad#2104).
        "reorder_occurrence" => ReorderOccurrence {
            occurrence: String,
            /// Its new place among the occurrences of its parent.
            index: usize,
            /// Other occurrences of the same parent that go with it, after
            /// it in this order.
            #[serde(default)]
            with: Vec<String>,
        },
        // A folder's place among the folders of its list in the browser
        // (mitcad#8211).
        "reorder_folder" => ReorderFolder {
            /// The component whose list it is in (uid or name).
            component: String,
            kind: FolderListKind,
            folder: String,
            /// Its new place among the list's folders.
            index: usize,
            /// Other folders of the list that go with it, after it in this
            /// order.
            #[serde(default)]
            with: Vec<String>,
        },
        // Choose Linked Parts... (mitcad#2130): the parts of its design a
        // linked component holds, one undo step.
        "set_link_parts" => SetLinkParts {
            /// The linked component (uid or name).
            component: String,
            /// Occurrence paths and root body uids of its design; null or
            /// left out: the whole design.
            #[serde(default)]
            parts: Option<mitcad_model::LinkPartsInput>,
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
        },
        // A link's file set in place (mitcad#7826): Locate Missing File and
        // Resolve Missing Links, one undo step.
        "set_link_path" => SetLinkPath {
            /// The linked component (uid or name).
            component: String,
            /// Its file: absolute, or relative to `base`.
            path: String,
            /// Other linked components with their files, in the same step.
            #[serde(default)]
            with: Vec<LinkPathInput>,
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
            /// The open design's file: a file that is it or links back to
            /// it is refused.
            #[serde(default)]
            design: Option<String>,
            /// Not made when it would leave items broken, as
            /// `update_link`'s.
            #[serde(default)]
            hold_if_breaking: bool,
        },
        // Replace Component (mitcad#2640): a component swapped for a
        // design file, a library part or another component, its joints
        // re-pointed; one undo step.
        "replace_component" => ReplaceComponent {
            /// The occurrence picked (uid or path); or `component`.
            #[serde(default)]
            occurrence: Option<String>,
            /// The component (uid or name): its first occurrence.
            #[serde(default)]
            component: Option<String>,
            /// A design file, a STEP or IGES file or a `.kicad_pcb` board
            /// (mitcad#4113); or `library`, or `with`.
            #[serde(default)]
            path: Option<String>,
            #[serde(default)]
            library: Option<Box<super::libraries::LibraryInput>>,
            /// Another component of the design (uid or name).
            #[serde(default)]
            with: Option<String>,
            /// A design file or library part linked (default) or copied; a
            /// STEP or IGES file is always copied, a board always linked
            /// (mitcad#4113).
            #[serde(default)]
            link: Option<bool>,
            /// A STEP assembly as components (the default) or one base
            /// feature, as `import_file`'s (mitcad#4113); only with a STEP
            /// or IGES `path`.
            #[serde(default)]
            structure: Option<mitcad_model::exchange::ImportStructure>,
            /// Every occurrence of the component (All Instances, the
            /// default); false: the one picked (This One).
            #[serde(default = "yes")]
            all: bool,
            /// The folder of relative paths; left out: the design file's.
            #[serde(default)]
            base: Option<String>,
            /// The replacement's name when it is inserted.
            #[serde(default)]
            name: Option<String>,
            /// A file or library part inserted with options (mitcad#2677,
            /// as `insert_component`'s: an open table's options).
            #[serde(default)]
            parameters: Option<BTreeMap<String, ValueInput>>,
            /// With `library`: its threads modeled (mitcad#6716), as
            /// `insert_component`'s.
            #[serde(default)]
            modeled_threads: bool,
            /// A mounted component's replacement without a mount setup
            /// (mitcad#4374): `"later"` replaces it and leaves the mount
            /// to be set up (the answer's `mount_setup_needed`), or the
            /// setup's picks on the replacement (`face`, `holes`, `name`,
            /// as `build_mount_setup`'s) made before it is mounted again.
            #[serde(default)]
            mount_setup: Option<Value>,
        },
        // Values an occurrence keeps of its own (mitcad#2691): its
        // component's source's per-occurrence options.
        "set_occurrence_parameters" => SetOccurrenceParameters {
            occurrence: String,
            /// {option: expression or number, or true or false}; null
            /// gives the occurrence the component's row's value again.
            #[serde(deserialize_with = "changed_option_values")]
            parameters: BTreeMap<String, Option<ValueInput>>,
        },
        // The color chosen for a component (mitcad#3134, the Browser's
        // Color ▸): a slot of the application's component palette.
        "set_component_color" => SetComponentColor {
            component: String,
            /// 0 to 7; null or left out: the automatic color again.
            #[serde(default)]
            color: Option<u8>,
        },
        // Update Assembly Projections and their repair (mitcad#3496,
        // `assembly_projections.rs`): the entities of the projections
        // linked to `assembly` moved to the curves its document gave
        // (`assembly_projection_sources`), one undo step.
        "update_assembly_projections" => UpdateAssemblyProjections {
            /// The assembly's path as the projections record it.
            assembly: String,
            /// The file the assembly's document was read from; with
            /// `repair`, the file that takes its place.
            file: String,
            #[serde(default)]
            repair: bool,
            sources: Vec<mitcad_model_commands::AssemblyProjectionSource>,
            /// The design's folder; left out: the design file's.
            #[serde(default)]
            base: Option<String>,
        },
        // Keep as Placement (mitcad#6688): a Move of components taken out
        // of the timeline, the place it gives them kept as their own.
        "fold_occurrence_move" => FoldOccurrenceMove {
            /// The Move (a `move_occurrence` feature).
            feature: FeatureUid,
        },
        // Use Source Name (mitcad#7917): a component linked from a design
        // file is called as that design is, and follows it again.
        "use_source_name" => UseSourceName {
            /// The linked component (uid or name).
            component: String,
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
        },
    }
}

/// What `replace_component` did (mitcad#2640): the replacement, the
/// component replaced, the occurrences, and each reference to the replaced
/// component's geometry with how it matched (`name`, `geometry`, `order`: a
/// mount frame to be checked, mitcad#6931, or null:
/// unmatched, the feature stays and is marked broken); a drawing's row
/// (mitcad#4178) has its `drawing` and a null `feature`.
fn replaced_json(done: &mitcad_model::ReplacedComponent) -> Value {
    let references: Vec<Value> = done
        .references
        .iter()
        .map(|r| {
            json!({"feature": r.feature, "drawing": r.drawing,
                   "feature_name": r.feature_name, "slot": r.slot,
                   "matched": r.matched.map(mitcad_model::ReplaceMatch::as_str),
                   "message": r.message})
        })
        .collect();
    json!({"component": done.component, "name": done.name, "replaced": done.replaced,
           "removed": done.removed, "occurrences": done.occurrences,
           "references": references, "unmatched": done.unmatched(),
           "inserted_name": done.inserted_name})
}

/// A link's chosen parts as the API shows them (mitcad#2130): occurrence
/// paths (`O1/O4`) and root body uids; null for the whole design.
pub(crate) fn link_parts_value(parts: Option<&[mitcad_model::assembly::LinkPart]>) -> Value {
    let Some(parts) = parts else {
        return Value::Null;
    };
    let occurrences: Vec<String> = parts
        .iter()
        .filter(|p| p.body.is_none())
        .map(|p| {
            p.occurrence
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    let bodies: Vec<String> = parts
        .iter()
        .filter_map(|p| p.body.map(|b| b.to_string()))
        .collect();
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    json!({"occurrences": occurrences, "bodies": bodies, "names": names})
}

/// The `link_parts` query (mitcad#2130): a design's occurrences and root
/// bodies to choose from, and the parts a linked component holds.
/// The `link_update_preview` query (mitcad#3643): what `update_link` would
/// do now, nothing changed, in its answer's form.
pub(crate) fn link_update_preview_json<K: Kernel>(
    doc: &Document<K>,
    component: Option<&str>,
    base: Option<&str>,
) -> Result<Value, ApiError> {
    let component = component.map(|c| doc.component_ref(c)).transpose()?;
    let base = base.map(PathBuf::from);
    let done = doc.link_update_preview(component, base.as_deref())?;
    Ok(json!({"updated": done.updated, "messages": done.messages,
              "layers_left_out": layers_left_out_json(doc, &done.layers_left_out),
              "unread_files": unread_files_json(&done.unread_files),
              "broken": broken_by_link_json(&done.broken)}))
}

pub(crate) fn link_parts_json<K: Kernel>(
    doc: &Document<K>,
    component: Option<&str>,
    path: Option<&str>,
    base: Option<&str>,
    rows_only: bool,
) -> Result<Value, ApiError> {
    let component = component.map(|c| doc.component_ref(c)).transpose()?;
    let base = base.map(PathBuf::from);
    let tree = doc.link_parts_tree(component, path, base.as_deref(), rows_only)?;
    fn node(n: &mitcad_model::LinkPartNode) -> Value {
        let path: Vec<String> = n.path.iter().map(ToString::to_string).collect();
        json!({"uid": n.uid, "name": n.name, "path": path.join("/"), "visible": n.visible,
               "children": n.children.iter().map(node).collect::<Vec<_>>()})
    }
    // Null: not evaluated, only the rows were asked for (mitcad#6373).
    let bodies: Option<Vec<Value>> = tree.bodies.as_ref().map(|bodies| {
        bodies
            .iter()
            .map(|(uid, name, visible)| json!({"uid": uid, "name": name, "visible": visible}))
            .collect()
    });
    Ok(json!({
        "file": tree.file,
        "occurrences": tree.occurrences.iter().map(node).collect::<Vec<_>>(),
        "bodies": bodies,
        "chosen": link_parts_value(tree.chosen.as_deref()),
        // Its configuration rows, which an insert offers (mitcad#2695).
        "rows": tree.rows,
        "default_row": tree.default_row,
        // Only these rows: else the rows are presets (mitcad#2691).
        "closed": tree.closed,
        // The row a component's chosen parts are read in (mitcad#3958).
        "config": tree.config,
    }))
}

/// The `link_part_rows` query (mitcad#3958): the rows of a design file to
/// offer for chosen parts of it, each with the chosen parts it changes,
/// takes out and hides, by their names.
pub(crate) fn link_part_rows_json<K: Kernel>(
    doc: &Document<K>,
    path: &str,
    base: Option<&str>,
    parts: &mitcad_model::LinkPartsInput,
) -> Result<Value, ApiError> {
    let base = base.map(PathBuf::from);
    let rows = doc.link_part_rows(path, base.as_deref(), parts)?;
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({"name": row.name, "default": row.default, "affected": row.affected,
                   "removed": row.removed, "hidden": row.hidden})
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

/// The `links` query (mitcad#1416): the linked designs, the files they
/// are followed to and whether those changed since they were read, and the
/// same of the components those designs link in turn (mitcad#8096). `base`:
/// the design file's folder; left out, the folder it was read from.
/// `since`: an earlier answer's `revision`, with which no file is read
/// while the links are the same.
pub(crate) fn links_json<K: Kernel>(
    doc: &Document<K>,
    base: Option<&str>,
    since: Option<&str>,
) -> Value {
    let base = base.map(PathBuf::from);
    let revision = doc.links_revision(base.as_deref());
    // The links record what they did: no file is read (mitcad#8096).
    if since == Some(revision.as_str()) {
        return json!({"revision": revision, "same": true});
    }
    let (states, below) = doc.link_states_below(base.as_deref());
    let links: Vec<Value> = states
        .iter()
        .map(|l| {
            json!({"component": l.component, "name": l.name, "path": l.path,
                   "file": l.file.as_ref().map(|f| f.to_string_lossy().into_owned()),
                   "options": l.options, "changed": l.changed,
                   "changed_files": l.changed_files.iter()
                       .map(|f| f.to_string_lossy()).collect::<Vec<_>>(),
                   "digest": l.digest, "problem": l.problem, "missing": l.missing})
        })
        .collect();
    // Those the linked designs link in turn (mitcad#8096).
    let nested: Vec<Value> = doc
        .nested_link_states(base.as_deref())
        .iter()
        .map(|l| {
            json!({"component": l.component, "name": l.name, "linked_in": l.linked_in,
                   "file": l.file.to_string_lossy(), "changed": l.changed,
                   "digest": l.digest})
        })
        .collect();
    let below: Vec<_> = below.iter().map(|f| f.to_string_lossy()).collect();
    json!({"links": links, "nested": nested, "files_below": below, "revision": revision})
}

/// A linked component and the file its link gets (`set_link_path`'s
/// `with`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkPathInput {
    /// The linked component (uid or name).
    component: String,
    path: String,
}

/// The `missing_links` query (mitcad#7826): the linked components whose
/// file is not there; with `used_by` also the linked designs that link the
/// same file.
pub(crate) fn missing_links_json<K: Kernel>(
    doc: &Document<K>,
    base: Option<&str>,
    used_by: bool,
) -> Value {
    let base = base.map(PathBuf::from);
    let missing = doc.missing_links(base.as_deref());
    let users = used_by.then(|| {
        let files: Vec<PathBuf> = missing.iter().map(|l| l.file.clone()).collect();
        doc.linked_designs_using(&files, base.as_deref())
    });
    let links: Vec<Value> = missing
        .iter()
        .map(|l| {
            let mut link = json!({"component": l.component, "name": l.name, "path": l.path,
                                  "file": l.file.to_string_lossy()});
            if let Some(users) = &users {
                let files: Vec<_> = users
                    .get(&l.file)
                    .into_iter()
                    .flatten()
                    .map(|f| f.to_string_lossy())
                    .collect();
                link["used_by"] = json!(files);
            }
            link
        })
        .collect();
    json!({ "links": links })
}

/// The `link_path_check` query (mitcad#7826): whether a linked component
/// can take a file, and the path its link would record.
pub(crate) fn link_path_check_json<K: Kernel>(
    doc: &Document<K>,
    component: &str,
    path: &str,
    base: Option<&str>,
    design: Option<&str>,
) -> Result<Value, ApiError> {
    let component = doc.component_ref(component)?;
    let check = doc.check_link_path(component, path, base.map(Path::new), design.map(Path::new))?;
    Ok(json!({"file": check.file.to_string_lossy(), "path": check.path}))
}

/// Insert Component's copy into the project (mitcad#1719): for a linked
/// insert of a file whose link would not be followed from `options.base`,
/// the file (and the designs it links outside the project) copied into the
/// project's `parts/` folder; the path to insert, the component named after
/// the file asked for, and the copies made (`from`, `to`). A file the link
/// follows, or a copy rather than a link, is inserted as it is.
fn copied_into_project(
    state: &mitcad_model::DocState,
    path: &str,
    options: &mut InsertOptions,
) -> Result<(String, Vec<Value>), ApiError> {
    if !options.link {
        return Ok((path.to_owned(), Vec::new()));
    }
    let Some(base) = options.base.clone() else {
        return Err(ApiError(
            "the design is not saved yet, so there is no project to copy the file into; save \
             the design first"
                .to_owned(),
        ));
    };
    let check = mitcad_model::check_link(path, Some(base.as_path()))?;
    if check.followed {
        return Ok((path.to_owned(), Vec::new()));
    }
    let made = mitcad_model::copy_link_into_project(path, &base)?;
    // Named after the file asked for, not after a copy's free name (`plate`,
    // `plate (1)` when taken, as an insert names it).
    if options.name.is_none() {
        options.name = std::path::Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .map(|stem| state.free_component_name(stem));
    }
    let copied = made
        .copied
        .iter()
        .map(|(from, to)| json!({"from": from.to_string_lossy(), "to": to.to_string_lossy()}))
        .collect();
    Ok((made.file.to_string_lossy().into_owned(), copied))
}

/// The `link_check` query (mitcad#1719): whether a link to `path` from the
/// design whose folder is `base` would be followed when the design opens
/// again, and the folder a copy into the project would go into. With
/// `design` (the open design's file, mitcad#2428) also `back`: the files
/// from `path` to `design` along their links when `path` is that design or
/// links back to it (inserting it would make the design a component of
/// itself), else null.
pub(crate) fn link_check_json(
    path: &str,
    base: Option<&str>,
    design: Option<&str>,
) -> Result<Value, ApiError> {
    let base = base.map(PathBuf::from);
    let check = mitcad_model::check_link(path, base.as_deref())?;
    let back = match design {
        Some(design) => mitcad_model::link_back(path, base.as_deref(), Path::new(design))?,
        None => None,
    };
    Ok(json!({
        "file": check.file.to_string_lossy(),
        "followed": check.followed,
        "folder": check.folder.as_ref().map(|f| f.to_string_lossy().into_owned()),
        "back": back.map(|chain| chain
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect::<Vec<_>>()),
    }))
}

/// What Find Repeated Parts made (mitcad#1277), as `find_repeated_parts`
/// and `import_file`'s `repeated_parts` answer it.
pub(crate) fn repeated_parts_json(found: &mitcad_model::RepeatedParts) -> Value {
    let parts: Vec<Value> = found
        .parts
        .iter()
        .map(|p| {
            json!({"component": p.component, "name": p.name, "feature": p.feature,
                   "body": p.body, "occurrences": p.occurrences, "copies": p.copies})
        })
        .collect();
    json!({"components": parts, "kept": found.kept, "combines": found.combines})
}

/// The linked boards read again without layers that could not be built,
/// as `update_link` and `update_links` answer them (mitcad#3161): each
/// board's component, its name and the layers' keys.
fn layers_left_out_json<K: Kernel>(
    doc: &Document<K>,
    left_out: &[mitcad_model::BoardLayersLeftOut],
) -> Value {
    let a = doc.assembly();
    Value::Array(
        left_out
            .iter()
            .map(|l| {
                json!({"component": l.component, "name": a.name(l.component),
                       "layers": l.layers})
            })
            .collect(),
    )
}

/// The linked files that were not read, as `update_link` and `update_links`
/// answer them (mitcad#7827): each one's line in `messages` and its absolute
/// path.
fn unread_files_json(files: &[mitcad_model::UnreadLinkFile]) -> Value {
    Value::Array(
        files
            .iter()
            .map(|f| json!({"message": f.message, "path": f.path.to_string_lossy()}))
            .collect(),
    )
}

/// What evaluating the linked designs read took, as `update_links` answers
/// it (mitcad#6131).
fn linked_work_json(work: &mitcad_model::LinkedWork) -> Value {
    json!({"reads": work.reads, "restored": work.restored, "evaluated": work.evaluated,
           "stored": work.stored, "bytes": work.bytes, "errors": work.errors,
           "ms": work.time.as_secs_f64() * 1000.0})
}

/// The items an Update Link leaves broken, as its answer lists them
/// (mitcad#3643): each with its kind and name; a feature's uid, a drawing's
/// annotation with its drawing, sheet, number and type; one whose geometry
/// may be on another body now with that reason (mitcad#7366).
fn broken_by_link_json(broken: &[mitcad_model::BrokenByLink]) -> Value {
    Value::Array(
        broken
            .iter()
            .map(|b| {
                let mut item = json!({"kind": b.kind, "name": b.name});
                if b.kind == "drawing_annotation" {
                    item["drawing"] = json!(b.id);
                    item["sheet"] = json!(b.sheet);
                    item["annotation"] = json!(b.annotation);
                    item["type"] = json!(b.annotation_type);
                } else if let Some(id) = &b.id {
                    item["feature"] = json!(id);
                }
                if b.owner_changed {
                    item["reason"] = json!("owner_changed");
                }
                item
            })
            .collect(),
    )
}

fn yes() -> bool {
    true
}

/// The `reparent_occurrence` query (mitcad#219): where an occurrence can
/// go and, with `parent`, what moving it there does.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReparentQuery {
    occurrence: String,
    #[serde(default)]
    parent: Option<String>,
    /// Other occurrences of the same parent that go with it (mitcad#1847).
    #[serde(default)]
    with: Vec<String>,
}

/// The `save_component_as_design` query (mitcad#1057): what saving a
/// component as a design of its own would freeze or leave out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveComponentQuery {
    component: String,
}

/// The references a saved component could not carry, as the command and
/// the query list them.
fn cut_references_json(references: &[mitcad_model::CutReference]) -> Value {
    Value::Array(
        references
            .iter()
            .map(|r| {
                json!({"feature": r.feature, "feature_name": r.feature_name,
                       "kind": r.kind.as_str(), "target": r.target, "frozen": r.frozen,
                       "message": r.message()})
            })
            .collect(),
    )
}

/// The `instances` query.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InstancesQuery {
    /// World volume, area, centre of mass and bounding box of each.
    #[serde(default)]
    properties: bool,
    /// Hidden ones too.
    #[serde(default)]
    hidden: bool,
    /// Only the ones the view shows (mitcad#4280): visible and, while
    /// something is isolated, in the isolation
    /// ([`Document::shown_instances`]); not with `hidden`.
    #[serde(default)]
    shown: bool,
    /// Only the ones this Display State shows (mitcad#5538,
    /// [`Document::display_state_instances`]), the design's own display
    /// unchanged; not with `hidden`.
    #[serde(default)]
    display_state: Option<String>,
}

impl InstancesQuery {
    /// Every instance with its properties (the `report` query).
    pub(crate) fn everything() -> Self {
        Self {
            properties: true,
            hidden: true,
            shown: false,
            display_state: None,
        }
    }
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait ComponentsCrateOps<K: Kernel> {
    /// A component by uid (`C2`, `C0` the root) or name.
    fn component_ref(&self, text: &str) -> Result<ComponentUid, ApiError>;

    /// An occurrence by uid (`O3`), name (`Component1:2`) or path from the
    /// root (`Arm:1/Pin:2`, `O1/O4`: its last occurrence).
    fn occurrence_ref(&self, text: &str) -> Result<OccurrenceUid, ApiError>;

    fn run_component_command(&mut self, command: ComponentCommand) -> Result<Value, ApiError>;

    /// The `reparent_occurrence` query (mitcad#219): the occurrence, what
    /// moves with it, every parent it could go into with the reason it
    /// cannot, and with `parent` what the move there does.
    fn reparent_json(&self, query: &ReparentQuery) -> Result<Value, ApiError>;

    /// The `components` query: the components, the occurrence tree and
    /// the active component.
    fn components_json(&self) -> Value;

    /// The `instances` query: the bodies as placed in the design.
    fn instances_json(&self, query: &InstancesQuery) -> Result<Value, ApiError>;

    /// The `save_component_as_design` query (mitcad#1057): the references
    /// of the component to things outside it, or why it cannot be saved.
    fn save_component_json(&self, query: &SaveComponentQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> ComponentsCrateOps<K> for Document<K> {
    fn component_ref(&self, text: &str) -> Result<ComponentUid, ApiError> {
        let a = self.assembly();
        if let Ok(uid) = text.parse::<ComponentUid>()
            && a.exists(uid)
        {
            return Ok(uid);
        }
        if text == a.root_name {
            return Ok(ComponentUid::ROOT);
        }
        a.components
            .iter()
            .find(|c| c.name == text)
            .map(|c| c.uid)
            .ok_or_else(|| ApiError(format!("no component {text}")))
    }

    fn occurrence_ref(&self, text: &str) -> Result<OccurrenceUid, ApiError> {
        let a = self.assembly();
        if let Ok(uid) = text.parse::<OccurrenceUid>()
            && a.occurrence(uid).is_some()
        {
            return Ok(uid);
        }
        if let Some(o) = a
            .occurrences
            .iter()
            .find(|o| a.occurrence_name(o.uid) == text)
        {
            return Ok(o.uid);
        }
        a.find_path(text)
            .and_then(|path| path.last().copied())
            .ok_or_else(|| ApiError(format!("no occurrence {text}")))
    }

    fn run_component_command(&mut self, command: ComponentCommand) -> Result<Value, ApiError> {
        Ok(match command {
            ComponentCommand::CreateComponent {
                name,
                transform,
                activate,
                policy,
            } => {
                let transform = optional(transform.as_ref())?.unwrap_or(Transform::IDENTITY);
                let base = mitcad_model::policy::Policy::GENERAL;
                // A preset is a built-in one, one the project's design
                // policy stores by value, or the user's own (mitcad#5176).
                let project = self.project_policy();
                let policy = match &policy {
                    None => base,
                    Some(Value::String(preset)) => super::policy::changed_policy_in(
                        project,
                        base,
                        Some(preset.as_str()),
                        None,
                    )?,
                    Some(Value::Object(settings)) => {
                        super::policy::changed_policy_in(project, base, None, Some(settings))?
                    }
                    Some(_) => {
                        return Err(ApiError(
                            "policy: a preset name or an object of settings".to_owned(),
                        ));
                    }
                };
                let requested = self.active_component();
                let (component, occurrence) =
                    self.create_component_with(name.as_deref(), transform, activate, policy)?;
                let mut reply = json!({"component": component, "occurrence": occurrence,
                                       "name": self.assembly().name(component)});
                // Its parent's first occurrence (mitcad#5831): Component
                // from Web grounds it once it is placed.
                if self.is_first_placement(occurrence) {
                    reply["first"] = json!(true);
                }
                self.note_placed_beside(&mut reply, requested, component, "New Component");
                reply
            }
            ComponentCommand::ComponentsFromBodies { bodies } => {
                let made = self.components_from_bodies(&bodies)?;
                let items: Vec<Value> = made
                    .iter()
                    .map(|(added, component)| {
                        json!({"feature": added.uid, "component": component,
                               "name": self.assembly().name(*component)})
                    })
                    .collect();
                json!({"components": items})
            }
            ComponentCommand::ActivateComponent { component, opening } => {
                let uid = self.component_ref(&component)?;
                if opening {
                    let previous = self.active_component();
                    self.activate_component_on_open(uid)?;
                    json!({"component": uid, "previous": previous})
                } else {
                    self.activate_component(uid)?;
                    json!({"component": uid})
                }
            }
            ComponentCommand::RenameComponent {
                component,
                name,
                formula: Some(formula),
            } => {
                let uid = self.component_ref(&component)?;
                if !name.is_empty() {
                    return Err(ApiError(
                        "rename_component takes a name or a formula, not both".to_owned(),
                    ));
                }
                self.rename_component_by_formula(uid, &formula)?;
                json!({"renamed_body": null, "name": self.assembly().name(uid)})
            }
            ComponentCommand::RenameComponent {
                component,
                name,
                formula: None,
            } => {
                let uid = self.component_ref(&component)?;
                // Its only body, default-named, is renamed with it (mitcad#291).
                let body = self.rename_component(uid, &name)?;
                let renamed = body.map(|b| json!({"uid": b, "name": self.body_name(b)}));
                json!({"renamed_body": renamed})
            }
            ComponentCommand::GroundOccurrence {
                occurrence,
                grounded,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                self.set_occurrence_grounded(uid, grounded)?;
                json!({})
            }
            ComponentCommand::SetOccurrenceVisible {
                occurrence,
                visible,
                expression,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                match (visible, expression) {
                    (Some(_), Some(_)) => {
                        return Err(ApiError(
                            "`visible` and `expression` are both given: give the value, or the \
                             expression it follows"
                                .to_owned(),
                        ));
                    }
                    (None, None) => {
                        return Err(ApiError(
                            "set_occurrence_visible needs `visible` or `expression`".to_owned(),
                        ));
                    }
                    (Some(visible), None) => self.set_occurrence_visible(uid, visible)?,
                    (None, Some(expression)) => self.bind_occurrence_visible(uid, &expression)?,
                }
                json!({})
            }
            ComponentCommand::SetOccurrenceTransform {
                occurrence,
                transform,
                capture,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                let added = self.set_occurrence_transform(uid, transform.transform()?, capture)?;
                json!({"feature": added.map(|a| a.uid)})
            }
            ComponentCommand::CopyOccurrence {
                occurrence,
                transform,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                let copy = self.copy_occurrence(uid, optional(transform.as_ref())?)?;
                json!({"occurrence": copy, "name": self.assembly().occurrence_name(copy)})
            }
            ComponentCommand::PasteNew {
                occurrence,
                transform,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                let (component, copy) = self.paste_new(uid, optional(transform.as_ref())?)?;
                json!({"component": component, "occurrence": copy,
                       "name": self.assembly().name(component)})
            }
            ComponentCommand::DeleteOccurrence { occurrence } => {
                let uid = self.occurrence_ref(&occurrence)?;
                let before = self.state().clone();
                let deleted = self.delete_occurrence(uid)?;
                let mut reply = json!({"deleted": deleted});
                // The cut-scope exclusions it dropped (mitcad#1236).
                let dropped = self.state().dropped_exclusions(&before);
                if !dropped.is_empty() {
                    reply["notices"] = mitcad_model::notice::to_json(&dropped);
                }
                reply
            }
            ComponentCommand::RemoveComponent { occurrence } => {
                let path = self.placement_ref(&occurrence)?;
                let added = self.remove_component(&path)?;
                json!({"uid": added.uid, "name": added.name,
                       "occurrence": OccurrencePath(path)})
            }
            ComponentCommand::InsertComponent {
                path,
                library,
                link,
                transform,
                name,
                base,
                mount,
                parameters,
                config,
                copy_into_project,
                parts,
                show_origins,
                ground_first,
                modeled_threads,
            } => {
                super::mounts::check_threads_of_library(modeled_threads, library.is_some())?;
                if config.is_some() && library.is_some() {
                    return Err(ApiError(
                        "a library part's row is its `library.config`; `config` is a linked \
                         design file's row"
                            .to_owned(),
                    ));
                }
                if parts.is_some() && library.is_some() {
                    return Err(ApiError(
                        "`parts` chooses parts of a linked design file; one part of a library \
                         design of several parts is `library.part`"
                            .to_owned(),
                    ));
                }
                let mut options = InsertOptions {
                    link,
                    transform: optional(transform.as_ref())?.unwrap_or(Transform::IDENTITY),
                    name,
                    base: base.map(PathBuf::from),
                    mount: mount.map(|m| *m),
                    parameters,
                    config,
                    parts,
                    show_origins,
                    own_values: false,
                    modeled_threads,
                };
                // A file the link would not follow, copied into the project
                // first (mitcad#1719).
                let (path, copied) = match (path, copy_into_project) {
                    (Some(path), true) => {
                        let (path, copied) =
                            copied_into_project(self.state(), &path, &mut options)?;
                        (Some(path), copied)
                    }
                    (path, _) => (path, Vec::new()),
                };
                // A free placement into an active component with no
                // occurrences yet (mitcad#5831): its parent's first; taken
                // before the insert, as the insert adds to it. A mount's
                // placement is its joint's.
                let first = if options.mount.is_none() {
                    self.first_insert_placement()
                } else {
                    None
                };
                // With its mount frames and the joint a mount placement made
                // (mitcad#525).
                let inserted = match (path, library) {
                    (Some(path), None) => self.insert_file(&path, &options)?,
                    (None, Some(library)) => self.insert_library(&library.part(), &options)?,
                    _ => {
                        return Err(ApiError(
                            "insert_component needs a path or a library part, not both".to_owned(),
                        ));
                    }
                };
                // The first outer occurrence only: the other parts of a
                // library design of several parts and the source's own
                // occurrences stay as they came.
                let first = first.filter(|first| {
                    inserted.joint.is_none()
                        && self
                            .assembly()
                            .occurrence(inserted.occurrence)
                            .is_some_and(|o| o.parent == first.parent())
                });
                // Grounded as the base when asked, in the insert's step; told
                // also when the preference Ground first component grounded it
                // there (mitcad#6175).
                let grounded = match first {
                    Some(first) if ground_first => {
                        self.ground_first_placement(first, inserted.occurrence)
                    }
                    _ => None,
                };
                let mut reply = super::mounts::inserted_json(self, &inserted);
                // Its threads that stay cosmetic (mitcad#7715).
                if modeled_threads {
                    let kept = self.threads_left_cosmetic(inserted.component);
                    super::mounts::tell_cosmetic_threads(&mut reply, Some(kept));
                }
                if first.is_some() {
                    reply["first"] = json!(true);
                }
                if let Some(occurrence) = grounded {
                    reply["grounded"] = json!({"occurrence": occurrence,
                        "name": self.assembly().occurrence_name(occurrence)});
                }
                // The parts it links (mitcad#2130).
                if let Some(parts) = self
                    .assembly()
                    .component(inserted.component)
                    .and_then(|c| c.link.as_ref())
                    .and_then(|l| l.parts.as_deref())
                {
                    reply["parts"] = link_parts_value(Some(parts));
                }
                if copy_into_project {
                    reply["copied"] = json!(copied);
                }
                reply
            }
            ComponentCommand::SetComponentParameters {
                component,
                parameters,
                config,
                occurrence,
                modeled_threads,
            } => {
                let occurrence = occurrence
                    .as_deref()
                    .map(|text| self.occurrence_ref(text))
                    .transpose()?;
                let component = match (component, occurrence) {
                    (Some(component), _) => self.component_ref(&component)?,
                    (None, Some(occurrence)) => self
                        .assembly()
                        .occurrence(occurrence)
                        .map(|o| o.component)
                        .ok_or_else(|| ApiError(format!("no occurrence {occurrence}")))?,
                    (None, None) => {
                        return Err(ApiError(
                            "set_component_parameters needs a component or an occurrence"
                                .to_owned(),
                        ));
                    }
                };
                let change = mitcad_model::OptionsChange {
                    component,
                    parameters,
                    config,
                    occurrence,
                    modeled_threads,
                };
                let changed = self.set_component_parameters(&change)?;
                super::component_options::changed_json(self, &changed)
            }
            ComponentCommand::SetOccurrenceParameters {
                occurrence,
                parameters,
            } => {
                let occurrence = self.occurrence_ref(&occurrence)?;
                let changed = self.set_occurrence_parameters(occurrence, &parameters)?;
                super::component_options::changed_json(self, &changed)
            }
            ComponentCommand::SaveComponentAsDesign {
                component,
                path,
                replace,
                base,
            } => {
                let uid = self.component_ref(&component)?;
                let options = mitcad_model::SaveComponentOptions {
                    replace,
                    base: base.map(PathBuf::from),
                };
                let saved =
                    self.save_component_as_design(uid, std::path::Path::new(&path), &options)?;
                json!({"component": uid, "path": saved.path.to_string_lossy(),
                       "references": cut_references_json(&saved.references),
                       "replaced": saved.link.is_some(), "link": saved.link})
            }
            ComponentCommand::UpdateLinks { base } => {
                let base = base.map(PathBuf::from);
                let done = self.update_links_done(base.as_deref())?;
                json!({"updated": done.updated, "messages": done.messages,
                       "layers_left_out": layers_left_out_json(self, &done.layers_left_out),
                       "unread_files": unread_files_json(&done.unread_files),
                       "names_replaced": done.names_replaced,
                       "linked_designs": linked_work_json(&done.work)})
            }
            ComponentCommand::ReparentOccurrence {
                occurrence,
                parent,
                with,
            } => {
                let mut sources = vec![self.path_ref(&occurrence)?];
                for other in &with {
                    sources.push(self.path_ref(other)?);
                }
                let destination = self.path_ref(&parent)?;
                let plan = self.reparent_occurrences(&sources, &destination)?;
                let a = self.assembly();
                let path = plan.path();
                let features = self.carried_json(&plan);
                // Every occurrence that moved, the first one first
                // (mitcad#1847).
                let moved: Vec<Value> = plan
                    .moved
                    .iter()
                    .map(|m| {
                        let path = plan.path_of(m);
                        json!({"occurrence": m.occurrence, "component": m.component,
                               "path": OccurrencePath(path.clone()),
                               "path_name": a.path_name(&path)})
                    })
                    .collect();
                json!({"occurrence": plan.first().occurrence,
                       "component": plan.first().component,
                       "path": OccurrencePath(path.clone()), "path_name": a.path_name(&path),
                       "parent": plan.destination, "updated": plan.updates,
                       "features": features, "moved": moved})
            }
            ComponentCommand::SetOccurrenceTransparent {
                occurrence,
                transparent,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                self.set_occurrence_transparent(uid, transparent)?;
                json!({})
            }
            ComponentCommand::SetLinkEnvelope {
                occurrence,
                envelope,
                detail,
                base,
                all,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                let base = base.map(PathBuf::from);
                let switched =
                    self.set_link_envelope(uid, envelope, detail, base.as_deref(), all)?;
                let assembly = self.assembly();
                let tree = assembly
                    .component(switched.component)
                    .and_then(|c| c.link.as_ref())
                    .and_then(|link| link.tree.as_ref());
                let bodies: Vec<BodyUid> = if let Some(tree) = tree {
                    if let Some(envelope) = tree.envelope(uid) {
                        vec![envelope.body()]
                    } else {
                        self.instances()
                            .into_iter()
                            .filter(|instance| instance.path.contains(&uid))
                            .map(|instance| instance.body)
                            .collect()
                    }
                } else {
                    self.component_bodies(switched.component)
                };
                json!({"component": switched.component, "envelope": switched.detail.is_some(),
                       "detail": switched.detail, "changed": switched.changed,
                       "bodies": bodies})
            }
            ComponentCommand::FindRepeatedParts { feature, tolerance } => {
                let found = self.find_repeated_parts(feature, tolerance)?;
                repeated_parts_json(&found)
            }
            ComponentCommand::UpdateLink {
                component,
                base,
                hold_if_breaking,
            } => {
                let uid = component.map(|c| self.component_ref(&c)).transpose()?;
                let base = base.map(PathBuf::from);
                let done = self.update_link_checked(uid, base.as_deref(), hold_if_breaking)?;
                json!({"updated": done.updated, "messages": done.messages,
                       "layers_left_out": layers_left_out_json(self, &done.layers_left_out),
                       "unread_files": unread_files_json(&done.unread_files),
                       "broken": broken_by_link_json(&done.broken), "held": done.held})
            }
            // Re-attach (mitcad#3643): the feature with its proposed faces.
            ComponentCommand::ReattachFeature { uid } => {
                self.reattach_feature(uid)?;
                json!({"uid": uid})
            }
            ComponentCommand::SetOccurrenceFlexible {
                occurrence,
                flexible,
            } => {
                let uid = self.occurrence_ref(&occurrence)?;
                self.set_occurrence_flexible(uid, flexible)?;
                json!({"flexible": flexible})
            }
            ComponentCommand::SetOccurrenceFolder { occurrence, folder } => {
                let uid = self.occurrence_ref(&occurrence)?;
                self.set_occurrence_folder(uid, folder.as_deref())?;
                json!({"folder": self.assembly().occurrence(uid).and_then(|o| o.folder.clone())})
            }
            ComponentCommand::RenameOccurrenceFolder {
                component,
                folder,
                name,
            } => {
                let uid = self.component_ref(&component)?;
                self.rename_occurrence_folder(uid, &folder, &name)?;
                json!({"folder": name.trim()})
            }
            ComponentCommand::RenameBodyFolder {
                component,
                folder,
                name,
            } => {
                let uid = self.component_ref(&component)?;
                self.rename_body_folder(uid, &folder, &name)?;
                json!({"folder": name.trim()})
            }
            ComponentCommand::SetSketchFolder { uid, folder } => {
                self.set_feature_folder(uid, FeatureFolderKind::Sketches, folder.as_deref())?;
                json!({"folder": feature_folder(self, uid)})
            }
            ComponentCommand::RenameSketchFolder {
                component,
                folder,
                name,
            } => {
                let uid = self.component_ref(&component)?;
                self.rename_feature_folder(uid, FeatureFolderKind::Sketches, &folder, &name)?;
                json!({"folder": name.trim()})
            }
            ComponentCommand::SetConstructionFolder { uid, folder } => {
                self.set_feature_folder(uid, FeatureFolderKind::Construction, folder.as_deref())?;
                json!({"folder": feature_folder(self, uid)})
            }
            ComponentCommand::RenameConstructionFolder {
                component,
                folder,
                name,
            } => {
                let uid = self.component_ref(&component)?;
                self.rename_feature_folder(uid, FeatureFolderKind::Construction, &folder, &name)?;
                json!({"folder": name.trim()})
            }
            ComponentCommand::ReorderOccurrence {
                occurrence,
                index,
                with,
            } => {
                let mut moved = vec![self.occurrence_ref(&occurrence)?];
                for other in &with {
                    moved.push(self.occurrence_ref(other)?);
                }
                self.reorder_occurrences(&moved, index)?;
                json!({"index": self.occurrence_index(moved[0])})
            }
            ComponentCommand::ReorderFolder {
                component,
                kind,
                folder,
                index,
                with,
            } => {
                let uid = self.component_ref(&component)?;
                let mut moved = vec![folder];
                moved.extend(with);
                self.reorder_folders(uid, kind, &moved, index)?;
                let folders = self.browser_folders(uid, kind);
                let index = folders.iter().position(|f| f == moved[0].trim());
                json!({"index": index, "folders": folders})
            }
            ComponentCommand::SetLinkParts {
                component,
                parts,
                base,
            } => {
                let uid = self.component_ref(&component)?;
                let base = base.map(PathBuf::from);
                let set = self.set_link_parts(uid, parts.as_ref(), base.as_deref())?;
                let assembly = self.assembly();
                let tree = assembly
                    .component(uid)
                    .and_then(|c| c.link.as_ref())
                    .and_then(|link| link.tree.as_ref());
                let bodies = if let Some(tree) = tree {
                    std::iter::once(uid)
                        .chain(
                            tree.components
                                .iter()
                                .filter(|part| !part.gone)
                                .map(|part| part.component),
                        )
                        .flat_map(|component| self.component_bodies(component))
                        .filter(|body| !tree.is_envelope_body(*body))
                        .collect()
                } else {
                    self.component_bodies(uid)
                };
                json!({"component": uid, "changed": set.changed,
                       "parts": link_parts_value(set.parts.as_deref()),
                       "messages": set.messages,
                       "bodies": bodies})
            }
            ComponentCommand::SetLinkPath {
                component,
                path,
                with,
                base,
                design,
                hold_if_breaking,
            } => {
                let first = LinkPathInput { component, path };
                let changes = std::iter::once(first)
                    .chain(with)
                    .map(|link| {
                        Ok(mitcad_model::LinkPathChange {
                            component: self.component_ref(&link.component)?,
                            path: link.path,
                        })
                    })
                    .collect::<Result<Vec<_>, ApiError>>()?;
                let set = self.set_link_paths(
                    &changes,
                    base.as_deref().map(Path::new),
                    design.as_deref().map(Path::new),
                    hold_if_breaking,
                )?;
                let links: Vec<Value> = set
                    .links
                    .iter()
                    .map(|(component, path)| json!({"component": component, "path": path}))
                    .collect();
                let done = set.done;
                json!({"links": links, "updated": done.updated, "messages": done.messages,
                       "layers_left_out": layers_left_out_json(self, &done.layers_left_out),
                       "broken": broken_by_link_json(&done.broken), "held": done.held})
            }
            ComponentCommand::UseSourceName { component, base } => {
                let uid = self.component_ref(&component)?;
                let name = self.use_source_name(uid, base.as_deref().map(Path::new))?;
                json!({"component": uid, "name": name})
            }
            ComponentCommand::ReplaceComponent {
                occurrence,
                component,
                path,
                library,
                with,
                link,
                structure,
                all,
                base,
                name,
                parameters,
                modeled_threads,
                mount_setup,
            } => {
                if modeled_threads && library.is_none() {
                    return Err(ApiError(
                        "`modeled_threads` is a choice of library components: it goes with \
                         `library`"
                            .to_owned(),
                    ));
                }
                // A mounted component's replacement without a setup
                // (mitcad#4374): set up later, or by the picks given.
                let mount_setup = mount_setup
                    .filter(|v| !v.is_null())
                    .map(|v| match v {
                        Value::String(s) if s == "later" => Ok(ReplaceMountSetup::Later),
                        Value::Object(_) => serde_json::from_value::<Box<ReplaceMountPicks>>(v)
                            .map(ReplaceMountSetup::Picks)
                            .map_err(|e| ApiError(format!("mount_setup: {e}"))),
                        _ => Err(ApiError(
                            "mount_setup is \"later\" or the setup's face and holes".to_owned(),
                        )),
                    })
                    .transpose()?;
                let occurrence = match (occurrence, component) {
                    (Some(occurrence), None) => self.occurrence_ref(&occurrence)?,
                    (None, Some(component)) => {
                        let uid = self.component_ref(&component)?;
                        self.assembly()
                            .occurrences_of(uid)
                            .next()
                            .map(|o| o.uid)
                            .ok_or_else(|| {
                                ApiError(format!("{component} is not placed anywhere"))
                            })?
                    }
                    _ => {
                        return Err(ApiError(
                            "replace_component needs the occurrence or the component to \
                             replace, not both"
                                .to_owned(),
                        ));
                    }
                };
                let imported = path
                    .as_deref()
                    .is_some_and(mitcad_model::is_import_replacement_path);
                if structure.is_some() && !imported {
                    return Err(ApiError(
                        "how an assembly comes in is chosen only for a STEP or IGES file"
                            .to_owned(),
                    ));
                }
                let with = match (path, library, with) {
                    // A STEP or IGES file as Import's New Component, a copy
                    // (mitcad#4113).
                    (Some(path), None, None) if imported => {
                        if link == Some(true) {
                            return Err(ApiError(
                                "a STEP or IGES file comes in as a copy; it cannot be linked"
                                    .to_owned(),
                            ));
                        }
                        mitcad_model::ReplaceWith::Import {
                            path,
                            structure: structure.unwrap_or_default(),
                        }
                    }
                    // A board as Insert Board links it (mitcad#4113).
                    (Some(path), None, None) if mitcad_model::is_board_path(&path) => {
                        if link == Some(false) {
                            return Err(ApiError(
                                "a circuit board stays linked to its file; it cannot come in as \
                                 a copy"
                                    .to_owned(),
                            ));
                        }
                        mitcad_model::ReplaceWith::Board { path }
                    }
                    (Some(path), None, None) => mitcad_model::ReplaceWith::File {
                        path,
                        link: link.unwrap_or(true),
                    },
                    (None, Some(library), None) => {
                        // A Build profile by a library's profile cut to
                        // length (mitcad#7465): made from it in its place.
                        let part = library.part();
                        let replaced = self.assembly().occurrence(occurrence).map(|o| o.component);
                        let other = mitcad_model_build::PartInput {
                            library: Some(part.library.clone()),
                            url: part.url.clone(),
                            rev: Some(part.rev.clone()),
                            component: Some(part.component.clone()),
                            config: part.config.clone(),
                            parameters: parameters.clone().unwrap_or_default(),
                            ..mitcad_model_build::PartInput::default()
                        };
                        let named = name.clone();
                        let made = self.as_one_step(|doc| {
                            let made = mitcad_model_build::replace_build_part(
                                doc,
                                occurrence,
                                all,
                                &other,
                                &part.standard,
                            )?;
                            if let (Some((component, _)), Some(name)) = (&made, &named) {
                                doc.rename_component(*component, name)?;
                            }
                            Ok(made)
                        })?;
                        if let (Some((component, done)), Some(replaced)) = (made, replaced) {
                            return Ok(super::build::replaced_part_json(
                                self, replaced, component, &done,
                            ));
                        }
                        mitcad_model::ReplaceWith::Library {
                            part,
                            link: link.unwrap_or(true),
                        }
                    }
                    (None, None, Some(with)) => {
                        mitcad_model::ReplaceWith::Component(self.component_ref(&with)?)
                    }
                    _ => {
                        return Err(ApiError(
                            "replace_component needs one replacement: a path, a library part \
                             or another component (with)"
                                .to_owned(),
                        ));
                    }
                };
                // A replacement already in the design (mitcad#4345).
                let replacement = match &with {
                    mitcad_model::ReplaceWith::Component(c) => Some(*c),
                    _ => None,
                };
                let options = mitcad_model::ReplaceOptions {
                    own_values: false,
                    occurrence,
                    all,
                    with,
                    base: base.map(PathBuf::from),
                    name,
                    parameters,
                    config: None,
                    modeled_threads,
                };
                // Replace becomes Build-aware (mitcad#4345): a Build part's
                // record, what it added and a mount move to the replacement,
                // in the same undo step; refused, with nothing changed, when
                // a mounted component's replacement has no mount setup.
                let old = self.assembly().occurrence(occurrence).map(|o| o.component);
                let record = old
                    .and_then(|c| self.assembly().component(c))
                    .and_then(|c| c.build.clone());
                // A shaft in a hole needs no mount setup (mitcad#4605).
                let mounted = record.as_ref().is_some_and(|r| {
                    r.role == mitcad_model_build::BuildRole::Mounted
                        && !mitcad_model_build::is_shaft_mount(r)
                });
                // A profile's replacement that is no profile of a library is
                // no Build part (mitcad#7465): said also when other places
                // of the profile stay.
                let profile = record
                    .as_ref()
                    .is_some_and(|r| r.role == mitcad_model_build::BuildRole::Profile);
                let mut setup_needed = false;
                let (done, mut warnings) = self.as_one_step(|doc| {
                    use mitcad_model_build::MountBuild;
                    // A mount reads the replacement's frames: after it.
                    // A replacement of the design without a mount setup
                    // (mitcad#4374): set up by the picks first, or later.
                    if let (Some(old), Some(new)) = (old, replacement) {
                        let without = mounted && !doc.has_mount_setup(new);
                        match (&mount_setup, without) {
                            (Some(ReplaceMountSetup::Picks(picks)), true) => {
                                doc.mount_setup(&mitcad_model::MountSetupInput {
                                    component: new,
                                    face: picks.face.clone(),
                                    holes: picks.holes.clone(),
                                    name: picks.name.clone(),
                                })?;
                                doc.build_mount_before_replace(old, new)?;
                            }
                            (Some(ReplaceMountSetup::Later), true) => {
                                doc.build_mount_before_replace_later(old, new)?;
                            }
                            _ => doc.build_mount_before_replace(old, new)?,
                        }
                    }
                    let done = doc.replace_component(&options)?;
                    let new = done.component;
                    let warnings = match old {
                        Some(old) if done.removed => {
                            let without = mounted && !doc.has_mount_setup(new);
                            match (&mount_setup, without) {
                                (Some(ReplaceMountSetup::Picks(picks)), true) => {
                                    doc.mount_setup(&mitcad_model::MountSetupInput {
                                        component: new,
                                        face: picks.face.clone(),
                                        holes: picks.holes.clone(),
                                        name: picks.name.clone(),
                                    })?;
                                    doc.build_follow_replace(old, record, new)?
                                }
                                (Some(ReplaceMountSetup::Later), true) => {
                                    setup_needed = true;
                                    doc.build_follow_replace_later(old, record, new)?
                                }
                                _ => doc.build_follow_replace(old, record, new)?,
                            }
                        }
                        _ => Vec::new(),
                    };
                    Ok((done, warnings))
                })?;
                let mut answer = replaced_json(&done);
                // Its threads that stay cosmetic (mitcad#7715).
                if modeled_threads {
                    let kept = self.threads_left_cosmetic(done.component);
                    super::mounts::tell_cosmetic_threads(&mut answer, Some(kept));
                }
                if profile {
                    let is_part = self
                        .assembly()
                        .component(done.component)
                        .is_some_and(|c| c.build.is_some());
                    answer["build_part"] = json!(is_part);
                    if !is_part && !done.removed {
                        warnings.push(format!(
                            "{} is no Build part: it is not in the cut list any more",
                            done.name
                        ));
                    }
                }
                if !warnings.is_empty() {
                    answer["warnings"] = json!(warnings);
                }
                if setup_needed {
                    answer["mount_setup_needed"] = json!(true);
                }
                answer
            }
            ComponentCommand::SetComponentColor { component, color } => {
                let uid = self.component_ref(&component)?;
                self.set_component_color(uid, color)?;
                json!({"component": uid, "color": color})
            }
            ComponentCommand::UpdateAssemblyProjections {
                assembly,
                file,
                repair,
                sources,
                base,
            } => {
                let base = base.map(PathBuf::from);
                let done = self.update_assembly_projections(
                    &assembly,
                    Path::new(&file),
                    repair,
                    &sources,
                    base.as_deref(),
                )?;
                serde_json::to_value(&done).map_err(|e| ApiError(e.to_string()))?
            }
            ComponentCommand::FoldOccurrenceMove { feature } => {
                let kept = self.fold_occurrence_move(feature)?;
                let a = self.assembly();
                let occurrences: Vec<Value> = kept
                    .iter()
                    .filter_map(|uid| a.occurrence(*uid))
                    .map(|o| {
                        json!({"occurrence": o.uid, "name": a.occurrence_name(o.uid),
                               "transform": matrix_rows(&o.transform)})
                    })
                    .collect();
                json!({"deleted": feature, "occurrences": occurrences})
            }
        })
    }

    fn reparent_json(&self, query: &ReparentQuery) -> Result<Value, ApiError> {
        let a = self.assembly();
        let source = self.path_ref(&query.occurrence)?;
        // The occurrences that go with it (mitcad#1847).
        let mut sources = vec![source.clone()];
        for other in &query.with {
            let path = self.path_ref(other)?;
            if !sources.contains(&path) {
                sources.push(path);
            }
        }
        let label = |path: &[OccurrenceUid]| {
            if path.is_empty() {
                a.root_name.clone()
            } else {
                format!("{}/{}", a.root_name, a.path_name(path))
            }
        };
        // An occurrence by its uid, name and path.
        let row = |path: &[OccurrenceUid]| {
            let uid = *path.last()?;
            Some(json!({"occurrence": uid, "name": a.occurrence_name(uid),
                        "path": OccurrencePath(path.to_vec()), "path_name": label(path)}))
        };
        let mut problems: Vec<String> = Vec::new();
        for path in &sources {
            if let Err(e) = self.reparent_source(path) {
                problems.push(e.to_string());
            }
        }
        let Some((&uid, parents)) = source.split_last() else {
            let root = json!({"occurrence": null, "path": "", "path_name": a.root_name,
                              "problems": problems, "destinations": []});
            return Ok(root);
        };
        let occurrence = a
            .occurrence(uid)
            .ok_or_else(|| ApiError(format!("occurrence {uid} does not exist")))?;
        // What moves with them: their components and everything placed in
        // them (named from the occurrence when several move).
        let several = sources.len() > 1;
        let mut inside = Vec::new();
        let mut components = Vec::new();
        let mut listed = Vec::new();
        for path in &sources {
            let Some(moved) = path.last().and_then(|o| a.occurrence(*o)) else {
                continue;
            };
            let top = if several {
                format!("{}/", a.occurrence_name(moved.uid))
            } else {
                String::new()
            };
            listed.extend(row(path.as_slice()));
            if !components.contains(&moved.component) {
                components.push(moved.component);
            }
            let mut todo = vec![(moved.component, top)];
            while let Some((component, prefix)) = todo.pop() {
                if inside.len() > 4096 {
                    break; // a guard against cycles in loaded data
                }
                for child in a.children(component) {
                    let name = format!("{prefix}{}", a.occurrence_name(child.uid));
                    inside.push(name.clone());
                    if !components.contains(&child.component) {
                        components.push(child.component);
                    }
                    todo.push((child.component, format!("{name}/")));
                }
            }
        }
        inside.sort();
        let bodies: usize = components
            .iter()
            .map(|c| self.component_bodies(*c).len())
            .sum();
        let features = self
            .features()
            .filter(|f| components.contains(&f.component))
            .count();
        // The rest of the rigid groups that hold them, which Move to
        // Component offers to move with them (mitcad#1847).
        let group: Vec<Value> = self
            .rigid_group_of(&sources)
            .iter()
            .filter_map(|path| row(path.as_slice()))
            .collect();
        let live = self.live_assembly();
        let mut destinations = Vec::new();
        for component in
            std::iter::once(ComponentUid::ROOT).chain(a.components.iter().map(|c| c.uid))
        {
            // Not the placements a Remove Component step ended (mitcad#8216).
            for path in live.paths_to(component) {
                // Each blocker on its own (mitcad#1847: the picker shows
                // them under the row), and joined.
                let reasons = self.plan_reparent_all(&sources, &path).err();
                let reason = reasons.as_ref().map(|blockers| blockers.join("; "));
                let parent_occurrence =
                    OccurrencePath(path[..path.len().saturating_sub(1)].to_vec());
                destinations.push(json!({
                    "component": component, "name": a.name(component),
                    "occurrence": OccurrencePath(path.clone()), "path": label(&path),
                    "parent_occurrence": parent_occurrence,
                    "current": path == parents,
                    "eligible": reason.is_none(), "reason": reason.unwrap_or_default(),
                    "reasons": reasons.unwrap_or_default(),
                }));
            }
        }
        let mut value = json!({
            "occurrence": uid,
            "name": a.occurrence_name(uid),
            "path": OccurrencePath(source.clone()),
            "path_name": label(&source),
            "component": occurrence.component,
            "component_name": a.name(occurrence.component),
            "parent": occurrence.parent,
            "parent_path": label(parents),
            "grounded": occurrence.grounded,
            "occurrences": listed,
            "rigid_group": group,
            "contents": {"occurrences": inside, "components": components.len(),
                         "bodies": bodies, "features": features},
            "problems": problems,
            "destinations": destinations,
        });
        if let Some(parent) = &query.parent {
            let destination = self.path_ref(parent)?;
            value["plan"] = match self.plan_reparent_all(&sources, &destination) {
                Ok(plan) => {
                    let moved: Vec<Value> = plan
                        .moved
                        .iter()
                        .map(|m| json!(OccurrencePath(plan.path_of(m))))
                        .collect();
                    json!({
                        "eligible": true, "parent": plan.destination,
                        "parent_path": label(&plan.destination_path),
                        "from": plan.parent, "from_path": label(plan.from_path()),
                        "path": OccurrencePath(plan.path()), "moved": moved,
                        "transform": matrix_rows(&plan.first().transform),
                        "updates": plan.updates, "features": self.carried_json(&plan),
                        "problems": [],
                    })
                }
                Err(blockers) => json!({"eligible": false, "problems": blockers, "updates": [],
                                        "features": []}),
            };
        }
        Ok(value)
    }

    fn components_json(&self) -> Value {
        let a = self.assembly();
        // Without the placements Remove Component steps ended (mitcad#8216):
        // the tree and the counts below.
        let live = self.live_assembly();
        // Components with variants (mitcad#2691), which the Browser shows
        // as one entry.
        // Each component's options are configured once for all that is said
        // of them here, and what lists all features, occurrences or linked
        // components is gone through once (mitcad#7018).
        let options = OptionsOnce::default();
        let mut variants: BTreeMap<ComponentUid, Rc<VariantFamily>> = BTreeMap::new();
        for family in self.variant_families_in(&options) {
            let family = Rc::new(family);
            for uid in &family.components {
                variants.entry(*uid).or_insert_with(|| Rc::clone(&family));
            }
        }
        let linked_in = a.linked_in_all();
        let mut features_of: BTreeMap<ComponentUid, Vec<FeatureUid>> = BTreeMap::new();
        for f in self.features() {
            features_of.entry(f.component).or_default().push(f.uid);
        }
        let mut placed: BTreeMap<ComponentUid, usize> = BTreeMap::new();
        for o in &live.occurrences {
            if self.placement(o.uid).is_some() {
                *placed.entry(o.component).or_default() += 1;
            }
        }
        let component = |uid: ComponentUid| {
            let def = a.component(uid);
            let features = features_of.get(&uid).map_or(&[][..], Vec::as_slice);
            let tree = def
                .and_then(|d| d.link.as_ref())
                .and_then(|l| l.tree.as_ref());
            let bodies: Vec<BodyUid> = self
                .component_bodies(uid)
                .into_iter()
                .filter(|body| tree.is_none_or(|tree| !tree.is_envelope_body(*body)))
                .collect();
            let mut value = json!({
                "uid": uid,
                "name": a.name(uid),
                "created_by": def.and_then(|d| d.created_by),
                "link": def.and_then(|d| d.link.as_ref()).map(|l| l.path.clone()),
                "library": def.and_then(|d| d.library.as_ref()),
                "features": features,
                "bodies": bodies,
                "occurrences": placed.get(&uid).copied().unwrap_or(0),
                // Design policy (mitcad#220).
                "policy": super::policy::policy_json(&a.policy(uid)),
            });
            // Where the name of one linked from a design file is from
            // (mitcad#7917).
            if let Some(from) = def.and_then(mitcad_model::assembly::ComponentDef::name_from) {
                value["name_from"] = json!(from);
            }
            // A linked component shown by its envelope: its detail size
            // (mitcad#1271).
            if let Some(detail) = def.and_then(|d| d.link.as_ref()).and_then(|l| l.envelope) {
                value["envelope"] = json!(detail);
            }
            // A link to chosen parts of its design (mitcad#2130).
            if let Some(parts) = def
                .and_then(|d| d.link.as_ref())
                .and_then(|l| l.parts.as_deref())
            {
                value["link_parts"] = link_parts_value(Some(parts));
            }
            // A whole design linked with its components (mitcad#2209):
            // the linked component says so, and each of its components
            // names it.
            // Read in options of its own (mitcad#2695): the row it starts
            // from, its values as written, the row its values match,
            // whether its rows are the only combinations (an open table's
            // rows are presets, mitcad#2691) and what is wrong with them;
            // null without.
            let options_json = |o: &mitcad_model::ComponentOptions| {
                let closed = o
                    .configured
                    .as_ref()
                    .is_some_and(|c| c.state.configurations.closed);
                json!({"config": o.config, "parameters": o.parameters,
                       "row": o.combination.row, "closed": closed, "error": o.error})
            };
            if tree.is_some() {
                value["link_tree"] = json!(true);
                value["link_options"] = options
                    .of(self, uid)
                    .map_or(Value::Null, |o| options_json(&o));
            } else if def
                .is_some_and(|d| d.link.is_some() && d.library.is_none() && d.build.is_none())
                && let Some(o) = options.of(self, uid).filter(|o| {
                    o.config.is_some()
                        || o.configured
                            .as_ref()
                            .is_some_and(|c| !c.state.configurations.rows.is_empty())
                })
            {
                // A design file without components linked in one of its
                // rows (a derived part of the file, mitcad#4254) says its
                // row the same way; one with options but no rows says
                // nothing here.
                value["link_options"] = options_json(&o);
            }
            // A circuit board linked from its file: its options
            // (mitcad#2847, Board Options…).
            if let Some(board) = def.and_then(|d| d.link.as_ref()).and_then(|l| l.board) {
                value["board"] = crate::boards::options_json(&board);
            }
            if let Some(linked) = linked_in.get(&uid) {
                value["linked_in"] = json!(linked);
            }
            // Named by a text formula (mitcad#3861): the formula, and why
            // the name is not its value now (null when it is).
            if let Some(formula) = self.component_name_formula(uid) {
                value["name_formula"] =
                    json!({"formula": formula.formula, "problem": formula.problem});
            }
            // Inserted with options whose source keeps values per
            // occurrence (mitcad#2691): those values, and the family of
            // its variants with the entry's name.
            if let Some(values) = self.per_occurrence_values_in(uid, &options) {
                value["per_occurrence"] = json!(values);
            }
            if let Some(family) = variants.get(&uid) {
                value["variants"] = json!({"name": family.name, "components": family.components});
            }
            // The empty component of a referenced file an import did not
            // find: the file's path as saved (mitcad#2658, Locate Missing
            // File).
            if let Some(saved) = def.and_then(|d| d.missing_file.as_deref()) {
                value["missing_file"] = json!(saved);
            }
            // The color chosen for it in the Browser (mitcad#3134): a slot
            // of the application's component palette.
            if let Some(color) = def.and_then(|d| d.color) {
                value["color"] = json!(color);
            }
            // The order given to its folders in the browser (mitcad#8211), by
            // list; those it does not name come after them.
            if let Some(lists) = self.state().folder_order.get(&uid) {
                let order: BTreeMap<FolderListKind, Vec<String>> = lists
                    .iter()
                    .map(|(kind, kept)| {
                        let mut folders = self.browser_folders(uid, *kind);
                        folders.retain(|folder| kept.contains(folder));
                        (*kind, folders)
                    })
                    .filter(|(_, folders)| !folders.is_empty())
                    .collect();
                if !order.is_empty() {
                    value["folder_order"] = json!(order);
                }
            }
            // Options to change in its Edit Options card (mitcad#2865):
            // the Browser's gear on its row.
            if self.component_has_options(uid) {
                value["has_options"] = json!(true);
            }
            // The features of its source that failed while others of its
            // bodies are here, and the feature that warns of them
            // (mitcad#7658: the Browser marks its row).
            if let Some(found) = self.source_failures(uid) {
                value["source_failures"] = json!({
                    "source": found.source,
                    "feature": self.source_feature(uid),
                    "failures": found.failures,
                });
            }
            value
        };
        let mut components = vec![component(ComponentUid::ROOT)];
        components.extend(a.components.iter().map(|c| component(c.uid)));
        json!({
            "active": a.active,
            // The preset the design is by its root's policy and structure
            // (mitcad#3547: the Browser Root's icon); null for a custom one.
            "design_preset": self.design_preset().map(|p| p.id()),
            "components": components,
            "occurrences": self.occurrence_tree(
                &live,
                &live.children_by_parent(),
                ComponentUid::ROOT,
                &[],
                Transform::IDENTITY,
            ),
        })
    }

    fn instances_json(&self, query: &InstancesQuery) -> Result<Value, ApiError> {
        let a = self.assembly();
        let kernel = self.kernel();
        if query.shown && query.hidden {
            return Err(ApiError(
                "give hidden or shown, not both: shown lists only what the view shows".into(),
            ));
        }
        if query.display_state.is_some() && query.hidden {
            return Err(ApiError(
                "give hidden or display_state, not both: a display state lists only what it shows"
                    .into(),
            ));
        }
        let instances = if let Some(name) = &query.display_state {
            self.display_state_instances(name)?
        } else if query.shown {
            self.shown_instances()
        } else {
            self.instances()
        };
        let mut out = Vec::new();
        for i in instances {
            if !(i.visible || query.hidden) {
                continue;
            }
            let mut value = json!({
                "path": i.path,
                "occurrence": i.path_name,
                "component": i.component,
                "component_name": a.name(i.component),
                "body": i.body,
                "name": i.name,
                "visible": i.visible,
                "transform": matrix4(&i.transform),
            });
            // The body or an occurrence on its path (mitcad#1093).
            if i.transparent {
                value["transparent"] = json!(true);
            }
            // A machined occurrence's piece (mitcad#2131): the body of
            // the component it stands for.
            if let Some(source) = self.machined_occurrences().replaced_by(i.body) {
                value["machined_from"] = json!(source);
            }
            // A wing that only shows where its structure is (mitcad#7196).
            self.mark_reference(i.body, &mut value);
            if query.properties {
                let error =
                    |e: mitcad_model::kernel::KernelError| ApiError(format!("{}: {e}", i.name));
                let shape = self
                    .body_shape(i.body)
                    .ok_or_else(|| ApiError(format!("body {} has no shape", i.body)))?;
                let placed = if i.transform.is_identity() {
                    shape.clone()
                } else {
                    kernel
                        .transform_shape(shape, &i.transform, None)
                        .map_err(error)?
                };
                let mass = kernel.mass_properties(&placed).map_err(error)?;
                value["volume"] = json!(mass.volume);
                value["area"] = json!(mass.area);
                value["center"] = json!(mass.center);
                if let Some(bounds) = kernel.bounding_box(&placed).map_err(error)? {
                    value["bbox"] = json!({"min": bounds.min, "max": bounds.max});
                }
            }
            out.push(value);
        }
        Ok(Value::Array(out))
    }

    fn save_component_json(&self, query: &SaveComponentQuery) -> Result<Value, ApiError> {
        let uid = self.component_ref(&query.component)?;
        let name = self.assembly().name(uid);
        Ok(match self.component_design_references(uid) {
            Ok(references) => json!({"component": uid, "name": name,
                                     "references": cut_references_json(&references),
                                     "blocked": null}),
            Err(e) => json!({"component": uid, "name": name, "references": [],
                             "blocked": e.to_string()}),
        })
    }
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait ComponentsLocal<K: Kernel> {
    /// An occurrence path from the root by uids (`O1/O4`) or names
    /// (`Arm:1/Pin:2`); the empty text is the root.
    fn path_ref(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError>;

    /// A placement still in the design: its path from the root
    /// ([`Self::path_ref`]), or its occurrence alone where the design
    /// places that once.
    fn placement_ref(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError>;

    /// The features that place a moved occurrence and go with it
    /// (mitcad#301): `name`, `from`/`from_name` (its component), `to`/
    /// `to_name` (the new parent) and `split` (the new feature that takes
    /// the occurrence's part of it, or null when it goes whole).
    fn carried_json(&self, plan: &mitcad_model::internal::document::ReparentPlan) -> Vec<Value>;

    /// The occurrences placed in `parent`, which `path` leads to, with
    /// those inside them; `children` are every component's in `live`, the
    /// assembly without the placements ended at the marker.
    fn occurrence_tree(
        &self,
        live: &mitcad_model::assembly::Assembly,
        children: &BTreeMap<ComponentUid, Vec<&Occurrence>>,
        parent: ComponentUid,
        path: &[OccurrenceUid],
        at: Transform,
    ) -> Vec<Value>;
}

impl<K: Kernel> ComponentsLocal<K> for Document<K> {
    fn path_ref(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError> {
        self.assembly()
            .find_path(text)
            .ok_or_else(|| ApiError(format!("no occurrence path {text}")))
    }

    fn placement_ref(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError> {
        let a = self.assembly();
        if let Some(path) = a.find_path(text) {
            return Ok(path);
        }
        let uid = self.occurrence_ref(text)?;
        let live = self.live_assembly();
        let mut paths: Vec<Vec<OccurrenceUid>> = a
            .occurrence(uid)
            .map(|o| live.paths_to(o.component))
            .unwrap_or_default()
            .into_iter()
            .filter(|path| path.last() == Some(&uid))
            .collect();
        match paths.len() {
            1 => Ok(paths.remove(0)),
            0 => Err(ApiError(format!(
                "{} is not placed in the design at this point of the timeline",
                a.occurrence_name(uid)
            ))),
            n => Err(ApiError(format!(
                "{} is placed {n} times: {}; give one of these paths",
                a.occurrence_name(uid),
                paths
                    .iter()
                    .map(|path| OccurrencePath(path.clone()).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    fn carried_json(&self, plan: &mitcad_model::internal::document::ReparentPlan) -> Vec<Value> {
        let a = self.assembly();
        plan.carried
            .iter()
            .map(|c| {
                json!({"name": c.name, "from": c.from, "from_name": a.name(c.from),
                       "to": c.to, "to_name": a.name(c.to), "split": c.split})
            })
            .collect()
    }

    fn occurrence_tree(
        &self,
        live: &mitcad_model::assembly::Assembly,
        children: &BTreeMap<ComponentUid, Vec<&Occurrence>>,
        parent: ComponentUid,
        path: &[OccurrenceUid],
        at: Transform,
    ) -> Vec<Value> {
        let a = self.assembly();
        if path.len() > 64 {
            return Vec::new();
        }
        children
            .get(&parent)
            .into_iter()
            .flatten()
            .filter(|o| self.placement(o.uid).is_some())
            .map(|o| {
                let mut path = path.to_vec();
                path.push(o.uid);
                (o, path)
            })
            // Not a placement a Remove Component step ended (mitcad#8216).
            .filter(|(_, path)| !live.ended().ends(path))
            .map(|(o, path)| {
                // Inside flexible occurrences where it is for them (mitcad#1793,
                // nested mitcad#1805).
                let placement = self
                    .placement_after(&path[..path.len() - 1], o.uid)
                    .unwrap_or(o.transform);
                let world = at.after(&placement);
                let mut value = json!({
                    "uid": o.uid,
                    "name": a.occurrence_name(o.uid),
                    "path": a.path_name(&path),
                    "component": o.component,
                    "transform": matrix_rows(&placement),
                    "world": matrix4(&world),
                    "grounded": o.grounded,
                    "visible": o.visible,
                    "children":
                        self.occurrence_tree(live, children, o.component, &path, world),
                });
                if let Some(envelope) = a
                    .component(o.component)
                    .and_then(|c| c.link.as_ref())
                    .and_then(|link| link.tree.as_ref())
                    .and_then(|tree| tree.envelope(o.uid))
                    .filter(|envelope| self.body_shape(envelope.body()).is_some())
                {
                    value["envelope"] = json!(envelope.detail);
                    value["envelope_body"] = json!(envelope.body());
                }
                // Drawn see-through with its contents (mitcad#1093).
                if o.transparent {
                    value["transparent"] = json!(true);
                }
                // A copy a pattern of components made (mitcad#3657): the
                // pattern, which Release from Pattern takes it from.
                if let Some(pattern) = &o.pattern {
                    value["pattern"] = json!(pattern.feature);
                }
                // Its Assembly Pose (mitcad#3494), unless it is an unjoined
                // one's default (off, not posed).
                let pose = self.assembly_pose(o.uid);
                if pose.on || pose.posed || pose.joined {
                    value["assembly_pose"] =
                        json!({"on": pose.on, "posed": pose.posed, "joined": pose.joined});
                }
                // Machined by assembly cuts here (mitcad#2131): the cuts
                // and what the browser row says.
                if let Some(machined) = self.machined_occurrences().at(&path) {
                    value["machined"] = json!({
                        "cuts": machined.cuts,
                        "bodies": machined.replaced.keys().collect::<Vec<_>>(),
                        "note": mitcad_model::assembly_cut::MACHINED_NOTE,
                    });
                }
                // The folder of its parent's occurrences it is in
                // (mitcad#2103).
                if let Some(folder) = &o.folder {
                    value["folder"] = json!(folder);
                }
                // Flexible in its parent (mitcad#1793), with the values of
                // its component's joints for it.
                if o.flexible.is_some() {
                    value["flexible"] = json!(true);
                    let values: Map<String, Value> = self
                        .flexible_joint_values(o.uid)
                        .iter()
                        .map(|(uid, motions)| {
                            let motions: Map<String, Value> = motions
                                .iter()
                                .map(|(m, v)| (m.as_str().to_owned(), json!(v)))
                                .collect();
                            (uid.to_string(), Value::Object(motions))
                        })
                        .collect();
                    value["joint_values"] = Value::Object(values);
                }
                // The condition it is shown under (mitcad#800), the
                // parameters it uses, and why it does not hold.
                if let Some(text) = self.occurrence_visible_when(o.uid) {
                    value["visible_when"] = json!(text);
                    value["dependencies"] =
                        json!(mitcad_model::DocState::expression_parameters([text]));
                    if let Some(warning) = self.state().occurrence_binding_warning(o.uid) {
                        value["warnings"] = json!([warning]);
                    }
                }
                value
            })
            .collect()
    }
}

/// The folder of its component's Sketches or Construction folder a feature
/// is in, if any (mitcad#7754): what the queries list as `"folder"`.
pub(crate) fn feature_folder<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Option<&str> {
    doc.feature(uid)
        .and_then(|entry| doc.state().feature_folder(entry))
}
