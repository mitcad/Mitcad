<!-- SPDX-License-Identifier: MIT -->
# Alt and Alt+Shift pick the whole body or its component (mitcad#8142)

With Alt held (Option on macOS) a click in the 3D view takes the whole body
under the pointer, with Alt+Shift the innermost component occurrence that
holds it, a body in no component as itself. Ctrl (Command) with them adds or
takes out. The keys choose what a click picks; they are not the "at once" of
a running tool.

- **The rule** is Select Parent's, header-only in
  `framework/SelectionStep.hpp`: `wholePickOf(keys)` (None, Body, Component),
  `wholePickItem(item, whole, lookup)` over `selectionParent`, and
  `wholePickSelectionKeys(keys)`, the keys as the selection reads them: with Alt
  held Shift is dropped, so it neither adds (`MainWindow::onPicked`) nor places
  at once (`CommandSession::picked`, `clickedAt`).
- **Where it applies** the window says (`MainWindow::wholePickOffered`, given to
  the view with `OcctViewer::setWholePick`): outside commands and sketches, but
  not in Create Sketch's plane pick, an annotation's pick, the Render
  workspace's picks or while a Flex node is pulled. In a command
  `CommandSession::wholePickOffered`: Alt where the active input's kinds have
  bodies now, Alt+Shift where they have components; the input's own test then
  decides each item (`activeAccepts`). Not in a sketch's command, nor in one with
  `CommandDef::readsAlt` (Flex): a new command that reads Alt with the pointer
  sets it.
- **The view** (`OcctViewer::m_wholePick`): while it applies, `activeKinds()` is
  bodies only, so the bodies are picked whole and nothing in front of them is;
  `acceptsOwner` leaves out what is not selectable and does not ask the filter.
  `wholeItem` turns the body found into its component in `hovered`,
  `hoverMoved`, `picked`, `itemAt` and the pick list. A right click's menu is
  as without the keys.
- **When**: a key pressed or released (`wholePickKey`, the application's event
  filter) picks again under the resting pointer; a move brings the keys held
  then; a press takes its own. A change while a button is down or a click
  waits for its frame is applied after that frame (as Shift's, mitcad#2189).
  A click kept during a job is taken with the keys it was made with
  (`itemAtKeys`). Logs `View picks whole: body` (`component`, `off`).
- **The highlight** of a body is the view's own hover. A component's other
  bodies, those of components inside it too, are drawn with it as a hovered
  Browser row's (`updateWholeHover`); logs `View component hover: O3, 1 other
  body` and `none`.
- **Drags** stay the navigation's: OCCT takes a press and release within its
  click distance as a click also where Alt + left is bound to a gesture. Alt's
  click was a pick already (mitcad#1713); Alt with Shift or Ctrl is bound as
  one only while it applies (`bindWholePickClicks`), so elsewhere such a click
  does nothing, as before.
- **The menus**: a move over the view with Alt held uses that Alt up
  (`MenuBarReveal::altUsedByGesture`), as a click does.
- **Windows** asks for another keyboard language when Alt+Shift goes up
  (`WM_INPUTLANGCHANGEREQUEST`); after a press with Alt+Shift on the view the
  request is refused (`platform/InputLanguageHold.cpp`).
- Tests: `app.unit` `tests/selection_step.cpp`, `tools/ui-selection-step-test.sh`,
  `tools/ui-navigation-gesture-state-test.sh`.
