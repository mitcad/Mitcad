<!-- SPDX-License-Identifier: MIT -->
# Assembly instructions (mitcad#7285)

A picture manual of an exploded view, and one step of it on a drawing view.
The model's side is
[Assembly instructions](../../core/model-api/src/reference/drawing-views.md#assembly-instructions)
and
[One step of an explode view](../../core/model-api/src/reference/drawing-views.md#one-step-of-an-explode-view).

- **Create Drawing, Kind Assembly Instructions** (`askNewDrawing`,
  `app/drawings/MainWindowDrawings.cpp`; not in Create Drawing of Flat
  Pattern): **Exploded view** (`drawingExplode`: the component's, the one
  shown in 3D first), **Size** and **Orientation** (the rows of a drawing,
  with values of their own: they change places with the drawing's when the
  kind changes), **Steps per page** (`drawingStepsPerPage`: 1, 2, 4, 6),
  **Parts page** (`drawingPartsPage`) and **Cover** (`drawingCover`).
  Template, Projection and Standard are hidden.
- **What it opens with**: A4, portrait, one step per page, both boxes on;
  then what was chosen last, kept when a drawing is made
  (`drawings::InstructionsChoice`, the settings
  `createDrawing/instructions…`). The kind itself is Drawing again.
- **Nothing to make pages of**: without an exploded view, or with one that
  has no steps, the dialog says so with **Auto Explode** beside it
  (`drawingNoSteps`, `drawingAutoExplode`), and OK waits. Auto Explode is an
  undo step of its own, before the drawing's, and stays when the dialog is
  canceled.
- **Create Instructions…** in the Explode panel
  (`explodeCreateInstructions`): the same dialog at the kind, with the
  panel's view chosen; gray, with the reason, while the view has no steps.
  The panel stays open over the new drawing: its changes go to the pages.
- **The command**: `add_assembly_instructions` with the pages' texts in the
  application's language (`drawings::instructionsWords`; `{n}` is where the
  model writes the number) and the name `<component> Instructions`, with a
  number when that is taken. The drawing opens at its first page; no tool
  starts.
- **Note** of Explode Step (`note` in `app/commands/ExplodeCommands.cpp`): a
  box of several lines, sent with a step edited also when it is empty, which
  takes the note away.
- **Step** of a base view, under Exploded View: in the Base View tool
  (`explode_step`, `drawingOption_explode_step`) and in the placed view's
  panel (`drawingViewExplodeStep`). All Steps, then each step as `2: Lid` in
  the order things are put in place (`drawings::explodeStepChoices`); gray
  while the view is assembled. Another exploded view starts at All Steps. In
  the tool a step turns **Shaded** on, which tells what the step adds; it can
  be turned off again. A view whose step was removed shows *Removed Step*
  until another is chosen.
- **Logged**: `Create Drawing dialog: assembly instructions of Explode1, A4
  portrait, 1 step(s) per page, parts page on, cover on`, `Create Drawing:
  Auto Explode, 1 exploded view(s)`, `Assembly instructions made: 5 page(s),
  3 step(s)`, `Drawing Base View Step: 4 step(s) to choose from`, `Drawing
  view step: 2` (`all`).
- **Tests**: ui-assembly-instructions (Linux),
  `app.ui-windows-assembly-instructions`, `app.ui-macos-assembly-instructions`
  (one shared script), `assemblyInstructionsTests` in app.unit;
  `cli.assembly_instructions` and `cli.assembly_instructions_look` on the
  real kernel.
