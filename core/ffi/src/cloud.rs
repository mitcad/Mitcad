// SPDX-License-Identifier: MIT
//! MitCad Cloud projects for C++ (mitcad#1957, `mitcad_cloud`): its JSON
//! commands with a [`SyncControl`] for their progress and cancellation, as
//! the projects' commands take one, and the fake service of the UI tests.

use crate::remote::SyncControl;

/// Runs a MitCad Cloud command (reference/documents.md, "MitCad Cloud"); the answer
/// in JSON, failures included.
pub fn cloud_command(json: &str, control: &SyncControl) -> String {
    mitcad_cloud::command(json, Some(control.control()))
}

/// Sets the app's release version (About's, with a test build's suffix)
/// that every request to MitCad Cloud names in `X-MitCad-App` and the
/// User-Agent (mitcad#2354); once, at start-up, before the first request.
pub fn cloud_set_app_version(version: &str) -> bool {
    mitcad_cloud::http::set_app_version(version)
}

/// Serves the seeded fake service until the process ends (mitcad-cli
/// `cloud-test-server`, for the UI tests).
pub fn cloud_test_server(port: u16, address_file: &str, scenario: &str) -> Result<(), String> {
    let world = match scenario {
        "" => mitcad_cloud::fake::seeded(),
        "journeys" => mitcad_cloud::fake::seeded_journeys(),
        "troubles" => mitcad_cloud::fake::seeded_troubles(),
        // Help › Send Feedback and My Reports (mitcad#1961).
        "feedback" => mitcad_cloud::fake::seeded_feedback(),
        // The Start page's Community row (mitcad#2335).
        "community" => mitcad_cloud::fake::seeded_community(),
        // The Start page's groups and reorganizing (mitcad#2336).
        "groups" => mitcad_cloud::fake::seeded_groups(),
        "groups-pro" => mitcad_cloud::fake::seeded_groups_pro(),
        // The Start page's MitCad Cloud card's activity (mitcad#2347).
        "activity" => mitcad_cloud::fake::seeded_activity(),
        // MitCad links (mitcad#2403): the community's with a second version.
        "links" => mitcad_cloud::fake::seeded_links(),
        // The Library Manager and the Community library (mitcad#2776).
        "libraries" => mitcad_cloud::fake::seeded_libraries(),
        // A Community library with a newer approved version (mitcad#4192).
        "library-versions" => mitcad_cloud::fake::seeded_library_versions(),
        // MitCad's libraries for Pro and Enterprise subscribers (mitcad#6093).
        "subscriber-libraries" => mitcad_cloud::fake::seeded_subscriber_libraries(),
        // Projects with instructions for AI assistants (mitcad#6100).
        "instructions" => mitcad_cloud::fake::seeded_instructions(),
        // Settings sync (mitcad#1959): profiles, one of an organization's.
        "sync" => mitcad_cloud::fake::seeded_sync(),
        // A trial version's channel (mitcad#5973).
        "trials" => mitcad_cloud::fake::seeded_trials(),
        // A computer that takes a profile (mitcad#6355).
        "sync-second" => mitcad_cloud::fake::seeded_sync_second(),
        other => {
            return Err(format!(
                "no scenario {other}: journeys, troubles, feedback, community, groups, groups-pro, activity, links, libraries, library-versions, subscriber-libraries, instructions, sync, trials or sync-second"
            ));
        }
    };
    let service = mitcad_cloud::fake::FakeService::start_on(world, port)
        .map_err(|e| format!("cannot serve on 127.0.0.1:{port}: {e}"))?;
    if !address_file.is_empty() {
        mitcad_model::file::write_atomically(
            std::path::Path::new(address_file),
            service.address.as_bytes(),
        )
        .map_err(|e| format!("cannot write {address_file}: {e}"))?;
    }
    println!("{}", service.address);
    service.wait();
    Ok(())
}
