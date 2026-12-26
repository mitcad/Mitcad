// SPDX-License-Identifier: MIT
//! Recognize Threads (mitcad#5749, see `reference/holes-machine-elements.md`,
//! "Recognize Threads"): the `recognize_threads` query, which lists the
//! threads modelled as grooves in a body with their sizes, and the
//! `convert_threads` command, which turns the picked ones into cosmetic
//! threads in one undo step (`Document::recognize_threads` and
//! `Document::convert_threads`).

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::features::ThreadStandard;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::thread_recognition::{MatchStatus, RecognizedThread};
use mitcad_model_commands::ThreadPick;

/// A thread to convert: its `index` in the query's list, and a size of its
/// `sizes` (needed when it matched several).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadPickIn {
    index: usize,
    #[serde(default)]
    standard: Option<ThreadStandard>,
    #[serde(default)]
    designation: Option<String>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ThreadRecognitionCommand {
        "convert_threads" => ConvertThreads {
            /// The body by uid (`F1.b0`).
            body: BodyUid,
            /// The threads to convert, by their index in the
            /// `recognize_threads` query's list.
            threads: Vec<ThreadPickIn>,
        },
    }
}

/// The `recognize_threads` query: the threads modelled in a body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecognizeThreadsQuery {
    body: BodyUid,
}

/// A recognised thread as the query lists it.
fn thread_json(thread: &RecognizedThread) -> Value {
    let size = thread.matched_size();
    json!({
        "index": thread.index,
        "status": match thread.status {
            MatchStatus::Matched => "matched",
            MatchStatus::Ambiguous => "ambiguous",
            MatchStatus::Unmatched => "unmatched",
        },
        "convertible": size.is_some() && thread.problems.is_empty(),
        "standard": size.map(|s| s.standard),
        "designation": size.map(|s| s.designation.clone()),
        "sizes": thread.sizes,
        "internal": thread.internal,
        "right_handed": thread.right_handed,
        "pitch": thread.pitch,
        "lead": thread.lead,
        "starts": thread.starts,
        "major_diameter": thread.major_diameter,
        "minor_diameter": thread.minor_diameter,
        "flank_angle": thread.flank_angle,
        "start": thread.start,
        "end": thread.end,
        "direction": thread.direction,
        "length": thread.length,
        "turns": thread.turns,
        "faces": thread.faces,
        "problems": thread.problems,
    })
}

/// Runs the command; the answer lists what each conversion made.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ThreadRecognitionCommand,
) -> Result<Value, ApiError> {
    let ThreadRecognitionCommand::ConvertThreads { body, threads } = command;
    // A designation without a standard is an ISO metric one, as a thread's
    // size is.
    let picks: Vec<ThreadPick> = threads
        .into_iter()
        .map(|pick| ThreadPick {
            index: pick.index,
            size: pick
                .designation
                .map(|designation| (pick.standard.unwrap_or_default(), designation)),
        })
        .collect();
    let converted = doc.convert_threads(body, &picks)?;
    Ok(json!({
        "body": body,
        "converted": converted
            .iter()
            .map(|c| json!({
                "index": c.index,
                "conversion": c.conversion,
                "thread": c.thread,
                "standard": c.standard,
                "designation": c.designation,
                "internal": c.internal,
            }))
            .collect::<Vec<_>>(),
    }))
}

/// The query's answer: the body and its threads, in the order the command
/// names them by.
pub(crate) fn query<K: Kernel>(
    doc: &Document<K>,
    query: &RecognizeThreadsQuery,
) -> Result<Value, ApiError> {
    let threads = doc.recognize_threads(query.body)?;
    Ok(json!({
        "body": query.body,
        "threads": threads.iter().map(thread_json).collect::<Vec<_>>(),
    }))
}
