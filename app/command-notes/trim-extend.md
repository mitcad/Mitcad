<!-- SPDX-License-Identifier: MIT -->
# Trim/Extend (mitcad#8196)

Trim/Extend (`build.trim_extend`, `commands/BuildTrimExtendCommand.cpp`), in
the Build tab's Modify group after Ends, cuts the ends of several profiles to
one face
([Ends trimmed to a face](../../core/model-api/src/reference/build.md#ends-trimmed-to-a-face)).
Its button's label is **Trim**.

- **Tool** (`tool`) comes first: a flat face or a plane. A curved face is not
  offered.
- **Frame Member** (`members`): any number of profiles. A click anywhere on a
  profile takes its body, so a second click on it leaves it out.
- **End** (`end`): Nearer to the Face, where the model takes of each profile
  the end nearer to the face that can be cut, or Nearer to the Click, the end
  each was clicked near.
- **Gap** (`gap`): 0 mm or more, square to the face. The name and the room
  all round are those of the Cope in Ends.
- **The preview** changes nothing: the `build_trims` query gives each new end,
  drawn as a face, with a dashed line from where the end is now and the change
  of the length at the new end (`+80 mm`, `−12.5 mm`). The panel says for each
  profile its end, how much longer or shorter it gets, its length and its
  angle from square. A refusal is said in the model's words with the profile
  it is about painted, and OK stays off.
- OK runs `build_trim`: all profiles in one undo step, or none. The panel
  stays for the next profiles (`repeats`) with the face and the gap as they
  are. A connection that cannot follow is a warning.

Length and Ends on such a profile say that its end is trimmed to a face: their
OK ends that. Delete's Operations list it as **Trimmed End**.

It follows End Cap (`commands/BuildEndCapCommand.cpp`) in how it picks,
previews and repeats, and Length in what face it takes
(`build::faceTargetOf`).

Logged for UI tests: `Inspect Trim/Extend: waiting for the face`, `… waiting
for the profiles`, `… <n> profile(s): C2 b 600 -> 487.5 mm, 30 deg, …; gap 0
mm; <n> problem(s): …`, and after OK `Trim/Extend: <n> profile(s), gap 0 mm:
C2 b 600 -> 487.5 mm, 30 deg, …`.

Tests: `core/model-tests/build-frames/src/trim_tests.rs` (the planning, the
undo step, refusals, what follows a moved face), `cli.build_trim` (the solids
and the cut list on the real kernel), `cli.build_trim_reported` (the reported
frame) and `tools/ui-build-trim-test.sh` (the panel).
