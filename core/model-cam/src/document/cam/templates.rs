// SPDX-License-Identifier: MIT
//! CAM templates (idea C1, [`crate::cam::templates`], docs/cam.md
//! "Templates"): Save as Template… writes a setup's operations, or the
//! whole setup, into the user's or the project's library (mitcad#7226);
//! Insert Template puts them into a
//! setup of any design, or makes a new setup, as one undo step.
//!
//! On insert a template's tool is the setup's machine's tool that is the
//! same (cutter, holder, stick-out); for any other the user chooses: make the
//! exact tool on the machine, use one
//! of its tools, or leave the operations that cut with it out. The
//! operations' rule picks find their geometry on the new part (the stock,
//! Hole Selection, a hole like each picked one); other picks are made
//! again by the user, and Generate says so. Inserted operations are
//! ordinary operations: every check and the post gate as always.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::holes::FoundHole;
use crate::cam::copied::{LeftPatterns, NewIds};
use crate::cam::library::{self, CamLibrary};
use crate::cam::places;
use crate::cam::templates::{
    self, CamTemplate, HoleSeed, TEMPLATE_FORMAT, TemplateFile, TemplateOperation, TemplateSource,
    TemplateToolAnswer, TemplateToolChoice,
};
use crate::cam::{
    CamInput, CamOperation, CamSetup, CamState, CamTool, HoleSelectMode, OperationKind, SetupRef,
    Stock, Wcs, WcsOrigin, engine,
};
use crate::kernel::Kernel;

/// How alike two holes' sizes are to be the same (mm), as Hole Selection
/// compares them.
const SAME: f64 = 1e-3;

/// The most tools offered in a template tool's place.
const CLOSEST: usize = 5;

/// Why a lathe setup has no templates yet.
const ON_LATHE: &str =
    "Templates are for mill setups: a lathe setup cannot be saved as one or take one.";

/// The tools of a template its operations need: each operation's tool and
/// a Rest operation's bigger tool, in the template's tool order.
fn needed_tools(template: &CamTemplate) -> Vec<&CamTool> {
    let mut used = BTreeSet::new();
    for op in &template.operations {
        used.insert(op.operation.tool);
        if let OperationKind::Rest {
            from_tool: Some(n), ..
        } = &op.operation.kind
        {
            used.insert(*n);
        }
    }
    template
        .tools
        .iter()
        .filter(|t| used.contains(&t.number))
        .collect()
}

/// The number each template tool the machine has not got the same of is
/// made as: its own when free, else the next free one, in the template's
/// tool order (what `cam_template_plan` shows and an insert makes, whatever
/// is chosen for the others).
fn make_numbers(on: &[CamTool], needed: &[&CamTool]) -> BTreeMap<u32, u32> {
    let mut highest = on.iter().map(|t| t.number).max().unwrap_or(0);
    let mut out = BTreeMap::new();
    for tool in needed {
        if templates::same_tool(on, tool).is_some() {
            continue;
        }
        let number = if on.iter().any(|t| t.number == tool.number)
            || out.values().any(|n| *n == tool.number)
        {
            highest += 1;
            highest
        } else {
            tool.number
        };
        highest = highest.max(number);
        out.insert(tool.number, number);
    }
    out
}

/// A setup template's setup's name in a job: its own when free; else, for
/// a "Setup <n>" name, the next free one; else "<name> (<n>)".
pub(super) fn free_setup_name(cam: &CamState, name: &str) -> String {
    let taken = |candidate: &str| {
        cam.setups
            .iter()
            .any(|s| s.name.trim().eq_ignore_ascii_case(candidate.trim()))
    };
    if !taken(name) {
        return name.to_owned();
    }
    let numbered = name
        .strip_prefix("Setup ")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (2..)
        .map(|n| {
            if numbered {
                format!("Setup {n}")
            } else {
                format!("{name} ({n})")
            }
        })
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| format!("{name} (2)"))
}

/// A picked hole's seed, when a found hole is the pick.
fn seed_of(hole: &FoundHole) -> HoleSeed {
    HoleSeed {
        diameter: (hole.diameter * 1000.0).round() / 1000.0,
        thread: hole.thread.as_ref().map(|t| t.designation.clone()),
        depth: (hole.depth() * 1000.0).round() / 1000.0,
    }
}

/// Whether a found hole can stand for a seed in a drilling's selection:
/// a whole, open hole with the seed's diameter (Same Diameter), thread
/// (Same Thread) and depth (Only Same Hole Depth).
fn like_seed(hole: &FoundHole, seed: &HoleSeed, mode: HoleSelectMode, same_depth: bool) -> bool {
    hole.hole
        && hole.open == Some(true)
        && !hole.partial
        && (mode != HoleSelectMode::SameDiameter || (hole.diameter - seed.diameter).abs() < SAME)
        && (mode != HoleSelectMode::SameThread
            || (seed.thread.is_some()
                && hole.thread.as_ref().map(|t| &t.designation) == seed.thread.as_ref()))
        && (!same_depth || (hole.depth() - seed.depth).abs() < SAME)
}

/// The template `id` of `library`, else the project's, else the user's,
/// with the library it is in and that library's folder.
fn template_at(
    id: &str,
    library: Option<CamLibrary>,
    project: Option<&Path>,
) -> Result<(CamLibrary, PathBuf, TemplateFile), ModelError> {
    let looked_in = places::places_named(library, project).map_err(invalid)?;
    let mut missing = None;
    let count = looked_in.len();
    for (k, (place, folder)) in looked_in.into_iter().enumerate() {
        let there = folder
            .join(templates::TEMPLATES_DIR)
            .join(format!("{id}.json"))
            .is_file();
        // One that is there but cannot be read is told, not passed by.
        match templates::find_template(&folder, id) {
            Ok(file) => return Ok((place, folder, file)),
            Err(e) if there || k + 1 == count => return Err(invalid(e)),
            Err(e) => missing = Some(e),
        }
    }
    Err(invalid(missing.unwrap_or_else(|| {
        "There is no user library folder.".to_owned()
    })))
}

/// Into `cam`: the post of the user's own a template's machine writes with,
/// from the library the template is in, when the design keeps none of its
/// id. Nothing when the library has none.
fn bring_template_post(
    cam: &mut CamState,
    controller: &str,
    folder: &Path,
) -> Result<(), ModelError> {
    let Some(id) = engine::my_post::post_id(controller) else {
        return Ok(());
    };
    if cam.post(id).is_some() || cam.posts.len() >= super::my_post::MAX_POSTS {
        return Ok(());
    }
    let (found, _) = library::read_posts(CamLibrary::User, folder);
    if let Some(item) = found.into_iter().find(|p| p.id == id) {
        cam.posts.push(crate::cam::DesignPost {
            id: id.to_owned(),
            post: serde_json::to_value(&item.post).map_err(|e| invalid(e.to_string()))?,
        });
    }
    Ok(())
}

/// A template's summary, as `cam_templates` lists it.
fn summary(library: CamLibrary, file: &TemplateFile) -> Value {
    let t = &file.template;
    json!({
        "id": file.id,
        "library": library.id(),
        "name": t.name,
        "description": t.description,
        "kind": if t.is_setup() { "setup" } else { "operations" },
        "operations": t.operations.len(),
        "made_on": t.made_on,
        "version": t.version,
        "path": file.path.display().to_string(),
        "revision": places::revision(&file.path),
    })
}

/// What an operation of a template picks on insert, in a word.
fn picks_word(op: &TemplateOperation) -> &'static str {
    if op.needs_picks {
        "needs_picks"
    } else if matches!(
        op.operation.kind,
        OperationKind::Drill { holes: Some(_), .. }
    ) {
        "holes"
    } else if op.operation.inputs.contains(&CamInput::Stock) {
        "stock"
    } else {
        "none"
    }
}

/// Whether an operation follows another one (a V-Carve Clearance its
/// V-Carve, a rest machining the one chosen) the template has not got.
fn follows_missing(template: &CamTemplate, op: &CamOperation) -> bool {
    let mut kind = op.kind.clone();
    let followed = match kind {
        OperationKind::VCarveClearance { v_carve } => Some(v_carve),
        _ => kind.followed_operation_mut().copied(),
    };
    let has = |id: u32| template.operations.iter().any(|o| o.operation.id == id);
    followed.is_some_and(|f| !f.is_some_and(has))
}

/// Whether an operation is not checked for the holes drilled before it.
fn already_drilled(op: &CamOperation) -> bool {
    matches!(
        op.kind,
        OperationKind::Drill {
            already_drilled: true,
            ..
        } | OperationKind::ThreadMill {
            already_drilled: true,
            ..
        }
    )
}

/// The G-code a setup's template brings in as it was typed, for the user
/// to read before the insert: its manual blocks, each after which of its
/// operations, and, when its machine comes along (`machine_added`), the
/// lines of the machine's own tool changer.
fn brought_code(template: &CamTemplate, machine_added: bool) -> (Value, Value) {
    let name = |id: u32| {
        let op = template.operations.iter().find(|o| o.operation.id == id);
        op.map(|o| o.operation.name.clone())
    };
    let manual = template
        .setup
        .iter()
        .flat_map(|s| &s.manual_code)
        .map(|c| json!({"name": c.name, "after": c.after.and_then(name), "lines": c.lines()}))
        .collect();
    let changer = template
        .machine
        .as_ref()
        .filter(|_| machine_added)
        .and_then(|m| match &m.machine.tool_changer {
            engine::machine::ToolChanger::Macro(c) => {
                Some(json!({"unload": c.unload, "load": c.load}))
            }
            _ => None,
        });
    (manual, json!(changer))
}

/// Commands and queries of this file, on a document.
pub trait CamTemplatesCommands<K: Kernel> {
    /// Saves operations, or a whole setup, as a template of a library
    /// (`cam_template_save`). `replace`: the id of the template it
    /// replaces (`version` the version read, refused when it was saved
    /// since); without it a template of the same name is refused. The
    /// design is unchanged.
    #[allow(clippy::too_many_arguments)]
    fn save_cam_template(
        &self,
        source: &TemplateSource,
        name: &str,
        description: &str,
        replace: Option<&str>,
        version: Option<u32>,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// The `cam_templates` query: the templates by name, of the project's
    /// library and then the user's (`library`: that one's alone), and with
    /// `id` that one's operations and tools.
    fn cam_templates_json(
        &self,
        id: Option<&str>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// The `cam_template_plan` query: what inserting template `id` into
    /// `setup` (a setup template: a new setup) would do, nothing changed:
    /// per tool the machine's same tool, else the closest ones with how
    /// they differ (`warnings` what may crash or cut otherwise) and the
    /// number the exact tool would get; per operation what it picks; and
    /// the G-code that comes in as it was typed ([`brought_code`]).
    fn cam_template_plan_json(
        &self,
        id: &str,
        setup: Option<&SetupRef>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Puts a template of a library into the design
    /// (`cam_template_insert`): its operations into `setup` at `index`
    /// (last when left out), or a setup template as a new setup. `answers`
    /// say what to do for each template tool the machine has not got the
    /// same of; one missing is refused. One undo step. Returns the setup's
    /// id, the new operations' ids, the tools added, the operations left
    /// out and those that need picks.
    fn insert_cam_template(
        &mut self,
        id: &str,
        setup: Option<&SetupRef>,
        index: Option<usize>,
        answers: &[TemplateToolAnswer],
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Takes a template out of a library (`cam_template_delete`; the
    /// user's when none is named). The design is unchanged.
    fn delete_cam_template(
        &self,
        id: &str,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<(), ModelError>;
}

impl<K: Kernel> CamTemplatesCommands<K> for Document<K> {
    fn save_cam_template(
        &self,
        source: &TemplateSource,
        name: &str,
        description: &str,
        replace: Option<&str>,
        version: Option<u32>,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let (s, ops) = self.cam_template_operations(source)?;
        let setup = &self.state().cam.setups[s];
        if self.cam_on_lathe(setup) {
            return Err(invalid(ON_LATHE));
        }
        if setup.nest.is_some() {
            return Err(invalid(
                "A setup machining a nest's sheet cannot be saved as a template.",
            ));
        }
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        // The tools: each operation's, and a Rest operation's bigger one.
        let mut tools: Vec<CamTool> = Vec::new();
        let mut take = |number: u32, op: &CamOperation| -> Result<(), ModelError> {
            if tools.iter().any(|t| t.number == number) {
                return Ok(());
            }
            let tool = machine.and_then(|m| m.tools.get(number)).ok_or_else(|| {
                invalid(format!(
                    "{}: the setup's machine has no tool {number}.",
                    op.name
                ))
            })?;
            // Without its rows for this design's own materials (mitcad#7215).
            tools.push(CamTool {
                design_cutting_data: Vec::new(),
                ..tool.clone()
            });
            Ok(())
        };
        for op in &ops {
            take(op.tool, op)?;
            if let OperationKind::Rest {
                from_tool: Some(n), ..
            } = &op.kind
            {
                take(*n, op)?;
            }
        }
        let mut holes = None;
        let operations = ops
            .iter()
            .map(|op| self.cam_template_operation(setup, &mut holes, op))
            .collect::<Result<Vec<_>, _>>()?;
        let whole = matches!(source, TemplateSource::Setup(_));
        let mut left = LeftPatterns::default();
        let kept_setup = whole.then(|| {
            let mut kept = setup.clone();
            kept.id = 0;
            kept.bodies.clear();
            kept.fixtures.clear();
            kept.operations.clear();
            kept.placement = None;
            kept.visible = true;
            kept.leave_material();
            if matches!(kept.stock, Stock::Body { .. }) {
                kept.stock = Stock::default();
            }
            // A work zero picked on this part: the stock's, as a new
            // setup's; its axes from the setup's own.
            let origin = match &kept.wcs.origin {
                WcsOrigin::Point { .. } => Wcs::default().origin,
                other => other.clone(),
            };
            kept.wcs = Wcs {
                origin,
                orientation: kept.wcs.orientation,
                ..Wcs::default()
            };
            kept.patterns = self.cam_patterns_in_numbers(setup);
            left = kept.leave_pattern_picks();
            kept
        });
        let holders = tools
            .iter()
            .filter_map(|t| t.holder.as_deref())
            .filter_map(|name| {
                let key = library::HolderFile::key(name);
                self.state()
                    .cam
                    .holders
                    .iter()
                    .find(|h| {
                        h.read()
                            .is_ok_and(|f| library::HolderFile::key(&f.name) == key)
                    })
                    .cloned()
            })
            .fold(Vec::new(), |mut all, h| {
                if !all.contains(&h) {
                    all.push(h);
                }
                all
            });
        let mut template = CamTemplate {
            format: TEMPLATE_FORMAT.to_owned(),
            version: 0,
            name: name.trim().to_owned(),
            description: description.to_owned(),
            made_on: machine.map(|m| m.machine.name.clone()),
            setup: kept_setup,
            machine: machine.filter(|_| whole).map(|m| {
                let mut kept = m.clone();
                kept.leave_design();
                kept
            }),
            holders,
            tools,
            operations,
        };
        let project = self.cam_project(project);
        let folder = library::library_folder(library, project.as_deref()).map_err(invalid)?;
        let (files, _) = templates::read_templates(&folder);
        let (id, expected) = match replace {
            Some(id) => {
                templates::find_template(&folder, id).map_err(invalid)?;
                (id.to_owned(), version)
            }
            None => {
                let key = template.name.to_lowercase();
                if files.iter().any(|f| f.template.name.to_lowercase() == key) {
                    return Err(invalid(match library {
                        CamLibrary::User => format!(
                            "Your library has a template named {}: replace it, or give this one another name.",
                            template.name
                        ),
                        CamLibrary::Project => format!(
                            "The project's library has a template named {}: replace it, or give this one another name.",
                            template.name
                        ),
                    }));
                }
                (templates::new_template_id(), Some(0))
            }
        };
        let (path, version) =
            templates::write_template(&folder, &id, &mut template, expected).map_err(invalid)?;
        if library == CamLibrary::Project {
            self.bring_cam_items(places::CamItemKind::Template, &id, project.as_deref())?;
        }
        let needs: Vec<&str> = template
            .operations
            .iter()
            .filter(|o| o.needs_picks)
            .map(|o| o.operation.name.as_str())
            .chain(left.directions.iter().map(String::as_str))
            .collect();
        Ok(json!({
            "id": id,
            "name": template.name,
            "library": library.id(),
            "path": path.display().to_string(),
            "version": version,
            "kind": if whole { "setup" } else { "operations" },
            "operations": template.operations.len(),
            "needs_picks": needs,
            "patterns_left_out": left.gone,
        }))
    }

    fn cam_templates_json(
        &self,
        id: Option<&str>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let project = project.as_deref();
        let shown = library.unwrap_or(CamLibrary::User);
        let folder = library::library_folder(shown, project).ok();
        let mut listed: Vec<Value> = Vec::new();
        let mut problems: Vec<String> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        for (place, folder) in places::places_named(library, project).unwrap_or_default() {
            let (files, trouble) = templates::read_templates(&folder);
            problems.extend(trouble);
            for file in &files {
                let key = library::HolderFile::key(&file.template.name);
                let mut row = summary(place, file);
                row["shadowed"] = json!(keys.contains(&key));
                keys.push(key);
                listed.push(row);
            }
        }
        let mut out = json!({
            "folder": folder.map(|f| f.join(templates::TEMPLATES_DIR).display().to_string()),
            "templates": listed,
            "problems": problems,
        });
        if let Some(id) = id {
            let (place, _, file) = template_at(id, library, project)?;
            let t = &file.template;
            let mut detail = summary(place, &file);
            detail["operations"] = t
                .operations
                .iter()
                .map(|o| {
                    json!({
                        "name": o.operation.name,
                        "kind": o.operation.kind.id(),
                        "tool": o.operation.tool,
                        "picks": picks_word(o),
                    })
                })
                .collect();
            detail["tools"] = needed_tools(t)
                .into_iter()
                .map(|tool| json!({"number": tool.number, "name": tool.name, "words": templates::tool_words(tool)}))
                .collect();
            detail["setup"] = json!(t.setup.as_ref().map(|s| s.name.clone()));
            detail["machine"] = json!(t.machine.as_ref().map(|m| m.id.clone()));
            out["template"] = detail;
        }
        Ok(out)
    }

    fn cam_template_plan_json(
        &self,
        id: &str,
        setup: Option<&SetupRef>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let (place, _, file) = template_at(id, library, project.as_deref())?;
        let template = &file.template;
        let (target, tools, machine_added) = self.cam_template_target(template, setup)?;
        let needed = needed_tools(template);
        let make = make_numbers(&tools, &needed);
        let mut planned = Vec::new();
        for tool in needed {
            let mut row = json!({
                "tool": tool.number,
                "name": tool.name,
                "words": templates::tool_words(tool),
            });
            if let Some(same) = templates::same_tool(&tools, tool) {
                row["same"] = json!(same);
            } else {
                row["make_number"] = json!(make.get(&tool.number));
                row["closest"] = templates::closest_tools(&tools, tool)
                    .into_iter()
                    .take(CLOSEST)
                    .map(|t| {
                        json!({
                            "number": t.number,
                            "name": t.name,
                            "words": templates::tool_words(t),
                            "differences": templates::tool_differences(t, tool),
                            "warnings": templates::tool_warnings(t, tool),
                        })
                    })
                    .collect();
            }
            planned.push(row);
        }
        let mut holes = None;
        let operations: Vec<Value> = template
            .operations
            .iter()
            .map(|o| {
                let mut row = json!({
                    "name": o.operation.name,
                    "kind": o.operation.kind.id(),
                    "tool": o.operation.tool,
                    "picks": picks_word(o),
                });
                if follows_missing(template, &o.operation) {
                    row["picks"] = json!("needs_operation");
                }
                if already_drilled(&o.operation) {
                    row["already_drilled"] = json!(true);
                }
                if !o.seeds.is_empty() {
                    match self.cam_template_seeds(&target, &mut holes, o) {
                        Ok(found) if found.is_empty() => row["picks"] = json!("needs_picks"),
                        Ok(found) => row["holes_found"] = json!(found.len()),
                        Err(e) => row["holes_error"] = json!(e),
                    }
                }
                row
            })
            .collect();
        let (manual_code, tool_change) = brought_code(template, machine_added);
        Ok(json!({
            "template": summary(place, &file),
            "machine_added": machine_added,
            "tools": planned,
            "operations": operations,
            "manual_code": manual_code,
            "tool_change": tool_change,
        }))
    }

    fn insert_cam_template(
        &mut self,
        id: &str,
        setup: Option<&SetupRef>,
        index: Option<usize>,
        answers: &[TemplateToolAnswer],
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let project = project.as_deref();
        let (_, folder, file) = template_at(id, library, project)?;
        let template = &file.template;
        let (target, _, machine_added) = self.cam_template_target(template, setup)?;
        let mut cam: CamState = self.state().cam.clone();
        // The holders its tools name that the design keeps no copy of.
        for holder in &template.holders {
            let Ok(file) = holder.read() else { continue };
            if cam.holder_named(&file.name).is_some() {
                continue;
            }
            let mut kept = holder.clone();
            let mut n = 2;
            while cam.holders.iter().any(|h| h.id == kept.id) {
                kept.id = format!("{}-{n}", holder.id);
                n += 1;
            }
            cam.holders.push(kept);
        }
        // The setup: the one named, or the template's made new.
        let s =
            if template.is_setup() {
                if machine_added && let Some(m) = &template.machine {
                    if cam.machines.len() >= crate::cam::MAX_MACHINES {
                        return Err(invalid(format!(
                            "A design keeps at most {} machines.",
                            crate::cam::MAX_MACHINES
                        )));
                    }
                    cam.machines.push(m.clone());
                    bring_template_post(&mut cam, &m.machine.controller, &folder)?;
                }
                if cam.setups.len() >= crate::cam::MAX_SETUPS {
                    return Err(invalid(format!(
                        "A design has at most {} setups.",
                        crate::cam::MAX_SETUPS
                    )));
                }
                let mut new = target.clone();
                new.id = cam.take_id();
                new.name = free_setup_name(&cam, &new.name);
                new.patterns.clear();
                new.manual_code.clear();
                cam.setups.push(new);
                cam.setups.len() - 1
            } else {
                self.cam_setup_index(setup.ok_or_else(|| {
                    invalid("Choose the setup the template's operations go into.")
                })?)?
            };
        let machine_id = cam.setups[s].machine.clone();
        let m = machine_id
            .as_deref()
            .and_then(|id| cam.machines.iter().position(|m| m.id == id));
        // Each template tool's number on the machine (None: left out).
        let mut numbers: BTreeMap<u32, Option<u32>> = BTreeMap::new();
        let mut added = Vec::new();
        let needed = needed_tools(template);
        let make = m.map_or_else(BTreeMap::new, |m| {
            make_numbers(&cam.machines[m].tools.tools, &needed)
        });
        for tool in needed {
            let Some(m) = m else {
                return Err(invalid(
                    "Give the setup a machine first: the template's tools go into it.",
                ));
            };
            let on = &cam.machines[m].tools.tools;
            if let Some(same) = templates::same_tool(on, tool) {
                numbers.insert(tool.number, Some(same));
                continue;
            }
            let answer = answers.iter().find(|a| a.tool == tool.number).ok_or_else(|| {
                invalid(format!(
                    "The machine has no tool like the template's {}: make it, use one of the machine's tools, or leave its operations out.",
                    templates::tool_words(tool)
                ))
            })?;
            let number = match answer.choice {
                TemplateToolChoice::Leave => None,
                TemplateToolChoice::Use(n) => {
                    if on.iter().all(|t| t.number != n) {
                        return Err(invalid(format!("The setup's machine has no tool {n}.")));
                    }
                    Some(n)
                }
                TemplateToolChoice::Make => {
                    let number = make.get(&tool.number).copied().unwrap_or(tool.number);
                    let mut made = tool.clone();
                    made.number = number;
                    if let Some(holder) = made.holder.as_deref() {
                        super::part_holders::bring_cam_holder(&mut cam, holder, project);
                    }
                    cam.machines[m].tools.tools.push(made);
                    added.push(number);
                    Some(number)
                }
            };
            numbers.insert(tool.number, number);
        }
        if let Some(m) = m {
            cam.machines[m].check().map_err(invalid)?;
        }
        // The operations, their ids new, their tools the machine's.
        let mut ids = NewIds::default();
        let mut new_ids = Vec::new();
        let mut left_out = Vec::new();
        let mut needs = BTreeSet::new();
        let mut holes = None;
        let setup_now = cam.setups[s].clone();
        let mut at = index.unwrap_or(usize::MAX);
        for o in &template.operations {
            let Some(Some(tool)) = numbers.get(&o.operation.tool).copied() else {
                left_out.push(o.operation.name.clone());
                continue;
            };
            // A Rest after a larger tool left out goes too: from no tool it
            // would rest after the setup's operations, another cut.
            if let OperationKind::Rest {
                from_tool: Some(n), ..
            } = &o.operation.kind
                && !matches!(numbers.get(n), Some(Some(_)))
            {
                left_out.push(o.operation.name.clone());
                continue;
            }
            if cam.setups[s].operations.len() >= crate::cam::MAX_OPERATIONS {
                return Err(invalid(format!(
                    "A setup has at most {} operations.",
                    crate::cam::MAX_OPERATIONS
                )));
            }
            let mut op = o.operation.clone();
            let old = op.id;
            op.id = cam.take_id();
            op.generated = None;
            op.threads_told = op.kind.selects_by_thread();
            op.tool = tool;
            // A name the job has already: the next free one, as Duplicate
            // gives.
            if cam
                .setups
                .iter()
                .flat_map(|s| &s.operations)
                .any(|o| o.name.trim().eq_ignore_ascii_case(op.name.trim()))
            {
                op.name = super::duplicate_name(&cam, &op.name);
            }
            if let OperationKind::Rest { from_tool, .. } = &mut op.kind
                && let Some(n) = *from_tool
            {
                *from_tool = numbers.get(&n).copied().flatten();
            }
            // (A template saved by an earlier version may still name
            // positions picked in its own design.)
            let left = op.leave_picks();
            let seeds = self
                .cam_template_seeds(&setup_now, &mut holes, o)
                .map_err(invalid)?;
            if o.needs_picks || left.picks || left.tabs || (!o.seeds.is_empty() && seeds.is_empty())
            {
                needs.insert(op.id);
            }
            op.inputs.extend(seeds);
            self.check_cam_operation(&cam, &cam.setups[s], &op)?;
            ids.add(old, op.id);
            new_ids.push(op.id);
            let ops = &mut cam.setups[s].operations;
            let to = at.min(ops.len());
            ops.insert(to, op);
            at = to + 1;
        }
        // The operation each one follows, once all are in (a V-Carve comes
        // after its clearances): its copy; one the template has not got is
        // chosen again.
        let mut needs_picks = Vec::new();
        for op in &mut cam.setups[s].operations {
            if new_ids.contains(&op.id) && (ids.follow(op, |_| false) || needs.contains(&op.id)) {
                needs_picks.push(op.name.clone());
            }
        }
        // A tool made only for operations then left out is not added.
        if let Some(m) = m {
            let used: BTreeSet<u32> = cam.setups[s]
                .operations
                .iter()
                .filter(|o| new_ids.contains(&o.id))
                .flat_map(|o| {
                    let rest = match &o.kind {
                        OperationKind::Rest { from_tool, .. } => *from_tool,
                        _ => None,
                    };
                    std::iter::once(o.tool).chain(rest)
                })
                .collect();
            cam.machines[m]
                .tools
                .tools
                .retain(|t| !added.contains(&t.number) || used.contains(&t.number));
            added.retain(|n| used.contains(n));
        }
        // A setup template's patterns and manual code, naming the new ids;
        // what names an operation left out goes too.
        if let Some(kept) = &template.setup {
            let new = &mut cam.setups[s];
            ids.bring_patterns_and_code(kept, new);
            new.check_patterns_together().map_err(invalid)?;
            let checked = cam.setups[s].clone();
            self.check_cam_setup(&cam, &checked)?;
        } else {
            cam.setups[s].check_patterns_together().map_err(|e| {
                invalid(format!(
                    "{e} Insert the template before or after the pattern's operations."
                ))
            })?;
        }
        if new_ids.is_empty() && !template.is_setup() {
            return Err(invalid(
                "Every operation of the template was left out: nothing to insert.",
            ));
        }
        let setup_id = cam.setups[s].id;
        let label = format!("Insert Template {}", template.name);
        self.commit_cam(cam, &label, ())?;
        Ok(json!({
            "setup": setup_id,
            "operations": new_ids,
            "tools_added": added,
            "machine_added": machine_added,
            "left_out": left_out,
            "needs_picks": needs_picks,
        }))
    }

    fn delete_cam_template(
        &self,
        id: &str,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<(), ModelError> {
        let project = self.cam_project(project);
        let folder = library::library_folder(library, project.as_deref()).map_err(invalid)?;
        templates::remove_template(&folder, id).map_err(invalid)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamTemplatesOps<K: Kernel> {
    /// The operations a template is saved from, with their setup's index.
    fn cam_template_operations(
        &self,
        source: &TemplateSource,
    ) -> Result<(usize, Vec<CamOperation>), ModelError>;

    /// An operation as a template keeps it: its picks only where they are
    /// a rule (the module's documentation), no toolpath state.
    fn cam_template_operation(
        &self,
        setup: &CamSetup,
        holes: &mut Option<Vec<FoundHole>>,
        op: &CamOperation,
    ) -> Result<TemplateOperation, ModelError>;

    /// The setup a template goes into, as it will be: the setup `setup`
    /// names (a template of operations), or a setup template's own made
    /// new; and the tools of the machine it cuts on.
    fn cam_template_target(
        &self,
        template: &CamTemplate,
        setup: Option<&SetupRef>,
    ) -> Result<(CamSetup, Vec<CamTool>, bool), ModelError>;

    /// The holes a template's drillings pick in place of their seeds, in
    /// `setup` (empty when it finds none or has none to find).
    fn cam_template_seeds(
        &self,
        setup: &CamSetup,
        holes: &mut Option<Result<Vec<FoundHole>, String>>,
        op: &TemplateOperation,
    ) -> Result<Vec<CamInput>, String>;
}

impl<K: Kernel> CamTemplatesOps<K> for Document<K> {
    fn cam_template_operations(
        &self,
        source: &TemplateSource,
    ) -> Result<(usize, Vec<CamOperation>), ModelError> {
        match source {
            TemplateSource::Setup(setup) => {
                let s = self.cam_setup_index(setup)?;
                Ok((s, self.state().cam.setups[s].operations.clone()))
            }
            TemplateSource::Operations(ids) => {
                if ids.is_empty() {
                    return Err(invalid("Choose the operations to save as a template."));
                }
                let mut setup = None;
                for id in ids {
                    let (s, _) = self.cam_operation_index(*id)?;
                    if setup.is_some_and(|t| t != s) {
                        return Err(invalid(
                            "A template takes operations of one setup: choose them in one setup.",
                        ));
                    }
                    setup = Some(s);
                }
                let s = setup.unwrap_or_default();
                // In the setup's order.
                let ops = self.state().cam.setups[s]
                    .operations
                    .iter()
                    .filter(|o| ids.contains(&o.id))
                    .cloned()
                    .collect();
                Ok((s, ops))
            }
        }
    }

    fn cam_template_operation(
        &self,
        setup: &CamSetup,
        holes: &mut Option<Vec<FoundHole>>,
        op: &CamOperation,
    ) -> Result<TemplateOperation, ModelError> {
        if let OperationKind::RouterEdge { .. } = op.kind {
            return Err(invalid(format!(
                "{} follows a Router Edge of this design: a template cannot hold it.",
                op.name
            )));
        }
        let mut kept = op.clone();
        kept.generated = None;
        let left = kept.leave_picks();
        let picked: Vec<&CamInput> = op
            .inputs
            .iter()
            .filter(|i| **i != CamInput::Stock)
            .collect();
        let mut seeds = Vec::new();
        let mut needs_picks = left.picks || left.tabs;
        if let OperationKind::Drill {
            holes: Some(rule), ..
        } = &op.kind
        {
            // Hole Selection finds the holes again; those it compares with
            // are kept as seeds.
            needs_picks = false;
            let compares = matches!(
                rule.mode,
                HoleSelectMode::SameDiameter | HoleSelectMode::SameThread
            ) || rule.same_depth
                || rule.same_top;
            if compares && !picked.is_empty() {
                if holes.is_none() {
                    let sf = self.cam_setup_frame(setup).map_err(invalid)?;
                    *holes = Some(self.cam_holes(setup, &sf).map_err(invalid)?);
                }
                let found = holes.as_deref().unwrap_or_default();
                for input in &picked {
                    if let Some(h) = found.iter().find(|h| h.picked_by(input)) {
                        let seed = seed_of(h);
                        if !seeds.contains(&seed) {
                            seeds.push(seed);
                        }
                    }
                }
                if seeds.is_empty() {
                    needs_picks = true;
                }
            }
        }
        Ok(TemplateOperation {
            operation: kept,
            seeds,
            needs_picks,
        })
    }

    fn cam_template_target(
        &self,
        template: &CamTemplate,
        setup: Option<&SetupRef>,
    ) -> Result<(CamSetup, Vec<CamTool>, bool), ModelError> {
        if let Some(kept) = &template.setup {
            if setup.is_some() {
                return Err(invalid(
                    "A setup's template makes a new setup: insert it on the CAM folder, not into a setup.",
                ));
            }
            let mut new = kept.clone();
            new.operations.clear();
            let (tools, added) = match &template.machine {
                Some(m) => match self.state().cam.machine(&m.id) {
                    Some(here) => (here.tools.tools.clone(), false),
                    None => {
                        if m.machine.lathe.is_some() {
                            return Err(invalid(ON_LATHE));
                        }
                        (m.tools.tools.clone(), true)
                    }
                },
                None => {
                    new.machine = None;
                    (Vec::new(), false)
                }
            };
            if new.machine.is_none() && !template.operations.is_empty() {
                return Err(invalid(
                    "The template's setup has no machine: its operations' tools have nowhere to go.",
                ));
            }
            return Ok((new, tools, added));
        }
        let setup =
            setup.ok_or_else(|| invalid("Choose the setup the template's operations go into."))?;
        let s = self.cam_setup_index(setup)?;
        let target = self.state().cam.setups[s].clone();
        if self.cam_on_lathe(&target) {
            return Err(invalid(ON_LATHE));
        }
        let machine = target
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .ok_or_else(|| {
                invalid("Give the setup a machine first: the template's tools go into it.")
            })?;
        Ok((target, machine.tools.tools.clone(), false))
    }

    fn cam_template_seeds(
        &self,
        setup: &CamSetup,
        holes: &mut Option<Result<Vec<FoundHole>, String>>,
        op: &TemplateOperation,
    ) -> Result<Vec<CamInput>, String> {
        let OperationKind::Drill {
            holes: Some(rule), ..
        } = &op.operation.kind
        else {
            return Ok(Vec::new());
        };
        if op.seeds.is_empty() {
            return Ok(Vec::new());
        }
        if holes.is_none() {
            *holes = Some(
                self.cam_setup_frame(setup)
                    .and_then(|sf| self.cam_holes(setup, &sf)),
            );
        }
        let found = match holes.as_ref() {
            Some(Ok(found)) => found,
            Some(Err(e)) => return Err(e.clone()),
            None => return Ok(Vec::new()),
        };
        let mut picks = Vec::new();
        for seed in &op.seeds {
            let Some(h) = found
                .iter()
                .find(|h| like_seed(h, seed, rule.mode, rule.same_depth))
            else {
                continue;
            };
            let input = h.input()?;
            if !picks.contains(&input) {
                picks.push(input);
            }
        }
        Ok(picks)
    }
}
