# Documents, files and version history

The model API reference of design files, saving, version history, projects, remote repositories, edit locks, live updates and undo. [README.md](README.md) lists every topic file.

## Commands

### Undo, revisions and the saved state

A command that changes the design is one undo step, each command of an
array its own ([Commands](core.md#commands)); the commands that make no
step say so. Undo and redo walk these steps; a caller merges the steps of
one action into one, and a frontend keeps a checkpoint while a command is
in progress.

| Command | Fields | Result |
|---|---|---|
| `undo` | optional `keep_redo` (default true) | `label`: the label of the step taken back, or null when there is none. The state before the step becomes the state again and the step goes on the redo stack. With `keep_redo: false` the step is dropped instead of kept for `redo`, and the redo steps already there stay: an action taken back as if it had not been made (the Browser's eye swipe cancelled with Esc) |
| `redo` | | `label`: the label of the step brought back, or null when there is none. The step's state becomes the state again and the state it replaces goes back on the undo stack |
| `merge_undo` | `depth` (the undo depth before the action, at most the current depth), `label`; optional `sketch_steps` (default true) | `undo_depth`. The undo steps after `depth` become one step named `label`, and the redo steps are dropped; with no step after `depth` nothing changes. The state and its revision stay, unless the merge drops a parameter that a deletion among the steps left (below). Unless `sketch_steps` is false, the sketch work steps the merged commands recorded become one per sketch ([The work steps of a sketch](sketch-geometry.md#the-work-steps-of-a-sketch)); `false` leaves them as recorded (a whole sketch edit of several tools, at Finish Sketch or Cancel Sketch, keeps a work step per tool). A `depth` past the last step is refused: `undo depth 5 is past the last step (3)` |
| `begin_command` | | `token`: an opaque string naming a checkpoint of the current definition, its revision, the saved state and both undo and redo stacks. Refused while another checkpoint is active |
| `restore_command` | `token` | the checkpoint restored after its state computes; the token stays valid for retries. A stale or unknown token is refused |
| `discard_command` | `token` | the checkpoint released, the definition and the undo and redo stacks unchanged. A stale or unknown token is refused |
| `mark_saved` | optional `names_replaced` (default false) | `revision`; the definition state is the design file's (saved or opened). No undo step, nothing recomputed. With `names_replaced: true` it is the state an opening left, in which names of linked designs took the place of names of the file (`update_links`' [`names_replaced`](linked-designs.md#linked-designs-read-again-while-open)): it stays `modified`, and the `document` query says `names_replaced: true` until the next change or save |

**Undo and redo:**

- They restore the whole definition (parameters, timeline, marker, body
  names) with its revision. A step that changes nothing evaluation reads
  (a rename, an activation, an empty component made) keeps the results;
  another evaluates its timeline from the first feature that changed, the
  features before it keeping their results.
- The library files a step's command wrote are restored with it (undo
  writes them back as they were, redo as the command left them). A file
  that cannot be written leaves the step where it was, and the command
  fails with the error.
- The components' Assembly Pose of the session belongs to no step: undo
  and redo leave it as it is ([Assembly Pose](assemblies.md)).
- A step whose state cannot be computed (an error, or a cancel: `the
  computation was canceled`) leaves the design and both stacks as they
  were, and the command fails with the error
  ([Progress and cancellation](core.md#progress-and-cancellation)).
  `Document::undo` and `redo`, for callers without a monitor, give None
  for a step that is refused or fails; `try_undo`, `try_redo` and the
  commands give the error.
- **Under a project's enforced design policy**
  ([Design policy](core.md#design-policy)), a step that changes the root's
  policy is held by the same rule as a change: a step whose root would
  not fit, would not be at least as strict as the current root and would
  not be nearer to the allowed presets is refused, the design and both
  stacks staying as they are: `The project's design policy allows only
  designs of the Assembly or Component presets: undoing this step would
  allow sketches in the root, which the Assembly preset does not.`
  (`redoing this step` for a redo; with `This design does not match the
  policy yet, so only steps toward it or back to how it was are taken.`
  for a design that does not match). A design that did not match from
  the start may go back to how it was: the document keeps the root's
  policy it had when it came under the policy
  (`Document::set_project_policy`; the same policy given again keeps it, a
  changed one or none starts again from the root as it is), and a step to
  a root within that one is taken. Steps toward the policy and steps that
  leave the root's policy alone are taken; outside a project, under a
  soft policy and while an importer suspends the checks nothing is held
  (`Document::project_history_refusal`, `ProjectPolicy::history_refusal`).
  Tests: `project_policy_5176_tests` (`model-tests/assembly`: an undo and
  a redo refused where they would loosen an enforced root and taken
  otherwise, a design that did not match going back to how it was, soft
  and no policy).
- While a design is edited in place, undo and redo take only the steps
  made in the mode: the design's earlier steps are not taken (`label`
  null) and come back when the mode ends ([Edit in Place](linked-designs.md)).
- The `document` query ([Queries](core.md#queries)) gives the labels of
  the steps `undo` and `redo` would take (`undo`, `redo`; null for none,
  and while a design is edited in place for a step made before the mode),
  `redo_revision` (the revision of the state `redo` brings back, which no
  other state had: it tells two redo steps with the same label apart) and
  `undo_depth` (the number of undo steps). `pose_undo` and `pose_redo` tell
  of a drag's pose that the application's Undo or Redo takes first
  ([The history of drag poses](assemblies.md#the-history-of-drag-poses)).
- Over MCP, `undo` and `redo` run alone, not in a `model_command` array.

**Merging steps.** One user action is often several commands (a rectangle
snapped to the origin is `sketch.add_point`, `sketch.rectangle` and a
`coincident` constraint; a drag a `sketch.drag` per mouse move). The
caller reads `undo_depth` (`document` query) before the action, runs its
commands and merges them with `merge_undo`, or undoes back to that depth
to take the action back. The library files the merged steps wrote go
with the merged step. MCP's live server makes each `model_command` call
one undo step by itself. Features that several of the merged steps deleted
(the selected features deleted together, a command each) went together:
the own parameter of one that a step left as a user parameter only because
a feature deleted by a later step used it goes at the merge, and the state
gets a new revision then.

**Command checkpoints.** An asynchronous frontend begins one checkpoint
before temporary marker moves or applied sketch previews. Cancel restores
and then discards it; accept discards it. Restore brings back the exact
redo stack there was, also when a command completed before the cancel
reached the worker. A failed or cancelled restore changes nothing and
keeps the token for a retry. Only one checkpoint may be active per
document. Tokens and the revision numbers given out meanwhile are never
used again. Checkpoints are session state, absent from saved designs;
finish the command before marking a saved file or replacing the document.

**Revisions and the saved state:**

- Every accepted command gives the state a new revision, also one that
  recomputes nothing (a rename, a named view); a rejected command, a
  command that changes nothing, a recompute and a preview keep it. Undo
  and redo take back the revision of the state they restore, so undoing
  to the saved state is unmodified again; `merge_undo` keeps the current
  revision, unless it drops such a parameter. A new command after undo
  gets a new revision even when it makes the same definition.
  `update_links` gives a new revision when it takes new bodies (no undo
  step).
- A new document is not `modified`. A design file read
  (`Document::from_json`, the bridge's `load_document`) is modified until
  `mark_saved`, because it need not be the file it will be saved to (an
  imported design, recovered work). Saving (`to_json`) does not mark it
  saved by itself.
- A design that only its opening changed (`Document::mark_opened`,
  `Document::only_opening_changed`: `mark_saved` with `names_replaced`)
  is `modified`, as its file has the old names. Nobody edited it, and
  opening the file again changes it the same way. An undo back to that
  state is so again, and `changes_since_saved` counts the steps from it.
- `Document::to_json_with_marker(marker)` (bridge `to_json_with_marker`)
  writes the design file with another marker without changing the
  document (autosave while an edit has rolled the timeline back).
- Classes ([Classes of commands and queries](core.md#classes-of-commands-and-queries)):
  `undo`, `redo` and `merge_undo` are model commands; `undo` or `redo` is
  file IO when the state it restores has a sketch text whose font file
  is not stored in the design (computing it reads the font). `mark_saved`
  is file IO; `begin_command`, `restore_command` and `discard_command`
  are internal (the application's own).

## Releases of designs

A saved version of a design marked as a release: the known production
state, while work on the design goes on. Releases belong to the version
history ([Version history](#version-history)); the model only
shows the name it is given.

**Version history commands** (a `Project`'s `command`, not document
commands):

| Command | Fields | Result |
|---|---|---|
| `releases` | `path` | `path` (relative), `releases` in the order they became current (the current one last): `id` (12 hex digits, persistent), `name`, `version` (its id in the current history) and `number` (v1 the oldest), `path` (the design's path in that version), `blob`, `marked_by` (`Name <email>`), `marked` and `current_since` (seconds, UTC), `current`; `current` (the current release's id or null) |
| `release_of` | `path`, `rev` (optional) | `path`, `release`: the design's release whose design file is the content of version `rev`, or of the file in the folder without `rev` (the current one among several), as `releases` lists it; null for content no release has. A released version that was restored keeps its release, also when the numbers its next parameter, feature, occurrence and component take were raised |
| `mark_release` | `path`, `rev`, `name` (optional: the next free `R<n>` of the design), `author`, `fallback_author` | `release` (as `releases` lists it), `created` (false: the version's own release made current again, its name kept, or current already), `commit` (the version recorded, null when nothing changed), `warnings`, `path` |

- A release is one file in the project's history,
  `.mitcad/releases/<id>.json` (`format` `mitcad-release`, `version` 1,
  `id`, `name`, `commit`, `path`, `blob`, `marked_by`, `marked`,
  `current_since`, `sequence`), recorded by `mark_release` as a version of
  its own (`Release R1 of part.mitcad (abc1234)`, `Make release R1 of
  part.mitcad current (abc1234)`). The design file and its versions do not
  change, so Version History's numbers and comparisons stay as they were.
  One file per release: two working copies that mark releases meanwhile
  bring new files to a sync, never a conflict.
- A design's releases are those whose commit and path are a version of
  its history (`history`, which follows renames and moves within the
  project), else whose path and blob are (a version a sync replayed under
  another id). Each design has its own; the next offered name counts the
  design's `R<n>` names.
- The current release is the one with the highest `sequence` (one more
  than every release of the project had when it was marked), then
  `current_since`, then `id`.
- Refused, with the reason in words: a `rev` that is not one of the
  design's versions, a version that deleted the design, a name that is
  empty, longer than 40 characters or of several lines, a name another
  release of the design has (letter case aside), and a repository whose
  HEAD is detached or that has a merge or rebase in progress.

**Document command** `set_version_release` {`release`: a name, or null}
(class file IO, as `mark_saved`): binds the release to the definition
state when the document has no unsaved changes (`is_modified` false) or
none but its opening's (`only_opening_changed`),
else clears it; answers `release` (the one kept, or null) and `changed`.
No undo step, nothing saved. `Document::version_release` gives it only for
that revision: any change shows none (an undo back to that very state
shows it again). The title block name `{release}` (`drawing_templates.rs`)
is that name, empty without one; the built-in templates have no such
field, and the drawing's `{revision}` and revision table are apart from
it. The application gives it after opening and saving a design in a
project (the folder's file's `release_of`) and for a version opened from
Version History (that version's).

Rust: `ProjectRepo::release_records`, `releases`, `release_of`,
`mark_release` (`mitcad_vcs::releases`: `ReleaseRecord`,
`DesignRelease`, `MarkOutcome`, `RELEASES_DIR`), `Document::set_version_release`,
`Document::version_release`.

Tests: `core/vcs/src/tests/releases_3548.rs` (ctest `core.vcs`: v1 marked
while v2 is the working version, kept through v3 and reopening, v3 marked,
v1 made current again; a move within the project and two designs; names
and refusals; the JSON and text answers; a second working copy after a
sync, a release of a replayed version), `core/model-tests/drawing/src/release_field_3548_tests.rs`
(the field on the sheet and in SVG and DXF exports, blank with unsaved
changes, after a change and when cleared, beside the revision),
`tools/ui-release-test.sh`.

## Save targets with a shared source

The design presets and the explicit source saves (File > New Design,
`new_design_document_from_preset`, `finish_edit_in_place`'s `discard`
and `keep_pending`, the holder's Save writing the holder only) on a
source shared by two assemblies, as the tests below check them:

- **Holder operations.** An Assembly preset places a linked slide twice,
  moves one placement to another row (`set_component_parameters` with
  `occurrence`) and drives the other's slider (`drive_joint` with
  `occurrence`). Saving it leaves the slide's file byte for byte as it was;
  reopened, both placements, the root's policy and a second assembly that
  links the slide read back as they were made.
- **Machining one placement.** The Assembly preset's root refuses a sketch
  until `set_policy` allows sketches and features; the assembly cut then
  machines one placement only, the permission is saved with the assembly,
  and the part's file and another assembly that links it have no cut.
- **Edit in Place on a configured link** is refused for a configured flat
  component and for the root of a configured linked subassembly: "<name>
  is linked with options; change the placement options, or open the shared
  source design". Neither representation reaches a source save.
- **Write access revoked while editing in place.** The source's save is
  refused ("cannot write …") and its file stays as it was; Finish is refused
  while edits are pending; `keep_pending` ends the mode with the edits still
  in the source's document; the holder's Save writes the holder only.

**Save Component as Design** brings along the parameters that the options
of a design linked with its components and options
([Linked designs](linked-designs.md)) inside the component are bound to
(`TreeOptions::parameters`, read by `copy_parameters` in
`core/model/src/document/copy.rs` with the other expressions of the copy),
so the new design reads its link in those values. The new design is empty
before the copy, so the parameters keep their names and the bindings stay
as they were written. The parameters and tables that the formulas of equation
curves name, a sketch's and a 3D Equation Curve's, come along the same way
(`copied_equation_curves_6905_tests` of the model assembly tests). The curves
keep the units their formulas were written in, here as in a copy into a
design with other units (`expression_units`, [Equation curves in a
sketch](sketch-geometry.md#equation-curves-in-a-sketch)).

Tests: `save_targets_2781_tests` (model links tests) and
`read_only_c_refuses_its_save_in_place_and_on_its_own_and_keeps_the_edits`
(`save_targets_4278_tests` of the model api tests).

## Links as saved, script step answers

`mitcad-cli info` and `mitcad-cli run --open` open a design as the
application does: the linked components read their files again
(`update_links` with the design's folder as `base`), so a component
whose file changed takes it, with a warning "… is updated from …", before
`run`'s script and its `--query`; that is the default. With
`--keep-links` the opening leaves the links as the design saved them;
the rest of the opening (recompute, BUILD connectors, the result store)
is the same. The design then answers what is pending:

- the `links` query says `"changed": true` for a linked file that
  changed since the design was saved;
- `link_update_preview` lists the components it would update in
  `updated`, with the items it would leave broken in `broken`;
- `update_link` with `"hold_if_breaking": true` holds an update that
  would leave items broken (`"held": true`, the design unchanged);
- `--save` writes the design as saved plus what the script changed.

`mitcad-cli run --answers <answers.json>` writes each script step's
answer to the file, in the order of the steps, as a JSON array: a
command's result (as `run_command` gives it), a preview step's report, a
query step's answer, `null` for a comment or an expectation. A script that fails at a step
writes no file. `run`'s report (text or `--json`) is the same with or
without it.

```sh
mitcad-cli run empty.json --open asm.mitcad --keep-links --query preview.json answer.json
# answer.json: {"updated": ["C1"], "broken": [], "messages": [...], "layers_left_out": []}
mitcad-cli run hold.json --open asm.mitcad --keep-links --answers answers.json
# hold.json: [{"cmd": "update_link", "component": "Part", "hold_if_breaking": true}]
# answers.json: [{"updated": ["C1"], "held": true, "broken": [{"kind": "joint", ...}], ...}]
```

`--keep-links` and `--answers` are `mitcad-cli`'s only: the application's
opening follows the links, and MCP does not run these file reads.

Code: `tools/cli/import.cpp` (`open_document`, `follow_links`),
`tools/cli/main.cpp` (`info_or_run`), `core/ffi/src/lib.rs`
(`run_script_answers`), `core/model-api/src/script.rs`
(`ScriptApi::run_script_steps`). Test: `cli.link_update_pending`
(`tools/cli/link-update-pending-test.py`: a linked box made taller beside
the design, and a linked box whose hole a joint uses losing the hole).

## Files and version history

### Design files

A design is one `.mitcad` file. The file format (version 2, a
single-file design; version 3, a design in a project; the B-rep store,
what is hidden or shown) is in
[docs/architecture.md](../../../../docs/architecture.md#design-file).
What callers see:

- In a project (a folder with `.mitcad/project.json`, the nearest one
  above the file) a base feature body's `brep` refers to its data in the
  project's store: `{"format": "occt", "compression": "zlib", "size":
  6146, "sha256": "3fa9…e1"}`, the data in `.mitcad/brep/3f/3fa9…e1.brep.zlib`.
  A `brep` with `sha256` in a command is such a reference too.
- A reference whose data is missing or damaged stays a reference: its
  base feature fails (`body 0: its B-rep data … is missing from the
  project store (.mitcad/brep)`) and the `document` query's `warnings`
  say so. Saving a document with an unresolved reference keeps it, so
  even a single-file design is then version 3.
- Sizes are checked before data is inflated: a `brep`
  whose `size` is above 512 MiB, or more than 64 times its zlib data
  plus 1 MiB, does not load (`B-rep size … is too large …`), nor does a
  file whose B-rep data adds up to more than 2 GiB; a store file of
  such a size is damaged (`the file … is damaged: its declared size is
  …`). A library source's design in the store that decodes to more than
  its limit leaves the source a reference with the warning
  `library_sources[0] (S1): the file … is damaged: it decodes to more
  than … bytes`.
- What is hidden or shown (`display`) is in the design file, versioned
  with it in a project. Only what is isolated is per user in
  a project: `.mitcad/local/display/<path in the project>.json`
  (`{"format": "mitcad-local", "version": 1, "display": {"isolated":
  [...]}}`). MitCad before that kept the whole display there: a design
  without `display` takes it from there when it is opened, not modified by
  that, and its next save writes it into the design; one with `display`,
  also an empty one, takes only `isolated`.

No JSON commands; Rust and the bridge (names in brackets):

| Function | Meaning |
|---|---|
| `Document::save_file(path, format)` (`save_design(path, "auto" \| "single" \| "project")`) | auto is version 3 in a project and version 2 (a single-file design) elsewhere; "project" is version 3, the path in a project; returns the text written |
| `Document::load_design(path)`, `from_json_at(json, path)` (`load_design`, `load_document_at`) | read a design file resolving its project's store |
| `from_json_in(json, store)`, `to_project_json(store)` | with any `BlobStore` |
| `Project::find`, `open`, `init` (`init_project(dir)`) | `init` writes the marker, `.gitattributes` and `.gitignore` |
| `load_warnings` (bridge) | what loading changed |
| `to_json` | always the single-file design (autosave, the import's process) |
| `find_project(path)` (bridge) | the folder of the project a file is in, or `""` |

`mitcad-cli project init <folder> [--author A] [--no-history]` and
`mitcad-cli convert <in> <out> [--format v2|v3|auto]`; `--save` of the
other commands writes as auto does. Tests:
`core/model/src/file/project_tests.rs`, ctest `cli.project_v3`
(`tools/cli/project-test.cmake`).

### Version history

A project whose folder is the root of a git repository records versions
(`core/vcs`, `mitcad-vcs`, with gitoxide); MitCad commits only to such a
repository. How versions are built:
[docs/architecture.md](../../../../docs/architecture.md#version-history).
These are not document commands:

- The bridge's `open_project(path)` (a file, which need not exist, or the
  project's folder; the error says why there is no history) gives a
  `Project` whose `command(json)` answers in JSON and `command_text(json)`
  in text. A `Project` is used by one thread at a time.
- `init_project_history(dir, author)` makes a project with history (the
  marker, `.gitattributes`, `.gitignore`, `git init` with the branch
  `main` unless the folder is a repository's root, and a first version;
  `author` `"Name <email>"` or `""` for git's configured one) and returns
  `{"root", "branch", "commit", "written", ...}`.
- `create_project_repository(dir)` makes the folder a project with a git
  repository (`main`) but no version yet, so that the author git's
  configuration gives there can be shown before `init_project_history`
  records the first version.
- `git_repository_root(path)`: the work tree of the git repository a
  folder (which need not exist) is in, or `""`.
- `load_version(project, rev, path)` reads the design file currently at
  `path` as it was in a version (under the path it had there, through
  the renames its history follows), its B-rep data from that version's
  tree, as an untitled document (nothing computed, links not followed).
- Paths are file paths (absolute, or relative to the current folder) in
  the project. A version (`rev`) is a commit id, a unique prefix of one
  (4 or more hex digits) of a commit reachable from HEAD, `HEAD`, or
  `HEAD~n`; the full id of any other commit the repository has (a
  remote's version a fetch brought) is one too.

| Command | Fields | Result |
|---|---|---|
| `commit` | `paths` (the saved files; a missing one is removed), `message` (default `Save <paths>`), `author` (`"Name <email>"`, optional), `fallback_author` (used when neither `author` nor git's configuration gives one) | `commit` (id or null), `skipped` (why not: HEAD detached, a merge or rebase in progress), `written`, `removed`, `deleted` (B-rep files deleted from the folder), `warnings`, `files` |
| `history` | `path`, `summaries` (default false) | `path` (relative to the project), `versions`, newest first: `id`, `short_id`, `time` (seconds, UTC), `offset` (seconds), `date` (`2026-10-05 14:03:12 +0300`), `author` {`name`, `email`}, `summary`, `message` (without MitCad's trailers), `path` (in that version), `blob` (null: the version deleted it), `renamed_from`; with `summaries` also `changes` (below) |
| `read_version` | `path`, `rev` | `id`, `path`, `text` |
| `restore` | `path`, `rev`, `message` (default `Restore <path> from <id>`), `author`, `fallback_author` | as `commit`; the version is read under the path the file had there and written to its current path, with the B-rep files and the drawings' 2D drafting files it refers to that the project no longer has; its next parameter, feature, occurrence and component take no number that one of the design had before the restore (`next_parameter`, `next_feature`, `next_occurrence` and `next_component`), nothing else of it changes |
| `changes` | `from`, `to` (default HEAD) | `from`, `to` (ids), `changes`: `kind` (`added`, `deleted`, `modified`, `renamed`), `path`, `from` (renamed) |
| `diff` | `path`, `from`, `to` | see [Comparison of versions](#comparison-of-versions) |
| `status` | `path` | `path`, `head` and `file` (blob ids or null), `modified`, `renamed_from` (a design file not in HEAD whose content is that of a path of HEAD gone from the folder, renamed or moved outside MitCad; else null) |
| `follow_rename` | `path` | such a file takes what is isolated under the path it had along: `renamed_from` (null when not renamed), `display_moved` |
| `identity` | `fallback_author` (optional) | `name`, `email`: git's configured author, else the fallback; an error without either |
| `resolve` | `rev` | `id` |
| `info` | | `root`, `branch` (null when detached), `head` |

- A version holds only the given paths (as `git commit --only`), with the
  B-rep files their design files refer to, minus the B-rep files no
  design file of the version refers to (those leave the folder too
  unless a changed design file there refers to them; none is removed
  when a design file of the version cannot be read). The user's staged
  changes stay and `git status` is clean. Nothing changed: no commit.
- Messages get the trailers `Mitcad-Version` and `Mitcad-Format: 3`; the
  author is also the committer.
- The history lists the commits on HEAD's first-parent chain that changed
  the file (`git log --first-parent -- <path>`), following renames that
  kept the content.
- `summaries`: each version's `changes` is the summary of its comparison
  with the version after it in the list (the one before in time): `d3
  20 mm -> 25 mm, 1 feature modified`, `no changes` for a rename, null for
  the oldest and next to a version that deleted the file;
  `changes_error` when a version could not be read. Each version is read
  once from its blob (`ProjectRepo::summaries`), so callers ask for the
  plain list first.

Rust: `Document::changes_since_saved` (the `changes_since_saved` query),
`Project::move_local_state(from, to)` and `remove_local_state(file)` (what
the user isolated follows a renamed design file and goes with a
deleted one; a commit that removes a design file removes it),
`file::rename_retrying` (used by `write_atomically`: on Windows a rename
that fails with access denied or a sharing or lock violation is tried
again for up to 2 s, waiting 10 ms to 200 ms), `ProjectRepo::create`,
`follow_rename`, `mitcad_vcs::repository_root`.

`mitcad-cli history <file> [--json]`, `version save <files> [-m M]
[--author A]`, `version show <file> <rev> [--save out]`, `version changes
<file-or-folder> <rev> [<rev>]`, `version restore <file> <rev> [-m M]`.

Tests: `core/vcs/src/tests.rs` (ctest `core.vcs`, with the system's git
where installed; `a_project_is_created_before_its_first_version`,
`a_file_renamed_outside_mitcad_takes_its_display_state_along`,
`versions_summarise_their_changes_and_follow_renames`), ctest
`cli.version_history` (`tools/cli/history-test.cmake`),
`core/model-tests/api/src/api_tests.rs`
(`the_changes_since_saved_are_the_undo_steps_since`),
`core/model/src/file/project_tests.rs`
(`the_display_state_follows_a_renamed_file`,
`a_rename_is_tried_again_while_another_program_holds_the_file`),
`tools/ui-version-test.sh` and the Windows workflow test.

### Comparison of versions

What differs between two designs, `from` and `to` (two design files, two
versions, or a version and the open document), in the model's terms
(`core/model-diff/`, `mitcad_model_diff`). Both are snapshots of
whole documents; nothing is computed unless the geometry is asked for.

- **Parameters** by name: added, deleted, renamed (the same value slot of
  a feature uses the other name, or a user parameter has the same
  expression, unit and comment under another name), and changed
  expression, value (also one that follows other parameters), unit,
  comment, kind, owner, favourite. Expressions are compared with renamed
  references under their new names; a dimension name that went with a
  deleted feature and came again with a new one (`d6`) is two
  parameters.
- **Timeline** by feature uid: added, deleted, moved (the features
  outside a longest run that keeps its order in both), modified: the
  entry (name, suppressed, component, visible), the definition field by
  field in its file form (`extent.distance d3 -> d7`; lists of objects by
  their `id`, else index by index; B-rep data by SHA-256 and size) and
  the values of its parameter slots (`distance 10 mm -> 15 mm`). A
  sketch's entities, constraints and dimensions are compared by id:
  counts, added, deleted and changed ids, and the entities of which only
  the solved position or size changed (`moved`); where a dimension's
  value is shown is ignored.
- **Document:** `units.length`, `units.angle`, `marker` (`{"position",
  "after", "end"}`), `active_component`.
- **Components**, **occurrences** (placements as `moved by [x, y, z] mm
  and turned a deg`), **bodies** (names, visibility, material,
  appearance), **timeline groups**, **named views**, **analyses** and the
  sheet-metal **Flat Pattern** items by body uid (`Flat Pattern of Bracket`:
  fixed panel, orientation, viewed side and display choice).
- **CNC** (`core/model-diff/src/cam.rs`): the setups,
  operations and toolpath patterns, the machines with their tools, the
  nests, and the posts and tool holders the design keeps, by their ids (a
  machine by its name, a tool by its number, a pattern by its operations):
  added, deleted, renamed, moved in the order or to another setup, and
  changed field by field with the names the panels give the fields and the
  values in the design's unit (`Feed 800 mm/min -> 1000 mm/min`); a changed
  expression with the value it gives, as a feature's. What Generate and
  posting write is no change: the kept toolpaths and their fingerprints
  (`generated`), `posted` and `next_id`.
- **Geometry** (optional): the volume and area of each body at the
  marker of the two computed documents, and their sums.
- What is hidden or shown is one field change of `document`, `display`,
  whose text names what of it changed (`display: the folders' eyes, View ›
  Show`). Isolate is not compared (it is per user).

| Field | Content |
|---|---|
| `identical`, `summary` | nothing differs; one line, `d3 20 mm -> 25 mm, +1 feature, 2 features modified` |
| `document` | field changes: `field`, `from`, `to` (null: not there), `text` |
| `parameters` | `kind` (`added`, `deleted`, `modified`), `name`, `renamed_from`, `owner`, `owner_name`, `from` and `to` (`expression`, `unit`, `value`, `text`, `comment`, `kind`, `owner`, `published`, `type`, `group` when the parameter is in one), `fields` (what differs; `form`: its form fields), `text` |
| `features` | in `to`'s order, deleted ones where they were: `kind` (also `moved`), `uid`, `name`, `type`, `from_index`, `to_index`, `moved`, `fields` (field changes), `values` (`slot`, `label`, `from_parameter`, `to_parameter`, `from`, `to` in mm or rad, `from_text`, `to_text`, `text`), `sketch` (`entities`, `constraints`, `dimensions`: `from`, `to` counts and `added`, `deleted`, `modified` ids; `moved`), `text` |
| `components`, `occurrences`, `bodies`, `groups`, `views`, `analyses`, `appearances`, `flat_patterns` | `kind`, `uid` (not for groups, views and analyses; the body's for Flat Patterns), `name`, `fields`, `text` |
| `cam` | left out when nothing of the CAM differs: `setups` (in `to`'s order, deleted ones where they were), `machines`, `nests`, `posts` and `holders`. Each change: the item's id (`cam_setup`, `cam_operation`, `cam_pattern` with one of its operations' ids, `cam_machine` with its name, `cam_tool` with its number, `cam_nest`, `cam_post`, `cam_holder`), `kind` (also `moved`), `name`, `moved`, `place` (`added after Pocket 1`), `fields` (`field`, `label`, `from`, `to`, `from_text`, `to_text`, `text`), `items` (a setup's operations and patterns, a machine's tools), `text` |
| `geometry` | with the geometry: `bodies` (those that differ: `kind`, `uid`, `name`, `volume` and `area` as `from`, `to`, `change`, `relative`, `text`), `volume`, `area` (sums), `errors` |

Texts use `->` and ASCII units (`mm^3`). The texts above (`text`,
`to_text`) name features, bodies and the rest with their uids and list a
sketch's ids: they are the agents', the CLI's and the log's. The text for
a person (`DesignDiff::to_plain_text`, the Version History
window) names them only by their names (`Extrude1: distance 20 mm -> 25
mm`, `Fillet1 (fillet): added after Extrude1`, `Body1: volume …`), counts
a sketch's items (`Sketch1: sketch entities: 8 -> 11, sketch entities
added: 3`, each count a whole message), says a field
whose values name internal ids only as changed (`profiles region
changed`), and gives the summary with the document's fields so
(`DesignDiff::plain_summary`, also each version's `changes` in the
version history's list); no topological names, region keys or ids. Its
counts are whole messages with the count after a colon (`features added:
1`, `bodies changed: 2`, `sketch entities moved: 2`), each a
template of the model's messages, which the Version History window shows
in the interface language part by part; the agents' summary keeps `+1
feature, 2 bodies changed`. The window shows the whole comparison so too
(`app/files/VersionComparison.cpp`): the summary, the section
titles, `No differences`, `Total:` and the fixed words of a line
(`added`, `suppressed`, `added after …`, `volume …`) in its own words,
each other part of a line (parts joined by `; `, or `, `) as a model
message; names, numbers, values and field names stay as they are.
The section `CNC:` has a line for each setup that differs or in which
something does (`Setup 1:`), with its operations' and patterns' lines
indented under it, then the machines with their tools, the nests, the posts
and the holders (`Mill (machine): added`); the summary counts them (`CNC
operations changed: 1`). The window gives the fields' names as the panels
show them in the interface language, and a click on a setup, an operation or
a toolpath pattern selects its row in the Browser of the open design.
Entry points:

- The version history's `diff` command: `path`, `from` (a version), `to`
  (a version; left out: the file as saved in the folder); the answer adds
  `path`, `from` and `to` (ids; `to` null for the saved file), `text`
  (`command_text`: `Changes in part.mitcad from abc1234 to def5678:` and
  the text) and `plain_text` (the text for a person). An older version is
  read under the path the file had there. B-rep data is compared by
  SHA-256, so no store is read.
- The bridge's `diff_documents(from, to, options)` for two documents (the
  open one and a version from `load_version`): options `text`, `plain`
  (the text for a person, with `text` or in the answer's `text`), `geometry` (the bodies as last
  computed; compute the versions first, as a job), and `from`, `to`,
  `path` to name them in the answer.
- Rust: `diff_documents`, `diff_files`, `diff_states` with
  `read_design`, `DesignDiff::add_geometry`, `to_json`, `to_text`,
  `to_plain_text`, `plain_summary`.
- `mitcad-cli diff <a.mitcad> <b.mitcad>` and `mitcad-cli diff <file>
  <version> [<version>]`, with `--json` and `--geometry` (both
  recomputed, linked components not followed).

Tests: `core/model-tests/files-designs/src/diff_tests.rs` (the text for a person:
`the_plain_text_names_no_ids`), `core/vcs/src/tests.rs`
(`versions_compare_their_designs`), ctest `cli.diff`
(`tools/cli/diff-test.cmake`); the CAM's
`core/model-tests/files-designs/src/diff_cam_7223_tests.rs`.

## Remote repositories

A project's version history shared through a git server (Forgejo, Gitea,
GitHub, GitLab, any host) or a repository in a folder
(`core/vcs/src/remote/`; design in
[docs/architecture.md](../../../../docs/architecture.md#remote-repositories)).
The network goes through the system's git program, 2.34 or newer:
the one chosen in Preferences, else `MITCAD_GIT` when set, else the
first `git` on `PATH` (absolute folders only), on Windows also Git for Windows where it installs itself. Objects,
commits and the counts of versions ahead and behind are read with gix
from the local references, without the network; local history works
without git.

- git runs without prompts and without a terminal, with English messages
  (`LC_ALL=C`), only over ssh, https, http and local paths
  (`GIT_ALLOW_PROTOCOL`), and with `-c core.autocrlf=false -c
  core.eol=lf` (files checked out as recorded; the project's
  `.gitattributes` apply). A cancel ends git's process group; git showing
  no sign of life for 5 minutes is stopped.
- Signing in is git's: SSH keys and the agent, or a credential helper
  (Git Credential Manager) for HTTPS. MitCad never asks for, keeps or
  passes passwords or tokens: a URL with a password or a token
  (`https://user:token@…`, `https://ghp_…@…`), a remote helper (`ext::`,
  `fd::`), `git://`, other schemes and a URL starting with `-` are refused
  before git runs, and every text shown or logged has URLs' user
  information and access tokens (`ghp_…`, `github_pat_…`, `glpat-…`)
  hidden.
- A repository's own git configuration is untrusted: no git
  runs in a repository whose `.git/config` (or `config.worktree`) sets a
  key that starts a program or sends the sign-in or the traffic elsewhere
  (`core.sshCommand`, `core.gitProxy`, `core.askPass`, `core.worktree`,
  `remote.<name>.uploadpack`, `receivepack`, `vcs`, `proxy`,
  `credential.helper` and `credential.<url>.helper`, `url.<base>.insteadOf`
  and `pushInsteadOf`, `http.*` except `postBuffer`, `lowSpeedLimit`,
  `lowSpeedTime` and `version`, `protocol.*`, `filter.*`, `diff.external`,
  `diff.<driver>.command` and `textconv`, `merge.<driver>.driver`, `gpg.*`,
  `push.gpgSign`, `include.*`, `includeIf.*`, `init.templateDir`,
  `alias.lfs`, git-lfs's custom transfer agents and extensions): the
  answer's error is `untrusted_config`, whose message names the keys and
  the files. Every run has `-c core.hooksPath=/dev/null -c core.fsmonitor=
  -c fetch.recurseSubmodules=false -c push.recurseSubmodules=no -c
  submodule.recurse=false`: no hooks (also none in `.git/hooks`), no file
  system monitor, no submodules. A `fetch`, `push` or `ls-remote` of a
  configured remote checks its `url` and `pushurl` as a typed URL is
  checked: refused, the error is `invalid_url` ("The remote origin is not
  used: …").
- A remote in a folder (a path, relative or absolute, or a `file://` URL)
  runs none of its repository's hooks: git starts that
  repository's own git for a push or a fetch, so a `push` to it runs
  `git -c core.hooksPath=/dev/null -c core.fsmonitor= receive-pack` there
  (`--receive-pack`), a `fetch`, `ls-remote` or `clone` the same
  `upload-pack` (`--upload-pack`). When that repository's own
  configuration sets one of the keys above (for example
  `core.alternateRefsCommand`), the remote is not used: the error is
  `untrusted_config` ("MitCad does not use the remote …"), naming the keys
  and the file. A remote on a server is run with the options above.

These are commands of the version history's `Project` (`command(json)`,
`command_text(json)`); `command_with(json, control)` runs one with a
`SyncControl` (bridge: `new_sync_control()`, `cancel()`, `is_cancelled()`,
`progress()` → `SyncProgress` {`text`: git's phase such as `Receiving
objects`, `percent` (-1: none), `cancelled`}) whose cancel ends git.

Every answer has `error`: null, or {`class`, `message` (for people, with
what to do), `detail` (git's error output)}, and `log`: the git commands
run and how they ended (`git push --porcelain … origin
refs/heads/main:refs/heads/main: ok`), credentials hidden. A failure of
git, the network, signing in or the remote is such an answer, not a
failed command; `command_text` makes it an error (`mitcad-cli` exits with
1). Classes: `git_missing`, `invalid_url`, `no_remote`, `unsupported`
(HEAD detached, no version yet, versions on both sides), `auth_failed`,
`host_key_unknown`, `network`, `not_found`, `rejected` (the remote has
versions the project lacks), `too_large` (GitHub's 100 MiB limit),
`lfs_missing`, `not_a_project`, `unrelated` (another history),
`timed_out`, `cancelled`, `conflict` (a sync needs a choice for files
changed on both sides), `local_changes` (a sync would change files that
have changes no version holds), `untrusted_config` (the repository's own
git configuration names programs; git was not run), `other`.

| Command | Fields | Result |
|---|---|---|
| `git_info` | | `path`, `version`, `lfs` (git-lfs's version or null), `supported` (2.34 or newer), `minimum`, `error` (`git_missing`) |
| `remote_info` | `links` (default false) | `name` (the remote the branch follows, else `origin` when there is one; null: none), `url` (credentials hidden), `branch`, `upstream` (`origin/main`), `ahead` and `behind` (versions the remote lacks and the project lacks, by the remote-tracking reference; null before the first fetch or push), `last_fetch`, `last_push` and `last_sync` ({`time`, `date`, `error`}, kept in `.mitcad/local/remote.json`), `remotes` (every remote of the repository, sorted: {`name`, `url` (credentials hidden)}; with several and `name` null, none is followed: [Following a remote](#following-a-remote)), with `links` `external_links`: linked components whose files are outside the project ({`file`, `component`, `path`}), which other copies of the project do not have; `untrusted_config` (only when the repository's own git configuration sets refused keys: the error {`class`: `untrusted_config`, `message`, `detail`}; no git runs in the project, and the text answer starts with `warning:` and the message) |
| `remote_check` | `url` | `url`, `reachable`, `empty`, `default_branch` (what the remote's HEAD names, else `main`, `master` or the only branch), `head` (its commit), `has_project` (`.mitcad/project.json` at its root), `related` (a version in common with the project's history; null when empty). A branch whose commit the project lacks is fetched without a reference to read it, then `git gc --auto` |
| `remote_set` | `url`, `name` (default `origin`), `author`, `fallback_author` | `name`, `url`, `branch`, `upstream`, `commit` (the version `Configure project for sync`, or null), `written`: the remote added or its URL changed, the branch following its branch of the same name (unless it follows one of that remote), and the recommended `.gitattributes` (`*.mitcad text eol=lf merge=binary`) recorded when the project lacks it. No network |
| `remote_remove` | `name` (default `origin`) | `name`, `removed` (false: there was none); git drops the remote-tracking references and the upstream of branches that followed it |
| `connect` | `url`, `name`, `author`, `fallback_author`, `push` (default true) | `check` (as `remote_check`), `set` (as `remote_set`), `fetch`, `push` (null when not done), `ahead`, `behind`: an empty remote gets the project's versions; one that shares the history is fetched, and pushed to when the project only has versions to add; another history (`unrelated`) or an unreachable remote changes nothing. A failure after the remote was set keeps it set |
| `fetch` | | `remote`, `updated` (remote-tracking references that moved: `name`, `old`, `new`), `ahead`, `behind`; `git fetch --prune` of the remote the branch follows, the folder untouched |
| `push` | | `remote`, `branch` (on the remote), `pushed`, `versions` (pushed, when the remote's branch was known), `head`, `warnings`, `rejected`: the versions the remote lacks, never forced; nothing to push (the remote-tracking reference has HEAD): `pushed` false without the network; the upstream is set when it was not. A file of those versions over 100 MiB holds the push back (`too_large`, no network), one over 50 MiB is a warning |
| `sync_plan` | `fetch` (default true) | what `sync` would do, below; nothing changes but the fetch |
| `sync` | `resolutions` ({path: `mine` \| `theirs` \| `copy`}), `resolve_all`, `fetch` and `push` (default true), `author`, `fallback_author` | fetch, then push, fast-forward or replay, then push; below |
| `background_sync` | `take` and `send` (default true) | a project following its remote by itself ([Background sync](#background-sync)): `outcome` (`up_to_date`, `took`, `sent`, `left`), `left` (`local_changes`, `conflict`, `diverged`, `unsupported`, `off`; null), `reason` (in words), `taken`, `sent`, `changed_paths`, `uncommitted`, `fetch`, `push`, `ahead`, `behind` |
| `incoming` | `path` (optional) | `upstream`, `ahead`, `behind`, `versions` (the newest 100 of the remote's versions the project lacks, as in `sync_plan`), `changed_paths` (the paths the remote's latest version has otherwise than the project's: what taking the newer versions changes in the folder when the project has none of its own), and with `path`: `path` (relative to the project), `file_versions` (those of them that changed the file, newest first), `differs` (the remote's file is not the project's latest version of it), `changed_here` (the project's versions the remote lacks changed it too: a sync asks what to keep; false where one side changed only what is hidden or shown). From the local references as the last fetch left them, no network |

Without a project: the bridge's `git_info(text)` (JSON as the command,
or text), `git_info_at(program, environment, temp_dir)` (the same for a given
git program, `""` for the one found; looked for and run with
`environment`, a JSON object of the process's variables, and `temp_dir`,
taken by the caller, so that the check reads no environment while it
runs on another thread; each run of git stops after 5 s without an
answer, a `timed_out` `error`, or `lfs_error` when only git-lfs did not
answer: what Preferences shows) and `clone_project(url, dir, control, text)`: the
project opened from `url` into folder `dir` (new, or empty) with `git
clone` of the remote's default branch, the remote named `origin`; JSON
{`root`, `url`, `branch`, `head`, `files` (the design files of its
latest version), `error`, `log`}. An empty remote, or one whose root
holds no project, is `not_a_project`, and a failed or cancelled clone
leaves no folder (an empty one that was there stays, empty).

Rust also has `ProjectRepo::fast_forward` (the remote's newer versions
when the project has none of its own: `git merge --ff-only`, the folder's
files follow; git refuses to overwrite a file with changes no version
holds), `remote::clone_project` with a `GitCli`, `check_url`, `redact`,
`classify` and `ProjectRepo::set_git`. Versions that could not be pushed
wait as `ahead` until a push succeeds.

`mitcad-cli remote add <folder> <url> [--name N] [--author A]`
(`connect`), `remote check <folder> <url>`, `remote show <folder>` (git's
version and `remote_info` with links), `remote remove <folder>`, `fetch
<folder>`, `push <folder>`, `clone <url> <folder>`, each with `--json`.
Tests: `core/vcs/src/tests/remote.rs` (a bare repository as the remote,
an SSH path through a fake `ssh` in `GIT_SSH_COMMAND`, cancellation, the
error classes; skipped without git), ctest `cli.remote`
(`tools/cli/remote-test.cmake`, where git is installed) and the bridge's
`test_remote_bridge`.

### Sync and conflicts

`sync` (`core/vcs/src/remote/sync.rs`) fetches (unless `fetch` is false),
then compares the branch (L) with its remote-tracking reference (R) and
their last common version (B):

- `up_to_date` (L = R): nothing to do. `push` (R = B, or no remote branch
  yet): the project's versions are pushed. `fast_forward` (L = B): the
  remote's are taken with `git merge --ff-only`.
- `replay` (both have versions the other lacks): the project's
  unpublished versions are replayed after R, oldest first, file by file,
  each a new commit with the version's author, author time and message,
  by the committer (`author`, else git's configured user; only a replay
  needs one). The history stays one line; the shared history is never
  rewritten, only the unpublished versions get new ids. A version whose
  changes were all taken from the remote is left out. B-rep files are
  never conflicts: each replayed version gets the B-rep files its project
  files refer to and drops those none refers to.
- `unsupported` (`reason`): a merge, rebase or other git operation in
  progress, a merge made with git among the unpublished versions (sync
  with git instead), or a remote branch of another history. Nothing
  changes.

A path that the project's versions and the remote's versions both
change, whose contents in L and R differ, is a **conflict** of the whole
file (files are never merged line by line, nor designs feature by
feature). Kinds: `modified`, `deleted_theirs` (the remote deleted it, the
project changed it), `deleted_mine`, `added_both`. Choices:

- `mine`: the project's versions of the file come after the remote's;
- `theirs`: the remote's file; the project's versions of it are left
  out and kept only in the backup;
- `copy`: the remote's file, and the project's versions of it replayed
  under `<name> (conflict copy <author> <yyyy-mm-dd HH.mm>)<.ext>` in the
  same folder, after the author and time of the project's latest version
  of it; what is isolated moves to the copy. Files of `.mitcad/` have no
  `copy`.

A design in which one side changed nothing but what is hidden or shown is
no conflict: `theirs` where the project's versions
changed only that (or both sides did), `mine` where the remote's did. It
is in `resolved` and, taken from the remote, in `warnings`; a choice given
for its path is followed instead.

Nothing changes before every conflict has a choice (`resolutions` by path
as the plan names them, or by a file's path absolute or relative to the
current folder; `resolve_all` for the others where it is a choice) and
the files the replay would change have no changes that no version holds
(else `local_changes`). Then the old history is kept in
`refs/mitcad/sync-backup/<yyyymmdd-HHMMSS>` (UTC; those older than 30
days go at a later sync, the newest 5 always stay), and `git reset
--keep` moves the branch and the folder together (other changes in the
folder stay). A version recorded meanwhile starts the round again. Then a
push (unless `push` is false); the remote moving meanwhile (`rejected`)
starts the round again with a fetch, up to 3 times, and a round after
the first asks again for choices of new conflicts. Afterwards `git gc
--auto`. A cancel stops git (fetch, push) or the replay; until the backup
reference is written nothing changes.

`sync_plan` answers `case`, `branch`, `upstream`, `head`, `remote_head`,
`base`, `ahead` and `behind` (counts), `local` and `remote` (the newest
100 versions of each side: `id`, `short_id`, `time`, `offset`, `date`,
`author`, `summary`), `conflicts`, `uncommitted` (paths with changes no
version holds, the B-rep store left out), `reason`, `fetch` (the fetch's
answer, or null), `error`, `log`. A conflict: `path`, `kind`, `mine` and
`theirs` ({`blob` (null: deleted), `version` (the side's latest version
that changed the file), `versions` (how many did)}), `choices`, `copy`
(the copy's path).

`sync` answers `case` (of the first round), `branch`, `upstream`,
`fetch`, `head`, `replayed` ({`from`, `to` (null: left out), `summary`}),
`resolved` ({path: choice}), `copies` ({`path`, `copy`}), `backup` (the
reference, or null), `push` (the push's answer, or null), `pushed`,
`retries`, `changed_paths` (in the folder), `conflicts` (those without a
choice: `error` `conflict`, nothing changed), `uncommitted` (after the
sync), `reason`, `warnings` (choices for paths that are not conflicts, a
`theirs` whose versions are only in the backup, B-rep files missing),
`ahead`, `behind`, `error`, `log`. A failure after the fetch is in
`error` with what was done before it. The bridge's
`describe_remote(command, answer)` turns such an answer into text, a
failure too.

`mitcad-cli sync <folder> [--resolve <path>=mine|theirs|copy]...
[--resolve-all C] [--author A] [--no-push] [--dry-run] [--json]`
(`--dry-run`: `sync_plan`); conflicts without a choice list the files
with both sides' versions and the copy's name, and exit with 3. Tests:
`core/vcs/src/tests/sync.rs` (other files on both sides, the same file
with each choice, deletions against changes, files added on both sides,
the B-rep store, changes in the folder in the way, a push refused
meanwhile, a merge made with git, cancellation, files too large, backups,
the JSON options, `incoming`, a remote's version compared by its id;
after each `git fsck`, a clean `git status` and `git log
--first-parent` of each file as its history) and ctest `cli.remote`.

### Background sync

`background_sync` (`core/vcs/src/remote/follow.rs`) is what
the application runs for a listed git project that is not open, and for
the open one when its designs allow: a fetch, then only what changes
nothing of the user's:

- the remote's newer versions taken when the project has none of its own
  (`git merge --ff-only`, the folder's files following; noted as a sync in
  `last_sync`), with `take`;
- the project's versions sent when the remote has none newer (as `push`),
  with `send`;
- else nothing: `outcome` `left` and `left` says why: `local_changes`
  (files with changes no version holds, listed in `uncommitted`; also
  when only sending would be needed), `conflict` (versions on both sides
  and a file changed on both, named in `reason`), `diverged` (versions on
  both sides, other files: a sync replays), `unsupported` (as `sync_plan`'s
  `reason`), `off` (`take` or `send` false for what was needed).

A failure of the fetch or the push (the network, signing in) is the
answer's `error`, with the counts as the local references have them;
nothing changed. As text: `Took 2 versions`, `Sent 1 version`, `Up to
date`, `Left as it is: local changes: notes.txt has changes no version
holds`. Tests: `core/vcs/src/tests/sync.rs`
(`a_project_follows_its_remote_when_nothing_local_is_in_the_way`).

### Following a remote

A repository can have several remotes; the project syncs with the one its
branch follows: the branch's upstream, else `origin`, else the only remote
(`upstream_for` in `core/vcs/src/remote/mod.rs`). With several, none of
them `origin` and no upstream, none is followed:
`inspect_folder`'s `remote` and `remote_info`'s `name` are null, the
remote commands answer `no_remote`, and the application's Project
Settings asks which one to follow.

| Command | Fields | Result |
|---|---|---|
| `remote_follow` | `name` (a remote of the repository), `branch` (the remote's branch; default the current branch's name) | `name`, `url` (credentials hidden), `branch` (the current branch), `upstream` (`second/main`), `changed` (false: it followed that branch already), `ahead` and `behind` (by the remote-tracking reference; null before that remote is fetched). The current branch then follows the remote's branch (`branch.<b>.remote`, `branch.<b>.merge` in the repository's configuration); nothing is fetched or sent. A remote that is not there is `no_remote`, a detached HEAD `unsupported`; a name that is no remote's name or a branch that is no branch's name is a failed command |

`mitcad-cli remote follow <folder> <name> [--branch <branch>] [--json]`;
`remote show` lists the remotes when none is followed. Tests:
`core/vcs/src/tests/projects.rs`
(`a_folder_is_told_for_what_it_is`: several remotes, none followed,
then each followed) and ctest `cli.remote`.

## Projects

Local and Cloud projects (`core/vcs/src/projects/`, design in
[docs/architecture.md](../../../../docs/architecture.md#projects)). A
project is a folder with `.mitcad/project.json`; it is **Local** when the
folder is the root of a git repository without a remote and **Cloud** when
the repository has one. The kind is never stored: it is read from the
folder, so a project cloned with any git tool is Cloud when opened.

Commands without a project go through `mitcad_vcs::api::projects_command`
(bridge: `projects_command(json, control)` and `projects_command_text(json,
control)`, with a `SyncControl` for progress and cancellation, as
`library_command`). Every answer has `error` ({`class`, `message`,
`detail`} or null) and `log` (the programs run, credentials hidden), as
the remote commands: a failure of git, the network, the remote or a
folder's state is an answer, not a failed command (`projects_command_text`
makes it an error, `mitcad-cli` exits with 1). A command that is not
understood, a path that is a file where a folder is needed, a host that is
no host name and values that are no settings are failed commands. New
error classes: `has_project` (the remote holds a MitCad project where a
new one was to go), `not_empty` (a folder that must be new or empty is
not), `inside_project` (a folder that is a project, or inside one, where a
new project was to be made).

| Command | Fields | Result |
|---|---|---|
| `inspect_folder` | `dir` | what the folder is, no network and no writes; below |
| `check_remote` | `url` | `remote_check` without a project: `url`, `reachable`, `empty`, `default_branch`, `head`, `has_project`, `files` (names at the root of the default branch's latest version, at most 100, cleaned for display), `latest` ({`time` (Unix seconds), `date` (RFC 3339, UTC), `author` (the name, cleaned)} or null), `versions` (commits on the default branch, counted up to 10 000; null when empty). A remote with branches is cloned without file contents (`--filter=blob:none` where the server allows it) into a temporary bare repository, which is removed: nothing is left behind |
| `validate_create_project` | The same author, optional design, shared and local settings as `create_project` | `valid: true` or a validation error. Uses the creation parser without inspecting folders or contacting a remote; the UI calls it before creating a shared-folder repository |
| `create_project` | `dir`, `author` (`Name <email>`), `design` ({`path` (relative, `/`), `text`}, optional), `include_designs` (default true), `url` (optional: Cloud), `push` (default true), `shared` (optional: the shared settings), `local` (optional: this computer's settings). Both use `set_project_settings`' definitions, merged into defaults and validated before creation | below |
| `clone_project` | `url`, `dir` (new or empty: `not_empty`; not in a project: `inside_project`), `adopt` (default false), `author` (optional) | the bridge's `clone_project` answer (`root`, `url`, `branch`, `head`, `files`), and `adopted`, `commit` (the first version as a project, or null) and `push` (`push`'s answer, or null). With `adopt` a remote with files but no project is cloned, made a project (marker, `.gitattributes`, `.gitignore`; first version `Make this repository a Mitcad project` by `author`, else git's configured author) and pushed; without, it is `not_a_project` and nothing stays. An empty remote is always `not_a_project` (`create_project` with `url` makes a project there). `author`, when given, is written to the repository's own configuration. A failure before the first version leaves no folder (an empty one that was there stays, empty); a failed push is `error`, the project made |
| `init_bare` | `dir` | `dir`, `created` (false: it was a bare repository already): a missing or empty folder (files the system leaves count as empty) made a bare repository with the branch `main`, for a shared folder as a remote; a folder with anything else (a work tree too) is `not_empty` |
| `remove_project` | `dir` (a project's folder), `dry_run` (default false), `author` (optional) | Remove Project: the folder stops being a project and keeps its designs; below |
| `host_keys` | `host`, `port` (default 22) | `host` (lowercase), `port`, `keys` ([{`type`, `key` (base64), `fingerprint` (`SHA256:…`)}]), `service` (`GitHub`, `GitLab` or `Codeberg` for github.com, gitlab.com and codeberg.org, else null), `published` (`verified`: every key is one the service publishes; `mismatch`: one is not; null for other servers), `known` (a key of the host is in `~/.ssh/known_hosts`, also under a hashed name), `changed` (`known_hosts` has another key of the same type for the host), `known_hosts` (its path), `dropped` (lines of the output not read). Below |
| `trust_host_key` | `host`, `port`, `type`, `key`; or `keys` | `path`, `written` (false: it was there): the key appended to `~/.ssh/known_hosts` (the folder and the file made, readable by the user only, when missing) as `host`, or `[host]:port` for another port than 22, only when a new scan still gives it (else `host_key_unknown`) and it is one the service publishes (a `mismatch` is `host_key_unknown`, never written). `keys` ([{`type`, `key`}], 1 to 16, from the `host_keys` answer the user was shown): exactly those keys, after one new scan; when a shown key is not in it (or not published) nothing is written (`host_key_unknown`), and keys the new scan adds are never written. Trust This Server sends `keys`. Without `keys`, `type` and `key`, every key a new scan gives (none when one is a mismatch; `mitcad-cli host-keys --trust`) |
| `ssh_public_key` | | `path` and `text` of the first of `~/.ssh/id_ed25519.pub`, `id_ecdsa.pub`, `id_rsa.pub` that holds a public key (at most 16 KiB), or both null |
| `git_info` | | as the bridge's `git_info`, and `credential_helper` ({`configured`, `name`}: the `credential.helper` of git's system and user configuration that applies, credentials hidden) and `author` ({`name`, `email`}: git's configured `user.name` and `user.email`, which New Project shows first; null when git has none) |

`inspect_folder` answers `dir` (absolute) and `kind`, the first that
applies:

- `missing`: the folder does not exist;
- `project`: it has `.mitcad/project.json`;
- `inside_project`: a folder above it has (`project_root` names it);
- `repository`: it is the root of a git repository's work tree;
- `empty`: nothing in it (`.DS_Store`, `desktop.ini` and `Thumbs.db`
  do not count);
- `designs`: `.mitcad` files in it or below;
- `other`: anything else;

and `project_root` (the project the folder is or is in, also for a missing
folder inside a project; else null), `git_root` (the work tree the folder,
or its nearest existing folder upwards, is in; or null), `outer_repository`
(that work tree when it is not the project's or the folder's own),
`history_blocked` (why a project inside another repository, not at its
root, has no versions; null otherwise: a project made in a folder inside
another repository gets a repository of its own, which the other one does
not record), `has_history` (the project's folder is the root of its
repository), `remote` ({`name`, `url` (credentials hidden), `branch`,
`upstream`} or null: the remote the branch follows, else `origin`, else
the only one; null with several and none of these, which Project Settings
asks about: `remote_follow`), `remotes` (all names, of the project's repository or the
folder's own), `cloud` (`has_history` and a remote), `designs` ([{`path`
(relative to the project, else to the folder, with `/`), `modified` (RFC
3339, UTC)}], newest first, at most 1000, folders whose names start with
a dot (`.git`, `.mitcad`; as the commit's walk) and links left
out, at most 50 000 entries looked at), `designs_truncated`
(more than listed), `last_design` (from `.mitcad/local/recent.json`
while that design is there, else null), `settings` (the project's shared
settings, checked, as `project_settings`' `shared`; null outside
projects) and `problems` (what of the settings was not used).

`create_project` makes the project in `dir` (missing, empty, a folder of
designs or other files, or a git repository's root; not a project and not
inside one: `inside_project`):

1. With `url`, the remote is checked first and nothing changes on a
   failure (an unreachable remote too): a remote with a project is
   `has_project`; an empty one becomes the project's remote; one with
   files but no project is cloned into `dir`, which must then be missing
   or empty (`not_empty`), and the project is made beside its files
   (`adopted`), or, when `dir` is the root of a repository that shares
   the remote's history (a clone of it), the project is made there
   (`adopted`; the remote's newer versions are synced in before the
   push).
2. The folder, the repository (branch `main`, unless the folder is the
   root of one), `.mitcad/project.json` (with `shared` when given),
   `.gitattributes` and `.gitignore` (lines added to those there). Shared
   and local settings are validated before any files are created.
   `local`, when given, is written under `.mitcad/local/` and never
   included in version history.
3. `author` in the repository's own configuration (`user.name`,
   `user.email`).
4. The first version, `Create project <folder name>`: the project's files,
   `design` written to its `path` (it must not be there yet) when given,
   and with `include_designs` the `.mitcad` files already in the folder
   (other files stay as they are, not versioned).
5. With `url`: the remote set as `remote_set` does (`origin`), then a push
   unless `push` is false.

The answer: `root`, `branch`, `commit` (the first version's id),
`files` (the paths it recorded, sorted), `warnings` (as `commit`'s),
`remote` (as in `inspect_folder`, or null), `adopted` (the remote's files
were taken in), `push` (as `push`'s answer, or null), `sync` (the sync of
a clone with newer versions on the remote, or null), `ahead`, `behind`,
`error`, `log`. A cancel or a failure before the first version leaves the
folder as it was (a folder made for the project is removed; the marker,
`.mitcad`, `.git`, the design, and the `.gitattributes`, `.gitignore`
and repository configuration as they were); a failure after it (the
push) leaves the project made, with the error in `error` and its versions
`ahead`.

`create_project` (and every repository a project is made in) marks in the
repository's own configuration who made it: `mitcad.repository` is
`created` when MitCad made the repository with the project, `existing`
when the folder was the root of one before. `remove_project` reads it.

### Remove Project

`remove_project` takes the project out of folder `dir`; the
folder and its designs stay. With `dry_run` nothing changes and the
answer says what would happen (the application's confirmation). What
MitCad made goes:

- `.mitcad` (the marker, the B-rep store, this computer's settings and
  caches);
- MitCad's lines of `.gitattributes` and `.gitignore`, and the file when
  nothing else is left in it (`removed`), else the file with its other
  lines kept (`edited`);
- the repository when MitCad made it (`repository: "removed"`): `.git`
  with the whole version history, `versions` of it (counted up to 10 000).
  Who made it is the repository's mark; a repository without one (made
  by a MitCad that wrote no mark, a clone of a Cloud project) counts as
  MitCad's when every first version of its history holds the project's
  marker.

A repository that was there before the project (`repository: "kept"`)
keeps `.git` and its history: a version `Remove the MitCad project` by
`author` (else the repository's author) takes the recorded `.mitcad`
files, the edited or removed `.gitattributes` and `.gitignore` and the
rewritten designs out (`commit`). When that version cannot be recorded
(HEAD detached, a merge in progress) the command is refused with the
reason (`unsupported`), nothing changed. A design that the latest
version holds with references into the store but whose file in the
folder differs from it (deleted, or saved again without a version) is
recorded in that version as a single file made from the latest version's
data, so no recorded design refers to the store the version removes; the
folder's file stays as it is, and a warning names it. A
project without a repository of its own (`repository: "none"`) loses
only its files. A Cloud project's remote is never touched (`remote`, as
in `inspect_folder`).

Designs that refer to B-rep data or to drawings' 2D drafting chunk files
in the project's store are written as
single files with that data inside, their statistics kept, before
anything else changes (`rewritten`); all others stay byte for byte
(`designs` counts them all). Every design under the folder counts, in
folders whose names start with a dot too (`.archive`); only `.git` and
`.mitcad` folders are left out, and subfolders that are projects of
their own, whose designs keep their own store. Refused
before anything changes: a folder that is no project (`not_a_project`),
`.mitcad` that is a link, a folder under it that cannot be read, a link
to a folder (never followed), a link to a design that refers to the
store (never written through), a design whose name is not UTF-8, a
design this MitCad cannot read or whose data cannot be read or put
inside (`unsupported`). Any other failure is the answer's `error` (class
`other`).

The answer: `root`, `dry_run`, `repository`, `versions`, `removed`
(relative paths: `.git`, `.mitcad`, `.gitattributes`, `.gitignore`),
`edited`, `rewritten`, `designs`, `remote`, `commit`, `warnings`,
`error`, `log`. `mitcad-cli project remove <folder>` shows the plan, and
removes with `--yes`.

`host_keys` runs `ssh-keyscan` (`MITCAD_SSH_KEYSCAN` when set, else the
one of the git installation, as Git for Windows' `usr/bin`, else `PATH`'s,
else Windows' OpenSSH) as git runs: without a terminal, stdin closed, at
most 20 s (10 s per connection), its output at most 64 KiB (more stops
it). The output is untrusted: only lines for the host asked about (`host`,
or `[host]:port`) with a key type `ssh-ed25519`, `ecdsa-sha2-nistp256`,
`-nistp384`, `-nistp521` or `ssh-rsa` and a key that is base64 of a key
blob of that type (at most 8 KiB) are read, at most 16 keys, repeats
dropped; fingerprints are computed in Rust. The fingerprints GitHub,
GitLab and Codeberg publish are built in (`hostkeys.rs`, with their
sources). A server that sends no key is `network`.

Commands of a project (`Project::command`, `command_with` for those that
use the network):

| Command | Fields | Result |
|---|---|---|
| `project_settings` | | `kind` (`local`, `cloud`: the repository has a remote), `shared` ({`edit_locks`: {`enabled`, `idle_minutes`, `poll_seconds`}, `live_updates`: {`broker`, `prefix`} or null, `web_viewer`: {`update_on_save`} or null (not turned on; below)}), `local` ({`live`: {`mode`: `project`, `off` or `broker`, `broker`, `prefix`}, `sync`: {`send_at_once`, `check_minutes`, `take_newer` (Get newer versions automatically)}, null meaning the application's default, `name`: the project's display name in the Projects panel or null, below}), `live_updates` (what this computer uses, or null), `problems` (`mitcad_model::file::settings`), `authors` (who made the versions on HEAD's history, what sharing the project publishes: [{`name` (cleaned), `email`, `versions`}], most versions first, up to 10 000 versions read) |
| `set_project_settings` | `shared` (optional), `local` (optional), `paths` (optional: files of the project recorded in the same version as a change of the shared settings), `author`, `fallback_author` | `shared`, `local`, `written_local`, `commit` (null when the shared settings did not change), `skipped` (why no version was recorded: HEAD detached, a merge in progress; else null). `shared` is merged into the settings as they are, object by object (`{"edit_locks": {"enabled": false}}` keeps the times; `live_updates` is replaced whole, null: none; `web_viewer` likewise merged, null: off); `local`'s `live` is replaced whole, its `sync` merged and its `name` replaced (null or empty: none). Values are checked strictly (an error, nothing written). A change of the shared ones is written into the marker (its other fields kept) and recorded as a version, `Change project settings: <what changed>` (`edit locks off, idle time 15 min, live updates through mqtts://broker.example.com:8883`), by `author`, else git's configured author, else `fallback_author`, which the application then sends as a saved version |
| `set_identity` | `name`, `email` (both empty: removed) | `name`, `email` (null when removed): the repository's own `user.name` and `user.email` in `.git/config` (a name and an email address without `<`, `>` or control characters, at most 200 characters each). `identity` and the author of versions then come from them first, before git's other configuration and `GIT_AUTHOR_*` |
| `remember_design` | `path` | `path` (relative to the project): written to `.mitcad/local/recent.json` as the design opened last (`inspect_folder`'s `last_design`) |
| `remote_check` | `url` | as the remote commands' `remote_check` above, and `files`, `latest`, `versions` as `check_remote` |
| `connect` | as the remote commands' `connect` above, and `onto_files` (default false), `resolutions` and `resolve_all` (as `sync`'s) | as there, and `sync` and `undone`. With `onto_files`, a remote with files but no project and no version in common is set and fetched, and the project's versions (all of them) are replayed after the remote's latest one as `sync` replays unpublished versions: `.gitignore` and `.gitattributes` on both sides are merged by lines (the remote's, then the project's missing ones), another path on both sides is a conflict answered with `resolutions` (or `resolve_all`), then a push unless `push` is false. The branch then follows the remote's default branch (`set`'s `upstream`). `sync` is the sync's answer; when it stops before it changed the project (a conflict without a choice, changes in the folder, a cancel, the network) the remote is removed again (`undone` true) and nothing stays changed. A remote with a project and another history stays `unrelated` |

A branch without an upstream follows `origin`'s branch of the same name,
else the only remote's; a push then sets it (all remote
commands).

**The display name** is `local`'s `name`: the name the
Projects panel shows for the project on this computer instead of its
default (the folder's name; a Cloud project's repository address
without the scheme, `github.com/owner/repository`). It is
kept in `.mitcad/local/name.json` (`{"name": "…"}`, ignored by git like
the rest of `.mitcad/local/`; no file without a name), so it stays with
the folder across restarts and moves, and is never recorded as a version
or sent. It never renames the folder or the repository. Trimmed, at most
200 characters, no control characters (an error when set; when read, an
unusable one is a problem and not used, a longer one cut).

**The web viewer** is `shared`'s `web_viewer`: null until
the application's File › Share › Web Viewer turns it on
(`{"web_viewer": {}}`, with the `web/` folder it wrote in `paths`: one
version, `Change project settings: web viewer on`), then
{`update_on_save`} (default true: a Save that records a version rewrites
that design's page and the index; false: `web viewer not updated on each
save`). It is kept in the marker (`"web_viewer": {"update_on_save":
true}`), removed with null. A marker's value that is not such an object
is a problem and the viewer off. `project_settings` in text adds `Web
viewer: on, updated on each save` (or `updated by Update Web Viewer
only`) when it is on. The folder itself is the application's
(`app/COMMANDS.md`, "Project web viewer"); the model only records it.
Test: `the_web_viewer_is_turned_on_with_its_files` in
`core/vcs/src/tests/projects.rs`.

`mitcad-cli project inspect <folder>`, `project create <folder> --author A
[--url U] [--no-push] [--design <name.mitcad>]` (`--design`: a new empty
design in the first version), `project settings <folder> [--set JSON]
[--author A]` (`--set` takes `{"shared": …, "local": …}`), `remote check
<url>` without a folder (`check_remote`), `remote share <folder> <url>
[--author A] [--resolve <path>=mine|theirs|copy]... [--resolve-all C]
[--no-push]` (`connect` with `onto_files`; conflicts without a choice exit
with 3), `clone <url> <folder> --adopt [--author A]`, `host-keys <host>
[--port P] [--trust]` (`--trust`: `trust_host_key` of every key), each
with `--json` (`tools/cli/projects.cpp`).

Tests: `core/vcs/src/tests/projects.rs` (every kind of folder, a project
inside another repository, several remotes and a branch without upstream;
projects made Local, on an empty remote, beside a remote's README and
`.gitignore`, in a clone of the remote; a remote with a project, an
unreachable one, a cancel and a failure leaving the folder as it was; a
repository adopted; a Local project shared onto a README, with a
`.gitignore` merged, a file on both sides as a conflict and with a choice,
and a remote with another project refused; the project's author and
settings; shared folders; host keys parsed from good, malformed, oversized
and mutated output and for the wrong host, compared with the published
ones, trusted and found under hashed names, with a fake `ssh-keyscan`;
the user's public key; after each `git fsck` and a clean `git status`),
`core/vcs/src/projects/` (the services' keys as their servers send them,
base64, HMAC-SHA1, RFC 3339 times, the cleaning of text) and ctest
`cli.remote`.

### Part numbering

A project's own part numbers (the Bill of Materials' side in
[drawing-annotations.md](drawing-annotations.md), "Bill of Materials editing"). The shared settings
(`project_settings`, `set_project_settings`) have `part_numbering`:
`{prefix, suffix, digits, next}`, or null while it is off. A number is the
prefix, the sequence's number with at least `digits` (1 to 9) digits and
the suffix (`ACME-0012-A`); a prefix or suffix is at most 32 characters
without spaces around it. `set_project_settings` merges it field by field,
so a change of the rules keeps `next`, and the numbers designs store stay
as they are; its version message says `part numbering on, P-0001`, `part
numbering off` or `part numbers like Q-0007-B`.

| Command | Fields | Answer |
|---|---|---|
| `part_numbers` | | `numbering` (the rules, null when off) and `numbers`: each own `Part number` a design file of the project stores, `{design, owner, number}` (never a Library set's nor a linked component's); none while part numbering is off, when the files are not read |
| `reserve_part_numbers` | `count`, `used` (the numbers of unsaved designs), `author` | `numbers`: `count` numbers of the sequence from `next` on that neither a design file of the project nor `used` has (case and spaces around ignored); `next`, moved past the last in the marker; `commit`, the version `Reserve part numbers <first> to <last>` (null when `count` is 0). Refused while part numbering is off |

Two reservations on one computer take turns (a lock file in
`.mitcad/local`); two on different computers both change the marker's
`next`, so the second to sync meets a conflict that the sync reports,
never a number given twice in silence.

Equal library parts of a design have one number: the application reserves
one for all of them, or gives a part without one the number its equals
have (`parts_list` with `equal_parts`, [The parts
list](linked-designs.md#the-parts-list)).

Code: `core/model-leaves/src/file/part_numbering.rs` (the rules, the
reservation, the numbers a design file stores),
`core/model/src/file/settings.rs`, `core/vcs/src/projects/part_numbers.rs`.
Tests: the modules' own, `core/vcs/src/tests/part_numbers_3538.rs`.

## Folders and designs

A project's folders and designs for the Projects panel (
`core/vcs/src/projects/listing.rs` and `operations.rs`). They are commands
of a project (`Project::command`; `command_with` with a `SyncControl` when
the core pushes). Paths are relative to the project's folder with `/` (an
absolute path inside it also does). A name starting with a dot is hidden
(the listing and the commit's walk leave out every dot-folder), a link on
the way is not followed, and names some system cannot hold (`<>:"|?*\`, a
dot or space at the end, `CON`, `NUL`, `COM1` and the like) are refused,
so a project opens everywhere.

| Command | Fields | Result |
|---|---|---|
| `project_tree` | `session` (optional: the application's lock session), `author`, `fallback_author` (optional: who `same_owner` compares with) | below; no network and no writes |
| `create_folder` | `path` | the folder (and those above it) with an empty placeholder, `.gitkeep` (git records files, not folders; never listed), recorded as `Add folder <path>` |
| `new_design` | `path` (ends with `.mitcad`), `text` (optional: the design; default an empty design, `mitcad_model::file::empty_design()`), `units` (optional, not with `text`: the empty design's length unit, `mm` when left out; [New designs in other units](core.md#new-designs-in-other-units)), `sketch_display` (optional, not with `text`: the empty design's sketch display, an object of the file's fields `sketch_length_decimals`, `sketch_length_trim`, `sketch_angle_decimals`, `sketch_angle_trim`; [New-design sketch display](sketch-geometry.md#sketch-length-decimal-places)), `ground_first` (optional, not with `text`: true starts the empty design with its first component grounded; [Ground first component](assemblies.md#ground-first-component)), `material` (optional, not with `text`: the default material of the empty design's root, `mitcad/<id>` or `user/<id>`; [The material new designs start with](app-and-agents.md#the-material-new-designs-start-with)) | the design (folders above it made), recorded as `Add <path>` |
| `move` | `from`, `to` | a design (to a design's name), another file (not to a design's name; [Other files](#other-files-of-a-project)) or a folder with everything in it, recorded as one version, `Move <from> to <to>`; folders above `to` made |
| `delete` | `path`, `force` (default false), `dry_run` (default false: true changes nothing and answers the same refusals, for a caller that writes something else first) | a design, another file or a folder with everything in it, deleted from the folder and recorded as `Delete <path>`; the history keeps what its versions hold |
| `add_files` | `files` (paths of files anywhere, at least one), `folder` (optional: the project's folder they go in; default its top), `allow_large` (default false) | [Other files](#other-files-of-a-project): the files copied in, recorded as `Add <path>` (several: `Add a, b and c`) |
| `record` | `path` (optional: a file or a folder; default the whole project), `allow_large` (default false) | [Other files](#other-files-of-a-project): their changes made elsewhere recorded as `Record <path>`, `Record changes in <folder>` or `Record changes` |
| `repair_links` | `links` ([{`from`, `to`}], at least one: the file that component links name and are not to find there, and where it is now; both in the project), `skip` (optional: designs left as they are), `dry_run` (default false: true changes nothing, needs no author and answers the same refusals) | the component links of the project's designs that name `from` name `to`, recorded as one version, `Repair links to <to>` (several: `Repair links to 2 files`); [below](#folders-and-designs) |

The writes also take `author`, `fallback_author` (as `commit`), `message`
(instead of the default one), `session` (whose locks are the caller's) and
`push`. Each follows Save's rules: one version of only its paths (the
index locked, other staged changes kept), refused with nothing changed
while HEAD is detached or a merge is in progress. In a Cloud project the
version is pushed at once when `push` is true (default: the project's
`sync.send_at_once`, else true); the application passes false and pushes
as after a Save. Their answer is `commit`'s ({`commit`, `skipped`,
`written`, `removed`, `deleted` (B-rep files deleted), `warnings`}) with
`push` (`push`'s answer, or null), `error` and `log`, and:

- `create_folder`, `new_design`: `path`;
- `move`: `from`, `to`, `moved` ([{`from`, `to`}]: every design that
  moved, so open designs follow), `display_moved` (how many designs' own
  Isolate followed: `.mitcad/local/display/`, as `follow_rename`);
  the design opened last (`.mitcad/local/recent.json`) follows too;
  `links_updated` lists designs whose component source paths changed;
- `delete`: `path`, `deleted_designs` (the designs deleted), `dry_run`
  (true after a dry run, which records no version);
- `add_files`: `folder`, `added` (the paths the files got, in the order
  given);
- `record`: `path`, `recorded` (the paths recorded, sorted; empty, with
  `commit` null and no error, when nothing changed);
- `repair_links`: `links_updated` (the designs whose links changed, or
  with `dry_run` would change; empty, with `commit` null and no error, when
  none names such a file), `dry_run` (true after a dry run).

A move records the old paths and the new ones in one version: the moved
designs keep their history (it follows the rename, as `history` does)
and the B-rep files they refer to stay in the store. Files under a moved
folder that no version holds move along and stay unrecorded; designs that
no version holds are recorded at their new path. A move or a delete that
would leave the source's folder with nothing recorded adds that folder's
placeholder, so folders never vanish from the versions.

Moves also retarget ordinary component links in visible working designs,
including unversioned designs, and record those edits in the same version.
Relative links keep their meaning when the owner moves, including links
to sources outside the project; library links keep their library identity.
Unreadable designs or folders prevent the move rather than leaving an
unknown set of links broken. Every design is searched for its links alone,
and only one whose links may change is read whole and written again. Link edits and the move are rolled back if
the version cannot be recorded.

Callers with open documents pass `open_designs` and `modified_designs`
(arrays of absolute filenames). Unsaved project designs must first be
saved so the scan sees their current links. A design whose links must
change must be closed first, including another window's edit-locked
design, and can be reopened after the move. This prevents its undo states
or a later save from restoring an old source path. The Projects panel
supplies every window's state and reports these refusals without moving
files.

A file renamed or moved outside MitCad leaves such links behind.
`repair_links` gives them the file found, in every design of
the project, with a move's refusals: a design with unsaved changes, one
that cannot be read, and one that is open and has such a link are named and
nothing is written. A design that would become a component of itself is
refused too (`invalid_path`): one of the files its own links get leads back
to it along the links as they are after the repair, those of the designs in
`skip` counted as repaired. So is a file that is not there (`not_found`).
The open design is given in `skip`: the application repairs its links
itself, with its undo
([A linked file that is not there](linked-designs.md#a-linked-file-that-is-not-there)).
The files that moved are not recorded by it (`record`).

Refusals change nothing and answer `error` ({`class`, `message`,
`detail`}, `commit` null; in text an error, `mitcad-cli` exits with 1):

- `exists`: the new folder or design, or the move's target, is there
  (also as another case of the same name on a system that does not tell
  them apart);
- `invalid_path`: outside the project, hidden, a link on the way, a name
  not every system can hold, a design's new name without `.mitcad`, another
  file's new name with it, a folder moved into itself; `add_files` of a
  folder or a design, or of a name the project's `.gitignore` leaves out;
  `record` of a design (Save records it) or of an ignored file;
- `not_found`: nothing to move, nothing to delete or record in the folder
  or the latest version, a file to add that is not there, or `add_files`'
  `folder` that is no folder of the project;
- `too_large`: `add_files` or `record` of a file over 100 MiB without
  `allow_large` (the message says that hosting services such as GitHub
  refuse files that large and that the history keeps every copy for good;
  the application asks and sends the command again with `allow_large`);
- `locked`: a design in it is locked by someone else (the project's edit
  locks on; a lock of another session than `session` and another person
  than the author, as the last lock poll saw it; the message names them);
- `local_changes`: a delete of files the latest version lacks or holds
  otherwise, which deleting would lose, unless `force`;
- `unsupported`: HEAD detached or a merge in progress.

A failed push after a recorded version is `error` too (its class, the
message starting `The version is recorded but was not sent`), with
`commit` set. A command without its fields is a failed command.

`project_tree` answers `root`, `name` (the folder's), `display_name` (the
display name on this computer, `project_settings`' `local.name`, or
null), `kind` (`local`,
`cloud`), `branch`, `head`, `remote` (as in `inspect_folder`), `remotes`,
`ahead` and `behind` (by the remote-tracking reference of the last fetch
or push, null without), `edit_locks` (the project's edit locks on),
`folders` (relative paths, sorted, every folder but dot-folders, empty
ones too), `designs` ([{`path`, `modified` (RFC 3339, UTC), `recorded` (in
the latest version), `changed` (not recorded, or differs from it),
`version` ({`number` (as `history` counts the design's versions, through
renames), `id`, `short_id`, `time`, `date` (RFC 3339, UTC), `author`
({`name`, `email`}, cleaned)} of its latest version, null when not
recorded), `lock` ({`owner` ({`name`, `email`}), `session`, `state`
(`active`, `idle`), `taken_at`, `active_at`, `mine` (the lock's session is
`session`), `same_owner` (the owner is the author)} or null)}], sorted by
path, at most 1000), `files` (the other files: [{`path`, `size` (bytes),
`modified`, `recorded`, `changed`}] as for designs, without a version or
a lock; sorted by path, at most 1000; [Other files](#other-files-of-a-project)),
`truncated` (more designs or other files, or more than 50 000
entries), `history_truncated` (more than 10 000 versions on HEAD's
history: the numbers count the newest 10 000), `read` (what this answer
had to read anew: `files`, how many files' contents, and `history`,
whether HEAD's history was walked), `error` (null). The locks
are the local copies the last lock poll left (`refs/mitcad/remote-locks/`),
read with the lock reader's limits.

What an earlier answer found and still holds is not read again: the
versions while HEAD is the same commit, and a file's state while its size
and modification time are the same (one written in the last 3 seconds is
read each time, as its times could not tell another change right after). An
untouched project's `read` is `{"files": 0, "history": false}`.

### Other files of a project

A project keeps any file that belongs to the work (a photo, a PDF
datasheet, a calculation spreadsheet, an archive) with its designs,
versioned and synced (`core/vcs/src/projects/files.rs`).
MitCad never reads their contents: the application opens them with the
system's app.

- **Listed** (`project_tree`'s `files`): every file that is no design, has
  no name starting with a dot on its path (so nothing under `.mitcad/`),
  is not a file the operating system leaves in folders (`.DS_Store`,
  `desktop.ini`, `Thumbs.db`), and is not left out by the project's
  `.gitignore` files, the repository's `info/exclude` or git's global
  exclude file (nor in a folder they leave out): an ignored file would show
  as new forever. Folders and designs are listed as above, ignored or not.
- **Changed**: as for a design, not recorded or differing from the latest
  version. The size tells first; a file of the version's size whose index
  entry shows the times the version saw (and that was not touched in the
  second the index was written, git's rule) is unchanged without being
  read; else its content is hashed as a stream, so a large file is not
  read into memory.
- **`add_files`** copies the files (from anywhere; links followed to their
  file) into `folder` under their own names and records them as one
  version. Each is copied under a hidden temporary name and renamed, and on
  a failure the files copied so far are removed. A name that is there
  already, also twice in one add or as another case of it, is refused with
  nothing replaced and nothing copied.
- **`record`** records the changes that other programs made, as no
  Save of MitCad touches these files: at `path` a file, or a folder (or
  the whole project) with every new and changed other file in it and the
  other files the latest version holds that are gone from the folder.
  Designs in it are left to Save.
- **`move`** and **`delete`** take other files as designs: one version
  each; a file moved by itself that no version holds yet is recorded at
  its new path, a delete of a file the latest version lacks or holds
  otherwise needs `force`. They have no edit locks and no component links.
- **Large files**: hosting services refuse a file over 100 MiB on push
  (GitHub; the push's `too_large`), and git history keeps every copy of
  a file for good (MitCad sets up no Git LFS), so `add_files` and `record`
  refuse such a file with `too_large` unless `allow_large` is true.

`mitcad-cli project tree <folder>`, `project mkdir <folder> <path>`,
`project new-design <folder> <path>`, `project move <folder> <from> <to>`,
`project delete <folder> <path> [--force]`, `project add-files <folder>
<file>... [--to <folder in it>] [--allow-large]` and `project record
<folder> [<path>] [--allow-large]`, the writes with `[--author A]
[--message M] [--no-push]`, each with `--json` (`tools/cli/projects.cpp`).

Tests: `core/vcs/src/tests/folders.rs` (nested folders and new designs,
versions and changes in the tree, the dot-folder rule, a moved folder
whose designs refer to B-rep files, a rename keeping what is isolated
and the design opened last, deleted designs and folders in the history,
every refusal changing nothing, a detached HEAD, a Cloud project's push
and a refused push, designs locked by someone else),
`core/vcs/src/tests/project_files.rs` (other files listed beside designs
with dot-names, `.mitcad/`, the system's files and `.gitignore`d files
and folders left out; added, renamed, moved, deleted and recorded, each
one version; a change of the same size; deletions recorded; every
refusal changing nothing; files over 100 MiB refused without
`allow_large`; a Cloud project's push of an added file) and ctest
`cli.project_folders`.

## Edit locks

Advisory edit locks of the designs of Cloud projects, kept on
the remote as refs outside the branches: `refs/mitcad/locks/<id>`, a
parentless commit whose tree holds `lock.json` (authored by the holder),
and `refs/mitcad/lock-requests/<id>/<session>` with `request.json`, so a
requester never races the holder; `<id>` is the SHA-256 (hex) of the
file's path in the project. MitCad honours them, other git tools do not
see them (`core/vcs/src/remote/locks.rs`; the files and their checks in
`locks/format.rs`; design in
[docs/architecture.md](../../../../docs/architecture.md#edit-locks)).

- **Writes** are compare-and-swap pushes, `git push --porcelain
  --no-verify --no-signed --no-recurse-submodules
  --force-with-lease=<ref>:<expected> <remote> <commit>:<ref>`
  (`<expected>` empty: the ref must not exist); a release is a deletion
  with the same lease. A ref the remote rejects is listed again: changed
  means someone else wrote it first (`changed`), unchanged means the
  remote refuses lock refs (`error` class `unsupported`, "This remote
  does not accept MitCad's lock references").
- **Reading**: one `git ls-remote <remote> refs/mitcad/locks/*
  refs/mitcad/lock-requests/* refs/heads/<branch>` per command; only when
  a ref points to an object the project lacks, `git fetch --prune
  <remote> +refs/mitcad/locks/*:refs/mitcad/remote-locks/locks/*
  +refs/mitcad/lock-requests/*:refs/mitcad/remote-locks/lock-requests/*`.
  `fetch`, `push`, `sync` and clones name only branches, so they never
  fetch or push lock refs, and lock commits are in no version's history.
- **Untrusted contents**: a lock or request commit is read only when it is
  at most 64 KiB, without parents, with a tree of at most 4 KiB and its
  file a blob of at most 16 KiB; then `format` (`mitcad-lock`,
  `mitcad-lock-request`) and `version` (1; another version is listed as
  unreadable, not guessed at), ids and commit ids as hex of the right
  length, sessions as lowercase UUIDs, times as RFC 3339 from 2000 to
  2200, paths relative without `..` and matching the ref's id, names at
  most 100 characters, messages at most 200, texts cleaned (control,
  bidirectional and other invisible characters removed, whitespace
  collapsed; shown as plain text only), `idle_minutes` clamped to 1–120
  and `poll_seconds` to 5–600. A malformed ref is listed (`readable`
  false, `problem`) and counted once (`dropped`), never an error; a lock
  that cannot be read holds its file until it is stale by the project's
  settings.
- **Stale** locks are judged on this process's monotonic clock, never by
  comparing another computer's clock (the times in locks are only shown):
  `unchanged`, the ref seen unchanged for `idle_minutes` × 60 + 2 ×
  `poll_seconds`; `no_receipt`, this session's request missing from the
  holder's `requests_seen` 2 × `poll_seconds` after it was asked (or the
  holder took the lock; the project's poll interval when both listen to
  the broker); `unanswered`, a receipt without an answer for the idle
  time and two polls (after a `keep`, from the end of the keep). What each
  listing saw is kept per project folder in the process and shared by
  every `Project` of it (the application opens one per task).
  `MITCAD_LOCK_TIME_SCALE` (a factor) speeds this clock up for the
  application's tests.
- **Requests go stale** as locks do, so that a requester whose
  MitCad was killed is not asked about for ever: while a request waits
  (no answer, or a `keep`; not declined, not granted), the requester's
  `lock_poll` writes it again every half the project's idle time, as a
  refresh of itself (`refresh_of` its id, `refreshed_at`, and the
  requester's `poll_seconds`: one compare-and-swap push, the request's
  id, place in the order, receipt and answer kept). Another session's
  request whose ref this process has seen unchanged for the project's
  idle time and two of the requester's polls (`poll_seconds` of the
  request, else the project's) is stale: it gets no receipt
  (`requests_seen`), a hand-over without `to` passes it by, it is listed
  with `stale` `unchanged`, and the next `lock_poll` of any session
  removes it with a compare-and-swap deletion (a refresh in between keeps
  it). A declined request is not refreshed, so it goes the same way. A
  session never judges its own requests.

`lock.json` (`"format": "mitcad-lock", "version": 1`): `path`, `owner`
({`name`, `email`}), `session`, `application_version`, `taken_at`,
`refreshed_at`, `active_at` (RFC 3339, UTC), `idle_minutes`,
`poll_seconds`, `mqtt`, `base` (the commit of the version the holder
edits), `state` (`active`, `idle`), `idle_since`, `requests_seen`
(request ids: the receipts), `answers` ({request id: {`answer`:
`declined` | `keep`, `until`, `message`}}), `handed_over_from` and
`taken_from` ({`name`, `email`, `session`}, `taken_from` with `reason`:
`unchanged`, `no_receipt`, `unanswered` or `take_over`). A lock MitCad
writes always fits in 16 KiB (the oldest answers and request ids are
left out). `request.json` (`"format": "mitcad-lock-request", "version":
1`): `path`, `requester`, `session`, `asked_at`, `message`,
`poll_seconds` (the requester's git poll interval, clamped to 5–600) and,
in a refresh, `refresh_of` (the request's id) and `refreshed_at` (shown
only); a request without `poll_seconds` and the refresh's fields is read
too (staleness then counts the project's poll interval). A request's id is the commit it was first
written as (a refresh names it), so asking again is a new request.

The commands are `Project` commands, run with `command_with` (their git
runs show progress and stop on a cancel); each answers `error` and `log`
as the remote commands do, a failure of git or the network being an
answer. Common fields: `path` (a design, absolute or relative to the
current folder), `session` (the application's UUID for this run; without
it the command line's session, a UUID made from the author's email, the
same in every run), `author` and `fallback_author` (the holder or
requester, as for versions), `mqtt` (this session listens to the
project's broker).

| Command | Fields | Result |
|---|---|---|
| `lock_poll` | `session`, `receipts` (default true), `mqtt`, `poll_seconds` (this session's poll interval, written into its requests' refreshes; default the request's), `tidy` (default true) | one listing; with `tidy` this session's waiting requests refreshed when due and other sessions' stale requests removed (one push); receipts written for the requests to this session's locks; the view below, and `receipts` (the paths whose locks got them), `lost` ([{`id`, `path`, `lock` (as it is now, or null)}]: locks this session held in this process that are not its own any more: taken, or removed), `refreshed_requests` (the paths of this session's requests refreshed) and `removed_requests` ([{`id`, `file_id`, `session`, `path`, `requester`}]: stale requests removed) |
| `lock_status` | `path` (optional), `session`, `network` (default true; false: what the last listing saw, no git), `mqtt` | the view (of one file with `path`, and `path`, `file_id`, `lock` or null). Nothing is written |
| `lock_take` | `path`, `session`, `author`, `idle_minutes` and `poll_seconds` (default the project's), `mqtt`, `base` (default HEAD), `take_over` (a lock's `commit`, as shown when the user confirmed) | `outcome`: `taken` (free, stale, or `take_over` still names it: another session of the same person, or a holder whose application went offline), `refreshed` (this session's already, one handed over to it too: written with these values, this session's request withdrawn), `held` (another session's; nothing written), `changed` (someone wrote it between the listing and the push); `path`, `file_id`, `session`, `lock` (as it is now), `taken_from`, and with `taken` `previous` (the lock as it was, for "Alex's edit lock had expired (last active 14:02)"; null when it was free) |
| `lock_refresh` | `path`, `session`, `active_at` (RFC 3339, or `now`), `state` (`active`, `idle`: `idle_since` follows), `idle_minutes`, `poll_seconds`, `mqtt`, `base` | `outcome` `refreshed` (with the receipts of the requests seen that are not stale; answers of requests that are gone dropped) or `lost`; `lock` |
| `lock_release` | `path`, or `all` true; `session`; `force` | `outcome` (`released`, `not_held`, `free`, `changed`), `released` and `withdrawn` (paths of the locks and requests removed), `changed`, `lock`. With `force` any lock of the file and the file's requests; `all`: this session's locks and requests, with `force` every lock and request ref of the project |
| `lock_hand_over` | `path`, `session`, `to` (a requester's session; default the first request served that is not declined; never a stale one), `base` (default HEAD) | `outcome`: `handed_over` (one compare-and-swap writes the requester as the owner, `handed_over_from` this session, so nobody else can take it in between), `no_request`, `lost`, `free`, `changed`; `to` ({`name`, `email`, `session`}), `lock` |
| `lock_request` | `path`, `session`, `author`, `message` (at most 200 characters), `mqtt`, `poll_seconds` (the requester's poll interval; default the project's) | `outcome`: `requested`, `free` (nothing written: take it), `mine`, `changed`; `request` (its id), `my_request`, `receipt_due_seconds` |
| `lock_withdraw` | `path`, `session` | `outcome` `withdrawn` or `none` (the requester's window closed, or it got the lock) |
| `lock_answer` | `path`, `session`, `request` (its id), `answer` (`declined`, `keep`), `minutes` (keep: 1–120, default 15), `message` | `outcome` `answered` (written into the lock with `until` for a keep), `no_request`, `lost`; `lock` |
| `lock_probe` | `session` | `remote`, `accepted`, `message` ("This remote does not accept MitCad's lock references" or null), `reason`, `left` (a probe ref the remote did not let go): `refs/mitcad/locks/probe-<hex>` created, listed and deleted |

The **view**: `remote`, `session`, `polled`, `head` (the remote branch's
commit, from the same listing), `tracking` (the remote-tracking
reference's), `newer` (the two differ: newer versions to fetch), `locks`,
`requests_without_lock`, `my_requests` (this session's requests),
`dropped` (malformed lock and request refs seen by this process),
`settings` (the project's `enabled`, `idle_minutes`, `poll_seconds`).

- A **lock**: `id`, `commit`, `readable`, `problem`, the fields of
  `lock.json` (null when it cannot be read; `owner` {`name`, `email`}),
  `mine`, `same_owner` (another session of the same email: "You have this
  design open elsewhere"), `unchanged_seconds`, `stale` (null,
  `unchanged`, `no_receipt`, `unanswered`; never for this session's),
  `stale_in_seconds` (until it is, by the earliest rule), `requests` (in
  the order they are served: the order this process first saw them) and
  `my_request`.
- A **request**: `id`, `commit` (its ref's commit: the id, or the latest
  refresh), `file_id`, `path`, `session`, `requester`, `asked_at`,
  `refreshed_at`, `message`, `mine`, `order`, `waiting_seconds` (since
  this process first saw it), `unchanged_seconds` (since its ref last
  changed), `stale` (null, or `unchanged` for another session's request
  not refreshed in time), `stale_in_seconds`, `seen` (the holder's
  receipt), `answer` ({`answer`, `until`, `message`} or null),
  `readable`, `problem`.
- **my_request**: `id`, `commit`, `file_id`, `path`, `state` (`waiting` for the
  receipt, `seen`, `kept`, `declined`, `granted`: the lock was handed
  over, `free`: there is no lock), `answer`, `stale`, `stale_in_seconds`,
  `tracked` (asked in this process).

The application's lock controller polls every `poll_seconds` (2 minutes
while live updates are connected) with `lock_poll` (with its
`poll_seconds`, so a request it waits on stays alive), takes a design's
lock when it opens (`lock_take`; `held` opens it read-only), refreshes
it every half idle time and when its state changes (`lock_refresh`),
answers requests (`lock_answer`, or `lock_hand_over` after saving and
syncing), releases at idle time or on closing (`lock_release`) and turns a
window read-only when a lock is `lost`; turning locking off or Cloud →
Local releases this session's locks and requests (`lock_release` with
`all`). `sync_plan` takes `session` and `locks` (`last`: the last
listing, no git) and answers `locked` ([{`path`, `lock`}]: the files its
push would send whose lock another session holds, for "Send Anyway";
empty when locks are off or nothing is sent) and `locked_error` (null,
or why the locks could not be read: `locked` is then null).

`mitcad-cli lock status <project-or-file>`, `lock take <file>`, `lock
release <project-or-file> [--force]`, each with `--author` and `--json`
(a lock someone else holds is the exit status 1). Tests:
`core/vcs/src/tests/locks.rs` (two clones of a bare repository and a
`file://` remote: two takers at once, refresh, release, hand-over,
requests, receipts and answers, each stale rule on an injected clock,
a killed requester's request going stale and removed, a waiting
request refreshed with its id, receipt and answer kept, a hand-over
passing declined requests by, a
takeover that fails because the holder refreshed, take-over from another
session, release with `force` and `all`, Sync and fetch never carrying
lock refs, `sync_plan`'s `locked`, a remote whose hook refuses them,
malformed and oversized refs, the readers' checks and a seeded random
run of mutated files; `git fsck` clean), ctest `cli.remote`, and the
fuzz targets in `core/vcs/fuzz` (by hand: `cargo +nightly fuzz run
lock_json`, `request_json`).

## Live updates

<!-- mcp: internal -->

The optional MQTT client of Cloud projects, all in Rust
(`core/vcs/src/remote/mqtt.rs` and `mqtt/`; design in
[docs/architecture.md](../../../../docs/architecture.md#live-updates)):
the socket, TLS (rustls with ring, the broker's certificate checked by
rustls-webpki against the system's root certificates), MQTT 3.1.1 and the
checking of everything received. It is only an accelerator: a message
makes the application poll git at once, and only the lock refs grant a
lock. One connection per broker, user and prefix is shared by the open
projects on it; each project subscribes to `<prefix>/<project>/#`, the
project id being the repository's first commit.

The bridge has a `LiveHub` (`new_live_hub()`) with `command(json)` (an
error only for a command that is wrong; what happens on the network comes
as events) and `events(timeout_ms)`, a blocking read of the checked events
run on a worker thread. Both may run at once on two threads. The
application never sees MQTT's bytes.

### Topics and payloads

| Topic | Payload (`format`) | |
|---|---|---|
| `<prefix>/<project>/locks/<file>` | `mitcad-live-lock` | retained; empty when the lock is released |
| `<prefix>/<project>/requests/<file>` | `mitcad-live-request` | QoS 1, not retained: requests, receipts, answers, withdrawals |
| `<prefix>/<project>/versions` | `mitcad-live-version` | QoS 1, not retained: a branch and commit after a push |
| `<prefix>/<project>/open/<file>/<session>` | `mitcad-live-open` | retained; empty when the window closes |
| `<prefix>/sessions/<session>` | `mitcad-live-session` | retained `online` after each connect; the connection's will `offline`; empty after a clean disconnect |

`<file>` is the SHA-256 (hex) of the file's path in the project (`/`
between folders), `<session>` the application's session (a UUID in
lowercase). A session's presence is not under a project, as one
connection has one will and serves every project on the broker (which is
also why the connection is per prefix). Payloads are JSON with `format`
and `version` (1); a reader takes only the topic's format and version 1
and ignores fields it does not know. No email address is sent (the broker
may be more public than the repository).

| Format | Fields |
|---|---|
| `mitcad-live-lock` | `path`, `owner` ({`name`}), `session` (the holder's), `state` (`active`, `idle`), `taken_at`, `active_at`, `idle_since`, `idle_minutes`, `poll_seconds`, `commit` (of the lock ref) |
| `mitcad-live-request` | `kind` (`request`, `receipt`, `answer`, `withdrawn`), `session` (the sender's), `name`, `at`, `for` (the requester's session; receipts and answers), `answer` (`released`, `keep`, `declined`), `until`, `message` |
| `mitcad-live-version` | `branch`, `commit`, `session`, `name`, `at` |
| `mitcad-live-open` | `name`, `mode` (`editing`, `read-only`), `since` |
| `mitcad-live-session` | `state` (`online`, `offline`), `since` |

Everything received is checked as untrusted input: a packet's
remaining length at most 64 KiB, read only after that check (larger: the
connection ends, class `protocol`); more than 200 messages in a second
end the connection (`flood`), which connects again after the back-off
(the retained copies a broker sends at once after a subscribe count
apart, up to 2000 a second, so that a project with many designs open can
subscribe); topics only under the connection's prefix, of the forms
above, of a subscribed project or a followed session; no retained copies
of requests and versions; payloads at most 16 KiB of
UTF-8 JSON of the right format and version; ids as lowercase hex of their
length, sessions as UUIDs, times RFC 3339 between 2020 and 2100 (given
back in UTC), paths relative without `..`, a lock summary's path the one
its topic's id is of, branch names as git allows them (stricter),
`idle_minutes` and `poll_seconds` clamped to the project settings' bounds,
names 1 to 100 characters and messages at most 200 after cleaning (control
characters, bidirectional overrides and other invisible format characters
removed, whitespace collapsed); at most 64 retained messages per file and
10 000 per project. A message that fails is dropped and counted, never an
error.

### Commands

| Command | Fields | Answer |
|---|---|---|
| `connect` | `broker` (`mqtts://host[:port]`, port 8883, or `mqtt://host[:port]`, 1883: plain text), `prefix` (default `mitcad`; letters, digits, `-`, `_`, `/`), `session` (the application's; one per hub), `user`, `password` (only with `mqtts://` and a user: else the class `insecure`, before anything is sent), `ca` (a PEM file of certificate authorities trusted besides the system's) | `connection` (`c1`), `broker`, `prefix`, `user`, `tls`, `state`, `warning` (for `mqtt://`: the messages are plain text). Opens the connection of the broker, user and prefix, or gives the open one; with a new password, or when it is `offline` or `failed`, it connects again at once (with these `password` and `ca`) |
| `subscribe` | `connection`, or the fields of `connect`; `project` (the first commit id, 40 or 64 hex) | `connection`, `project`, `topic`, `state`; a `subscribed` event follows |
| `unsubscribe` | `connection`, `project` | `subscribed` (it was), `closed`: the project's open entries of this session are cleared first; the connection's last project closes the connection |
| `watch` | `connection`, `session` | follows a session's presence (`session` events); sessions named in a project's messages are followed without it, at most 512 per connection |
| `publish` | `connection`, `project` (subscribed on it), `message` (below) | `topic`, `qos`, `retain`, `connected`; the message as others will read it (checked, cleaned, times in UTC, numbers clamped), sent at once or after the reconnect |
| `disconnect` | `connection` (none: all), `wait_ms` (at most 10 000, default 0) | `closed` (the ids), `finished` (all disconnected within `wait_ms`): this session's open entries and presence cleared, DISCONNECT (no will), in the connection's thread |
| `status` | | `session`, `closed`, `connections` ([{`connection`, `broker`, `prefix`, `user`, `projects`, `state`, `error`, `retry_in_ms`, `connected_since`, `tls`, `connects`, `received`, `dropped`, `dropped_reasons` ({reason: count}), `inflight`, `queued`, `watched_sessions`}]): the lock details' MQTT state |
| `test` | the fields of `connect` but `session`; `timeout_ms` (per step, default 10 000), `text` | `ok`, `broker`, `prefix`, `user`, `tls`, `topic`, `steps` ([{`step`: `connect`, `sign_in`, `subscribe`, `publish`, `receive`; `ok`, `ms`}], up to the one that failed), `error`, `warning`; with `text` the same as text for people. Project Settings' Test: a connection of its own subscribes to `<prefix>/test/<random>`, publishes once and waits for the message. Blocks: run it on a worker thread |
| `close` | `wait_ms` | as `disconnect` of all (quitting: `wait_ms` lets the others see a clean leave rather than the will); then `events` answers at once with `closed` (the reading thread ends) and `connect` fails (`closed`) |

The messages of `publish` (`type` and its fields):

| `type` | Fields | Sent |
|---|---|---|
| `lock` | `path`, `lock`: {`owner` ({`name`}; lock.json's owner may be given, its `email` is not sent), `session` (default this session), `state` (default `active`), `taken_at`, `active_at` (default now), `idle_since`, `idle_minutes`, `poll_seconds` (default the settings' defaults), `commit`}, or null: released | retained, QoS 1 |
| `request` | `path`, `name`, `message` (optional) | QoS 1 |
| `receipt` | `path`, `name`, `for` | QoS 1 |
| `answer` | `path`, `name`, `for`, `answer`, `until` (with `keep`), `message` | QoS 1 |
| `withdrawn` | `path` | QoS 1 |
| `version` | `branch`, `commit`, `name` | QoS 1 |
| `open` | `path`, `name`, `mode`, `since` (default now) | retained, QoS 1 |
| `closed` | `path` | the open entry cleared |

The session keeps its own retained state (its locks' summaries and its
open entries) and publishes it again after each reconnect, as the broker
had it last; a lock summary of another session (a hand-over) is published
once, and another session's summary received for one of this session's
locks (a takeover) ends that. QoS 1 messages without a PUBACK are sent
again after 20 s and after a reconnect; while offline up to 256 wait.

### Events

`events(timeout_ms)` answers `{"events": [...], "lost": n, "closed":
bool}`: at most 1000 events a read, `lost` those pushed out by the limit
of 10 000 waiting. Every event has `type` and `connection`; those of a
project `project`, `retained` (the broker's retained copy, after a
subscribe) and `own` (sent by this session).

| `type` | Fields |
|---|---|
| `state` | `broker`, `prefix`, `state`: `connecting`, `connected`, `offline` (connects again in `retry_in_ms`: 1 s doubling up to 5 min, ±20 %), `failed` (not again until a new `connect`: `auth_failed`, `certificate`, `refused`, `invalid`), `closed`; `error` ({`class`, `message`} or null) |
| `subscribed` | `project`, `error` (the broker refused): after each SUBACK, also after a reconnect: what was known of the project's retained topics is to be forgotten, their retained copies follow |
| `lock` | `file`, `lock` (the summary, checked) or null (released) |
| `request` | `file`, `kind`, `session`, `name`, `at`, `for`, `answer`, `until`, `message` (fields not sent are absent) |
| `version` | `branch`, `commit`, `session`, `name`, `at` |
| `open` | `file`, `session`, `entry` ({`name`, `mode`, `since`} or null: closed), `cleared` (true: cleared on the broker by this session because that session went offline; given once the broker acknowledged it) |
| `session` | `session`, `state` (`online`; `offline`: its connection was lost, the will; `left`: it disconnected cleanly), `since` |
| `dropped` | `reason`, `topic` (cleaned, at most 200 characters), `count` (the connection's total; one event stands for a run of drops) |

Error classes: `invalid` (a wrong command or field), `insecure` (a
password without TLS), `network`, `timed_out`, `certificate` (not
trusted, another host name, expired; or no root certificates on the
computer), `tls`, `auth_failed` (the user name or password refused, not
authorised; in `test` also a topic the broker does not let the user
read or write), `refused`, `protocol` (the broker broke MQTT's rules or
sent a packet over 64 KiB), `flood`, `closed`, `internal`.

When a session goes offline (its will), the sessions that follow it
clear its open entries on the broker (they become `open` events with
`cleared` once the broker has acknowledged the clearing, so that a
session subscribing after that event does not get them); its lock
summaries stay, as its lock refs do. Another session's open entry is
given only while that session is known to be online: the retained copies
after a subscribe come before the session's presence, so an entry waits
until its presence says `online` (then it is given), `offline` (then it is
never given and is cleared on the broker, as above, without an event) or
nothing yet (a session that left, or whose presence has not come: it
waits). A closing is given only for an entry that was given. When the
broker refuses the subscription to a session's presence, or the limit of
followed sessions is reached, its entries are given as they come.

`mitcad-cli live test <broker> [--prefix P] [--user U] [--ca FILE]
[--timeout S] [--json]` runs `test`, the password from
`MITCAD_MQTT_PASSWORD`. Tests: `core.vcs` (`remote::mqtt`: packets,
limits, payloads, the cleaning of text, a seeded random run of mutated
input, and scenarios against a broker in the test and against mosquitto
when it is installed: TLS with a certificate authority made with openssl,
the will (seen by a follower and by a newcomer), retained messages,
reconnecting, one connection for two
projects, a flood, a password refused over plain text), `core.bridge`,
`cli.live_*`; fuzz targets in `core/vcs/fuzz`.

### The project's id

| Command | Fields | Answer |
|---|---|---|
| `project_id` (a `Project` command) | | `project`: the first commit of HEAD's first-parent chain (hex), the same in every clone; null before the first version |

The application subscribes a Cloud project under it
(`app/files/LiveController.cpp`, [app/COMMANDS.md](../../../../app/COMMANDS-2.md#live-updates)).
Test: `core/vcs/src/tests.rs`
(`the_project_id_is_the_first_commit_of_the_history`).

## Readers of files in the application's process

<!-- mcp: internal -->

The application reads whole CAD files only in its import process
(`mitcad --import-worker`), including the listings asked before an
import (`list_references` of `import_f3d_timeline`, `list_links` of
`import_rvt`). The queries and commands that read a file the
user chose in the application's own process run that reader guarded: a
panic in it (a reader's bug that a broken or hostile file reaches) is
the query's or command's error, `<file>: the file's reader failed (an
internal error): <the panic's message>`, instead of an abort of the
application at the bridge. Guarded: the `dxf_info` and `svg_info`
queries, `sketch.import_dxf` and `sketch.import_svg`, and the read of
`import_print_profile` (a 3MF project, a preset or a bundle), and the
read of each installed preset `import_slicer_presets` imports (the
preset with those it inherits from; a broken preset file is that
command's error, not an abort). The
readers return data of their own, so nothing of the document is half
changed by such an error (`mitcad_model::reader_guard::catch_panic`).

For tests, `MITCAD_TEST_PARSER_PANIC=<file name or path>` makes the
reader of that file panic: the guarded readers return the error above,
and the listings in the import process end that process.

Tests: `reader_guard::tests` (`core.model_base`: a panic with its
message, a result passed on), `test_reader_panic_is_an_error`
(`core.bridge`: `dxf_info` with the hook returns the error, the process
goes on and answers the query again), `tools/ui-import-listing-test.sh`.

## Fields of a newer MitCad's design

A design file's top-level fields that this build does not know are
ignored when it is read: a newer MitCad wrote them (`future_notes`, say),
and a field added later must not keep this build from opening the
design. Unknown fields inside the known ones (a feature's, a
parameter's) and a newer `version` are errors
(`core/model/src/file/mod.rs`).

- Opening names them in the first of `load_warnings` (and the `document`
  query's `warnings`): ``this design was written by a newer MitCad: the
  fields `future_notes`, `next_future_note` were not read`` (`the field … was`
  for one).
- The document keeps them with the file it was read from
  (`Document::unknown_fields`; none for text read without a path: a
  version's; recovered work takes them from its file, below). This build
  cannot write them back: a save
  over that file drops them, and then clears them; a save to another
  file keeps them, so a later save over the first file still drops them
  (`Document::fields_dropped_by_saving(path)`).
- The application warns on opening (a warning in the status bar or the
  message band, "This design was written by a newer MitCad: future_notes,
  next_future_note not read. Saving over it drops them.") and asks before it
  writes over the file: **Save and Drop Them**, **Save As…** (a new file;
  the old one stays as it is) or **Cancel** (nothing written). An MCP
  `document_save` that would write over it is refused, naming the
  fields, and asks nothing (`docs/mcp.md`). `mitcad-cli` (`--save`,
  `convert`) writes without asking and says on stderr
  `warning: <path>: saving over this design drops the fields …`.

| Query | Fields | Result |
|---|---|---|
| `unknown_fields` | optional `path` | `fields` (names, sorted): the top-level fields of the design file read that this build did not read, `cam` among them when it could not be read ([below](manufacturing.md#a-cam-section-that-cannot-be-read)); with `path`, those a save to `path` drops (all of them when `path` is that file, by any spelling of its path; none for another file). `file`: the file they were read from (null for none). When `fields` has any: `unreadable`, those of them this build knows but could not read (`[{"field": "cam", "reason": "two setups or operations have the same id"}]`, else `[]`), and `message`: the open warnings (one a line), or with `path` the save's (``saving over this design drops the fields `future_notes`, … that a newer MitCad wrote and this MitCad did not read``; for the CAM ``saving over this design drops its CAM (machines, setups and operations), which this MitCad could not read``). Class file IO: it is about the saved file |

Work recovered from an autosave is read from the autosaved
text, which has neither these fields nor a CAM section that could not be
read ([below](manufacturing.md#a-cam-section-that-cannot-be-read)): the application has the
recovered document keep what its file has with `keep_fields_not_read`, so
that it warns again and a save over that file asks first (an MCP save is
refused), as for the design opened from it.

| Command | Fields | Result |
|---|---|---|
| `keep_fields_not_read` | `path` | What the design file at `path` has that this build does not read (the fields a newer MitCad wrote; the CAM section when it cannot be read, with why) kept with the document as if it had been read from that file, in place of what it kept; nothing else of the file is read. Answers as the `unknown_fields` query without `path`. A missing file has nothing to drop: nothing is kept. Text at `path` that is no design file this build opens (invalid JSON, a newer `version`) is refused, and the document keeps what it had. No undo step, nothing recomputed, the design unchanged. Class file IO: it reads that file |

Tests: `core/model-tests/files/src/unknown_fields_tests.rs` (ignored and
named, the saved file without them, unknown feature fields refused;
the save path's flag kept by a save to another file and cleared by a save
over the file read), `core/model-tests/files/src/recovered_fields_not_read_2587_tests.rs`
(`keep_fields_not_read`: recovered text keeps its file's fields and CAM,
the same save question, a save over the file clears them; a file that
reads and a missing one keep nothing; text that is no design refused),
`tools/ui-unknown-fields-test.sh` (mitcad-cli's
warnings; Floating: the warning, Cancel and Save As; Docked: Save and Drop
Them) and `tools/ui-unreadable-cam-recovery-test.sh` (with the CAM below).

## MitCad Cloud

The commands of MitCad Cloud projects (`core/cloud`, `mitcad_cloud::api`;
the bridge's `cloud_command`, `mitcad-cli cloud command <json>`). MitCad
Cloud is a hosted service with a REST API (the service's OpenAPI
document, copied as `core/cloud/api/openapi.yaml`), not git. A command
names its service (`service`, the address: `https`, or `http` only to this
computer) or a working copy (`root`, a folder inside one, whose state
names the service). Every answer has `error` (null, or `class`, `message`
and `detail`) and `session` (null, or `{"refresh_token", "generation"}`: a
rotated refresh token the application stores in place of the one it
keeps; a higher generation is newer; a command with `leave_session` true
answers null and leaves it to the next command). A failed command that names a
working copy also answers its `status`.

Error classes: `signed_out`, `sign_in_ended` (sign in again),
`network` (offline; saves wait), `not_found` (deleted, or no access:
the service answers both alike), `forbidden` (no right for it),
`locked`, `lock_required`, `not_newest` (a lost race), `quota_exceeded`,
`name_taken`, `bad_request`, `too_many_requests`, `timed_out`,
`cancelled`, `invalid` (no working copy there, a path outside it) and
`other`. Messages are words; ids and tokens are never in them.

**Sign-in** (OAuth 2.0 authorization code with PKCE and a loopback
redirect; tokens never written to disk by the core):

| Command | Fields | Answer |
|---|---|---|
| `sign_in_start` | `service` | `pending` (the key of the sign-in), `url` (the address to open in the browser, also shown to copy); a listener on 127.0.0.1 waits |
| `sign_in_wait` | `pending` | `account` once the browser came back and the code was traded (5 minutes at most: `timed_out`; refused in the browser or cancelled: `cancelled`) |
| `sign_in_cancel` | `pending` | `cancelled` |
| `resume` | `service`, `refresh_token` | `account` (the application's start, with the token from the keychain) |
| `sign_out` | `service` | `signed_out`; the token revoked, the live events stopped |
| `session` | `service` | `signed_in`, `account` |

**Browsing and projects:**

| Command | Fields | Answer |
|---|---|---|
| `browse` | `service` | `account`, `spaces` (the personal space first; `root_id`, `kind`, `role`), `shared` (resources granted to the user outside their spaces) |
| `children` | `service`, `id` | `items`: folders, projects or files with the user's `access` (null: listed without access; a Restricted one the user cannot read is not listed at all) and a project's `licence` |
| `open` | `service`, `id` (a project, or a file shared alone), `dir` | `root`, `pulled`, `status`: the working copy made in `dir` (or brought up to date when it is that project's already) |
| `create_project` | `service`, `parent_id` (a space root or folder), `name`, `dir`, `licence` (optional: an SPDX id the service takes, CC-BY-4.0, CC-BY-SA-4.0, CC-BY-NC-4.0, CC-BY-NC-SA-4.0, CC0-1.0, MIT, Apache-2.0, CERN-OHL-P/W/S-2.0; another is refused, `bad_request`), `upload_existing` or `source` (optional), `history` (`all`, with `source`) | `root`, `project` (with its `licence` as the service keeps it), `queued`, `uploaded`, `history_versions`, `status`: a new project with its marker; `upload_existing` uploads the files in `dir`; `source` copies a local project's designs (`*.mitcad`), its marker and picture and its stores (B-rep and 2D drafting) into `dir` first (Move Project to MitCad Cloud; the source stays as it is; every other file, such as `.gitignore`, `.gitattributes`, notes or the marks of its releases (`.mitcad/releases/`), stays behind, and a source without a design is refused, `invalid`; `upload_existing` likewise uploads only those), and with `history` `all` every saved version of each design is uploaded first, oldest first (its git history; a version's B-rep and 2D drafting files from that version), the folder's unsaved changes then as the newest |

**A working copy** (`root`): a folder laid out as any project, its state
in `.mitcad/local/cloud.json` (never uploaded; `inspect_folder` reports
it as `mitcad_cloud`). A version is a file's whole content: a design
file's B-rep files and its drawings' 2D drafting files go as its blob
references (a drafting file as zlib data of its JSON, so that both kinds
are named by their decompressed data). A save whose design names stored
data that is missing or damaged is refused (`invalid`) and waits.

| Command | Fields | Answer |
|---|---|---|
| `status` | | no network: `service`, `space`, `project`, `role`, `license`, `files`, `no_access` (paths listed without access), `waiting` (each save not uploaded: `path`, `saves`, `size`, `first_saved`, `last_saved`, `state` `waiting` / `conflict` / `locked` / `quota_full` / `forbidden` / `gone`, `newer` of a lost race: `author_name`, `number`, `created_at`; `holder` of a lock; `can_save_copy` of a save that needs a choice, `conflict`, `forbidden` or `gone`: whether `resolve` can save it as a new file beside the other), `waiting_files`, `waiting_saves`, `waiting_bytes`, `needs_choice`, `last_upload`, `last_failure`, `signed_in` |
| `project_tree` | | no network: the Projects panel's row, as a project's own `project_tree` answers ("Folders and designs"): `folders`, `designs` (`recorded`, `changed`, `version` with `number`, `time`, `date`, `author`; `lock` null), `read` (its `files`; `history` false), `kind` `mitcad_cloud`, `display_name` (the project's name) and `mitcad_cloud` (`space`, `project`, `role`, `waiting_files`, `needs_choice`, `last_failure`, `no_access`) |
| `file` | `path` | no network: `in_cloud`, `no_access`, `role`, `number`, `author_name`, `saved_at`, `waiting`, `linked_no_access` (linked designs whose files the user cannot read) |
| `save` | `paths`, `from` (optional, with one path: the SHA-256, in hex digits, of the content the file had when it was last compared before the write; for a file that was missing then, of the content the design was opened from or last saved with) | `queued`: saves recorded for upload (a file equal to its version is not); the base version kept from the first waiting save. A file MitCad Cloud does not take (no design, nor a file MitCad itself saves in the project) is refused, `invalid`, and nothing of that save is recorded |
| `upload` | `client` (optional, shown with a lock) | `uploaded` (`sent`, `held`, `taken` (left out when empty), `stopped`: the failure that holds for every file: offline, the storage full, the sign-in ended), `status`; a design's lost race in which one side changed only what is hidden or shown, or nothing, asks nothing: the save goes on the newest version, or, when it had changed only that, the newest version takes its place in the folder (`taken`, the save kept in `.mitcad/local/cloud-copies/`); missing blobs first, then each version on its base; a lock taken when none is held, its file named in `uploaded`'s `locks` (left out when there is none): it stays taken until `lock_release`, which the app sends when no window has that design open. The project's picture `.mitcad/preview.png` (the app writes it with a save) goes first and never waits for a choice: a lost race goes on the newest version, a file someone else holds, that is gone or not editable leaves the queue (neither sent nor held), and its lock is released after each version |
| `pull` | | `pulled` (`added`, `updated`, `removed`, `lost_access`, `kept`: files saved here meanwhile, left as they are, `no_access`, `skipped`), `status`: newer versions of files without waiting saves |
| `resolve` | `path`, `choice`, `saves` (optional: the `saves` of the `waiting` entry the user was asked about; without it, those that wait as the command starts) | `resolved` (`choice`: what was done, `copy`, `queued`, `saved_again`: the file was saved again since, so that save stays), `status`: `keep_mine` (uploaded on the newest version), `take_theirs` (mine kept in `.mitcad/local/cloud-copies/`), `save_copy` (mine as a new file "… (mine)", theirs taken; where `can_save_copy` is false, of the project's marker or picture, of a file shared alone or in a project the user only reads, done as `keep_local`), `keep_local` (mine kept on this computer only) |
| `lock`, `lock_acquire` (`idle`), `lock_release` (`hand_to`, `force`), `lock_request` (`message`), `lock_answer` (`request_id`, `answer` received / keep / declined), `lock_withdraw` (`request_id`), `lock_take_over` | `path` | `lock_state` (the service's lock and requests), `mine`, `role` |
| `access` | `path` (none: the project) | `resource`, `role`, `access` (who has access and why), `grants` (for a Manager), `can_manage` |
| `grant_add` | `path`, `email`, `role` | `grant` (a Manager's) |
| `grant_remove` | `path`, `grant_id` | `removed` |
| `usage` | | the space's `used_bytes` and `limit_bytes` |

What a transfer learned goes into the working copy's state file by file, as
the state is by then: a `save` during an `upload` stays queued, on the
version just stored, and a `pull` that stops half-way or is cancelled leaves
each file as the state says. An `upload` whose answer never came is found on
the service by its content the next time and is no lost race. A `save` of the
file during its `resolve` with `take_theirs`, `save_copy` or `keep_local` is
kept too: the save the choice was about is in `copy`, the later one stays the
folder's file and waits for a choice of its own, and the service's version is
not taken (`saved_again` true). When it was saved again before the `resolve`
began (more `saves` wait than given), nothing is done and `copy` is null. A
`save` while a move's saved versions go stays queued behind them.

A design's file written without a `save` yet counts as well: a `pull` neither
replaces nor removes a design that is not the version the working copy
recorded for it, nor one written while it is exchanged, and names it in
`kept`; a `resolve` leaves one written meanwhile in the same way
(`saved_again` true). The later `save` queues it on the version it started
from, and its `upload` waits for a choice (`conflict`, or `gone` for a file
that is no longer on the service).

The same holds for a design written just after a `pull` or a `resolve`
replaced or removed its file, when `save` gets `from`: the working copy
remembers what a design's file was before (its last 8 contents), and a save
made over one of these goes on the version that content was, so that its
`upload` waits for a choice. Otherwise the save goes on the version recorded:
without `from`, with the content of that version (what the user agreed to
overwrite) or with one the working copy does not know. A save of a file whose
earlier save still waits stays on the version of that one.

**Live events** (the service's WebSocket on a thread of the core's own,
reconnecting after a pause that grows to a minute):

| Command | Fields | Answer |
|---|---|---|
| `watch` | `service`, `resource_ids` (projects or files; empty stops) | `{}` |
| `events` | `service` | no network: `watching`, `connected`, `problem`, `events` since the last call (`type` `version.created`, `lock.acquired`, `lock.renewed`, `lock.released`, `lock.requested`, `lock.answered`, `resource.changed` or `resource.deleted`, `resource_id`, `project_id`, `version_id`, `account_id`, `at`, `lock`) |
| `unwatch` | `service` | `{}` |

`mitcad-cli cloud test-server [--port N] [--address-file FILE] [--scenario
journeys]` serves the in-process stand-in for the service the tests use
(`core/cloud/src/fake`): two accounts, an organization's project with a
Restricted file, a file shared alone; `/fake/…` controls drive it
(`/fake/lock-request` with `{"as", "path"}` asks for a file's edit lock as
that account, `/fake/grant` with `{"as", "path", "role"}` gives it a role on
a file; `/fake/hold-releases` with `{"hold": true}` leaves the edit locks'
releases unanswered until `false`, at most 60 s; `/fake/hold-uploads` the
same for a design's new version, which is stored at once;
`/fake/hold-answers` with `{"of": "<text>"}` for every request whose
`METHOD path` holds the text, which is carried out at once, until `{}`). Its
scenarios answer the user's versions of designs, not of the project's own
`.mitcad/` files (the picture each save writes).


## MitCad Cloud: feedback

Help › Send Feedback and the crash and internal-error reports of a
signed-in user go to MitCad Cloud (`core/cloud`, `mitcad_cloud::feedback`;
the same `cloud_command` and answer rules as "MitCad Cloud" above; the
service's paths `/feedback/…` and `/uploads/…` of its OpenAPI document).
Every part of a report has a visibility, `public` or `private` (the
reporter, MitCad's developers and, for an organisation's member, its
admins and support contacts): the text (the report's own: a private text
makes the whole report private), the diagnostics, and each attachment by
its section, `screenshot`, `logs`, `design` (the design's zip) or `files`
(added files). A `design` attachment is always private: the core sends it
so whatever it is given, and the service refuses public (`bad_request`,
code `design_private`). The application masks the text and the diagnostics before
the preview; the core sends what it is given.

A report is first written into the application's outbox (`outbox`, a
folder): its fields, copies of its attachments (`owned` ones, made for the
report, are moved) and how far its upload got. Sending creates the report
at the service, uploads each attachment in chunks at the offset the
service has (a broken chunk continues from what arrived), then submits it;
nobody else sees it before. Offline, signed out or the service busy, it
waits in the outbox (`waiting` in the answer, failures included) and goes
with `feedback_retry`; one the service refuses is removed. Whoever sends a
report holds its entry's lock file (`sending.lock`), so a `feedback_retry`
of another window or another MitCad passes it over (`sending` in the
answer); a cancelled `feedback_retry` leaves the report waiting. A crash's or an
internal error's `duplicate_key` (`mitcad-<hash>`) joins the issue with the
same key as an occurrence.

Error classes beyond "MitCad Cloud"'s: `too_large` (more than the policy's
`max_report_bytes`, without one the service's own default, 512 MiB
(`MAX_REPORT_BYTES`), or `max_attachments`; refused before anything is sent, the message names the largest file); `forbidden` with the code
`policy_private` (public asked under an organisation's policy that forces
private).

| Command | Fields | Answer |
|---|---|---|
| `feedback_policy` | `service`, `without_account` (optional: request the public Community policy without a token) | `policy`: `organisation_name` (null: a Community user), `forced_private`, `defaults` (the preselected visibility of `text`, `diagnostics`, `screenshot`, `logs`, `design`, `files`; Community: text and diagnostics public, the rest private), `max_report_bytes`, `max_attachments` |
| `feedback_send` | `service`, `outbox`, `report` (`kind` bug / wish / other, `title`, `text` Markdown, `text_visibility`, `diagnostics`, `diagnostics_visibility`, `duplicate_key`, `version`, `platform`, `contact`: only MitCad's team sees it), `attachments` (`path`, `name`, `section`, `visibility`, `owned`), `policy` (optional: the answer of `feedback_policy`; a forced policy makes every part private) | `report` (`id`, `issue_id`, `number`, `title`, `status`, `visibility`, `organisation_name`, `url` the issue's page, `duplicate_of_known`, `occurrences`, `attachments`), `waiting`; progress "Sending <name>" with a percentage; Cancel removes it |
| `feedback_retry` | `service`, `outbox` | `sent` (reports), `refused` (titles), `waiting` (those being sent included), `sending` (how many another one sends now) |
| `feedback_waiting` | `outbox` | no network: `waiting`, `titles` |
| `feedback_reports` | `service` | `items`: the user's own reports, newest first, with their issue's `status` (new, needs_info, confirmed, planned, in_progress, fixed with `fixed_in`, wont_do, duplicate), `visibility`, `replies_count`, `last_reply`, `updated_at` |
| `feedback_report` | `service`, `id` | `report` with its `replies` (`author_name`, `staff`, `text`, `created_at`) |
| `feedback_similar` | `service`, `q` | `items`: at most 5 issues like the words (public ones and the user's organisation's private ones): `id`, `number`, `title`, `status`, `votes`, `url` |
| `feedback_known` | `service`, `key` (the duplicate key, with or without `mitcad-`) | `known`: the issue the key belongs to when the user may see it (a private one of theirs or their organisation's first, else the public one; null for none): `id`, `number`, `title`, `status`, `fixed_in`, `visibility`, `occurrences`, `url` |
| `feedback_answer` | `service`, `issue_id`, `text` (at most 10000 characters) | `answered`: the reporter's answer to MitCad's team, seen as the report is; it shows in the report's `replies` (`staff` false), and an issue that needed info goes back to new |
| `feedback_me_too` | `service`, `issue_id`, `diagnostics`, `version`, `platform` (optional) | `me_too`: a vote, a subscription and the masked diagnostics as a private occurrence |

The stand-in for tests (`fake`, `mitcad-cli cloud test-server --scenario
feedback`) answers these, with the controls `/fake/feedback-policy`
(`organisation`, `forced`, `max_report_bytes`, `limited_reports`: that
limit holds for so many reports more; `issue_files` false: a service
without added files), `/fake/feedback-break`
(`after_bytes`: the next chunk breaks off), `/fake/feedback-reply`
(`title`, `text`, `status`, `fixed_in`; the scenario `feedback` answers each
new issue so), `/fake/feedback` (everything, as
MitCad's developers see it) and `/fake/feedback-public` (what a visitor
sees).

## MitCad Cloud: the app as an identity

The installed application can send reports and read the replies without an
account (`core/cloud`, `mitcad_cloud::identity`; the same `cloud_command`
and answer rules as "MitCad Cloud" above; the service's contract is its
`docs/app-identity.md`). At the first "Send without an account", after the
person acted, the core makes an Ed25519 key pair, solves the service's bot
check (`GET /auth/challenge`: the number whose SHA-256 of the salt and the
number is the challenge, ALTCHA's format), signs a fresh challenge and
registers the public key: an account of kind `installation`, without an
e-mail address. The answer gives the key (base64url of its PKCS#8
document) for the application's keychain; it never goes anywhere else.
Every sign-in signs a new challenge (the UTF-8 of `mitcad-cloud-key-v1`,
the purpose `register` or `signin`, the service's address without a
trailing slash and the challenge, joined by `\n`): there is no refresh
token, and `session` stays null. When the access token expires (or the
service answers 401) the core signs a new challenge itself. The token's
scopes are `feedback comment identity`: the `feedback_*` commands, the
notices and the web link work; projects answer `forbidden` (code
`insufficient_scope`). An account the person made ordinary on the web (an
e-mail address or GitHub added) keeps working with the key: its `kind` is
`ordinary` at the next sign-in; after a merge the key signs in to the
other account (another `id`).

| Command | Fields | Answer |
|---|---|---|
| `installation_register` | `service`, `display_name` (optional; the service's "MitCad app user" when left out) | `account` (`kind` `installation`, `limited`), `installation_key`: the session started; progress "Solving the bot check", "Registering this computer". Refused: the service's own words in `message` (`too_many_requests` for the network's hourly or daily limit of new app accounts). One at a time for each service: a second one waits and answers with the identity the first one made |
| `installation_resume` | `service`, `installation_key` | `account` (the application's start); a key the service does not know (a reinstall, the account deleted) answers `sign_in_ended` with the code `unknown_key`: the application forgets it |
| `session` | `service` | as above, with `installation` true for the app's identity |
| `notices` | `service`, `unread` (default true) | `items` (`id`, `kind` `feedback.reply`, `feedback.status`, `feedback.merged`…, `title` the issue's, `detail`, `link` a path, `url` it absolute, `created_at`, `read`), `unread` |
| `notices_read` | `service`, `ids` or `all` | `unread` after it |
| `web_link` | `service`, `next` (optional: a path on the site, `/feedback/12`) | `url`, `expires_at`: the one-time web sign-in (`{service}/auth/app-link…#code=…`, the code in the fragment, once within 60 seconds) to open in the browser at once; an address not on the service is refused |

The stand-in (`fake`) registers keys behind a bot check of a trivial
difficulty (`maxnumber` 20), signs in with them, notices each reply and
status change to the issue's reporters, and serves the link's landing page
`/auth/app-link`. Its controls: `/fake/identity` (the installation
accounts, the links made and the landing page's visits, the notices),
`/fake/identity-bot-check` (`enabled`), `/fake/identity-ordinary`
(`email`: an address added on the web) and `/fake/identity-merge` (`into`:
every installation account merged into the account with that address).

## MitCad Cloud: the community

The community's gallery and the fork of a publication into the user's own
projects (`core/cloud`, `mitcad_cloud::community`; the same `cloud_command`
and answer rules as "MitCad Cloud" above; the service's endpoints are the
tag `community` of `core/cloud/api/openapi.yaml`). The gallery is public:
its commands work without a sign-in, and go with the account's access token
when the user is signed in with one (anonymous calls are limited per
address). The app's own identity browses as anonymous (its token's scopes
are the reports'). The fork needs an account: without one (no sign-in, the
app's own identity) it answers `signed_out` before anything is sent. The
application runs these only while MitCad Cloud is on (the Start page's
Community row, app/COMMANDS.md "The Start tab").

| Command | Fields | Answer |
|---|---|---|
| `community` | `service` | `categories` (names), `licences` (`id` the SPDX id, `name` for people, `url`, `attribution`, `share_alike`, `non_commercial`, `fork_to` the licenses a copy may carry, empty: none, `rule` in words), `subscriptions` (whether MitCad Cloud has [Libraries for subscribers](linked-designs.md#libraries-for-subscribers)) |
| `publications` | `service`, `q` (optional: full text over the title, tags, category and description, at most 200 characters), `category` (optional), `cursor` (optional: the page before's `next_cursor`), `limit` (optional, 1 to 48, default 24), `sort` (optional: `popular`, `new`, `forks`, `relevance`) | `items` (each `id`, `short_id`, `title`, `licence`, `category`, `tags`, `created_at`, `downloads`, `remixes`, `author` (`handle`, `name`), `thumbnail_url`, `summary`, and `thumbnail_ord`: the thumbnail's `ord` for `publication_file` when `thumbnail_url` is the publication's own file, else null), `total`, `next_cursor` (null on the last page; a listing reaches at most the service's `community.max_page_depth` results) |
| `publication` | `service`, `ref` (an id or a short id) | `publication` (the service's `Publication`: `title`, `description` as written, `description_html`, `tags`, `category`, `licence`, `author`, `files` (`ord`, `kind` `image`, `thumb`, `viewer` or `download`, `name`, `media_type`, `size`, `width`, `height`), `designs`, `attribution`, `attribution_line`, `forked_from`, `publications`; `url` its page, made absolute when the service gives a path, empty when it is no web address), `account` (whether the session is an account's, which may copy it) |
| `publication_file` | `service`, `ref`, `ord`, `path` | `path`, `size`: the file (an image, the thumbnail) written to `path` whole (at most 32 MB); nothing written on a failure |
| `publication_fork` | `service`, `ref`, `licence` (optional: one the original's `fork_to` allows; default the original's), `name` (optional; default the publication's project's), `parent_id` (optional; default the personal space), `reuse` (optional, default false: an earlier fork of the same designs in the same place answered instead of a new one) | `fork` (`project` the new project, a resource with its `licence`, `files`, `attribution`, `attribution_text`, `reused`), `space_name` (the project's space, for its working copy's folder); then `open` makes its working copy. Refused: `signed_out` without an account, `bad_request` with the code `licence_not_allowed` for a license the original does not allow |
| `publish` | `service`, `project_id`, `space_id` (the project's space, where the pictures go as blobs), `title` (at most 200 characters), `category` (one of `community`'s), `licence` (an SPDX id of `community`'s licences), `description` (optional, Markdown), `tags` (optional, at most 12; left out: the project's), `files` (optional: the designs' file ids; left out: every design at its newest version), `images` (absolute paths of the pictures the app made, the first the thumbnail), `designs` (optional: absolute paths of the design files; the components of MitCad Cloud's libraries they use go with the publication, whose `subscriber_parts` are then those of closed libraries, [Libraries for subscribers](linked-designs.md#libraries-for-subscribers)) | `publication` (the service's `Publication`, as `publication`'s, `url` made absolute): the pictures the service lacks are uploaded first, then the publication is made (`createPublication`); the project's licence becomes the publication's. Refused: `invalid` without a title, category or licence (before anything is sent), `bad_request` for a category or licence the service does not take, `forbidden` without the project's Manager role |
| `project_public` | `service`, `project_id` | `project` (the service's `PublicProject`: `name`, `licence`, `tags`, `owner`, `public`, `readable`, `files`, `version_count`, `newest_at`, `publications` newest first, each `short_id`, `title`, `licence`, `created_at`, `current`, `designs` and, where the service gives it, `url` made absolute; `current_short_id`): the project card's "Published <date>" (`getPublicProject`, public) |

The stand-in (`fake`, `cloud test-server --scenario community`): Cleo
Example's five publications (Mechanical, Household, Tools, Enclosures;
CC BY 4.0, CC0, CC BY-SA 4.0, MIT, CERN OHL-S 2.0), each a project with one
design (the Hex key holder's with a body, for a linked insert), PNG
pictures made by the stand-in, the accepted licenses with their fork rules,
cursor pages by offset, and the fork as a copy of the designs' newest
versions in the caller's personal space under a free name (with `reuse` the
caller's earlier fork in the same place again; a draft's by
`POST /projects/{id}/fork`), and publishing by a project's
Manager with the gallery's categories and licenses, every derived file
uploaded into the project's space first; a project's public page lists its
publications newest first, and the gallery only each project's newest. Its
control `/fake/community` lists the publications and the forks made.

### Drafts and Insert from Community

Every project of a personal space is in the community from its first save,
a **draft** or **published** (both public). The service
lists them in Explore over projects (`GET /projects`,
`listPublicProjects`): the published ones, and the drafts too only with
`include_drafts`; each card says which with `state`. A published project's
details are its current publication's (`publication`), a draft's its
public page's (`project_public`): a draft has no publication.

**Insert from Community** (`mitcad_cloud::community_parts`) fetches a
published project or a draft as a part into this computer's cache of
Community parts. It is a fork, as importing into one's own design is: a
publication is forked with `reuse`
(`forkPublication`), a draft as a project from its newest saved files
(`forkProject`, `POST /projects/{id}/fork`), into the account's personal
space (an earlier fork there is answered again; the service copies
nothing), and the fork's files are downloaded as a plain local folder (as
`download_copy`), which nothing uploads from. A part is taken from the
cache again without a fork or a download while its designs are those the
project shows at the same versions (a publication is a fixed snapshot;
a draft saved again is fetched again into the next free folder). Parts come
as MitCad projects only (no STEP, 3MF or STL).

| Command | Fields | Answer |
|---|---|---|
| `community_projects` | as `publications`' (`q`, `category`, `tags`, `cursor`, `limit`, `sort`: `new`, `popular`, `liked`, `forks`, `relevance`), and `include_drafts` (optional, default false: the drafts too, Show drafts) | `items` (each the service's `PublicProjectCard`: `id` the project, `name`, `title`, `state` (`draft` or `published`), `licence`, `category`, `tags`, `updated_at`, `published_at`, `publication_short_id` (its current publication; null for a draft), `owner` (`handle`, `name`), `thumbnail_url`, `summary`, `likes`, `remixes`, `downloads`, and `thumbnail_ord` as `publications`' items), `total`, `next_cursor` |
| `publication_part` | `service`, `ref` (a publication's id or short id) or `project` (a draft's project id), `dir` (the cache of Community parts), `licence` (optional: the fork's, one the original allows; default the original's) | `root` (the part's folder: `<dir>/<service key>/<publication id>`, a draft's `<dir>/<service key>/draft-<project id>`, the service key the first 16 hexadecimal digits of the SHA-256 of its address; a fetch that fails or is cancelled removes its folder; one that MitCad's end cut off, or of older versions, is left and the next free name, `<name>-2`, … taken; a part is fetched once at a time: a second fetch waits and takes it from the cache), `designs` (the project's MitCad designs in the folder, absolute, in its order), `cached` (true: taken from the cache, nothing sent but the publication's or the draft's page), `part` (the record kept beside the files as `community-part.json`: `format` `mitcad-community-part`, `version` 1, `service`, `publication` (`id` and `short_id` (empty for a draft), `url`, `title`, `licence`, `author`, `author_handle`, `project_id` the original project, `project_name`, `created_at` (a draft's newest save), `attribution_line`, `state` `published` or `draft`), `fork` (`project_id`, `licence`, `reused`), `attribution` and `attribution_text` (the fork's), `designs` (`path`, `file_id`, `version_id`, `number`: the versions fetched, so that a newer publication of the project can be offered later), `fetched_at`). `ATTRIBUTION.txt` beside them holds the attribution text. Refused: `signed_out` without an account for a part not in the cache (before anything is forked or written), `invalid` for a project without a MitCad design, the fork's refusals |

The application inserts the part's design linked, with its origin, license
and attribution in the component's properties (app/COMMANDS.md, "Insert
from Community").

### Open from the Community

A publication looked at read-only (`mitcad_cloud::community_open`; the
Start page's Open, app/COMMANDS.md "The Start tab") is no import: nothing is
forked and no account is needed. The service gives its MitCad files for
`open` (`requestPublicationDownload`) with the account's
token when the user is signed in with one, else as to a visitor (the app's
own identity too; a limited number a day for an address): an address whose
zip is a MitCad project folder. It is kept in the cache of Community parts
as `publication_part` keeps a part, and a part is taken from the cache
again by the same rule, whether Open or Insert from Community fetched it.
`publication_part` takes only a part that a fork brought: one that was only
opened is forked then, into the next free folder.

| Command | Fields | Answer |
|---|---|---|
| `publication_open` | `service`, `ref` (a publication's id or short id), `dir` (the cache of Community parts) | `root`, `designs`, `cached` and `part` as `publication_part`'s; in `part`, `fork` has an empty `project_id` when no fork was made, `attribution` lists the originals and then the publication itself, and `attribution_text` is the service's `ATTRIBUTION.txt`. The zip is refused before anything is written when an entry's path leaves the folder, is a link or a special file or is there twice (in another case too), or when it is over 1 GiB, 2 GiB unpacked or 20 000 files; an entry that is no design, no file of `.mitcad/` and not the attribution is left out. Refused: `signed_out` with the code `sign_in_needed` (a service that gives the files to accounts only), `forbidden` with `project_not_public` (the project was made private after it was published), `too_many_requests` (the day's opens without an account are used up), `invalid` with `no_design`, `too_large`, `other` with `bad_package` (a damaged or refused zip) or `bad_answer` (an address that is not the service's own) |

The stand-in gives every seeded publication's files so, with or without a
sign-in; its `/fake/community` also counts the addresses given (`opens`).

## MitCad Cloud: spaces and reorganizing

The account's spaces and the changes the Start page's groups make in them
(`core/cloud`, `mitcad_cloud::spaces`; the same `cloud_command` and answer
rules as "MitCad Cloud" above; the service's endpoints are `listSpaces`,
`getAccountUsage`, `getSpaceUsage`, `updateResource`, `deleteResource` and
`createResource` of `core/cloud/api/openapi.yaml`). A space's top level
and a folder are listed with `children`. A move keeps the project's
history, rights and links: only its folder changes. The service's rules
apply: a move, rename or delete needs the Manager role (`forbidden`), a
move stays in its space, a name already in the target is refused
(`name_taken`), and a private project in a personal space needs Pro
(`pro_required`).

| Command | Fields | Answer |
|---|---|---|
| `spaces` | `service` | `account`, `plan` (the account's plan, `community` for the free one, `pro`; "" when the service did not answer it), `spaces` (each the service's `Space`, the personal one first, with `usage`: `used_bytes`, `limit_bytes` (null: none), or null where it could not be read; a personal space's is the account's `personal_space`) |
| `folder_create` | `service`, `parent_id` (a space root or folder), `name` (trimmed, without a slash, at most 200 characters) | `resource`: the new folder |
| `resource_rename` | `service`, `id`, `name` (as `folder_create`'s) | `resource` with its new name |
| `resource_move` | `service`, `ids` (folders and projects, moved in order), `parent_id` (a space root or folder of the same space) | `moved` (each `id`, `name`, `from` its folder before, `resource`), `refused` (null, or `id` and `error` of the first one that did not move after others did); the command fails when the first one cannot move |
| `resource_private` | `service`, `id` (a project), `private`, `licence` (needed when `private` is false: the license it is public under) | `resource` with `private` and `licence`; `pro_required` without Pro in a personal space |
| `resource_delete` | `service`, `id` | `deleted`: the folder or project with everything in it |
| `download_copy` | `service`, `id` (a project), `dir` (new or empty) | as `open`'s, with `copy` true and no `status`: the project's newest files in `dir` as a plain local project, without its MitCad Cloud state, so that nothing uploads from it |

`create_project` also takes `private` (a project kept private: Pro, or an
organization's space) and, with `source`, `part`: Move to MitCad Cloud as a
project per folder, one command per part, `part` a top-level folder of the
source whose contents become the new project's top, or "/" for the files at
the source's top alone; `history` `all` takes each part's own files'
history. A saved version that cannot go (it holds a chat conversation, or
data its design refers to is missing from the history) is refused
(`invalid`) before a project or a folder is made, for a part as for a
whole project. The working copies' `project_tree` names their `space_id` and
`project_id` under `mitcad_cloud`.

`create_project` with `design` (a design file's path, not with `source`;
Publish Design to MitCad Cloud) makes a project of its own
from a copy of that one design: the file as it is saved, at the new
project's top under its own name, with the B-rep and 2D drafting files it
refers to from the stores of the project that holds it (none for a design
outside a project). Nothing else of its folder or project goes, and both stay as
they are. A file that is not a design, B-rep data or drafting it refers to
that is missing, or `design` with `source` is refused (`invalid`) before anything
is made in MitCad Cloud.

The stand-in (`fake`, `cloud test-server --scenario groups`): the seeded
world with Ada Example's space holding the folder Workshop (the project Roof
trusses), the empty folder Archive and the projects Terrace and Lamp shade,
on the free plan with 5 GB, and the gallery's categories Mechanical,
Household, Tools and Enclosures for `publish`; `--scenario groups-pro` the
same on Pro with the
private project Prototype jig. Personal spaces take folders there. Its
control `/fake/spaces` lists every folder and project with its path and
whether it is private.

## MitCad Cloud: the activity

The account's activity on its own things, for the Start page's MitCad
Cloud card (`core/cloud`, `mitcad_cloud::activity`; the service's
`GET /activity` and `POST /activity/read`; the same
`cloud_command` and answer rules as "MitCad Cloud" above): a vote up on its
publication (`vote`), a comment on its publication, library or reported
issue (`comment`), a public remix of its publication (`remix`), MitCad's
reply on its report (`reply`) and a new follower (`follow`), newest first,
the last 90 days. Each entry is one of the account's in-app notices (the
same id): marking it read here marks it under the site's bell too, and a
new one comes on the live events (`events`) as `notification.created`, its
`resource_id` the account, whatever the stream follows. Only an account's
own sign-in reads it: without a sign-in the commands answer `signed_out`,
and as the app's own identity `forbidden` with the code `no_account` (the
service's own answer for it), both before anything is sent.

| Command | Fields | Answer |
|---|---|---|
| `activity` | `service`, `unread` (optional: only the unread), `limit` (optional: 30 by default, at most 100), `cursor` (optional: the previous page's `next_cursor`) | `items` (each `id`, `kind`, `actor` the name people see, "MitCad team" for a reply, `actor_handle` or null, `title` what it is about (a follow: the follower's name), `detail` the comment's or reply's start or the remix's name, `link` the page's path on the site (`/m/abc123`, `/p/<id>`, `/feedback/12`, `/libraries/<key>`, `/u/<handle>`), `url` the same page's full address (made from `link` when the service gives none), `subject_kind` `publication`, `project`, `feedback_issue`, `library` or `profile`, `subject_ref`, `created_at`, `read`), `unread` (the feed's, on every page), `next_cursor` (null: the last page) |
| `activity_read` | `service`, `ids` (at most 500) or `all` (the feed's entries only) | `unread`: the feed's unread count after it |

The stand-in (`fake`, `cloud test-server --scenario activity`): the seeded
world with Cleo Example and six entries in Ada Example's feed, newest
first: Ben's star on her publication Cable clip (unread), Cleo's star on
Hex key holder, Ben's comment on Cable clip (unread), Cleo's remix of Cable
clip (unread, a project's page), MitCad team's reply on her report 12 and
Ben following her. It pages by an offset cursor, answers an installation
token `403 no_account`, and sends `notification.created` to the account's
event streams for each new entry. Its controls: `/fake/activity` (every
entry with its feed's account, kind, title, link and read mark, and the
unread count) and `/fake/activity-add` (`for` the account's e-mail
address, `kind`, `actor`, `actor_handle`, `title`, `detail`, `link`,
`subject_kind`, `subject_ref`: a new unread entry).

## MitCad Cloud: the project card's details

The Start page's project card (app/COMMANDS.md "The Start tab") manages a
project's description and its designs' tags and publishes a 3D view of its
designs with the pictures (`core/cloud`; the same `cloud_command` and
answer rules as "MitCad Cloud" above; the service's
`updateResource`, `getPublicProject` and `createPublication` of
`core/cloud/api/openapi.yaml`). A project is a draft from its first save
and published by Publish (the service's `state`); a publication carries the
MitCad project, its pictures and the web's 3D view only (no STEP, 3MF, STL
or drawing files).

| Command | Fields | Answer |
|---|---|---|
| `resource_description` | `service`, `id` (a project), `description` (Markdown, trimmed, at most 20 000 characters; empty clears it) | `resource` with its `description` (left out when empty): the project's page's description in the Community, the one a publication without its own starts with. Refused: `invalid` when too long (nothing sent), `bad_request` for anything but a project, `forbidden` without the Manager role |
| `resource_tags` | `service`, `id` (a project or a design, a file whose path ends in `.mitcad`), `tags` (the whole list) | `resource` with its `tags` as the service keeps them (lower case, spaces as hyphens, at most 12). A design's need the Editor role on it, a project's the Manager role; a folder's or another file's are refused (`bad_request`). A design's tags find its project in the search and count in `tags_suggest` |
| `publish` | as "MitCad Cloud: the community" says, and `viewer` (optional: absolute paths of the designs' `.glb` files, each named after its design) | as there; the `.glb` files are joined into one binary glTF file (each design's scene under a node named after it, side by side, `mitcad_gltf::join_glb`), uploaded with the pictures where the service lacks it and sent as the publication's one derived file of kind `viewer` (`view.glb`). Refused: `other` when a file cannot be joined (nothing sent) |
| `project_public` | as there | as there, and `state` (`draft` or `published`), `published_at`, `description` (the page's, else the current publication's), `page_description`, and each of `files` with its `tags` |

Resources (`children`, `resource_*`) carry a project's `description`
(empty and left out when it has none or the service gives none). The
stand-in (`fake`) keeps a project's description and a design's tags as the
service does (an Editor may re-tag a design, a design renamed to another
kind of file loses its tags), answers a project's `state` (published by
its first publication), starts a publication without its own description
with the project's, takes one `viewer` file that is a binary glTF 2.0 file
(its header's magic, version and length) and serves it as a publication
file after its images; its control `/fake/community` lists each
publication's `description`, `tags` and whether it has a 3D view
(`viewer`), and its `category`, the `pictures` uploaded
with it (0 for a seeded one) and its project's `project` path.

## MitCad Cloud: tags and the trash

The service's tags, trash and project privacy rules
(`core/cloud/api/openapi.yaml`) in the commands of "MitCad Cloud: the
community" and "MitCad Cloud: spaces and reorganizing" above:

- `publications` takes `tags` (optional: a list, every one of which a
  result carries, at most five; empty ones are left out, more answer
  `invalid` before anything is sent). The service keeps tags lower case
  with hyphens (`hex key` is `hex-key`) and takes them as typed. Each
  card's `tags` are the ones a click narrows by (the Start page's
  Community row).
- A delete (`resource_delete`) goes to the service's trash with everything
  in it, until the service purges it; it is refused with `locked` while
  someone else holds an edit lock on a design in it.
- Making a project private in a personal space is refused with the class
  `always_public` (the service's 400 `always_public`, "every project is
  public, from its first save") while the service runs without paid
  plans; with them `pro_required`. A project made public needs a
  licence, its own or the one the same request sets (`bad_request` with
  the code `licence_required`; `resource_private` asks for it before
  sending).
- A personal space's folder is its owner's own place: the service takes
  no grants and no Restricted on it (`bad_request`); the Start page offers
  no Rights… for it.

| Command | Fields | Answer |
|---|---|---|
| `resource_restore` | `service`, `id` (a deleted folder, project or file) | `resource`: it back where it was with what was deleted with it (Undo of Delete from MitCad Cloud…). Refused: `not_found` when it is not in the trash (purged, or restored already), `name_taken` when its name is taken there now, the code `parent_deleted` when the folder it was in is in the trash too, `forbidden` without the Manager role where it was |

The stand-in answers as the service does: a delete moves the resource and
its subtree (versions, grants, tags, privacy) into its trash, the restore
puts them back; `World::paid_tiers` is off by default (`always_public`;
the scenario `groups-pro` turns it on, with Ada on Pro); `GET /projects`
(Explore over projects: every public project of a personal space from its
first save, a draft or published, flat, with `q`, `category`, `tag`,
`owner`, `include_drafts`, the newest save first) and the tags on `GET
/publications`, at most five (400 beyond). Its `community` scenario tags
two publications each `workshop` and `printable` and holds Cleo Example's
draft Desk organizer (`workshop`, `desk`). Its control `/fake/spaces` lists
the trash too (`trash`: each `path` and `deleted_at`).

## MitCad Cloud: links

`mitcad://` links, which a web page's **Open in MitCad** hands to the app
through the operating system (`core/cloud/src/link.rs`; the same
`cloud_command` and answer rules as "MitCad Cloud" above). A link names
only ids: the app fetches from its own configured service, with the
signed-in account's rights, never from an address in the link, and
nothing of a link reaches a URL other than the service's API paths built
from its ids.

The link of a project or a design: `mitcad://cloud/open?project=<id>[&file=<id>[&version=<n>]]`,
the parameters in any order, each once; an id is the service's UUID
(8-4-4-4-12 hexadecimal digits, read in lower case), a version a positive
number of at most nine digits, and only with `file`. The scheme is read in
any case, the rest exactly. Refused (error class `invalid`, the message
"this is not a link MitCad opens", the reason's code in `detail.code`):
`too_long` (over 512 bytes), `empty`, `characters` (anything outside
printable ASCII: spaces, controls, other characters), `scheme`, `form`
(another family or path, `//` or a trailing `/`), `user` (`@`), `port`
(`:` after the family), `fragment` (`#`), `encoded` (`%`), `missing` (no
query, or no `project`), `parameter` (a pair without `=`, an empty pair),
`unknown`, `repeated`, `id`, `version`, `version_without_file`. A new form
is one more row of the parser's `FORMS` and one more `Link` variant: the
tutorials' `mitcad://cloud/tutorial?…` is the second
([MitCad Cloud: tutorial courses](#mitcad-cloud-tutorial-courses)), the
Community library's `mitcad://library/insert?…` the third
([MitCad Cloud: links to a library's component](#mitcad-cloud-links-to-a-librarys-component)).

| Command | Fields | Answer |
|---|---|---|
| `link_parse` | `link` | no network: `link` (`form` `cloud/open`, `project`, `file` or null, `version` or null) |
| `link_target` | `service`, `link` | the link parsed first (refused: nothing sent), then `target` read from the service, no file fetched: `kind` `working_copy` (a project the account may edit, or read while it is not public: opened as `open` opens it) or `copy` (someone else's public project, whose copy is `publication_part`'s), `title` (the design's name without `.mitcad`, else the project's or its publication's title), `author` (the public page's owner, else an own project's space's name); a working copy's `project` (`id`, `name`, `space_id`, `space`, `role`), `file` (`id`, `name`) and `version` (`number`, `id`, `author_name`, `created_at`); a copy's `project` (`id`, `name`, `title`), `licence`, `publication` (the current one's short id, "" a draft), `draft`, `file` (`id`, `path`, `name`), `designs` (the project's designs, sorted by path, each `id`, `path`, `name`: what the app's panel offers to open as the copy), `version` null and `version_left_out` (a version is not offered of someone else's design). `not_found` for an id the service does not know or the account cannot see, a design of another project, a version that is not there |
| `link_file` | `root`, `file` | no network: `path` (relative) and `absolute` of the design with that file id in the working copy; `not_found` when it is not there (no access) |
| `link_version` | `root`, `file` (an id of the working copy's), `version`, `dir` (new or empty) | the version's design and its B-rep files written as a project folder of their own in `dir` (marker, the design under its name, `.mitcad/brep`), the working copy unchanged: `path` (the design), `number`, `author_name`, `created_at`; a folder that is not empty is refused (`invalid`) |

`mitcad-cli cloud test-server --scenario links` serves the `community`
scenario's world with a second version of Gearbox's `housing.mitcad` (by
Ben Example, with a body) and a second design in Cleo's Hex key holder,
`hex-key-tray.mitcad`; its `/fake/state` gives each file's `id`, the
projects' ids by path (`project_ids`) and how many blobs were read
(`blob_reads`) and forks made (`forks`) so far, for the links' UI tests.

## MitCad Cloud: link hand-overs

The "Opening … in MitCad" web page asks the service for a one-off id
(`POST /link-handoffs`) and adds it to the
link as `&handoff=<id>`; MitCad reports what became of the link, so that
the page can go back to the project's page. Both `cloud` forms take it
(`mitcad://cloud/open?…&handoff=<id>`, `mitcad://cloud/tutorial?…&handoff=<id>`),
in any place among the parameters, once: exactly 22 base64url characters
(`A-Z`, `a-z`, `0-9`, `-`, `_`), its case kept. Anything else is refused
as the other parameters are, with the code `handoff` (empty, shorter,
longer, another character); repeated `repeated`, `%` `encoded`.
`link_parse`'s `link` has `handoff` only when the link has one;
`link_target` answers as without it and reports nothing.

| Command | Fields | Answer |
|---|---|---|
| `link_handoff` | `service`, `handoff` (the link's id), `state` (`received`, `opened`, `cancelled` or `failed`) | `PUT /link-handoffs/{handoff}` with `{"state"}`, without a sign-in (no token is sent), one try with a short timeout: `reported` (the state). A malformed id or another state is refused before anything is sent (`invalid`); an id the service does not know, or one whose ten minutes have passed, `not_found`; an unreachable service `network` |

The app reports `received` when it starts reading the link (before
`link_target`), `opened` when the working copy, the copy or the lesson
opened, `cancelled` when the user answered Cancel (the question, the
sign-in, or keeping unsaved changes), `failed` when it could not open (an
error shown). A link refused by the parser, or met while MitCad Cloud or
Preferences › Links is off, reports nothing. A report that fails is
logged and never shown or retried.

The stand-in (`mitcad-cli cloud test-server`, every scenario) serves
`POST /link-handoffs` (`201 {"id", "expires_in": 600}`), `PUT
/link-handoffs/{id}` (`204`; another state `400`) and `GET
/link-handoffs/{id}` (`{"id", "state"}`, `waiting` before the first
report), no sign-in, ids alive for ten minutes, an unknown or expired id
`404`; `/fake/handoffs-expire` ends every id at once, and `/fake/state` has
each id's reports in order (`handoffs`, `{"<id>": ["received", "opened"]}`)
for the links' UI tests.

## MitCad Cloud: tutorial courses

Tutorial courses published in MitCad Cloud: a course is a tutorials folder (docs/tutorials.md:
`mitcad-tutorials.json` and one folder per tutorial in `tutorials/`), its
lessons are its tutorials, and a version of it is one zip the service
wrote, its SHA-256 the version's hash (`core/cloud/src/tutorial.rs`; the
same `cloud_command` and answer rules as "MitCad Cloud" above). The app
reads `GET /tutorials/{id}` (public) and downloads
`GET /tutorials/{id}/versions/{n}/package` (an account's download; a
service may allow it without one) only from its own configured service.

The link: `mitcad://cloud/tutorial?publication=<id>[&lesson=<id>]`, read by
the links' parser above (`link_parse` answers `form` `cloud/tutorial`,
`publication`, `lesson` or null): `publication` the course's id (the
service's UUID), `lesson` a tutorial's id (1 to 64 lower case letters,
digits and hyphens, not starting with a hyphen); a bad lesson is refused
with the code `lesson`, any other parameter (`source`, `repo`, `project`,
a host) with `unknown`. `link_target` answers for it, without a sign-in
and without fetching the package, `target` with `kind` `tutorial`,
`title` (the lesson's, the course's first in its order when the link names
none), `author` (the course's author's name), `course` (`id`, `short_id`,
`title`, `version`, `sha256`, `size`, `licence`, `url`, `lessons`: their
count) and `lesson` (`id`, `title`, `version`, `min_mitcad`, `license`,
`named`: whether the link named it); `not_found` for a course the service
does not serve (unknown, hidden, removed) or a lesson not in it.

The tutorial store is the folder tutorials are installed into (the app's
`MITCAD_TUTORIALS_DIR`, else the local data folder's `tutorials`); a course
goes into `_cloud/<course id>/` there, a name no tutorial's id can be, with
`.mitcad-cloud-course.json` beside its files (the service's address, the
course's id, short id, title, author, licence, page, version, hash, its
lessons' ids in its order, when it was installed). A package is unpacked
only into that folder: into a new folder beside it, put in its place when
all is written; refused (nothing of it kept) are a hash other than the
course's or the answer's `X-Content-SHA256`, a package over 200 MB (its
files unpacked too), over 5000 entries (its files and its folders' own
entries together) or a file over 100 MB, a tutorial of
more than 2000 files or 100 MB, a path that is absolute or has `.`, `..`,
`.git`, backslashes, colons, control characters, `*?"<>|`, a name ending in
a dot or a space or a reserved device name (`con`, `nul`, `com1`, …), a
path over 255 bytes, two paths that differ only in case, and a symbolic
link or another special file (by the entry's Unix mode).

| Command | Fields | Answer |
|---|---|---|
| `tutorial_courses` | `folder` (the store) | no network: `courses`, each installed course's record (`service`, `publication`, `short_id`, `title`, `author`, `licence`, `url`, `version`, `sha256`, `lessons`, `installed_at`) with `folder`, `tutorials` (its tutorials' manifests in the course's order, each with its `folder` and `start_path`, the first page's path) and `problems` (manifests that cannot be read, as `tutorial_list`'s) |
| `tutorial_course_install` | `service`, `publication`, `folder` (the store) | the course read from the service, then installed (`state` `installed`), replaced by its newer version (`updated`) or left as it is at the same version and hash from the same service (`unchanged`, nothing downloaded); `course` as `tutorial_courses` lists it. Without an account where the service asks for one: `signed_out` with `detail.code` `sign_in_needed` (the app signs in and asks again); `not_found` for a course the service does not serve; the installed copy is kept whenever it fails or is cancelled; a course is installed once at a time: a second one waits |
| `tutorial_courses_update` | `service`, `folder` (the store) | `courses`: each installed course with `publication`, `title`, `version` and `state`: `updated` (a newer version installed), `unchanged`, `removed` (the service does not serve it, hidden or removed: its folder deleted), `failed` (with `error`; the copy stays) or `other_service` (installed from another service: left as it is) |

`mitcad-cli cloud test-server --scenario links` also serves Cleo
Example's course "Sketch basics" (CC BY 4.0) with the lessons "Your first
sketch" (`first-sketch`, first in its order: its own script and style, a
remote script tag and `eval`, which the tutorial pages' policy refuses, and
a guide step) and "Extrude a block" (`extrude-block`); its package needs a
sign-in. `/fake/state` gives the courses' ids by title (`tutorials`) and
the packages served so far (`package_reads`; a request refused for want
of a sign-in is not counted); `/fake/tutorials-hide`
and `/fake/tutorials-show` (`{"title"}`) hide a course or show it again,
`/fake/tutorials-version` publishes its next version (each lesson's
version one higher), `/fake/tutorials-remote.js` is the remote script.

## MitCad Cloud: report kinds and vote limits

The service's reporting limits, vote limits and question kind. A limit of
0 is off; the service sets them.

- **The question kind**: `feedback_send`'s `report.kind` also takes
  `question` (a question about how something works; the answer comes as a
  reply, never a ticket); the service also takes `tweak` and `feature`.
  A question closes with the status `answered` (`feedback_reports`,
  `feedback_report`, the notices' `feedback.status`), which the app shows
  as Answered.
- **A closed kind**: a kind the reporting limits close for the reporter is
  refused at create and again at submit (`bad_request`, `detail.code`
  `report_kind_closed`, `detail.details.kind`). The error's `message` is
  the service's own sentence, which names the kind and never a number
  ("Could not send the report: a feature request needs more karma from
  your earlier reports than you have now."; the client's own words only
  when the service gives none or a long one). The report is removed from
  the outbox like any refused report: it never waits for `feedback_retry`,
  and a waiting one refused so is listed in its `refused`. A vote below
  the minimum karma is refused alike (`forbidden`, code `vote_karma`,
  "Could not vote: voting needs more karma from your earlier reports than
  you have now."). Crash reports (a `duplicate_key`) are never limited.
- **The issues' votes**: `feedback_similar`'s items carry, when the
  service says so, `can_vote` (false: the user may not add a vote now),
  `vote_blocked` (`karma`, with `can_vote` false; never a number), and,
  while a public issue gathers votes before review, `votes_for_card` and
  `votes_needed` (the app's row: "Needs 7 more votes before review"). Me
  Too below the minimum karma adds the occurrence and the
  subscription, without the vote.

| Command | Fields | Answer |
|---|---|---|
| `feedback_report_kinds` | `service` | `kinds`: the service's `GET /feedback/report-kinds`, each of `bug`, `tweak`, `feature`, `question` with `open` (false: closed to the user now; empty from a service without it); `open`: every kind the app's form may show (those four, `wish` following `feature` and `other` following `bug`, as the service sorts them) to `true` or `false` |

The stand-in (`fake`) answers `GET /feedback/report-kinds`, refuses a
closed kind at create and submit, lists the board's `counts` by kind
(`question` among them), carries the votes' fields on its rows and refuses
`PUT /feedback/issues/{id}/vote` below the minimum karma; its control
`/fake/feedback-limits` sets `closed` (kinds closed for everyone),
`vote_blocked` and `votes_for_card` (each left out turns it off).

## MitCad Cloud: settings sync

The application's settings through the service's sync profiles
(`core/cloud/src/settings`). Settings sync is off until
`settings_sync_start`; signing in never turns it on, and every command
that sends settings is refused while it is off or was turned on with
another account.

- **What is synced** is decided here, by the catalogue
  (`core/cloud/src/settings/catalogue.rs`): each settings key is synced
  (with a category, a name and whether it needs a restart), this
  computer's own, or a secret. Only synced keys of the categories that the
  profile has on are sent; a key the catalogue does not have stays.
  Library sources go as addresses only: a folder, a `file:` address and an
  address with a password, a token or a query stay.
- **`values`** are the application's stored settings by key, each a text
  or a list of texts. Every command that takes them drops the keys that
  are not synced.
- **The merge** is by key between what was last synced, this computer and
  the profile. A key changed on both sides keeps this computer's value; a
  key the organization's profile locks takes the profile's. When another
  computer saves first, the round starts over with its version.
- **A setting stored at its default is as good as one not stored**
  (`core/cloud/src/settings/defaults.tsv`, the defaults by key and, where
  they differ, by platform): it is no change of this computer's, does not
  win over a value of the profile, and is not in the preview. A value the
  user puts back to the default is a change, sent as it is.
- **`state`** is the path of this computer's state file: whether sync is
  on, for which service and account, the profile, what was last synced and
  what waits to be applied. Files of the profile wait beside it.
- **Shortcuts** are common to every platform; `platform/<name>/<key>` in
  the document (`linux`, `windows`, `macos`) overrides one for a platform.
  A shortcut that the platform keeps for itself is left alone there.

The fields `values`, `platform` (`linux`, `windows`, `macos`),
`device_name`, `app_version`, `labels` (names for single keys, such as a
shortcut's command) and `folder` (the user's library folder, by default the
one set for the model) describe this computer: *here* below.

| Command | Fields | Answer |
|---|---|---|
| `settings_keys` | `keys` | no network: `synced` (by key: `category`, `label`, `restart`; the other keys are left out) and `categories` (`id`, `name`, `default_on`) |
| `settings_at_default` | `values`, `platform` | no network: `keys`, the synced settings among `values` stored at their default |
| `settings_sync_state` | `service`, `state` | no network: `on`, `paused` (on, but signed out), `device_id`, `device_name`, `profile_id`, `profile_name`, `layer` (it follows an organization's profile directly, its own changes on a layer over it), `categories`, `organization` (the name of the organization's profile under it), `organization_gone`, `locks` (keys, or `group/*`), `locked` (the locked settings' names by key), `own_shortcuts`, `not_here` (settings of the profile this platform cannot use), `last_sync`, `merged_from` (the other computer whose changes the last round joined with this one's, "" one without a known name; never this computer) and `merged_count` (0 when none came from another computer, as when they came from the organization's profile), `problem` (why the last round failed, "" it did not), `waiting` (changes to apply), `before` (`id`, `name`: the profile before a switch made on the web) and `switched_changes` |
| `settings_sync_profiles` | `service` | `profiles` (the user's own and the organizations') and `devices` |
| `settings_sync_preview` | `service`, `state`, `profile_id`, `base_id` or `clear_base` (optional: what basing it so would change), here | `profile`, `changes` (`key`, `label`, `category`, `from`, `to`, `restart`, `locked`; a library file has `file` and `replaces` instead), `restart` (how many need one), `organization`, `not_here`, `empty` (nobody saved in it yet: following it gives it this computer's settings) and `on`. Changes nothing |
| `settings_sync_start` | `service`, `state`, `new_profile` (a name) or `profile_id`, here | turns sync on, or follows another profile while it is on: a new profile takes this computer's settings (the unused Default profile becomes it), an existing one's settings wait for `settings_sync_take`. The state, with `pushed`, `incoming`, `both` and `refused` |
| `settings_sync_run` | `service`, `state`, here, `register` or `followed` (optional: the service is told of this computer, or asked which profile it follows) | one round: the same answer; `again` when the state changed meanwhile and nothing was kept |
| `settings_sync_changed` | `state`, here, `files` (also reads the library folder) | no network: `changed` (this computer's settings differ from what was last synced) and `waiting` |
| `settings_sync_take` | `state`, here | no network: `apply` (what the application writes, by key: a text, a list of texts, `null` for the default), `names`, `restart` (names), `refused` (the names of locked settings changed here, which go back) and `files` (how many library files were written). A setting changed since the round read it stays |
| `settings_sync_stop` | `service`, `state` | no network: off here; the settings stay as they are, the profile stays in MitCad Cloud |
| `settings_sync_edit` | `service`, `state`, `profile_id`, `action`: `rename` or `copy` (`name`), `delete`, `base` (`base_id`; none clears it), `categories` (`categories`), `default` | `profile` or `deleted`, and `followed`: this computer follows it, a round is due |
| `settings_sync_device` | `service`, `state`, `name` | this computer's name in the lists |
| `settings_sync_options` | `state`, `own_shortcuts` | no network: shortcuts changed here go to the profile for this platform only |
| `settings_sync_watch`, `settings_sync_unwatch` | `service`, `state` | hears the profile's changes on live events of its own |
| `settings_sync_events` | `service` | no network: `watching`, `connected`, `run` (a round is due) and `followed` (with `followed`: this computer's profile may have changed) |

`mitcad-cli cloud test-server --scenario sync` gives the first account an
empty Default profile, "Workshop PC" and its organization's "Example
standard", which locks the units of new designs. Right after the
application's first save another computer saves in the same profile; once
Snap to Grid is changed there, the web makes this computer follow
"Workshop PC". The controls: `/fake/sync` (the profiles with their
documents, and the computers), `/fake/sync-save` (`profile`, `values`,
`device`, `before_next`: just before the next save, which then loses its
race), `/fake/sync-switch` (`device`, `profile`) and `/fake/sync-lock`
(`profile`, `locked`). `--scenario sync-second` is the same for a computer
that takes "Workshop PC": the profile also has an autosave interval and
joint names by type, another computer's save after the application's first
one changes what MitCad starts with and the text size, and the web switches
nothing.

## MitCad Cloud: links to a library's component

The buttons of a component's page in the Community library on the web
hand the component to MitCad with

`mitcad://library/insert?library=<id>&version=<v>&component=<id>[&row=<name>][&copy=1]`,

read by the links' parser ([MitCad Cloud: links](#mitcad-cloud-links),
the same refusals): `library` 2 to 64 of `a-z`, `0-9` and `-`; `version`
one to four numbers of at most nine digits, also after a `v`, with a label
after `-` (`2.0.0-rc1`); `component` 1 to 64 letters, digits, `.`, `_` and
`-`, starting with a letter or digit; `row` the name of a row of its size
table, 1 to 120 characters without control characters, form-encoded as the
web page writes it (`M5+%C3%97+16` is `M5 × 16`; letters, digits and
`-._*~` stand for themselves); `copy` only as `1`. The codes of a refused
value: `library`, `version`, `component`, `row`, `copy`. Percent-encoding
anywhere but in `row` is refused (`encoded`), and so are a hand-over id and
every other parameter (`unknown`). Such a link may be 2000 bytes long, for
the encoded row.

`link_parse` answers `link` with `form` `library/insert`, `library`,
`version`, `component`, `row` (decoded, or null) and `copy`. `link_target`
reads the library's page and the version's manifest, without a sign-in and
without fetching a file of the library, and answers `target`: `kind`
`library_component`, `title` (the component's name), `author` (the
publisher's), `library` (`key`, `name`, `versions` as `library_info` lists
them), `component` (as an item of `library_components`, at the link's
version), `version`, `row` and `copy`. It is `not_found` with `detail.code`
`library_missing`, `version_missing` (not there, in review, rejected or
hidden) or `component_missing` (not in that version). The row is not
checked: the size table is in the component's design, which is fetched only
by `community_library_fetch`.

In the application the link opens Insert from Library on that component,
which fetches only when the user chooses Download there; its Insert opens
Place Component, which starts on the link's `row` and inserts at Place
(app/COMMANDS.md "Insert links of the Community library").

## MitCad Cloud: a trial version's channel

The channel a trial version gets its updates from (`docs/updates.md`, "Trial
versions"). Only an account's own sign-in reads a
channel: without one nothing is sent. A refusal the person can do something
about is a `state` of the answer, not an error:

| `state` | Meaning |
|---|---|
| `signed_out` | no sign-in, or it has ended |
| `installation` | connected without an account |
| `not_member` | the account is not a member, or there is no such channel (the service does not tell which) |
| `closed` | the channel is closed |
| `terms` | the trial terms are not accepted; `page` is the address of the page that has them |
| `terms_unset` | the service has published no trial terms yet |
| `untested_consent` | an untested build, and the account has not consented to those |
| `withdrawn` | the build was withdrawn; `reason` says why (may be empty) |
| `gone` | the build or its file is no longer there |

| Command | Fields | Answer |
|---|---|---|
| `trial_manifest` | `service`, `channel`, `platform` (such as `linux-x64`, `windows-x64`), `running` (the version that runs) | `state` `ok` with `answer`, the service's own: `build` (the newest one the account may have: `id`, `version`, `kind`, `commit`, `notes`, `size`, `sha256`; null when there is none), `manifest` (its signed manifest's text, not verified here) and `running` (`state` `published`, `withdrawn` with `reason`, or `unknown`); else a refusal's `state` |
| `trial_consent` | `service`, `channel` | the account's consent to untested builds of the channel: `state` `ok`, or a refusal's |
| `trial_link` | `service`, `channel`, `build` (its `id`), `platform` | `state` `ok` with `url` (the file's address, good for a few minutes, always on the service itself), `size` and `sha256`; else a refusal's `state` |

A name that is no trial channel's (a lower-case letter, then up to 39
lower-case letters, digits and hyphens) is refused before anything is sent.

`mitcad-cli cloud test-server --scenario trials` has one channel,
`simulation`, with Ada a member and no build. Its controls:
`/fake/trials-build` (`version`, `kind`, `platform`, `notes`, `manifest`,
`file` a path or `content`) publishes a build, `/fake/trials-withdraw`
(`version`, `reason`), `/fake/trials-member` (`as`, `member`),
`/fake/trials-close` (`closed`), `/fake/trials-terms` (`accepted`), and
`/fake/trials-release` (`manifest`) sets the releases' manifest that
`/fake/trials-release-manifest` serves.

## MitCad Cloud: an interrupted move

`create_project` with `source` and `history` `all` queues the folder's
files before it uploads the first saved version, and notes in the working
copy which versions are not stored yet. When the upload ends early (offline,
the storage full, the sign-in ended, cancelled), the project is made, so the
command does not fail: it answers `root` and the rest as usual, with

- `uploaded.stopped`: why it ended;
- `history_versions`: how many versions are stored so far;
- `queued` and `status.waiting`: the files that wait;
- `status.history_waiting`: the designs (project paths) whose saved versions
  are not all stored. Every `status` has it, empty when none wait.

A move without history that ends early answers the same way.

The working copy's next `upload` goes on: the versions not stored yet first,
oldest first, read again from the local project (those of the move, not
versions saved there later), then the waiting saves. While versions wait, the
saves wait behind them. The `upload` (or the `create_project`) that ends the
history has in `uploaded`

- `history_versions`: how many versions were stored in all;
- `history_left_out`: the designs whose versions could not all go. Their
  newest version is uploaded alone.

Both are absent otherwise. Versions are left out when the local project or
its history no longer has them, when someone else saved the design since
(the waiting save is then a `conflict`, as any lost race), or when the
service refuses that file.

## MitCad Cloud: files with a report

A report can bring many files, and files can follow a report already sent
(`mitcad_cloud::feedback`, "MitCad Cloud: feedback" above).

**An imported assembly's files.** `feedback_send` takes `imported_files`,
the files an assembly's import read, and packs them into one attachment of
the section `design`, private always:

| Field | Meaning |
|---|---|
| `zip` | where the zip is made; it goes into the outbox with the report and is not left there |
| `name` | the attachment's name |
| `main` | the assembly's own path |
| `files` | the import report's `files`: each with its `path` on this computer and `saved`, the path the assembly names it by |

The zip holds the assembly and each file once, byte for byte, never
another file; one that is no longer there is left out and counted. An
entry's name is its path from the files' nearest common folder on. That
folder is never above a user's folder or a drive's. Files of another place
(another drive, a share, another user) are in `other-folder-1`,
`other-folder-2` and so on beside the assembly, where its import finds them
by name. `mitcad-files.json` lists `main` and `files`, each with its entry
(`file`) and its `saved` path, only from the same common folder on.

The answer has `packed` (`files`, `left_out`, `size`). The progress says
"Packing the files" with a percentage, then "Sending <name>". Over the
limit once packed the error is `too_large` with the code `files_too_large`
and the `size` and `limit` in bytes: nothing is sent and nothing waits, so
the same report can be sent without `imported_files`. Cancelled, nothing is
left either.

**Files for a report already sent.** Offered when `feedback_policy`'s
`policy` has `issue_files` true.

| Command | Fields | Answer |
|---|---|---|
| `feedback_add_files` | `service`, `folder` (keeps how far the upload got), `issue_id`, `text` (optional, at most 10000 characters), `attachments` (as `feedback_send`'s, at least one; sent private whatever they say), `policy` (optional: its limits) | `report`: the addition as the service answers it; progress "Sending <name>" with a percentage |

The files are read where they are, not copied, and uploaded in chunks as a
report's (`POST /feedback/issues/{issue_id}/files`, then `/uploads/…` and
`/feedback/reports/{id}/submit`). Interrupted or cancelled, the same command
with the same text and files goes on from what arrived; with others it
starts anew. It never waits in the outbox: what is not sent is the caller's
to send again. `too_large` as for a report, before anything is sent. A
report whose comments are closed is refused with the service's reason
(`forbidden`).

The stand-in has these too: `/fake/feedback-close` (`title`) closes a
report's comments, and `/fake/feedback-file` (`title`, `name`) gives a
stored attachment's bytes.

## Export on Save in the design file

The design file keeps which STEP, STL and 3MF files a save writes, their
options and their folder as `export_on_save` (`formats`, `folder`), only when
that is not the default: a design with nothing ticked is written as before.
A folder on one computer alone is not in the file, which then says
`{"in": "computer"}`. The `document` query has `export_on_save`, the list of
the formats, while any is ticked. The commands, the query and what a save
writes: [Export on Save](import-export.md#export-on-save).

## Milestones of designs

A saved version of a design marked as an important point of its
development, with a name and a note, so that it is found again. Milestones
belong to the version history ([Version history](#version-history)) and
stand beside the [releases](#releases-of-designs): none makes a version the
current release or changes a drawing's `{release}` field.

**Version history commands** (a `Project`'s `command`, not document
commands). A milestone in an answer has `id` (12 hex digits, persistent),
`name`, `note` (empty without one), `version` (the version's id in the
current history) and `number` (v1 the oldest), `path` (the design's path in
that version), `blob`, `marked_by` (`Name <email>`) and `marked` (seconds,
UTC).

| Command | Fields | Result |
|---|---|---|
| `milestones` | `path` | `path` (relative), `milestones`, that of the oldest version first |
| `milestone_of` | `path`, and `rev`, `digest` or neither | `path`, `milestone`: the design's milestone whose design file is the content of version `rev` (that version's own first), of the file in the folder with neither, or of the design that a link took, by the `digest` the [`links`](linked-designs.md#linked-designs-read-again-while-open) query gives, also when the file has changed since; of several the newest version's; null for content no milestone has. A milestone's version that was restored counts as its content, as for `release_of` |
| `mark_milestone` | `path`, `rev`, `name`, `note` (optional), `author`, `fallback_author` | `milestone`, `commit` (the version recorded), `warnings`, `path` |
| `rename_milestone` | `path`, `id`, `name`, `author`, `fallback_author` | the same; `commit` is null when it has that name already |
| `remove_milestone` | `path`, `id`, `author`, `fallback_author` | the same, `milestone` as it was |

- A milestone is one file in the project's history,
  `.mitcad/milestones/<id>.json` (`format` `mitcad-milestone`, `version` 1,
  `id`, `name`, `note`, `commit`, `path`, `blob`, `marked_by`, `marked`).
  Marking, renaming and removing are versions of their own that change that
  file alone (`Milestone Before fillets of part.mitcad (abc1234)`, `Rename
  milestone …`, `Remove milestone …`), so the design file, its versions,
  their numbers and their comparisons stay. Two working copies that mark
  milestones meanwhile bring new files to a sync, never a conflict; one
  milestone renamed differently in both is a file changed on both sides.
- A design's milestones are found in its history as its releases are, also
  after a rename, a move or a version that a sync replayed.
- Refused, with the reason in words: a `rev` that is not one of the design's
  versions, that deleted the design or that is a milestone already; a name
  that is empty, longer than 40 characters, of several lines or another
  milestone's of the design (letter case aside); an `id` that is none of the
  design's; and a repository whose HEAD is detached or that has a merge or
  rebase in progress. The project's folder is then as it was.

Rust: `ProjectRepo::milestone_records`, `milestones`, `milestone_of`,
`milestone_of_link`, `mark_milestone`, `rename_milestone`,
`remove_milestone` (`mitcad_vcs::milestones`: `MilestoneRecord`,
`DesignMilestone`, `MilestoneOutcome`, `MILESTONES_DIR`).

Tests: `core/vcs/src/tests/milestones_8118.rs`, `tools/ui-milestones-test.sh`.
