// SPDX-License-Identifier: MIT
//! The reference's contents however long it grows (mitcad#7889): an agent
//! that follows the answers (`next_offset`, then `topic` for each of the
//! `topics`) gets every heading, and no answer comes near the limit.

use super::*;

/// What each answer with contents leaves free of [`LIMIT`], in bytes.
const ROOM: usize = 8 * 1024;

/// The names the backend permits, as the bridge gives them
/// (`core/ffi/src/mcp.rs`).
fn permitted() -> Vocabulary {
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    Vocabulary {
        queries: owned(&mitcad_model_api::classes::external_queries()),
        commands: owned(&mitcad_model_api::classes::external_commands()),
        features: owned(<mitcad_model::FeatureDef>::TYPE_NAMES),
    }
}

/// The first answer to `arguments` and the lines of its contents, all its
/// pages read, each with its room; and how many pages there were.
fn read(reference: &Reference, arguments: &Value) -> (Value, Vec<String>, usize) {
    let vocabulary = permitted();
    let mut arguments = arguments.clone();
    let mut first = None;
    let mut lines = Vec::new();
    for page in 1..100 {
        let answer = answer_from(reference, &arguments, &vocabulary, false)
            .unwrap_or_else(|error| panic!("{arguments}: {error}"));
        let size = answer.to_string().len();
        assert!(size + ROOM <= LIMIT, "{arguments}: {size} bytes");
        lines.extend(
            answer["contents"]
                .as_str()
                .unwrap()
                .lines()
                .map(str::to_owned),
        );
        let next = answer["next_offset"].as_u64();
        assert_eq!(answer["truncated"], next.is_some(), "{arguments}");
        let first = first.get_or_insert(answer);
        let Some(next) = next else {
            return (first.clone(), lines, page);
        };
        arguments["offset"] = json!(next);
    }
    panic!("the pages of {arguments} do not end");
}

/// Follows the answers from the one without arguments and checks that they
/// give every topic, section and subsection of `reference`, in order; how
/// many pages the contents and the longest topic had.
fn follow(reference: &Reference) -> (usize, usize) {
    let expected = |levels: Range<usize>| -> Vec<String> {
        reference
            .headings
            .iter()
            .filter(|heading| levels.contains(&heading.level))
            .map(|heading| {
                let mark = ["# ", "", "  "][heading.level - 1];
                format!("{mark}{}", heading.title)
            })
            .collect()
    };
    let (first, lines, pages) = read(reference, &json!({}));
    assert_eq!(lines, expected(1..3));
    let mut longest = 0;
    let mut found = Vec::new();
    for topic in first["topics"].as_array().unwrap() {
        let (answer, lines, pages) = read(reference, &json!({"topic": topic}));
        assert_eq!(&answer["topic"], topic);
        found.extend(lines);
        longest = longest.max(pages);
    }
    assert_eq!(found, expected(2..4));
    (pages, longest)
}

/// A reference with far more headings than one answer holds, in many topics
/// and in one: the contents and that topic come in pages, and every heading
/// is found.
#[test]
fn every_heading_of_a_long_reference_is_found_by_following_the_answers() {
    let mut text = String::new();
    for topic in 0..30 {
        text.push_str(&format!("# Topic {topic} \"of many\"\n\n"));
        for section in 0..50 {
            text.push_str(&format!(
                "## Section {section} of topic {topic}, a heading as long as it needs\n\nText.\n\n"
            ));
            let subsections = if (topic, section) == (7, 3) { 1500 } else { 2 };
            for sub in 0..subsections {
                text.push_str(&format!(
                    "### Subsection {sub} of section {section} in topic {topic}\n\nText.\n\n"
                ));
            }
        }
    }
    let reference = Reference::parse(&[("core.md", text.as_str())]);
    let (contents, longest) = follow(&reference);
    assert!(contents > 1 && longest > 1, "{contents}, {longest}");
}

/// The reference there is, with the names the backend permits; a topic is
/// also found by its file's name and through `section`, and an unknown one
/// gives the topics.
#[test]
fn every_heading_of_the_reference_is_found_by_following_the_answers() {
    let vocabulary = permitted();
    let reference = view(&vocabulary);
    follow(&reference);
    let look = |arguments: Value| answer(&arguments, &vocabulary);
    let simulation = look(json!({"topic": "Simulation"})).unwrap();
    for name in ["simulation", "# Simulation"] {
        assert_eq!(look(json!({"topic": name})).unwrap(), simulation, "{name}");
    }
    let views = look(json!({"topic": "drawing-views"})).unwrap();
    assert_eq!(views["topic"], "Drawing views");
    let title = "Holes, threads and machine elements";
    assert_eq!(
        look(json!({"section": title})).unwrap(),
        look(json!({"topic": title})).unwrap()
    );
    let error = look(json!({"topic": "no such topic"})).unwrap_err();
    assert!(error.contains("Drawing views"), "{error}");
}
