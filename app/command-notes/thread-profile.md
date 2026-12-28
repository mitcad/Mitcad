<!-- SPDX-License-Identifier: MIT -->
# Thread: profile diameters and kept values (mitcad#7288)

The Thread panel shows a modeled custom thread's own diameters, and an edit
keeps what the panel does not show.

- **Profile diameters** is a section of its own for Thread Type Custom with
  Modeled checked, after the thread's options and before Extra clearance.
  *Profile Size* is From Thread Size (the default: the definition has no
  `diameters`) or Custom, which shows *Profile Major Diameter*, *Pitch
  Diameter* and *Minor Diameter*, expressions like any other length. The
  size's *Major Diameter* and *Pitch* stay where they are.
- Choosing Custom starts the three at the calculated profile (the
  `thread_profile` query, *A custom thread's own profile diameters* in
  `core/model-api/src/reference/holes-machine-elements.md`). Where the pitch
  leaves no core, the pitch and minor diameters start empty. A thread saved
  with its own has them in the fields, and Custom does not overwrite them.
- **Kept values.** `loadKeptThread` puts the edited definition's
  `diameters`, `angle`, `whole_faces`, `ends` and its undercut's `grooves`
  into the state's object `kept_thread`, parameters by their names, and
  `insertKeptThread` puts them back into the definition. The radial and flank
  clearances, the starts and the offset stay out of a definition that did
  not have them until their text changes, and so does a class.
- **Conflicts.** `keptConflict` finds a change that a kept value cannot go
  with: another type, size or class under a class's diameters, a straight
  thread under a taper's start diameters, a cosmetic thread under profile
  diameters or a rotation. `build` then fails with the reason at the input
  that was changed, OK is off, and the row `kept_note` under the thread's
  options has the button that clears those values: *Clear Profile
  Diameters*, *Clear Rotation* or *Clear Diameters and Rotation*. Taking the
  change back ends the conflict too.
- `ends` and `grooves` are dropped without a question when Modeled is
  cleared in the edit: a cosmetic thread has no grooves, and one modeled
  again later gets a new thread's run-outs.
- **Log lines:** "Thread: Profile Size = Custom"; "Preview Thread: not built:
  This thread keeps its own profile diameters, ..."; "Panel Thread action
  kept_note.0 at x,y".
- **Tests:** `tools/ui-thread-profile-test.sh`,
  app.ui-windows-thread-profile and app.ui-macos-thread-profile, with the
  shared steps `tools/ui-scripts/thread-profile.mitcad-ui` in both layouts.
