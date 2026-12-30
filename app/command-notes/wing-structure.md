<!-- SPDX-License-Identifier: MIT -->
# Wing Structure (mitcad#7196)

`solid.wing_structure` makes the feature `wing_structure`: ribs and spars
inside a wing. The definition, the names of the ribs and the numbers of the
bodies are [docs/wings.md](../../docs/wings.md)'s; the commands and the query
are in
[the API reference](../../core/model-api/src/reference/solid-features.md#wing-structure-ribs-and-spars).
Edge stock, skins, openings, joints and control surfaces in the same panel, and
the list of the parts, are [wing-structure-parts.md](wing-structure-parts.md)'s.

**The files** in `app/commands/`:

- `WingStructureKeys.hpp`: the inputs' ids. A row's inputs start with its
  list's word: `rib_`, `own_` (single ribs), `spar_`.
- `WingStructureInputs.hpp`, `.cpp`: `WingStructurePanel`, all below the
  wing's pick: the inputs, the rows' actions, what View shows, the marks and
  the highlighted lines. It works on a `CommandState` alone.
- `WingStructureDefinition.cpp`: the definition made and loaded back, and what
  the queries answer.
- `WingStructureCommand.cpp`: the pick, the queries and the command.

**The inputs.** Three lists are rows edited one at a time (`EditedRows`,
[COMMANDS-3.md](../COMMANDS-3.md#rows-edited-one-at-a-time)): rib groups,
single ribs and spars; the parts have five more. A new structure has one rib group with a maximum
spacing of a quarter of the root chord and no spar. Another wing changes the
spacing of the groups that still have the first one. The only wing in the
active component is taken without a pick.

- Ids are never given again: a list keeps its greatest number in
  `<list>#last`, a group's places theirs in `rib_last_place`.
- A group and a spar are named by the number of their id everywhere, `R2` and
  `S3`: in the table, in the view, in a choice of a spar and in a message,
  there with the name after it. The number stays when another row goes. A
  single rib is named by its body's name. The session's "check the value" of
  a row not shown says the same names (`EditedRows::nameOf`).
- `EditedRows::at` puts a row's values over the whole state, so the other
  lists' keys are seen in it. A function is told which list it is for; it
  never finds that out from an id that is empty.
- What removes a row removes what refers to it: a group its single ribs, a
  spar the cutouts of single ribs. A rib that is square to a removed spar is
  asked for another one.
- A field that says no more than the definition means without it is left out,
  unless the stored definition has it (`given` for `sides` and `skin`,
  `spar_vertical_given`) or a parameter has its name. OK without a change
  then writes back what was stored.

**Sections.** The panel ends a section at a list, and at rows of columns, that
has no heading of its own: what comes after it stays in sight when the section
is folded. So a section has its plain fields only, and every list has a
heading (Doubled ribs, Extra ribs, Left out ribs, Own cutouts, folded while
empty; Chosen panels, Group panels, Rib places and Findings, there only when
they are needed). The unit test looks at each list for one.

**The tables** have about 235 px for four columns, so their cells are short: `≤
100 mm`, `Every 50 mm` or `6 per panel` for the ribs, *Bar* for a Rectangular
Bar, `3 × 6 mm` for a size. The name's column takes the width left in each.

**A rib is chosen with its place** (`WingRibRef`, wings.md's "Overrides"): the
values of Single Rib's Rib and of Left out ribs are `r1:p1.3|6|root|p1|0.5`,
the key, `of`, `between` and `share`, or the key alone of one at an end. What
was stored is written back as it was. `WingStructureInfo::keyNow` finds the rib
it means now by the model's rules, and Single ribs refuses two entries for one
rib by that. A left out rib is not among the model's ribs, so its choice is
told by its place (*Place 3 in Panel 1*); one that is gone says so in its row,
and a single rib whose rib is gone has the warning icon in the table.

**Show Wing** is off for a new structure, as an opaque wing covers the ribs.
OK shows or hides the wing's own bodies with `set_body_visible` in the
feature's undo step (`CommandDef::alsoOnOk`). In an edit the box starts from
what is shown now (`wing_shown`), and OK does nothing when it still says
that. The visibility never decides what counts in the mass: Wing Is does.

**The check** is `wing_structure_info` with the panel's definition, asked once
the preview has computed or failed (`CommandDef::previewSettled`), never while
it computes. Without a preview the note says that the fit was not checked and
why, and findings, marks and lines go (`WingStructurePanel::tellInfo`); the
last ribs stay to be chosen from. When the answer's `error` comes with `spars`
or `parts` (ids, as a finding's), the note names the part or the spar as its
row does, and the row is selected once. Its findings are the choices of Findings with their places on hover
(`withChoicePlaces`), each line starting with its rib and spars (*Rib 4, S1,
S2: …*), as a long line is cut at its end; choosing one highlights its rib or
spar until the finding is gone, then the row selected before it is highlighted
again (`kMarkedList`). A single rib
whose place is gone (`unresolved`) shows a notice with Remove Values and
Values Go To, which offers the ribs that the model names.

**View** is `CommandDef::previewLooks`: it hides bodies of the preview, and
the wing's own is shown, seen through or hidden, also while the design hides
it (`PreviewLooks::beside`). It is not in the definition,
is not repeated, and ends with the panel. Interference shows the members that
a finding is about. Nothing here moves the camera.

**Marks in the view** (`EditedRows::inView`), only on what View shows:

- one for a rib group, at the middle one of its shown ribs without values of
  their own; a group of a hundred ribs has one mark too, as each of them would
  select the same row;
- one for each single rib, with the number in its name;
- one for a spar, off the outer end of its last piece that is shown (of the
  first half), on a line of 30 px on past it along the spar. Beside the ends of
  other spars, nearer than a quarter of the structure's diagonal, it goes off
  to the side away from them, or where it lies between two on past its end;
  each further one the same way has a longer line (`standing`). The lines are
  pixels on the screen, so the dots are apart at any zoom.

The highlighted outlines and axes are of what View shows only.

**Logged**: `Wing Structure check: 11 ribs, 2 spars, 0 findings, 0
unresolved` for each answer (a spar in several pieces is one), `Wing Structure
not checked: <why>` without one, and `Wing
Structure highlighted group:r1: 11 lines` (`rib:r1:p1.3`, `spar:s1`) as the
highlight changes.

**Tests**: `app/tests/wing_structure_inputs.cpp`;
`tools/ui-wing-structure-test.sh` with `tools/ui-scripts/wing-structure.mitcad-ui`
(Floating: made, checked, looked at in each view, a mark clicked) and
`wing-structure-edit.mitcad-ui` (Docked: edited and undone).
