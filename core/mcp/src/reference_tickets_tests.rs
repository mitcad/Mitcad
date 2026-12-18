// SPDX-License-Identifier: MIT
//! No heading or text of the reference names a ticket (mitcad#5290): the
//! reference says what MitCad does; the tickets and git keep the history.
//! A ticket is found as the generated API reference finds one
//! (`api_reference::clean`: `mitcad#714`, `GitHub #557`, `(#12)` in prose,
//! a ticket with its repository in code). A link's target is left out: a
//! heading of another document (`app/COMMANDS.md`) may carry a number, and
//! a link to a heading of the reference is checked by the link test.
//!
//! `tools/light-checks/reference-tickets.py` ports these rules, so that a
//! branch finds its own lines before its build (mitcad#5460); a change
//! here goes there too.

use crate::api_reference::clean;

/// A line without its links' targets: `[text](target)` as `[text]`.
fn without_link_targets(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("](") {
        let Some(end) = rest[at + 2..].find(')') else {
            break;
        };
        out.push_str(&rest[..=at]);
        rest = &rest[at + 2 + end + 1..];
    }
    out.push_str(rest);
    out
}

/// The lines of a topic file that name a ticket: (line number, line).
fn naming_tickets(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut fenced = false;
    for (number, line) in text.lines().enumerate() {
        let line = without_link_targets(line);
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let names = if fenced {
            clean::names_ticket(&line)
        } else {
            clean::has_ticket(&line)
                || clean::spans(&line)
                    .iter()
                    .any(|(code, span)| *code && clean::names_ticket(span))
        };
        if names {
            found.push((number + 1, line));
        }
    }
    found
}

#[test]
fn no_heading_or_text_of_the_reference_names_a_ticket() {
    let mut found = Vec::new();
    for &(file, text) in crate::REFERENCE_FILES {
        for (number, line) in naming_tickets(text) {
            found.push(format!("{file}:{number}: {line}"));
        }
    }
    assert!(
        found.is_empty(),
        "the reference names tickets (say what MitCad does, without the ticket; a heading \
         renamed gets its row in tools/reference-move/manifest.tsv and its links):\n{}",
        found.join("\n")
    );
}

#[test]
fn tickets_are_found_in_headings_text_and_code_but_not_in_link_targets() {
    let text = "## Fillets (mitcad#12)\n\nSee GitHub #5.\n\nAs `mitcad#7` says.\n\n\
                ```json\n{\"note\": \"mitcad#9\"}\n{\"g\": \"#1\"}\n```\n\n\
                [Its panel](../../../../app/COMMANDS.md#fillets-mitcad12) and \
                [one](#fillets).\n\nFace `#1` and a G-code `#3`.\n";
    let lines: Vec<usize> = naming_tickets(text)
        .into_iter()
        .map(|(number, _)| number)
        .collect();
    assert_eq!(lines, vec![1, 3, 5, 8]);
    assert_eq!(
        without_link_targets("a [b](c#d-mitcad1) e [f](g) h"),
        "a [b] e [f] h"
    );
}
