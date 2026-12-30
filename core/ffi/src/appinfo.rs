// SPDX-License-Identifier: MIT
//! A trial package's identity for C++ (mitcad#5973, `mitcad_appinfo`): the
//! application and `mitcad-cli` read the file beside the program at their
//! start (`app/framework/TrialIdentityFile.hpp`); checking it is done here.
//! And the unfinished features (mitcad#7998, `mitcad_appinfo::unfinished`):
//! both say at their start whether they were given `--experimental`.

use mitcad_appinfo::{IdentityError, unfinished};

#[cxx::bridge(namespace = "mitcad::appinfo")]
mod ffi {
    /// What a trial package says of itself, checked.
    struct TrialFields {
        channel: String,
        version: String,
        /// "prerelease" or "untested".
        kind: String,
        commit: String,
        branch: String,
        /// "production", "staging" or, in a test build, "loopback".
        service: String,
        /// The service's address, built in.
        address: String,
        /// The name of the trial's preferences, folders and keychain
        /// entries ("MitCad Trial <channel>").
        stored_name: String,
    }

    /// The unfinished features as this run has them (mitcad#7998).
    struct UnfinishedFields {
        /// The features `--experimental` shows, by id; empty without it.
        shown_by_option: Vec<String>,
        /// The hidden features by id, and of them all the application's
        /// commands, the toolbar's tabs and the study kinds; empty with it.
        features: Vec<String>,
        commands: Vec<String>,
        tabs: Vec<String>,
        study_kinds: Vec<String>,
    }

    extern "Rust" {
        /// The identity file's name, beside the program.
        fn trial_identity_file_name() -> String;
        /// Reads an identity file's content and makes this process the
        /// trial it names: from then on every version MitCad writes is the
        /// trial's. Once, before anything else of the bridge is called. An
        /// error for a file with any field that is not valid; the process
        /// is then an ordinary MitCad. `test_service`: also a stand-in
        /// service on this computer (a build with the update test hooks).
        fn trial_identity_set(data: &[u8], test_service: bool) -> Result<TrialFields>;
        /// Says whether the program was started with `--experimental`: once,
        /// at its start, before its first design and its agents' servers.
        fn unfinished_start(experimental: bool) -> UnfinishedFields;
    }
}

fn trial_identity_file_name() -> String {
    mitcad_appinfo::IDENTITY_FILE.to_owned()
}

fn trial_identity_set(
    data: &[u8],
    test_service: bool,
) -> std::result::Result<ffi::TrialFields, IdentityError> {
    let identity = mitcad_appinfo::parse(data, test_service)?;
    let fields = ffi::TrialFields {
        channel: identity.channel.clone(),
        version: identity.version.clone(),
        kind: identity.kind.name().to_owned(),
        commit: identity.commit.clone(),
        branch: identity.branch.clone(),
        service: identity.service.name().to_owned(),
        address: identity.service.address(),
        stored_name: identity.stored_name(),
    };
    mitcad_appinfo::set_trial(identity);
    Ok(fields)
}

fn unfinished_start(experimental: bool) -> ffi::UnfinishedFields {
    unfinished::start(experimental);
    let hidden = |names: fn(&unfinished::Unfinished) -> &'static [&'static str]| -> Vec<String> {
        unfinished::hidden()
            .flat_map(|feature| names(feature).iter())
            .map(|name| (*name).to_owned())
            .collect()
    };
    ffi::UnfinishedFields {
        shown_by_option: unfinished::UNFINISHED
            .iter()
            .filter(|feature| unfinished::shown_by_option(feature.id))
            .map(|feature| feature.id.to_owned())
            .collect(),
        features: unfinished::hidden()
            .map(|feature| feature.id.to_owned())
            .collect(),
        commands: hidden(|feature| feature.ui_commands),
        tabs: hidden(|feature| feature.tabs),
        study_kinds: hidden(|feature| feature.study_kinds),
    }
}
