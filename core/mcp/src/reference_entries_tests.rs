// SPDX-License-Identifier: MIT
//! Every name `model_reference` permits has exactly one main entry
//! (mitcad#5290): the reference describes each command, query and feature
//! type in one place, and other places link to it.
//!
//! A command's or a query's main entry is its row in a table whose first
//! header cell names the kind (`Command`, `Query`), or a cell that does
//! (`` command `x` ``), as `model_reference` finds it; one that no table
//! has a row for is described in prose, the section that names it most.
//! A feature type's main entry is the heading that lists it (`### fillet`,
//! `#### Joint feature: joint`), its subsections that list it again
//! counting with it; one that no heading lists is found by its example
//! definition. Tables that say more of a name where another topic owns it
//! use another first header cell (`Library form`, `With variants`, `Set
//! by`), and a heading that names several kinds of a feature in words
//! does not list the types (`Surface extrusions, revolutions, sweeps and
//! lofts`).

use super::*;

/// The names the backend permits, as the bridge gives them
/// (`core/ffi/src/mcp.rs`), with the headless server's two print imports.
fn permitted() -> Vocabulary {
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    let mut commands = owned(&mitcad_model_api::classes::external_commands());
    commands.extend(owned(&["import_print_profile", "import_slicer_presets"]));
    Vocabulary {
        queries: owned(&mitcad_model_api::classes::external_queries()),
        commands,
        features: owned(<mitcad_model::FeatureDef>::TYPE_NAMES),
    }
}

/// Where lines of the reference are: each its topic file and section path.
fn places(reference: &Reference, lines: &[usize]) -> String {
    lines
        .iter()
        .map(|&line| {
            let file = reference
                .heading_of(line)
                .map_or("?", |heading| heading.file);
            format!("{file}: {}", reference.path(line))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn every_permitted_name_has_exactly_one_main_entry() {
    let vocabulary = permitted();
    assert!(vocabulary.commands.len() > 100 && vocabulary.queries.len() > 50);
    let reference = view(&vocabulary);
    let mut problems = Vec::new();
    for (kind, names) in [
        ("command", &vocabulary.commands),
        ("query", &vocabulary.queries),
    ] {
        for name in names {
            let rows: Vec<usize> = reference
                .row_lines(kind, name)
                .into_iter()
                .flat_map(|(_, rows)| rows)
                .collect();
            if rows.len() > 1 {
                problems.push(format!(
                    "{kind} {name}: {} rows, one is its entry and the others link to it: {}",
                    rows.len(),
                    places(&reference, &rows)
                ));
            } else if rows.is_empty() && reference.item_entry(kind, name).is_none() {
                problems.push(format!("{kind} {name}: no entry"));
            }
        }
    }
    for name in &vocabulary.features {
        let listing = reference.listing(name);
        // A subsection of a heading that lists the type is part of its entry.
        let main: Vec<&Heading> = listing
            .iter()
            .copied()
            .filter(|heading| {
                !listing
                    .iter()
                    .any(|outer| outer.line < heading.line && heading.line < outer.end)
            })
            .collect();
        if main.len() > 1 {
            let lines: Vec<usize> = main.iter().map(|heading| heading.line).collect();
            problems.push(format!(
                "feature {name}: {} headings list it: {}",
                main.len(),
                places(&reference, &lines)
            ));
        } else if main.is_empty() && reference.feature_section(name).is_none() {
            problems.push(format!("feature {name}: no entry"));
        }
    }
    assert!(
        problems.is_empty(),
        "names without exactly one main entry in the reference:\n{}",
        problems.join("\n")
    );
}

/// The rule itself: a second row of a command in a `Command` table is a
/// second main entry, a row in a table of another kind is not, and a
/// heading's subsection that lists the type again belongs to its entry.
#[test]
fn a_second_row_or_heading_is_a_second_main_entry() {
    let files: &[(&'static str, &str)] = &[(
        "core.md",
        "# Core\n\n## Feature definitions\n\n### fillet\n\nText.\n\n#### fillet\n\nMore.\n\n\
         ## Commands\n\n| Command | Fields |\n|---|---|\n| `undo` | none |\n\n\
         | Library form | Fields |\n|---|---|\n| `undo` with `x` | `x` |\n\n\
         ## Elsewhere\n\n| Command | Fields |\n|---|---|\n| `redo` | none |\n| `redo` | again |\n",
    )];
    let reference = Reference::parse(files);
    let rows = |name: &str| -> usize {
        reference
            .row_lines("command", name)
            .iter()
            .map(|(_, rows)| rows.len())
            .sum()
    };
    assert_eq!(rows("undo"), 1);
    assert_eq!(rows("redo"), 2);
    let listing: Vec<&Heading> = reference
        .sections()
        .filter(|heading| listed(&heading.title).contains(&"fillet".to_owned()))
        .collect();
    assert_eq!(listing.len(), 2);
    assert!(listing[0].line < listing[1].line && listing[1].line < listing[0].end);
}

/// mitcad#7436: a lookup by the names read once finds the rows and the
/// blocks a reading of every line finds: a name in two code spans of a
/// line or between two of them, a kind and name in one cell, an example
/// with and without a space, and one only in prose.
#[test]
fn a_lookup_finds_what_a_reading_of_every_line_does() {
    let files: &[(&'static str, &str)] = &[(
        "core.md",
        "# Core\n\n## Commands\n\n| Command | Fields |\n|---|---|\n| `undo`, `redo` | none |\n\n\
         | Form | Fields |\n|---|---|\n| command `undo` | `x` |\n| `redo` | none |\n\n\
         `undo` steps back, `redo`forward`x`.\n\n\
         ```json\n{\"cmd\": \"undo\"}\n{\"query\":\"bodies\"}\n```\n\n\
         Ask `{\"query\": \"loops\", \"id\": 1}`.\n",
    )];
    let reference = Reference::parse(files);
    for kind in ["command", "query"] {
        for name in ["undo", "redo", "forward", "x", "bodies", "loops", "none"] {
            assert_eq!(
                reference.row_lines(kind, name),
                reference.scan_rows(kind, name),
                "{kind} {name}"
            );
            assert_eq!(
                reference.naming(kind, name),
                reference.scan_naming(kind, name),
                "{kind} {name}"
            );
        }
    }
    assert_eq!(reference.row_lines("command", "undo").len(), 2);
    assert_eq!(reference.row_lines("command", "redo").len(), 1);
    assert_eq!(reference.naming("query", "bodies").len(), 1);
    assert_eq!(reference.naming("query", "loops").len(), 1);
}
