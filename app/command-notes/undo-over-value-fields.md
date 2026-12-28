<!-- SPDX-License-Identifier: MIT -->
# Undo and Redo over a sketch tool's value field (mitcad#7294)

A drawing tool gives its first value field the keyboard by itself
(`SketchController::setFields`), and a line edit keeps the Undo and Redo
keys for its own text. Until something is typed that text is the tool's
live value, with nothing to undo, so Ctrl+Z in the middle of a drawing did
nothing (GitHub mitcad/Mitcad#2015).

- **The rule** (`fieldLeavesHistoryKey`, `framework/HistoryKeys.hpp`): a
  field leaves the key to the window when it is one of `edit.undo`'s or
  `edit.redo`'s own keys (Keyboard Shortcuts' choice, both of Redo's; a
  non-Latin layout's key at their place too, `KeyPosition.hpp`), the command
  can run, nothing is typed into the field and the field has no step of its
  own text for that key. A field that was typed into keeps the keys for its
  text, also when it was emptied by hand and Undo brings its text back.
- **What runs** is the window's command, as from its button:
  `MainWindow::undo` drops what the tool has half drawn
  (`SketchController::resetTool`: a Line chain ends, the tool stays on) and
  takes the last step back. Redo leaves the tool as it is.
- **Where:** every 2D sketch tool's fields, the Text tool's too
  (`SketchController::liveValueShortcut`, beside Hide/Show Bodies' and
  Construction's keys), so also those over a drawing's sheet, where
  `MainWindow::undo` now drops the half-drawn part as well; the 3D
  Sketch palette's tool, Rotate and dimension fields
  (`Sketch3dPalette::leavesHistoryKey`). The palette empties a field with
  `setText`, not `clear`, which would leave the field an undo step of its
  own, and gives the view the keyboard when the tool's last fields go.
- **AppKit's inline editor** (`platform/NativeInlineEditor.hpp`): the
  presenter's property `nativeInlineLeavesHistory` says that nothing is
  typed; the menu's and the toolbar's Undo and Redo then run the commands
  instead of the text's (`nativeInlineEditorLeavesHistory`).
- **Not changed:** the value editor of a placed dimension, which opens to be
  typed into, and a command panel's fields, whose session has its own undo
  (mitcad#1713).
- **Tests:** the unit test `historyKeysTests` (`tests/history_keys.cpp`);
  `tools/ui-sketch-field-undo-test.sh` (Linux),
  `app.ui-windows-sketch-field-undo` and `app.ui-macos-sketch-field-undo`
  with `tools/ui-scripts/sketch-field-undo.mitcad-ui`; on a drawing's sheet
  step 6 of `tools/ui-scripts/drawing-sketch-editor.mitcad-ui`.
