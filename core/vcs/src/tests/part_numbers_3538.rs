// SPDX-License-Identifier: MIT
//! A project's part numbers (mitcad#3538): the numbers its designs store,
//! and reservations of its sequence that skip every number in use, move
//! the sequence on in the marker and record it as a version, and are
//! refused while part numbering is off.

use serde_json::json;

use super::remote::{AUTHOR, run};
use super::*;

#[test]
fn reservations_skip_used_numbers_and_never_repeat() {
    let scratch = Scratch::new("part-numbers");
    let (repo, mut doc, part) = project(&scratch);
    doc.recompute();
    doc.command(
        &json!({"cmd": "set_property", "owner": "F2.b0", "set": "Identity",
                "key": "Part number", "value": "P-0002"})
        .to_string(),
    )
    .unwrap();
    doc.save_file(&part, FileFormat::Auto).unwrap();

    // Off: nothing is given.
    assert!(
        repo.command(
            &json!({"cmd": "reserve_part_numbers", "count": 1, "author": AUTHOR}).to_string()
        )
        .is_err()
    );
    let answer = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"part_numbering": {"prefix": "P-", "digits": 4}}}),
    );
    assert_eq!(answer["shared"]["part_numbering"]["next"], 1, "{answer}");

    let numbers = run(&repo, json!({"cmd": "part_numbers"}));
    assert_eq!(numbers["numbering"]["prefix"], "P-");
    assert_eq!(
        numbers["numbers"],
        json!([{"design": "part.mitcad", "owner": "F2.b0", "number": "P-0002"}])
    );

    // The design's number and one an unsaved design has are passed over.
    let reserved = run(
        &repo,
        json!({"cmd": "reserve_part_numbers", "count": 3, "used": ["p-0003"], "author": AUTHOR}),
    );
    assert_eq!(reserved["numbers"], json!(["P-0001", "P-0004", "P-0005"]));
    assert_eq!(reserved["next"], 6);
    assert!(reserved["commit"].is_string(), "{reserved}");
    // Again: the sequence goes on from where it was left.
    let again = run(
        &repo,
        json!({"cmd": "reserve_part_numbers", "count": 1, "author": AUTHOR}),
    );
    assert_eq!(again["numbers"], json!(["P-0006"]));
    // New rules keep the sequence; stored numbers stay as they are.
    run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"part_numbering": {"prefix": "Q-", "suffix": "-B"}}}),
    );
    let renamed = run(
        &repo,
        json!({"cmd": "reserve_part_numbers", "count": 1, "author": AUTHOR}),
    );
    assert_eq!(renamed["numbers"], json!(["Q-0007-B"]));
    let numbers = run(&repo, json!({"cmd": "part_numbers"}));
    assert_eq!(numbers["numbers"][0]["number"], "P-0002");
    // Nothing asked: nothing recorded.
    let none = run(&repo, json!({"cmd": "reserve_part_numbers", "count": 0}));
    assert_eq!(none["numbers"], json!([]));
    assert!(none["commit"].is_null());

    run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"part_numbering": null}}),
    );
    assert!(
        repo.command(
            &json!({"cmd": "reserve_part_numbers", "count": 1, "author": AUTHOR}).to_string()
        )
        .is_err()
    );
}
