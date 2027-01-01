// SPDX-License-Identifier: MIT
//! Mass property overrides (mitcad#5822, `document/mass_overrides.rs`;
//! `reference/construction-measure.md`, "Mass property overrides"): the
//! commands `override_mass_properties` and `restore_mass_properties`, and
//! the queries `mass_overrides` and `check_mass_properties` (what the
//! command would refuse of values still being typed). Physical Properties
//! and the Center of Mass marker resolve the overrides
//! (`physical_extent.rs`, `resolve_masses`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::physical_extent::{
    ComponentScopeOps, inherited_from_json, mass_target_json, mass_values_json,
};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{
    Document, MassOverride, MassTarget, check_mass, check_mass_center, check_mass_inertia,
};

/// Moments of inertia about the center of mass along the target's own
/// axes, kg mm²: the tensor's entries (the products are `-∫xy dm`, as the
/// `properties` query's `inertia`); the products 0 when left out.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InertiaArg {
    ixx: f64,
    iyy: f64,
    izz: f64,
    #[serde(default)]
    ixy: f64,
    #[serde(default)]
    ixz: f64,
    #[serde(default)]
    iyz: f64,
}

impl InertiaArg {
    fn tensor(&self) -> [[f64; 3]; 3] {
        MassOverride::tensor([self.ixx, self.iyy, self.izz, self.ixy, self.ixz, self.iyz])
    }
}

/// A mass in `unit` (`kg`, the default, or `g`) in kg.
fn kilograms(mass: f64, unit: Option<&str>) -> Result<f64, ApiError> {
    match unit.map(str::trim) {
        None | Some("kg") => Ok(mass),
        Some("g") => Ok(mass / 1000.0),
        Some(other) => Err(ApiError(format!("unknown mass unit “{other}” (kg or g)"))),
    }
}

/// The `check_mass_properties` query (mitcad#6172): the values
/// `override_mass_properties` would take, each optional, so that a dialog
/// asks about those typed so far.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckMassQuery {
    #[serde(default)]
    mass: Option<f64>,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    center: Option<[f64; 3]>,
    #[serde(default)]
    inertia: Option<InertiaArg>,
}

/// What `override_mass_properties` would refuse of the values given:
/// `problems`, `field` (`mass`, `center` or `inertia`) and `message` each,
/// empty when it would take them all. Nothing changes.
pub(crate) fn check_json(query: &CheckMassQuery) -> Result<Value, ApiError> {
    let mass = query
        .mass
        .map(|mass| kilograms(mass, query.unit.as_deref()))
        .transpose()?;
    let checked = [
        ("mass", mass.map(check_mass)),
        ("center", query.center.as_ref().map(check_mass_center)),
        (
            "inertia",
            query
                .inertia
                .as_ref()
                .map(|inertia| check_mass_inertia(&inertia.tensor())),
        ),
    ];
    let problems: Vec<Value> = checked
        .into_iter()
        .filter_map(|(field, result)| {
            let message = result?.err()?;
            Some(json!({"field": field, "message": message}))
        })
        .collect();
    Ok(json!({"problems": problems}))
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum MassOverrideCommand {
        // Sets the override of a body (with `occurrence`, of the body at
        // that placement only), a component's definition or one
        // occurrence; replaces one it had.
        "override_mass_properties" => Override {
            #[serde(default)]
            body: Option<BodyUid>,
            /// A component by uid (`C2`) or name.
            #[serde(default)]
            component: Option<String>,
            /// An occurrence path by uids (`O1/O4`) or names (`Arm:1`).
            #[serde(default)]
            occurrence: Option<String>,
            mass: f64,
            /// `kg` (the default) or `g`.
            #[serde(default)]
            unit: Option<String>,
            /// mm, in the target's own coordinates; left out: the
            /// calculated center.
            #[serde(default)]
            center: Option<[f64; 3]>,
            /// Left out: the calculated inertia scaled with the mass.
            #[serde(default)]
            inertia: Option<InertiaArg>,
        },
        // Takes a target's override away: the calculated values (or an
        // override above it) count again.
        "restore_mass_properties" => Restore {
            #[serde(default)]
            body: Option<BodyUid>,
            #[serde(default)]
            component: Option<String>,
            #[serde(default)]
            occurrence: Option<String>,
        },
    }
}

/// The target the fields name.
fn target<K: Kernel>(
    doc: &Document<K>,
    body: Option<BodyUid>,
    component: Option<&str>,
    occurrence: Option<&str>,
) -> Result<MassTarget, ApiError> {
    let path = occurrence
        .map(|text| {
            doc.assembly()
                .find_path(text)
                .filter(|path| !path.is_empty())
                .ok_or_else(|| {
                    ApiError(format!(
                        "there is no occurrence “{}”; the components query lists them",
                        text.trim()
                    ))
                })
        })
        .transpose()?;
    match (body, component, path) {
        (Some(body), None, path) => {
            if doc.body_shape(body).is_none() {
                return Err(ApiError(format!(
                    "body {body} does not exist at the timeline marker"
                )));
            }
            Ok(match path {
                Some(path) => MassTarget::BodyAt(body, path),
                None => MassTarget::Body(body),
            })
        }
        (None, Some(component), None) => {
            Ok(MassTarget::Component(doc.component_by_text(component)?))
        }
        (None, component, Some(path)) => {
            if let Some(component) = component {
                let named = doc.component_by_text(component)?;
                let placed = path
                    .last()
                    .and_then(|o| doc.assembly().occurrence(*o))
                    .map(|o| o.component);
                if placed != Some(named) {
                    return Err(ApiError(format!(
                        "occurrence {} does not place {}",
                        doc.assembly().path_name(&path),
                        doc.assembly().name(named)
                    )));
                }
            }
            Ok(MassTarget::Occurrence(path))
        }
        (Some(_), Some(_), _) => Err(ApiError(
            "give a body or a component, not both (a body at one placement takes `occurrence`)"
                .to_owned(),
        )),
        (None, None, None) => Err(ApiError(
            "name a body, a component or an occurrence".to_owned(),
        )),
    }
}

/// Runs a mass override command: the target (`target`, with its `name`)
/// and, for an override, the values stored (`stored`); `changed` false
/// when nothing changed (no undo step).
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: MassOverrideCommand,
) -> Result<Value, ApiError> {
    match command {
        MassOverrideCommand::Override {
            body,
            component,
            occurrence,
            mass,
            unit,
            center,
            inertia,
        } => {
            let target = target(doc, body, component.as_deref(), occurrence.as_deref())?;
            let value = MassOverride {
                mass: kilograms(mass, unit.as_deref())?,
                center,
                inertia: inertia.map(|i| i.tensor()),
            };
            let changed = doc.set_mass_override(target.clone(), Some(value))?;
            Ok(json!({
                "target": mass_target_json(doc, &target),
                "stored": mass_values_json(&value),
                "changed": changed,
            }))
        }
        MassOverrideCommand::Restore {
            body,
            component,
            occurrence,
        } => {
            let target = target(doc, body, component.as_deref(), occurrence.as_deref())?;
            let changed = doc.set_mass_override(target.clone(), None)?;
            Ok(json!({"target": mass_target_json(doc, &target), "changed": changed}))
        }
    }
}

/// The `mass_overrides` query: every override, `target` (with `name`) and
/// `stored`, in the targets' order (bodies, bodies at a placement,
/// components, occurrences); `inherited`, when there are any, those that
/// linked designs give targets without one here (mitcad#8185), each with the
/// linked component (`from`).
pub(crate) fn overrides_json<K: Kernel>(doc: &Document<K>) -> Value {
    let overrides: Vec<Value> = doc
        .mass_overrides()
        .iter()
        .map(|(target, value)| {
            json!({"target": mass_target_json(doc, target), "stored": mass_values_json(value)})
        })
        .collect();
    let inherited: Vec<Value> = doc
        .inherited_mass_overrides()
        .into_iter()
        .map(|(from, target, bodies, value)| {
            let mut target = mass_target_json(doc, &target);
            if !bodies.is_empty() {
                target["bodies"] = json!(bodies);
            }
            json!({"target": target, "stored": mass_values_json(&value),
                   "from": inherited_from_json(doc, from)})
        })
        .collect();
    let mut answer = json!({"overrides": overrides});
    if !inherited.is_empty() {
        answer["inherited"] = Value::Array(inherited);
    }
    answer
}
