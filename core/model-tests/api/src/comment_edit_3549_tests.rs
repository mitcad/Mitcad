// SPDX-License-Identifier: MIT
//! Editing comments and replies after they were written (mitcad#3549,
//! GitHub mitcad/Mitcad#1186): `edit_comment` with a `reply` number, a new
//! `text`, `attachments` to add and `remove_attachments`, on the mock
//! kernel. Text-only, image-only and combined edits of a comment and of a
//! reply (the user's and an agent's), each one undo step, undone and
//! redone; an unchanged edit makes no step; refused edits (bad images,
//! targets that are not there) leave the entry as it was; kept images keep
//! their ids and new ones take new ids, also after saving and reading the
//! design again; the author, the time, the target, the status and the
//! resolution stay; the `comments` revision grows on an effective edit only,
//! and a live MCP subscriber of `mitcad://comments` hears of it.

use serde_json::{Value, json};

use mitcad_mcp::{COMMENTS_URI, LiveSession, PROTOCOL_VERSION, PreparedMessage, Vocabulary};
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_api::classes;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn comments(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "comments"}))
}

fn comment(doc: &Document<MockKernel>, id: &str) -> Value {
    comments(doc)["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no comment {id}"))
}

fn revision(doc: &Document<MockKernel>) -> u64 {
    comments(doc)["revision"].as_u64().unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// An edit's own answer: `changed` and, when it attached images,
/// `attachments`; without the fields every command that made an undo step
/// answers (`error`, `recomputed`).
fn edit_fields(answer: &Value) -> Value {
    let mut fields = json!({"changed": answer["changed"]});
    if let Some(ids) = answer.get("attachments") {
        fields["attachments"] = ids.clone();
    }
    fields
}

/// The start of a PNG file of `width` × `height` pixels as its header says,
/// with `tag` after it so that two of the same size differ.
fn png(width: u32, height: u32, tag: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(13u32.to_be_bytes());
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0]);
    bytes.extend([0, 0, 0, 0]);
    bytes.extend(0u32.to_be_bytes());
    bytes.extend(b"IEND");
    bytes.extend([0xae, 0x42, 0x60, 0x82, tag]);
    bytes
}

/// A BMP file's header of 2 × 2 pixels: no image a comment takes.
fn bmp() -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.resize(14, 0);
    bytes.extend(40u32.to_le_bytes());
    bytes.extend(2i32.to_le_bytes());
    bytes.extend(2i32.to_le_bytes());
    bytes.resize(54, 0);
    bytes
}

fn attachment(bytes: &[u8], name: &str) -> Value {
    json!({"data": mitcad_model::internal::base64::encode(bytes), "name": name})
}

fn attachment_ids(listed: &Value) -> Vec<String> {
    listed
        .as_array()
        .map(|images| {
            images
                .iter()
                .map(|image| image["id"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn attachment_bytes(doc: &Document<MockKernel>, comment: &str, id: &str) -> Vec<u8> {
    let answer = query(
        doc,
        json!({"query": "comment_attachment", "comment": comment, "id": id}),
    );
    mitcad_model::internal::base64::decode(answer["data"].as_str().unwrap()).unwrap()
}

/// Sketch1 (F1) and the parameter `width`; C1 on Sketch1 by the user with
/// A1; its reply 1 by the user with A2 and A3, its reply 2 by an agent;
/// C2 on `width` by an agent, addressed; C3 on the whole design.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "add_parameter", "name": "width", "value": "20 mm"},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "add_comment", "text": "round this", "target": {"feature": "F1"},
               "attachments": [attachment(&png(3, 2, 1), "capture.png")]}),
    );
    command(
        &mut doc,
        json!({"cmd": "reply_comment", "id": "C1", "text": "like these",
               "attachments": [attachment(&png(4, 4, 2), "first.png"),
                               attachment(&png(5, 5, 3), "second.png")]}),
    );
    command(
        &mut doc,
        json!({"cmd": "reply_comment", "id": "C1", "text": "Which radius?", "author": "claude-code"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_comment", "text": "check this size", "target": {"parameter": "width"},
               "author": "claude-code"}),
    );
    command(
        &mut doc,
        json!({"cmd": "address_comment", "id": "C2", "resolution": "width is 20 mm",
               "author": "claude-code"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_comment", "text": "the whole thing", "target": {"design": true}}),
    );
    doc
}

/// What an edit keeps of a comment: everything but the text and the
/// images of the entry edited.
fn kept(comment: &Value) -> Value {
    let mut kept = comment.clone();
    for key in ["text", "attachments"] {
        kept.as_object_mut().unwrap().remove(key);
    }
    for reply in kept["replies"].as_array_mut().unwrap() {
        reply.as_object_mut().unwrap().remove("text");
        reply.as_object_mut().unwrap().remove("attachments");
    }
    kept
}

/// Done when: a comment's text and a reply's (an agent's) changed alone,
/// each one undo step with its label, the rest of the comment as it was;
/// the same text again changes nothing and makes no step; an addressed
/// comment stays addressed with its resolution; the old command form keeps
/// its `changed` answer.
#[test]
fn a_comment_s_and_a_reply_s_text_is_edited_alone() {
    let mut doc = design();
    let before = comment(&doc, "C1");
    let r0 = revision(&doc);
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "text": "  round this 2 mm  "}),
    );
    assert_eq!(edit_fields(&edited), json!({"changed": true}));
    assert_eq!(undo_label(&doc), "Edit Comment C1");
    assert!(revision(&doc) > r0, "an edit grows the revision");
    let after = comment(&doc, "C1");
    assert_eq!(after["text"], "round this 2 mm");
    assert_eq!(kept(&after), kept(&before));
    assert_eq!(after["attachments"], before["attachments"]);
    assert_eq!(after["replies"], before["replies"]);

    // The same text: nothing changes, no undo step, the same revision.
    let r1 = revision(&doc);
    let unchanged = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "text": "round this 2 mm"}),
    );
    assert_eq!(edit_fields(&unchanged), json!({"changed": false}));
    assert_eq!(undo_label(&doc), "Edit Comment C1");
    assert_eq!(revision(&doc), r1);

    // An agent's reply, edited by the user: its author and time stay, the
    // other reply too.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "reply": 2, "text": "Which radius? 2 or 3 mm?"}),
    );
    assert_eq!(edit_fields(&edited), json!({"changed": true}));
    assert_eq!(undo_label(&doc), "Edit Reply to C1");
    let after = comment(&doc, "C1");
    let reply = &after["replies"][1];
    assert_eq!(reply["text"], "Which radius? 2 or 3 mm?");
    assert_eq!(reply["author"], "claude-code");
    assert_eq!(reply["created"], before["replies"][1]["created"]);
    assert_eq!(after["replies"][0], before["replies"][0]);
    assert_eq!(after["text"], "round this 2 mm");

    // Undo and redo take each edit back and bring it again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(comment(&doc, "C1")["replies"][1]["text"], "Which radius?");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(comment(&doc, "C1"), before);
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(
        comment(&doc, "C1")["replies"][1]["text"],
        "Which radius? 2 or 3 mm?"
    );

    // An addressed comment by an agent: the text changes, the status and
    // the resolution stay (reopening is Reopen's).
    let c2 = comment(&doc, "C2");
    command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C2", "text": "check this size again"}),
    );
    let after = comment(&doc, "C2");
    assert_eq!(after["text"], "check this size again");
    assert_eq!(after["status"], "addressed");
    assert_eq!(after["resolution"], "width is 20 mm");
    assert_eq!(after["addressed_by"], "claude-code");
    assert_eq!(after["author"], "claude-code");
    assert_eq!(kept(&after), kept(&c2));

    // A comment on the whole design.
    command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C3", "text": "the whole design"}),
    );
    assert_eq!(comment(&doc, "C3")["text"], "the whole design");
    assert_eq!(comment(&doc, "C3")["target"], json!({"design": true}));
}

/// Done when: images added to a comment and to a reply without a new text,
/// a single image removed, and one replaced (removed and another added)
/// with a new text in one undo step: the kept images keep their ids and
/// bytes, the new ones take the next ids; undo and redo take the whole
/// edit back and bring it again; a change of images recomputes nothing.
#[test]
fn images_are_added_removed_and_replaced_in_one_step() {
    let mut doc = design();
    let before = comment(&doc, "C1");
    assert_eq!(attachment_ids(&before["attachments"]), ["A1"]);
    assert_eq!(
        attachment_ids(&before["replies"][0]["attachments"]),
        ["A2", "A3"]
    );
    let recomputes = doc.recompute_count();

    // Image only, on the comment: after the one it keeps.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1",
               "attachments": [attachment(&png(6, 6, 4), "detail.png")]}),
    );
    assert_eq!(
        edit_fields(&edited),
        json!({"changed": true, "attachments": ["A4"]})
    );
    assert_eq!(undo_label(&doc), "Edit Comment C1");
    let after = comment(&doc, "C1");
    assert_eq!(attachment_ids(&after["attachments"]), ["A1", "A4"]);
    assert_eq!(after["text"], "round this");
    assert_eq!(attachment_bytes(&doc, "C1", "A1"), png(3, 2, 1));
    assert_eq!(attachment_bytes(&doc, "C1", "A4"), png(6, 6, 4));

    // Image only, on an agent's reply that had none.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "reply": 2,
               "attachments": [attachment(&png(7, 7, 5), "answer.png")]}),
    );
    assert_eq!(
        edit_fields(&edited),
        json!({"changed": true, "attachments": ["A5"]})
    );
    assert_eq!(undo_label(&doc), "Edit Reply to C1");
    assert_eq!(
        attachment_ids(&comment(&doc, "C1")["replies"][1]["attachments"]),
        ["A5"]
    );

    // One image removed alone: its sibling stays.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "remove_attachments": ["A4"]}),
    );
    assert_eq!(edit_fields(&edited), json!({"changed": true}));
    assert_eq!(attachment_ids(&comment(&doc, "C1")["attachments"]), ["A1"]);

    // Replaced, with a new text: one step for all three changes.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "reply": 1, "text": "like this one",
               "remove_attachments": ["A2"],
               "attachments": [attachment(&png(8, 8, 6), "better.png")]}),
    );
    assert_eq!(
        edit_fields(&edited),
        json!({"changed": true, "attachments": ["A6"]})
    );
    assert_eq!(undo_label(&doc), "Edit Reply to C1");
    let replaced = comment(&doc, "C1");
    let reply = &replaced["replies"][0];
    assert_eq!(reply["text"], "like this one");
    assert_eq!(attachment_ids(&reply["attachments"]), ["A3", "A6"]);
    assert_eq!(
        reply["attachments"][0],
        before["replies"][0]["attachments"][1]
    );
    assert_eq!(attachment_bytes(&doc, "C1", "A3"), png(5, 5, 3));
    assert_eq!(reply["author"], before["replies"][0]["author"]);
    assert_eq!(reply["created"], before["replies"][0]["created"]);
    assert_eq!(doc.recompute_count(), recomputes);
    // One undo takes the whole replacement back, one redo brings it.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = comment(&doc, "C1");
    assert_eq!(undone["replies"][0]["text"], "like these");
    assert_eq!(
        attachment_ids(&undone["replies"][0]["attachments"]),
        ["A2", "A3"]
    );
    assert_eq!(attachment_bytes(&doc, "C1", "A2"), png(4, 4, 2));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(comment(&doc, "C1"), replaced);

    // An id removed is never given again.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C3",
               "attachments": [attachment(&png(9, 9, 7), "one.png"), attachment(&png(9, 9, 8), "two.png")]}),
    );
    assert_eq!(edited["attachments"], json!(["A7", "A8"]));
}

/// Done when: refused edits (an image of another kind, over the limit or
/// no base64, an image the entry does not have or removed twice, a reply
/// or a comment that is not there, an empty text, nothing to change)
/// leave the comment, the undo step and the next image id as they were.
#[test]
fn a_refused_edit_leaves_the_entry_as_it_was() {
    let mut doc = design();
    let before = comments(&doc);
    let label = undo_label(&doc);
    let mut large = png(4000, 3000, 0);
    large.resize(mitcad_model::MAX_COMMENT_IMAGE + 1, 0);
    let good = attachment(&png(2, 2, 0), "good.png");
    let cases = [
        (
            json!({"id": "C1", "text": "new", "attachments": [good.clone(), attachment(&bmp(), "plan.bmp")]}),
            "image 2: only PNG and JPEG images can be attached, and this one is BMP",
        ),
        (
            json!({"id": "C1", "reply": 1, "remove_attachments": ["A2"], "attachments": [attachment(&large, "large.png")]}),
            "the image is 4.0 MB, more than the 4 MB a comment's image may be",
        ),
        (
            json!({"id": "C1", "attachments": [{"data": "@@not base64@@"}]}),
            "the image's data is no base64",
        ),
        (
            json!({"id": "C1", "text": "new", "remove_attachments": ["A2"]}),
            "C1 has no image A2",
        ),
        (
            json!({"id": "C1", "reply": 1, "remove_attachments": ["A1"]}),
            "reply 1 of C1 has no image A1",
        ),
        (
            json!({"id": "C1", "reply": 1, "remove_attachments": ["A2", "A2"]}),
            "image A2 is removed more than once",
        ),
        (
            json!({"id": "C1", "remove_attachments": ["F2"]}),
            "F2 is no image id",
        ),
        (
            json!({"id": "C1", "reply": 3, "text": "new"}),
            "C1 has no reply 3",
        ),
        (
            json!({"id": "C1", "reply": 0, "text": "new"}),
            "C1 has no reply 0",
        ),
        (
            json!({"id": "C9", "text": "new", "attachments": [good.clone()]}),
            "there is no comment C9",
        ),
        (
            json!({"id": "C1", "reply": 2, "text": "   "}),
            "a reply needs a text",
        ),
        (json!({"id": "C1", "text": ""}), "a comment needs a text"),
        (
            json!({"id": "C1"}),
            "an edit gives a new text, images to attach or images to remove",
        ),
    ];
    for (fields, expected) in cases {
        let mut edit = fields.clone();
        edit["cmd"] = json!("edit_comment");
        let error = refused(&mut doc, edit);
        assert!(error.contains(expected), "{fields}: {error}");
        assert_eq!(comments(&doc), before, "{fields}");
        assert_eq!(undo_label(&doc), label, "{fields}");
    }
    // No image id was used by the refused edits.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "attachments": [good]}),
    );
    assert_eq!(edited["attachments"], json!(["A4"]));
}

/// Done when: an edited design saved and read again keeps the edited texts,
/// the kept images with their ids and the new ones; the next image takes
/// the id after the largest ever given, also one removed.
#[test]
fn edits_are_saved_and_read_back_with_their_image_ids() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "reply": 1, "text": "like this one",
               "remove_attachments": ["A2"],
               "attachments": [attachment(&png(8, 8, 6), "better.png")]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "reply": 2,
               "attachments": [attachment(&png(7, 7, 5), "answer.png")]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_comment", "id": "C1", "remove_attachments": ["A1"]}),
    );
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(comments(&loaded)["comments"], comments(&doc)["comments"]);
    let c1 = comment(&loaded, "C1");
    assert!(c1.get("attachments").is_none(), "{c1}");
    assert_eq!(c1["replies"][0]["text"], "like this one");
    assert_eq!(
        attachment_ids(&c1["replies"][0]["attachments"]),
        ["A3", "A4"]
    );
    assert_eq!(attachment_ids(&c1["replies"][1]["attachments"]), ["A5"]);
    assert_eq!(attachment_bytes(&loaded, "C1", "A4"), png(8, 8, 6));
    assert_eq!(attachment_bytes(&loaded, "C1", "A3"), png(5, 5, 3));
    let edited = command(
        &mut loaded,
        json!({"cmd": "edit_comment", "id": "C1",
               "attachments": [attachment(&png(1, 1, 0), "next.png")]}),
    );
    assert_eq!(edited["attachments"], json!(["A6"]));
}

/// The names the live server permits, as the bridge gives them.
fn live_vocabulary() -> Vocabulary {
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    Vocabulary {
        queries: owned(&classes::external_queries()),
        commands: owned(&classes::external_commands()),
        features: owned(<mitcad_model::features::FeatureDef>::TYPE_NAMES),
    }
}

fn request(id: Value, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn response(prepared: PreparedMessage) -> Option<Value> {
    match prepared {
        PreparedMessage::Response(response) => response,
        PreparedMessage::Tool { name, .. } => panic!("expected a response, not the tool {name}"),
    }
}

/// Done when: an agent's edit through the live server's `model_command`
/// reaches the model as given (an edit names no author: the entry keeps
/// its own), the `comments` answer after it has a new revision, and a
/// subscriber of `mitcad://comments` hears of it; an edit that changes
/// nothing sends nothing.
#[test]
fn a_live_subscriber_hears_of_an_agent_s_edit() {
    let mut doc = design();
    let mut session = LiveSession::with_vocabulary(live_vocabulary());
    let initialize = request(
        json!(1),
        "initialize",
        json!({"protocolVersion": PROTOCOL_VERSION, "capabilities": {},
               "clientInfo": {"name": "claude-code", "version": "1"}}),
    );
    assert!(
        response(session.prepare(initialize).unwrap())
            .unwrap()
            .get("result")
            .is_some()
    );
    assert!(
        response(
            session
                .prepare(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                .unwrap()
        )
        .is_none()
    );
    response(
        session
            .prepare(request(
                json!(2),
                "resources/subscribe",
                json!({"uri": COMMENTS_URI}),
            ))
            .unwrap(),
    )
    .unwrap();
    let updated = json!({
        "jsonrpc": "2.0",
        "method": "notifications/resources/updated",
        "params": {"uri": COMMENTS_URI}
    });
    // The comments as the application gives them: of the connection's
    // design (mitcad#5776).
    let of_design = |mut answer: Value| {
        answer["document"] = json!("live-1");
        answer
    };
    assert_eq!(
        session.set_comments(of_design(comments(&doc))),
        Some(updated.clone())
    );
    let r0 = revision(&doc);

    // The agent's edit, run by the application as the bridge gives it.
    let edit = json!({"cmd": "edit_comment", "id": "C1", "reply": 1,
                      "text": "like this one", "remove_attachments": ["A2"],
                      "attachments": [attachment(&png(8, 8, 6), "better.png")]});
    let run = |session: &mut LiveSession, doc: &mut Document<MockKernel>| {
        let prepared = session
            .prepare(request(
                json!(3),
                "tools/call",
                json!({"name": "model_command",
                       "arguments": {"document": "live-1", "command": edit.clone()}}),
            ))
            .unwrap();
        let PreparedMessage::Tool { name, arguments } = prepared else {
            panic!("model_command was not passed on");
        };
        assert_eq!(name, "model_command");
        assert!(arguments["command"].get("author").is_none(), "{arguments}");
        let result = command(doc, arguments["command"].clone());
        session.finish(result.clone(), false).unwrap();
        result
    };
    let result = run(&mut session, &mut doc);
    assert_eq!(
        edit_fields(&result),
        json!({"changed": true, "attachments": ["A4"]})
    );
    let answer = of_design(comments(&doc));
    assert!(answer["revision"].as_u64().unwrap() > r0);
    assert_eq!(session.set_comments(answer.clone()), Some(updated.clone()));
    let read_comments = |session: &mut LiveSession| -> Value {
        let read = response(
            session
                .prepare(request(
                    json!(4),
                    "resources/read",
                    json!({"uri": COMMENTS_URI}),
                ))
                .unwrap(),
        )
        .unwrap();
        serde_json::from_str(read["result"]["contents"][0]["text"].as_str().unwrap()).unwrap()
    };
    // The agent's edit keeps the reply's author, the user: that never
    // makes it approved (mitcad#5776). Withheld until the user reviews it.
    let text = read_comments(&mut session);
    let reply = &text["comments"][0]["replies"][0];
    assert_eq!(reply["content"], "pending", "{text}");
    assert!(reply.get("text").is_none() && reply.get("author").is_none());
    // The user approves the reply as it is now in the review.
    let source = "design:/work/edited.mitcad";
    let approved: Vec<Value> = mitcad_mcp::agent_content::comment_items(&answer)
        .into_iter()
        .map(|item| json!({"source": source, "item": item.item, "sha256": item.digest}))
        .collect();
    assert_eq!(
        session
            .set_disclosure(&json!({"current": "live-1", "documents": [{
                "document": "live-1", "design_source": source, "approved": approved
            }]}))
            .unwrap(),
        vec![updated.clone()]
    );
    let text = read_comments(&mut session);
    let reply = &text["comments"][0]["replies"][0];
    assert_eq!(reply["text"], "like this one");
    assert_eq!(reply["author"], "user");
    assert_eq!(attachment_ids(&reply["attachments"]), ["A3", "A4"]);

    // The same text again and nothing else: no change, no notification.
    let r1 = revision(&doc);
    let same = json!({"cmd": "edit_comment", "id": "C1", "reply": 1, "text": "like this one"});
    assert_eq!(
        edit_fields(&command(&mut doc, same)),
        json!({"changed": false})
    );
    assert_eq!(revision(&doc), r1);
    assert_eq!(session.set_comments(of_design(comments(&doc))), None);
}
