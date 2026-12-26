// SPDX-License-Identifier: MIT
//! The XT import (mitcad#5979): `.x_t` files (the text form) and `.x_b`
//! files (neutral binary), read by `mitcad_xt` and built by OCCT as the
//! `.sldprt` import's stored bodies are (`build_xt_bodies`).
//!
//! - A file whose root is a body (or a partition of bodies): its bodies as
//!   one base feature, exact B-rep, with their colours and their faces'.
//! - A file whose root is an assembly: each part it instances a component
//!   (imported once; a body part's body its base feature, a sub-assembly's
//!   instances placed in it), each instance an occurrence at its transform
//!   (metres become mm).
//! - Names: the file's name attributes, else the file's stem (numbered for
//!   several bodies or parts).
//! - Warnings: what each body's reader could not read, a body not built or
//!   not valid, an instance not placed; a file that does not read says why.
//!
//! The `import_xt` document command and `mitcad-cli import-xt`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_import::outcomes::BodyOutcome;
use mitcad_import::whole_import;
use mitcad_model::{BaseInput, ComponentUid, Transform};
use mitcad_model_api::ApiError;
use mitcad_xt::assembly::{Structure, name_of};
use mitcad_xt::read::{Form, TransmitKind, XtFile, file_header};

use crate::Document;
use crate::brep_import::Source;
use crate::kernel::exchange::ffi::catch_occt_crashes;
use crate::sldprt_import::{
    BuiltBodies, bounds_value, build_xt_bodies, file_name, numbered_names, stem,
};

/// The options of `import_xt` (JSON).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// A readable report instead of JSON.
    #[serde(default)]
    text: bool,
    /// Also write the JSON report to this file.
    #[serde(default)]
    report_path: Option<String>,
}

/// Reads an XT file, or says in words why it cannot be imported.
fn read_file(path: &Path) -> Result<XtFile, String> {
    let data = std::fs::read(path).map_err(|e| format!("the file cannot be read: {e}"))?;
    let header = file_header(&data).ok();
    if header.as_ref().map(|h| h.kind) == Some(TransmitKind::Deltas) {
        return Err(
            "the file holds the changes between two states of a model, not a model: nothing to import"
                .to_owned(),
        );
    }
    XtFile::read(&data).map_err(|e| match header.and_then(|h| h.version) {
        Some(v) if !mitcad_xt::schema::version_checked(v) => format!(
            "XT data of modeler version {}, which this import does not read ({e})",
            mitcad_xt::schema::major_version(v)
        ),
        _ => format!("the XT data cannot be read: {e}"),
    })
}

/// The bodies' names: each body's name attribute, else the file's stem
/// (numbered when there are several).
fn body_names(file: &XtFile, read: &[mitcad_xt::XtBody], stem: &str) -> Vec<String> {
    let numbered = numbered_names(stem, read.len());
    read.iter()
        .zip(numbered)
        .map(|(b, n)| file.node(b.node).and_then(name_of).unwrap_or(n))
        .collect()
}

/// An import under way: what it built and placed so far.
struct Run<'a> {
    doc: &'a mut Document,
    file: &'a XtFile,
    source: Source<'a>,
    /// The file's name and stem.
    name: String,
    stem: String,
    /// Each body's report row.
    bodies: Vec<Value>,
    outcomes: BTreeMap<BodyOutcome, usize>,
    bounds: Option<([f64; 3], [f64; 3])>,
    /// An assembly's components (by part) and their report rows.
    components: HashMap<usize, (ComponentUid, usize)>,
    component_rows: Vec<Value>,
    occurrences: Vec<Value>,
    instances: usize,
    sub_assemblies: usize,
    warnings: Vec<String>,
}

impl Run<'_> {
    /// Takes built bodies' report rows, outcomes and box.
    fn take(&mut self, built: &BuiltBodies, component: Option<&str>) {
        for (o, n) in &built.outcomes {
            *self.outcomes.entry(*o).or_default() += n;
        }
        if let Some(b) = built.bounds {
            self.bounds = Some(match self.bounds {
                None => b,
                Some((lo, hi)) => (
                    std::array::from_fn(|k| lo[k].min(b.0[k])),
                    std::array::from_fn(|k| hi[k].max(b.1[k])),
                ),
            });
        }
        for v in &built.values {
            let mut v = v.clone();
            if let Some(c) = component {
                v["component"] = json!(c);
            }
            self.bodies.push(v);
        }
    }

    /// A file of bodies: one base feature of them in the design.
    fn bodies_into_root(&mut self) -> Result<(), ApiError> {
        let read = mitcad_xt::bodies(self.file, &mitcad_xt::Options::default());
        let names = body_names(self.file, &read, &self.stem);
        let built = build_xt_bodies(&self.source, &read, &names);
        self.take(&built, None);
        if built.bodies.is_empty() {
            return Ok(());
        }
        let added = self.doc.0.add_colored_base_features(
            &format!("Import {}", self.name),
            vec![BaseInput {
                name: Some(self.stem.clone()),
                source: Some(self.name.clone()),
                ..BaseInput::new(built.bodies)
            }],
        )?;
        self.warnings
            .extend(added.into_iter().flat_map(|a| a.warnings));
        Ok(())
    }

    /// Places an assembly part's instances in `parent`: each part a
    /// component the first time, an occurrence of it after.
    fn place(&mut self, s: &Structure, assembly: usize, parent: ComponentUid) {
        for instance in s.parts[assembly].instances.clone() {
            // (Stopped by the memory guard: the import is taken back.)
            if whole_import::stopped() {
                return;
            }
            self.instances += 1;
            let part = &s.parts[instance.part];
            let name = part
                .name
                .clone()
                .unwrap_or_else(|| format!("{} {}", self.stem, instance.part));
            let mut rows: Vec<Vec<f64>> = instance.rows.iter().map(|r| r.to_vec()).collect();
            for r in &mut rows {
                r[3] *= 1000.0;
            }
            let transform = match mitcad_model::assembly::from_rows_straightened(&rows) {
                Ok((t, _)) => t,
                Err(e) => {
                    self.warnings.push(format!(
                        "an occurrence of {name} is not rigid ({e}): placed at the origin"
                    ));
                    rows = Transform::IDENTITY
                        .linear
                        .iter()
                        .map(|r| vec![r[0], r[1], r[2], 0.0])
                        .collect();
                    Transform::IDENTITY
                }
            };
            let placed = match self.components.get(&instance.part).copied() {
                Some((c, _)) => self.doc.0.add_occurrence(c, parent, transform).map(|_| c),
                None => match self.doc.0.add_component(Some(&name), parent, transform) {
                    Ok((c, _)) => {
                        self.components
                            .insert(instance.part, (c, self.component_rows.len()));
                        self.component_rows.push(json!({
                            "name": name,
                            "kind": if part.assembly { "assembly" } else { "part" },
                            "component": c.to_string(),
                            "occurrences": 0,
                        }));
                        if part.assembly {
                            self.sub_assemblies += 1;
                            self.place(s, instance.part, c);
                        } else {
                            self.fill(part.node, c, &name);
                        }
                        Ok(c)
                    }
                    Err(e) => Err(e),
                },
            };
            match placed {
                Ok(c) => {
                    if let Some(&(_, row)) = self.components.get(&instance.part) {
                        let n = self.component_rows[row]["occurrences"]
                            .as_u64()
                            .unwrap_or(0);
                        self.component_rows[row]["occurrences"] = json!(n + 1);
                    }
                    self.occurrences.push(json!({
                        "name": name,
                        "component": c.to_string(),
                        "parent": parent.to_string(),
                        "instance_name": instance.name,
                        // The placement in its parent (mm), rows of
                        // `[m0, m1, m2, t]`.
                        "rows": rows,
                    }));
                }
                Err(e) => {
                    self.warnings
                        .push(format!("an occurrence of {name} could not be placed: {e}"));
                }
            }
        }
    }

    /// Fills a body part's new component with its body as a base feature.
    fn fill(&mut self, node: u32, component: ComponentUid, name: &str) {
        let Some(read) = mitcad_xt::body(self.file, node, &mitcad_xt::Options::default()) else {
            return;
        };
        let built = build_xt_bodies(&self.source, &[read], &[name.to_owned()]);
        self.take(&built, Some(name));
        if built.bodies.is_empty() {
            return;
        }
        let added = self.doc.0.add_colored_base_features(
            &format!("Import {name}"),
            vec![BaseInput {
                name: Some(name.to_owned()),
                source: Some(self.name.clone()),
                component: Some(component),
                ..BaseInput::new(built.bodies)
            }],
        );
        match added {
            Ok(added) => self
                .warnings
                .extend(added.into_iter().flat_map(|a| a.warnings)),
            Err(e) => self
                .warnings
                .push(format!("{name}: its body could not be added: {e}")),
        }
    }
}

/// What each body's row says in words: the geometry its reader did not
/// read, that it was not built, or not valid.
pub(crate) fn body_notes(b: &Value) -> Vec<String> {
    let mut said: Vec<String> = b["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(|s| format!("not read: {s}")))
        .collect();
    if b["built"] != true {
        said.push(match b["error"].as_str() {
            Some(e) if !e.is_empty() => format!("it could not be built: {e}"),
            _ => "it could not be built".to_owned(),
        });
    } else if b["kind"] == "solid" && !(b["solid"] == true && b["valid"] == true) {
        said.push("the geometry kernel finds it not valid".to_owned());
    }
    said
}

impl Document {
    /// The XT import's report.
    fn import_xt_report(&mut self, path: &str, options: &Options) -> Result<Value, ApiError> {
        let p = Path::new(path);
        let name = file_name(p);
        let started = std::time::Instant::now();
        let file = read_file(p).map_err(|e| ApiError(format!("{name}: {e}")))?;
        catch_occt_crashes();
        let label = format!("Import {name}");
        let depth = self.0.undo_depth();
        let schema = file.header.schema.clone();
        let structure = mitcad_xt::assembly::structure(&file);
        let mut run = Run {
            doc: self,
            file: &file,
            source: Source {
                document: "",
                blob: &name,
                asm_version: &schema,
                history: false,
                history_step: 0,
            },
            name: name.clone(),
            stem: stem(p),
            bodies: Vec::new(),
            outcomes: BTreeMap::new(),
            bounds: None,
            components: HashMap::new(),
            component_rows: Vec::new(),
            occurrences: Vec::new(),
            instances: 0,
            sub_assemblies: 0,
            warnings: Vec::new(),
        };
        match &structure {
            None => run.bodies_into_root()?,
            Some(s) => {
                run.warnings.extend(s.issues.iter().cloned());
                if s.parts.first().is_none_or(|root| root.instances.is_empty()) {
                    run.warnings
                        .push("the assembly holds no instances: nothing to import".to_owned());
                }
                run.place(s, 0, ComponentUid::ROOT);
            }
        }
        whole_import::check().map_err(ApiError)?;
        let Run {
            bodies,
            outcomes,
            bounds,
            component_rows,
            occurrences,
            instances,
            sub_assemblies,
            warnings: run_warnings,
            ..
        } = run;
        self.0.merge_undo(depth, &label);
        // Each body's notes as the import's warnings, then the rest.
        let mut warnings: Vec<String> = bodies
            .iter()
            .flat_map(|b| {
                let body = b["name"].as_str().unwrap_or_default().to_owned();
                body_notes(b)
                    .into_iter()
                    .map(move |n| format!("{body}: {n}"))
            })
            .collect();
        warnings.extend(run_warnings);
        if bodies.is_empty() && structure.is_none() {
            warnings.push("the file holds no bodies".to_owned());
        }
        let n = |key: &str| bodies.iter().filter(|b| b[key] == true).count();
        let built_count = n("built");
        let checked = bodies
            .iter()
            .filter(|b| b["box_holds_geometry"].is_boolean())
            .count();
        let holds_own = n("box_holds_geometry");
        let solids = bodies.iter().filter(|b| b["kind"] == "solid").count();
        let valid_solids = bodies
            .iter()
            .filter(|b| b["kind"] == "solid" && b["solid"] == true && b["valid"] == true)
            .count();
        let mut checks = vec![
            json!({"name": "bodies stored", "expected": "> 0", "found": bodies.len(), "pass": !bodies.is_empty()}),
            json!({"name": "every body built", "expected": bodies.len(), "found": built_count, "pass": built_count == bodies.len()}),
            json!({"name": "every solid valid", "expected": solids, "found": valid_solids, "pass": valid_solids == solids}),
            json!({"name": "each body's box holds its own geometry", "expected": checked, "found": holds_own, "pass": holds_own == checked}),
        ];
        if structure.is_some() {
            checks.push(
                json!({"name": "every instance placed", "expected": instances,
                               "found": occurrences.len(), "pass": occurrences.len() == instances}),
            );
        }
        let pass = checks.iter().all(|c| c["pass"] == true);
        let notices = BodyOutcome::notices(outcomes.clone(), &warnings);
        let items: Vec<Value> = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let outcome = if b["built"] != true {
                    "not built"
                } else if b["kind"] == "solid" && b["valid"] != true {
                    "not valid"
                } else {
                    "valid"
                };
                json!({
                    "index": i + 1,
                    "name": b["name"],
                    "type": b["kind"],
                    "outcome": outcome,
                    "note": body_notes(b).join("; "),
                })
            })
            .collect();
        let mut report = json!({
            "file": name,
            "format": "xt",
            "form": match file.header.form { Form::Text => "text", Form::NeutralBinary => "binary" },
            "modeller_version": file.header.version,
            "schema": schema,
            "transmit": match file.header.kind {
                TransmitKind::Part => "part",
                TransmitKind::Partition => "partition",
                TransmitKind::Deltas => "deltas",
            },
            "assembly": structure.is_some(),
            "nodes": file.nodes.len(),
            "bodies": bodies,
            "components": component_rows,
            "occurrences": occurrences,
            "sub_assemblies": sub_assemblies,
            "bounds": bounds_value(bounds),
            "checks": checks,
            "pass": pass,
            "warnings": warnings,
            "items": items,
            "outcomes": outcomes.iter().map(|(o, n)| (format!("{o:?}"), *n)).collect::<BTreeMap<_, _>>(),
        });
        report["notices"] = mitcad_model::notice::to_json(&notices);
        report["seconds"] = json!(started.elapsed().as_secs_f64());
        if let Some(out) = &options.report_path {
            let text = serde_json::to_string_pretty(&report).expect("the report serializes");
            std::fs::write(out, format!("{text}\n"))
                .map_err(|e| ApiError(format!("{out}: {e}")))?;
        }
        Ok(report)
    }

    /// The bridge's `import_xt`: the report as JSON, or text. On a thread
    /// with the assembly import's stack: an assembly's sub-assemblies are
    /// placed by recursion.
    pub fn import_xt(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        let json = if json.trim().is_empty() { "{}" } else { json };
        let options: Options = serde_json::from_str(json)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = crate::assembly_stack::on_assembly_stack(self, |document| {
            document.without_job(|document| {
                document.guarded_import(|document| document.import_xt_report(path, &options))
            })
        })?;
        Ok(if options.text {
            summary(&report)
        } else {
            serde_json::to_string_pretty(&report).expect("the report serializes")
        })
    }

    /// `{"cmd": "import_xt", "path": ..., ...}`.
    pub fn import_xt_command(&mut self, mut command: Value) -> Result<Value, ApiError> {
        let path = command
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError("import_xt needs a \"path\"".to_owned()))?
            .to_owned();
        if let Some(map) = command.as_object_mut() {
            map.remove("cmd");
            map.remove("path");
        }
        let options: Options = serde_json::from_value(command)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = crate::assembly_stack::on_assembly_stack(self, |document| {
            document.without_job(|document| {
                document.guarded_import(|document| document.import_xt_report(&path, &options))
            })
        })?;
        Ok(json!({
            "file": report["file"],
            "format": report["format"],
            "notices": report["notices"],
            "report": report,
        }))
    }
}

/// Three numbers to three decimals.
pub(crate) fn triple(v: [f64; 3]) -> String {
    format!("({:.3}, {:.3}, {:.3})", v[0], v[1], v[2])
}

/// The import report as text.
fn summary(report: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let form = if report["form"] == "text" {
        "text form"
    } else {
        "neutral binary"
    };
    let version = report["modeller_version"]
        .as_u64()
        .map_or_else(|| "unknown".to_owned(), |v| v.to_string());
    let bodies = report["bodies"].as_array().cloned().unwrap_or_default();
    let mut text = String::new();
    if report["assembly"] == true {
        let components = report["components"].as_array().cloned().unwrap_or_default();
        text.push_str(&format!(
            "Imported {} ({form}, modeler version {version}): an assembly of {} parts, {} sub-assemblies, {} occurrences placed\n",
            report["file"].as_str().unwrap_or_default(),
            components.iter().filter(|c| c["kind"] == "part").count(),
            n(&report["sub_assemblies"]),
            report["occurrences"].as_array().map_or(0, Vec::len),
        ));
        for c in &components {
            text.push_str(&format!(
                "  component {}: {}, {} occurrences\n",
                c["name"].as_str().unwrap_or_default(),
                c["kind"].as_str().unwrap_or_default(),
                n(&c["occurrences"]),
            ));
        }
        for o in report["occurrences"].as_array().into_iter().flatten() {
            let row = |i: usize, j: usize| o["rows"][i][j].as_f64().unwrap_or(0.0);
            text.push_str(&format!(
                "  occurrence of {} at {} mm, x axis {}, z axis {}\n",
                o["name"].as_str().unwrap_or_default(),
                triple([row(0, 3), row(1, 3), row(2, 3)]),
                triple([row(0, 0), row(1, 0), row(2, 0)]),
                triple([row(0, 2), row(1, 2), row(2, 2)]),
            ));
        }
    } else {
        text.push_str(&format!(
            "Imported {} ({form}, modeler version {version}): {} bodies\n",
            report["file"].as_str().unwrap_or_default(),
            bodies.len(),
        ));
    }
    for b in &bodies {
        let colour = b["colour"]
            .as_array()
            .filter(|c| c.len() == 3)
            .map(|c| {
                let x = |i: usize| c[i].as_f64().unwrap_or(0.0);
                format!(", color {}", triple([x(0), x(1), x(2)]))
            })
            .unwrap_or_default();
        let faces = match n(&b["coloured_faces"]) {
            0 => String::new(),
            k => format!(", {k} faces colored"),
        };
        text.push_str(&format!(
            "  {}: {} {}, {} faces, volume {:.3} mm³{colour}{faces}{}\n",
            b["name"].as_str().unwrap_or_default(),
            if b["valid"] == true {
                "valid"
            } else {
                "not valid"
            },
            b["kind"].as_str().unwrap_or_default(),
            n(&b["faces"]),
            b["volume"].as_f64().unwrap_or(0.0),
            b["error"]
                .as_str()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default(),
        ));
    }
    for c in report["checks"].as_array().into_iter().flatten() {
        text.push_str(&format!(
            "  check {}: {} ({})\n",
            c["name"].as_str().unwrap_or_default(),
            if c["pass"] == true { "pass" } else { "FAIL" },
            c["found"]
        ));
    }
    for w in report["warnings"].as_array().into_iter().flatten() {
        text.push_str(&format!("  warning: {}\n", w.as_str().unwrap_or_default()));
    }
    text.push_str(if report["pass"] == true {
        "pass\n"
    } else {
        "FAIL\n"
    });
    text
}

/// The text form of an `import_xt` report given as JSON.
pub fn xt_report_text(json: &str) -> String {
    serde_json::from_str::<Value>(json)
        .map_or_else(|e| format!("not a report: {e}\n"), |v| summary(&v))
}

/// Whether an `import_xt` report given as JSON passes its checks.
pub fn xt_report_passes(json: &str) -> bool {
    serde_json::from_str::<Value>(json).is_ok_and(|v| v["pass"] == true)
}

/// Writes the XT import's test files into `dir` (tests): `Cube.x_t` and
/// `Cube.x_b` (a 10 mm cube, one face red, in the text form and in neutral
/// binary), `Cylinder.x_t` and `Cylinder.X_B` (radius 5 mm, 40 mm long),
/// `Frame.x_t` and `Frame.x_b` (an assembly named Frame of two instances
/// of a cube named Block: 100 mm along x; a quarter turn about z, 50 mm
/// along y and 20 mm up), `Foreign.x_t` (the cube with a face on foreign
/// geometry, which the reader does not read) and `Machine.x_b` (data in a
/// machine-dependent binary form).
pub fn xt_write_test_files(dir: &str) -> Result<(), String> {
    use mitcad_xt::testdata;
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let put = |name: &str, bytes: Vec<u8>| {
        std::fs::write(dir.join(name), bytes).map_err(|e| format!("{name}: {e}"))
    };
    put("Cube.x_t", testdata::cube_file(0.01, true))?;
    put("Cube.x_b", testdata::cube_file(0.01, false))?;
    put("Cylinder.x_t", testdata::cylinder_file(0.005, 0.04, true))?;
    put("Cylinder.X_B", testdata::cylinder_file(0.005, 0.04, false))?;
    put("Frame.x_t", testdata::assembly_file(true))?;
    put("Frame.x_b", testdata::assembly_file(false))?;
    put("Foreign.x_t", testdata::foreign_face_cube_file(0.01, true))?;
    let mut machine = b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ**\n**END_OF_HEADER*****\n".to_vec();
    machine.extend_from_slice(b"PS\0\x01\x08\x00\x00\x00");
    machine.extend_from_slice(&testdata::cube(0.01, false)[4..]);
    put("Machine.x_b", machine)?;
    Ok(())
}
