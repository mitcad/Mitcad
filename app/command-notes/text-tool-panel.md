<!-- SPDX-License-Identifier: MIT -->
# The Text tool's settings panel, and the Angle of a text in a frame (mitcad#6990)

After the click or the drag of a frame the **Text** tool shows all of Edit
Text's settings, so that a text gets its font, alignment and angle as it is
placed. Edit Text, and so the tool, sets the Angle of a text in a frame.

## The tool and its panel

- **`sketch.place_text`** (`addPlaceText` in `commands/SketchCommands.cpp`)
  is a sketch command of its own, `hiddenInUi` and `unplaced`: only the tool
  opens it. Its inputs are Edit Text's own: `textInputs`, `fillText` and
  `insertTextSettings` make them, fill them and send them for both commands,
  from a `TextSource` (the text as it is without the preview, and as the
  last preview laid it out). A new setting of texts goes into those three.
- **A tool's own panel** (`SketchController::openToolPanel`): the tool stays
  alive and paused (`setPaused`, `setToolInput`) while the panel runs over
  the sketch. `SketchHost::openToolPanel` starts the command
  (`MainWindow::openToolPanel`; `m_openingToolPanel` keeps
  `startFeatureCommand` from ending the tool and from taking the keyboard).
  The tool hears of the panel by `SketchTool::panelOpened`, `panelEdited`
  and `panelEnded`. It opens once the tool's handler has returned and the
  model is idle. A host without tool panels (the sketch of a drawing sheet)
  answers false, and the tool goes on with its two fields as before.
- **The placed text** (`sketch::NewText`, `SketchController::newText`): its
  settings as the panel opens with them, where it is, and the model's answer
  to the last preview.
- **The fields in the view** keep the keyboard and stay beside the panel.
  They and the panel's Text and Height show the same: `TextTool::fieldsEdited`
  sends to the panel, `panelEdited` to the fields, and each knows the text
  last told either way (`m_panelText`, `m_panelHeight`), so nothing goes
  round. The view's field has one line: a line break shows there as `↵`.
  The Height nobody typed is the default, 5 mm exactly in any unit.
- **OK** (Enter in the view is the same) keeps the preview's one
  `sketch.add_text`; the holds of the frame's corners that were dropped on a
  point or a curve join it by `SketchOp::continueLast`, so all is one undo
  step. A corner that the Angle turned away is not held. **Cancel** and Esc
  take the preview back. The tool waits for the next text in both cases;
  Shift and a click on OK does the same as OK.
- **Enter before the panel has opened** adds the text by the tool itself, as
  before.
- **Log:** `Command Text started`, `Panel Text input …`, `Added Text`, then
  the tool's `Added text t7 "…" at …` (`in a frame from … to …`), as before
  the panel.

## Angle of a text in a frame

- Shown whenever the text is not on a path. It is the frame's direction as
  the sketch has it (`angleFieldText`, without the last digits of the
  solve). Edit Text sends it only when the field was changed, so an edit of
  another setting never turns or solves the frame. Position X and Y stay
  hidden: the frame places the text.
- The model turns the frame (`SketchEdit::turn_text_frame`); a driving angle
  dimension on the frame's side takes the value. See [Text numbers as
  parameters](../../core/model-api/src/reference/sketch-geometry.md#text-numbers-as-parameters).
- The tool draws the frame turned (`sketch::frameCorners`) and sends it so
  (`insertNewTextPlace`): two opposite corners and the angle.

## Tests

- `core/model-tests/sketch-text/src/sketch_text_frame_angle_6990_tests.rs`:
  the turned frame, the dimension, an expression, the refusal.
- `app/tests/sketch_text_commands.cpp` (`newTextTests`).
- The shared UI script `tools/ui-scripts/sketch-text-panel.mitcad-ui`:
  `tools/ui-sketch-text-panel-test.sh`, `app.ui-windows-sketch-text-panel`,
  `app.ui-macos-sketch-text-panel`.
