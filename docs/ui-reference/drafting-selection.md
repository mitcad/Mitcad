# Drafting selection, grips and modification

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**Drafting selection** (mitcad#4739). This rule is for 2D drafting only
(a drawing's model space and its sheets' paper space); the 3D view and
sketches keep *Modifiers of a selection click* (under
[Selection keys](gestures.md#selection-keys)) as they are. Two click rules,
MitCad's the default:

- **MitCad's rule** is the 3D view's: a click replaces the selection,
  Ctrl + click (Cmd on macOS) and Shift + click add an entity or take a
  selected one out, a click on empty space clears the selection (with
  Ctrl or Shift held it keeps it), a window or a crossing replaces it
  (with Ctrl or Shift adds to it).
- **Classic drafting selection** (Preferences › Drawings, a check box
  on the page of the drawings' corner dots, off by default) gives the drawing
  areas the established drafting rule, since the people who draft know
  it: a click adds, Shift + click takes out, a click on empty space
  changes nothing, a window or a crossing adds (with Shift takes out).
  It changes nothing outside 2D drafting.
- In both, **Esc** with no command running clears the selection; with
  one running it ends the command first. A left drag past the click
  distance is a **window** from left to right (what lies wholly inside;
  a solid line) and a **crossing** from right to left (also what it
  touches; a dashed line), over a faint fill of the selection's color,
  as the sheet's box selection is drawn. **Tab** after a click on
  overlapping entities takes the next of them in the place of the one
  taken. An entity on a layer that is off, frozen or locked is never
  selected (a locked layer's entities stay drawn faded and snapped to).
- **Delete** (and Backspace) with no command running and nothing typed on
  the command line erases the selection, as Erase does, in one undo step.
  With text typed the keys edit the text. While a command runs Delete does
  nothing and Backspace takes back the last value.
- **At a command's selection prompt** clicks and windows add whatever
  the rule (Shift takes out), the prompt's default shows how many are
  selected, and Enter gives them, as the classic command lines do. A
  command started with entities selected takes them at once when its
  first step asks for a selection; any other command clears them.
- **Selected entities** are drawn over the ink in the selection's color
  (`Select`), a little wider than their lines. **Grips**, for up to 100
  selected entities, are small filled squares in the same color, the one
  under the pointer in `Hover`. A press on a grip with no command
  running starts Grip Edit there on the command line: the grip's place
  is asked first (Stretch), Enter goes on to Move, Rotate, Scale and
  Mirror about it, each also an option of the prompt and typed as any
  value (a distance towards the pointer, coordinates, an angle, a
  factor). The selection stays after Grip Edit.
- **Selecting by properties** (mitcad#5216): Quick Select (`qselect`)
  and Select Similar (`selectsimilar`) keep the established commands'
  names, steps and choices, since the people who draft know them, as
  command line steps with options: Quick Select's *Apply to*, *Object
  type*, *Property*, *Operator*, *Value* and *How to apply* in that
  order, each with the established default (Entire Drawing, or Current
  Selection when something is selected; Multiple; Equals; Include); an
  operator is also taken as its sign (`=`, `<>`, `>`, `<`, `*`). Select
  Similar asks its selection (taken at once when there is one) and keeps
  what it compares under its *Settings* option, each property an option
  that turns on or off, the prompt saying what is compared. They are
  transparent commands that run only with no command running or at a
  selection prompt; what they find is the selection, as a window's is,
  and the command line says how many they found. Whether the Drawing
  workspace also gets a Quick Select dialog or a panel section, and its
  layout, is the owner's to settle (mitcad#5216).
- **A dynamic block reference's own grips** (mitcad#5230) are drawn in
  the same colors and within the same square as the other grips, in the
  shapes the established programs give them: a filled square for a point
  or base point, two small arrows pointing apart along the parameter for
  a distance (linear, XY, a constraint's), a filled circle for a
  rotation, one arrow across the flip line pointing the way the flip
  goes for a flip, a triangle pointing down for a lookup or visibility
  parameter. A press on one starts Grip Edit there, as on any grip, but
  without its modes: a distance's grip asks *Stretch to point* and sets
  the distance there, snapped to the block's list (else its increment
  and range); a flip's grip flips at once; a lookup's or visibility's
  grip offers its rows or states as the command line's options under the
  parameter's label (*Visibility state* for the visibility parameter),
  the one the reference holds the default. Each is one undo step named
  after Grip Edit.

**The drafting modify commands** (mitcad#4741). The commands that change
entities (Erase, Move, Copy, Rotate, Scale, Mirror, Align, Array, Draw
Order) select first, on the command line's terms above, since the people
who draft know them:

- **Selecting** is its own step: `Select entities to <verb>` (the
  command's verb, lowercase); a click in the view adds the entity under
  it to the selection (mitcad#4739), which the view highlights, and
  Enter gives the whole selection to the command, as one step. A
  selection made before the command skips the prompt. Enter with nothing
  selected is refused in words. Every drafting command that selects
  works this way; a step that takes a single entity (`Entity to go
  above`, `Object to trim`) is a pick, one click, not a selection.
- **Points** are named by their role in sentence case (`Base point`,
  `Second point`, `First point of the mirror line`,
  `First destination point`); a second point's step has the first as
  its base, so that the view draws the rubber band from it.
- **Variants of a command are options of its value step**, not separate
  commands: Copy and Reference at Rotate's angle and Scale's factor,
  Displacement at Move's base point. An option taken once is not offered
  again in the same command.
- **Yes or No questions** are a choice step whose prompt is the question
  (`Erase the source entities?`) with the options Yes and No and the
  default Enter takes in `<…>`. The default keeps what is there and adds
  nothing unasked: No for erasing a source and for scaling while
  aligning; Yes where the command's purpose is the change (an array's
  items turned with it, aligned to its path).
- **Limits** a command keeps (an array's 100 000 entities) are checked
  when the value is given, before anything is made, and the refusal names
  the limit.

**The drafting entity pick** (mitcad#4742). A drafting command's step
that asks for one object (the object to offset, trim, extend, fillet,
break or lengthen) takes a left click on it in the drawing area: the
entity under the pointer within 5 pixels, with the point clicked, which
decides the piece, end or side the command acts on, as drafting has it.
No snap marker is shown and no snap applies at such a step (the click
picks, it places nothing); a click on nothing does nothing. The prompt
names what is picked in words (*Object to trim*, *Second line*), and a
refusal says why in words without naming the object (*No cutting edge
crosses the object where it was picked.*). Picking several objects into
a selection set is the selection's rule (mitcad#4739), not this one.
