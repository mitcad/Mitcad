<!-- SPDX-License-Identifier: MIT -->
# Swept Flange (mitcad#6670)

`sheet.swept_flange` (Sheet Parts, Create, after Contour Roll; the model's
[`sheet_swept_flange`](../../core/model-api/src/reference/sheet-metal.md#sheet_swept_flange)),
in `app/commands/SheetCommands.cpp` (`sheetSweptFlangeCommand`).

- **Flange Profile**: lines and arcs of one sketch. **Edge Path**: free edges
  of one flat face, or their side faces; **Tangent Chain** (on for a new
  flange) goes on along the edges that run on tangent.
- **Own Longitudinal Radius**, **Own Longitudinal K-Factor**, **Own
  Transverse Radius** and **Own Transverse K-Factor** each show their value
  when on; off, the sheet's rules' value is used. The hidden fields follow the
  rules of the sheet the path is picked on (`showSweptRules`), so a value of
  its own starts from the one it replaces.
- **While it is set up** the preview shows the folded sheet with its corners
  rounded, and the message line the flange's width laid flat and, where the
  path turns, how far the free edge is stretched and shrunk. Radii that do not
  fit and flanges that would run over themselves are refused there in words.
- **Unfold**: a face of the flange is a **Fixed Face**, kept at the picked
  point (`stationary_at`) with or without **Bends**; its bends are picked on
  its faces.
- **Flat Pattern**: the browser's row says that the pattern is an estimate
  where the flange turns, with the greatest stretch and shrink. The question
  about fold lines on export stays with triangulated patterns.
- **Logged**: `Added swept flange along 3 edge(s), longitudinal radius the
  rules', K-factor the rules', transverse radius 6 mm, K-factor the rules'`.
- **Test**: ui-sheet-swept-flange (Linux, Floating).
