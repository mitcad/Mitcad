<!-- SPDX-License-Identifier: MIT -->
# Weld: Whole Frame (mitcad#7286)

**Weld** (`build.weld`, `commands/WeldCommands.cpp`; its section in
[COMMANDS-2.md](../COMMANDS-2.md)) has **Joints** first: *One Joint*, the panel
as it was, or *Whole Frame*, every weld of a frame in one step
([All welds of a frame](../../core/model-api/src/reference/build.md#all-welds-of-a-frame)).
A weld opened for editing is one joint's: Joints is hidden.

- **Members** (`members`): one member picked stands for the whole frame it is
  in (`frame: true`); several are welded only where they meet.
- **Size** (`size_from`): From the Wall, or Custom with **Weld Size**
  (`frame_size`). **Bead**, **Process** and **Intermittent** are the panel's
  own rows, for all the welds.
- The command is a model command (`modelCommandWhen`, `previewModelCommands`):
  the preview runs `build_weld_frame` and takes it back. What it answers is
  read by `modelAnswerWarnings`: the note under Members (`Welds: 11, welded
  already: 2, bolted: 1, left out: 1`) and a warning for each joint left out
  with the two members' names and the reason. Cosmetic welds make no body, so
  their lines are drawn from the `build_frame_welds` query (`viewLines`).
- OK makes ordinary Weld features in one folded timeline group and one undo
  step; each is edited as before.

Logged for UI tests: `Panel Weld members note: Welds: 11, bolted: 1` and
`Welded the frame: 11 weld(s), 0 welded already, 1 bolted, 0 left out`.

Tests: `tools/ui-build-frame-plate-test.sh` (its Windows and macOS counterparts
as in [frame-plate.md](frame-plate.md)),
`core/model-tests/build-frames/src/frame_weld_tests.rs` and
`cli.build_frame_plates`.
