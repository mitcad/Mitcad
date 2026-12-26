<!-- SPDX-License-Identifier: MIT -->
# Moving the API reference into topic files

The model API reference was one text in three files,
`core/model-api/src/commands.md`, `commands-3.md` and `commands-2.md` (read
in that order). mitcad#5291 moves it, section by section and verbatim,
into topic files `core/model-api/src/reference/<topic>.md`; the rewrite of
each topic into one entry per command, query and feature type follows in
the topics' own tickets (mitcad#5290). The scripts run as files, never
inline:

```bash
python3 -I tools/reference-move/map.py --ref <git ref>   # the manifest and owners.tsv
python3 -I tools/reference-move/move.py                   # the move
```

## The files

| File | What it is |
|---|---|
| `topics.tsv` | The topics in order: each one's file name, title and what it holds. `core/mcp/src/lib.rs` embeds the topic files in this order (`REFERENCE_FILES`); a test checks that they agree. |
| `manifest.tsv` | Every heading of the old files: its old file, its occurrence among the headings of its title there, its level, its topic, who chose the topic (`script`, `sonnet`, `hand`) and the heading. A test checks that a heading of the topic files that has a row (its title and level) is in the row's topic. A heading written in a topic file gets no row (mitcad#6632). |
| `drop-topic-rows.py` | Drops the rows with the source `-`, the copies of headings written in topic files that the manifest held before mitcad#6632. Run it again when a merge of an older branch brought some back. |
| `owners.tsv` | For each name an external client may use (command, query, feature type): the topic that owns it and every section, in any topic, that names it (`how`: table `row`, a `heading` that lists it, an `example`, or `prose`). The topics' rewrites read their names' fragments from it. |
| `anchors.tsv` | Each old heading's anchor and its topic file's anchor, for rewriting links to the old files. |
| `citations.tsv` | Mentions of the old files whose topic was chosen by hand: a file, a text of the mention's line, the topic. |
| `reflib.py`, `names.py` | The parts the scripts share: the old files, headings and anchors as GitHub makes them; the API's names (`core/model-api/src/classes.rs`, the feature types' `TYPE`). |
| `map.py` | Maps each old heading to a topic: a `##` section goes whole to one topic; the subsections of `Feature definitions`, `Commands`, `Queries` and `Sketch commands` each get one. The names a section's tables and examples use, and the words of its heading, decide; where they disagree it writes `?`, for classifying by hand (`--leftovers FILE`). |
| `move.py` | The move (below). |

## What `move.py` does

- With whole old files (the first run, or `--rebuild REF`, which reads
  them from git REF): writes every topic file from scratch, in the order
  of the old reference, and leaves each old file as a stub (its title and
  a line saying where the reference is). A subsection whose section is in
  another topic gets that section's heading line before it (a context
  heading: `## Feature definitions` before `### fillet`), so that it keeps
  its place.
- With stubs: moves the sections after a stub (a branch made before the
  move appended them, and its merge kept both) to the end of their topic
  files, and leaves the stub alone again. Their headings need rows in
  `manifest.tsv` first; the script says which.
- Rewrites the links in the moved text (to a heading: its topic file and
  anchor; to another file: one folder further up), then the links and
  mentions of the old files in the rest of the repository: a link to a
  heading goes to its topic file's heading, a link to a file to
  `reference/README.md`, a mention that names a section
  (`commands.md, "Joints"`) to that section's topic file, one that does
  not to the topic of the API names quoted near it, else to
  `reference/README.md`. `build/reference-move/` lists the mentions sent
  to the index and those placed by names.
- Its own check: the sorted lines that are not blank of the moved text
  equal those of the topic files, apart from link targets, the topic
  files' headers and the context headings. A failure stops it.

## Keeping up with `dev`

- Before the branch goes into a bundle: merge `origin/dev`; in a conflict
  in an old file take the stub (`git checkout --ours`), then run
  `python3 -I tools/reference-move/move.py --rebuild origin/dev` (it
  writes the topic files again from `dev`'s whole old files, so sections
  `dev` added or changed there come along) and commit.
- After the move is in `dev`, the topic files are edited by hand: never
  run `--rebuild` again. A branch made before the move that appended a
  section to an old file fails `core.mcp`'s test that the old files are
  gone after its merge; its worker runs
  `python3 -I tools/reference-move/move.py`. A branch that changed
  existing text in an old file makes the change again in the topic file.

## After the rewrite

The rewrite (mitcad#5290) removed the three old files. A missing old file
reads as its stub, so `move.py` without `--rebuild` has nothing to move
and still rewrites the links and mentions of the old files that a merged
branch brought in (`anchors.tsv` keeps each old heading's place as the
move made it; headings renamed since are found by the link test). A merge
that brings an old file back (a modify/delete conflict: keep the branch's
file) holds the sections the branch appended: `move.py` moves them to
their topic files, and the file is removed again with `git rm`.
