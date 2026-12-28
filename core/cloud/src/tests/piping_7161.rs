// SPDX-License-Identifier: MIT
//! The piping libraries of MitCad Cloud (mitcad#7161) against the fake
//! service: a Pro library of the group Piping is shown and offered to an
//! account whose subscription covers it, from its manifest and its index
//! alone; to nobody else, and to nobody once the service hides such
//! libraries. Once it is got it is no longer offered, and it stays on this
//! computer after the subscription ended.

use mitcad_model::LinkResolver;
use mitcad_model::piping_parts::PipeShape;
use mitcad_vcs::library::index::LIBRARY_INDEX;
use mitcad_vcs::library::piping::piping_libraries;
use mitcad_vcs::library::{LibraryCache, LibraryResolver};
use serde_json::{Value, json};

use super::feedback::control;
use super::{ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_subscriber_libraries};

/// The library's manifest: a cap.
fn manifest() -> Value {
    json!({"format": "mitcad-library", "version": 1, "id": "press-test", "name": "Press test",
           "license": "MIT", "library_version": "1.0.0", "authors": ["Test"],
           "categories": [{"id": "press", "name": "Piping/Press fittings"}],
           "components": [
               {"id": "cap", "path": "parts/cap.mitcad", "name": "Cap", "category": "press",
                "piping": {"shape": "cap", "material": "Copper",
                           "ends": [{"name": "end_a", "joint": "press", "side": "inside"}]}}]})
}

/// Its index: the cap's end in two sizes.
fn index() -> String {
    let size = |name: &str, diameter: f64| {
        json!({"config": name, "options": {"Size": name},
               "ends": [{"name": "end_a", "kind": "hole",
                   "port": {"joint": "press", "side": "inside", "size": name,
                            "diameter": diameter, "depth": 21}}]})
    };
    json!({"format": "mitcad-library-index", "version": 1,
           "designs": {"parts/cap.mitcad": {"design": "0", "pipe_ends":
               [size("22", 22.0), size("28", 28.0)]}}})
    .to_string()
}

fn blob_reads(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|l| l.starts_with("GET ") && l.contains("/blobs/"))
        .count()
}

#[test]
fn a_piping_library_is_offered_to_an_account_that_may_download_it() {
    let fake = FakeService::start(seeded_subscriber_libraries());
    let folder = scratch("piping-offers").within("libraries");
    let cache = LibraryCache::new(folder.to_path_buf());
    let resolver = LibraryResolver::new(LibraryCache::new(folder.to_path_buf()));
    control(
        &fake,
        "library-add",
        &json!({"manifest": manifest(), "design": {}, "files": {LIBRARY_INDEX: index()}}),
    );
    control(
        &fake,
        "library-access",
        &json!({"library": "press-test", "version": "1.0.0", "access": "pro"}),
    );
    let asked = || {
        ok(json!({"cmd": "piping_libraries", "service": fake.address,
                  "cache": folder.to_string_lossy()}))
    };
    let offered = || -> Vec<String> {
        resolver
            .piping_parts()
            .unwrap()
            .iter()
            .flat_map(|list| list.iter())
            .map(|part| {
                format!(
                    "{}/{} {}",
                    part.library,
                    part.component,
                    part.offered.clone().unwrap_or_default()
                )
            })
            .collect()
    };

    let nothing = |answer: Value| {
        assert_eq!(answer["shown"], false, "{answer}");
        assert_eq!(answer["libraries"], json!([]), "{answer}");
    };

    // Signed out, and signed in without a subscription: nothing.
    nothing(asked());
    sign_in(&fake);
    assert_eq!(asked()["shown"], false);
    assert!(offered().is_empty());

    // With a Pro subscription it is, and only its index is read.
    control(&fake, "library-subscription", &json!({"level": "pro"}));
    let before = blob_reads(&fake);
    let answer = asked();
    assert_eq!(answer["shown"], true, "{answer}");
    assert_eq!(answer["libraries"][0]["library"], "press-test", "{answer}");
    assert_eq!(answer["libraries"][0]["on_computer"], false, "{answer}");
    assert_eq!(blob_reads(&fake) - before, 1);
    assert_eq!(offered(), ["press-test/cap 1.0.0"]);
    let lists = resolver.piping_parts().unwrap();
    let cap = &lists[0][0];
    assert_eq!(cap.sizes.len(), 2);
    assert_eq!(cap.sizes[0].shape, PipeShape::Cap);
    assert_eq!(cap.access, "pro");
    assert!(cap.rev.is_empty());
    assert!(piping_libraries(&cache).is_empty());

    // A newer version for a newer MitCad: the one that works stays offered
    // (mitcad#7445).
    control(
        &fake,
        "library-newer",
        &json!({"library": "press-test", "version": "1.1.0", "min_mitcad": "999.0.0"}),
    );
    let answer = asked();
    assert_eq!(answer["shown"], true, "{answer}");
    assert_eq!(answer["libraries"][0]["version"], "1.0.0", "{answer}");
    assert_eq!(offered(), ["press-test/cap 1.0.0"]);

    // The service hides such libraries: nothing is offered.
    control(&fake, "library-shown", &json!({"shown": false}));
    nothing(asked());
    assert!(offered().is_empty());
    control(&fake, "library-shown", &json!({"shown": true}));
    assert_eq!(asked()["shown"], true);

    // Got, it is a library on this computer, also without a subscription.
    ok(
        json!({"cmd": "community_library_fetch", "service": fake.address,
              "library": "press-test", "cache": folder.to_string_lossy()}),
    );
    assert_eq!(asked()["libraries"][0]["on_computer"], true);
    control(&fake, "library-subscription", &json!({}));
    assert_eq!(asked()["shown"], false);
}
