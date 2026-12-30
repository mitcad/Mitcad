// SPDX-License-Identifier: MIT
//! Mount frames of library parts that are no BUILD parts (mitcad#525):
//! the manifest's `mounts` block, what `library_add` writes into it from
//! the design, and what `library check` says about it. The format is in
//! `docs/libraries.md`, *Mount frames*; the model's side (the joint
//! origins' `mount`, placing a part by one) in
//! `core/model-api/src/reference/linked-designs.md`, "Mount frames".
//!
//! The design is what counts: the model places a part by the joint
//! origins of its design. The manifest's block tells the application which
//! parts have frames, and of what kind, before it reads a design (a
//! placement by a frame, or a drop-in for a part without).
//!
//! ```json
//! "mounts": [{"name": "foot", "kind": "foot", "joint": "rigid", "footprint": [1, 1],
//!             "pitch": [42, 42]}]
//! ```
//!
//! A design's frame whose pitch, cells or footprint follow its parameters
//! (mitcad#2691; the file names a parameter there) is read with the
//! design's parameters as saved: the block lists those numbers.
//!
//! A grid's `system` and a foot's `systems` (mitcad#3997) are listed as
//! the names they give; one that follows a text parameter
//! (`{"param": "System"}` in the file) also gives `system_options`, every
//! name the parameter's choices and the design's rows give it, so that the
//! component picker lists a configured part under each of its systems.
//!
//! A threaded end (`thread`, mitcad#6756) is listed with the numbers of the
//! default row and the size its thread features have there. A pipe end
//! (`port`, mitcad#7161) is listed the same way.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use mitcad_model::features::joint::{MountGroove, same_system};
use mitcad_model::pipe_fit::PipeEnd;
use mitcad_model::{DocState, MountKind, MountPort, MountSpec, MountText, MountThread, MountValue};
use serde_json::{Value, json};

use super::build::{Kind, MOUNT_PREFIX, quantity, valid_frame_name};
use super::manifest::{ManifestComponent, Problems};

/// The kinds of mount frames, as the manifest names them.
pub const MOUNT_KINDS: [&str; 5] = ["face", "hole", "shaft", "grid", "foot"];

fn kind_of(text: &str) -> Option<MountKind> {
    MountKind::ALL.into_iter().find(|k| k.as_str() == text)
}

fn list(items: &[&str]) -> String {
    items.join(", ")
}

/// The design's mount frames (its file's JSON): the joint origins with a
/// `mount`, else named `mount:<name>` (a face frame), each name once, in
/// the timeline's order; suppressed ones left out. A `mount` that cannot be
/// read is given as it is, for the check to name.
pub fn design_mounts(design: &Value) -> Vec<(String, Value)> {
    design_mount_features(design)
        .into_iter()
        .map(|(name, entry, _)| (name, entry))
        .collect()
}

/// [`design_mounts`] with each frame's joint origin (its feature's JSON),
/// for where it lies (mitcad#2947: which part of a design of several parts
/// it is).
pub fn design_mount_features(design: &Value) -> Vec<(String, Value, &Value)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for feature in design
        .get("features")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if feature.get("type").and_then(Value::as_str) != Some("joint_origin")
            || feature.get("suppressed").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let entry = match feature.get("mount").filter(|m| !m.is_null()) {
            Some(mount) => mount.clone(),
            None => match feature
                .get("name")
                .and_then(Value::as_str)
                .and_then(|n| n.strip_prefix(MOUNT_PREFIX))
            {
                Some(name) => json!({"name": name, "kind": "face"}),
                None => continue,
            },
        };
        let Some(name) = entry.get("name").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        if seen.insert(name.clone()) {
            out.push((name, entry, feature));
        }
    }
    out
}

/// The design's parameters, read once when a frame's value is one of
/// them (mitcad#2691).
struct DesignParams<'a> {
    design: &'a Value,
    state: Option<Result<DocState, String>>,
}

impl<'a> DesignParams<'a> {
    fn new(design: &'a Value) -> Self {
        Self {
            design,
            state: None,
        }
    }

    /// The design's state, read once.
    fn state(&mut self) -> Result<&DocState, String> {
        let design = self.design;
        let state = self.state.get_or_insert_with(|| {
            mitcad_model::file::load_state(&design.to_string())
                .map(|(state, _)| state)
                .map_err(|e| format!("the design's parameters cannot be read ({e})"))
        });
        state.as_ref().map_err(Clone::clone)
    }

    /// The value of the design's parameter `name` (mm, radians or a count).
    fn value(&mut self, name: &str) -> Result<f64, String> {
        let params = &self.state()?.parameters;
        let id = params
            .find(name)
            .ok_or_else(|| format!("the design has no parameter {name}"))?;
        mitcad_model::features::joint::param_number(params, id)
    }

    /// Checks that `name` is an option of the design that takes a length
    /// (a groove's size or length, mitcad#6397): a user parameter of a
    /// number.
    fn length_option(&mut self, name: &str) -> Result<(), String> {
        let params = &self.state()?.parameters;
        let id = params
            .find(name)
            .filter(|id| params.owner(*id).is_none())
            .ok_or_else(|| format!("the design has no option {name}"))?;
        if params.text(id).is_some() {
            return Err(format!("the option {name} is a text, not a length"));
        }
        Ok(())
    }

    /// The text of the design's text parameter `name` (a system,
    /// mitcad#3997).
    fn text(&mut self, name: &str) -> Result<String, String> {
        let params = &self.state()?.parameters;
        let id = params
            .find(name)
            .ok_or_else(|| format!("the design has no parameter {name}"))?;
        mitcad_model::features::joint::param_text(params, id)
    }
}

/// A design's mount as its file has it, with its values as numbers and its
/// texts as names: a parameter's (its name in the file) read with the
/// design's parameters, and the systems its texts can name over the
/// design's choices and rows (mitcad#3997; empty when none follows a
/// parameter). The outer error: it cannot be read; the inner: a value
/// cannot be worked out.
fn design_spec(
    mount: Value,
    params: &mut DesignParams<'_>,
) -> Result<Result<(MountSpec, Vec<String>), String>, String> {
    let spec: MountSpec<String> = serde_json::from_value(mount).map_err(|e| e.to_string())?;
    let design = params.design;
    let reader = RefCell::new(params);
    let mut read = spec.values(&mut |name| reader.borrow_mut().value(name), &mut |name| {
        reader.borrow_mut().text(name)
    });
    // A threaded end's size from its thread features (mitcad#6756).
    if let Ok(read) = &mut read
        && let Some(thread) = read.thread.as_mut().filter(|t| !t.features.is_empty())
    {
        let mut reader = reader.borrow_mut();
        let state = match reader.state() {
            Ok(state) => state,
            Err(e) => return Ok(Err(e)),
        };
        thread.read(&state.features, &state.parameters);
    }
    Ok(read.map(|read| {
        let options = system_options(&spec, &read, design);
        (read, options)
    }))
}

/// A text a parameter's choice or a row gives, as written in the file
/// (`'openGrid Lite'`): the text inside its quotes, else as it is.
fn text_of(written: &str) -> String {
    let trimmed = written.trim();
    for quote in ['\'', '"'] {
        if trimmed.len() >= 2 && trimmed.starts_with(quote) && trimmed.ends_with(quote) {
            return trimmed[1..trimmed.len() - 1].to_owned();
        }
    }
    trimmed.to_owned()
}

/// Adds a system's name to a list once, case aside.
fn add_system(out: &mut Vec<String>, name: String) {
    if !name.trim().is_empty() && !out.iter().any(|o| same_system(o, &name)) {
        out.push(name);
    }
}

/// Every system a frame's texts can name (mitcad#3997): the names it gives
/// now and, for a text that follows a parameter, the parameter's choices
/// (`values`) and the values the design's rows give it, each once (case
/// does not count); empty when no text follows a parameter or it can name
/// no other.
fn system_options(raw: &MountSpec<String>, read: &MountSpec, design: &Value) -> Vec<String> {
    let followed: Vec<&str> = raw
        .system
        .iter()
        .chain(raw.systems.iter().flatten())
        .filter_map(|t| match t {
            MountText::Param { param } => Some(param.as_str()),
            MountText::Name(_) => None,
        })
        .collect();
    if followed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for name in read.system_name().into_iter().chain(read.system_names()) {
        add_system(&mut out, name.to_owned());
    }
    let now = out.len();
    for param in followed {
        let declared = design
            .get("parameters")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|p| p.get("name").and_then(Value::as_str) == Some(param));
        for choice in declared
            .and_then(|p| p.get("values"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            add_system(&mut out, text_of(choice));
        }
        for row in design
            .get("configurations")
            .and_then(|c| c.get("rows"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(value) = row
                .get("values")
                .and_then(|v| v.get(param))
                .and_then(Value::as_str)
            {
                add_system(&mut out, text_of(value));
            }
        }
    }
    if out.len() == now { Vec::new() } else { out }
}

/// A mount as the manifest lists it: `joint` written also when rigid, the
/// values as numbers, the systems as names and, when a system follows a
/// parameter, every name it can be (`system_options`, mitcad#3997).
fn spec_value(spec: &MountSpec, options: &[String]) -> Value {
    let mut value = json!({"name": spec.name, "kind": spec.kind.as_str(),
                           "joint": spec.joint.as_str()});
    if let Some(pitch) = spec.pitch_mm() {
        value["pitch"] = json!(pitch);
    }
    if let Some(cells) = spec.cell_counts() {
        value["cells"] = json!(cells);
    }
    if let Some(footprint) = spec.footprint_counts() {
        value["footprint"] = json!(footprint);
    }
    // A grid's free height, a foot's part's height (mitcad#2912), the
    // number a value of the parameters gives (mitcad#2949).
    if let Some(height) = spec.height_mm() {
        value["height"] = json!(height);
    }
    if let Some(system) = spec.system_name() {
        value["system"] = json!(system);
    }
    if spec.systems.is_some() {
        value["systems"] = json!(spec.system_names());
    }
    // A hole's diameter (mitcad#4345).
    if let Some(diameter) = spec.diameter_mm() {
        value["diameter"] = json!(diameter);
    }
    // A threaded end (mitcad#6756).
    if let Some(thread) = &spec.thread {
        value["thread"] = thread_value(thread);
    }
    // A ring's or a key's groove (mitcad#6397).
    if let Some(groove) = &spec.groove {
        value["groove"] = json!(groove);
    }
    // A pipe end (mitcad#7161), with the numbers and names its values give.
    if let Some(port) = &spec.port {
        value["port"] = json!(port);
    }
    if !options.is_empty() {
        value["system_options"] = json!(options);
    }
    value
}

/// A threaded end as the manifest lists it (mitcad#6756): as a design's
/// mount writes it, with the numbers its values give and the size its
/// thread features have.
fn thread_value(thread: &MountThread) -> Value {
    serde_json::to_value(thread).unwrap_or(Value::Null)
}

/// Whether one of a component's mounts in the manifest is a pipe end: it has
/// a `port`, or a pipe thread (a valve of a library made before ports).
pub(super) fn has_pipe_end(mounts: &Value) -> bool {
    mounts.as_array().into_iter().flatten().any(|mount| {
        if mount.get("port").is_some_and(|port| !port.is_null()) {
            return true;
        }
        let thread = mount.get("thread").cloned().unwrap_or(Value::Null);
        let mut spec = MountSpec::new("end", MountKind::Shaft);
        spec.thread = serde_json::from_value(thread).unwrap_or(None);
        PipeEnd::of(&spec).is_some()
    })
}

/// Whether two mounts give the same threaded end (mitcad#6756), or none:
/// its lengths within a millionth of a millimetre, its size by what it is.
fn same_thread(a: &MountSpec, b: &MountSpec) -> bool {
    let near = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        (None, None) => true,
        _ => false,
    };
    match (&a.thread, &b.thread) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let size = match (a.nominal(), b.nominal()) {
                (Some(x), Some(y)) => {
                    x.basis == y.basis
                        && near(Some(x.major), Some(y.major))
                        && near(Some(x.pitch), Some(y.pitch))
                        && x.starts == y.starts
                }
                (None, None) => true,
                _ => false,
            };
            a.side == b.side
                && size
                && a.right_handed == b.right_handed
                && a.through == b.through
                && near(a.length_mm(), b.length_mm())
                && near(a.shoulder_mm(), b.shoulder_mm())
                && near(
                    Some(a.rim_mm().unwrap_or(0.0)),
                    Some(b.rim_mm().unwrap_or(0.0)),
                )
                && near(a.gap_mm(), b.gap_mm())
        }
        _ => false,
    }
}

/// A manifest entry's threaded end read (mitcad#6756): its lengths numbers
/// or text with a unit, as the other lengths there.
fn thread_of(entry: &Value) -> Result<MountThread, String> {
    let mut entry = entry.clone();
    let fields = entry.as_object_mut().ok_or("is no object")?;
    for key in ["length", "shoulder", "rim", "gap", "major", "pitch"] {
        if let Some(value) = fields.get_mut(key).filter(|v| !v.is_null()) {
            let length = quantity(value, Kind::Length).map_err(|e| format!("{key} {e}"))?;
            *value = json!(length);
        }
    }
    let thread: MountThread = serde_json::from_value(entry).map_err(|e| e.to_string())?;
    if !thread.features.is_empty() {
        return Err("names features: the manifest gives the size itself".to_owned());
    }
    Ok(thread)
}

/// A manifest entry's pipe end read (mitcad#7161): its lengths numbers or
/// texts with a unit, as the other lengths there.
fn port_of(entry: &Value) -> Result<MountPort, String> {
    let mut entry = entry.clone();
    let lengths = |fields: &mut serde_json::Map<String, Value>, keys: &[&str]| {
        for key in keys {
            if let Some(value) = fields.get_mut(*key).filter(|v| !v.is_null()) {
                let length = quantity(value, Kind::Length).map_err(|e| format!("{key} {e}"))?;
                *value = json!(length);
            }
        }
        Ok::<(), String>(())
    };
    let fields = entry.as_object_mut().ok_or("is no object")?;
    lengths(fields, &["diameter", "wall", "depth", "gap"])?;
    if let Some(bolts) = fields.get_mut("bolts").and_then(Value::as_object_mut) {
        lengths(bolts, &["circle", "hole", "thickness"])?;
    }
    serde_json::from_value(entry).map_err(|e| e.to_string())
}

/// Whether two mounts give the same pipe end (mitcad#7161), or none: its
/// lengths within a millionth of a millimetre, its names without regard to
/// case and spaces.
fn same_port(a: &MountSpec, b: &MountSpec) -> bool {
    let near = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        (None, None) => true,
        _ => false,
    };
    let named = |x: Option<&str>, y: Option<&str>| match (x, y) {
        (Some(x), Some(y)) => mitcad_model::pipe_fit::same_name(x, y),
        (None, None) => true,
        _ => false,
    };
    match (&a.port, &b.port) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let bolts = match (&a.bolts, &b.bolts) {
                (None, None) => true,
                (Some(x), Some(y)) => {
                    x.count_number() == y.count_number()
                        && near(x.circle_mm(), y.circle_mm())
                        && near(x.hole_mm(), y.hole_mm())
                        && near(x.thickness_mm(), y.thickness_mm())
                        && named(x.size.name(), y.size.name())
                }
                _ => false,
            };
            a.joint == b.joint
                && a.side == b.side
                && bolts
                && near(a.diameter_mm(), b.diameter_mm())
                && near(a.wall_mm(), b.wall_mm())
                && near(a.depth_mm(), b.depth_mm())
                && near(a.gap_mm(), b.gap_mm())
                && named(a.size_name(), b.size_name())
                && named(a.class_name(), b.class_name())
                && named(a.standard_name(), b.standard_name())
        }
        _ => false,
    }
}

/// The manifest's `mounts` of a design: its frames with their kinds and
/// joints (`joint` written also when rigid), a value of the design's
/// parameters as the number it gives (mitcad#2691). None when it has none.
pub fn manifest_mounts(design: &Value) -> Option<Value> {
    let mut params = DesignParams::new(design);
    let entries: Vec<Value> = design_mounts(design)
        .into_iter()
        .map(|(_, mount)| match design_spec(mount.clone(), &mut params) {
            Ok(Ok((spec, options))) => spec_value(&spec, &options),
            Ok(Err(_)) | Err(_) => mount,
        })
        .collect();
    (!entries.is_empty()).then_some(Value::Array(entries))
}

/// Two numbers each above 0 (a grid's pitch, mm: numbers or text with a
/// unit).
fn pitch_of(value: &Value) -> Result<[f64; 2], String> {
    let items = value
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("is no pair of lengths")?;
    let mut out = [0.0; 2];
    for (i, item) in items.iter().enumerate() {
        let v = quantity(item, Kind::Length)?;
        if !(v > 0.0 && v.is_finite()) {
            return Err(format!("[{i}] is {v} mm; it must be above 0"));
        }
        out[i] = v;
    }
    Ok(out)
}

/// Two whole numbers each 1 or more (cells, a footprint).
fn counts_of(value: &Value) -> Result<[u32; 2], String> {
    let items = value
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("is no pair of counts")?;
    let mut out = [0; 2];
    for (i, item) in items.iter().enumerate() {
        match item.as_u64() {
            Some(n) if n >= 1 && n <= u64::from(u32::MAX) => out[i] = n as u32,
            _ => return Err(format!("[{i}] is no count of 1 or more")),
        }
    }
    Ok(out)
}

/// A list of names (a foot's systems, a grid's system options).
fn names_of(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// A manifest entry's `system_options` (mitcad#3997); empty without.
fn options_of(entry: &Value) -> Vec<String> {
    entry
        .get("system_options")
        .and_then(names_of)
        .unwrap_or_default()
}

/// Names for a message: "A, B", or "none".
fn listed_names(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

/// Whether two lists of systems name the same, each once, case aside.
fn same_systems(a: &[&str], b: &[&str]) -> bool {
    a.iter().all(|x| b.iter().any(|y| same_system(x, y)))
        && b.iter().all(|y| a.iter().any(|x| same_system(x, y)))
}

/// A manifest entry read, its problems told.
fn entry_of(
    entry: &Value,
    i: usize,
    label: &str,
    out: &mut Problems,
) -> Option<(String, MountSpec)> {
    let Some(name) = entry.get("name").and_then(Value::as_str) else {
        out.error(format!("{label}: mounts[{i}] has no name"));
        return None;
    };
    if !valid_frame_name(name) {
        out.error(format!(
            "{label}: mount frame “{name}” is no frame name (letters, digits, _ - + .)"
        ));
        return None;
    }
    let kind_text = entry.get("kind").and_then(Value::as_str).unwrap_or("face");
    let Some(kind) = kind_of(kind_text) else {
        out.error(format!(
            "{label}: mount frame {name}: kind {kind_text} is none of {}",
            list(&MOUNT_KINDS)
        ));
        return None;
    };
    let joint_text = entry
        .get("joint")
        .and_then(Value::as_str)
        .unwrap_or("rigid");
    let joint = mitcad_model::joints::JointKind::ALL
        .into_iter()
        .find(|j| j.as_str() == joint_text);
    let Some(joint) = joint else {
        out.error(format!(
            "{label}: mount frame {name}: joint {joint_text} is no joint kind"
        ));
        return None;
    };
    let mut spec = MountSpec::new(name, kind);
    spec.joint = joint;
    let mut ok = true;
    if let Some(pitch) = entry.get("pitch").filter(|v| !v.is_null()) {
        match pitch_of(pitch) {
            Ok(p) => spec.pitch = Some(MountValue::pair(p)),
            Err(e) => {
                out.error(format!("{label}: mount frame {name}: pitch {e}"));
                ok = false;
            }
        }
    }
    // A grid's free height, a foot's part's height (mitcad#2912).
    if let Some(height) = entry.get("height").filter(|v| !v.is_null()) {
        match quantity(height, Kind::Length) {
            Ok(h) if h > 0.0 && h.is_finite() => spec.height = Some(MountValue::Number(h)),
            Ok(h) => {
                out.error(format!(
                    "{label}: mount frame {name}: height is {h} mm; it must be above 0"
                ));
                ok = false;
            }
            Err(e) => {
                out.error(format!("{label}: mount frame {name}: height {e}"));
                ok = false;
            }
        }
    }
    // A hole's diameter (mitcad#4345).
    if let Some(diameter) = entry.get("diameter").filter(|v| !v.is_null()) {
        match quantity(diameter, Kind::Length) {
            Ok(d) if d > 0.0 && d.is_finite() => spec.diameter = Some(MountValue::Number(d)),
            Ok(d) => {
                out.error(format!(
                    "{label}: mount frame {name}: diameter is {d} mm; it must be above 0"
                ));
                ok = false;
            }
            Err(e) => {
                out.error(format!("{label}: mount frame {name}: diameter {e}"));
                ok = false;
            }
        }
    }
    // A threaded end (mitcad#6756).
    if let Some(thread) = entry.get("thread").filter(|v| !v.is_null()) {
        match thread_of(thread) {
            Ok(thread) => spec.thread = Some(thread),
            Err(e) => {
                out.error(format!("{label}: mount frame {name}: thread {e}"));
                ok = false;
            }
        }
    }
    // A ring's or a key's groove (mitcad#6397).
    if let Some(groove) = entry.get("groove").filter(|v| !v.is_null()) {
        match serde_json::from_value::<MountGroove>(groove.clone()) {
            Ok(groove) => spec.groove = Some(groove),
            Err(e) => {
                out.error(format!("{label}: mount frame {name}: groove: {e}"));
                ok = false;
            }
        }
    }
    // A pipe end (mitcad#7161).
    if let Some(port) = entry.get("port").filter(|v| !v.is_null()) {
        match port_of(port) {
            Ok(port) => spec.port = Some(port),
            Err(e) => {
                out.error(format!("{label}: mount frame {name}: port {e}"));
                ok = false;
            }
        }
    }
    // A grid's system and a foot's systems, names (mitcad#3997).
    if let Some(system) = entry.get("system").filter(|v| !v.is_null()) {
        match system.as_str() {
            Some(system) => spec.system = Some(MountText::Name(system.to_owned())),
            None => {
                out.error(format!("{label}: mount frame {name}: system is no name"));
                ok = false;
            }
        }
    }
    if let Some(systems) = entry.get("systems").filter(|v| !v.is_null()) {
        match names_of(systems) {
            Some(names) => {
                spec.systems = Some(names.into_iter().map(MountText::Name).collect());
            }
            None => {
                out.error(format!(
                    "{label}: mount frame {name}: systems is no list of names"
                ));
                ok = false;
            }
        }
    }
    if let Some(options) = entry.get("system_options").filter(|v| !v.is_null())
        && names_of(options).is_none()
    {
        out.error(format!(
            "{label}: mount frame {name}: system_options is no list of names"
        ));
        ok = false;
    }
    for (key, slot) in [
        ("cells", &mut spec.cells),
        ("footprint", &mut spec.footprint),
    ] {
        if let Some(value) = entry.get(key).filter(|v| !v.is_null()) {
            match counts_of(value) {
                Ok(c) => *slot = Some(MountValue::pair(c.map(f64::from))),
                Err(e) => {
                    out.error(format!("{label}: mount frame {name}: {key} {e}"));
                    ok = false;
                }
            }
        }
    }
    if !ok {
        return None;
    }
    if let Err(e) = spec.check() {
        out.error(format!("{label}: mount frame {name}: {e}"));
        return None;
    }
    Some((name.to_owned(), spec))
}

/// What is wrong with a component's `mounts` by itself (the design it
/// names is checked with the folder, [`check_design`]).
pub fn check_component(component: &ManifestComponent, label: &str, out: &mut Problems) {
    let Some(mounts) = &component.mounts else {
        return;
    };
    let Some(entries) = mounts.as_array() else {
        out.error(format!("{label}: mounts is no list"));
        return;
    };
    let mut names = BTreeSet::new();
    for (i, entry) in entries.iter().enumerate() {
        if let Some((name, _)) = entry_of(entry, i, label, out)
            && !names.insert(name.clone())
        {
            out.error(format!("{label}: mount frame {name} is listed twice"));
        }
    }
}

/// Whether two mounts say the same (the manifest's and the design's).
fn same(a: &MountSpec, b: &MountSpec) -> bool {
    let pitch = match (a.pitch_mm(), b.pitch_mm()) {
        (Some(x), Some(y)) => (x[0] - y[0]).abs() < 1e-6 && (x[1] - y[1]).abs() < 1e-6,
        (None, None) => true,
        _ => false,
    };
    let height = match (a.height_mm(), b.height_mm()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        (None, None) => true,
        _ => false,
    };
    // The systems (mitcad#3997), case aside.
    let system = match (a.system_name(), b.system_name()) {
        (Some(x), Some(y)) => same_system(x, y),
        (None, None) => true,
        _ => false,
    };
    a.kind == b.kind
        && a.joint == b.joint
        && a.cell_counts() == b.cell_counts()
        && a.footprint_counts() == b.footprint_counts()
        && pitch
        && height
        && system
        && same_systems(&a.system_names(), &b.system_names())
        && same_diameter(a, b)
        && same_thread(a, b)
        && a.groove == b.groove
        && same_port(a, b)
}

/// Whether two mounts give the same hole diameter (mitcad#4345), or none.
fn same_diameter(a: &MountSpec, b: &MountSpec) -> bool {
    match (a.diameter_mm(), b.diameter_mm()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        (None, None) => true,
        _ => false,
    }
}

fn describe(spec: &MountSpec) -> String {
    let mut text = format!("{} ({})", spec.kind.as_str(), spec.joint.as_str());
    if let Some(cells) = spec.cell_counts() {
        text.push_str(&format!(", {} × {} cells", cells[0], cells[1]));
    }
    if let Some(footprint) = spec.footprint_counts() {
        text.push_str(&format!(", {} × {} footprint", footprint[0], footprint[1]));
    }
    if let Some(pitch) = spec.pitch_mm() {
        text.push_str(&format!(", pitch {} × {} mm", pitch[0], pitch[1]));
    }
    if let Some(height) = spec.height_mm() {
        text.push_str(&format!(", height {height} mm"));
    }
    if let Some(system) = spec.system_name() {
        text.push_str(&format!(", system {system}"));
    }
    if !spec.system_names().is_empty() {
        text.push_str(&format!(", systems {}", spec.system_names().join(", ")));
    }
    // A hole's diameter (mitcad#4345).
    if let Some(diameter) = spec.diameter_mm() {
        text.push_str(&format!(", diameter {diameter} mm"));
    }
    // A threaded end (mitcad#6756).
    if let Some(thread) = &spec.thread {
        text.push_str(&format!(", {} thread", thread.side.as_str()));
        if let Some(size) = thread.designation_name() {
            text.push_str(&format!(" {size}"));
        }
        for (what, value) in [
            ("length", thread.length_mm()),
            ("shoulder", thread.shoulder_mm()),
            ("rim", thread.rim_mm()),
            ("gap", thread.gap_mm()),
        ] {
            if let Some(value) = value {
                text.push_str(&format!(", {what} {value} mm"));
            }
        }
    }
    // A ring's or a key's groove (mitcad#6397).
    if let Some(groove) = &spec.groove {
        text.push_str(&format!(", groove {}", groove.standard.as_str()));
        if let Some(size) = &groove.size {
            text.push_str(&format!(", its size {size}"));
        }
        if let Some(length) = &groove.length {
            text.push_str(&format!(", its length {length}"));
        }
    }
    // A pipe end (mitcad#7161).
    if let Some(port) = &spec.port {
        text.push_str(&format!(", {} end", port.joint.as_str()));
        if let Some(side) = port.side {
            text.push_str(&format!(" {}", side.as_str()));
        }
        for name in [port.size_name(), port.class_name(), port.standard_name()]
            .into_iter()
            .flatten()
        {
            text.push_str(&format!(" {name}"));
        }
        let bolts = port.bolts.as_ref();
        for (what, value) in [
            ("outside diameter", port.diameter_mm()),
            ("wall", port.wall_mm()),
            ("depth", port.depth_mm()),
            ("gap", port.gap_mm()),
            ("bolt circle", bolts.and_then(|b| b.circle_mm())),
            ("bolt holes", bolts.and_then(|b| b.hole_mm())),
            ("thickness", bolts.and_then(|b| b.thickness_mm())),
        ] {
            if let Some(value) = value {
                text.push_str(&format!(", {what} {value} mm"));
            }
        }
        if let Some(bolts) = bolts {
            text.push_str(&format!(
                ", {} bolts {}",
                bolts.count_number().unwrap_or(0),
                bolts.size.name().unwrap_or("")
            ));
        }
    }
    text
}

/// What is wrong with the design a component's `mounts` names (its file's
/// JSON): every listed frame is a mount frame of the design and says what
/// the design's says (a value of its parameters as the number it gives
/// with them as saved, mitcad#2691), and every mount of the design is a
/// sound one; a frame of the design the block does not list is a warning
/// (for a part without `build`, whose frames are `build.frames`).
pub fn check_design(
    component: &ManifestComponent,
    label: &str,
    design: &Value,
    out: &mut Problems,
) {
    let path = &component.path;
    let mut designed: BTreeMap<String, Option<MountSpec>> = BTreeMap::new();
    let mut options: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut params = DesignParams::new(design);
    for (name, mount) in design_mounts(design) {
        match design_spec(mount, &mut params) {
            Ok(Ok((spec, own))) => {
                if let Err(e) = spec.check() {
                    out.error(format!("{label}: {path}: the mount frame {name}: {e}"));
                }
                for option in spec.groove.iter().flat_map(MountGroove::options) {
                    if let Err(e) = params.length_option(option) {
                        out.error(format!(
                            "{label}: {path}: the mount frame {name}: groove: {e}"
                        ));
                    }
                }
                options.insert(name.clone(), own);
                designed.insert(name, Some(spec));
            }
            Ok(Err(e)) => {
                out.error(format!("{label}: {path}: the mount frame {name}: {e}"));
                designed.insert(name, None);
            }
            Err(e) => {
                out.error(format!(
                    "{label}: {path}: the mount of the frame {name} cannot be read: {e}"
                ));
                designed.insert(name, None);
            }
        }
    }
    let mut listed = BTreeSet::new();
    let mut ignored = Problems::default();
    for (i, entry) in component
        .mounts
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        // The entry's own problems are the manifest's (check_component).
        let Some((name, spec)) = entry_of(entry, i, label, &mut ignored) else {
            continue;
        };
        listed.insert(name.clone());
        match designed.get(&name) {
            None => out.error(format!(
                "{label}: {path}: the mount frame {name} is no joint origin of the design with \
                 that mount (or named {MOUNT_PREFIX}{name})"
            )),
            Some(Some(own)) if !same(own, &spec) => out.error(format!(
                "{label}: {path}: the mount frame {name} is {} in the manifest and {} in the \
                 design",
                describe(&spec),
                describe(own)
            )),
            Some(_) => {}
        }
        // The systems a system that follows a parameter can be
        // (mitcad#3997): the block's and the design's.
        let listed_options = options_of(entry);
        let own_options = options.get(&name).cloned().unwrap_or_default();
        fn as_strs(list: &[String]) -> Vec<&str> {
            list.iter().map(String::as_str).collect()
        }
        if designed.get(&name).is_some_and(Option::is_some)
            && !same_systems(&as_strs(&listed_options), &as_strs(&own_options))
        {
            out.error(format!(
                "{label}: {path}: the mount frame {name} can be of the systems {} in the \
                 manifest and {} in the design",
                listed_names(&listed_options),
                listed_names(&own_options)
            ));
        }
    }
    if component.build.is_none() {
        for name in designed.keys() {
            if !listed.contains(name) {
                out.warn(format!(
                    "{label}: {path}: the mount frame {name} of the design is not in mounts"
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! A design whose grid follows its parameters (mitcad#2691): the
    //! manifest lists the numbers they give, and `library check` holds the
    //! block against them.

    use super::*;
    use mitcad_model::Document;
    use mitcad_model::testing::MockKernel;
    use mitcad_model_api::DocumentApi;

    /// A cable tray's design: a grid of `Cols` x `Rows` slots of `Pitch`.
    fn tray(cols: &str) -> Value {
        let mut doc = Document::new(MockKernel::default());
        for command in [
            json!({"cmd": "add_parameter", "name": "Cols", "expression": "4", "unit": ""}),
            json!({"cmd": "add_parameter", "name": "Rows", "expression": "Cols - 2", "unit": ""}),
            json!({"cmd": "add_parameter", "name": "Pitch", "expression": "25 mm"}),
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
                "mount": {"name": "slots", "kind": "grid", "pitch": ["Pitch", 25],
                          "cells": ["Cols", "Rows"]}}}),
            json!({"cmd": "set_parameter", "name": "Cols", "expression": cols}),
        ] {
            doc.command(&command.to_string())
                .unwrap_or_else(|e| panic!("{command}: {e}"));
        }
        serde_json::from_str(&doc.to_json()).unwrap()
    }

    fn component(mounts: Value) -> ManifestComponent {
        ManifestComponent {
            id: "tray".to_owned(),
            path: "trays/tray.mitcad".to_owned(),
            name: "Cable tray".to_owned(),
            mounts: Some(mounts),
            ..ManifestComponent::default()
        }
    }

    #[test]
    fn a_grid_that_follows_the_parameters_is_listed_with_their_numbers() {
        let design = tray("4");
        // The file keeps the parameters' names, a number as a number.
        let (_, mount) = design_mounts(&design).remove(0);
        assert_eq!(mount["cells"], json!(["Cols", "Rows"]));
        assert_eq!(mount["pitch"], json!(["Pitch", 25.0]));
        let listed = manifest_mounts(&design).unwrap();
        assert_eq!(
            listed,
            json!([{"name": "slots", "kind": "grid", "joint": "rigid",
                    "pitch": [25.0, 25.0], "cells": [4, 2]}])
        );
        let mut out = Problems::default();
        check_component(&component(listed.clone()), "tray", &mut out);
        check_design(&component(listed), "tray", &design, &mut out);
        assert!(out.errors.is_empty() && out.warnings.is_empty(), "{out:?}");

        // A block with other cells than the parameters give is told.
        let mut out = Problems::default();
        let other = json!([{"name": "slots", "kind": "grid", "pitch": [25, 25], "cells": [3, 2]}]);
        check_design(&component(other), "tray", &design, &mut out);
        let wanted = "grid (rigid), 4 × 2 cells, pitch 25 × 25 mm in the design";
        assert!(out.errors.iter().any(|e| e.contains(wanted)), "{out:?}");
    }

    /// A board whose grid's system follows its choice `System`
    /// (mitcad#3997), and a snap that fits two systems.
    fn board() -> Value {
        let mut doc = Document::new(MockKernel::default());
        for command in [
            json!({"cmd": "add_parameter", "name": "System", "unit": "Text",
                   "expression": "'openGrid'",
                   "values": ["'openGrid Lite'", "'openGrid'", "'openGrid Heavy'"]}),
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
                "mount": {"name": "openGrid", "kind": "grid", "pitch": [28, 28], "cells": [3, 2],
                          "system": "System"}}}),
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "yz",
                "mount": {"name": "Snap", "kind": "foot", "pitch": [28, 28], "footprint": [1, 1],
                          "systems": ["openGrid", "openGrid Heavy"]}}}),
        ] {
            doc.command(&command.to_string())
                .unwrap_or_else(|e| panic!("{command}: {e}"));
        }
        serde_json::from_str(&doc.to_json()).unwrap()
    }

    #[test]
    fn systems_are_listed_with_the_options_of_a_system_that_follows_a_parameter() {
        let design = board();
        // The file keeps the parameter for the grid's system, the names
        // for the foot's.
        let mounts = design_mounts(&design);
        assert_eq!(mounts[0].1["system"], json!({"param": "System"}));
        assert_eq!(
            mounts[1].1["systems"],
            json!(["openGrid", "openGrid Heavy"])
        );
        let listed = manifest_mounts(&design).unwrap();
        assert_eq!(listed[0]["system"], json!("openGrid"));
        assert_eq!(
            listed[0]["system_options"],
            json!(["openGrid", "openGrid Lite", "openGrid Heavy"])
        );
        assert_eq!(listed[1]["systems"], json!(["openGrid", "openGrid Heavy"]));
        assert!(listed[1].get("system_options").is_none(), "{listed}");
        let mut out = Problems::default();
        check_component(&component(listed.clone()), "board", &mut out);
        check_design(&component(listed.clone()), "board", &design, &mut out);
        assert!(out.errors.is_empty(), "{out:?}");

        // Another case says the same; another system or a missing option
        // does not.
        let mut other = listed.clone();
        other[0]["system"] = json!("OPENGRID");
        let mut out = Problems::default();
        check_design(&component(other.clone()), "board", &design, &mut out);
        assert!(out.errors.is_empty(), "{out:?}");
        other[0]["system"] = json!("openGrid Lite");
        let mut out = Problems::default();
        check_design(&component(other), "board", &design, &mut out);
        let wanted = "system openGrid Lite in the manifest";
        assert!(out.errors.iter().any(|e| e.contains(wanted)), "{out:?}");
        let mut fewer = listed.clone();
        fewer[0]["system_options"] = json!(["openGrid"]);
        let mut out = Problems::default();
        check_design(&component(fewer), "board", &design, &mut out);
        assert!(
            out.errors
                .iter()
                .any(|e| e.contains("can be of the systems openGrid in the manifest")),
            "{out:?}"
        );
        let mut snap = listed;
        snap[1]["systems"] = json!(["openGrid Lite"]);
        let mut out = Problems::default();
        check_design(&component(snap), "board", &design, &mut out);
        assert!(
            out.errors
                .iter()
                .any(|e| e.contains("systems openGrid Lite in the manifest")),
            "{out:?}"
        );
    }

    #[test]
    fn a_threaded_end_is_listed_with_the_values_of_the_default_row() {
        let mut doc = Document::new(MockKernel::default());
        for command in [
            json!({"cmd": "add_parameter", "name": "Thread", "unit": "Text",
                   "expression": "'R 1/2'"}),
            json!({"cmd": "add_parameter", "name": "Long", "expression": "13 mm"}),
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
                "mount": {"name": "end_a", "kind": "shaft",
                          "thread": {"side": "outside", "designation": "Thread",
                                     "length": "Long", "shoulder": "-Long", "gap": 1.5}}}}),
        ] {
            doc.command(&command.to_string())
                .unwrap_or_else(|e| panic!("{command}: {e}"));
        }
        let design: Value = serde_json::from_str(&doc.to_json()).unwrap();
        let listed = manifest_mounts(&design).unwrap();
        assert_eq!(
            listed[0]["thread"],
            json!({"side": "outside", "designation": "R 1/2", "length": 13.0,
                   "shoulder": -13.0, "gap": 1.5})
        );
        let mut out = Problems::default();
        check_component(&component(listed.clone()), "plug", &mut out);
        check_design(&component(listed.clone()), "plug", &design, &mut out);
        assert!(out.errors.is_empty() && out.warnings.is_empty(), "{out:?}");

        // Another length than the design's, and a shoulder of an inside
        // thread, are told.
        let mut other = listed.clone();
        other[0]["thread"]["length"] = json!("10 mm");
        let mut out = Problems::default();
        check_design(&component(other), "plug", &design, &mut out);
        let wanted = "outside thread R 1/2, length 13 mm, shoulder -13 mm, gap 1.5 mm in the \
                      design";
        assert!(out.errors.iter().any(|e| e.contains(wanted)), "{out:?}");
        let mut wrong = listed;
        wrong[0]["kind"] = json!("hole");
        wrong[0]["thread"]["side"] = json!("inside");
        let mut out = Problems::default();
        check_component(&component(wrong), "plug", &mut out);
        assert!(
            out.errors
                .iter()
                .any(|e| e.contains("an inside thread has no shoulder")),
            "{out:?}"
        );
    }

    /// Piping Component lists a valve by its pipe threads and a fitting by
    /// its ports, not a screw, a nut or a component without mount frames.
    #[test]
    fn a_pipe_thread_or_a_port_is_a_pipe_end() {
        let threaded = |thread: Value| {
            json!([{"name": "foot", "kind": "face", "joint": "rigid"},
                   {"name": "end_a", "kind": "hole", "joint": "rigid", "thread": thread}])
        };
        for (standard, designation, wanted) in [
            ("whitworth", "G 1/2", true),
            ("iso_taper", "R 1/2", true),
            ("iso_metric", "M10x1.5", false),
        ] {
            let mounts = threaded(json!({"side": "inside", "standard": standard,
                                         "designation": designation, "length": 12}));
            assert_eq!(has_pipe_end(&mounts), wanted, "{designation}");
        }
        let press = json!([{"name": "end_a", "kind": "shaft", "joint": "rigid",
            "port": {"joint": "press", "side": "outside", "size": "22", "diameter": 22}}]);
        assert!(has_pipe_end(&press));
        let foot = json!([{"name": "foot", "kind": "face", "joint": "rigid"}]);
        assert!(!has_pipe_end(&foot));
        assert!(!has_pipe_end(&json!([])));
    }
}
