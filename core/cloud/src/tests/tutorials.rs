// SPDX-License-Identifier: MIT
//! Tutorial courses of MitCad Cloud (mitcad#2401) against the fake
//! service: a tutorial link is read strictly and refused links reach
//! nothing; its target names the lesson and the author as the service has
//! them and fetches no package; a course is installed only with an account
//! (the fake's downloads need one), its hash checked, into its own folder of
//! the store; an installed course is unchanged at the same version,
//! updated to a newer one and removed once the service no longer serves it;
//! and a package with a path out of its folder, a link, two paths differing
//! in case or a damaged hash is refused with nothing written in its place.

use std::path::Path;

use mitcad_zip::{Method, Writer};
use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_links};
use crate::tutorial::{CLOUD_DIR, COURSE_MARK, MAX_FILES, unpack};

/// The seeded course's id.
fn course_id(fake: &FakeService) -> String {
    fake.world().tutorials.ids()["Sketch basics"]
        .as_str()
        .expect("seeded course")
        .to_owned()
}

fn tutorial_link(publication: &str, lesson: Option<&str>) -> String {
    match lesson {
        Some(lesson) => {
            format!("mitcad://cloud/tutorial?publication={publication}&lesson={lesson}")
        }
        None => format!("mitcad://cloud/tutorial?publication={publication}"),
    }
}

/// The packages the fake served: the app's first try without a sign-in is
/// refused with `401` and downloads nothing.
fn packages_read(fake: &FakeService) -> usize {
    fake.world().tutorials.downloads
}

#[test]
fn hostile_tutorial_links_reach_nothing() {
    let fake = FakeService::start(seeded_links());
    let id = course_id(&fake);
    let hostile = [
        "mitcad://tutorial?source=http://127.0.0.1:1/course.git&lesson=first-sketch".to_owned(),
        "mitcad://open?repo=http://127.0.0.1:1/course.git".to_owned(),
        format!("mitcad://cloud/tutorial?publication={id}&source=http://127.0.0.1:1/x.git"),
        format!("mitcad://cloud/tutorial?publication={id}&host=127.0.0.1"),
        format!("mitcad://127.0.0.1/tutorial?publication={id}"),
        format!("mitcad://ada:secret@cloud/tutorial?publication={id}"),
        format!("mitcad://cloud/tutorial?publication={id}&publication={id}"),
        format!("mitcad://cloud/tutorial?publication={id}&lesson=../../etc"),
        format!("mitcad://cloud/tutorial?publication={id}&lesson=First-Sketch"),
        "mitcad://cloud/tutorial?publication=t1&lesson=first-sketch".to_owned(),
        format!(
            "mitcad://cloud/tutorial?publication={id}&lesson={}",
            "a".repeat(600)
        ),
    ];
    fake.world().log.clear();
    for link in &hostile {
        let parsed = cmd(json!({"cmd": "link_parse", "link": link}));
        assert_eq!(parsed["error"]["class"], "invalid", "{link}: {parsed}");
        let answer = cmd(json!({"cmd": "link_target", "service": fake.address, "link": link}));
        assert_eq!(answer["error"]["class"], "invalid", "{link}: {answer}");
    }
    assert!(
        fake.world().log.is_empty(),
        "a refused link reached the service: {:?}",
        fake.world().log
    );
    let parsed = ok(json!({"cmd": "link_parse", "link": tutorial_link(&id, Some("first-sketch"))}));
    assert_eq!(
        parsed["link"],
        json!({"form": "cloud/tutorial", "publication": id, "lesson": "first-sketch"})
    );
}

#[test]
fn a_tutorial_links_target_is_the_services_and_fetches_no_package() {
    let fake = FakeService::start(seeded_links());
    let id = course_id(&fake);
    // No sign-in: the course is public.
    let target = |link: String| -> Value {
        ok(json!({"cmd": "link_target", "service": fake.address, "link": link}))["target"].clone()
    };
    let course = target(tutorial_link(&id, None));
    assert_eq!(course["kind"], "tutorial", "{course}");
    // The course's first lesson in its order.
    assert_eq!(course["title"], "Your first sketch");
    assert_eq!(course["lesson"]["id"], "first-sketch");
    assert_eq!(course["lesson"]["named"], false);
    assert_eq!(course["author"], "Cleo Example");
    assert_eq!(course["course"]["title"], "Sketch basics");
    assert_eq!(course["course"]["version"], 1);
    assert_eq!(course["course"]["lessons"], 2);
    assert!(
        course["course"]["sha256"]
            .as_str()
            .is_some_and(|s| s.len() == 64)
    );

    let lesson = target(tutorial_link(&id, Some("extrude-block")));
    assert_eq!(lesson["title"], "Extrude a block", "{lesson}");
    assert_eq!(lesson["lesson"]["named"], true);
    assert_eq!(lesson["lesson"]["min_mitcad"], "0.1.0");

    for (link, class) in [
        (tutorial_link(&id, Some("no-such-lesson")), "not_found"),
        (
            tutorial_link("00000000-0000-4000-8000-0000000fffff", None),
            "not_found",
        ),
    ] {
        let answer = cmd(json!({"cmd": "link_target", "service": fake.address, "link": link}));
        assert_eq!(answer["error"]["class"], class, "{link}: {answer}");
    }
    assert_eq!(packages_read(&fake), 0, "{:?}", fake.world().log);
}

#[test]
fn a_course_is_installed_updated_and_removed_as_the_service_serves_it() {
    let fake = FakeService::start(seeded_links());
    let id = course_id(&fake);
    let store = scratch("tutorial-courses").within("tutorials");
    let install = || {
        cmd(
            json!({"cmd": "tutorial_course_install", "service": fake.address,
                   "publication": id, "folder": store.to_string_lossy()}),
        )
    };
    // The fake's downloads need an account: signed out, nothing written.
    let refused = install();
    assert_eq!(refused["error"]["class"], "signed_out", "{refused}");
    assert_eq!(
        refused["error"]["detail"]["code"], "sign_in_needed",
        "{refused}"
    );
    assert!(!store.join(CLOUD_DIR).join(&id).exists());
    assert_eq!(packages_read(&fake), 0);

    sign_in(&fake);
    let installed = install();
    assert!(installed["error"].is_null(), "{installed}");
    assert_eq!(installed["state"], "installed", "{installed}");
    let folder = store.join(CLOUD_DIR).join(&id);
    assert_eq!(
        installed["course"]["folder"],
        folder.to_string_lossy().to_string()
    );
    let mark: Value =
        serde_json::from_slice(&std::fs::read(folder.join(COURSE_MARK)).expect("mark"))
            .expect("mark's JSON");
    assert_eq!(mark["publication"], id.as_str());
    assert_eq!(mark["service"], fake.address.as_str());
    assert_eq!(mark["version"], 1);
    assert_eq!(mark["author"], "Cleo Example");
    // The page as published: the stand-in's address written into it.
    let page = std::fs::read_to_string(folder.join("tutorials/first-sketch/index.html"))
        .expect("the lesson's page");
    assert!(page.contains(&format!("{}/fake/tutorials-remote.js", fake.address)));
    assert!(folder.join("tutorials/first-sketch/step.js").is_file());
    // Listed with its lessons in the course's order, each with its page.
    let listed = ok(json!({"cmd": "tutorial_courses", "folder": store.to_string_lossy()}));
    let courses = listed["courses"].as_array().expect("courses");
    assert_eq!(courses.len(), 1, "{listed}");
    let lessons = courses[0]["tutorials"].as_array().expect("lessons");
    let ids: Vec<&str> = lessons.iter().filter_map(|l| l["id"].as_str()).collect();
    assert_eq!(ids, ["first-sketch", "extrude-block"]);
    for lesson in lessons {
        assert!(
            Path::new(lesson["start_path"].as_str().expect("start")).is_file(),
            "{lesson}"
        );
    }
    assert_eq!(courses[0]["problems"], json!([]), "{listed}");
    assert_eq!(packages_read(&fake), 1);

    // The same version again: nothing downloaded.
    let again = install();
    assert_eq!(again["state"], "unchanged", "{again}");
    assert_eq!(packages_read(&fake), 1);

    // A newer version: Update installs it.
    control(
        &fake,
        "tutorials-version",
        &json!({"title": "Sketch basics"}),
    );
    let updated = ok(
        json!({"cmd": "tutorial_courses_update", "service": fake.address,
                            "folder": store.to_string_lossy()}),
    );
    assert_eq!(
        updated["courses"],
        json!([{"publication": id, "title": "Sketch basics", "version": 2, "state": "updated"}]),
        "{updated}"
    );
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(folder.join("tutorials/first-sketch/tutorial.json")).expect("manifest"),
    )
    .expect("manifest's JSON");
    assert_eq!(manifest["version"], "1.1");
    // Another service's course is left as it is.
    let other = cmd(
        json!({"cmd": "tutorial_courses_update", "service": "http://127.0.0.1:1",
                           "folder": store.to_string_lossy()}),
    );
    assert_eq!(other["courses"][0]["state"], "other_service", "{other}");
    assert!(folder.is_dir());

    // Hidden by moderation: its link is refused, and Update removes it.
    control(&fake, "tutorials-hide", &json!({"title": "Sketch basics"}));
    let hidden = cmd(json!({"cmd": "link_target", "service": fake.address,
                            "link": tutorial_link(&id, None)}));
    assert_eq!(hidden["error"]["class"], "not_found", "{hidden}");
    let refused = install();
    assert_eq!(refused["error"]["class"], "not_found", "{refused}");
    assert!(
        folder.is_dir(),
        "a refused install keeps the installed copy"
    );
    let removed = ok(
        json!({"cmd": "tutorial_courses_update", "service": fake.address,
                            "folder": store.to_string_lossy()}),
    );
    assert_eq!(removed["courses"][0]["state"], "removed", "{removed}");
    assert!(!folder.exists());
    let listed = ok(json!({"cmd": "tutorial_courses", "folder": store.to_string_lossy()}));
    assert_eq!(listed["courses"], json!([]));
}

/// A zip of `files`, each with its Unix mode when it has one.
fn zip_of(files: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    let mut writer = Writer::new();
    for (name, data, mode) in files {
        match mode {
            Some(mode) => writer.add_with_unix_mode(name, data, Method::Stored, *mode),
            None => writer.add(name, data, Method::Deflate),
        }
        .expect("a small zip");
    }
    writer.finish().expect("a small zip")
}

#[test]
fn a_package_never_writes_outside_its_folder() {
    let base = scratch("tutorial-packages");
    let manifest: &[u8] = br#"{"format": "mitcad-tutorials", "version": 1, "name": "x"}"#;
    let page: &[u8] = b"<p>page</p>";
    let good = zip_of(&[
        ("mitcad-tutorials.json", manifest, None),
        ("tutorials/", b"", Some(0o040755)),
        ("tutorials/a/index.html", page, Some(0o100644)),
    ]);
    assert_eq!(unpack(good, &base.join("good")).expect("a good package"), 2);
    assert!(base.join("good/tutorials/a/index.html").is_file());

    let hostile: Vec<(&str, Vec<u8>)> = vec![
        ("parent", zip_of(&[("../escaped.html", page, None)])),
        (
            "deep parent",
            zip_of(&[("tutorials/a/../../../escaped.html", page, None)]),
        ),
        ("absolute", zip_of(&[("/escaped.html", page, None)])),
        ("drive", zip_of(&[("C:/escaped.html", page, None)])),
        (
            "backslash",
            zip_of(&[("tutorials\\..\\..\\escaped.html", page, None)]),
        ),
        (
            "link",
            zip_of(&[(
                "tutorials/a/index.html",
                b"../../../escaped.html",
                Some(0o120777),
            )]),
        ),
        (
            "case",
            zip_of(&[
                ("tutorials/a/Index.html", page, None),
                ("tutorials/a/index.html", page, None),
            ]),
        ),
        ("device", zip_of(&[("tutorials/a/nul.html", page, None)])),
        ("git", zip_of(&[(".git/config", page, None)])),
        ("not a zip", b"<html>not a zip</html>".to_vec()),
    ];
    for (what, data) in hostile {
        let dir = base.join(what.replace(' ', "-"));
        let answer = unpack(data, &dir);
        assert!(answer.is_err(), "{what} was unpacked");
        assert!(!base.join("escaped.html").exists(), "{what} wrote outside");
        assert!(!base.parent().expect("parent").join("escaped.html").exists());
    }
    // More files than a tutorial may have.
    let many: Vec<String> = (0..2001).map(|i| format!("tutorials/a/{i}.txt")).collect();
    let files: Vec<(&str, &[u8], Option<u32>)> = many
        .iter()
        .map(|name| (name.as_str(), &b"x"[..], None))
        .collect();
    let too_many = unpack(zip_of(&files), &base.join("too-many"));
    assert_eq!(
        too_many.expect_err("too many files").class,
        crate::ErrorClass::TooLarge
    );
}

/// Folder entries count towards the package's limit as files do
/// (mitcad#2680): one file and as many folders as the limit are one entry
/// too many, refused before anything is written.
#[test]
fn a_packages_folder_entries_count_towards_its_limit() {
    let base = scratch("tutorial-folder-entries");
    let names: Vec<String> = (0..MAX_FILES)
        .map(|i| format!("tutorials/a/{i}/"))
        .collect();
    let mut entries: Vec<(&str, &[u8], Option<u32>)> =
        vec![("tutorials/a/index.html", &b"<p>page</p>"[..], None)];
    entries.extend(
        names
            .iter()
            .map(|name| (name.as_str(), &b""[..], Some(0o040755))),
    );
    let dir = base.join("folders");
    let refused = unpack(zip_of(&entries), &dir).expect_err("too many folder entries");
    assert_eq!(refused.class, crate::ErrorClass::TooLarge, "{refused:?}");
    assert!(!dir.exists(), "a refused package was written");
}
