# Propeller (mitcad#7254)

**Propeller** (`solid.propeller`, `propellerCommand` in
`commands/PropellerCommand.cpp`, its blade's rows in `commands/BladeInputs.cpp`,
which [Fan](fan.md) has too; icon `propeller`; Solid › Create, after Wing
Structure) makes the model's
[`propeller`](../../core/model-api/src/reference/solid-features.md#propeller-a-hub-and-equal-blades):
a hub and equal blades from sections at stations. It is placed and operated as
[Wing](../COMMANDS.md#wing-mitcad6185) and the primitives are. The rows between
Place On and Operation:

| Section | Row | Id | Starts at |
|---|---|---|---|
| | *Type*: *Propeller*, *Wind Turbine* | `used_as` | Propeller |
| Size | *Diameter*, *Blades*, *Rotation* | `diameter`, `count`, `rotation` | 300 mm, 3, Clockwise |
| | *Start Angle* | `start_angle` | 0 deg |
| | *Hub Diameter*, *Hub Length* | `hub_diameter`, `hub_length` | 40 and 32 mm |
| | *Shaft Bore*, *Bore Diameter* | `bore`, `bore_diameter` | on, 8 mm |
| Blade profile | the airfoil profile rows, no prefix, and the trailing edge's | `designation`, … | NACA 2412 |
| | *Least Thickness*, *Thickness* | `least`, `least_thickness` | off, 0.8 mm |
| Twist | *Twist*: *Constant Pitch*, *Blade Angles* | `twist` | Constant Pitch |
| | *Pitch*, *Twist Axis* | `pitch`, `twist_axis_ratio` | 150 mm, 25 % |
| Stations | a row each: *Section*, *Position*, *Distance*, *Diameter* or *Chord*, *Thickness*, *Camber*, *Camber Position*, *Blade Angle*, *Sweep*, *Lean*, *Profile*, *Name* | `stations.<n>.section`, `.placed`, `.radius` or `.radius_ratio`, `.chord`, `.thickness`, `.camber_ratio`, `.camber_position_ratio`, `.blade_angle`, `.sweep`, `.lean`, `.profile_of`, `.name` | five, round at the root and widest halfway out |
| Selected station | *Station* | `selected` | the fourth |
| | what the blade has there, *Insert After*, *Duplicate* | `station_note` | |
| Station profile | the airfoil profile rows of a station with *Own Profile* | `own_designation`, … | the propeller's |
| Tip | *Shape*, *Length*, *Rake Angle*, *End Chord*, *Chord Reference*, *Position* | `tip`, `tip_length`, `rake_angle`, `end_chord_ratio`, `tip_reference`, `chord_reference_ratio` | Elliptical, 12 mm |
| Hub and blades | *Bodies*, *Hub Transition* with its two values, *Hub Blend* with *Blend Radius* | `output`, `transition`, `transition_length`, `growth_ratio`, `blend`, `blend_radius` | Joined Solid |

- **The list has no Add button**: a station belongs between two others, so
  *Insert After* and *Duplicate* put it halfway to the next one, or to the
  tip after the last one. *Insert After* asks `propeller_blade` with `preview`
  for what the shown blade has there. A row's remove button takes it out; two
  stay.
- **A row's id** (`id`, a text of its state) is the station's in the
  definition, so a station keeps its parameters when others come and go. A
  new row gets a number no station of the panel has had (`last_station`).
- **Position, Sweep, Lean, Profile and Name** show in the selected station's
  row only. A plain 0 of Sweep or Lean is left out of the definition: a
  straight blade has no parameters for them.
  Changing Position keeps the station's place: the field that then shows is
  worked out from the other. The same goes for Twist: the first change to
  Blade Angles fills the angles with those the blade has.
- **A station's own profile** is in one set of rows for all stations: a
  list's rows cannot hold them, as their reactions work on the whole panel's
  state. `followSelection` puts what the rows have into the station they
  belong to (`own_station`, `stations.<n>.own_profile`) and fills them from
  the newly selected one; the definition is built from both.
- **The preview's `propeller`** (the `propeller_blade` query's answer) is
  kept in the state (`blade`) by `previewReported`. From it come the station's
  note, the view's lines (`viewZones`: the swept circle, the hub's two ends,
  the outline of the station whose field has the keyboard, else of the
  selected one, in the selection's color) and the markers *Pulls*,
  *Rotation* and *Leading edge* (`previewMarkersIn`). A wind turbine
  (mitcad#8139) has *Wind* in place of *Pulls*, before the hub and pointing at
  it, and the note says the rotation as seen looking into the wind; no other
  row changes with *Type*. They are drawn where
  the component is seen (`placeSeenAt`, asked in `build`). A failing preview
  has none.
- **Handles**: arrows with value boxes for Diameter (half of it, along the
  placement's x axis) and Hub Length (half of it, along the normal).
- **Every value shown is sent**, so that each has a parameter to name.
- **An edit** loads the definition, a radius as Distance and a share as Share
  of Radius. A propeller with a profile the panel has no rows for does not open
  in it.
- **Log**: `Added propeller (Joined Solid), 3 blades, diameter 300, clockwise,
  pitch 150, tip elliptical, 5 stations, NACA 4412`; `Propeller station
  highlighted: Station 4` when the station in the selection's color changes.
- Where Used names the stations' values *Station Chord*, *Station Blade
  Angle* and so on.

**The test**: `tools/ui-propeller-generator-test.sh` with the steps of
`tools/ui-scripts/propeller-generator.mitcad-ui`, in the Floating and the
Docked layout: the preview with its directions, Cancel that leaves nothing, a
station inserted, one with a profile of its own, the other rotation, the user
guide's example, *Wind Turbine* chosen and taken back, an edit with its values back, a refusal, Undo and Redo. The
guide's drawing is written by `tools/propeller-guide-picture.py`.
