// SPDX-License-Identifier: MIT
//! A project's design policy and the user's own design presets
//! (mitcad#4973).
//!
//! - **Own presets**: a set of the nine settings of a design policy and its movement
//!   ([`Policy`]) saved under a name, used wherever a preset is chosen
//!   besides the three built-in ones (`hybrid`, `assembly`, `part`). The
//!   application keeps them (the user's own) and hands them to the model
//!   with [`set_own_presets`]; a name never equals a built-in preset's id or
//!   label.
//! - **A project's design policy** ([`ProjectPolicy`], a shared setting of
//!   the project, `design_policy` in its marker): the default preset of its
//!   new designs and whether the policy is enforced. Soft: only the
//!   template of new designs. Enforced: the root of every design of the
//!   project keeps a policy within one of the allowed presets
//!   ([`ProjectPolicy::fits`]); a root may be stricter than its preset,
//!   and a change that loosens it beyond them is refused
//!   ([`ProjectPolicy::refusal`]). The own presets the project uses are
//!   stored in it by value, so that everyone who opens the project has
//!   them. A design that does not match stays as it is; from then on only
//!   changes toward the policy are accepted in it.
//!
//! - **Stored names that became built-in** (mitcad#5953): an own preset
//!   saved before a built-in preset took its name (`Drawing`, `Drawing
//!   Only`, mitcad#5815) is read as `<name> (own)`
//!   ([`stored_presets_from_json`], [`ProjectPolicy::from_stored_json`]),
//!   not refused with the whole list; a name typed now is still checked
//!   ([`check_preset_name`]).
//!
//! The model knows no project: the document is given its project's policy
//! (`Document::set_project_policy`, the bridge reads it from the marker of
//! the project a design file is in, [`of_file`]).

use std::path::Path;
use std::sync::RwLock;

use serde_json::{Map, Value, json};

use crate::policy::{DesignPreset, Movement, Policy, Setting};

/// The built-in presets' ids, in the order the application lists them.
pub const BUILT_IN: [&str; 4] = ["hybrid", "assembly", "part", "drawing"];
/// The longest name of an own preset, in characters.
pub const MAX_PRESET_NAME: usize = 80;
/// The most own presets kept (the user's, and those a project stores).
pub const MAX_OWN_PRESETS: usize = 200;

/// A set of the nine settings saved under a name (mitcad#4973).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPreset {
    pub name: String,
    pub policy: Policy,
}

/// What a new design starts with: a built-in preset's layout, or an own
/// preset's settings on the root alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPreset {
    BuiltIn(DesignPreset),
    Own(Policy),
}

impl StartPreset {
    /// The root's policy of a design that starts with it.
    pub fn root_policy(self) -> Policy {
        match self {
            Self::BuiltIn(DesignPreset::Hybrid) => Policy::GENERAL,
            Self::BuiltIn(DesignPreset::Assembly) => Policy::ASSEMBLY,
            Self::BuiltIn(DesignPreset::Component) => Policy::PART,
            Self::BuiltIn(DesignPreset::DrawingOnly) => Policy::DRAWING_ONLY,
            Self::Own(policy) => policy,
        }
    }
}

/// A built-in preset's label as the application shows it.
pub fn built_in_label(id: &str) -> Option<&'static str> {
    match id {
        "hybrid" | "defaults" => Some("Hybrid"),
        "assembly" => Some("Assembly"),
        "part" => Some("Component"),
        "drawing" => Some("Drawing Only"),
        _ => None,
    }
}

/// How a preset is named in messages: a built-in one by its label, an own
/// one by its name.
pub fn preset_label(id: &str) -> String {
    built_in_label(id).map_or_else(|| id.to_owned(), str::to_owned)
}

/// An own preset's name, trimmed and checked: not empty, at most
/// [`MAX_PRESET_NAME`] characters, no control characters, and not a
/// built-in preset's id or label (in any case) nor `Custom`.
pub fn check_preset_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a preset needs a name".to_owned());
    }
    if name.chars().count() > MAX_PRESET_NAME {
        return Err(format!(
            "a preset's name is at most {MAX_PRESET_NAME} characters"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("a preset's name cannot hold line breaks or tabs".to_owned());
    }
    if built_in_name(name) {
        return Err(format!(
            "{name} is the name of a built-in preset; choose another name"
        ));
    }
    Ok(name.to_owned())
}

/// Whether `name` (trimmed) is a built-in preset's id or label, in any
/// case, or `Custom`.
fn built_in_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    BUILT_IN
        .iter()
        .chain(["defaults", "custom", "component"].iter())
        .any(|id| *id == lower)
        || BUILT_IN
            .iter()
            .filter_map(|id| built_in_label(id))
            .any(|label| label.to_lowercase() == lower)
}

/// A stored own preset read under a new name (mitcad#5953): its name
/// became a built-in preset's after it was saved (`Drawing` and `Drawing
/// Only`, mitcad#5815), so it is told apart as `<name> (own)`, or
/// `<name> (own 2)` and on when that is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedPreset {
    /// The name as stored.
    pub from: String,
    /// The name it is read and used under.
    pub to: String,
}

impl RenamedPreset {
    /// What happened, in words.
    pub fn notice(&self) -> String {
        let RenamedPreset { from, to } = self;
        format!("the own preset {from} is now named {to}: {from} is the name of a built-in preset")
    }
}

/// The name a stored own preset whose name is a built-in preset's is read
/// under: `<name> (own)`, else `<name> (own 2)`, `(own 3)`, … the first
/// `taken` says no preset has.
fn renamed_preset_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (1_usize..)
        .map(|n| {
            if n == 1 {
                format!("{name} (own)")
            } else {
                format!("{name} (own {n})")
            }
        })
        .find(|candidate| !taken(candidate))
        .unwrap_or_default()
}

/// A list of own presets as JSON: `[{"name", "policy": {nine settings}}]`.
pub fn presets_to_json(presets: &[OwnPreset]) -> Value {
    Value::Array(
        presets
            .iter()
            .map(|p| json!({"name": p.name, "policy": p.policy}))
            .collect(),
    )
}

/// Reads a list of own presets (`[{"name", "policy"}]`): names checked
/// ([`check_preset_name`]) and unique (in any case), at most
/// [`MAX_OWN_PRESETS`], each policy's settings true or false (missing ones
/// are their general default).
pub fn presets_from_json(value: &Value) -> Result<Vec<OwnPreset>, String> {
    read_presets(value, false).map(|(presets, _)| presets)
}

/// Reads a stored list of own presets (mitcad#5953: the user's own as
/// saved, a project's design policy's), as [`presets_from_json`], except
/// that a preset whose name has become a built-in preset's since it was
/// saved is kept under a new name ([`RenamedPreset`]), not refused with
/// the whole list. Names typed from now on are checked by
/// [`presets_from_json`].
pub fn stored_presets_from_json(
    value: &Value,
) -> Result<(Vec<OwnPreset>, Vec<RenamedPreset>), String> {
    read_presets(value, true)
}

/// The own presets, and with `stored` those renamed (see
/// [`stored_presets_from_json`]).
fn read_presets(
    value: &Value,
    stored: bool,
) -> Result<(Vec<OwnPreset>, Vec<RenamedPreset>), String> {
    let list = match value {
        Value::Null => return Ok((Vec::new(), Vec::new())),
        Value::Array(list) => list,
        _ => return Err("own presets must be a list".to_owned()),
    };
    if list.len() > MAX_OWN_PRESETS {
        return Err(format!("at most {MAX_OWN_PRESETS} own presets are kept"));
    }
    // The names as stored: a new name is none of them.
    let stored_names: Vec<String> = list
        .iter()
        .filter_map(|item| item.get("name").and_then(Value::as_str))
        .map(|name| name.trim().to_lowercase())
        .collect();
    let mut out: Vec<OwnPreset> = Vec::new();
    let mut renamed: Vec<RenamedPreset> = Vec::new();
    for item in list {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .ok_or("an own preset needs a \"name\"")?;
        let name = match check_preset_name(name) {
            Ok(name) => name,
            Err(_) if stored && built_in_name(name.trim()) => {
                let from = name.trim().to_owned();
                let to = renamed_preset_name(&from, |candidate| {
                    let lower = candidate.to_lowercase();
                    stored_names.contains(&lower)
                        || out.iter().any(|p| p.name.to_lowercase() == lower)
                });
                renamed.push(RenamedPreset {
                    from,
                    to: to.clone(),
                });
                to
            }
            Err(problem) => return Err(problem),
        };
        if out
            .iter()
            .any(|p| p.name.to_lowercase() == name.to_lowercase())
        {
            return Err(format!("two own presets are named {name}"));
        }
        let policy = policy_from_json(item.get("policy").unwrap_or(&Value::Null))
            .map_err(|e| format!("the preset {name}: {e}"))?;
        out.push(OwnPreset { name, policy });
    }
    Ok((out, renamed))
}

/// A policy from an object of settings (missing ones are their general
/// default, true; `movement`, mitcad#5279, `free`, `joints` or `play`,
/// free when missing).
fn policy_from_json(value: &Value) -> Result<Policy, String> {
    let object = value
        .as_object()
        .ok_or("its \"policy\" must be an object of settings")?;
    let mut policy = Policy::GENERAL;
    for (key, value) in object {
        if key == "movement" {
            policy.movement = value
                .as_str()
                .and_then(Movement::from_key)
                .ok_or("`movement` must be free, joints or play")?;
            continue;
        }
        // Drawings only, no model geometry (mitcad#5815).
        if key == "drawing_only" {
            policy.drawing_only = value
                .as_bool()
                .ok_or("`drawing_only` must be true or false")?;
            continue;
        }
        let setting = Setting::ALL
            .into_iter()
            .find(|s| s.key() == key.as_str())
            .ok_or_else(|| format!("unknown setting `{key}`"))?;
        let Value::Bool(on) = value else {
            return Err(format!("`{key}` must be true or false"));
        };
        *setting_mut(&mut policy, setting) = *on;
    }
    Ok(policy)
}

/// The field of `policy` that holds `setting`.
pub fn setting_mut(policy: &mut Policy, setting: Setting) -> &mut bool {
    match setting {
        Setting::Sketches => &mut policy.sketches,
        Setting::Features => &mut policy.features,
        Setting::Components => &mut policy.components,
        Setting::AttachToOthers => &mut policy.attach_to_others,
        Setting::AttachmentsFromOthers => &mut policy.attachments_from_others,
        Setting::FirstSketchAttaches => &mut policy.first_sketch_attaches,
        Setting::FirstSketchAttachmentsFromOthers => {
            &mut policy.first_sketch_attachments_from_others
        }
        Setting::ReferenceOthers => &mut policy.reference_others,
        Setting::ReferencesFromOthers => &mut policy.references_from_others,
    }
}

/// The user's own presets, as the application gave them last.
static OWN_PRESETS: RwLock<Vec<OwnPreset>> = RwLock::new(Vec::new());

/// Sets the user's own presets (the application, at start and when they
/// change): every document and project command of the process uses them.
pub fn set_own_presets(presets: Vec<OwnPreset>) {
    *OWN_PRESETS.write().unwrap_or_else(|e| e.into_inner()) = presets;
}

/// The user's own presets ([`set_own_presets`]).
pub fn own_presets() -> Vec<OwnPreset> {
    OWN_PRESETS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// The own preset named `name` (in any case): the project's stored ones
/// first, then the user's.
pub fn own_preset(name: &str, project: Option<&ProjectPolicy>) -> Option<OwnPreset> {
    let lower = name.trim().to_lowercase();
    project
        .into_iter()
        .flat_map(|p| p.presets.iter().cloned())
        .chain(own_presets())
        .find(|p| p.name.to_lowercase() == lower)
}

/// The policy of a preset by its id (`hybrid`, alias `defaults`, `part`,
/// `assembly`) or an own preset's name ([`own_preset`]).
pub fn preset_policy(name: &str, project: Option<&ProjectPolicy>) -> Option<Policy> {
    Policy::preset(name).or_else(|| own_preset(name, project).map(|p| p.policy))
}

/// What a new design with the preset `name` starts with: a built-in
/// preset's layout, or an own preset's settings ([`own_preset`]). An own
/// preset with exactly a built-in one's settings starts as that one.
pub fn start_preset(name: &str, project: Option<&ProjectPolicy>) -> Option<StartPreset> {
    if let Some(preset) = DesignPreset::from_id(name) {
        return Some(StartPreset::BuiltIn(preset));
    }
    let policy = own_preset(name, project)?.policy;
    Some(
        match [
            Policy::GENERAL,
            Policy::ASSEMBLY,
            Policy::PART,
            Policy::DRAWING_ONLY,
        ]
        .iter()
        .position(|p| *p == policy)
        {
            Some(0) => StartPreset::BuiltIn(DesignPreset::Hybrid),
            Some(1) => StartPreset::BuiltIn(DesignPreset::Assembly),
            Some(2) => StartPreset::BuiltIn(DesignPreset::Component),
            Some(3) => StartPreset::BuiltIn(DesignPreset::DrawingOnly),
            _ => StartPreset::Own(policy),
        },
    )
}

/// The own preset whose settings `policy` has exactly, if any: the
/// project's first, then the user's (what the dialogs show as the preset).
pub fn own_preset_name(policy: &Policy, project: Option<&ProjectPolicy>) -> Option<String> {
    project
        .into_iter()
        .flat_map(|p| p.presets.iter().cloned())
        .chain(own_presets())
        .find(|p| p.policy == *policy)
        .map(|p| p.name)
}

/// The settings `policy` allows and `preset` does not: what takes a root
/// beyond the preset. Without sketches the first sketch's own attachment
/// governs nothing and is not counted (as [`Policy::preset_name`]).
pub fn beyond(policy: &Policy, preset: &Policy) -> Vec<Setting> {
    Setting::ALL
        .into_iter()
        .filter(|s| policy.allows(*s) && !preset.allows(*s))
        .filter(|s| policy.sketches || *s != Setting::FirstSketchAttaches)
        .collect()
}

/// Whether `policy` moves components more freely than `preset`
/// (mitcad#5279): `free` beyond `joints`, either beyond `play`.
pub fn movement_beyond(policy: &Policy, preset: &Policy) -> bool {
    policy.movement.looser_than(preset.movement)
}

/// Whether `policy` lets its owner hold model geometry that `preset`, a
/// Drawing Only one (mitcad#5815), does not: construction geometry and
/// assembly features, which no setting governs.
pub fn geometry_beyond(policy: &Policy, preset: &Policy) -> bool {
    preset.drawing_only && !policy.drawing_only
}

/// Whether `policy` is within `preset`: it allows nothing the preset does
/// not (it may be stricter), its movement (mitcad#5279) and model geometry
/// (mitcad#5815) included.
pub fn within(policy: &Policy, preset: &Policy) -> bool {
    beyond(policy, preset).is_empty()
        && !movement_beyond(policy, preset)
        && !geometry_beyond(policy, preset)
}

/// What `policy` allows beyond `preset`, in words for a refusal: the
/// settings ([`beyond`]), a looser movement (mitcad#5279) and model
/// geometry beyond a Drawing Only preset (mitcad#5815).
fn beyond_words(policy: &Policy, preset: &Policy) -> Vec<String> {
    let mut words: Vec<String> = beyond(policy, preset)
        .iter()
        .map(|s| allowance_text(*s).to_owned())
        .collect();
    if movement_beyond(policy, preset) {
        words.push(movement_allowance_text(policy.movement).to_owned());
    }
    if words.is_empty() && geometry_beyond(policy, preset) {
        words.push("model geometry in the root".to_owned());
    }
    words
}

/// A movement allowed, in words, for a refusal: what the root would allow
/// (mitcad#5279).
fn movement_allowance_text(movement: Movement) -> &'static str {
    match movement {
        Movement::Free => "components in the root moved freely",
        Movement::Joints => "components in the root moved along their joints",
        Movement::Play => "components in the root only posed",
    }
}

/// A setting allowed, in words, for a refusal: what the root would allow.
fn allowance_text(setting: Setting) -> &'static str {
    match setting {
        Setting::Sketches => "sketches in the root",
        Setting::Features => "modeling features in the root",
        Setting::Components => "components in the root",
        Setting::AttachToOthers => "the root's sketches attached to other components",
        Setting::AttachmentsFromOthers => "other components' sketches attached to the root",
        Setting::FirstSketchAttaches => "the root's first sketch attached to other components",
        Setting::FirstSketchAttachmentsFromOthers => {
            "other components' first sketches attached to the root"
        }
        Setting::ReferenceOthers => "the root's references to other components",
        Setting::ReferencesFromOthers => "references from other components to the root",
    }
}

/// Words joined as a list: `a`, `a and b`, `a, b and c`.
fn listed(words: &[String], last: &str) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., end] => format!("{} {last} {end}", rest.join(", ")),
    }
}

/// A project's design policy (mitcad#4973): a shared setting of the
/// project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPolicy {
    /// The preset new designs start with: a built-in preset's id or the
    /// name of one of `presets`.
    pub default: String,
    /// Enforced: the roots of the project's designs keep within `allowed`.
    /// Soft: the policy is only the template of new designs.
    pub enforced: bool,
    /// The presets an enforced policy allows (the default one of them);
    /// empty when soft.
    pub allowed: Vec<String>,
    /// The own presets the policy uses, by value.
    pub presets: Vec<OwnPreset>,
}

impl ProjectPolicy {
    /// `{"default", "enforced", "allowed": [...], "presets": [{"name",
    /// "policy"}]}`.
    pub fn to_json(&self) -> Value {
        json!({
            "default": self.default,
            "enforced": self.enforced,
            "allowed": self.allowed,
            "presets": presets_to_json(&self.presets),
        })
    }

    /// Reads a project's design policy. `default` is a built-in preset's id
    /// or an own preset's name: one of `presets` (stored by value), else one
    /// of the user's own presets ([`own_presets`]), which is then stored
    /// with the policy. `enforced` (default false) with `allowed`, the
    /// presets allowed (default: the default one alone; the default must be
    /// one of them). Soft keeps no list. Own presets nothing names are not
    /// kept.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        Self::read(value, false).map(|(policy, _)| policy)
    }

    /// Reads a project's design policy as stored (its project's marker,
    /// mitcad#5953), as [`ProjectPolicy::from_json`], except that an own
    /// preset stored with it whose name has become a built-in preset's
    /// since is kept under a new name ([`stored_presets_from_json`]), and
    /// `default` and `allowed` naming it name it so. Returns the policy and
    /// the own presets of it so renamed.
    pub fn from_stored_json(value: &Value) -> Result<(Self, Vec<RenamedPreset>), String> {
        Self::read(value, true)
    }

    fn read(value: &Value, stored: bool) -> Result<(Self, Vec<RenamedPreset>), String> {
        let object = value
            .as_object()
            .ok_or("\"design_policy\" must be an object")?;
        for key in object.keys() {
            if !["default", "enforced", "allowed", "presets"].contains(&key.as_str()) {
                return Err(format!("the design policy has no setting `{key}`"));
            }
        }
        let (given, renamed) = read_presets(object.get("presets").unwrap_or(&Value::Null), stored)?;
        let mut presets: Vec<OwnPreset> = Vec::new();
        let mut resolve = |name: &str| -> Result<String, String> {
            let name = name.trim();
            // Stored before the name was a built-in preset's: the own
            // preset of that name, under its new one (mitcad#5953).
            let name = renamed
                .iter()
                .find(|r| r.from.to_lowercase() == name.to_lowercase())
                .map_or(name, |r| r.to.as_str());
            if let Some(id) = BUILT_IN
                .iter()
                .find(|id| **id == name || (name == "defaults" && **id == "hybrid"))
            {
                return Ok((*id).to_owned());
            }
            let lower = name.to_lowercase();
            let found = given
                .iter()
                .find(|p| p.name.to_lowercase() == lower)
                .cloned()
                .or_else(|| {
                    own_presets()
                        .into_iter()
                        .find(|p| p.name.to_lowercase() == lower)
                })
                .ok_or_else(|| {
                    format!(
                        "the design policy names the preset {name}, which is neither built in \
                         nor stored with it"
                    )
                })?;
            if !presets.iter().any(|p| p.name == found.name) {
                presets.push(found.clone());
            }
            Ok(found.name)
        };
        let default = object
            .get("default")
            .and_then(Value::as_str)
            .ok_or("the design policy needs a \"default\" preset")?;
        let default = resolve(default)?;
        let enforced = match object.get("enforced") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(on)) => *on,
            Some(_) => return Err("\"enforced\" of the design policy must be true or false".into()),
        };
        let mut allowed = Vec::new();
        if enforced {
            match object.get("allowed") {
                None | Some(Value::Null) => allowed.push(default.clone()),
                Some(Value::Array(list)) => {
                    for item in list {
                        let name = item
                            .as_str()
                            .ok_or("the allowed presets are names of presets")?;
                        let id = resolve(name)?;
                        if !allowed.contains(&id) {
                            allowed.push(id);
                        }
                    }
                }
                Some(_) => return Err("\"allowed\" of the design policy must be a list".into()),
            }
            if !allowed.contains(&default) {
                return Err(format!(
                    "the default preset {} must be one of the allowed presets",
                    preset_label(&default)
                ));
            }
        }
        // Only the renamed presets the policy keeps are said.
        let renamed = renamed
            .into_iter()
            .filter(|r| presets.iter().any(|p| p.name == r.to))
            .collect();
        Ok((
            Self {
                default,
                enforced,
                allowed,
                presets,
            },
            renamed,
        ))
    }

    /// The policy of a preset of the project: built in, stored with it, or
    /// one of the user's own.
    pub fn policy_of(&self, id: &str) -> Option<Policy> {
        preset_policy(id, Some(self))
    }

    /// What its new designs start with.
    pub fn default_start(&self) -> StartPreset {
        start_preset(&self.default, Some(self))
            .unwrap_or(StartPreset::BuiltIn(DesignPreset::Hybrid))
    }

    /// The policies of the allowed presets, with their ids.
    fn allowed_policies(&self) -> Vec<(&str, Policy)> {
        self.allowed
            .iter()
            .filter_map(|id| Some((id.as_str(), self.policy_of(id)?)))
            .collect()
    }

    /// Whether a root with `root` keeps to the policy: always when soft;
    /// enforced, within one of the allowed presets ([`within`]).
    pub fn fits(&self, root: &Policy) -> bool {
        !self.enforced
            || self
                .allowed_policies()
                .iter()
                .any(|(_, preset)| within(root, preset))
    }

    /// Whether a new design may start with `preset` (an id or an own
    /// preset's name): soft, any; enforced, one whose root fits.
    pub fn allows_start(&self, preset: &str) -> bool {
        !self.enforced || self.policy_of(preset).is_some_and(|p| self.fits(&p))
    }

    /// How far `root` is beyond the nearest allowed preset (the settings it
    /// allows that the preset does not, a looser movement counted as one
    /// more, mitcad#5279), and that preset with what is beyond it in words.
    fn nearest(&self, root: &Policy) -> Option<(usize, &str, Vec<String>)> {
        self.allowed_policies()
            .into_iter()
            .map(|(id, preset)| {
                let beyond = beyond_words(root, &preset);
                (beyond.len(), id, beyond)
            })
            .min_by_key(|(n, _, _)| *n)
    }

    /// The allowed presets in words: `Assembly or Component`.
    pub fn allowed_text(&self) -> String {
        let labels: Vec<String> = self.allowed.iter().map(|id| preset_label(id)).collect();
        listed(&labels, "or")
    }

    /// Why a change of a design's root policy from `before` to `after` is
    /// refused, or None. Soft refuses nothing. Enforced accepts a root that
    /// fits, one at least as strict as before, and one nearer to the
    /// allowed presets than before (a design that does not match yet,
    /// brought toward the policy); it refuses the rest: a root loosened
    /// beyond every allowed preset.
    pub fn refusal(&self, before: &Policy, after: &Policy) -> Option<String> {
        let (preset, what) = self.refused(before, after)?;
        let mut message = format!(
            "The project's design policy allows only designs of the {} {}: this change would \
             allow {}, which the {} preset does not.",
            self.allowed_text(),
            self.presets_word(),
            what,
            preset_label(preset),
        );
        if !self.fits(before) {
            message.push_str(
                " This design does not match the policy yet, so only changes toward it are \
                 accepted.",
            );
        }
        Some(message)
    }

    /// Why an undo (`back`) or a redo step that takes the root's policy from
    /// `before` to `after` is refused, or None (mitcad#5176). The same rule
    /// as [`Self::refusal`], and a step back to how the design was when it
    /// came under the policy (`origin`, the root's policy then) is taken
    /// whether it matches or not: a design that did not match from the
    /// start may go back to how it was (mitcad#4973 D4). A root within
    /// `origin` is no looser than it was.
    pub fn history_refusal(
        &self,
        before: &Policy,
        after: &Policy,
        origin: Option<&Policy>,
        back: bool,
    ) -> Option<String> {
        if origin.is_some_and(|origin| within(after, origin)) {
            return None;
        }
        let (preset, what) = self.refused(before, after)?;
        let allowed = self.allowed_text();
        let word = self.presets_word();
        let preset = preset_label(preset);
        let mut message = if back {
            format!(
                "The project's design policy allows only designs of the {} {}: undoing this \
                 step would allow {}, which the {} preset does not.",
                allowed, word, what, preset,
            )
        } else {
            format!(
                "The project's design policy allows only designs of the {} {}: redoing this \
                 step would allow {}, which the {} preset does not.",
                allowed, word, what, preset,
            )
        };
        if !self.fits(before) {
            message.push_str(
                " This design does not match the policy yet, so only steps toward it or back \
                 to how it was are taken.",
            );
        }
        Some(message)
    }

    /// `preset` or `presets`, as many as the policy allows.
    fn presets_word(&self) -> &'static str {
        if self.allowed.len() == 1 {
            "preset"
        } else {
            "presets"
        }
    }

    /// Whether a change of the root's policy from `before` to `after` is
    /// refused ([`Self::refusal`]): the nearest allowed preset and what the
    /// root would allow beyond it, in words.
    fn refused(&self, before: &Policy, after: &Policy) -> Option<(&str, String)> {
        if !self.enforced || before == after || self.fits(after) || within(after, before) {
            return None;
        }
        let (distance, preset, what) = self.nearest(after)?;
        let was = self.nearest(before).map_or(usize::MAX, |(n, _, _)| n);
        if distance < was {
            return None;
        }
        Some((preset, listed(&what, "and")))
    }

    /// The policy in words for a version's message and the settings'
    /// text: `Assembly, enforced: Assembly or Component`, `Hybrid (soft)`.
    pub fn summary(&self) -> String {
        if self.enforced {
            format!(
                "{}, enforced: {}",
                preset_label(&self.default),
                self.allowed_text()
            )
        } else {
            format!("{} (soft)", preset_label(&self.default))
        }
    }
}

/// The root's policy saved in a design file's text, read without loading
/// the design: its `root_policy`, the general defaults when it has none.
/// An error when the text is not a design file.
pub fn root_policy_of_text(text: &str) -> Result<Policy, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("not a design file: {e}"))?;
    if value.get("format").and_then(Value::as_str) != Some(crate::file::FORMAT) {
        return Err("not a design file".to_owned());
    }
    match value.get("root_policy") {
        None | Some(Value::Null) => Ok(Policy::GENERAL),
        Some(policy) => {
            serde_json::from_value(policy.clone()).map_err(|e| format!("its root's policy: {e}"))
        }
    }
}

/// The design policy of the project the file or folder at `path` is in,
/// read from the project's marker; None outside a project and when the
/// project has none.
pub fn of_file(path: &Path) -> Option<ProjectPolicy> {
    let project = crate::file::Project::find(path)?;
    let (settings, _) = crate::file::settings::ProjectSettings::read(project.root());
    settings.shared.design_policy
}

/// The preset a root's policy is, by name: a built-in preset's id or the
/// name of an own preset of the project or the user; None for another set
/// of settings.
pub fn preset_of(root: &Policy, project: Option<&ProjectPolicy>) -> Option<String> {
    root.preset_name()
        .map(str::to_owned)
        .or_else(|| own_preset_name(root, project))
}

/// The design policy as the settings' answer shows it, with the own
/// presets' settings: `to_json` and `summary`.
pub fn project_policy_json(policy: Option<&ProjectPolicy>) -> Value {
    match policy {
        None => Value::Null,
        Some(policy) => {
            let mut value = policy.to_json();
            if let Value::Object(map) = &mut value {
                map.insert("summary".to_owned(), json!(policy.summary()));
            }
            value
        }
    }
}

/// Reads `{"presets": [...]}` or a bare list of own presets.
pub fn presets_from_any(value: &Value) -> Result<Vec<OwnPreset>, String> {
    match value {
        Value::Object(map) => presets_from_json(map.get("presets").unwrap_or(&Value::Null)),
        other => presets_from_json(other),
    }
}

/// Reads `{"presets": [...]}` or a bare list of own presets as stored
/// (mitcad#5953, [`stored_presets_from_json`]): with those renamed.
pub fn stored_presets_from_any(
    value: &Value,
) -> Result<(Vec<OwnPreset>, Vec<RenamedPreset>), String> {
    match value {
        Value::Object(map) => stored_presets_from_json(map.get("presets").unwrap_or(&Value::Null)),
        other => stored_presets_from_json(other),
    }
}

/// An object of settings (the nine) from a policy, for the answers.
pub fn policy_object(policy: &Policy) -> Map<String, Value> {
    match serde_json::to_value(policy) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}
