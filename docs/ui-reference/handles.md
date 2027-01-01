# View controls, previews and handles

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **Choice dots in the view** (`Manipulator::Kind::Toggle`): where a
  panel chooses among things that have no face or edge of their own to
  click (a pattern's copies, Boundary Fill's closed regions, mitcad#2149),
  a dot at each one in the view turns it on or off with a click, and a
  text field of the panel lists the chosen ones by number (`1, 3`), so
  that they can be typed too. The dots show as soon as there is something
  to choose, before any preview. Where a choice is needed and there is
  only one thing to choose (Boundary Fill's one closed region), it is
  chosen at once. The pieces a command makes before it keeps some (Split
  Body's Keep: Selected, mitcad#2504) are chosen the same way: their faces
  are not there to click before the command has made them, so a dot sits
  inside each piece, and the dots stay while the panel waits for the
  first click and shows no preview. Pieces that do have faces of their
  own, but leave the view once the preview keeps others (Split Body's
  Separate Pieces, mitcad#3208), are picked by a face first, with no
  preview while none is picked; from the first preview on, a dot in each
  piece adds or takes away a piece the faces can no longer reach, its
  number in a text field as above. A table's rows (Table Pattern's
  Suppressed, mitcad#2691) are chosen so too: a dot at each copy once the
  preview places them, and before that, also before any object is
  picked, at each row's place on the plane, read from the table.
- **A preview's pieces** (mitcad#2691, `CommandDef::previewTone`): a
  command that cuts a body into pieces (Split for Print Bed) draws the
  pieces in two alternating tones, the preview's blue (`PreviewAdd`) and
  `PreviewPiece`, so that two pieces side by side differ, and the parts
  that join them (pins) in `PreviewPart`. The tones tell things apart;
  they are no categories and need no legend.
- **Handles in the view** (`Manipulator`, the sketch's `SketchHandle`;
  mitcad#3895, GitHub mitcad/Mitcad#1195): a handle drawn in the 3D view or
  in the sketch is one a drag works, in the handles' color (`Handle`):
  an arrow drags its value, a ring turns its angle. A handle that cannot
  be dragged now is not drawn, not drawn faint or grey: an arrow seen
  end-on (Free Move's, until the view turns), a direction that moves no
  copy (a sketch pattern's with Quantity 1). A value that the command can
  drag in the view gets a working handle (Plane Along Path's Distance:
  an arrow along the plane's normal that slides the plane along the
  path), not a look-alike that takes no drag. A direction shown only so
  that it can be seen (a construction plane's normal, which Reverse
  Normal turns) is a marker, not a handle: a small arrow in ink, never in
  the handles' color, with a caption beside it that says what it is
  (**Plane normal**, a path's **Direction**), and it takes no press.
  A **plane handle** (`Manipulator::Kind::Plane`, mitcad#5529: Edit Form's
  Transform) is a small square between two arrows, in the color of the
  axis square to its plane, faintly filled, that a drag moves in that
  plane (both values at once). It follows the rules above: not drawn
  while its plane is seen edge-on, and it never takes a press that an
  arrow or a ring would take (only inside the square or right at its
  outline); it sits near the middle, so that the rings, seen at an angle,
  pass outside its middle, and clear of the arrows. A command that
  shows Free Move's arrows and rings together may add the three squares;
  a single arrow or ring gets none.
  A **square knob** (`Manipulator::square`, mitcad#8224: Edit Form's
  Transform) at the end of a line from the middle scales along its axis,
  beside the arrows that move: on the axis' negative side, in its color,
  only the knob taking the press, and not drawn along an axis on which the
  picks have no extent.
