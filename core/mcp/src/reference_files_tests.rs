// SPDX-License-Identifier: MIT
//! The reference in topic files (mitcad#5291): a heading with a row in the
//! move's manifest is in its row's topic, every link to the reference
//! resolves (the old files `commands*.md` are gone since mitcad#5290, so a
//! link to them never does), every section the tools' descriptions name
//! exists, and no heading or text of the reference names a ticket.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// The move's manifest: the headings of the old files and their topics
/// (`tools/reference-move/manifest.tsv`). A heading written in a topic file
/// has no row (mitcad#6632).
const MANIFEST: &str = include_str!("../../../tools/reference-move/manifest.tsv");
/// The topic files in order (`tools/reference-move/topics.tsv`).
const TOPICS: &str = include_str!("../../../tools/reference-move/topics.tsv");
/// The old files of the reference, gone since its rewrite (mitcad#5290).
const OLD_FILES: &[&str] = &["commands.md", "commands-2.md", "commands-3.md"];

/// What to run when an old file or a link to one is back.
const RUN_MOVE: &str =
    "run `python3 -I tools/reference-move/move.py`; add the heading to manifest.tsv";

/// The repository's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A Markdown text's headings outside code blocks: (level, title).
fn headings(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let level = line.bytes().take_while(|byte| *byte == b'#').count();
        if (1..=6).contains(&level) && line[level..].starts_with(' ') {
            out.push((level, line[level..].trim().to_owned()));
        }
    }
    out
}

/// A heading's anchor as GitHub makes it.
fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() || c == '-' || c == '_' {
            out.push(c);
        } else if c == ' ' {
            out.push('-');
        }
    }
    out
}

/// The anchors of a Markdown text's headings: `-1`, `-2` after the first
/// of a kind.
fn anchors(text: &str) -> BTreeSet<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = BTreeSet::new();
    for (_, title) in headings(text) {
        let base = slug(&title);
        let count = counts.entry(base.clone()).or_insert(0);
        out.insert(if *count == 0 {
            base
        } else {
            format!("{base}-{count}")
        });
        *count += 1;
    }
    out
}

/// A manifest's rows: (heading, level) -> the topics that have it.
fn manifest(text: &str) -> BTreeMap<(String, usize), BTreeSet<String>> {
    let mut rows: BTreeMap<(String, usize), BTreeSet<String>> = BTreeMap::new();
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        if let &[_, _, level, topic, _, heading] = fields.as_slice() {
            rows.entry((heading.to_owned(), level.parse().unwrap_or(0)))
                .or_default()
                .insert(topic.to_owned());
        }
    }
    rows
}

#[test]
fn the_topic_files_are_those_of_the_topic_list() {
    let listed: Vec<String> = TOPICS
        .lines()
        .skip(1)
        .filter_map(|line| line.split('\t').next())
        .filter(|topic| !topic.is_empty())
        .map(|topic| format!("{topic}.md"))
        .collect();
    let embedded: Vec<String> = REFERENCE_FILES
        .iter()
        .map(|(file, _)| (*file).to_owned())
        .collect();
    assert_eq!(embedded, listed, "REFERENCE_FILES and topics.tsv");
    let folder = root().join("core/model-api/src/reference");
    let mut found: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".md") && name != "README.md")
        .collect();
    found.sort();
    let mut expected = listed;
    expected.sort();
    assert_eq!(found, expected, "the topic files in {}", folder.display());
}

/// The headings of the topic files (name, text) that a manifest's rows have
/// in another topic only. A heading without a row is a new one: no fault.
fn headings_of_other_topics(manifest_text: &str, files: &[(&str, &str)]) -> Vec<String> {
    let rows = manifest(manifest_text);
    let mut misplaced = Vec::new();
    for (file, text) in files {
        let topic = file.trim_end_matches(".md");
        let lines: Vec<&str> = text.lines().collect();
        let mut fenced = false;
        for (i, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            let level = line.bytes().take_while(|byte| *byte == b'#').count();
            // The topic files' own titles are not the old files'.
            if fenced || !(2..=6).contains(&level) || !line[level..].starts_with(' ') {
                continue;
            }
            let title = line[level..].trim().to_owned();
            let Some(topics) = rows.get(&(title, level)) else {
                continue;
            };
            // A context heading: another topic's section heading before
            // a subsection of it, with no text of its own.
            let context = lines[i + 1..]
                .iter()
                .find(|next| !next.trim().is_empty())
                .is_some_and(|next| next.starts_with(&format!("{} ", "#".repeat(level + 1))));
            if !topics.contains(topic) && !context {
                misplaced.push(format!("{file}: {line} (the manifest's topic: {topics:?})"));
            }
        }
    }
    misplaced
}

#[test]
fn every_heading_with_a_row_is_in_its_topic() {
    assert!(manifest(MANIFEST).len() > 1000, "the manifest's rows");
    let misplaced = headings_of_other_topics(MANIFEST, REFERENCE_FILES);
    assert!(
        misplaced.is_empty(),
        "headings that tools/reference-move/manifest.tsv has in another topic (move the section to \
         that topic's file; a new section gets a heading of its own):\n{}",
        misplaced.join("\n")
    );
}

#[test]
fn a_new_heading_needs_no_row_and_a_row_of_another_topic_is_found() {
    let rows = "source\toccurrence\tlevel\ttopic\tby\theading\n\
                commands.md\t1\t2\tcore\tscript\tCommands\n\
                commands.md\t1\t3\tcore\tscript\tValues\n\
                commands.md\t1\t3\tsolids\tscript\textrude\n";
    let core = "# Core\n\n## Commands\n\nText.\n\n### Values\n\nText.\n\n\
                ## A new section\n\nText.\n\n#### Values\n\nText.\n";
    // A context heading (## Commands before its subsection) and a heading
    // in a code block are no fault either.
    let solids = "# Solids\n\n## Commands\n\n### extrude\n\nText.\n\n\
                  ```markdown\n### Values\n```\n";
    let files = [("core.md", core), ("solids.md", solids)];
    assert_eq!(headings_of_other_topics(rows, &files), Vec::<String>::new());
    let moved = format!("{solids}\n### Values\n\nText.\n");
    let files = [("core.md", core), ("solids.md", moved.as_str())];
    assert_eq!(
        headings_of_other_topics(rows, &files),
        ["solids.md: ### Values (the manifest's topic: {\"core\"})"]
    );
}

#[test]
fn the_old_files_are_gone() {
    for file in OLD_FILES {
        let path = root().join("core/model-api/src").join(file);
        assert!(
            !path.exists(),
            "core/model-api/src/{file} is back (a merge of a branch that wrote to it): {RUN_MOVE}, \
             then `git rm core/model-api/src/{file}` (tools/reference-move/README.md)"
        );
    }
}

/// `path` with its `..` and `.` resolved.
fn normal_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// How many files or folders are read at a time. The tree has some 19000
/// text files, on the check nodes over a network file system: one after
/// another, each waited for the one before (mitcad#7436).
const READERS: usize = 12;

/// `work` of each item, in the items' order, on `READERS` threads.
fn side_by_side<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..READERS.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut own = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(at) else {
                            return own;
                        };
                        own.push((at, work(item)));
                    }
                })
            })
            .collect();
        readers
            .into_iter()
            .flat_map(|reader| reader.join().expect("a reader of the files"))
            .collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}

/// A folder's subfolders and its text files that may link to the
/// reference. The kinds come with the listing, without a look at each entry
/// (a symbolic link to a folder is not followed).
fn listed(folder: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    let Ok(entries) = std::fs::read_dir(folder) else {
        return (folders, files);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            folders.push(entry.path());
        } else if [
            ".md", ".rs", ".cpp", ".hpp", ".h", ".mm", ".py", ".sh", ".ps1", ".cmake", ".txt",
        ]
        .iter()
        .any(|suffix| name.ends_with(suffix))
        {
            files.push(entry.path());
        }
    }
    (folders, files)
}

/// The repository's text files that may link to the reference, sorted,
/// without the folders in `skip`.
fn text_files(root: &Path, skip: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut level = vec![root.to_owned()];
    while !level.is_empty() {
        let mut below = Vec::new();
        for (folders, files) in side_by_side(&level, |folder| listed(folder)) {
            below.extend(folders.into_iter().filter(|path| !skip.contains(path)));
            out.extend(files);
        }
        level = below;
    }
    out.sort();
    out
}

/// The text of a file under 4 MB.
fn small_text(file: &Path) -> Option<String> {
    let mut open = std::fs::File::open(file).ok()?;
    if open.metadata().ok()?.len() >= 4_000_000 {
        return None;
    }
    let mut text = String::new();
    open.read_to_string(&mut text).ok()?;
    Some(text)
}

/// The links of a text that may go to a heading of the reference or to one
/// of its old files.
fn reference_links(text: &str, in_reference: bool) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        rest = &rest[at + 2..];
        let end = rest
            .find(|c: char| c == ')' || c == '(' || c.is_whitespace())
            .unwrap_or(rest.len());
        let url = &rest[..end];
        let (target, anchor) = url.split_once('#').unwrap_or((url, ""));
        let name = target.rsplit('/').next().unwrap_or(target);
        let old = OLD_FILES.contains(&name);
        // A link to a whole file: only one to an old file, which is gone.
        if anchor.is_empty() && !old {
            continue;
        }
        let topic = target.ends_with(".md")
            && (target.contains("reference/") || (in_reference && !target.contains('/')));
        if old || topic || (target.is_empty() && in_reference) {
            links.push(url.to_owned());
        }
    }
    links
}

#[test]
fn every_link_to_a_heading_of_the_reference_resolves() {
    let root = normal_path(&root());
    let source = root.join("core/model-api/src");
    let reference = source.join("reference");
    // Build output and the code of others.
    let skip = [root.join("build"), root.join("third_party")];
    let files = text_files(&root, &skip);
    let links = side_by_side(&files, |file| {
        let in_reference = file.parent() == Some(reference.as_path());
        small_text(file).map_or_else(Vec::new, |text| reference_links(&text, in_reference))
    });
    let mut known: BTreeMap<PathBuf, Option<BTreeSet<String>>> = BTreeMap::new();
    let mut broken = Vec::new();
    let mut checked = 0;
    for (file, urls) in files.iter().zip(&links) {
        for url in urls {
            let url = url.as_str();
            let (target, anchor) = url.split_once('#').unwrap_or((url, ""));
            let path = if target.is_empty() {
                file.clone()
            } else {
                normal_path(&file.parent().unwrap_or(&root).join(target))
            };
            if !path.starts_with(&source) {
                continue;
            }
            checked += 1;
            let headings = known.entry(path.clone()).or_insert_with(|| {
                std::fs::read_to_string(&path)
                    .ok()
                    .map(|text| anchors(&text))
            });
            if !headings
                .as_ref()
                .is_some_and(|headings| headings.contains(anchor))
            {
                let shown = file.strip_prefix(&root).unwrap_or(file).display();
                broken.push(format!("{shown}: {url}"));
            }
        }
    }
    assert!(
        checked > 1000,
        "only {checked} links to the reference found"
    );
    assert!(
        broken.is_empty(),
        "links to headings the reference does not have (a link to an old file `commands*.md`, gone: \
         {RUN_MOVE}, which rewrites it to the section's topic file; a heading renamed: its links \
         too):\n{}",
        broken.join("\n")
    );
}

/// The section names of `model_reference {"section": …}` in a source
/// text: escaped in a string (`{\"section\": \"Joints\"}`) or not.
fn section_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (key, quote) in [("\\\"section\\\": \\\"", "\\\""), ("\"section\": \"", "\"")] {
        let mut rest = text;
        while let Some(at) = rest.find(key) {
            rest = &rest[at + key.len()..];
            if let Some(end) = rest.find(quote) {
                let name = &rest[..end];
                if !name.contains('{') && !name.contains('\\') {
                    names.push(name.to_owned());
                }
            }
        }
    }
    names
}

#[test]
fn every_section_the_tools_name_exists() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![source.join("catalog.rs")];
    for entry in std::fs::read_dir(source.join("schemas")).unwrap().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "rs") {
            files.push(entry.path());
        }
    }
    files.push(source.join("schemas.rs"));
    let mut names = BTreeSet::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        names.extend(section_names(&text));
    }
    assert!(names.len() > 30, "{names:?}");
    let vocabulary = Vocabulary::default();
    let missing: Vec<&String> = names
        .iter()
        .filter(|name| reference::answer(&json!({"section": name}), &vocabulary).is_err())
        .collect();
    assert!(
        missing.is_empty(),
        "model_reference sections the reference does not have: {missing:?}"
    );
}
