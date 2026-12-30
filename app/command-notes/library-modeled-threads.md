<!-- SPDX-License-Identifier: MIT -->
# Modeled Threads before a component is placed (mitcad#7715)

With **Modeled Threads** on, Place Component's preview has the grooves that
placing cuts, and each window that has the choice says beside it when a
thread of the size chosen stays cosmetic. The choice itself is described in
[Cosmetic threads of linked
components](../COMMANDS.md#cosmetic-threads-of-linked-components-mitcad6716);
what the model answers, in the reference's [Modeled Threads of a library
component](../../core/model-api/src/reference/linked-designs.md#modeled-threads-of-a-library-component).

## The preview with the grooves

- **Read in the background** (`library/ModeledThreadsPreview.*`, the job
  `modeled threads`): cutting the grooves takes from a tenth of a second to
  seconds, so the component's `mount_preview` with `modeled_threads` and its
  shape are read, and the shape meshed, off the UI thread
  (`DocumentSession::readAsync`). The read gives way to any use of the
  document, as the selection card's reads do, and is asked again: a size
  chosen, a click and the pointer never wait for it.
- **Once for a size.** The grooves do not depend on the place: the bodies are
  made once and moved to each place that the pointer or the pick gives. The
  last eight sizes are kept while the card is open.
- **Until it is there** the preview stays as without the choice, and the
  panel's busy mark says "Modeling the threads…" (`Inspection::waits`). Place
  and Enter are taken then and go on when it is there, so nothing is placed
  whose threads were not told. Only where the pointer passes over a face
  before a click nothing waits.

## The threads that stay cosmetic

The words are the model's (`cosmetic_threads_message`,
`library/KeptThreads.hpp`), as a warning:

| Where | Beside the choice | Once it is done |
|---|---|---|
| Place Component | the note `threads_kept` under `input_modeled_threads` | in the message that says what was placed, also with Enter, for a copy and for several cells |
| Edit Options | the label `editOptionsThreadsKept` | in a message as the card closes |
| Replace Component | `libraryThreadsKept` in the library window, and among the dialog's details | in a message |
| Mount Component, From Library… | `libraryThreadsKept` in the library window | in the message that says why the rest is hidden |

- The words stay until the threads of the next size are known, and go when
  the choice is turned off. OK stays on: a thread that stays cosmetic is no
  error.
- Edit Options applies the options as its preview, so the answer of
  `set_component_parameters` has the count; the feature's warning of the same
  words is left out of the card's own message
  (`CommandDef::messageAnswer`).
- The labels of Edit Options and the library window are one widget,
  `library/KeptThreadsNote.*`.

## Logged

- `Modeled threads preview of iso4762 M5x16: made, 0 threads stay cosmetic`,
  `…: refused: <why>`
- `Inspect Place Component: …; modeled threads asked for`, then `…; modeled
  threads shown, 0 stay cosmetic`; `…; modeled threads not shown` when they
  could not be made
- `Place Component threads: <the words>`, `Edit Options threads: …`, `Library
  browser threads: …`, each with `none stays cosmetic` when a size has none
- `Replace Component preview threads: <the words>`
- `Placed component Stud M8: 1 threads stay cosmetic`

## Tests

- `tools/ui-library-threads-test.sh`: the preview, a stud whose thread cannot
  be modeled in one of its two sizes, Edit Options and Replace Component.
- `tools/ui-library-threads-look.sh <dir>`: the pictures for a reviewer.
- `cli.library_modeled_threads`: the preview's volume is the placed body's,
  and the answers' counts; `cli.library_every_size_threads`: no thread of the
  parts library stays cosmetic.
