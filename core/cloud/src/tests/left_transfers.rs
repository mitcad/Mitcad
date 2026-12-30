// SPDX-License-Identifier: MIT
//! A transfer that a closed window left to end by itself (mitcad#6484): the
//! design opened again saves while the upload before still waits for its
//! answer, MitCad ends before the answer comes, an update stops half-way,
//! the design is saved again while a choice about its held save is carried
//! out (mitcad#6838), its file is written while an update or a choice is
//! about to replace it (mitcad#6889) or just after one did (mitcad#6895),
//! also where the file was missing before (mitcad#7035).
//! The working copy is whole after each.

use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{ben, cmd, edit, file_id, ok, open_gearbox, sign_in, versions_of};
use crate::fake::{FakeService, seeded};
use crate::workcopy::{WorkingCopy, after_next_look, sha256_hex};

const DESIGN: &str = "housing.mitcad";

fn save(root: &Path) -> Value {
    ok(json!({"cmd": "save", "root": root.to_string_lossy(), "paths": [DESIGN]}))
}

fn upload(root: &Path) -> Value {
    ok(json!({"cmd": "upload", "root": root.to_string_lossy()}))
}

/// Starts the upload of the design's waiting save on a thread of its own
/// and returns once the service has stored the version, its answer held.
fn upload_held(fake: &FakeService, root: &Path) -> JoinHandle<Value> {
    let before = versions_of(fake, DESIGN);
    fake.world().hold_uploads = true;
    let command = json!({"cmd": "upload", "root": root.to_string_lossy()});
    let running = std::thread::spawn(move || cmd(command));
    let since = Instant::now();
    while versions_of(fake, DESIGN) == before {
        if running.is_finished() {
            let answer = running.join().expect("the upload's thread");
            panic!("the upload ended and stored no version: {answer}");
        }
        assert!(
            since.elapsed() < Duration::from_secs(20),
            "no version came; the service's requests: {:?}",
            fake.world().log
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    running
}

fn answer_now(fake: &FakeService, running: JoinHandle<Value>) -> Value {
    fake.world().hold_uploads = false;
    let answer = running.join().expect("the upload's thread");
    assert!(answer["error"].is_null(), "{answer}");
    answer
}

#[test]
fn a_save_made_while_an_upload_waits_for_its_answer_goes_next() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "left-save");
    let first = versions_of(&fake, DESIGN);
    edit(&root, DESIGN, "one");
    save(&root);
    let running = upload_held(&fake, &root);
    edit(&root, DESIGN, "two");
    save(&root);
    let answer = answer_now(&fake, running);
    assert_eq!(answer["uploaded"]["sent"], json!([DESIGN]), "{answer}");
    // The second save waits still, on the version just stored.
    assert_eq!(answer["status"]["waiting_files"], 1, "{answer}");
    assert_eq!(answer["status"]["waiting_saves"], 1, "{answer}");
    let next = upload(&root);
    assert_eq!(next["uploaded"]["sent"], json!([DESIGN]), "{next}");
    assert_eq!(next["status"]["waiting_files"], 0, "{next}");
    assert_eq!(versions_of(&fake, DESIGN), first + 2);
    // The same content saved meanwhile is no further version.
    edit(&root, DESIGN, "three");
    save(&root);
    let running = upload_held(&fake, &root);
    save(&root);
    answer_now(&fake, running);
    let same = upload(&root);
    assert_eq!(same["uploaded"]["sent"], json!([]), "{same}");
    assert_eq!(same["status"]["waiting_files"], 0, "{same}");
    assert_eq!(versions_of(&fake, DESIGN), first + 3);
}

/// The project with Ben's version of the design on the service and the
/// user's own save "mine" held for a choice.
fn lost_race(fake: &FakeService, name: &str) -> super::Scratch {
    let root = open_gearbox(fake, name);
    put_theirs(fake, DESIGN);
    edit(&root, DESIGN, "mine");
    save(&root);
    let held = upload(&root);
    assert_eq!(held["status"]["waiting"][0]["state"], "conflict", "{held}");
    root
}

fn choose(root: &Path, choice: &str) -> Value {
    json!({"cmd": "resolve", "root": root.to_string_lossy(), "path": DESIGN, "choice": choice})
}

/// Starts the command on a thread of its own, runs `meanwhile` while the
/// service's version is on its way, and answers what the command did.
fn run_while(fake: &FakeService, command: Value, meanwhile: impl FnOnce()) -> Value {
    let asked = || {
        let world = fake.world();
        world.log.iter().filter(|l| l.contains("/blobs/")).count()
    };
    let before = asked();
    fake.world().hold_answers = Some("/blobs/".to_owned());
    let shown = command.to_string();
    let running = std::thread::spawn(move || cmd(command));
    let since = Instant::now();
    while asked() == before {
        assert!(
            since.elapsed() < Duration::from_secs(20),
            "{shown}: the service's version was not asked for"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    meanwhile();
    fake.world().hold_answers = None;
    let answer = running.join().expect("the command's thread");
    assert!(answer["error"].is_null(), "{answer}");
    answer
}

/// [`run_while`] with a choice.
fn choose_while(fake: &FakeService, root: &Path, choice: &str, meanwhile: impl FnOnce()) -> Value {
    run_while(fake, choose(root, choice), meanwhile)
}

fn pull(root: &Path) -> Value {
    json!({"cmd": "pull", "root": root.to_string_lossy()})
}

/// Ben's newer version of the file `name` on the service, a change of every
/// version before it: one that changed nothing asks nothing (mitcad#7679).
fn put_theirs(fake: &FakeService, name: &str) {
    let (id, ben) = (file_id(fake, name), ben(fake));
    let number = versions_of(fake, name);
    let theirs = format!("{{\"format\":\"mitcad\",\"version\":3,\"theirs\":{number}}}");
    fake.world().put_version(&id, &ben, theirs.as_bytes(), &[]);
}

/// Writes the design at `full` with the text "later", whole, as the app
/// writes a saved design.
fn write_later(full: &Path) {
    let data = std::fs::read(full).expect("design");
    let mut design: Value = serde_json::from_slice(&data).expect("JSON");
    design["comment_for_test"] = json!("later");
    mitcad_model::file::write_atomically(full, design.to_string().as_bytes()).expect("written");
}

/// The design's file, "later", was written and its save not queued: the
/// save queues it now, and its upload asks for a choice (`state`) and
/// stores nothing.
fn asks_once_queued(root: &Path, state: &str) {
    assert_eq!(text_of(root, DESIGN), "later", "{state}");
    let saved = save(root);
    assert_eq!(saved["queued"], json!([DESIGN]), "{saved}");
    assert_eq!(saved["status"]["waiting"][0]["saves"], 1, "{saved}");
    let asked = upload(root);
    assert_eq!(asked["uploaded"]["sent"], json!([]), "{asked}");
    assert_eq!(asked["status"]["waiting"][0]["state"], state, "{asked}");
    assert_eq!(asked["status"]["needs_choice"], 1, "{asked}");
    assert_eq!(text_of(root, DESIGN), "later", "{state}");
}

fn text_of(root: &Path, path: &str) -> Value {
    let data = std::fs::read(root.join(path)).expect("design");
    let design: Value = serde_json::from_slice(&data).expect("JSON");
    design["comment_for_test"].clone()
}

#[test]
fn a_save_made_while_a_choice_is_carried_out_stays_and_waits() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    for choice in ["take_theirs", "save_copy", "keep_local"] {
        let root = lost_race(&fake, &format!("left-{choice}"));
        let stored = versions_of(&fake, DESIGN);
        let answer = choose_while(&fake, &root, choice, || {
            edit(&root, DESIGN, "later");
            save(&root);
        });
        // The save the choice was about is in its copy, the later one is
        // the design's file and waits for a choice of its own.
        assert_eq!(answer["resolved"]["saved_again"], true, "{answer}");
        let copy = answer["resolved"]["copy"].as_str().expect("copy");
        assert_eq!(text_of(&root, copy), "mine", "{choice}");
        assert_eq!(text_of(&root, DESIGN), "later", "{choice}");
        let waiting = &answer["status"]["waiting"];
        assert_eq!(waiting[0]["path"], DESIGN, "{answer}");
        assert_eq!(waiting[0]["state"], "conflict", "{answer}");
        assert_eq!(waiting[0]["saves"], 2, "{answer}");
        if choice == "save_copy" {
            assert_eq!(waiting[1]["path"], copy, "{answer}");
        } else {
            assert!(waiting[1].is_null(), "{answer}");
        }
        // Kept as the newest, it goes.
        ok(choose(&root, "keep_mine"));
        let sent = upload(&root);
        assert_eq!(sent["uploaded"]["sent"][0], DESIGN, "{sent}");
        assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
        assert_eq!(versions_of(&fake, DESIGN), stored + 1, "{choice}");
    }
}

#[test]
fn a_choice_is_about_the_save_the_user_was_asked_for() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = lost_race(&fake, "left-asked");
    // The design's file is written, its save not queued yet.
    let answer = choose_while(&fake, &root, "take_theirs", || {
        edit(&root, DESIGN, "later");
    });
    assert_eq!(answer["resolved"]["saved_again"], true, "{answer}");
    assert_eq!(text_of(&root, DESIGN), "later");
    let saved = save(&root);
    assert_eq!(saved["status"]["waiting"][0]["saves"], 2, "{saved}");
    // Asked while one save waited, carried out when there are two.
    let mut late = choose(&root, "take_theirs");
    late["saves"] = json!(1);
    let answer = ok(late.clone());
    assert_eq!(answer["resolved"]["saved_again"], true, "{answer}");
    assert_eq!(answer["resolved"]["copy"], Value::Null, "{answer}");
    assert_eq!(answer["status"]["waiting_files"], 1, "{answer}");
    assert_eq!(text_of(&root, DESIGN), "later");
    // Asked about both, it is done; the copy before stays.
    late["saves"] = json!(2);
    let answer = ok(late);
    assert_eq!(answer["resolved"]["saved_again"], false, "{answer}");
    assert_eq!(answer["status"]["waiting_files"], 0, "{answer}");
    let copy = answer["resolved"]["copy"].as_str().expect("copy");
    assert_eq!(text_of(&root, copy), "later");
    assert_eq!(text_of(&root, DESIGN), Value::Null, "Ben's");
    let copies = std::fs::read_dir(root.join(crate::workcopy::COPIES_DIR)).expect("copies");
    assert_eq!(copies.count(), 2);
}

#[test]
fn a_design_written_while_an_update_comes_stays_and_its_upload_asks() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "left-update");
    put_theirs(&fake, DESIGN);
    let stored = versions_of(&fake, DESIGN);
    // The design's file is written, its save not queued yet.
    let answer = run_while(&fake, pull(&root), || write_later(&root.join(DESIGN)));
    assert_eq!(answer["pulled"]["kept"], json!([DESIGN]), "{answer}");
    assert_eq!(answer["pulled"]["updated"], json!([]), "{answer}");
    assert_eq!(answer["status"]["waiting_files"], 0, "{answer}");
    // Nor does the next update take it, begun with the file as it is.
    let again = ok(pull(&root));
    assert_eq!(again["pulled"]["kept"], json!([DESIGN]), "{again}");
    asks_once_queued(&root, "conflict");
    assert_eq!(versions_of(&fake, DESIGN), stored);
    // Ben's version taken by choice, the save is in its copy.
    let taken = ok(choose(&root, "take_theirs"));
    let copy = taken["resolved"]["copy"].as_str().expect("copy");
    assert_eq!(text_of(&root, copy), "later");
    assert_eq!(text_of(&root, DESIGN), Value::Null, "Ben's");
}

#[test]
fn a_design_written_while_it_goes_from_the_service_stays_and_its_upload_asks() {
    for way in ["deleted", "not readable"] {
        let fake = FakeService::start(seeded());
        sign_in(&fake);
        let root = open_gearbox(&fake, "left-gone");
        let id = file_id(&fake, DESIGN);
        {
            let mut world = fake.world();
            if way == "deleted" {
                world.resources.remove(&id);
            } else {
                world.resources.get_mut(&id).expect("file").restricted = true;
            }
        }
        // Another design's newer version comes meanwhile.
        put_theirs(&fake, "shaft.mitcad");
        let answer = run_while(&fake, pull(&root), || write_later(&root.join(DESIGN)));
        assert_eq!(answer["pulled"]["updated"], json!(["shaft.mitcad"]));
        assert_eq!(answer["pulled"]["kept"], json!([DESIGN]), "{way}: {answer}");
        assert_eq!(answer["pulled"]["removed"], json!([]), "{way}: {answer}");
        asks_once_queued(&root, "gone");
        // Kept on this computer only, by choice: in a copy.
        let kept = ok(choose(&root, "keep_local"));
        let copy = kept["resolved"]["copy"].as_str().expect("copy");
        assert_eq!(text_of(&root, copy), "later", "{way}");
        assert!(!root.join(DESIGN).exists(), "{way}");
        assert_eq!(kept["status"]["waiting_files"], 0, "{way}: {kept}");
    }
}

#[test]
fn a_design_nobody_saved_goes_with_its_file_on_the_service() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "left-removed");
    let id = file_id(&fake, DESIGN);
    fake.world().resources.remove(&id);
    let answer = ok(pull(&root));
    assert_eq!(answer["pulled"]["removed"], json!([DESIGN]), "{answer}");
    assert_eq!(answer["pulled"]["kept"], json!([]), "{answer}");
    assert!(!root.join(DESIGN).exists());
}

#[test]
fn a_design_written_between_an_updates_comparison_and_exchange_is_kept() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "between-update");
    put_theirs(&fake, DESIGN);
    after_next_look(write_later);
    let answer = ok(pull(&root));
    assert_eq!(answer["pulled"]["kept"], json!([DESIGN]), "{answer}");
    assert_eq!(answer["pulled"]["updated"], json!([]), "{answer}");
    asks_once_queued(&root, "conflict");
    // The same of a file the update is about to remove.
    let root = open_gearbox(&fake, "between-removal");
    let id = file_id(&fake, DESIGN);
    fake.world().resources.remove(&id);
    after_next_look(write_later);
    let answer = ok(pull(&root));
    assert_eq!(answer["pulled"]["kept"], json!([DESIGN]), "{answer}");
    assert_eq!(answer["pulled"]["removed"], json!([]), "{answer}");
    asks_once_queued(&root, "gone");
}

#[test]
fn a_design_written_between_a_choices_comparison_and_exchange_is_kept() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    for choice in ["take_theirs", "save_copy", "keep_local"] {
        let root = lost_race(&fake, &format!("between-{choice}"));
        after_next_look(write_later);
        let answer = ok(choose(&root, choice));
        assert_eq!(answer["resolved"]["saved_again"], true, "{answer}");
        let copy = answer["resolved"]["copy"].as_str().expect("copy");
        assert_eq!(text_of(&root, copy), "mine", "{choice}");
        assert_eq!(text_of(&root, DESIGN), "later", "{choice}");
        // Its save waits for a choice of its own.
        let saved = save(&root);
        let waiting = &saved["status"]["waiting"][0];
        assert_eq!(waiting["path"], DESIGN, "{saved}");
        assert_eq!(waiting["state"], "conflict", "{saved}");
        assert_eq!(waiting["saves"], 2, "{saved}");
    }
}

/// The SHA-256 of the design's file: what a window that compares it now
/// writes over.
fn content_of(root: &Path) -> String {
    sha256_hex(&std::fs::read(root.join(DESIGN)).expect("design"))
}

/// The save of a window that wrote the design over the content `from`.
fn save_over(root: &Path, from: &str) -> Value {
    json!({"cmd": "save", "root": root.to_string_lossy(), "paths": [DESIGN], "from": from})
}

/// The design written, "later", over a file that is not the content `from`
/// any more: its save waits, and its upload asks (`state`) and stores
/// nothing.
fn asks_when_saved_over(root: &Path, from: &str, state: &str) {
    write_later(&root.join(DESIGN));
    let saved = ok(save_over(root, from));
    assert_eq!(saved["queued"], json!([DESIGN]), "{saved}");
    let asked = upload(root);
    assert_eq!(asked["uploaded"]["sent"], json!([]), "{asked}");
    assert_eq!(asked["status"]["waiting"][0]["state"], state, "{asked}");
    assert_eq!(asked["status"]["needs_choice"], 1, "{asked}");
    assert_eq!(text_of(root, DESIGN), "later", "{state}");
}

#[test]
fn a_save_over_a_version_an_update_just_brought_asks() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "over-update");
    // The window compared the file; the update comes before its write.
    let opened = content_of(&root);
    put_theirs(&fake, DESIGN);
    let answer = ok(pull(&root));
    assert_eq!(answer["pulled"]["updated"], json!([DESIGN]), "{answer}");
    let stored = versions_of(&fake, DESIGN);
    asks_when_saved_over(&root, &opened, "conflict");
    assert_eq!(versions_of(&fake, DESIGN), stored);
    // Saved again while it waits, it asks still.
    let written = content_of(&root);
    edit(&root, DESIGN, "later again");
    let again = ok(save_over(&root, &written));
    assert_eq!(again["status"]["waiting"][0]["state"], "conflict");
    // Kept as the newest by choice, it goes, and the next save asks nothing.
    ok(choose(&root, "keep_mine"));
    let sent = upload(&root);
    assert_eq!(sent["uploaded"]["sent"], json!([DESIGN]), "{sent}");
    let written = content_of(&root);
    edit(&root, DESIGN, "next");
    ok(save_over(&root, &written));
    let sent = upload(&root);
    assert_eq!(sent["uploaded"]["sent"], json!([DESIGN]), "{sent}");
    assert_eq!(versions_of(&fake, DESIGN), stored + 2);
}

#[test]
fn a_save_over_a_newer_version_the_user_agreed_to_overwrite_goes() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "over-agreed");
    put_theirs(&fake, DESIGN);
    ok(pull(&root));
    let stored = versions_of(&fake, DESIGN);
    // The window found the update's version and asked: Overwrite is for it.
    let agreed = content_of(&root);
    write_later(&root.join(DESIGN));
    let saved = ok(save_over(&root, &agreed));
    assert_eq!(saved["queued"], json!([DESIGN]), "{saved}");
    let sent = upload(&root);
    assert_eq!(sent["uploaded"]["sent"], json!([DESIGN]), "{sent}");
    assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
    assert_eq!(sent["status"]["needs_choice"], 0, "{sent}");
    assert_eq!(versions_of(&fake, DESIGN), stored + 1);
}

#[test]
fn a_save_over_a_file_a_choice_or_a_removal_just_took_asks() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    // A choice put Ben's version in the place of the user's own save.
    let root = lost_race(&fake, "over-choice");
    let mine = content_of(&root);
    ok(choose(&root, "take_theirs"));
    let stored = versions_of(&fake, DESIGN);
    asks_when_saved_over(&root, &mine, "conflict");
    assert_eq!(versions_of(&fake, DESIGN), stored);
    // An update removed the file, deleted on the service.
    let root = open_gearbox(&fake, "over-removal");
    let opened = content_of(&root);
    let written = std::fs::read(root.join(DESIGN)).expect("design");
    let id = file_id(&fake, DESIGN);
    fake.world().resources.remove(&id);
    let answer = ok(pull(&root));
    assert_eq!(answer["pulled"]["removed"], json!([DESIGN]), "{answer}");
    std::fs::write(root.join(DESIGN), written).expect("the window's write");
    asks_when_saved_over(&root, &opened, "gone");
}

/// Removes the design's file outside MitCad; what it held, which the window
/// opened or last saved.
fn remove_file(root: &Path) -> Vec<u8> {
    let design = std::fs::read(root.join(DESIGN)).expect("design");
    std::fs::remove_file(root.join(DESIGN)).expect("removed");
    design
}

/// The window found no file; an update puts Ben's version there before its
/// write. The window tells the content it knew: its upload asks.
fn asks_after_an_update_over_no_file(fake: &FakeService, root: &Path) {
    let design = remove_file(root);
    put_theirs(fake, DESIGN);
    let answer = ok(pull(root));
    assert_eq!(answer["pulled"]["updated"], json!([DESIGN]), "{answer}");
    let stored = versions_of(fake, DESIGN);
    std::fs::write(root.join(DESIGN), &design).expect("the window's design");
    asks_when_saved_over(root, &sha256_hex(&design), "conflict");
    assert_eq!(versions_of(fake, DESIGN), stored);
}

#[test]
fn a_save_over_a_missing_file_asks_when_an_update_brought_a_newer_version() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "missing-opened");
    asks_after_an_update_over_no_file(&fake, &root);
}

#[test]
fn a_save_over_a_missing_file_goes_on_the_version_last_saved() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "missing-saved");
    let opened = content_of(&root);
    edit(&root, DESIGN, "one");
    ok(save_over(&root, &opened));
    let sent = upload(&root);
    assert_eq!(sent["uploaded"]["sent"], json!([DESIGN]), "{sent}");
    asks_after_an_update_over_no_file(&fake, &root);
}

#[test]
fn a_save_over_a_missing_file_goes_when_no_newer_version_came() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "missing-alone");
    let design = remove_file(&root);
    let stored = versions_of(&fake, DESIGN);
    // The update finds nothing newer.
    let answer = ok(pull(&root));
    assert_eq!(answer["pulled"]["updated"], json!([]), "{answer}");
    std::fs::write(root.join(DESIGN), &design).expect("the window's design");
    write_later(&root.join(DESIGN));
    let saved = ok(save_over(&root, &sha256_hex(&design)));
    assert_eq!(saved["queued"], json!([DESIGN]), "{saved}");
    let sent = upload(&root);
    assert_eq!(sent["uploaded"]["sent"], json!([DESIGN]), "{sent}");
    assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
    assert_eq!(sent["status"]["needs_choice"], 0, "{sent}");
    assert_eq!(versions_of(&fake, DESIGN), stored + 1);
}

#[test]
fn a_save_over_a_content_no_version_had_goes_on_the_recorded_one() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "over-by-hand");
    // Another program changed the file, nobody the service's.
    edit(&root, DESIGN, "by hand");
    let opened = content_of(&root);
    write_later(&root.join(DESIGN));
    ok(save_over(&root, &opened));
    let sent = upload(&root);
    assert_eq!(sent["uploaded"]["sent"], json!([DESIGN]), "{sent}");
    // One content for several files says nothing.
    let mut two = save_over(&root, &opened);
    two["paths"] = json!([DESIGN, "shaft.mitcad"]);
    assert_eq!(cmd(two)["error"]["class"], "invalid");
}

#[test]
fn an_upload_whose_answer_never_came_asks_nothing() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "left-ended");
    edit(&root, DESIGN, "one");
    save(&root);
    let state = root.join(crate::workcopy::STATE_FILE);
    let running = upload_held(&fake, &root);
    let ended = std::fs::read(&state).expect("the state as MitCad ends");
    answer_now(&fake, running);
    // As the next start finds it: the version is on the service, the state
    // does not know.
    std::fs::write(&state, ended).expect("the state back");
    let stored = versions_of(&fake, DESIGN);
    let again = upload(&root);
    assert_eq!(again["status"]["needs_choice"], 0, "{again}");
    assert_eq!(again["status"]["waiting_files"], 0, "{again}");
    assert_eq!(versions_of(&fake, DESIGN), stored);
    // The next save goes on top of it.
    edit(&root, DESIGN, "two");
    save(&root);
    let next = upload(&root);
    assert_eq!(next["uploaded"]["sent"], json!([DESIGN]), "{next}");
    assert_eq!(versions_of(&fake, DESIGN), stored + 1);
}

#[test]
fn an_update_that_stops_half_way_leaves_a_true_state() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "left-pull");
    let ben = ben(&fake);
    let names = [DESIGN, "shaft.mitcad"];
    for (index, name) in names.iter().enumerate() {
        let id = file_id(&fake, name);
        let content = format!("{{\"format\":\"mitcad\",\"version\":3,\"theirs\":{index}}}");
        fake.world().put_version(&id, &ben, content.as_bytes(), &[]);
    }
    // The one that comes last arrives damaged: the update stops there.
    let last = {
        let world = fake.world();
        let listed: Vec<&str> = world
            .resources
            .values()
            .filter(|r| names.contains(&r.name.as_str()))
            .map(|r| r.name.as_str())
            .collect();
        listed.last().copied().expect("listed").to_owned()
    };
    let damaged = {
        let id = file_id(&fake, &last);
        let mut world = fake.world();
        let sha = world.versions[&id].last().expect("Ben's").content.0.clone();
        let blob = world
            .blobs
            .iter_mut()
            .find(|((_, of), _)| *of == sha)
            .map(|(_, data)| data)
            .expect("its content");
        std::mem::replace(blob, b"damaged".to_vec())
    };
    let stopped = cmd(json!({"cmd": "pull", "root": root.to_string_lossy()}));
    assert!(!stopped["error"].is_null(), "{stopped}");
    // Each file is the version the state says.
    let copy = WorkingCopy::load(&root).expect("the state");
    let mut newer = 0;
    for name in names {
        let data = std::fs::read(root.join(name)).expect("design");
        let entry = &copy.state.files[name];
        assert_eq!(entry.content_sha256, sha256_hex(&data), "{name}");
        newer += usize::from(String::from_utf8_lossy(&data).contains("\"theirs\""));
    }
    assert_eq!(newer, 1, "one came before it stopped");
    // The next update brings the rest.
    {
        let id = file_id(&fake, &last);
        let mut world = fake.world();
        let sha = world.versions[&id].last().expect("Ben's").content.0.clone();
        for ((_, of), data) in &mut world.blobs {
            if *of == sha {
                data.clone_from(&damaged);
            }
        }
    }
    let pulled = ok(json!({"cmd": "pull", "root": root.to_string_lossy()}));
    assert_eq!(pulled["pulled"]["updated"], json!([last]), "{pulled}");
}

#[test]
fn an_upload_names_the_edit_locks_it_took() {
    // A linked design saved from the design that links it is open in no
    // window (mitcad#6898): nobody holds its edit lock, and the app lets the
    // one its upload took go.
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "upload-locks");
    let lock = |name: &str| {
        ok(json!({"cmd": name, "root": root.to_string_lossy(), "path": DESIGN}))["lock_state"]
            ["lock"]
            .clone()
    };
    edit(&root, DESIGN, "saved while nobody held it");
    save(&root);
    let answer = upload(&root);
    assert_eq!(answer["uploaded"]["sent"], json!([DESIGN]), "{answer}");
    assert_eq!(answer["uploaded"]["locks"], json!([DESIGN]), "{answer}");
    assert!(!lock("lock").is_null());
    assert!(lock("lock_release").is_null());

    // One held already is its holder's.
    assert!(!lock("lock_acquire").is_null());
    edit(&root, DESIGN, "saved by the window that holds it");
    save(&root);
    let answer = upload(&root);
    assert_eq!(answer["uploaded"]["sent"], json!([DESIGN]), "{answer}");
    assert!(answer["uploaded"].get("locks").is_none(), "{answer}");
}
