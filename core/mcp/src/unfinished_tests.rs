// SPDX-License-Identifier: MIT
//! What agents are told of the unfinished features (mitcad#7998,
//! `mitcad_appinfo::unfinished`): the lists of commands and queries, their
//! schemas and purposes, the tools and the reference name nothing of a
//! hidden one, and all of it with `--experimental`.

use mitcad_appinfo::unfinished::UNFINISHED;
use mitcad_appinfo::unfinished::testing::started;

use crate::query_purposes::query_purpose;
use crate::reference::reference_text;
use crate::schemas::{command_schema, schema_commands};
use crate::{Vocabulary, catalog};

/// Everything a server tells its agents of its own, started with or without
/// the option.
fn told(experimental: bool) -> String {
    started(experimental, || {
        let owned = |names: Vec<&'static str>| -> Vec<String> {
            names.into_iter().map(str::to_owned).collect()
        };
        let names = Vocabulary {
            queries: owned(mitcad_model_api::classes::external_queries()),
            commands: owned(mitcad_model_api::classes::external_commands()),
            features: owned(<mitcad_model::FeatureDef>::TYPE_NAMES.to_vec()),
        };
        let mut told = reference_text(&names);
        for name in schema_commands(&names) {
            for live in [false, true] {
                if let Some(schema) = command_schema(name, &names, live) {
                    told.push_str(&schema.to_string());
                }
            }
        }
        for tool in catalog::tools().iter().chain(&catalog::live_tools()) {
            told.push_str(&tool.to_string());
        }
        for name in names.queries.iter().chain(&names.commands) {
            told.push_str(query_purpose(name).unwrap_or_default());
            told.push('\n');
            told.push_str(name);
            told.push('\n');
        }
        told
    })
}

#[test]
fn agents_are_told_of_an_unfinished_feature_only_with_the_option() {
    let hidden = told(false).to_lowercase();
    let shown = told(true).to_lowercase();
    for word in ["loudspeaker", "driver data", "woofer"] {
        assert!(shown.contains(word), "{word} with the option");
        let at = hidden.find(word);
        let around: Option<String> = at.map(|at| {
            let start = hidden[..at].char_indices().rev().nth(80);
            hidden[start.map_or(0, |(from, _)| from)..]
                .chars()
                .take(200)
                .collect()
        });
        assert_eq!(around, None, "{word} without the option");
    }
    for feature in UNFINISHED.iter().filter(|feature| !feature.own_rule) {
        for name in feature.api_commands.iter().chain(feature.api_queries) {
            assert!(!hidden.contains(name), "{name} without the option");
        }
    }
    assert!(!hidden.contains("<!-- unfinished"));
    assert!(!shown.contains("<!-- unfinished"));
}
