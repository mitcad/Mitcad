# Modifiers, drag, placement and keyboard ownership

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## Selection keys

- **Modifiers in a running tool.** Shift held with the step that finishes
  a tool's action (the click that adds a constraint, the Enter that
  accepts a dimension's value) means "at once", as Shift + click does in
  command inputs (mitcad#451, mitcad#2090): what a button would offer
  after the step is done in it. Not Ctrl (it adds to the selection and is
  Cmd on macOS) and not Alt (it orbits in some mouse schemes and opens the
  menu bar).
- **Modifiers of a selection click** (mitcad#3607). With no tool or
  command running, Ctrl + click (Cmd on macOS) and Shift + click add an
  item to the selection or remove a selected one, in the 3D view and in
  sketch mode alike, and on empty space keep the selection. Shift in a
  sketch also reaches what the Selection Filter's empty rows hold
  (mitcad#217); the two meanings go together, never one instead of the
  other. A running tool's Shift is the "at once" of the bullet above.
  In a command, a selection input of one item keeps a plain click's
  meaning (the item replaces its pick, then the next input takes the
  clicks); where several items of one kind make sense in it as a set,
  Ctrl + click (Cmd on macOS) adds an item to that input or takes it out,
  whichever input takes the clicks then (`InputDef::ctrlAddsKinds`,
  mitcad#4419: Measure's Selection 1 and its several edges). Not Shift,
  which is "at once" there. Where a command measures from one pick to the
  next, Ctrl + click (Cmd on macOS) may chain instead, by the state the
  user sees (mitcad#5069: Measure): while the second input of a pair holds
  a pick, a Ctrl + click moves that pick into the first input and puts the
  clicked item in the second (`CommandDef::ctrlClickChains`); while the
  second is empty or hidden, Ctrl + click adds to a set as above. The two
  meanings never apply to the same click. A plain click on empty space
  changes nothing in a command, except where the command clears its picks
  for an easy reset (`CommandDef::emptyClickClears`, mitcad#5069: Measure
  only, which changes nothing in the design and keeps every measurement
  in its History): there every pick of the shown inputs goes and the first
  input takes the next click. Ctrl + click, Shift + click and a left drag
  from empty space (the window selection) keep their meanings there.
- **A drag that chooses many places at once in a command** (mitcad#3997).
  The view's window selection (a left drag past the click distance, where
  the navigation scheme leaves the left drag free) gives the active
  selection input the items inside, as before. Where the places to choose
  lie on a plane of their own (a grid's cells), the command takes the left
  drag on that plane instead (`CommandDef::dragPlane`): the block it holds
  follows the plane's own directions, not the screen's, from what is under
  the press to what is under the pointer, so that it never skews with the
  view; no screen rubber band is drawn, and while the button is held the
  block is drawn on the plane in the hover colour, with the places it
  cannot take in the error colour, as the zones are drawn. Place
  Component, placing by a foot, takes a drag pressed on a grid: let go,
  the free cells of the block where the footprint fits are added to the
  chosen cells. A press and release without a move stays a click; Escape
  drops the drag without choosing. Such a drag only chooses; it never
  makes anything by itself (Place does), and it adds no modifier or mode
  of its own; orbit, pan and zoom keep their buttons and keys.
- **Points a command placed, dragged along their face** (mitcad#4145).
  Where a command's points lie on a face (Curve on Face's fit points),
  they are marked on it, numbered in their order, in the input's colour,
  and a left drag pressed on one moves it over that face under the
  pointer (`CommandDef::itemDragged`: what a click would pick there), the
  preview following; off the face the point stays where it was on it last.
  Let go, the point stays (one step of the panel's Undo); Escape puts it
  back; a press and release without a move stays the click it was. A
  click on the previewed curve between two points inserts one there. A
  condition the face cannot hold is said in the preview's error, in
  words, the face and the place painted when the pointer is over it.
  **A point something else holds** (mitcad#4413, an end held at another
  curve's end) is marked where the preview puts it, as the model holds it
  (taken from the preview, never worked out again in the panel), not where
  it was clicked; it is not dragged or taken out while held, and shows at
  its click again once it is free. **An end point dragged onto another
  curve** (the first or the last point; `CommandDef::itemDragKinds`): over
  a curve, an edge or a point, the point waits where it was on the face,
  and where the pointer is within 8 pixels of that curve's nearer end (or
  of the point) the pick's provisional marker (*A pick's marker*, below)
  stands there with the point's number; let go there, the point snaps on
  and the end is held there in the plainest way (Coincident), its target
  filled, so that a stronger condition can then be chosen. One step of
  the panel's Undo, which also gives the end back its condition and
  target.
- **Where the next one would go** (mitcad#3997). A command that chooses
  several places by clicks shows, under the pointer, where a click would
  add the next one, in the hover colour, or in the error colour where it
  cannot go (the reason in the card or the log, in words), redrawn as the
  pointer moves from place to place without a preview. A pick's marker
  under the pointer that cannot go there (`PreviewMarker::refused`,
  mitcad#4873: Hole's Ctrl held over another face) is drawn in the
  error colour with the reason as its label, and the click there changes
  nothing of what was placed. Ctrl held hides a feature's preview and its
  handles (mitcad#1421), but not the picks' markers: they say what a
  Ctrl + click does there. A component does not follow the pointer
  ([Placing a component](../ui/view.md#placing-a-component)); over a grid,
  where it may, the preview keeps following on that surface's
  plane across its gaps, holes and small faces, and stays where it was
  shown last when the pointer leaves it; it never jumps back to a default
  place (the origin) once it has shown a real one.
- **A running command's own key** (mitcad#3654, `InputDef::viewKey`): a
  command may give one of its check boxes a plain letter that reverses it
  while the pointer is over the 3D view and no field is being typed in
  (BUILD › Connector's Flip: F), so that the preview can be turned without
  leaving the view. The command takes the key before the window's
  shortcut of that letter only then; with the pointer over a panel, a
  field typed in, a menu or a dialog open, the key is the shortcut's as
  before. The check box's tooltip names the key. No modifier: Ctrl, Alt,
  Cmd and Shift with the letter stay the shortcuts'.
- **Space held over an overlay that can be moved** (mitcad#3347): while
  the 3D view itself has the keyboard focus and the pointer is over the
  orientation cube's corner (the view or the corner's own buttons, not a
  panel over the view), Space held makes a left drag anywhere on the
  corner (the cube, its house, an arrow) move the corner instead of
  orbiting or clicking; the view takes Space then, so a running tool (the
  Blocks tool's Rotate 90°) does not act on it. Whenever another widget
  has the keyboard focus (a list's check box, a button, a text entry, a
  dialog, a menu), Space stays that widget's, and only the corner's
  handle moves the corner. Space is otherwise given no held meaning in
  the 3D view: a Space the user binds to a command keeps working away
  from the cube.
- **Modifiers of a mouse gesture** (mitcad#3225). A mouse gesture (the
  right button dragged in one of eight directions and released, running
  the command the user gave that direction) is the plain right drag where
  the navigation scheme leaves it free, and Ctrl + right drag (Cmd on
  macOS) where the right drag moves the camera (`mouseGestureKeys`). Ctrl
  is no exception to the rule above: it is taken only with the right
  button, and only for a drag past the click distance, while no command or
  sketch tool runs, so it never changes what a click does (Ctrl + click
  still adds to the selection, Ctrl + right click opens the context menu);
  and Alt and Shift stay out of it for the reasons above (Alt orbits or
  zooms in some schemes, Shift + right drag pans in the right-orbit
  schemes). The camera's bindings come first: where a scheme (a Custom
  table) binds both right drags, there is no gesture, and Preferences says
  so. A gesture shows its guide under the pointer once it is a drag, names
  the command the release will run there, and runs nothing when it is
  released near its press, cut off by Escape or another button, or points
  at a direction without a command or at one not available now.
