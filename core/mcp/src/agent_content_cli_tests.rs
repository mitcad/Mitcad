// SPDX-License-Identifier: MIT
//! `mitcad-cli ai-content` (mitcad#6100): what waits listed, one item shown
//! and approved or revoked in the user's store, by a person at a terminal
//! only; its images seen first; text that cannot act on the terminal.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::agent_content::{ApprovalStore, Disclosure, filter_comments};
use crate::agent_content_cli::{Action, Content, Request, Terminal, parse, run, terminal_text};

const DESIGN: &str = "design:/work/bracket.mitcad";
const PROJECT: &str = "project:/work";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n a picture";

struct Bracket {
    comments: Value,
    project: &'static str,
    design: &'static str,
}

impl Content for Bracket {
    fn title(&self) -> String {
        "bracket".to_owned()
    }

    fn disclosure(&self, store: &ApprovalStore) -> Disclosure {
        Disclosure::from_store(
            store,
            "D1",
            DESIGN,
            Some(PROJECT),
            self.project,
            self.design,
        )
    }

    fn comments(&self) -> &Value {
        &self.comments
    }

    fn image(&self, comment: &str, image: &str) -> Result<Vec<u8>, String> {
        assert_eq!((comment, image), ("C1", "A1"));
        Ok(PNG.to_vec())
    }
}

fn bracket() -> Bracket {
    let digest: String = Sha256::digest(PNG)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Bracket {
        comments: json!({"comments": [
            {"id": "C1", "text": "Make this hole M6.", "author": "user", "status": "open",
             "attachments": [{"id": "A1", "name": "hole.png", "sha256": digest}],
             "replies": [{"author": "Ben", "text": "Also\u{1b}[2J\u{202e}chamfer it."}]}
        ]}),
        project: "Use metric fasteners.",
        design: "Keep the four mounting holes.",
    }
}

/// A folder of the test's own.
fn scratch(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("mitcad-ai-content-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// Runs `arguments` with `answer` typed: the result and what was printed.
fn ask(
    content: &Bracket,
    folder: &std::path::Path,
    arguments: &str,
    answer: &str,
    interactive: bool,
) -> (Result<bool, String>, String) {
    let mut request = parse(&words(arguments)).unwrap();
    // The images beside the store, wherever the test runs.
    request.images = request.images.map(|images| folder.join(images));
    let mut input = answer.as_bytes();
    let mut output = Vec::new();
    let result = run(
        &request,
        content,
        Some(&folder.join("approvals.json")),
        &mut Terminal {
            input: &mut input,
            output: &mut output,
            interactive,
        },
    );
    (result, String::from_utf8(output).unwrap())
}

#[test]
fn the_arguments_name_a_design_an_action_and_an_item() {
    assert_eq!(
        parse(&words("a.mitcad approve comment:C1 --images look")).unwrap(),
        Request {
            design: PathBuf::from("a.mitcad"),
            action: Action::Approve,
            item: "comment:C1".to_owned(),
            images: Some(PathBuf::from("look")),
        }
    );
    assert_eq!(parse(&words("a.mitcad")).unwrap().action, Action::List);
    for wrong in [
        "",
        "a.mitcad approve",
        "a.mitcad enable comment:C1",
        "a.mitcad approve comment:C1 --yes",
        "a.mitcad approve comment:C1 --images",
        "a.mitcad --images look",
    ] {
        assert!(parse(&words(wrong)).is_err(), "{wrong}");
    }
}

#[test]
fn items_are_listed_then_approved_and_revoked_one_at_a_time() {
    let folder = scratch("approve");
    let content = bracket();
    let (done, text) = ask(&content, &folder, "a.mitcad", "", false);
    assert_eq!(done, Ok(true));
    assert_eq!(
        text,
        "bracket: 4 waiting for review, 0 shared with AI assistants\n\
         \x20 project-instructions  waiting for review\n\
         \x20 design-instructions   waiting for review\n\
         \x20 comment:C1            waiting for review, 1 image\n\
         \x20 reply:C1/1            waiting for review\n"
    );
    // Shown, then approved by the word typed.
    let (done, text) = ask(
        &content,
        &folder,
        "a.mitcad approve design-instructions",
        "approve\n",
        true,
    );
    assert_eq!(done, Ok(true), "{text}");
    let shown = text.find("  | Keep the four mounting holes.").unwrap();
    assert!(shown < text.find("Type approve").unwrap(), "{text}");
    let store = ApprovalStore::load(&folder.join("approvals.json")).unwrap();
    assert_eq!(store.approvals_of(DESIGN).count(), 1);
    assert_eq!(store.approvals_of(PROJECT).count(), 0);
    // Any other answer, an end of the input too, approves nothing.
    for answer in ["y\n", "", "Approve it\n"] {
        let (done, _) = ask(
            &content,
            &folder,
            "a.mitcad approve project-instructions",
            answer,
            true,
        );
        assert_eq!(done, Ok(false), "{answer:?}");
    }
    let store = ApprovalStore::load(&folder.join("approvals.json")).unwrap();
    assert_eq!(store.approvals_of(PROJECT).count(), 0);
    // Changed since: the earlier text beside the new one.
    let changed = Bracket {
        design: "Move the mounting holes.",
        ..bracket()
    };
    let (_, text) = ask(
        &changed,
        &folder,
        "a.mitcad show design-instructions",
        "",
        false,
    );
    assert!(text.contains("changed since approved"), "{text}");
    assert!(
        text.contains("Approved before:\n  | Keep the four"),
        "{text}"
    );
    // Revoked: no answer needed.
    let (done, text) = ask(
        &content,
        &folder,
        "a.mitcad revoke design-instructions",
        "",
        false,
    );
    assert_eq!(done, Ok(true));
    assert!(text.contains("Revoked"), "{text}");
    let store = ApprovalStore::load(&folder.join("approvals.json")).unwrap();
    assert_eq!(store.approvals_of(DESIGN).count(), 0);
    let (done, _) = ask(&content, &folder, "a.mitcad show comment:C9", "", false);
    assert!(done.is_err());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn nothing_is_approved_without_a_person_at_a_terminal() {
    let folder = scratch("script");
    let (done, text) = ask(
        &bracket(),
        &folder,
        "a.mitcad approve comment:C1 --images look",
        "approve\n",
        false,
    );
    assert!(done.unwrap_err().contains("a person at a terminal"));
    assert_eq!(text, "");
    assert!(!folder.join("approvals.json").exists());
    assert!(!folder.join("look").exists());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn images_are_written_out_before_their_comment_is_approved() {
    let folder = scratch("images");
    let content = bracket();
    let (done, _) = ask(
        &content,
        &folder,
        "a.mitcad approve comment:C1",
        "approve\n",
        true,
    );
    assert!(done.unwrap_err().contains("--images"));
    let arguments = "a.mitcad approve comment:C1 --images look";
    let (done, text) = ask(&content, &folder, arguments, "approve\n", true);
    assert_eq!(done, Ok(true), "{text}");
    assert_eq!(fs::read(folder.join("look/C1-A1.png")).unwrap(), PNG);
    // What the headless server then gives an assistant.
    let store = ApprovalStore::load(&folder.join("approvals.json")).unwrap();
    let given = filter_comments(&content.comments, Some(&content.disclosure(&store)));
    assert_eq!(given["comments"][0]["text"], "Make this hole M6.");
    assert_eq!(given["withheld"], 1);
    // Another file of that name is not written over.
    fs::write(folder.join("look/C1-A1.png"), b"mine").unwrap();
    let (done, _) = ask(
        &content,
        &folder,
        "a.mitcad show comment:C1 --images look",
        "",
        false,
    );
    assert!(done.is_err());
    assert_eq!(fs::read(folder.join("look/C1-A1.png")).unwrap(), b"mine");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn approving_disabled_instructions_enables_them_for_the_design() {
    let folder = scratch("disabled");
    let path = folder.join("approvals.json");
    let mut store = ApprovalStore::default();
    assert!(store.disable_instructions(&[DESIGN.to_owned()]));
    store.save(&path).unwrap();
    let content = bracket();
    let (done, text) = ask(
        &content,
        &folder,
        "a.mitcad approve project-instructions",
        "approve\n",
        true,
    );
    assert_eq!(done, Ok(true));
    assert!(text.contains("disabled for this design"), "{text}");
    let answer = crate::agent_content::instructions_answer(
        Some(&content.disclosure(&ApprovalStore::load(&path).unwrap())),
        "D1",
    );
    assert_eq!(answer["project"]["status"], "approved");
    assert_eq!(answer["design"]["status"], "disabled");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_text_cannot_act_on_the_terminal_or_hide() {
    assert_eq!(terminal_text("Ä 1\t2\n漢"), "Ä 1\t2\n漢");
    assert_eq!(
        terminal_text("a\u{1b}[2J\rb\u{202e}c\u{200b}d\u{e0041}"),
        "a<U+001B>[2J<U+000D>b<U+202E>c<U+200B>d<U+E0041>"
    );
    let folder = scratch("escape");
    let (_, text) = ask(&bracket(), &folder, "a.mitcad show reply:C1/1", "", false);
    assert!(
        text.contains("  | Also<U+001B>[2J<U+202E>chamfer it."),
        "{text}"
    );
    fs::remove_dir_all(&folder).unwrap();
}
