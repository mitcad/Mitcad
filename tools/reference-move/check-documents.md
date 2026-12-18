<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the `documents` topic

The rewrite of `core/model-api/src/reference/documents.md` (mitcad#5293,
phase B of mitcad#5290). Old text: the file as the verbatim move left it
(the branch's merge of the move); new text: the file on this branch.

## The names the topic owns

`owners.tsv` gives the topic three names: `undo`, `redo` and `merge_undo`
(all commands). Their main entry is the table of
"Undo, revisions and the saved state" in `documents.md`: one row each
(`undo` and `redo` were one row). The same table keeps the commands it
held besides them (`begin_command`, `restore_command`,
`discard_command`, `mark_saved`; internal or file IO, not in
`owners.tsv`).

### Fragments, one by one

Each row of `owners.tsv` for the three names, with where its facts are
now. "Stays" means the fragment describes its own feature's use of the
command, which belongs there; the entry does not repeat it.

| Name | Section (topic) | How | Result |
|---|---|---|---|
| `undo`, `redo`, `merge_undo` | Undo, revisions and the saved state (documents) | row | Rewritten as the entry; every fact kept (list below) |
| `undo` | Commands (core) | prose | Stays: an array is one step per command, a command's `warnings` (also `undo`'s). The entry links to it for "one step per command" |
| `undo`, `redo` | A project's design policy and own presets (core) | prose | **Moved** into the entry ("Under a project's enforced design policy"): the rule, both messages, the design that did not match, `set_project_policy`, what is not held, the Rust names, the test. The core paragraph is a link to the entry |
| `undo`, `redo` | Progress and cancellation (core) | prose | Stays (the cancel rules of every computation, `try_undo`/`try_redo` in the monitor table). The entry states the undo side: nothing changes, the error, `the computation was cancelled`, None from `Document::undo`/`redo`, and links there |
| `undo`, `redo` | Edit in Place (linked-designs) | prose | **Moved** into the entry (only the mode's steps, `label` null, the `document` query's null labels, the earlier steps back after the mode). The bullet is a link to the entry |
| `undo`, `redo` | Paste a sketch as a new sketch (sketch-geometry) | prose | Stays: the paste is one undo step |
| `merge_undo` | The work steps of a sketch (sketch-geometry) | prose | Stays: how work steps merge (ids, kinds). The entry says what `sketch_steps` does and links there |
| `merge_undo` | Design files of other formats as components (import-export) | prose | Stays: the import's own merge |
| `merge_undo` | Insert DXF: splines the geometry kernel builds (import-export) | prose | Stays: a test's step |
| `merge_undo` | Drawing annotation colors (drawing-annotations) | prose | Stays: the Drawing panel's use |
| `merge_undo` | Material targets (app-and-agents) | prose | Stays: Material pick's use |
| `merge_undo` | Several features in one preview (core) | prose | Stays: OK's use |
| `merge_undo` | Construction points offset from a face and at coordinates (construction-measure) | prose | Stays: the panel's use |
| `merge_undo` | Where a sketch of a component placed several times was made (sketch-geometry) | prose | Stays: Finish Sketch's step |
| `merge_undo` | The sketch's axes and origin as entities (sketch-geometry) | prose | Stays: the app's use |
| `merge_undo` | Gear Pair (holes-machine-elements) | prose | Stays: links to the entry already |
| `merge_undo` | Comments (app-and-agents) | prose | Stays: MCP's array merge. The entry states the schema's rule (each `model_command` call is one step) |
| `merge_undo` | 3D sketches (sketch-3d) | prose | Stays: a curve's step |

### Facts of the old entry

| Old fact | New text |
|---|---|
| `undo`/`redo` answer `label`, or null | rows `undo`, `redo` |
| `keep_redo` (default true); false drops the step, the redo steps there stay; the eye swipe cancelled with Esc | row `undo` |
| `begin_command`: token of the definition, revision, saved state, both stacks | row `begin_command` |
| `restore_command`: restores after its state computes; keeps the token | row `restore_command` |
| `discard_command`: releases, nothing else changes | row `discard_command` |
| `merge_undo`: `depth`, `label`, `sketch_steps`; one step named `label`; clears redo; work steps one per sketch unless false; false for a whole sketch edit at Finish or Cancel Sketch; answers `undo_depth`; refuses a `depth` past the last step | row `merge_undo` (with the refusal's text, and that nothing changes when no step follows `depth`; see the contradictions) |
| `mark_saved`: `revision`, no undo step, nothing recomputed | row `mark_saved` |
| Undo and redo restore the whole definition | "Undo and redo", first bullet |
| "Cached results make them fast" | first bullet, said exactly: a step that changes nothing evaluation reads keeps the results, another evaluates from the first changed feature |
| The checkpoint bullet (one per document, cancel and accept, the exact redo stack, retries, tokens and revisions never used again, session state) | "Command checkpoints" |
| One action is several commands; read `undo_depth`, merge, or undo back to it | "Merging steps" |
| Revisions (every accepted command, what keeps it, undo and redo take theirs back, `merge_undo` keeps it, a new command after undo, `update_links`) | "Revisions and the saved state", first bullet |
| A new document is not modified; a file read is modified until `mark_saved`; `to_json` does not mark it | second bullet |
| `to_json_with_marker` | third bullet |

Added from the code (not in any old fragment): the library files a step
wrote (`Document::step`, `merge_undo_with`), the Assembly Pose kept, a
step that cannot be computed staying, `redo_revision` and `undo_depth`
in the `document` query (from core's `document` row), the MCP schema
restrictions, the commands' classes (`classes.rs`, including the font
file rule), the checkpoint refusals' cases.

## Dropped as history

Removed because they tell what changed, not what is:

- Contour: "before, an open outline was refused unless cut on the line";
  "Side On the Line is unchanged"; "Closed outlines, and open outlines cut
  on the line, give the toolpaths they gave before".
- Save Component as Design: "Before, the binding was copied but the
  parameter was not, so the new design could not read its link in those
  values" (kept as the rule: the new design reads its link in those
  values).
- `--keep-links`: "That stays the default"; "MCP and the application are
  unchanged" (kept as the rule: the options are `mitcad-cli`'s only).
- Remote repositories: "Remotes on a server are run as before" (now: run
  with the options above).
- Projects: `remote_check` and `connect` "as before" (now: as the remote
  commands' rows above); Remove Project's "a project made before the
  mark" (now: made by a MitCad that wrote no mark).
- Folders and designs: "restoring deleted designs is a later ticket" (a
  plan, not behaviour).
- Edit locks: `request.json`'s "since mitcad#89's stale requests" and "a
  reader takes a request without them as before" (now: such a request is
  read too, staleness counting the project's poll interval).
- Fields of a newer MitCad's design: "Builds before this rule refuse such
  a design (`unknown field …`)" (older builds' behaviour).
- MitCad Cloud: feedback's "200 MiB since mitcad#5149" (kept: 200 MiB,
  `MAX_REPORT_BYTES`); the owner's dated decisions in "Drafts and Insert
  from Community" (the rules kept); the tags section's "the service's
  v0.7 … now the copy at … v0.8.0" and "with them `pro_required` as
  before"; links' "The one form now"; report kinds' "all limits are 0,
  off, in production for now" (kept: a limit of 0 is off).
- Every ticket number in headings and text (`mitcad#…`,
  `mitcad-cloud#…`), and link texts that were ticket numbers (now the
  target section's name).

Words such as "now", "still" and "unchanged" that remain describe a
present state (`lock` as it is now, a request's `unchanged` staleness,
quoted messages), not a change.

## Contradictions, settled by the code

1. **`merge_undo` and the redo steps.** The old row: "merges the undo
   steps after `depth` … (clears redo)". The code drops the redo steps
   only when it merges: with no step after `depth` it returns at once
   (`core/model/src/document.rs:6442`, `merge_undo_with`; the clear at
   `:6459`). The entry: "the redo steps are dropped; with no step after
   `depth` nothing changes".
2. **`merge_undo`'s refusal.** The old row: "Refuses a `depth` past the
   last step"; the schema: "at most the current depth"
   (`core/mcp/src/schemas/document.rs:543`). The code refuses
   `depth > undo_depth` with `undo depth {depth} is past the last step
   ({n})` (`core/model-api/src/lib.rs:4598-4602`); `depth` equal to the
   depth is taken and changes nothing. The entry says so.
3. **`undo` and `redo` that are not taken.** The old entry: "`label` of
   the step, or null". The code gives null also for a step made before an
   Edit in Place mode (`document.rs:6344`), and an error, not null, for a
   step the policy refuses, one that cannot be computed and one whose
   library files cannot be written (`document.rs:6352`, `:6362-6372`,
   `:6376`). The entry lists each.
4. **The tags section's service version.** The old text: "the service's
   v0.7 (`core/cloud/api/openapi.yaml`, now the copy at … v0.8.0)". The
   copy says `version: 1.0.0-c3` (`core/cloud/api/openapi.yaml:13`). The
   new text names no version.
5. **The class of `undo` and `redo`.** Core's class table lists them as
   model commands; the code makes them file IO when the state they
   restore has a sketch text whose font file is not stored
   (`core/model-api/src/classes.rs:1697-1707`, `command_class_in`). The
   entry says both.
