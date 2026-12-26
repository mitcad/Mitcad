// SPDX-License-Identifier: MIT
//! The crate stays above the model (mitcad#6410): a change in one of its
//! commands does not compile `mitcad-model` again.

/// Cargo refuses a cycle of ordinary dependencies, but allows one through
/// the model's own tests: then each edit of a command would build the
/// model's test binary again.
#[test]
fn the_model_does_not_depend_on_its_commands() {
    let manifest = include_str!("../../../model/Cargo.toml");
    let named: Vec<&str> = manifest
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && line.contains("model-commands"))
        .collect();
    assert!(named.is_empty(), "core/model/Cargo.toml: {named:?}");
}
