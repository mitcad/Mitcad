<!-- SPDX-License-Identifier: MIT -->
# Cope in Ends, and its template (mitcad#7286)

**Ends** (`build.ends`, `commands/BuildCommands.cpp`; its row in
[COMMANDS-2.md](../COMMANDS-2.md)) has *Cope* among its **Joint** buttons: the
end is cut to the outer surface of the member it meets
([Copes](../../core/model-api/src/reference/build.md#copes)).

- The button is shown for an end `build_end_meets` gives a `cope` that is on
  or has no `problem`: a T, an L, and an end beside the other member's axis,
  for which Joint had nothing to choose before. An end that is coped offers
  *Square* to take the cope off.
- **Gap** (`joint_gap`, 0 mm) is shown with it. Picking a coped end shows its
  own gap.
- The panel says what the end is coped to, at which angle and with which gap,
  and what OK cuts it to; a refusal is the model's, in words. OK runs
  `build_edit` with `joint` `{"end", "condition": "cope", "gap"}`.
- **The Cut List** shows `Coped, 45°` for the end (`Level plate, 5°` for
  one cut to a level base plate) and the length to saw, the longest side.
- **The template.** A cut sheet's **Add Components…** lists, after the bodies,
  the coped ends of the sheet's component, or of every member on the design's
  own cut sheets, and there also the frame plates, which are components of
  their own (`DrawingWorkspace::addFrameParts`). A template is added as
  `{"body": "F9.b0", "coped": "a"}`; its panel has no Face, its files always
  carry the member's name, and Print prints it at 1:1.

Logged for UI tests: `Inspect Ends: … , cope to C1 at 45 deg` (`, now` when it
is coped), `Ends of <name>: end a joint cope with C1, gap 1 mm`, `Cut sheet Add
Parts dialog also lists: <name>: template of coped end A`, `Cut list row: … A
Coped, 45°, …`.

Tests: `tools/ui-build-frame-plate-test.sh` (its Windows and macOS counterparts
as in [frame-plate.md](frame-plate.md)),
`core/model-tests/build-frames/src/cope_tests.rs` and `cli.build_cope`.
