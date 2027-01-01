# Fan (mitcad#8138)

**Fan** (`solid.fan`, `fanCommand` in `commands/FanCommand.cpp`, its blade's
rows in `commands/BladeInputs.cpp`, shared with [Propeller](propeller.md);
icon `fan`; Solid › Create, after Propeller) makes the model's
[`fan`](../../core/model-api/src/reference/solid-features.md#fan-axial-ducted-and-blower):
an axial fan in its frame, a ducted fan or a blower. It is placed and operated
as Propeller is.

A value's row has its parameter's slot as its id, with `_` for the points:
`frame.depth` is `frame_depth`. `kValues` in the source has them all, with
their labels. A part a fan may have or not is a check whose id is
`fan_start`'s name of the part (`kParts`).

| Section | Rows | Shown |
|---|---|---|
| | *Type*: *Axial*, *Ducted*, *Blower* (`kind`), then Place On | always |
| Size | *Frame*, *Duct* or *Spiral Housing* (`housing`) | always |
| | *Frame Size* (`standard_size`), *Size* (`frame_size`) with *Custom Size* | Axial with a frame |
| | *Rotor Diameter* or *Wheel Diameter*, `size_note`, *Tip Gap*, *Blades*, *Rotation*, *Start Angle* | |
| | *Uneven Spacing*, *Largest Shift*, the blades' angles (`angles_note`) | Axial, Ducted |
| Hub | *Hub*: *Plain*, *Motor Cup*, *Spinner* (`hub`), its sizes, *Shaft Bore*, *D-Shaft Flat*, *Screw Holes* | always |
| Blade profile to Tip | Propeller's rows; the profile only while a station takes it, the tip not under a ring | Axial, Ducted |
| Ring and blend | *Tip Ring*, *Hub Blend* | Axial, Ducted |
| Wheel | *Curved*: *Backward*, *Straight*, *Forward* (`wheel_blades`), the wheel's sizes and angles, *Front Shroud*, *Splitter Blades* | Blower |
| Frame, Motor mount | the frame's and the mount's rows | Axial with a frame |
| Duct, Stator and motor | the duct's, nozzle's, stator's and motor housing's rows, `fan_note` | Ducted with a duct |
| Spiral housing | the spiral's rows, *Inlet in Back Too*, *Motor Hole*, *Mounting Ears* | Blower with a housing |
| Bodies | *Make Rotor*, *Make Housing*, *Make Lid*, *Operation* | what the fan has |

- **Type and size fill the rows in** (`fillIn`), from the `fan_start` query:
  the panel knows no proportion of a fan. *Type* fills everything; the size
  (the frame's side, else the rotor's diameter: `sizeSlot`), the housing's
  check, *Hub* and *Curved* fill what the user has not given.
- **What the user has given** is what differs from what the panel filled in
  (`filled`, a text by slot): no row needs a reaction of its own for it, the
  stations' neither. It goes into the query's `keep`. What the query answers
  as `dropped` gets the size's value, waits in `waiting` with its reason, is
  told in `size_note` as a warning, and is back in its row with the first size
  that has room for it. *Curved* takes its two angles from the query even when
  they were typed: it says what they are. An outlet angle typed moves
  *Curved*.
- **A typed size** fills the rows at every character that is a size a fan can
  begin with; nothing is lost by it, as what was given waits.
- **An edit** asks for the definition of the fan's own size first: the parts
  it does not have then have values that fit when they are switched on, and
  what differs from it is taken as given.
- **The preview's `fan` and `propeller`** are kept in the state
  (`fan_report`, `blade`): the notes, the markers *Air Flow* and *Rotation*
  (at a blower's outlet and rim), Propeller's lines and *Leading edge*.
- **Handles**: arrows with value boxes for the rotor's diameter, a custom
  frame's side and the hub's length.
- **Blades without an airfoil** (curved plates) leave `profile` and
  `trailing_edge` out of the definition.
- **A plate without a camber** in the definition is flat, one without a
  camber position is bent in the middle, as the model has it: the rows show
  0 % and 50 % (`loadStation`), not what a new plate starts with.
- **Log**: `Added fan (Axial), 9 blades, diameter 113.2, clockwise, in its
  housing, hub cup`; `Fan of this size has no room for: mount.diameter`;
  `Fan not filled in: …` when the query refused the size.

**The test**: `tools/ui-fan-generator-test.sh` with the steps of
`tools/ui-scripts/fan-generator.mitcad-ui`, in the Floating and the Docked
layout. The guide's drawings are written by `tools/fan-guide-pictures.py`.
