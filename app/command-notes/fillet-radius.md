<!-- SPDX-License-Identifier: MIT -->
# Synchronous Modeling: Fillet Radius (mitcad#8202)

`solid.fillet_radius` (Solid, Modify, Synchronous Modeling, after Radial
Dimension; GitHub #2190; the model's
[`rounding_radius`](../../core/model-api/src/reference/face-features.md#radius-of-a-bodys-rounding)),
in `app/commands/FaceDimensionCommands.cpp` beside Linear and Radial
Dimension ([face-dimensions.md](face-dimensions.md)), whose value, arrow and
`Before:` line it shares. No default shortcut; found by fillet, round,
rounding radius, synchronous modeling and direct editing.

- **Rounding** (`faces`): roundings of one body, any number. What a rounding
  is, the geometry says (`geometry::rounding_of`, read from the body in
  `roundingOf`): one radius between two faces it runs smoothly into. A wall
  in several pieces is read whole: a piece of a bore's is none, and of a
  rounding in strips the other strips are part of the chain. A click
  on another face says so in the status bar. The rest of each one's tangent
  chain, which changes with it, is drawn in the input's color
  (`InputDef::addedPicks`, `chainsOf`).
- **Radius** (`radius`) starts with the first picked rounding's radius, with
  all its digits, and follows the picks until it is typed over (`suggest`).
  The arrow runs from the rolling ball's center to the middle of the
  rounding.
- **Radial Dimension** does not take a rounding: the status bar says to use
  Fillet Radius or to change it in its own feature. The round end of a slot
  is no rounding; Radial Dimension takes the click, and the model's refusal
  names its sketch.
- **Logged**: `Added rounding radius, radius 9`.
- **Tests**: `tools/ui-fillet-radius-test.sh`
  (`tools/ui-scripts/fillet-radius.mitcad-ui`: Radial Dimension's hint and
  its click on a piece of a split wall, the
  radius taken from the pick, OK, the edit and its undo),
  `tools/ui-solid-menus-test.sh` (the submenu); the geometry in
  `cli.fillet_radius` and `cli.fillet_radius_imported`.
