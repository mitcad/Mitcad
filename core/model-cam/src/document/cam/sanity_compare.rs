// SPDX-License-Identifier: MIT
//! The Sanity Check after posting (mitcad#8011): the file Post Process
//! saved, as it is on disk now, line by line against the program an earlier
//! check reviewed, and the choices it was posted with. What keeps the two
//! from being compared is said, never passed over; a match says that they
//! are the same and nothing of whether the program is safe to run.

use serde_json::{Value, json};

use super::sanity_check::fill;
use super::setup_sheet::{Words, esc};
use crate::cam::engine::Units;
use crate::cam::engine::my_post::compare_lines;
use crate::cam::sanity_check::{PostedFile, ReviewedProgram};

fn units_word(units: Units, w: &Words<'_>) -> String {
    w.t(match units {
        Units::Millimetres => "Program in millimeters",
        Units::Inches => "Program in inches",
    })
}

/// The posting choices that differ: what, as reviewed, as posted.
fn choices(
    reviewed: &ReviewedProgram,
    posted: &PostedFile,
    w: &Words<'_>,
) -> Vec<(&'static str, String, String, String)> {
    let mut out = Vec::new();
    if reviewed.dialect != posted.dialect {
        let label = if posted.label.is_empty() {
            &posted.dialect
        } else {
            &posted.label
        };
        out.push((
            "dialect",
            w.t("Post processor"),
            reviewed.label.clone(),
            label.clone(),
        ));
    }
    if reviewed.units != posted.units {
        out.push((
            "units",
            w.t("Program units"),
            units_word(reviewed.units, w),
            units_word(posted.units, w),
        ));
    }
    if let Some(ids) = &posted.operations {
        let mut all: Vec<(u32, &str)> = Vec::new();
        for op in &reviewed.operations {
            if !all.iter().any(|(id, _)| *id == op.id) {
                all.push((op.id, &op.name));
            }
        }
        let some: Vec<&str> = all
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(_, name)| *name)
            .collect();
        if some.len() != all.len() || ids.iter().any(|id| all.iter().all(|(a, _)| a != id)) {
            let names: Vec<&str> = all.iter().map(|(_, name)| *name).collect();
            out.push((
                "operations",
                w.t("Operations posted"),
                names.join(", "),
                some.join(", "),
            ));
        }
    }
    if let Some(copies) = &posted.copies {
        let mut all: Vec<u32> = reviewed.operations.iter().filter_map(|o| o.copy).collect();
        all.sort_unstable();
        all.dedup();
        let mut some = copies.clone();
        some.sort_unstable();
        some.dedup();
        if some != all {
            let list = |l: &[u32]| l.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
            out.push(("copies", w.t("Pattern copies"), list(&all), list(&some)));
        }
    }
    out
}

/// The section of the saved file, and what it found: `{state}` with
/// `not_posted`, `not_kept`, `files`, `unreadable`, `same` or `changed`
/// (then the counts and the changes).
pub(super) fn section(
    reviewed: Option<&ReviewedProgram>,
    posted: Option<&PostedFile>,
    w: &Words<'_>,
) -> (Value, String) {
    let mut html = format!(
        "<h2>{}</h2>\n",
        esc(&w.t("The saved file against the reviewed program"))
    );
    let say = |html: &mut String, words: &str| {
        html.push_str(&format!("<p><b>{}</b></p>\n", esc(words)));
    };
    let Some(posted) = posted else {
        say(
            &mut html,
            &w.t(
                "Not compared: no program of this setup was posted since MitCad opened the design.",
            ),
        );
        return (json!({"state": "not_posted"}), html);
    };
    if let Some(files) = posted.files {
        let words = w.t("Not compared: the program was posted as %1 files, one for each tool.");
        say(&mut html, &fill(&words, &[&files.to_string()]));
        return (json!({"state": "files"}), html);
    }
    let Some(reviewed) = reviewed else {
        let words = w.t(
            "Not compared: no reviewed program is kept from before %1 was posted. Run Sanity Check before Post Process to have one.",
        );
        say(&mut html, &fill(&words, &[&posted.file]));
        return (json!({"state": "not_kept"}), html);
    };
    let text = match (&posted.text, &posted.error) {
        (Some(text), None) => text,
        (_, error) => {
            let words = w.t("Not compared: the saved file %1 could not be read. %2");
            let why = error.as_deref().unwrap_or_default();
            say(&mut html, &fill(&words, &[&posted.file, why]));
            return (json!({"state": "unreadable"}), html);
        }
    };
    let lines = compare_lines(&reviewed.text, text);
    let choices = choices(reviewed, posted, w);
    let same = lines.changes.is_empty() && lines.complete;
    if same {
        let words = w.t(
            "%1 has the same lines as the reviewed program. This does not say that the program is safe to run.",
        );
        say(&mut html, &fill(&words, &[&posted.file]));
    } else {
        let words = w.t(
            "%1 is not the reviewed program: %2 lines changed, %3 of the reviewed lines are not in it, %4 lines are new.",
        );
        say(
            &mut html,
            &fill(
                &words,
                &[
                    &posted.file,
                    &lines.changed.to_string(),
                    &lines.removed.to_string(),
                    &lines.added.to_string(),
                ],
            ),
        );
    }
    let row = |cells: [&str; 3], tag: &str| {
        let cells: String = cells
            .iter()
            .map(|c| format!("<{tag}>{c}</{tag}>"))
            .collect();
        format!("<tr>{cells}</tr>\n")
    };
    let table = "<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\" width=\"100%\">\n";
    if !choices.is_empty() {
        html.push_str(table);
        html.push_str(&row(
            [
                &esc(&w.t("Posting choice")),
                &esc(&w.t("As reviewed")),
                &esc(&w.t("As posted")),
            ],
            "th",
        ));
        for (_, what, before, now) in &choices {
            html.push_str(&row([&esc(what), &esc(before), &esc(now)], "td"));
        }
        html.push_str("</table>\n");
    }
    if !lines.changes.is_empty() {
        html.push_str(table);
        html.push_str(&row(
            [
                &esc(&w.t("Line number")),
                &esc(&w.t("Reviewed program")),
                &esc(&w.t("Saved file")),
            ],
            "th",
        ));
        let code = |l: &[String]| {
            let l: Vec<String> = l.iter().map(|l| esc(l)).collect();
            format!("<code>{}</code>", l.join("<br>"))
        };
        for change in &lines.changes {
            html.push_str(&row(
                [
                    &format!("{} / {}", change.old_line, change.new_line),
                    &code(&change.old),
                    &code(&change.new),
                ],
                "td",
            ));
        }
        html.push_str("</table>\n");
    }
    if !lines.complete {
        html.push_str(&format!(
            "<p>{}</p>\n",
            esc(&w.t("More lines differ than are shown here."))
        ));
    }
    let changed: Vec<&str> = choices.iter().map(|c| c.0).collect();
    (
        json!({
            "state": if same { "same" } else { "changed" },
            "changed": lines.changed,
            "removed": lines.removed,
            "added": lines.added,
            "changes": lines.changes,
            "complete": lines.complete,
            "choices": changed,
        }),
        html,
    )
}
