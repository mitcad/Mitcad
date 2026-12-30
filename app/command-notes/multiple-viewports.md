<!-- SPDX-License-Identifier: MIT -->
# Multiple Viewports of a 3D sketch (mitcad#7663)

View › **Multiple Viewports** (`view.multiple_viewports`, checkable,
enabled only while a 3D sketch is edited, no default key) divides the view
into four panes: Top above Front, Isometric above Right. **Next Viewport**
(`view.next_viewport`) makes the next pane the active one, for the
keyboard. Both also run while a panel command (Move/Copy) is open. A 3D
sketch always opens in one view. Finish Sketch, Cancel Sketch, a switch to
the 2D editor and the command itself close the panes and put back the
camera from before them.

## One view, four panes

`ViewPanes` (`app/view/ViewPanes.hpp`) is the area the window's only
`OcctViewer` stands in: the central widget in Docked, the widget under the
cards in Floating. In one view the viewer fills it.

- With the panes open the viewer lies over the **active pane** and has that
  pane's camera. Picks, snaps, the tools of `toolForCommand`, `dragTo`,
  `panelSnapPick` and navigation work as in one view: they read the view's
  camera and local coordinates, which are the pane's.
- The other panes are plain widgets with a picture of the same scene by
  their own cameras (`OcctViewer::panePicture`). `sceneContentChanged`,
  which `OcctViewer::sceneChanged` emits, asks for new pictures; they are
  drawn once per turn of the event loop, and a scene slow to draw waits as
  long as it took last time, at most 200 ms.
- Over each of them lies a `Sketch3dOverlay` of the same controller, whose
  places come from `Sketch3dPane` (`app/sketch/Sketch3dPane.hpp`). What
  follows the pointer (pending geometry, the next point, a drag's
  constrained result, the placement plane) is drawn there directly and
  waits for no picture. Texts beside the pointer show only where the
  pointer is.
- The pane the pointer enters becomes the active one: the viewer gives its
  camera to the pane it leaves, moves, and takes the new pane's. While a
  button is held nothing switches, so a drag stays in the pane it began in;
  what the pane under the pointer gets then is given on to the viewer.
- A press without a move before it (a touch screen) is preceded by one, so
  that the sketch knows where the pointer is.
- A pointer that leaves the pane it entered before the viewer had an event
  of its own there (straight on to a card) leaves the viewer too
  (`ViewPanes::paneLeft`): a tool keeps no snap of the place left while
  values are typed.

## Cameras

Top, Front, Right look along the design's axes, orthographic; Isometric is
a perspective camera from `isometricViewDirection`. Each is fitted to what
is shown when the panes open. The sketch's own frame does not turn them.

`ViewController::setProjection` changes the active pane's projection while
the panes are open and saves nothing. A projection chosen in another window
meanwhile is applied when the panes close.

A pane's title says where it looks now: one that the user turned is
**Turned View**, no longer the view it opened as.

## Placement across panes

Plane, Place, the rotated placement frame, typed values and what is pending
belong to the controller and stay when the active pane changes
(`Sketch3dController::paneChanged`). Until the pointer's first move there,
it counts as over the tool's last place. A plane seen edge-on or an axis
seen end-on in the new pane keeps the last valid place, with the hint the
single view gives.

## Layout

In Floating the panes stand between the side cards, below the top rows and
above the bottom cards (`FloatingLayout` calls `setPaneArea`); when that is
too narrow for two panes of 150 pixels, they go under the side cards. The
message band's row stays free also while no message shows: each step of a
tool shows a hint that fades, and the panes would change their size under
the pointer every time. The orientation cube is in the active pane and
takes no room from the cards; where its square is more than a quarter of
the pane it is hidden (`OcctViewer::updateCubeShown`), because it and its
buttons would cover points of the sketch. All panes have one size, so that
the viewer keeps its own as it moves.

## Log lines

- `Multiple Viewports on`, `Multiple Viewports off: the view before them is
  back`.
- `Active viewport: <top|front|right|isometric> (<the pointer|Next
  Viewport>)`.
- `Viewport camera <projection>`: a projection chosen for one pane.
- For UI tests: `Viewport <key> at X,Y size WxH[, active]: <title>`, the
  middle of each pane in the window; `Viewport pictures drawn`; `3D sketch
  viewport <key> <p3|next point|dragged place> at X,Y: <a>, <b>`, where a
  point shows in a pane and the two design coordinates that this place gives
  back (X and Y in Top, X and Z in Front, Y and Z in Right; `in space` in
  Isometric), logged when it changed; `3D sketch viewports: nothing
  pending`.

## Tests

`tools/ui-sketch3d-viewports-test.sh` (Floating; Docked as
`ui-sketch3d-viewports-docked`), `app.ui-windows-sketch3d-viewports` and
`app.ui-macos-sketch3d-viewports` run one script,
`tools/ui-scripts/sketch3d-viewports.mitcad-ui`.
