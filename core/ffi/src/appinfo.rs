// SPDX-License-Identifier: MIT
//! A trial package's identity for C++ (mitcad#5973, `mitcad_appinfo`): the
//! application and `mitcad-cli` read the file beside the program at their
//! start (`app/framework/TrialIdentityFile.hpp`); checking it is done here.

use mitcad_appinfo::IdentityError;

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
