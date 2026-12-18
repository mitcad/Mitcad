// SPDX-License-Identifier: MIT
//! Open from the Community (mitcad#2983) against the fake service: a
//! publication's files fetched into the cache without an account, with the
//! app's own identity and with an account, its record, attribution and B-rep
//! store kept, no fork made and no project added; taken from the cache the
//! second time; Insert from Community still a fork after it; what the
//! service refuses; and a zip with a path out of its folder, a link, a path
//! twice, too much or no zip at all refused with nothing written.

use std::path::PathBuf;

use mitcad_zip::{Method, Writer, stored_zip};
use serde_json::{Value, json};

use super::{Scratch, cmd, files_under, ok, scratch, sign_in};
use crate::community_parts::{ATTRIBUTION_FILE, RECORD_FILE};
use crate::fake::{FakeService, seeded_community};

const GEARS: &str = "planetary-gear-set.mitcad";

fn open_command(fake: &FakeService, reference: &str, cache: &Scratch) -> Value {
    json!({"cmd": "publication_open", "service": fake.address, "ref": reference,
           "dir": cache.to_string_lossy()})
}

fn root_of(answer: &Value) -> PathBuf {
    PathBuf::from(answer["root"].as_str().expect("root"))
}

/// The service's projects, every account's.
fn projects(fake: &FakeService) -> Vec<String> {
    fake.world()
        .resources
        .values()
        .filter(|r| r.kind == "project")
        .map(|r| r.id.clone())
        .collect()
}

/// The project the publication `short_id` publishes.
fn project_of(fake: &FakeService, short_id: &str) -> String {
    fake.world()
        .community
        .publications
        .iter()
        .find(|p| p.short_id == short_id)
        .map(|p| p.project.clone())
        .expect("seeded")
}

/// What the service was asked since the line `from` of its log.
fn asked(fake: &FakeService, from: usize) -> Vec<String> {
    fake.world().log[from..].to_vec()
}

#[test]
fn a_publication_opens_without_an_account_or_a_fork() {
    let fake = FakeService::start(seeded_community());
    // The gear set's design refers to a B-rep file.
    let data = b"DBRep_DrawableShape fake body".repeat(20);
    let stored = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let brep = mitcad_model::file::brep_path(&mitcad_model::Sha256::of(&data));
    {
        let mut world = fake.world();
        let file = world
            .resources
            .values()
            .find(|r| r.kind == "file" && r.name == GEARS)
            .map(|r| r.id.clone())
            .expect("seeded");
        let cleo = world
            .account_by_email("cleo@example.invalid")
            .map(|a| a.id.clone())
            .expect("seeded");
        let design = mitcad_model::file::empty_design();
        world.put_version(
            &file,
            &cleo,
            design.as_bytes(),
            std::slice::from_ref(&stored),
        );
        world.log.clear();
    }
    let before = projects(&fake);
    let cache = scratch("community-open");
    let opened = ok(open_command(&fake, "p1", &cache));
    assert_eq!(opened["cached"], false, "{opened}");
    let root = root_of(&opened);
    assert!(root.starts_with(&*cache), "{}", root.display());
    let files = files_under(&root);
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            brep.as_str(),
            mitcad_model::file::PROJECT_MARKER,
            ATTRIBUTION_FILE,
            RECORD_FILE,
            GEARS
        ]
    );
    assert_eq!(files[&brep], stored);
    assert_eq!(
        opened["designs"],
        json!([root.join(GEARS).to_string_lossy()])
    );
    // Its licence and attribution are kept as a part's are; no fork.
    let attribution = String::from_utf8_lossy(&files[ATTRIBUTION_FILE]);
    assert!(
        attribution.contains("Planetary gear set by Cleo Example"),
        "{attribution}"
    );
    let record: Value = serde_json::from_slice(&files[RECORD_FILE]).expect("JSON record");
    assert_eq!(opened["part"], record);
    assert_eq!(record["format"], "mitcad-community-part");
    assert_eq!(record["publication"]["short_id"], "p1");
    assert_eq!(record["publication"]["licence"], "CC-BY-4.0");
    assert_eq!(record["publication"]["state"], "published");
    assert_eq!(record["fork"]["project_id"], "");
    assert_eq!(record["attribution"][0]["title"], "Planetary gear set");
    assert_eq!(record["attribution"][0]["authors"], json!(["Cleo Example"]));
    assert_eq!(record["designs"][0]["path"], GEARS);
    assert_eq!(record["designs"][0]["number"], 2);
    // Nothing was made in anyone's projects.
    assert_eq!(projects(&fake), before);
    assert!(fake.world().community.forks.is_empty());
    let sent = asked(&fake, 0);
    assert!(
        sent.iter()
            .any(|line| line.starts_with("POST ") && line.ends_with("/downloads")),
        "{sent:?}"
    );
    assert!(
        sent.iter()
            .all(|line| !line.ends_with("/fork") && !line.contains("/blobs/")),
        "{sent:?}"
    );

    // Again: from the cache, only the publication's page asked.
    let from = sent.len();
    let again = ok(open_command(&fake, "p1", &cache));
    assert_eq!(again["cached"], true, "{again}");
    assert_eq!(again["root"], opened["root"]);
    assert_eq!(asked(&fake, from), ["GET /api/v1/publications/p1"]);
}

#[test]
fn an_account_gets_no_project_from_opening() {
    let fake = FakeService::start(seeded_community());
    // The app's own identity opens as a visitor.
    ok(json!({"cmd": "installation_register", "service": fake.address}));
    let cache = scratch("community-open-account");
    let visitor = ok(open_command(&fake, "p2", &cache));
    assert_eq!(visitor["cached"], false, "{visitor}");
    assert_eq!(fake.world().community.opens.anonymous, 1);

    sign_in(&fake);
    let before = projects(&fake);
    let opened = ok(open_command(&fake, "p4", &cache));
    assert_eq!(opened["cached"], false, "{opened}");
    assert!(root_of(&opened).join("hex-key-holder.mitcad").is_file());
    assert_eq!(fake.world().community.opens.anonymous, 1, "as the account");
    assert_eq!(projects(&fake), before, "no project added");
    assert!(fake.world().community.forks.is_empty());

    // Insert from Community is a fork also of what was opened before; the
    // opened one stays where it is.
    let insert = json!({"cmd": "publication_part", "service": fake.address, "ref": "p4",
                        "dir": cache.to_string_lossy()});
    let part = ok(insert.clone());
    assert_eq!(part["cached"], false, "{part}");
    assert_ne!(part["root"], opened["root"]);
    assert_eq!(fake.world().community.forks.len(), 1);
    assert_eq!(ok(insert)["root"], part["root"]);
    let again = ok(open_command(&fake, "p4", &cache));
    assert_eq!(again["cached"], true, "{again}");
    assert_eq!(again["root"], opened["root"]);
    assert_eq!(fake.world().community.forks.len(), 1);
}

#[test]
fn what_the_service_refuses_is_told_apart() {
    let fake = FakeService::start(seeded_community());
    let cache = scratch("community-open-refused");
    let refused = |reference: &str| -> Value {
        let answer = cmd(open_command(&fake, reference, &cache));
        assert!(files_under(&cache).is_empty(), "nothing kept: {answer}");
        answer["error"].clone()
    };
    assert_eq!(refused("p99")["class"], "not_found");

    // A service that gives the files to accounts only.
    fake.world().community.opens.needs_account = true;
    let error = refused("p1");
    assert_eq!(error["class"], "signed_out", "{error}");
    assert_eq!(error["detail"]["code"], "sign_in_needed");
    fake.world().community.opens.needs_account = false;

    // The day's opens without an account are used up.
    fake.world().community.opens.anonymous_limit = Some(0);
    assert_eq!(refused("p1")["class"], "too_many_requests");
    fake.world().community.opens.anonymous_limit = None;

    // Its project was made private after it was published.
    let project = project_of(&fake, "p1");
    fake.world().private.insert(project);
    let error = refused("p1");
    assert_eq!(error["class"], "forbidden", "{error}");
    assert_eq!(error["detail"]["code"], "project_not_public");

    // An address of another host is not followed.
    for address in [
        "http://127.0.0.1:1/api/v1/downloads/x",
        "https://example.invalid/x.zip",
        "file:///etc/passwd",
    ] {
        fake.world().community.opens.address = Some(address.to_owned());
        let error = refused("p2");
        assert_eq!(error["detail"]["code"], "bad_answer", "{address}: {error}");
    }
}

#[test]
fn a_hostile_zip_writes_nothing() {
    let fake = FakeService::start(seeded_community());
    let cache = scratch("community-open-hostile");
    let with = |name: &str, mode: Option<u32>| -> Vec<u8> {
        let mut writer = Writer::new();
        writer.add(GEARS, b"{}", Method::Deflate).expect("design");
        let added = match mode {
            Some(mode) => writer.add_with_unix_mode(name, b"/etc", Method::Stored, mode),
            None => writer.add(name, b"{}", Method::Deflate),
        };
        added.expect("entry");
        writer.finish().expect("zip")
    };
    let mut hostile: Vec<(String, Vec<u8>)> = [
        "../evil.mitcad",
        "/evil.mitcad",
        "a/../../evil.mitcad",
        "a\\evil.mitcad",
        ".mitcad/brep/../../../evil.mitcad",
        ".git/hooks/post-checkout",
        "PLANETARY-gear-set.mitcad",
    ]
    .into_iter()
    .map(|name| (name.to_owned(), with(name, None)))
    .collect();
    hostile.push(("a link".to_owned(), with("link.mitcad", Some(0o120_777))));
    hostile.push(("no zip".to_owned(), b"not a zip".to_vec()));
    for (what, package) in hostile {
        fake.world().community.opens.package = Some(package);
        let answer = cmd(open_command(&fake, "p1", &cache));
        assert_eq!(
            answer["error"]["detail"]["code"], "bad_package",
            "{what}: {answer}"
        );
        assert!(files_under(&cache).is_empty(), "{what}: nothing kept");
    }

    // More than MitCad takes, by the size the directory declares (its field
    // 24 bytes into the entry's record).
    let mut large = stored_zip(&[(GEARS, b"{}".as_slice())]);
    let entry = large
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .expect("directory");
    large[entry + 24..entry + 28].copy_from_slice(&((2u32 << 30) + 1).to_le_bytes());
    fake.world().community.opens.package = Some(large);
    let answer = cmd(open_command(&fake, "p1", &cache));
    assert_eq!(answer["error"]["class"], "too_large", "{answer}");
    assert!(files_under(&cache).is_empty(), "nothing kept");

    // A file that is no part of a project is left out, and a project
    // without its marker gets one.
    fake.world().community.opens.package = Some(with("run.sh", None));
    let opened = ok(open_command(&fake, "p1", &cache));
    let root = root_of(&opened);
    assert!(root.join(GEARS).is_file());
    assert!(root.join(mitcad_model::file::PROJECT_MARKER).is_file());
    assert!(!root.join("run.sh").exists());
}
