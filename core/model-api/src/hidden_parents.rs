// SPDX-License-Identifier: MIT
//! New content in sight (mitcad#1995, GitHub mitcad/Mitcad#430): a command
//! that adds content (`add_feature`, `create_component`,
//! `insert_component`, `import_file`, `paste_new`) to a component that
//! only hidden occurrences place shows those occurrences again, as part of
//! its own undo step, and says so in its reply: `shown_parents`, each
//! `occurrence` (uid), `name` (`Fairlead:1`) and `path` (its names from
//! the root). The application says it in the status bar; nothing else
//! changes.
//!
//! With an isolation on (mitcad#4050, Cloud #1527), new content the
//! isolation leaves out joins it, in the same undo step: `isolated_added`
//! in the reply, each `occurrence` (the isolation's occurrence path of
//! uids, `O1/O3`; empty for a root body), `body` (a body's id), `name`
//! (`Bracket:1`, `Body2`) and `path` (its names from the root).
//!
//! What the command added is told from the bodies and occurrences it did
//! not have before: a new occurrence's component, a new body's component.
//! The model's `Document::show_hiding_occurrences` decides what hides
//! them and `Document::isolate_new_content` what joins the isolation
//! (`mitcad_model`'s `document/hidden_parents.rs`).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;

use crate::ApiError;

/// The commands that add content to a component.
pub(crate) fn adds_content(cmd: Option<&str>) -> bool {
    matches!(
        cmd,
        Some("add_feature" | "create_component" | "insert_component" | "import_file" | "paste_new")
    )
}

/// The bodies, occurrences and undo depth before a command.
pub(crate) struct ContentBefore {
    bodies: BTreeSet<BodyUid>,
    occurrences: BTreeSet<OccurrenceUid>,
    depth: usize,
}

impl ContentBefore {
    pub(crate) fn of<K: Kernel>(doc: &Document<K>) -> Self {
        Self {
            bodies: doc.body_uids(),
            occurrences: doc.assembly().occurrences.iter().map(|o| o.uid).collect(),
            depth: doc.undo_depth(),
        }
    }
}

/// Runs `command`; when it adds content (`content`, what the design had
/// before it), `show` ([`show_new_content`]) follows it, all or nothing
/// (mitcad#6778): when the content cannot be shown, the command's error is
/// that one and nothing of the command stays, so that the answer and the
/// design say the same.
pub(crate) fn with_content_shown<K: Kernel>(
    doc: &mut Document<K>,
    content: Option<ContentBefore>,
    command: impl FnOnce(&mut Document<K>) -> Result<Value, ApiError>,
    show: impl FnOnce(&mut Document<K>, &mut Value, &ContentBefore) -> Result<(), ApiError>,
) -> Result<Value, ApiError> {
    let Some(content) = content else {
        return command(doc);
    };
    doc.taken_back_if_failed(|doc| {
        let mut reply = command(doc)?;
        show(doc, &mut reply, &content)?;
        Ok(reply)
    })
}

/// After a command that added content: the components it added to that
/// only hidden occurrences place, those occurrences shown, and the new
/// occurrences and bodies an isolation leaves out added to it; the steps
/// merged into the command's last one; `shown_parents` and
/// `isolated_added` in its reply. Nothing when the command made no undo
/// step or all is in sight.
pub(crate) fn show_new_content<K: Kernel>(
    doc: &mut Document<K>,
    reply: &mut Value,
    before: &ContentBefore,
) -> Result<(), ApiError> {
    let depth = doc.undo_depth();
    if depth <= before.depth {
        return Ok(());
    }
    let mut components: Vec<ComponentUid> = Vec::new();
    let mut new_occurrences: Vec<OccurrenceUid> = Vec::new();
    for o in &doc.assembly().occurrences {
        if before.occurrences.contains(&o.uid) {
            continue;
        }
        new_occurrences.push(o.uid);
        if !components.contains(&o.component) {
            components.push(o.component);
        }
    }
    let mut new_bodies: Vec<BodyUid> = Vec::new();
    for body in doc.body_uids() {
        if before.bodies.contains(&body) {
            continue;
        }
        new_bodies.push(body);
        if let Some(component) = doc.body_component(body)
            && !components.contains(&component)
        {
            components.push(component);
        }
    }
    if components.is_empty() {
        return Ok(());
    }
    let label = doc.undo_label().unwrap_or_default().to_owned();
    let shown = doc.show_hiding_occurrences(&components, &before.occurrences)?;
    // The isolation the content joins (mitcad#4050).
    let isolated = doc.isolate_new_content(&new_occurrences, &new_bodies)?;
    if shown.is_empty() && isolated.is_empty() {
        return Ok(());
    }
    // One undo step with the command's: undo takes them all back.
    doc.merge_undo(depth - 1, &label);
    let a = doc.assembly();
    let path_name = |o: OccurrenceUid| {
        a.paths_to(
            a.occurrence(o)
                .map_or(ComponentUid::ROOT, |occurrence| occurrence.parent),
        )
        .into_iter()
        .next()
        .map(|mut path| {
            path.push(o);
            a.path_name(&path)
        })
        .unwrap_or_else(|| a.occurrence_name(o))
    };
    if !shown.is_empty() {
        let parents: Vec<Value> = shown
            .iter()
            .map(|o| json!({"occurrence": o, "name": a.occurrence_name(*o), "path": path_name(*o)}))
            .collect();
        reply["shown_parents"] = json!(parents);
    }
    if !isolated.is_empty() {
        let items: Vec<Value> = isolated
            .iter()
            .map(|item| {
                let path: Vec<OccurrenceUid> = item
                    .occurrence
                    .split('/')
                    .filter_map(|part| part.parse().ok())
                    .collect();
                let mut names = a.path_name(&path);
                let name = match item.body {
                    Some(body) => {
                        let name = doc.body_name(body);
                        names = if names.is_empty() {
                            name.clone()
                        } else {
                            format!("{names}/{name}")
                        };
                        name
                    }
                    None => path
                        .last()
                        .map_or_else(String::new, |o| a.occurrence_name(*o)),
                };
                let mut value = json!({"occurrence": item.occurrence, "name": name, "path": names});
                if let Some(body) = item.body {
                    value["body"] = json!(body);
                }
                value
            })
            .collect();
        reply["isolated_added"] = json!(items);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mitcad_model::exchange::ImportBody;
    use mitcad_model::test_support::{fails_and_leaves_redo, undo_a_step};
    use mitcad_model::testing::{MockKernel, MockShape};
    use mitcad_model::{ModelError, RecomputeMonitor, Transform};

    use super::*;
    use crate::DocumentLocal;

    /// `import_file` of a mesh into a hidden component whose occurrences
    /// are shown and which then fails, also with the monitor cancelled: the
    /// command's error is that failure, and as it says, nothing of the
    /// import is in the design, the component is hidden, and Undo and Redo
    /// are as before it (mitcad#6778). No design is known that makes
    /// `show_new_content` itself fail, so the failure is put after it.
    #[test]
    fn an_import_whose_content_cannot_be_shown_is_taken_back() {
        for cancelled in [false, true] {
            let mut doc = Document::new(MockKernel::default());
            let (_, fairlead) = doc
                .create_component(Some("Fairlead"), Transform::IDENTITY, true)
                .unwrap();
            doc.set_occurrence_visible(fairlead, false).unwrap();
            doc.kernel().files.borrow_mut().insert(
                "scan.stl".to_owned(),
                vec![ImportBody {
                    name: Some("scan".to_owned()),
                    color: None,
                    shape: MockShape::imported("mesh", 6),
                    face_colors: Vec::new(),
                }],
            );
            undo_a_step(&mut doc);
            let error = fails_and_leaves_redo(&mut doc, |doc| {
                let monitor = Arc::new(RecomputeMonitor::new());
                doc.set_monitor(Some(Arc::clone(&monitor)));
                let content = Some(ContentBefore::of(doc));
                with_content_shown(
                    doc,
                    content,
                    |doc| {
                        let import = json!({"cmd": "import_file", "path": "scan.stl"});
                        doc.run_document_command(crate::parse(import, "command")?)
                    },
                    |doc, reply, before| {
                        show_new_content(doc, reply, before)?;
                        assert_eq!(reply["shown_parents"][0]["name"], "Fairlead:1", "{reply}");
                        assert_eq!(doc.bodies().len(), 1);
                        if cancelled {
                            monitor.cancel();
                        }
                        Err(ModelError::Cancelled.into())
                    },
                )
            });
            assert_eq!(error, "the computation was canceled");
            assert!(doc.bodies().is_empty());
            assert!(!doc.assembly().occurrence(fairlead).unwrap().visible);
        }
    }
}
