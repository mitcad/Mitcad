# Interference over a motion (mitcad#7238)

**Interference** (`inspect.interference`, `interferenceCommand` in
`commands/InspectCommands.cpp`) checks bodies as the design shows them, or
over a joint's motion or a motion study: the model's
[`interference` query with a `motion`](../../core/model-api/src/reference/construction-measure.md#interference-over-a-motion).
The panel's inputs are in `commands/InterferenceMotionInputs.cpp`, its rows
in `commands/InterferenceMotion.cpp` (the model's answer in, an `Inspection`
out).

- **Inputs.** *Check* (`check`): Shown Position or Motion. With Motion:
  *Motion Of* (`motion_of`: Joint or Motion Study, only when the design has
  studies), *Motion Study* (`study`), *Joint* (`joint`, it takes picks once
  its row is clicked; the newest joint with a free motion to begin with),
  *Motion* (`joint_motion`), *Moves In* (`moves_in`, for a joint inside
  flexible occurrences), *From* and *To* (`from_angle`, `to_angle`,
  `from_length`, `to_length`; empty: the joint's limits, said by the
  placeholder), *Least Clearance* (`clearance`) and *Position* (`at_angle`,
  `at_length` or `at_step`, once there is an answer).
- **A check may take a minute,** so the range and the clearance start one
  when they are committed (Enter, leaving the field), not at each key
  (`withOnCommit`). It is a model job with progress; Cancel keeps the pairs
  found until then, with a warning. The last answer is kept
  (`InterferenceAnswer`): moving the slider or choosing a row measures
  nothing but the overlap drawn there.
- **The slider** of Position (`InputDef::withSliderSpan`,
  `framework/MarkedSlider.cpp`) goes over the answer's range and paints the
  ranges of the listed pairs in the theme's warning color. The rows say the
  same ranges in words. It has a line of its own over the field: beside a
  value with its unit it would be no wider than its handle.
- **A row** writes its worst position into Position
  (`Inspection::Value::sets`). The view places the occurrences there
  (`Inspection::pose`, `CommandHost::showMotionPose`,
  `MainWindow::placeAtPose`; the model is not changed), draws the overlap or
  the line between the two nearest points, and moves so that they are in
  sight. A second click, or another position, lets the row go; closing the
  panel puts the bodies back.
- **Keep Position** (`Inspection::Action::command`) is `drive_joint` or
  `play_study` at the shown position: one undo step. The check holds and is
  not made again.
- **OK keeps the check** in the Analysis folder with its motion, clearance
  and the state of the design (`checked`). Opened again it runs again, a
  whole turn from where it began when it was kept (`start` of its motion)
  until another motion is chosen. When
  the design has changed since, the panel and the row's tooltip in the
  Browser say so (`changed` of the `analyses` query).
- **Log:** `Inspect Interference: 1 collide; Door x Pipe collides
  51.373..64.78, worst 3890.6 at 58.09`, `… clear; least A x B: 2 at 90`,
  `… asks: …`; `Panel Interference slider at_angle from A to B, marked:
  x..y` and, as drawn, `Panel Interference slider at_angle at X,Y, W wide, M
  marked` (pixels); `Motion position: 1 occurrence(s) moved` and
  `Motion position: the design as it is`; `Panel Interference result action Keep Position done`;
  `Browser analysis Interference1: the design has changed since`.
- **Tests:** app.unit (`app/tests/interference_motion.cpp`: the rows, the
  marked ranges, the positions' texts, the slider), ui-interference-motion
  (Linux), `app.ui-windows-interference-motion` and
  `app.ui-macos-interference-motion`, all with
  `tools/ui-scripts/interference-motion.mitcad-ui` and
  `interference-motion-dark.mitcad-ui`: a door that hits a pipe.
