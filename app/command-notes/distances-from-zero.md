# Distances that start at zero (mitcad#8109)

New modeling operations that go by a distance start at zero, as Extrude does
(mitcad#2481), so that no fixed starting size covers a small component or
cuts most of it away. The field shows `0 mm`, in a design in inches `0 in`,
and the command waits.

- **Which**: Press Pull (faces with each Continue, profiles, and edges,
  where the distance is the fillet's radius), Offset Face, Surface Extrude
  (Distance and Distance 2), the surface Extend by Distance, the sheet
  Extend, Sheet Cut's Straight and Projected with Extent Distance, and Edit
  Form's Extrude Faces.
- **At zero** the build answers with `Built::asking` (`distanceIsZero` and
  `askDistance`, `commands/CommandSupport`): a hint in the panel and on the
  status line, no preview, OK disabled. The words are `Type a distance or
  drag the arrow.` where the command has an arrow, else `Type a distance.`;
  for an edge in Press Pull `Type a distance: the radius of the fillet.`
  Logged `Preview <command>: not built: <words>`. The model refuses a zero
  distance for each of these features, so an edit set to zero waits in the
  same way instead of showing that refusal.
- **Picks come first**: a wrong or missing pick is told before the distance.
  Press Pull on a fillet's face and Continue's Edit … Instead open the
  feature without a distance. Surface Extrude's Two Sides waits only while
  both distances are zero; once one is given the two must add up to more
  than zero as before.
- **The arrows** of Press Pull and Offset Face are kept clear of their origin
  (`Manipulator::clearOfOrigin`), as Extrude's: a click on the face or
  profile still takes it away. Along a turn the handle is a ring, which has
  no such lift.
- **Edit Form's Extrude Faces**: `forms::editCommand` makes no command at
  zero, so nothing is previewed, and Apply says `Nothing to apply: drag a
  handle or type a value first.` After an Apply the distance stays in the
  field, as before.
- **A set Default distance** (Preferences › Design) comes first where the
  field takes it; a feature's edit and Repeat keep their values.
- **Not among them**: Offset Surface, whose zero copies the faces in place;
  Chamfer, which starts at its remembered value; Offset Plane; sizes and
  thicknesses.
- **Tests**: `tools/ui-press-pull-zero-start-test.sh` (Press Pull on every
  kind of pick, and Offset Face; Floating in mm, Docked in inches); the
  others in the tests of their commands: `ui-sheet-extend`,
  `ui-extend-setback-to`, `ui-sheet-cut-projected`,
  `ui-surface-extrude-signed`, `ui-form`; `ui-default-distance` for Off and
  a set distance.
