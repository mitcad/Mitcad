// SPDX-License-Identifier: MIT
//! The Notebook (mitcad#8137) on the mock kernel: pages with to-dos, links
//! and pins saved and read back; a to-do's line and its record agreeing after
//! edits, undo and redo from either side; designs from before the Notebook;
//! links through renames, equal names and deletions.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn page(doc: &Doc, id: &str) -> Value {
    query(doc, json!({"query": "notebook_page", "id": id}))
}

fn pages(doc: &Doc) -> Vec<Value> {
    query(doc, json!({"query": "notebook"}))["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| page(doc, p["id"].as_str().unwrap()))
        .collect()
}

fn comments(doc: &Doc) -> Vec<Value> {
    query(doc, json!({"query": "comments"}))["comments"]
        .as_array()
        .unwrap()
        .clone()
}

fn load(json: &str) -> Doc {
    let mut doc = Document::from_json(json, MockKernel::default()).unwrap();
    doc.kernel().measures_selections.set(true);
    doc.recompute();
    doc
}

/// Sketch1 (F1), Extrude1 (F2) with Body1 (F2.b0), 20 x 20 x 20, and the
/// parameter `width`.
fn block() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "20 mm"}, "operation": "new_body"}},
            {"cmd": "add_parameter", "name": "width", "value": "20 mm"},
        ]),
    );
    doc
}

fn top() -> Value {
    json!({"body": "F2.b0", "face": format!("F2:end({R})")})
}

/// Every record has one line, with its text and its state, and every line of
/// a to-do its record.
fn agree(doc: &Doc) {
    let mut lines: Vec<(String, String, String)> = pages(doc)
        .iter()
        .flat_map(|p| p["todos"].as_array().unwrap().clone())
        .map(|t| {
            let field = |name: &str| t[name].as_str().unwrap_or_default().to_owned();
            (field("id"), field("status"), field("text"))
        })
        .collect();
    let mut records: Vec<(String, String, String)> = comments(doc)
        .iter()
        .map(|c| {
            let field = |name: &str| c[name].as_str().unwrap().to_owned();
            (field("id"), field("status"), field("text"))
        })
        .collect();
    lines.sort();
    records.sort();
    assert_eq!(lines, records);
}

#[test]
fn a_page_is_saved_and_read_back() {
    let mut doc = block();
    let text = "---\nweight: 7\n---\n# Load test\nBent [[Extrude1]], ![[width]] wide.\n\n\
                - [ ] one\n- [?] two\n- [x] three";
    let made = command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Test results", "folder": "Tests/Loads", "text": text}),
    );
    // (Every command's answer also says what it recomputed.)
    assert_eq!(
        (&made["id"], &made["name"]),
        (&json!("N1"), &json!("Test results"))
    );
    command(
        &mut doc,
        json!({"cmd": "pin_page", "id": "N1", "target": {"item": {"feature": "F2"}}, "shows": "title"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_named_place", "name": "Seat", "target": top()}),
    );
    let read = page(&doc, "N1");
    let states: Vec<&str> = read["todos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["status"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["open", "addressed", "resolved"]);
    assert_eq!(
        read["links"][0]["target"],
        json!({"item": {"feature": "F2"}})
    );
    assert_eq!(read["links"][1]["value"], "20 mm", "{read}");
    assert_eq!(read["pin"]["places"][0], json!([10.0, 10.0, 10.0]));
    agree(&doc);

    let saved = doc.to_json();
    let loaded = load(&saved);
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(page(&loaded, "N1"), read);
    assert_eq!(
        query(&loaded, json!({"query": "notebook"})),
        query(&doc, json!({"query": "notebook"}))
    );
    // A value in the text is the one of now.
    let mut loaded = loaded;
    command(
        &mut loaded,
        json!({"cmd": "set_parameter", "name": "width", "expression": "25 mm"}),
    );
    assert_eq!(page(&loaded, "N1")["links"][1]["value"], "25 mm");
}

#[test]
fn a_line_and_its_record_agree_from_either_side() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Plan", "text": "- [ ] one\n- [ ] two\n- [ ] three"}),
    );
    // C1, C2 and C3 on the page, C4 on the To-dos page.
    let steps = [
        json!({"cmd": "add_comment", "text": "four\n- with a list", "target": top()}),
        json!({"cmd": "address_comment", "id": "C1", "resolution": "Done so", "author": "agent"}),
        json!({"cmd": "edit_comment", "id": "C2", "text": "two again"}),
        json!({"cmd": "resolve_comment", "id": "C2"}),
        json!({"cmd": "edit_page", "id": "N1", "find": "three", "replace": "3"}),
        json!({"cmd": "edit_page", "id": "N1", "find": "- [?] one", "replace": "- [x] one"}),
        json!({"cmd": "edit_page", "id": "N1", "append": "- [ ] five"}),
        json!({"cmd": "delete_comment", "id": "C3"}),
        json!({"cmd": "reopen_comment", "id": "C1", "text": "not yet"}),
    ];
    for step in &steps {
        let before = doc.to_json();
        command(&mut doc, step.clone());
        agree(&doc);
        let after = doc.to_json();
        command(&mut doc, json!({"cmd": "undo"}));
        agree(&doc);
        assert_eq!(doc.to_json(), before, "{step}");
        command(&mut doc, json!({"cmd": "redo"}));
        agree(&doc);
        assert_eq!(doc.to_json(), after, "{step}");
    }

    // An assistant that leaves a to-do out moves it, and its [x] is to check.
    let left = "- [x] two again ^C2\n- [x] five ^C5";
    command(
        &mut doc,
        json!({"cmd": "edit_page", "id": "N1", "text": left, "author": "agent"}),
    );
    agree(&doc);
    let one = comments(&doc)
        .into_iter()
        .find(|c| c["id"] == "C1")
        .unwrap();
    assert_eq!(one["replies"][0]["text"], "not yet");
    assert_eq!(page(&doc, "N2")["todos"][1]["id"], "C1");
    let texts = page(&doc, "N1")["text"].clone();
    assert_eq!(texts, "- [x] two again ^C2\n- [?] five ^C5");

    // The user's deleted line deletes it, in one step.
    let before = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "edit_page", "id": "N1", "text": "- [x] two again ^C2"}),
    );
    agree(&doc);
    assert!(comments(&doc).iter().all(|c| c["id"] != "C5"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);

    // Plain checkboxes where the page says so.
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "List", "text": "---\ntodos: off\n---\n- [ ] milk"}),
    );
    agree(&doc);
    assert_eq!(comments(&doc).len(), 4);
}

/// What a design from before the Notebook keeps: comments on every kind of
/// target, replies, images and an orphan.
#[test]
fn a_design_with_comments_opens_with_each_on_the_todos_page() {
    let mut doc = block();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    for target in [
        top(),
        json!({"feature": "F2"}),
        json!({"body": "F2.b0"}),
        json!({"sketch": "F1", "curve": "c1"}),
        json!({"parameter": "width"}),
        json!({"at": [1, 2, 3]}),
        json!({"design": true}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_comment", "text": format!("on {target}"), "target": target,
                   "attachments": [{"data": png, "name": "a.png"}]}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "reply_comment", "id": "C2", "text": "why?", "author": "agent"}),
    );
    command(
        &mut doc,
        json!({"cmd": "address_comment", "id": "C3", "resolution": "so", "author": "agent"}),
    );
    // The face goes: C1 is an orphan.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": [format!("F2:end({R})")], "inside": 2}}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    // Nothing but the comments is written: such a file is an older one's.
    assert!(file.get("notebook").is_none(), "{}", file["notebook"]);
    let loaded = load(&saved);
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(comments(&loaded), comments(&doc));
    assert_eq!(comments(&loaded)[0]["orphaned"], true);
    agree(&loaded);
    let all = pages(&loaded);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["name"], "To-dos");
    assert_eq!(all[0]["todos"].as_array().unwrap().len(), 7);

    // With pages, the comments stay whole for a version that leaves the new
    // field out.
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Plan", "text": "- [?] by hand"}),
    );
    let mut older: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(older.as_object_mut().unwrap().remove("notebook").is_some());
    let older = load(&older.to_string());
    assert_eq!(comments(&older), comments(&doc));
    agree(&older);
}

#[test]
fn links_follow_renames_and_are_never_guessed() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Notes",
               "text": "See [[Extrude1]] and [[Extrude1|this]].\n- [ ] Thicken [[Extrude1]]"}),
    );
    let state = |doc: &Doc, i: usize| page(doc, "N1")["links"][i]["state"].clone();
    let before = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F2", "name": "Rib"}),
    );
    assert_eq!(
        page(&doc, "N1")["text"],
        "See [[Rib]] and [[Rib|this]].\n- [ ] Thicken [[Rib]] ^C1"
    );
    agree(&doc);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    command(&mut doc, json!({"cmd": "redo"}));

    // Two features of one name: the link is marked and offers both.
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F1", "name": "Rib"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_page", "id": "N1", "append": "\nand [[Rib#]]"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Two", "text": "[[Rib]]"}),
    );
    let two = page(&doc, "N2")["links"][0].clone();
    assert_eq!(two["state"], "several", "{two}");
    assert_eq!(two["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(state(&doc, 0), "found");
    assert_eq!(state(&doc, 3), "missing");
    // The choice is kept beside the text.
    command(
        &mut doc,
        json!({"cmd": "edit_page", "id": "N2", "text": "[[Rib]]",
               "links": [{"name": "Rib", "target": {"item": {"feature": "F1"}}}]}),
    );
    assert_eq!(
        page(&doc, "N2")["links"][0]["target"],
        json!({"item": {"feature": "F1"}})
    );

    // Its item deleted, the link is broken, also with a new item of the name.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    assert_eq!(state(&doc, 0), "broken");
    command(
        &mut doc,
        json!({"cmd": "add_feature", "name": "Rib", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": "20 mm"}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_page", "id": "N1", "append": "more"}),
    );
    assert_eq!(state(&doc, 0), "broken");
    for _ in 0..3 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(state(&doc, 0), "found");
}

/// What each link of a page is about: its feature, or its state without one.
fn about(doc: &Doc, id: &str) -> Vec<String> {
    page(doc, id)["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            let feature = &l["target"]["item"]["feature"];
            feature.as_str().or(l["state"].as_str()).unwrap().to_owned()
        })
        .collect()
}

fn feature(uid: &str) -> Value {
    json!({"item": {"feature": uid}})
}

/// Features may share a name: a link is known again by its place, a target
/// given for it wins, and what cannot be told is left open.
#[test]
fn links_of_one_name_keep_their_own_items() {
    let mut doc = block();
    for uid in ["F1", "F2"] {
        command(
            &mut doc,
            json!({"cmd": "rename_feature", "uid": uid, "name": "Rib"}),
        );
    }
    let given = |uids: &[&str]| -> Vec<Value> {
        uids.iter()
            .map(|uid| json!({"name": "Rib", "target": feature(uid)}))
            .collect()
    };
    let text = "first [[Rib]]\nsecond [[Rib]]\n- [ ] third [[Rib]]\n- [ ] fourth [[Rib]]";
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Notes", "text": text, "links": given(&["F1", "F2", "F1", "F2"])}),
    );
    let text = page(&doc, "N1")["text"].as_str().unwrap().to_owned();
    let before = ["F1", "F2", "F1", "F2"];
    assert_eq!(about(&doc, "N1"), before);

    let edit = |text: &str, links: Value| json!({"cmd": "edit_page", "id": "N1", "text": text, "links": links});
    let without_first = text.split_once('\n').unwrap().1;
    let cases = [
        // A line is deleted, by an edit and by its comment.
        (edit(without_first, json!([])), vec!["F2", "F1", "F2"]),
        (
            json!({"cmd": "delete_comment", "id": "C1"}),
            vec!["F1", "F2", "F2"],
        ),
        // A link is added above, its item chosen.
        (
            edit(&format!("new [[Rib]]\n{text}"), json!(given(&["F2"]))),
            vec!["F2", "F1", "F2", "F1", "F2"],
        ),
        // The text stays and a link gets another item.
        (
            edit(
                &text,
                json!([{"name": "Rib", "target": feature("F2"), "line": 0, "column": 8}]),
            ),
            vec!["F2", "F2", "F1", "F2"],
        ),
        // A line moved, and words around a link changed.
        (
            edit(&format!("{without_first}\nfirst [[Rib]]"), json!([])),
            vec!["F2", "F1", "F2", "F1"],
        ),
        (
            json!({"cmd": "edit_page", "id": "N1", "find": "second [[Rib]]", "replace": "the second is [[Rib]]"}),
            vec!["F1", "F2", "F1", "F2"],
        ),
        // Written with nothing that says which it was.
        (
            json!({"cmd": "edit_page", "id": "N1", "find": "first [[Rib]]\nsecond [[Rib]]", "replace": "[[Rib]]"}),
            vec!["several", "F1", "F2"],
        ),
    ];
    for (step, after) in cases {
        command(&mut doc, step.clone());
        assert_eq!(about(&doc, "N1"), after, "{step}");
        agree(&doc);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(about(&doc, "N1"), before, "{step}");
    }
    // One target for four links that all have one: which is not said.
    let unsaid = json!({"cmd": "edit_page", "id": "N1", "append": "more", "links": given(&["F2"])});
    assert!(doc.command(&unsaid.to_string()).is_err());

    // A second link beside the one there was: one target does not say which
    // of the two it is for, its line does.
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "One", "text": "[[Rib]]", "links": given(&["F1"])}),
    );
    let mut twice = json!({"cmd": "edit_page", "id": "N2", "text": "[[Rib]]\n[[Rib]]", "links": given(&["F2"])});
    assert!(doc.command(&twice.to_string()).is_err());
    assert_eq!(about(&doc, "N2"), ["F1"]);
    twice["links"][0]["line"] = json!(1);
    command(&mut doc, twice);
    assert_eq!(about(&doc, "N2"), ["F1", "F2"]);

    // As the page's panel shows it before it is saved.
    let draft = json!({"query": "notebook_page", "id": "N1", "editor": true,
                       "text": "[[Rib]]\nfirst [[Rib]]",
                       "links": [{"name": "Rib", "target": feature("F2"), "line": 0, "column": 2}]});
    let shown = query(&doc, draft)["editor"]["links"].clone();
    assert_eq!(shown[0]["target"], feature("F2"));
    assert_eq!(shown[1]["target"], feature("F1"));
}

/// A link in a comment is one of its line on the page, also when the line
/// goes to another page.
#[test]
fn a_link_in_a_comment_follows_its_item() {
    let mut doc = block();
    let before = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "add_comment", "text": "Thicken [[Extrude1]]", "target": {"design": true}}),
    );
    assert_eq!(about(&doc, "N1"), ["F2"]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    command(&mut doc, json!({"cmd": "redo"}));
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F2", "name": "Web"}),
    );
    assert_eq!(page(&doc, "N1")["text"], "- [ ] Thicken [[Web]] ^C1");
    agree(&doc);

    // An assistant leaves out a to-do about the other feature of the name.
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F1", "name": "Web"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Plan", "text": "- [ ] Round [[Web]]",
               "links": [{"name": "Web", "target": feature("F1")}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_page", "id": "N2", "text": "nothing", "author": "agent"}),
    );
    assert_eq!(about(&doc, "N1"), ["F2", "F1"]);
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F1", "name": "Base"}),
    );
    assert_eq!(
        page(&doc, "N1")["text"],
        "- [ ] Thicken [[Web]] ^C1\n- [ ] Round [[Base]] ^C2"
    );
    agree(&doc);

    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    assert_eq!(about(&doc, "N1"), ["broken", "F1"]);
}

/// A link may be written before its page is there: the page's coming, or its
/// new name, ties it, and it follows the page from then on.
#[test]
fn a_link_written_before_its_page_is_tied_when_the_page_comes() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Plan", "text": "[[List]], [[Later]] and [[Rib#]]"}),
    );
    let link = |doc: &Doc, i: usize| page(doc, "N1")["links"][i].clone();
    assert_eq!(link(&doc, 0)["state"], "missing");
    command(&mut doc, json!({"cmd": "add_page", "name": "List"}));
    assert_eq!(link(&doc, 0)["target"], json!({"page": 2}));
    assert_eq!(link(&doc, 1)["state"], "missing");
    command(
        &mut doc,
        json!({"cmd": "rename_page", "id": "N2", "name": "Later"}),
    );
    // Both are about the page now: the one that followed its new name, and
    // the one that waited for it.
    assert_eq!(
        page(&doc, "N1")["text"],
        "[[Later]], [[Later]] and [[Rib#]]"
    );
    assert_eq!(link(&doc, 0)["target"], json!({"page": 2}));
    assert_eq!(link(&doc, 1)["target"], json!({"page": 2}));
    assert_eq!(link(&doc, 2)["state"], "missing");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(link(&doc, 1)["state"], "missing");
}

/// A deleted component takes its pages with it; what was said about its
/// geometry stays, where it can be read.
#[test]
fn a_deleted_component_takes_its_pages_and_leaves_its_comments() {
    let mut doc = block();
    let arm = command(&mut doc, json!({"cmd": "create_component", "name": "Arm"}));
    let made = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [45, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_page", "component": arm["component"], "name": "Notes",
               "folder": "Tests", "text": "- [ ] on its page"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_comment", "text": "about its box", "target": {"feature": made["uid"]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Plan", "text": "- [ ] of the design"}),
    );
    let there: Vec<Value> = pages(&doc).iter().map(|p| p["component"].clone()).collect();
    assert_eq!(
        there,
        [
            arm["component"].clone(),
            arm["component"].clone(),
            json!("C0")
        ]
    );
    agree(&doc);

    let before = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": arm["occurrence"]}),
    );
    agree(&doc);
    let notebook = query(&doc, json!({"query": "notebook"}));
    assert_eq!(notebook["folders"], json!([]), "{notebook}");
    let left = pages(&doc);
    assert!(left.iter().all(|p| p["component"] == "C0"), "{left:?}");
    let texts: Vec<Value> = comments(&doc).iter().map(|c| c["text"].clone()).collect();
    assert_eq!(texts, ["about its box", "of the design"]);
    command(&mut doc, json!({"cmd": "undo"}));
    agree(&doc);
    assert_eq!(doc.to_json(), before);
}

/// A to-do about a whole component says which, by its name, and has its pin
/// on every copy of it; pinned to something else it is about that alone.
#[test]
fn a_todo_about_a_component_is_on_each_of_its_copies() {
    let mut doc = block();
    let arm = command(&mut doc, json!({"cmd": "create_component", "name": "Arm"}));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [45, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "add_component_todo", "component": arm["component"], "text": "in one piece"}),
    );
    assert_eq!(made["id"], "C1", "{made}");
    let shown = comments(&doc).remove(0);
    assert_eq!(
        (&shown["component"], &shown["label"], &shown["orphaned"]),
        (&arm["component"], &json!("Arm"), &json!(false)),
        "{shown}"
    );
    let first = shown["place"].clone();
    assert!(first.is_array(), "{shown}");
    assert_eq!(shown["places"], Value::Null, "{shown}");

    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": arm["occurrence"],
               "transform": {"translation": [0, 40, 0]}}),
    );
    let shown = comments(&doc).remove(0);
    assert_eq!(shown["place"], first, "{shown}");
    assert_eq!(shown["places"].as_array().unwrap().len(), 2, "{shown}");
    assert_eq!(shown["places"][0], first, "{shown}");
    assert_ne!(shown["places"][1], first, "{shown}");

    command(
        &mut doc,
        json!({"cmd": "retarget_comment", "id": "C1", "target": {"feature": "F2"}}),
    );
    let shown = comments(&doc).remove(0);
    assert_eq!(
        (&shown["component"], &shown["label"]),
        (&Value::Null, &json!("Extrude1")),
        "{shown}"
    );
    agree(&doc);
}

/// A folder of its own under the system's temporary one, taken away after.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("mitcad-notebook-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_folder_of_markdown_gives_the_same_pages_and_nothing_from_outside() {
    let mut doc = block();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Why 3/4?", "folder": "Tests",
               "text": "[[Extrude1]] ![[photo.png]] see [[List]]\n- [ ] one\n- [?] two\n  lines\n- [x] three",
               "files": [{"name": "photo.png", "data": png}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "List", "text": "---\ntodos: off\n---\n- [?] plain"}),
    );
    command(
        &mut doc,
        json!({"cmd": "reply_comment", "id": "C2", "text": "why?\nso", "author": "agent"}),
    );
    let folder = Folder::new("round");
    let path = folder.0.join("out");
    command(
        &mut doc,
        json!({"cmd": "export_notebook", "path": path.to_str().unwrap()}),
    );
    let file = std::fs::read_to_string(path.join("Tests/Why 3_4_.md")).unwrap();
    assert!(!file.contains("^C"), "{file}");
    assert!(
        file.contains("- [ ] two *(To check)*\n  lines\n  > **agent:** why?\n  > so"),
        "{file}"
    );

    let mut other = block();
    let read = command(
        &mut other,
        json!({"cmd": "import_notebook", "path": path.to_str().unwrap()}),
    );
    assert_eq!(read["left_out"], json!([]), "{read}");
    let told = |doc: &Doc| -> Vec<Value> {
        pages(doc)
            .iter()
            .map(|p| json!([p["name"], p["folder"], p["text"], p["links"]]))
            .collect()
    };
    assert_eq!(told(&other), told(&doc));
    assert_eq!(comments(&other)[1]["replies"][0]["text"], "why?\nso");
    agree(&other);
    command(&mut other, json!({"cmd": "undo"}));
    assert!(pages(&other).is_empty());

    // Another program's folder, with addresses that lead out of it.
    let foreign = Folder::new("foreign");
    foreign.write("secret.md", "not for the import");
    foreign.write(
        "notes/a.md",
        "[b](sub/b%20c.md) ![x](../secret.md) ![w](https://example.com/p.png) <b>h</b>",
    );
    foreign.write(
        "notes/sub/b c.md",
        "up [s](../../secret.md) and [e](/etc/hosts)",
    );
    let read = command(
        &mut other,
        json!({"cmd": "import_notebook", "path": foreign.0.join("notes").to_str().unwrap()}),
    );
    let out: Vec<&str> = read["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["why"].as_str().unwrap())
        .collect();
    assert_eq!(out, ["it leads out of the folder"; 3], "{read}");
    let all = pages(&other);
    assert_eq!(all.len(), 2);
    assert_eq!(
        all[0]["text"],
        "[[b c|b]] ![x](../secret.md) ![w](https://example.com/p.png) <b>h</b>"
    );
    assert_eq!(all[0]["links"][0]["state"], "found");
    assert_eq!(all[1]["folder"], "sub");
}
