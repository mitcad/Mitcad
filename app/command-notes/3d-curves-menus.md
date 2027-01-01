<!-- SPDX-License-Identifier: MIT -->
# The 3D Curves menus (mitcad#7918)

**3D Curves** is the first entry of both Curves menus, Solid › Create ›
Curves and the Surface tab's Curves group. Its commands choose the curve
first and the plane of its 3D sketch after it (GitHub mitcad/Mitcad#2100); Line
asks for no plane (mitcad#8106).
Code: `app/MainWindowSketch3dCurves.cpp`; the places are in
`app/resources/layout/default.json`, a submenu within a submenu on the Solid
tab ([The layout file](../COMMANDS-3.md#the-layout-file)).

| Command | Name | Sketch tool it starts |
|---|---|---|
| `sketch.line_3d` | Line | `sketch.line` |
| `sketch.arc_3d` | 3-Point Arc | `sketch.arc` |
| `sketch.arc_center_3d` | Center Point Arc | `sketch.arc_center` |
| `sketch.arc_tangent_3d` | Tangent Arc | `sketch.arc_tangent` |
| `sketch.spline_3d` | Fit Point Spline | `sketch.spline` |
| `sketch.spline_control_3d` | Control Point Spline | `sketch.spline_control` |

- **Commands of their own.** Each is a Model action with its sketch tool's
  name, icon and toolbar label, read from the tool's definition, and
  `CommandDef::startsSketchTool`. The sketch tools themselves stay sketch
  commands: their keys, the SKETCH tab and 2D sketches are as before, and the
  new commands have no shortcut.
- **Line starts at once** (`SketchCurve::needsPlane` is false, mitcad#8106):
  its 3D sketch is made on the active component's XY plane, whatever is
  selected, because its points are picked in space; the plane only gives the
  coordinates. The checks before a sketch starts are Create Sketch's
  (`MainWindow::sketchMayStart`). What the tool does then:
  [its note](3d-line-extensions.md).
- **The start of the others** (`MainWindow::startSketchCurve`) is Create 3D Sketch's:
  `startSketch` with 3D chosen, on the one plane or planar face selected, or
  waiting for a plane. Meanwhile `m_sketchCurve` holds the command, the banner
  and the hint name the curve, and the 2D and 3D choice is not offered. The
  pick rules, the refusals and the question of another component are Create
  Sketch's; after a refused face the pick goes on with the curve kept.
- **The tool** (`MainWindow::drawSketchCurve`) starts through `trigger` as
  soon as `createSketchOnPick` has opened the sketch, so the next click is the
  curve's first point.
- **Nothing is left behind.** `m_sketchCurve` goes when the pick ends: Esc,
  a refusal of a selected support, another start of Create Sketch
  (`setSketchKind`), another document. Once the sketch is open, the Esc that
  ends the tool with nothing drawn takes the new empty sketch back too, with no
  undo step (`leaveUndrawnSketchCurve`), whatever **Esc leaves an unchanged
  sketch** says; with something drawn Esc stays in the sketch as always.
- **Tangent Arc** has no curve to continue in a new sketch: its first two
  clicks draw the line that the arc then continues. It does so in every 3D
  sketch without a line, an arc or a spline.
- **The command search** lists a tool's own command first where both match
  alike, and a tool that needs a sketch still says so; `3d line`, `3d curve`
  and the place, Curves › 3D Curves, find the new ones.
- **For agents and guides**: `ui_command` runs them by id, and
  `mitcad.state()`'s `tool` is the command while its plane is waited for,
  then the sketch tool.
- **Logged**: `3D Curves: sketch.arc_3d waits for its plane`, `3D Curves:
  sketch.line_3d starts sketch.line`, `3D Curves: sketch.line_3d cancelled
  before drawing`, `3D sketch Tangent Arc: continues c3 at p2` after its line,
  and `Ribbon menu SOLID/CREATE/Curves/3D Curves: Line | …`; the rest as Create
  3D Sketch.
- **Tests**: ui-sketch3d-curves-menu (Linux, Floating and Docked: every curve,
  both menus, supports selected before and picked after, Line without one),
  `app/tests/sketch3d_draw.cpp` (whether a sketch has a curve to continue) and
  `app/tests/command_search.cpp` (the order in the search).
