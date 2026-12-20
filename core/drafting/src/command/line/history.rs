// SPDX-License-Identifier: MIT
//! The command history (mitcad#5228): the session's prompts and answers
//! as text, the last [`HISTORY_LINES`] lines, for the user to read and
//! copy. Each input adds the prompt it answered, with its options and
//! default as the command line shows them, and the answer as given
//! (`Command: C`, `Center point: 10,20`, `Radius <5>: 7.5`), then what
//! the command line said (a refusal, a note) and a report's rows.

use std::collections::VecDeque;

use super::{CommandLine, Input, Response};
use crate::space::Drafting;

/// How many lines the history keeps.
pub const HISTORY_LINES: usize = 1000;

/// The lines, oldest first.
#[derive(Debug, Default)]
pub(super) struct History {
    lines: VecDeque<String>,
}

impl History {
    fn push(&mut self, line: String) {
        if self.lines.len() == HISTORY_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
}

impl CommandLine {
    /// The command history, oldest line first (mitcad#5228).
    pub fn history(&self) -> impl Iterator<Item = &str> + '_ {
        self.history.lines.iter().map(String::as_str)
    }

    /// The line an input gives the history: the prompt it answers as
    /// shown now, and the answer.
    pub(super) fn asked(&self, drafting: &Drafting, input: &Input) -> String {
        let shown = self.respond(drafting, None, None, None);
        let units = drafting.units();
        let point =
            |at: &[f64; 2]| format!("{},{}", units.show_length(at[0]), units.show_length(at[1]));
        let answer = match input {
            Input::Text { text, .. } => text.replace(['\r', '\n'], " ").trim().to_string(),
            Input::Point { at } | Input::Pick { at, .. } => point(at),
            Input::Selection { handles } => format!("{} selected", handles.len()),
            Input::Option { id } => shown
                .prompt
                .as_ref()
                .and_then(|p| p.options.iter().find(|o| &o.id == id))
                .map_or_else(|| id.clone(), |o| o.name.clone()),
            Input::Enter | Input::Repeat => String::new(),
            Input::Cancel => "*Cancel*".to_string(),
            Input::Back => "*Back*".to_string(),
        };
        let head = match &shown.prompt {
            Some(p) if shown.command.is_some() => {
                let mut head = p.prompt.clone();
                if !p.options.is_empty() {
                    let names: Vec<&str> = p.options.iter().map(|o| o.name.as_str()).collect();
                    head.push_str(&format!(" [{}]", names.join("/")));
                }
                if let Some(default) = &p.default {
                    head.push_str(&format!(" <{default}>"));
                }
                head
            }
            _ => "Command".to_string(),
        };
        format!("{head}: {answer}").trim_end().to_string()
    }

    /// Adds an input's lines to the history and gives them with its
    /// response: the prompt it answered, what the command line said, a
    /// report's rows.
    pub(super) fn recorded(&mut self, asked: String, mut response: Response) -> Response {
        let mut lines = vec![asked];
        if let Some(message) = &response.message {
            lines.push(message.clone());
        }
        if let Some(report) = &response.report {
            for row in &report.rows {
                lines.push(format!("{}: {}", row.name, row.shown));
            }
            for group in &report.groups {
                lines.push(group.title.clone());
                for row in &group.rows {
                    lines.push(format!("  {}: {}", row.name, row.shown));
                }
            }
        }
        for line in &lines {
            self.history.push(line.clone());
        }
        response.history = lines;
        response
    }
}
