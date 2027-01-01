# Holes, threads and machine elements

The model API reference of holes, threads, clearance holes by screw size, fasteners, gears, bearings and plastic part features. [README.md](README.md) lists every topic file.

Each feature type, command and query of this topic has one entry here:

- features: [hole](#hole), [thread](#thread), [plastic_rule](#plastic_rule),
  [boss](#boss), [lip, groove](#lip-groove), [snap_fit](#snap_fit),
  [rest](#rest), [gear](#gear), [pulley](#pulley),
  [shaft_spline](#shaft_spline), [shaft_groove](#shaft_groove);
- queries: `shaft_groove_sizes` ([Shaft grooves](#shaft-grooves)),
  `hole_sizes` ([Clearance holes by screw
  size](#clearance-holes-by-screw-size)), `thread_undercut`
  ([Thread undercuts from public tables](#thread-undercuts-from-public-tables)),
  `gear_values` and `gear_link` ([gear](#gear)), `pulley_values`
  ([pulley](#pulley)), `seat_frame` ([Seats on shafts](#seats-on-shafts)),
  `place_frame` ([The `at` placement](#the-at-placement)), `gear_pair`
  ([Gear Pair](#gear-pair)), `belt_drive` and `belt_check` ([Belt
  Drive](#belt-drive)), `gear_drive` and `gear_drive_values` ([Gear
  Drive](#gear-drive)), `cam_thread_standard` and `cam_turn_face` ([Turn
  Threading from the thread table](#turn-threading-from-the-thread-table));
- commands: `link_gears` ([gear](#gear)), `add_gear_pair` ([Gear
  Pair](#gear-pair)), `add_belt_drive` ([Belt Drive](#belt-drive)),
  `add_gear_drive` and `edit_gear_drive` ([Gear Drive](#gear-drive)).

## Feature definitions

### hole

```json
{"type": "hole",
 "placement": {"type": "face", "body": "F2.b0", "face": "F2:end(r{…})", "points": [[30, 20, 20]]},
 "diameter": 10,
 "kind": {"type": "counterbore", "diameter": 16, "depth": 5},
 "tip_angle": 2.0595,
 "extent": {"type": "distance", "depth": 10},
 "thread": {"designation": "M10x1.5", "class": "6H", "modeled": false}}
```

- `placement`: one of
  - `{"type": "face", "body": b, "face": f, "points": [[x, y, z], …]}`:
    points put onto a planar face's plane, one hole each; on a cylindrical
    face each point moved across its axis onto the cylinder, the hole
    along the radius into the material;
  - `{"type": "face_offsets", "body": b, "face": f, "edge1": e1,
    "offset1": o1, "edge2": e2, "offset2": o2}`: one hole at those
    distances from the lines of two edges, on the face's side of both;
  - `{"type": "sketch_points", "sketch": uid, "points": [[u, v], "c5",
    "p3", …]}`: sketch coordinates, the centres of the sketch's circles,
    arcs and ellipses, or its points (`setPositionBySketchPoints` in .f3d
    designs); with `"all": true` instead of `points`, a hole on every
    point of the sketch ([A hole's placement
    sketch](#a-holes-placement-sketch)); with `"start": g`, a planar face
    or a plane, the holes start on it instead of the sketch's plane
    ([Sketch holes started on a
    face](#sketch-holes-started-on-a-face));
  - `{"type": "plane", "plane": g, "points": [[x, y, z], …]}`: points put
    onto an origin plane, a construction plane or a planar face's plane:
    the holes start on it, also inside a body, and cut the participants
    they reach (`setPositionByPoint` on a plane in .f3d designs);
  - `{"type": "cylinder_offset", "body": b, "face": f, "plane": g,
    "offset": o, "toward": [x, y, z]}`: one hole on a cylindrical face, at
    the point of its axis `o` from the plane `g` the axis crosses,
    measured along the plane's normal on the face's side of it (along the
    axis for a plane square to it), on the side of the axis where the
    point lies, along the radius into the material
    (`setPositionByPlaneAndOffsets` on a shaft's side in .f3d designs);
  - `{"type": "at", "at": {…}}`: one hole placed by picked geometry ([The
    `at` placement](#the-at-placement)).

  Holes go against the face, plane or sketch normal, into the material;
  `flip` turns them round (`isDefaultDirection` false). The Hole panel
  edits `face_offsets`, `plane` and `cylinder_offset` placements as they
  are (Placement From Two Edges, On a Plane, Along a Shaft), the
  distances as Edge Offset 1 and 2 or Offset. The `feature` query of a
  hole gives the number of holes it makes ([A hole's number of
  holes](#a-holes-number-of-holes)).
- `kind`: `{"type": "simple"}` (default), `{"type": "counterbore",
  "diameter": D, "depth": d}`, `{"type": "countersink", "diameter": D,
  "angle": a}` (the cone's full angle), `{"type": "counterdrill",
  "diameter": D, "depth": d, "angle": a}` (a counterbore whose floor is a
  cone of the full angle narrowing to the hole), `{"type": "nut_pocket",
  "across_flats": s, "depth": d}` (below).
- A nut pocket (`kind` `nut_pocket`) is a hex pocket for a nut about the
  round hole, for printed parts: a regular hexagon `across_flats` wide,
  `depth` deep. The [hole_sizes](#clearance-holes-by-screw-size)
  query's `nut_pocket` gives both for a screw size: ISO 4032's nut with a
  clearance (M3: 5.5 + 0.3 across the flats, 2.4 + 0.3 deep), and
  `thin_nut_pocket` ISO 4035's thin nut's; the hole stores them as plain
  values. Place the hole on the face where the screw comes out: the
  pocket lies at the hole's start. Optional:
  - `offset`: the pocket's top that far below the hole's start (0 when
    left out); a pocket below the start with no slot is a closed cavity,
    for a nut put in at a print pause;
  - `angle`: the hexagon turned about the axis from where its first
    flat's normal lies along the x axis projected onto the start plane
    (the y axis for a hole along x), counterclockwise about the hole's
    direction, as a press fit's section;
  - `slot`: a side slot to slide the nut in, the pocket run out sideways
    to that distance from the axis (more than the corners' `across_flats
    / √3`, usually out of the body), along the first flat (a quarter turn
    on from its normal), as wide as across the flats and as deep;
  - `slot_end`: the slot run out to a flat face or an unbounded plane
    instead of a distance, in the same form as a To Object extent
    (`{"type": "face", "body": "F3.b0", "face": "F3:side(c1)"}`). The
    slot aims sideways at that exit from the pocket's own position and
    uses the distance at both the roof and the floor to meet an oblique
    plane; the exit must lie past the pocket. It gives the slot's
    direction in place of `angle` and is exclusive with `slot`;
  - `existing: true`: a pocket for a bore that is there already, with a
    `placement` of type `at` whose `at.axis` is a circular rim at the end
    of the bore (refused otherwise: `pick a circular edge at the end of
    the existing hole`). The pocket's `offset` is measured from the
    picked end of the cylindrical bore, the bore gives the diameter at
    each evaluation, and the cutter holds only the pocket and its slot;
  - `source`: the nut the values were chosen from, for the panel:
    `{"nut": "thin", "size": "M3", "clearance": "0.3 mm", "fit":
    "normal"}`, `nut` `hex` or `thin`, `fit` one of the clearance fits
    (`normal` when left out). It only records the choice: the pocket
    takes its width and depth from its own `across_flats` and `depth`.

  The pocket must be wider than the hole and, with a `distance` extent,
  end before the hole's depth. A nut pocket's hole has no `thread` (the
  nut has it), `taper`, `print_shape` or `press_fit`; a `clearance` names
  the screw size as for a counterbore. Faces besides the round hole's:
  `hole<i>.pocket<k>` (the flats, k from 0 counterclockwise about the
  hole's direction; a slot takes the second and the third away and
  carries the first and the fourth on as its sides), `hole<i>.pocket_floor`,
  `hole<i>.pocket_roof` (a pocket below the start: its top and its slot's)
  and `hole<i>.slot_end`; the wall of a hole through a pocket below the
  start is in two pieces. The hole's callout gives the bore. Tests:
  `nut_pocket_insert_tests` (core/model-tests/features-holes),
  `features::hole::tests::nut_pockets_and_insert_holes_keep_their_values`,
  `test_nut_pockets` (geometry/tests/test_hole.cpp).
- `taper` (optional): the wall's angle to the axis, positive narrowing the
  hole from its diameter at the start as it goes deeper (a counterbore's
  floor and a countersink's or counterdrill's cone meet the leaning wall;
  the drill point starts from the wall's end). Not with a `thread`.
- `tip_angle`: the drill point's full angle, 118° when left out; `flat:
  true` for a flat bottom.
- `extent`: `{"type": "distance", "depth": d}` (to the shoulder, from the
  start; the point is extra), `{"type": "through_all"}` (past every
  participant, flat), `{"type": "to_next"}` (through the first wall, flat:
  [Holes to the next space](#holes-to-the-next-space)) or `{"type": "to_object", "object": <object>,
  "offset": o}` (the cylinder ends where each axis first meets the
  object, the point beyond; a `point` or `line` object is the plane
  through it at right angles to the axis).
  - With `"follow": true` the hole ends on the object, a plane or a planar
    face continued past its edges, instead of flat where its axis meets
    it: it runs past the object and is cut off by it, its end face
    (`hole<i>.tip`) lying on the object even where the object is not
    square to the hole (a drafted wall), so no wedge is left under it.
    There is no drill point. Only round, straight holes (simple,
    counterbore, countersink, counterdrill) end so: "a hole that ends on
    its object is round and straight: no press fit, taper, print shape,
    nut pocket or print bridging", and "a hole ends on its target only
    where the target is a plane or a planar face". The `.ipt` import
    gives a flat hole up to a planar face so (`core/import/docs/ipt.md`).

    ```json
    {"type": "hole", "…": "…", "flat": true,
     "extent": {"type": "to_object", "object": {"type": "face", "body": "F2.b0",
                "face": "F7:side(…)"}, "follow": true}}
    ```

    Tests: `geometry.suite.hole` (`test_follow_target`: a hole down to a
    plane tilted 10 degrees, its end on the plane), the import's
    `a_flat_hole_up_to_a_face_ends_on_it`.
- `thread` (a tapped hole): `standard` (`iso_metric` default, `unified`,
  `whitworth`, `npt`, `tyre_valve`, `forming_screw`, `trapezoidal`,
  `iso_taper`, `iso_parallel`, `custom`), `designation`, `class`, `right_handed` (default
  true), `modeled` (ISO metric, Unified, tyre valve, forming screw,
  trapezoidal, custom and NPT only), and `length`, `offset` from where the
  hole's wall starts: the hole's start, or the bottom of its counterbore,
  countersink or counterdrill (the whole wall when left out; the drill
  keeps its `extent`; [Thread depth and fade](#thread-depth-and-fade)), a
  modelled thread's `fade` and an `undercut` ([Thread undercuts from
  public tables](#thread-undercuts-from-public-tables)), and for a
  modelled thread `radial_clearance` and `flank_clearance`; a custom
  thread's `custom` size and a modelled thread's `starts` ([Custom and
  multi-start threads](#custom-and-multi-start-threads-modelled-trapezoidal-threads));
  as for the [thread](#thread) feature.
  - A modelled thread's `ends` as the thread feature's: `run_out` runs the
    grooves out into a countersink's or counterdrill's cone that opens
    away from the thread, `flat` stops them flat with a lip at the cone's
    root. An `add_feature` or `edit_feature` without it gives `run_out`,
    and the design file stores it with every modelled thread; a hole's
    modelled thread stored without `ends` in a design file is read as
    `flat`, so that the hole keeps its shape and the names at its thread's
    ends (saving writes `flat`). Ignored on a cosmetic thread.
  - The bore is the size's basic minor diameter (a custom thread's basis's,
    D − 5H/4 on the ISO metric basis; a trapezoidal thread's D1 = d − P);
    `diameter` is then ignored.
  - A taper pipe thread (`npt`, `iso_taper` `Rc …`) with `"taper": true`
    keeps `diameter`, the tap drill (the `thread_sizes` query's
    `tap_drill`, the Hole panel's default), and tapers the bore from the
    hole's start: 1:16 on the diameter from its minor diameter at the
    opening, down to where it meets the drilled bore, cosmetic or modelled
    (see [thread](#thread)); `diameter` must then be greater than zero.
    Without `taper` its bore is the size's minor diameter, nothing tapers,
    and NPT cannot be modelled.
  - Patterns and mirrors of a tapering hole (or of one with a modelled
    thread) copy the hole feature, not only its tool.
- `clearance` (optional): a clearance hole's screw size and fit,
  `{"size": "M6", "fit": "normal"}` (`fine`, `normal`, `coarse`; `normal`
  when left out), a size of the [hole_sizes](#clearance-holes-by-screw-size)
  query, metric or inch (`{"size": "1/4", "fit": "normal"}`; [Inch
  sizes](#inch-sizes)); not with a `thread`. It only names where the
  hole's values came from: the hole is cut at its own `diameter` and
  `kind`, plain values as any hole's, so its saved values never change
  with the table. A hole keeps the size as written (`1/4-20`).
- `insert` (optional): a heat-set insert's hole for printed parts,
  `{"size": "M3"}` or with its fit `{"size": "3/8", "fit": "coarse"}`, a
  size of the [hole_sizes](#clearance-holes-by-screw-size)
  query's insert series, metric or inch (`1/4`, `3/8`), whose `insert`
  gives the hole's `diameter` and depth (M3: 4.0, 6.7 deep). `fit`:
  `fine`, `normal` or `coarse` (`close` and `loose` read as `fine` and
  `coarse`), the Fit whose hole the `diameter` came from; `normal` when
  left out, and not written then. As `clearance`, it only names where the
  values came from: the hole is cut at its own `diameter` and `extent`. A
  simple hole with no `thread`, `clearance` or `press_fit` ([Heat-set
  insert holes](#heat-set-insert-holes-and-hole-presets)).
- `rivet_nut` (optional): a blind rivet nut's mounting hole,
  `{"size": "M5"}`, a size of the `hole_sizes` query's rivet nuts (M4 to
  M10), whose `rivet_nut.hole` gives the hole's `diameter` (M5: 7). As
  `insert`, it only names where the value came from ([Rivet nut
  holes](#rivet-nut-holes)).
- `press_fit` (optional): a press-fit hole for printed parts,
  `{"shape": "hex", "interference": "press_fit_interference"}`.
  `diameter` is then the nominal diameter of the pin or bearing that goes
  in, and the hole's section runs along the whole hole, which has a flat
  bottom (`tip_angle` and `flat` are not used):
  - `shape`: `hex` or `square` (a regular hexagon or square whose flats
    touch a circle of `diameter − interference`: flats that grip a pin),
    or `crush_ribs` (a round bore with small triangular ribs evenly
    spaced round it, their tips on a circle of `diameter − interference`,
    each rib's base on the bore twice its height wide; the pin or bearing
    crushes them as it goes in, for parts assembled once);
  - `interference`: on the diameter, usually the [printed fit
    parameter](printing.md#printed-fit-parameters) `press_fit_interference` (0.1 mm,
    created when a field names it); a negative one leaves a clearance;
  - `ribs` (crush ribs only, 3 to 64, 3 when left out) and `rib_height`
    (crush ribs only, 0.3 mm when left out): how far each rib stands out
    of the bore, more than half the interference so that the pin touches
    only the ribs; the bore is `diameter − interference + 2 rib_height`;
  - `angle` (optional): the section turned about the hole's axis, from
    where the first flat's normal or the first rib lies along the x axis
    projected onto the start plane (the y axis for a hole along x),
    counterclockwise about the hole's direction.

  A press-fit hole is a simple hole: no `kind` other than `simple`, no
  `taper`, `thread` or `clearance`. Its faces are `hole<i>.flat<k>` (a
  hex's or square's flats, k from 0 counterclockwise), or per rib k
  `hole<i>.rib<k>.side0` and `hole<i>.rib<k>.side1` (its flanks before and
  after its tip) and `hole<i>.wall<k>` (the bore after it), with
  `hole<i>.tip` (the flat bottom) and `hole<i>.top`. It is not round, so it
  has no hole callout. Tests: `features::hole::tests`,
  `press_fit_hole_tests` (core/model-tests/features-holes),
  `test_press_fits` (geometry/tests/test_hole.cpp),
  `tools/cli/tests/press_fit_holes.json`.
- `diameter_tolerance` (optional): the diameter's tolerance, one of an
  annotation's ([Annotations](drawing-annotations.md#annotations)), in mm:
  `{"type": "fit", "code": "H7"}`. The hole is cut at its `diameter`; the
  model's and the drawings' hole callouts write it after the drill's
  diameter ([Hole
  callouts](drawing-annotations.md#hole-callouts-and-the-reference-look)).
  Not with a `thread` or a `press_fit`, nor on a nut pocket for a bore
  that is there already (`existing`): their callouts write no drill's
  diameter of the hole's own.
- `print_shape` (optional): how a hole printed lying is shaped, for FDM
  printing: `round` (the default), `teardrop` or `flat_roof`. A round hole
  whose axis lies parallel to the print bed prints with an unsupported
  roof that sags, out-of-round and undersized. Over the hole's
  cylindrical part (and a counterbore's or counterdrill's wider one) its
  upper arc then gives way to two sides at 45° to the bed's normal,
  tangent to the circle: a `teardrop` meets them at a point the radius ×
  √2 above the axis; a `flat_roof` cuts them short with a flat roof that
  bridges, `roof_sag` above the circle so that the bridge sags onto it (a
  roof above the point leaves the point). The lower arc keeps the
  diameter.
  - The bed is the participant bodies' [print bed
    faces](printing.md#print-bed-faces) (`set_print_bed_face`): the first participant
    that has one, as it is found before the hole, its outward normal
    down; the design's −Z is down when none has one (as the 3D print
    export and Print Analysis take it). Each hole whose axis lies
    parallel to the bed gets its roof pointing away from it; a hole whose
    axis does not stays round (all of them round: an information on the
    feature). A bed face the participants have that is not found before
    the hole leaves the holes round, with a warning. Setting or clearing
    a print bed face evaluates print-shaped holes again.
  - `roof_sag` (`flat_roof` only, greater than zero, 0.4 mm when left
    out): usually the [printed fit parameter](printing.md#printed-fit-parameters)
    `hole_roof_sag` (0.4 mm, created when a field names it).
  - Only the solid is shaped: the hole keeps its `diameter`, its callout
    and the drawing's size (`hole_callouts`). Not with a `press_fit`, a
    `taper`, or a modelled or tapering thread (a cosmetic thread is fine:
    its bore takes the roof).
  - Faces besides the round hole's: `hole<i>.roof0` and `hole<i>.roof1`
    (the sides, counterclockwise about the hole's direction after the
    wall), `hole<i>.roof` (the flat roof), `hole<i>.roof_end` (the roof's
    end where the cylindrical part ends; on a flat bottom the bottom, also
    `hole<i>.tip`), and a counterbore's `hole<i>.cbore_roof0`,
    `cbore_roof1`, `cbore_roof` and `cbore_roof_end`.
  - Tests: `print_shape_hole_tests` (core/model-tests/features-holes),
    `test_print_shapes` (geometry/tests/test_hole.cpp).
- `print_bridging` (optional): how a counterbore, or a nut pocket at the
  hole's start without a slot, that opens toward the print bed is bridged
  for printing: `none` (the default), `sacrificial` or `stepped`. A hole
  going up from the bed leaves the bore's ring over the recess's floor in
  the air, so the layers above the floor bridge it, each as thick as the
  design's layer height: its own Print Process `layer_height`, else that
  of the process profile it uses, else 0.2 mm (the standard printer's).
  - `sacrificial`: one layer closes the bore over the floor, a membrane
    drilled out after printing; the bore starts again a layer above the
    floor.
  - `stepped`: the first layer above the floor leaves open only a strip as
    wide as the hole across the recess, so that bridges span the recess
    on both sides of it; the second leaves open only the square of the
    hole's diameter on the strip, bridged across it; the round hole goes
    on above. The strip runs along the x axis projected onto the start
    plane (the y axis for a hole along x), along a nut pocket's first
    flat's normal.
  - It applies to the holes whose axis points straight away from the
    print bed, as `print_shape` finds the bed: the participants' [print
    bed face](printing.md#print-bed-faces), else the design's −Z down. A hole whose
    recess opens away from the bed is cut as it is (an information on the
    feature when none is bridged); a bed face that is not found before the
    hole leaves them all unbridged, with a warning. Setting or clearing a
    print bed face, or a change of the design's layer height, evaluates
    bridged holes again.
  - Not with another `kind`, a nut pocket's `offset` or `slot`, a `taper`,
    a `print_shape` or a modelled or tapering thread (a cosmetic one is
    fine). The bridge layers must end before the hole's depth.
  - Faces besides the hole's: `hole<i>.bridge0` (the first layer's top: a
    sacrificial membrane's, where the bore starts again; the stepped
    bridges' tops, two pieces beside the square: `bridge0#0` and
    `bridge0#1`), `hole<i>.bridge0.side0` and `.side1` (the strip's
    sides), `hole<i>.bridge0.end` (where the strip ends against the
    recess's wall), `hole<i>.bridge1` (the square's top: four corners
    round the bore, `bridge1#0` to `#3`) and `hole<i>.bridge1.side0` to
    `.side3` (the square's sides, counterclockwise about the hole's
    direction from the strip's first side).
  - Tests: `print_bridging_tests` (core/model-tests/features-holes),
    `test_print_bridging` (geometry/tests/test_hole.cpp).
- `participants`: the bodies to cut, all when left out.
- `sheet_walls` (a hole cutting sheet metal): `square` or `cutter`, as an
  Extrude cut's; see "Sheet Walls of Hole and Revolve cuts" in
  [sheet-metal.md](sheet-metal.md).
- `cut_scope`: an assembly cut's scope, as an Extrude cut's; a hole with a
  scope cuts no modelled or taper thread; see "Assembly cuts" in
  [assemblies.md](assemblies.md).

A simple hole (no taper, no thread) into one sheet-metal body, every axis
starting on the front or back surface of one planar panel, normal to it
and into the material, through all or at least as deep as the sheet,
cuts the sheet's material domain as `sheet_cut` does: the body stays a
valid sheet for later sheet features, and the walls are named as a cut's
(`<sheet>:sheet_side…(<hole>:sheet_curve(<i>))`). The hole's tool is the
same, so patterns and mirrors of it repeat it. A hole deeper than the
sheet goes on through the panels parallel to that one whose whole
thickness its axes pass within its depth (holes drilled from one side
wall through the opposite one), their walls' curves numbered after the
first panel's. A hole the domains cannot take (one reaching a bend, a
panel at a slant or a panel it ends inside: a deeper hole whose domain
cuts remove less than its tool takes) is an ordinary cut.

Faces: `hole<i>.wall`, `hole<i>.tip` (point or flat bottom),
`hole<i>.cbore_wall` (a counterbore's or counterdrill's),
`hole<i>.cbore_floor`, `hole<i>.csink`, `hole<i>.cdrill` (a
counterdrill's cone), `hole<i>.top` (at the start, gone after the cut); i
numbers the positions from 0.

#### A hole's placement sketch

Several holes clicked on one face in one Hole are kept as a sketch that
moves them later.

**Holes on every point of a sketch.** A hole's `sketch_points`
placement takes `"all": true`: `{"type": "sketch_points", "sketch":
"F3", "all": true}`, without `points` (`points` listed with `all` are
refused: `a hole on every point of its sketch lists no points of its
own`). Its holes are at every point of the sketch that no curve uses,
neither construction nor projected points, an axis's end or the
sketch's origin point (`features::hole::placement_points`), in the
order of their ids, as the sketch's definition has them at each
evaluation: a point added to the sketch adds a hole, one deleted takes
its hole away, a dimension changed moves its hole. The lines and points
drawn to place the points (projected edges, construction lines and
their ends) add none. A sketch without such points fails the hole: `the
hole's sketch has no points for the holes`. A placement without `all`
is read and saved without it; `points` is written only when it lists
any. A thread's walls and the hole callout count the sketch's points
(`HoleDef::count_with`).

**`add_feature` with `placement_sketch`.** A hole's `add_feature` takes
the places of its holes, each as a hole's [`at`
placement](#the-at-placement) takes one on a face, all on the same
planar face of a body:

```json
{"cmd": "add_feature",
 "def": {"type": "hole", "diameter": 5, "extent": {"type": "through_all"},
         "placement": {"type": "face", "body": "F2.b0", "face": "F2:end(r{…})",
                       "points": [[12, 10, 20], [40, 25, 20]]}},
 "placement_sketch": [
   {"face": {"body": "F2.b0", "face": "F2:end(r{…})"},
    "edge1": {"body": "F2.b0", "edge": "E{…}"}, "offset1": 10,
    "edge2": {"body": "F2.b0", "edge": "E{…}"}, "offset2": 12},
   {"face": {"body": "F2.b0", "face": "F2:end(r{…})"},
    "edge1": {"body": "F2.b0", "edge": "E{…}"}, "offset1": "25 mm",
    "edge2": {"body": "F2.b0", "edge": "E{…}"}, "offset2": 40}]}
```

In one undo step, named as the hole's add, the model adds a sketch on
that face (`plane: {"face", "body"}`, in the command's `component`) with
a point where each place puts its hole (the `place_frame` origin), each
place's lines projected into it once, linked (a body's edge by its
name, a sketch line as it is, an origin or construction axis as a
datum), and each point's two distances as driving `point_line_distance`
dimensions to them (a number's size, an expression as it is); then the
hole with its placement replaced by `{"type": "sketch_points", "sketch":
<the sketch>, "all": true}`. The reply is `add_feature`'s with `sketch`,
the sketch's uid. All or nothing: a place that does not resolve, a
projection or dimension refused, or the hole refused leaves the design
and its undo history as they were. Refused before anything is added: an
empty list (`placement_sketch lists the places of the holes: one at
least`), a place off a face of a body (`the holes of a placement sketch
are placed on a face of a body`), places on two faces (`... are placed
on one face`), another feature than a hole (`a placement sketch is a
hole's: placement_sketch goes with a hole only`), and `uid`, `after`,
`index` or `fit_faces` with it (both are added at the marker). The
preview takes the field too and shows the definition as it is: the
application gives the holes at the clicked points as a `face` placement,
so the preview makes no sketch and Cancel leaves none.

Code: `core/model/src/features/hole.rs` (`HolePlacement::SketchPoints`'s
`all`, `placement_points`, `HoleDef::count_with`),
`core/model-api/src/hole_sketch.rs` (`add_hole_with_sketch`), the
`add_feature` command and preview in `core/model-api/src/lib.rs`. The
application's side: [app/COMMANDS.md](../../../../app/COMMANDS.md) "Several
holes by clicks on one face". Tests:
`core/model-tests/features-holes/src/hole_placement_sketch_4777_tests.rs` (a
hole on every point: lone points only, a point added and removed, a dimension
changed; `placement_sketch`: the sketch with its points, projections and
distances, one undo step, a distance changed, Undo of both).

#### A hole's number of holes

The `feature` query of a hole gives `"holes"`: the number of holes it
makes. A hole on every point of its sketch (`sketch_points` with `all`)
counts the points of that sketch it takes (`placement_points`: its
points no curve uses, without construction, projected and axis points),
so that a point added in Edit Sketch counts at once; listed points count
themselves; a hole at one place counts one. Other features have no
`holes`. The Hole panel's describe line gives it for such a hole
(app/COMMANDS.md).

```json
{"query": "feature", "uid": "F4"}
→ {"uid": "F4", "type": "hole", …, "holes": 4}
```

Code: `Query::Feature` in `core/model-api/src/lib.rs` (`HoleDef::count_with`).
Test: `core/model-tests/features-holes/src/hole_count_4873_tests.rs`.

#### Heat-set insert holes and Hole presets

The insert series of the `hole_sizes` query has the sizes printed parts
ask for, each with three Fit holes, and a hole's `insert` names its fit,
so that the Hole panel can offer Hole Tap Type Heat-Set Insert
(app/COMMANDS.md, "Hole: user presets and heat-set inserts"). The panel's
user presets are the application's (its settings), not the model's: no
command or definition stores them.

- **Sizes** (`core/model-leaves/data/hole_sizes.json`, `heat_set_insert`): M2,
  M2.5, M3, M4, M5, M6, M8 and M10 (`rows`) and the inch 1/4 and 3/8
  (`inch_rows`, in millimetres, by inch screw size), the hole diameters
  and insert lengths the insert maker publishes (the sources are in the
  section's `about` and in [Clearance holes by screw
  size](#clearance-holes-by-screw-size)). M3 is 4 mm, 6.7
  deep; M8 9.6 mm, 13.7 deep; M10 12 mm, 13.7 deep; 1/4 8 mm and 3/8
  11.9 mm, both 13.7 deep.
- **Fits** (`heat_set_insert.fits`): Normal is the published hole, Fine
  (an inch size's Close) 0.1 mm smaller on the diameter and Coarse
  (Loose) 0.1 mm larger, MitCad's own allowances
  (`InsertHole::hole`, `fine`, `coarse`).
- **The query**: a size's `insert` also has `fits` (`fine`, `normal`,
  `coarse`, mm); an inch entry has its `insert` (1/4, 3/8). M12 and the
  other sizes have none.
- **A hole's `insert`**: the size of either standard as `clearance` takes
  it (`1/4-20` is 1/4, `hole_sizes::insert` through `clearance_lookup`).
  A size the series lacks is refused: `no heat-set insert for the screw
  size M12: the sizes are M2, M2.5, M3, M4, M5, M6, M8, M10, 1/4, 3/8`.

Code: `core/model-leaves/src/features/hole_sizes.rs` (`InsertHole`,
`InchSize::insert`, `ClearanceSize::insert`, `insert`, `insert_sizes`),
`core/model/src/features/hole.rs` (`HoleInsert::fit`),
`core/model-api/src/hole_sizes.rs`. Tests:
`features::hole::tests::nut_pockets_and_insert_holes_keep_their_values`,
`an_insert_hole_takes_its_sizes_from_the_series` in
`core/model-tests/features-holes/src/nut_pocket_insert_tests.rs`.

#### Rivet nut holes

Blind rivet nuts for a thread in sheet metal and in tube walls: one table
in the model, read by the Hole, by the component library's generator and
by the size choice for a wall (the library parts and Mount Component's
Rivet nut holes: [linked-designs.md](linked-designs.md), "Rivet nuts:
library parts and the Hole's Rivet Nut" and "Mount Component: Rivet nut
holes").

- **The table** (`core/model-leaves/data/hole_sizes.json`, `rivet_nut`; code
  `core/model-leaves/src/features/hole_sizes/rivet_nut.rs`, re-exported from
  `features::hole_sizes`): open-end rivet nuts with a round body, M4, M5,
  M6, M8 and M10 (`rivet_nut_sizes`), each with its mounting hole
  (`hole`: 6, 7, 9, 11, 13 mm), its body (`body`), its flat and reduced
  head (`RivetNut::head`, `RivetNutHead::Flat`/`Reduced`: diameter and
  height) and its grip ranges (`grips`: the walls it holds, min to max,
  and the body's length under the head; M5 0.5-3 mm with 11.5 and 3-5.5
  mm with 14). No standard tabulates rivet nuts: the values are MitCad's
  own tabulation of what makers' catalogues commonly publish (the
  section's `about`). A size the table lacks is refused: `no rivet nut for
  the screw size M3: the sizes are M4, M5, M6, M8, M10`.
- **The `hole_sizes` query**: a metric size with a rivet nut has
  `rivet_nut` `{"hole", "body", "flat_head": {"diameter", "height"},
  "reduced_head": {…}, "grips": [{"name": "0.5-3", "min", "max",
  "length"}]}`; `standards.rivet_nut` names the table.
- **A hole's `rivet_nut`** `{"size": "M5"}` (the Hole's definition):
  names the rivet nut size its `diameter` came from; the hole is cut at
  its own `diameter` and `extent`. A simple hole with no `thread`,
  `clearance`, `press_fit` or `insert`: `a rivet nut's hole has no thread,
  clearance size, press fit or insert: leave out `rivet_nut` or those`,
  `a rivet nut's hole is a simple hole: no counterbore, countersink,
  counterdrill or nut pocket`. Holes without it write none.
- **The grip for a wall** (`RivetNut::grip_for(wall)`): the shortest grip
  whose range holds the wall, within 0.01 mm
  (`RIVET_NUT_GRIP_TOLERANCE`), so a 40x40x2 tube's 2 mm wall takes M5's
  0.5-3 grip; a wall outside every grip is refused in words: `the wall is
  too thick for a rivet nut M5: it is 8 mm thick, and the rivet nut grips
  walls 0.5 to 5.5 mm thick; choose another size or a drilled or tapped
  hole`. `RivetNut::row(grip, material)` names the library row (`M5 0.5-3
  Steel`, `RivetNutMaterial::Steel`/`Aluminum`),
  `RivetNutHead::component` its component (`rivet-nut-flat`,
  `rivet-nut-reduced`) and `RivetNut::screw_reach(head, grip)` how far a
  screw reaches from the head's top to the nut's open end (M5 flat, 0.5-3:
  12.5 mm), the length a screw needs beyond the component it holds.

Tests: `features::hole_sizes::rivet_nut::tests` (the table, the grip for a
wall and its refusals, the names),
`core/model-tests/features-holes/src/rivet_nut_hole_tests.rs` (the query,
a rivet nut hole and its refusals, the 2 mm tube wall).

#### A hole of a linked design that moved

A joint on the rim of a hole of a linked design (a board widened in its
own design, the hole dimensioned from the side that moved) keeps its
hole. Faces of a linked design are followed when it is read again by
their surfaces; a round face (a cylinder or a cone) that no face of its
surface matches is followed to the face that took its place in the new
body, before it is marked as gone
(`core/model/src/document/linked_faces/moved.rs`):

- of its size: the same kind and radius (a cone's half angle too) on a
  parallel axis, wherever the axis is;
- not another face's: a face that another round face of the same size is
  found on by its surface (a neighbouring hole that stayed) is not taken;
- between the same faces: every face it met that is found in the new body
  (the board's top and bottom) meets it there too, and at least one does;
- the same face moved: where points inside the faces can be measured, its
  points moved with its axis lie on the face, and the face's moved back on
  it (each half of a hole cut in two halves finds its own half); of
  several, the one on which more than twice as many points agree as on any
  other.

Only one such face is taken, renamed as a face found by its surface is.
This comes after the faces found by their names in the source design, so
it serves a link without those names. With none (the hole deleted, its
size changed) or several (two holes of the same size both moved, where
no names tell), the face is gone and marked, so a reference never jumps
to a neighbouring hole. A hole of a board in the design itself keeps its
names through the same edit (its faces are named by the features that
make them).

Tests: `core.model` (`linked_faces/moved.rs`: which faces are of the same
size, which candidate is chosen and when none is),
`cli.joint_hole_widened_board` (a board of the design widened by its
parameter: Rigid Joints on a fixed hole's rim and on the rim of a hole
dimensioned from the moving side keep their rims and recompute from the
holes' centres; the hole suppressed fails its joint),
`cli.link_hole_widened_board` (the same board linked, widened in its own
design and taken by Update Link: the joints on the hole that stayed, on
the hole that moved and on one of two holes of the same size that both
moved, told apart by their names, hold at the holes' centres; the joint on
a hole taken away is marked and does not hold).

#### A hole's rim chamfer repeated on a copy across a rib

A hole cut through a plate and the chamfer of its rim on the plate's
underside, repeated by a Circular Pattern of features (Adjust), where a
copy lands where a rib under the plate runs across the hole: there the
rib's foot is the hole's ceiling between the rib's two walls, and the
copy's rim on the underside is two short arcs, one beyond each wall, each
ending at both its ends against its wall. The rib also cuts the underside
into pieces: the original's edge names the piece it lies on
(`E{F144:end(…)#0#0|F158:side(c47)}`), and the copy's two arcs lie on two
pieces of it (`#0#0` and `#0#2`). Both arcs are bevelled, each bevel
ending on the planes of the rib's walls, which grow down over the bevels'
ends.

- **The copy's edges** ([Fillets and chamfers among the features](solid-features.md#fillets-and-chamfers-among-the-features)):
  where a face of the edge is one the pattern keeps (no copied feature
  made it) and is a piece of a split face, the copy is also looked for on
  the other pieces of that face: the copy's edges between the copied face
  and any piece of the kept face that run along the original moved by the
  element's transform (the same test as for a rim's piece: within
  0.01 mm, running the same way). Where the copy's name finds an edge,
  the arcs found on other pieces join it; where it finds none, they stand
  for it.
- **Ending on the walls**: the geometry kernel's chamfer of the two arcs
  finds no face to end the bevels on (the walls stand on the other side of
  the underside, the bevels cut into the plate). The fillet's and
  chamfer's route that ends a dressup on the plane of a wall at a chain's
  end (the material past the wall near the end taken off, the dressup
  built, the material put back) keeps a planar wall end where its region,
  cut back to the side past each wall facing it on which other chain ends
  lie, touches the chamfered edges only at chain ends on its own wall or
  on those facing walls: the band between the rib's walls. Taken off, it
  leaves each arc ending on a wall's plane at both ends; the bevels end
  there, and the walls grow over their ends when the band is put back.
  The result is checked: one valid closed solid, every face named, the
  material put back within 1e-6 of what was taken off.

Code: `CopyNames::widened` and the search in `repeat_dressup`
(`core/model/src/features/dressup_copies.rs`); `band_wall_ends` and its
call in `end_planes` (`geometry/src/dressup.cpp`). Tests:
`dressup_copies::tests::a_rim_on_a_kept_faces_piece_is_found_on_its_other_pieces`
(the widened name, the arcs on both pieces found along a whole rim turned
there, an arc of another hole not, both going into the copy's
definition) and `geometry.chamfer_hole_rim_across_rib` (a plate 3 thick, a
rib across a hole of radius 1.75, both arcs bevelled with 2.5: one valid
solid, every face named, the volume that of the body less the bevel's
frustum beyond the walls, built apart with booleans, within 1e-6).

#### A cross hole's cut lines and round face on drawings

A cross hole's round face whose ends are no circles, its cut lines in a
section along its axis, and a dimension on them: [Picks on drawing
views](drawing-annotations.md#picks-on-drawing-views) and [Dimensions
chosen by their
picks](drawing-annotations.md#dimensions-chosen-by-their-picks).

Tests: `core/model-tests/drawing-views/src/cross_hole_tests.rs` (the mock
kernel): a cross hole of diameter 9 meeting a round outside and a bore,
no circle bounding it: in a section along its axis each cut line is its
own pick, and Auto on one, on both or on a click there, and a Diameter on
one picked or clicked, make a diameter of 9 on the face picked whole; the
same in a detail view of the section at twice its scale; in the front
view it is seen from the side (its axis from x 0 to 16), a Diameter, Auto
and a Center Mark take it, and the view draws its automatic centreline.

### thread

```json
{"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
 "thread": {"designation": "M10x1.5", "class": "6g"},
 "modeled": false, "length": 12, "offset": 2, "location": "high_end"}
```

- `faces`: cylindrical faces, all internal (hole walls) or all external.
- `thread`: `standard` (`iso_metric` default, `unified`, `whitworth`,
  `npt`, `tyre_valve`, `forming_screw`, `trapezoidal`, `iso_taper`,
  `iso_parallel`, `custom`: a size of one's own, see [Custom and multi-start
  threads](#custom-and-multi-start-threads-modelled-trapezoidal-threads)),
  `designation` (`M10x1.5`, `M10` for the coarse pitch, `1/4-20 UNC`;
  Whitworth `1/4-20 BSW`, `1/4-26 BSF`, the parallel pipe threads
  `G 1/4`; NPT `1/4-18 NPT` (also `1/2 - 14 NPT`); the taper pipe threads
  of ISO 7-1 `R 1/2` on a shaft and `Rc 1/2` in a hole (the other side's
  fails: "Rc 1/2 is an internal thread; use R 1/2 for a shaft"); ISO 7-1's
  parallel internal pipe threads (`iso_parallel`) `Rp 1/2`, in a hole only
  ([Parallel internal pipe threads Rp](#parallel-internal-pipe-threads-rp));
  the tyre
  valve threads of ISO 4570 `5V1`, `8V1`, … on the 60-degree profile; the
  forming screw threads of ISO 1478 `ST3.5x1.3`, the `ST` may be left
  out; the trapezoidal threads of ISO 2904 `Tr8x1.5`, a multi-start one by
  its lead and pitch `Tr10x4(P2)`), `class` (`6g` external, `6H`
  internal; trapezoidal `7e`, `8e`, `8c`, `9c` external, `7H`, `8H`, `9H`
  internal; Whitworth `Close`, `Medium`, `Free`, `A`, `B` external,
  `Medium`, `Normal`, `A` internal (a pipe thread's `A` is on the internal
  threads of the stored designs); NPT, ISO 7-1 and tyre valve `Standard`;
  checked against the face: a class of the other side fails with the
  class to use, "class 6g is for external threads; use 6H for a hole"),
  `right_handed`. Sizes: `core/model-leaves/data/threads.json` (the
  `thread_sizes` query), and sizes of one's own in thread libraries
  ([Thread libraries of one's own](#thread-libraries-of-ones-own)). An ISO
  metric size lists ISO 261's pitches, the coarse (or first) one first,
  and after them the fine pitches of lens mounts and filter threads on
  ISO 261's own diameters: `M42x1`, `M42x0.75`, `M48x0.75`, `M50x0.75`,
  `M52x0.75`, `M55x0.75` and `M36x1`, on the same basic profile (DIN 13-4
  and DIN 13-5 list these pitches over those diameters), and the finer
  pitches of ISO 261's clause 5.4 (`M10x0.5`, `M50x1`, `M160x2`:
  [Finer ISO metric pitches](#finer-metric-pitches-of-iso-261)),
  a size's pitches from the coarsest to the finest, but the 8 mm of
  `M125x8` to `M300x8` last ([Third choice and lock nut
  threads](#third-choice-and-lock-nut-threads)); a pitch
  the table does not list is a `custom` thread. An NPT size is listed at its pipe's
  outside diameter (`1/16-27 NPT` to `12-8 NPT`, then ASME B1.20.1's sizes
  14 OD to 24 OD: `14-8 NPT`, `16-8 NPT`, `18-8 NPT`, `20-8 NPT` and
  `24-8 NPT`), an ISO 7-1 size at its gauge diameter. A `thread`
  without a `standard` is ISO metric. The G sizes are ISO 228-1's, with
  G 1 3/8, G 3 1/4 and G 3 3/4 of the older British Standard Pipe series
  and G 2 3/8, which no standard defines: its values come from a pipe
  fitting supplier's chart beside ISO 228-1 (11 threads per inch, the
  internal thread's largest minor diameter 67.080 mm), derived by the
  standard's profile and its 0.640 mm minor tolerance: minor diameter
  66.440 mm, major 69.397 mm, pitch diameter 67.918 mm.
- `modeled`: build the 60° profile on the faces (ISO metric, Unified,
  tyre valve, forming screw, custom, and NPT with `taper`), the
  trapezoidal 30° one (trapezoidal), or the 55° one of the Whitworth
  threads (BSW, BSF, G) and of ISO 7-1 (Rp; R and Rc with `taper`): flanks at
  27.5° to the radius, half a pitch wide at the pitch diameter, flat
  crests and roots P/6 wide on the size's major and minor diameters (the
  standard's truncation), so that the thread fits standard mating parts;
  with `rounded` (below) the standard's rounded crests and roots instead.
  A taper pipe thread (NPT, ISO 7-1's R and Rc) is modelled only with `taper`: a
  straight one fails ("an ISO 7-1 thread cannot be modeled straight:
  …"). Otherwise cosmetic: no geometry, listed by the `threads` query (a
  cosmetic thread's end chamfers, below, its undercut and a tapering taper
  pipe thread's cone are cut into the geometry). The 60° profile is ISO
  68-1's: flanks at 30° to the radius, half a pitch wide at the pitch
  diameter, flat crests and roots on the major and minor diameters. Along
  the threaded part the material becomes the thread: removed beyond the
  profile, and added up to the crest where the face lies inside it (a
  shaft thinner than the major diameter, a bore wider than the minor one;
  a face within micrometres of the crest is taken as the crest: [A face
  at its crest](#a-face-at-its-crest)). The part ends in planes across
  the axis, and runs out through ends of the face with no material beyond
  them (a shaft's free end, a hole's mouth). A straight one's grooves also
  run out by a pitch through an end of the face beyond which material
  lies only on the material's side of the crest: a cone or a countersink
  that opens away from a hole's thread, a shaft's end chamfer or a neck
  narrowing away from its thread. They cut into that face as far as they
  reach it and fade out of it, with no flat, unthreaded lip at the face's
  end. Material past the end on the crest's other side (a hole's floor, a
  hole or shaft going on, a shoulder) stops them flat at the end, as does
  `ends` `flat`. A run-out through a free end or into such a cone ends
  short of material it would meet within that pitch past a clear stretch,
  such as a blind hole's floor or a shaft's shoulder behind a relief
  groove narrower than a pitch, with either `ends` ([Run-outs short of the
  material past an end](#run-outs-short-of-the-material-past-an-end)). A
  partial thread's ends inside the face run out along a chamfer's cone
  where `chamfer` asks for them (below).
- `diameters` (modelled, or a tapering taper pipe thread): `{"major": D,
  "minor": D1, "pitch": D2}`, the profile's diameters, e.g. a tolerance
  class's (the middles of its tolerances, as `.f3d` designs store them:
  M10x1.5 6g is 9.85, 8.141, 8.928); the size's basic diameters (D, D1 =
  D − 5H/4, D2 = D − 3H/4) when left out, a trapezoidal thread's with its
  crest clearance (below). A taper pipe thread's are those where it
  starts (below). A custom thread's need no core of the calculated
  profile ([its own profile
  diameters](#a-custom-threads-own-profile-diameters)).
- `rounded` (`true`; a modelled straight Whitworth thread, BSW, BSF or
  G, or a custom thread on the Whitworth basis, of one start without
  extra clearance): its crests and roots rounded as the standard's
  profile has them, r = 0.137329 P. Each crest is one arc tangent to both
  flanks whose top touches the crest diameter (an external thread's major
  one, an internal thread's minor one); each root is two arcs tangent to
  the flanks that touch the root diameter, with a flat between them where
  the diameters leave room (a class's diameters shallower than the basic
  profile; the basic profile's arcs meet). The flanks, at 27.5° to the
  radius, follow from the arcs: the pitch diameter is not used. Without
  it the crests and roots are flat (above). Refused on a cosmetic thread
  ("only a modeled thread has rounded crests and roots"), another
  standard, extra clearance and several starts; a shell's wall does not
  follow it. The `.f3d` import sets it on the modelled Whitworth threads
  of a design, whose bodies keep them so. The Thread panel's Rounded
  Crests and Roots check sets it and keeps it on edit (app/COMMANDS.md).
- `whole_faces` (`true`; modelled only): each flank, root and crest one
  face over all the turns instead of a face a turn ([A modelled thread's
  faces whole](#a-modelled-threads-faces-whole)).
- `taper` (`true`; taper pipe threads `npt` and `iso_taper` only): the
  thread is tapered 1:16 on the diameter. Without it a taper pipe thread
  is straight: cosmetic only, its size's diameters, no cone, its end
  chamfers cut. The Thread panel sets it for new NPT and ISO 7-1 threads
  (*Tapered*). A tapering thread's diameters shrink by 1/16 of the length
  into an internal thread from where it starts and grow along an external
  one. It starts at the face's free end (nothing of the body beyond it: a
  hole's mouth, a shaft's end) where only one end is free, else at the
  end `location` names (`high_end` by default; a part measured from it
  starts there). Its diameters there are the size's unless given: NPT
  (ASME B1.20.1) the pitch diameter E1 = E0 + L1/16 at an internal
  thread's opening (the hand-tight plane) and E0 = D − (0.05 D + 1.1) P
  at an external thread's end, the major and minor diameters h = 0.8 P
  above and below it; ISO 7-1 the gauge diameter (the major diameter) at
  an `Rc` thread's opening and the gauge length before it at an `R`
  thread's end, h = 0.640327 P. Even cosmetic it changes the geometry:
  it cuts the cone of its minor diameter out of a bore (the tapered bore
  of a tapped pipe hole) or what lies outside the cone of its major
  diameter off a shaft, over its part, where the cone lies off the face;
  the cone's faces are named `<feature>:thread_taper(<face>)`. A modelled
  NPT thread sweeps its profile, flanks square to the axis, along the
  tapered helix (no teeth are added where the face lies inside the crest:
  they stay short, as a tap leaves them). It has no end chamfers:
  `chamfer` is left out with a warning (not refused). The `threads` query
  gives its `taper` (0.0625), `start_major_diameter` and
  `start_minor_diameter` (where it starts: the size's
  `ThreadData::taper_start`, or its given `diameters`), `gauge_length`
  (how far from where it starts its gauge plane lies: 0 for an internal
  thread, whose gauge plane is at its opening; ISO 7-1's gauge length or
  NPT's L1 along an external one, from its small end) and
  `gauge_major_diameter` (its major diameter there: ISO 7-1's gauge
  diameter, NPT's at the hand-tight plane; `gauge_plane` in
  `core/model/src/document/threads.rs`). Where a later feature closed or cut
  off the end it starts at, they are those of the start that is left
  (`core/model/src/document/threads/cone_left.rs`).
- `angle` (modelled only): the thread turned about its axis (right-hand
  rule), 0 when left out. At angle 0, with the axis pointing up (+Z; axes
  across Z towards +Y, the X axis towards +X), from the face's end at the
  low end of that axis and at the reference direction (the X axis
  projected across the axis; Y for axes within about 25° of X), an
  external thread's groove spans the first half pitch at the pitch
  diameter, an internal thread's tooth the same half pitch (a bolt and a
  nut threaded from the same plane mate).
- `length` and `offset`: part of each face, from the end its cylinder's
  axis points to (`location`: `high_end`, default) or from the other
  (`low_end`); the whole face when left out. A thread over the whole face
  takes a `location` too: the start and the end of `chamfer` and
  `undercut` are measured from it. Tests:
  `core/model-tests/features-holes/src/thread_location_6672_tests.rs` (the
  mock kernel), `tools/cli/tests/thread_location_6672.json`.
- `radial_clearance` and `flank_clearance` (modelled only, lengths of 0 or
  more, 0 when left out): extra clearance for a looser fit, e.g. for 3D
  printing, on top of the profile's diameters (the size, class, pitch,
  hand and extent stay). `radial_clearance` moves the whole profile
  (crests, roots, flanks and the pitch diameter) along the radius away
  from the material, per side: an internal thread's diameters grow by
  twice it, an external thread's shrink (0.2 changes each diameter by
  0.4). Then `flank_clearance` moves each flank that far perpendicular to
  itself into the tooth (not along the axis, not a scale factor): an
  external thread's teeth get thinner, an internal thread's grooves
  wider; the flank angle, the pitch and the crest and root radii stay, so
  each flank moves `flank_clearance / cos 30°` along the axis and the
  crests narrow by twice that. Clearance on both mating parts adds up.
  A negative or non-finite value is refused; a flank clearance that
  leaves the crest narrower than P/50, or a radial clearance that leaves
  an external thread no core, fails the feature. The largest flank
  clearance a thread takes is (crest - P/50) cos 30° / 2, the crest
  without clearance being P/4 inside and P/8 outside for the basic
  profile: 0.0996 mm on an internal M6x1, 0.0455 mm on an external one.
  The failure names it, rounded down ("this thread takes a flank
  clearance of at most 0.0995 mm").
  - The printed-fit parameter `thread_flank_clearance` itself as the
    `flank_clearance` (the panels' default, [Printed fit
    parameters](printing.md#printed-fit-parameters)) is a printer's fit shared by
    threads of every size: on a pitch too fine for it, the thread uses the
    largest flank clearance it takes instead (a micrometre below the
    limit), so a new M6x1 in a 5 mm bore is made with the default 0.1 mm.
    The parameter keeps its value; a value that fits is used as it is. A
    number or any other expression is used as given and fails as above
    when it is too large.
- `chamfer`: `"start"`, `"end"` or `"both"`, none when left out: a cone
  cut at those ends of each face, before the profile, so that the first
  turn starts on the cone and leaves no knife edge. The start is the end
  `location` names (`high_end` by default, also for a thread over the
  whole face), the end the other one. Only free ends get one: ends the
  thread reaches with nothing of the body beyond them (a shaft's free
  end, a hole's mouth; not the shoulder under a bolt's head, nor a cone or
  countersink the grooves run out into: it is the chamfer already). An
  external thread's cone widens from `chamfer_diameter` at the end into
  the material at `chamfer_angle` to the axis, cutting off what lies
  outside it; an internal thread's (a countersink) narrows from
  `chamfer_diameter`, cutting off what lies inside it. A cosmetic thread
  gets the same cones (its only geometry), and the `threads` query starts
  its rings where a cone meets the cylinder.
  - At a modelled straight thread's end inside the face (a partial
    thread's) the chamfer is the thread's run-out: the grooves, and the
    cut of the face to the crest, go on past the end inside a cone at
    `chamfer_angle`, for an internal thread narrowing from the major
    diameter (the root, moved by a radial clearance) at the end to the
    face's diameter, for an external one widening from the minor diameter
    to the face's, so that they fade out of the face with no flat wall;
    `chamfer_diameter` does not apply there. The run-out ends at the
    face's end. Without a chamfer at that end, the end stays flat. A
    cosmetic thread's end inside the face gets nothing.
- `ends` (modelled only): `run_out` (the run-outs above) or `flat`: the
  grooves stop flat at every end that is not free (a cone or countersink
  that opens away from the thread too), and no run-out along a chamfer at
  an end inside the face. An `add_feature` or `edit_feature` of a
  modelled thread without it gives `run_out`, and the design file stores
  it with every modelled thread. A modelled thread stored without `ends`
  in a design file is read as `flat`, so that the design keeps its shape
  and what refers to its threads' ends (a chamfer or fillet on an edge of
  an end, its pieces' names) keeps working; saving writes `flat`, and an
  edit of the thread without `ends` gives it the run-outs. An import sets
  it to what the source program does: the `.f3d` import `flat` (the
  file's threads end at their faces' ends and leave a cone's lip), the
  FreeCAD and `.solidcraft` imports `run_out` (their grooves run on
  through a countersink or cone at a face's end). Ignored on a cosmetic
  thread.
- `chamfer_angle`: the cone's angle to the axis, between 0 and 90°; 45°
  when left out (inside: a 90° countersink).
- `chamfer_diameter`: the cone's diameter at the end. When left out it
  follows the size (a size change changes it; the `thread_chamfer` query
  gives it): an external thread's minor diameter less P/10, an internal
  thread's major diameter plus P/10 (from the size table), and further in
  (out) when a modelled thread's root lies beyond that (a class's minor
  diameter, a radial clearance), so that no groove reaches the end's
  plane. A diameter that leaves the cone outside the thread (an external
  one not smaller than the face and the crest, an internal one not larger
  than the bore and the crest), or chamfers deeper than the thread is
  long, fail the feature. Only with `chamfer`.
- `fade` (optional): a modelled straight thread's fade past ends of its
  part inside the face, `{"length": l, "ends": "end"}`; see [Thread depth
  and fade](#thread-depth-and-fade).
- `undercut` (optional): a groove at an end of the thread; see [Thread
  undercuts from public tables](#thread-undercuts-from-public-tables).
- `custom`, `starts`: a size of one's own and a modelled thread's number
  of starts ([Custom and multi-start
  threads](#custom-and-multi-start-threads-modelled-trapezoidal-threads)).
- `add_feature` of a thread takes `fit_faces` (and `shared`): the thread
  added and its faces fitted to it in one undo step ([Fitting the face to
  the thread](#fitting-the-face-to-the-thread)).

A modelled thread's new faces (flanks, crests and roots) are
`thread(<face>)`, the chamfers' cones `thread_chamfer_low(<face>)` and
`thread_chamfer_high(<face>)` (the low and high end along the axis of
the face's cylinder). The thread's pieces, a crest, two flanks and a root
a turn, and the threaded face's pieces are numbered by their place along
the axis (their centres of mass along it, then from it, then their
areas), the same on every platform; the numbers start at the pieces'
count, `thread(<face>)#57` to `#113` for 57 pieces. A piece also keeps an
older number of its own where that number was the same on every platform
(pieces at the thread's ends); a reference saved to a piece of a whole
turn by such a number finds no face and is reported, to be picked again.
The work is local: only the body's faces near the thread take part, so a
large body does not slow it down. Imported threads have no end chamfers:
the thread properties the imports read (`core/import/SCHEMA.md`,
`ThreadFeature`) include none; a chamfer in those designs is a feature of
its own.

#### A modelled thread's end pieces

The numbers along the thread change with the pieces' count: more or fewer
turns (a length, an offset, a pitch or a profile change) renumber every
piece, the pieces at the thread's ends too. So each piece of a modelled
thread is also named by its place from the nearer end of the face, from 0
at the end: `low_thread(<face>)#k` from the face's low end and
`high_thread(<face>)#k` from its high end (the ends along the face's
cylinder's axis, as the chamfers' cones name them). A piece has one of
them, from the end it lies nearer to, besides its number along the
thread. These names come first, so the piece's edges are named after
them: the edge where the thread meets the plain rest of its face, a
chamfer's cone or the body's end face keeps its name,
`E{F3:side(c51[c57,c61])|F26:high_thread(F3:side(c51[c57,c61]))#0}`,
when turns come or go at the other end. Pieces of whole turns in the
middle may change their end and place.

A reference that names the end's edge by the piece's number along the
thread (`E{F26:thread(F3:side(c51[c57,c61]))#22|F3:side(c51[c57,c61])}#0`)
finds it again after a change of the pieces' count ([Names after a
sketch change](core.md#names-after-a-sketch-change)).

#### Custom and multi-start threads, modelled trapezoidal threads

```json
{"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
 "thread": {"standard": "custom", "right_handed": true},
 "custom": {"major": "12 mm", "pitch": "3 mm"}, "starts": 2, "modeled": true}
```

- A custom thread (`"standard": "custom"`) takes its size from `custom`:
  `major` (the major diameter D) and `pitch` (P), expressions, so it
  follows parameter changes, or a size of a thread library
  (`library_size`, [Thread libraries of one's
  own](#thread-libraries-of-ones-own)). It has no `thread.designation`;
  without `custom.basis` it is the 60-degree profile of ISO 68-1 at that
  size: D1 = D − 5H/4, D2 = D − 3H/4, H = 0.866025 P. The pitch must leave
  a core (P < 0.9238 D; "too coarse" otherwise). It may be based on
  another standard (`custom.basis`), have a designation of its own
  (`custom.designation`) and a class of its basis (`thread.class`;
  [Custom threads with a basis, a designation and a
  class](#custom-threads-with-a-basis-a-designation-and-a-class)).
  Cosmetic or modelled like a size of the table, with the same
  `diameters`, clearances, `angle`, part and end chamfers (their default
  diameter from its minor or major diameter). Without `custom` the
  feature fails ("a custom thread needs its size"), and `custom` on a
  standard size fails. The `threads` query lists it with `standard`
  `custom` and `designation` its own or `<D>x<P>` (`12x3`). A tapped hole
  takes the same `custom` in its `thread` (its bore the basis's D1).
- `starts` (an expression, a whole number from 1 to 64; 1 when left
  out): a modelled thread's number of starts. Its grooves are evenly
  spaced round the axis, a pitch apart along it, each on a helix of lead
  `starts` × P: the first is placed as `angle` says, rising a lead a turn,
  the others are it turned by 360°/`starts`. In every section through the
  axis its profile is a single-start thread's of the same pitch. A
  designation with a lead gives its own starts (`Tr10x4(P2)`: 2, lead 4);
  `starts` may only repeat it ("Tr10x4(P2) has 2 starts …"). Any size
  takes `starts`; the Thread and Hole panels offer it for Custom. The
  `threads` query gives a multi-start thread's `starts` and `lead`.
- A trapezoidal thread is modelled with the profile of ISO 2901: flanks
  at 15° to the radius (a 30° included angle), half a pitch wide at the
  pitch diameter d2 = d − P/2, flat crests and roots, and the standard's
  crest clearance `ac` (0.15 mm for P 1.5, 0.25 mm for P 2 to 5, 0.5 mm
  for P 6 to 12, 1 mm from P 14): an external thread's root d3 = d − 2
  (P/2 + ac), an internal thread's D4 = d + 2 ac, its crest D1 = d − P
  (Tr10x2: 10, 7.5, 9 outside; 10.5, 8, 9 inside). Extra flank clearance
  moves the 15° flanks: `flank_clearance / cos 15°` along the axis, at
  most (crest − P/50) cos 15° / 2 (0.3342 mm on an external Tr10x2, whose
  crest is 0.366 P).
- The kernel gets them as `ThreadSpec::starts` and
  `ThreadSpec::flank_angle` (`geometry/include/mitcad/geometry/thread.hpp`).

#### Custom threads with a basis, a designation and a class

A custom thread of a `thread` feature or a tapped `hole` may name the
standard it is based on and a designation in its `custom` size, and a
class in its `thread`:

```json
{"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
 "thread": {"standard": "custom", "class": "6h", "right_handed": false},
 "custom": {"major": 10, "pitch": 0.5, "designation": "M10x0.5"},
 "modeled": true}
{"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
 "thread": {"standard": "custom"},
 "custom": {"major": 20.32, "pitch": "25.4 mm / 36", "basis": "whitworth",
            "designation": "RMS 0.8 in - 36"},
 "modeled": true, "rounded": true}
```

- `custom.basis`: `iso_metric` (the default, left out of a saved design),
  `unified`, `whitworth` or `trapezoidal`. The thread takes that
  standard's formulas at its own `major` and `pitch` (`ThreadData::new`),
  its flank angle (30, 27.5 or 15 degrees), a trapezoidal basis's crest
  clearance once (`ThreadData::profile`: a custom Tr12x3 is cut as the
  table's Tr12x3) and a Whitworth basis's `rounded` (Rounded Crests and
  Roots, a Thread feature's only, as for a Whitworth size). Any other
  value is refused. The ISO metric basis is the 60-degree profile of ISO
  68-1. The size is never looked up by its designation.
- `custom.designation`: literal text naming the base size, without class,
  hand, lead or starts; outer spaces are taken off by the command, line
  breaks and other control characters are refused, at most 128
  characters, case kept. Nothing is read from it. Left out (empty), the
  thread is named `<major>x<pitch>` (`10x0.5`).
- `thread.class`: none, or one of the basis's classes (`thread_sizes`).
  It is checked as a table size's: a tapped hole refuses an external
  class (`class 6g is for external threads; use 6H for a hole`) and
  changes nothing; a Thread on a shaft with an internal one fails with
  the same words for its side; a class of another standard is refused
  (`unknown Unified thread class 6g`). It is a label: no geometry changes
  with it.
- A tapped hole's bore is the basis's basic minor diameter. A custom
  thread stored without a basis, designation or class is ISO metric,
  without a designation and a class; opening and saving adds none.

Texts: the thread's designation (its own, else `10x0.5`) is the
`threads` query's `designation` and is written in hole callouts
(`M10x0.5 - 6H LH`, `10x0.5 - 6H` without a designation) and in the
drawings' hole tables and thread texts that take it from there. The
`threads` query lists a custom thread's `basis` and `pitch_diameter`
too. CAM writes a custom tapped hole by its values (`10x0.5`) and takes
the basis's diameters.

Queries: `thread_sizes`' `custom` entry lists `bases`, each with `basis`,
`title` (the standard's), `classes_external`, `classes_internal` and
`designation_prefix` (`M`, `Tr`; null where the panels' Use Suggested
Designation offers none: `ThreadBasis::suggested_designation` writes
`<prefix><major>x<pitch>` in millimetres with up to four decimals).
`thread_chamfer` and `thread_undercut` take a custom thread's `basis`
beside its `major` and `pitch` (ISO metric when left out).

Code: `core/model-leaves/src/features/thread_table.rs` (`ThreadBasis`,
`ThreadData::custom_on`, `ThreadData::family`, `check_designation`),
`core/model/src/features/thread.rs` (`CustomSize`, `check_custom`,
`check_custom_class`, `size_of`), `core/model/src/features/hole.rs`,
`core/model/src/document.rs` (the designation's outer spaces),
`core/model/src/document/threads.rs`, `core/model-api/src/threads.rs`,
`core/model-api/src/hole_callouts.rs`.
Tests: `core/model-tests/features-holes/src/custom_thread_basis_tests.rs`,
`core/model-tests/drawing-views/src/hole_callout_tests.rs`
(`a_tapped_custom_hole_gives_its_designation_and_class`), the unit tests
of `thread_table.rs` (`custom_threads_take_the_rules_of_their_basis`).

#### Thread libraries of one's own

Thread sizes of one's own live in **My library** (`user`) and **This
project** (`project`), beside the built-in sizes, which are locked.
Model: `core/model-leaves/src/thread_library.rs`,
`core/model/src/document/thread_library.rs`; API:
`core/model-api/src/thread_library.rs`.

**Files.** A place's sizes are lists, one JSON file per list in its folder
of threads: `threads/` of the user's library folder (`MITCAD_PRINT_LIBRARY_DIR`
or the one the application sets) and `print-library/threads/` of the
project. A list file:

```json
{"format": "mitcad-thread-list", "schema": 1, "name": "Microscope",
 "sizes": [{"id": "rms-08", "version": 1, "basis": "whitworth",
            "designation": "RMS 0.8 in - 36",
            "major": {"in": 0.8}, "pitch": {"tpi": 36}}]}
```

- A size's `id` is unique among all lists of its place and has nothing to
  do with the file's name or the designation (1 to 64 letters, digits,
  `-`, `_`, `.`; new ones are random, `t` and 12 hex digits). `version` is
  1 when made and one more for each change of its content.
- `basis`: `iso_metric`, `unified`, `whitworth` or `trapezoidal` (a custom
  thread's bases). `designation`: required, unique within its list, one
  line of at most 128 characters.
- `major`: exactly one of `mm` or `in`; `pitch`: exactly one of `mm`, `in`
  or `tpi`. Fixed positive numbers (no expressions), straight, one start,
  leaving the basis's profile a core.
- A list loads whole or not at all: a failing list is reported (`problems`:
  its file, the record `size 2 (M12x0.5)` and why) and adds no sizes; the
  others load. A file of a newer `schema` is not loaded and is reported. An
  id used in two lists of a place makes every list that holds it invalid,
  each reported; unrelated lists load. The folders are read on every call
  (the window's Refresh asks again), so a list put there by hand loads by
  these rules.
- **Shadowing:** where My library and This project hold the same id, the
  project's size is offered and the user's is `shadowed` (not choosable).
  The same designation alone never shadows.
- **Conflicts:** the same place, id and version with other normalized
  content (basis, designation, major diameter and pitch in mm; the same
  values in other units are no conflict) than a design's saved copy or than
  what was loaded earlier in the session marks the size `conflict` (why): it
  cannot be chosen or taken as an update until its id or version is
  corrected. Saved features do not change.

**Choosing a size.** A thread's `custom` (a tapped hole's
`thread.custom`) may be `{"library_size": {"library": "project", "id":
"rms-08", "project": "<project folder>"}}`, or by designation
`{"library_size": {"designation": "RMS 0.8 in - 36", "basis":
"whitworth"}}` (`basis` optional): among the choosable library sizes
(built-in sizes are chosen by `standard` and `designation`), it succeeds
only when exactly one is left, else it fails listing each candidate's
basis, place and list. The command then stores a named custom thread
(`thread.standard` `custom`) with the size's major diameter and pitch in
mm, its basis and designation, and its origin:
`"origin": {"library": "project", "id": "rms-08", "version": 1}` (and
`declined`, see below). The feature never reads the library to rebuild.
`add_feature` and `edit_feature` with `library_size` are of the file IO
class.

**Detaching.** A committed edit that changes the basis, the resolved major
diameter or pitch, or the designation takes the origin away (undoable); the
same values in other units, the class, the hand, the starts, the length,
Rounded Crests and Roots and the clearances do not. An edit that does not
name the origin keeps it while those stay.

**Queries.**

- `thread_sizes` with `"library": true` (and `project`) adds `library`:
  `sizes` (each `library`, `place` (its title), `list`, `id`, `version`,
  `basis`, `designation`, `major` and `pitch` as stored, `major_diameter`
  and `pitch_mm` in mm, `minor_diameter`, `pitch_diameter`, `shadowed`,
  `choosable`, `conflict` when conflicting) and `problems` (`library`,
  `file`, `record`, `message`, `text`). Its class is then file IO.
- `thread_library` (`project`): `places` (each `library`, `title`,
  `folder` and `lists`: `name`, `file`, `stamp` and `sizes` as above),
  `problems`, the design's `copies` (`feature`, `name`, `library`, `id`,
  `version`, `declined`, `designation`) and `updates` (`feature`, `name`,
  `library`, `id`, `from_version`, `size`): a newer version at a use's
  origin, not a version declined, not conflicting.
- `thread_library_import` (`library`, `path`, `clashes`, `project`): what
  Import List… would do (as `thread_library.import_list` answers), nothing
  written; without `clashes` it lists the `clashes` instead of refusing.

**Commands** (namespace `thread_library.`, class file IO; each that writes
is one undo step that writes the files back; `project` is the project's
folder; `stamp` is a list's `stamp` as `thread_library` gave it: refused
when the file changed outside MitCad since, so it is never overwritten
silently; files are replaced whole or not at all):

- `new_list` (`library`, `name`), `rename_list` (`library`, `list`, `name`,
  `stamp`; the file stays, no version changes), `delete_list` (`library`,
  `list`, `stamp`; designs keep their copies). A place's list names are
  unique.
- `new_size` (`library`, `list`, `size`: `id` optional, `version` optional,
  `basis`, `designation`, `major`, `pitch`, `stamp`); the list is made when
  the place has none of that name.
- `edit_size` (`library`, `id`, `size` with the fields that change, `id`
  for a new id, `version` given by hand to correct a conflict): a change of
  content raises the version once (past versions seen this session with
  other values); no change writes nothing.
- `delete_size` (`library`, `id`, `stamp`).
- `duplicate_size` (`from`: `{"library", "id"}` or a built-in
  `{"standard", "designation"}`, `library`, `list`): a new id, version 1;
  a built-in size must be straight, single-start and of one of the four
  bases (`M10x1` can, an NPT size and `Tr10x4(P2)` cannot). Unified and
  Whitworth sizes keep inches and threads per inch.
- `copy_size` (`library`, `id`, `to`, `list`): the size with its id,
  version and values into the other place, which must not have the id.
- `save_size` (`feature`, `library`, `list`, `designation`): Save as Size…;
  a custom thread's evaluated major diameter and pitch, basis and
  designation (`designation` when the thread has none; refused without
  one); not class, hand, starts or other options; the feature does not
  change.
- `import_list` (`library`, `path`, `clashes`: `keep_existing`, `replace`
  or `keep_both`): the whole file is checked first (schema, records,
  uniqueness) and against the versions known (the place's, the session's,
  the design's copies'); any failure or a known version conflict imports
  nothing. Sizes whose id and content match the place's are not duplicated
  and keep the higher version. Other clashing ids follow the one choice:
  Keep existing leaves them, Replace gives the place's size the file's
  content under its id with a version above the file's, the place's and
  every saved or session version known (place v2, file v3, design v4:
  v5), Keep both adds the file's size under an unused id. Added sizes go
  into a new list named as the file's (a taken name gets a number, `DIN
  13-3 (2)`); nothing added, no list. The source file is not changed or
  followed. Answers `list`, `added`, `replaced` (`id`, `version`),
  `matched`, `kept`, `clashes`, `files`.
- `export_list` (`library`, `list`, `path`): the list's file as stored.
- `update` (`features`, all offered when left out): takes the newer
  versions, as one undo step; only the size's own fields change (basis,
  designation, major diameter, pitch, the origin's version); every chosen
  use is checked first and if one would fail none changes. `keep`
  (`features`): "Keep these", each origin remembers the version declined
  (`declined`), which is not offered again.

What library sizes leave as they are: the built-in sizes, their
designations and order; undercuts take their row by the pitch and refuse
a pitch without one; end chamfers follow the saved values; the size
suggested for a picked face is a built-in coarse size; tap drills and
bore rules; custom threads without an origin. CAM's Turn Threading does
not offer library sizes.

Tests: `core/model-leaves/src/thread_library_tests.rs` (units, records, newer
schema, invalid lists, ids in two lists, shadowing, session conflicts,
Duplicate's built-in sizes, import plans); `thread_library_tests` of
`core/model-tests/features-holes` (the RMS size chosen without Custom and
rebuilt without the library, a designation only names, choosing by
designation, detaching, updates and Keep these, an update that would fail
for one use, conflicts, the window's operations and versions, a moved list,
import clashes and Replace after a restored library, a list copied by hand,
undercuts and chamfers).

#### Thread depth and fade

**A tapped hole's thread depth.** A [hole](#hole)'s `thread` with
`length` runs that long from where the hole's wall starts (the hole's
start, or the bottom of its counterbore, countersink or counterdrill),
`offset` further down when given; without `length` it runs along the
whole wall. The drill keeps its own `extent`: an M6 countersunk hole
`{"type": "distance", "depth": 15}` with `"thread": {"designation":
"M6x1", "length": 10}` is drilled 15 deep and threaded 10. The `threads`
query lists a cosmetic thread over its part only, a modelled one is cut
over it, and the hole callout gives the thread's depth (`offset` +
`length`) and then the drill's (`M6x1 - 6H ↧ 10`, `Ø4.92 ↧ 15`). A stored
`length` and `offset` (an import's) are read and written as they are.

**A modelled thread's fade.** `fade` (optional) on a [thread](#thread)
feature, or on a hole's `thread`: past the asked ends of the thread's
part, the grooves go on inside a cone from the root at the end (an
internal thread's major diameter, an external thread's minor one) to
the face (or the crest, where that lies further into the material) at
the fade's length further along the axis, so that they taper out to the
face over that span.

- `length` (optional): the fade's length along the axis, greater than
  zero; 2.5 pitches of the size when left out (it follows the size: 2.5
  mm for M6x1). The 2.5 pitches are MitCad's default, not a standard's
  run-out.
- `ends` (optional): `end` (the default), `start` or `both`, measured as
  `chamfer` is: the start is the end `location` names. On a hole's
  thread the start is at the hole's start and the end is the thread's
  deep end.

A fade is only for a modelled straight thread with a `length` (`only a
modeled thread fades out at its end`; `a tapered taper pipe thread does
not fade out`; `a thread over the whole face has no room to fade out:
give it a length`, a hole's `… whole wall …: give it a depth`). Each
asked end must lie inside the face (`the thread reaches the end of the
face where it is to fade out: a fade needs face past the thread`), and
the face must go on at least the fade's length past it (`the thread's
fade runs past the end of the face: shorten the fade or the thread`; a
hole's says `wall`). A fade takes the place of Chamfer Ends' run-out at
its end and is cut with `ends` `flat` too; a free end's chamfer at the
other end stays. Threads and holes without `fade` have none. The kernel's
`ThreadSpec::fade` (`ThreadFadeOut`: the length and, per face, the low
and high ends along the face's cylinder's axis) reaches the OCCT facade
as `fade_length` and `fade_ends`
(`geometry/include/mitcad/geometry/thread.hpp`), which refuses a fade
that would run past the face's end.

Code: `core/model/src/features/thread.rs` (`ThreadFade`,
`check_fade_room`), `core/model/src/features/hole.rs`,
`geometry/src/thread.cpp` (`plan_face`, `runout_limits`). Tests:
`core/model-tests/features-holes/src/thread_fade_tests.rs` (mock
kernel: an M6 hole's depth, span, callout and fade, the Thread feature's
fade, the refusals, save and read), `test_thread_fades_out`
(`geometry/tests/test_thread.cpp`, OCCT: the grooves inside the fade's
cone at two lengths, an internal and an external thread),
`tools/ui-thread-depth-fade-test.sh` (the panels).

#### Thread undercuts from public tables

`undercut` (optional) on a [thread](#thread) feature, or on a
[hole](#hole)'s `thread`: a groove at an end of the thread, so that a
die or a tap can cut the thread up to there. It is cut into the
geometry for a modelled and a cosmetic thread alike, after the thread;
its faces are named `<feature>:thread_undercut(<face>)`, and drawings
show it as any other geometry. Its dimensions come from the row for the
thread's pitch of a published table:

- an external thread: ISO 4755:1983 (thread undercuts for external
  metric ISO threads; one form), as the Indian Standard IS 1369 (Part
  2):1993 reproduces it unchanged, freely available from
  Public.Resource.Org
  (<https://law.resource.org/pub/in/bis/S01/is.1369.2.1993.pdf>);
- an internal thread (a blind tapped hole's recess): IS 1369 (Part
  3):1995, Table 1, from the same place
  (<https://law.resource.org/pub/in/bis/S01/is.1369.3.1995.pdf>), forms
  C (`normal`) and D (`short`).

Fields, each optional:

- `form`: `normal` (the default) or `short` (a hole's form D only: `the
  short undercut is for tapped holes: an external thread's undercut has
  one form`).
- `width`: the groove's whole width along the axis, its transition
  included (the tables' g2 max: 3 mm for M6x1, 7.8 mm for an M10 hole's
  form C, 5.6 mm for form D).
- `diameter`: the bottom's diameter (dg: d − 1.6 = 4.4 mm for M6x1, d +
  0.5 = 10.5 mm for M10).
- `radius`: the rounding of the bottom's corner at the groove's far end
  (r: 0.6 mm for M6x1, 0.8 mm for M10).
- `angle`: the transition's angle to the axis on the thread's side, 30
  degrees (the tables' minimum).
- `ends`: `end` (the default), `start` or `both`, measured as a fade's:
  the start is the end `location` names; on a hole's thread from the
  hole's start, so that `end` is the thread's deep end.
- `grooves` (a modelled thread's): `run_in` or `flat`, how the thread's
  grooves meet the groove (below).

A value left out follows the table and the size (a size change changes
it); a value given is kept. A pitch the tables have no row for needs
`width`, `diameter` and `radius` (`the undercut table has no row for
this thread's pitch: …`). Only for a straight metric thread (ISO metric
or custom; `the undercut tables are for metric threads`; `a tapered
taper pipe thread has no undercut`), and not at an end that fades (`an
end of a thread has a fade or an undercut, not both`).

Where it lies: where the thread's part ends inside the face, the groove
lies past that end, `width` long, and the face must go on that far
(`the thread's undercut runs past the end of the face: narrow the
undercut or shorten the thread`; a hole's says `wall`); where the part
reaches the face's end (a thread over the whole face up to a shoulder, a
tapped hole's full wall to its bottom) the groove takes the face's last
`width` there, the thread running into it, and the thread must be
longer than the groove (`the thread's undercut is wider than the thread
is long: …`). Across the axis: from the face (or a modelled thread's
crest, where that lies further into the material) at the thread's side,
the transition at `angle` to `diameter`, the bottom to the far end, the
corner there rounded by `radius`, and a wall back to the face. The OCCT
facade refuses a groove too narrow for its transition and radius, a
radius not smaller than its depth, and a diameter on the wrong side of
the face, in words. An undercut takes the place of Chamfer Ends'
run-out at its end. Threads and holes without `undercut` have none.

**The grooves into the undercut.** With `grooves` `run_in` the undercut
decides where a modelled thread's grooves end at its end: where the
thread's part ends inside the face they run on past that end into the
groove's transition, to a tenth of a pitch past where the transition
reaches the thread's root (for M6x1 about 0.9 mm past its end at 30
degrees), so that no flat, unthreaded wall is left between the thread's
end and the transition; where the part reaches the face's end (a
shoulder, a hole's floor) they stop there too, and in either case never
closer than 0.02 pitch to where the arc of the groove's corner starts
(the bottom's far end without a radius), so that the corner's radius and
the shoulder or the floor beyond it stay whole, also where the corner
rises above the thread's root (the M6x1 row's corner reaches 5.6 mm
across at the shoulder, the root lies below 4.92 mm). A bottom that lies
on the crest's side of the root (a custom diameter) has no such point:
the grooves run along it up to the corner. Past such an end they neither
run out by a pitch nor along a chamfer's or a fade's cone. Where the face
lies beyond the thread's crest (a shaft drawn at the nominal diameter
under a thread of a tolerance class, a bore at the basic minor diameter
under a 6H thread), what lies beyond the crest is cut away into the
transition, to a tenth of a pitch past where the transition reaches the
crest, so that no thin fin of the face is left above the first turn's
crest beside the transition. With `flat`
they stop flat at the thread's end inside the face, and run on through
the whole groove (into its corner) where the thread reaches the face's
end. A command without `grooves` gives a modelled thread `run_in`
(`ThreadDef::settle_ends`, `HoleDef::settle_thread_ends`, with `ends`'
`run_out`); an undercut stored without it in a design file is read as
`flat`, so that the design keeps its shape until the thread is edited
without it (the Hole panel writes the undercut afresh, the Thread panel
keeps its `grooves` and the thread's `ends`). A cosmetic
thread's undercut has none (it has no grooves). The kernel's
`UndercutSpec::flat_ends` carries `flat` to the OCCT facade as
`ThreadSpec::undercut_flat_ends`; the grooves' end is
`undercut_groove_end` in `geometry/src/thread.cpp` (`profile_steps`).

**The `threads` query at an undercut.** The `threads` query (the view's
cosmetic threads, the drawings' thread representation by ISO 6410) ends
a thread with an undercut where its threaded part ends. Where the
thread's part reaches the face's end at an end with an undercut, the
groove takes the face's last `width` there, and `start` or `end` lies
`width` short of the face's end: an M6x1 thread over a face 30 long down
to a shoulder, with ISO 4755's undercut (3 wide), is listed 27 long.
Where the part ends inside the face, the groove lies past it and the
thread keeps its end. A tapped hole's recess at its deep end likewise:
an M10x1.5 thread over a wall 20 long with the short recess (5.6 wide)
is listed 14.4 long. The groove cuts the face, the thread modelled or
cosmetic, so the thread is measured on the face as it was before the
thread: a thread feature's on the body before the feature, as long as
faces it made from the face are on the body
(`<feature>:thread_undercut(<face>)` counts too), and a tapped hole's on
the wall as the hole measured it before cutting the thread and the
recess (the hole keeps every wall with a recess among its
`threaded_walls`, a cosmetic thread's too). The groove's width is the
one given, or the table's row for the pitch. A face measured on the body
at the marker (a mirror's or a pattern's copy, a result stored before)
has lost the groove's span already and is listed as it is. A tapped
hole's ends are taken from the wall's low end, the hole's start, as its
part is (`UndercutOf`, `undercut_span` in
`core/model/src/document/threads.rs`).

The `thread_undercut` query gives a size's row for the panels:

| Query | Fields | Result |
|---|---|---|
| `thread_undercut` | `designation`, `standard` (`iso_metric` when left out), `internal` (false when left out), `form` (`normal` when left out); for `custom` `major` and `pitch` instead of `designation`, and its `basis` (ISO metric when left out) | the size's undercut from the tables: `width`, `diameter`, `radius`, `clear_width` (g1 min, mm) and `angle` (30, degrees to the axis); refused for a pitch or form the tables have no row for |

The kernel's `ThreadSpec::undercut` (`UndercutSpec`: the four values
and, per face, the low and high ends along the face's cylinder's axis)
reaches the OCCT facade as `undercut_width`, `undercut_diameter`,
`undercut_radius`, `undercut_angle` and `undercut_ends`
(`geometry/include/mitcad/geometry/thread.hpp`).

Code: `core/model/src/features/thread/undercut.rs` (the tables,
`ThreadUndercut`, `check_undercut_room`), `core/model/src/features/thread.rs`,
`core/model/src/features/hole.rs` (the walls kept), `core/model-api/src/threads.rs`
(the query), `geometry/src/thread.cpp` (`undercut_tool`, `plan_face`),
`core/model-testkit/src/lib.rs` (the mock kernel names the groove's
faces). Tests: `undercut.rs`'s own (the rows for M6x1 and M10, the
tables' consistency), `core/model-tests/features-holes/src/thread_undercut_tests.rs`
(mock kernel: the M6x1 thread's and the M10 hole's rows, a size change, a
value kept, the refusals, save and read, the query;
`a_modelled_threads_grooves_run_into_its_undercut_and_saved_ones_keep_theirs`:
a command stores `run_in`, a design file without it reads `flat` and
keeps it until edited, a cosmetic thread stores none, a tapped hole's the
same; `the_threads_query_ends_a_thread_with_an_undercut_at_its_groove`:
the M6x1 thread over the rod's 30 listed from 3 to 30, cosmetic and
modelled, from 4 with a width of 4, from 3 to 27 with both ends, and a
thread 15 long from the free end keeps its 15),
`test_thread_undercuts` (`geometry/tests/test_thread.cpp`, OCCT: the
M6x1 groove at a shoulder and the M10 recess, width and diameter within
0.01 mm, the groove's volume, the refusals),
`test_thread_undercuts_take_the_grooves` (`geometry/tests/test_thread.cpp`,
OCCT: an M6x1 screw's thread 10 long ending inside the shank (the ring
between the root and the transition 0.2 mm past the thread's end cut by
the grooves, whole all round with `flat`; no flat groove end; the volume
band), the same thread over the whole shank up to the head (the corner's
arc whole at all 36 angles, cut with `flat`; no thread face below 1.5 mm
from the shoulder), a thread inside a rod with a groove past both ends,
and an M10x1.5 tapped hole's thread 10 deep with form D's recess past it
and over the whole wall with form C's recess at the floor (the same
checks inside the hole)); the panels' UI test in `app/COMMANDS.md`
"Undercut controls' UI test".

#### A modelled thread's faces whole

A modelled thread (`thread` with `modeled`) is built a turn at a time:
each flank, root and crest is a face a turn, which later booleans near
the thread take faster on. The bodies stored in files keep each of them
as one face over all the turns. `whole_faces: true` (saved only where
on; ignored on a cosmetic thread) joins the thread's pieces after it is
built: the pieces of each surface that meet along edges become one face
over all the turns, and the edges along one curve between the same two
faces one edge (`detail::join_surface_pieces`, `geometry/src/face_join.cpp`,
the join a rounding along a thread makes in its working copy). The
geometry is not changed: the volume and the area stay as they were. Each
joined face holds all its pieces' names (`<feature>:thread(<face>)#k`,
`<feature>:low_thread(<face>)#k`, `<face>#k`), so a reference to a piece
finds the face it is part of. Pieces that do not lie on one surface stay
as they are. A rounded profile's arcs lie on rational B-spline surfaces
and stay a face a turn (`same_surface` leaves rational pieces apart):
only the flanks of a rounded thread are joined. The grooves' pieces are
joined first, then the crest's (the threaded face's pieces); where one
set's joined faces would not be valid, that set keeps its pieces. The
thread checks its pieces before it joins them, so the join checks the
faces it joins as OCCT's checker does but for one step (`pieces_checked`):
it does not test again whether an outline crosses itself, as a joined
face's outline is made of its pieces' checked curves (on a face over all
the turns that test intersects the long curves with each other: a tapped
hole's crest of 14 turns, the bore's wall, took 2 s there).

The `.f3d` import sets it on every modelled thread it brings in (a
`thread` with `modeled`, and a tapped hole's thread on its walls), so
that the replayed bodies have the file's faces. A thread made in MitCad
leaves it off. The Thread panel has no control for it: a thread edited
in the panel is built a face a turn.

Code: `ThreadDef::whole_faces` (`core/model/src/features/thread.rs`),
`ThreadSpec::whole_faces` (`core/model-base/src/kernel.rs`,
`geometry/include/mitcad/geometry/thread.hpp`), `with_whole_faces` in
`geometry/src/thread.cpp`, the import's thread definitions in
`core/import-replay/src/ops.rs`. Tests: `geometry.thread_whole_faces`
(an M10x1.5 bolt and a rounded G 1 thread with its arcs joined: fewer
faces, the same volume and area, every piece's name still
found, nothing left to join, a flat profile's grooves one face per flank
and root), `core.import` (`thread_tests.rs`: the import's
modelled thread and a tapped hole's thread ask for whole faces).

#### Run-outs short of the material past an end

Whether an end of a modelled thread is run out through is told by checks
a twentieth and a quarter of a pitch past it (with it the end chamfers,
Fade Out and `ends` `flat`); how far it runs out is measured: along
lines parallel to the axis at sixteen angles and five radii across the
tools' reach, from a twentieth of a pitch past the end, the nearest point
where a line enters the body's material, exactly (a wall however thin is
met, not only material at sampled heights). The grooves, the cut beyond
the crest and a taper pipe thread's crest cone run out a pitch, or stop
two hundredths of a pitch short of that point (0.01 mm or more from a
pitch of 0.5 mm on), so that they neither cut into the material nor touch
it, and the last turn opens into a relief groove narrower than a pitch
(the floor of a blind bore or a shaft's shoulder behind it stays whole).
A line that starts in material (a countersink's or an end chamfer's cone
beyond the crest) is passed over: the run-out takes that material.
Material that lies only between the sixteen angles is not seen, as the
end checks do not see it. An end with nothing within a pitch past it
runs out the whole pitch.

The same length applies to a modelled straight thread (Thread, a Hole's
thread), a modelled taper pipe thread's free ends and the wall of a Shell
following an external thread (`threaded_shell`), which repeats the
grooves' span. Cosmetic threads, their taper cone and end chamfers, a
partial thread's run-out along its chamfer inside the face and undercuts
do not take it.

Code: `run_out_length` (`geometry/src/thread.cpp`, used by
`profile_steps` and `threaded_shell`) and `PointSide::entry`
(`geometry/src/proximity.cpp`: where a ray from a point outside first
enters the body, by the boundary's crossings along it, the solid
classifier only where a crossing is on an edge or at a tangent). Tests:
`geometry.thread_runout_relief` (an M68x1.5 bore with reliefs of 0.1 to
1.1 pitches, ends run out and flat: no thread face above the floor, the
material just above it whole at eight angles, the last turn open into
the relief, exactly the profile's volume; an M10x1.5 shaft above a
shoulder likewise; a ring a thirtieth of a pitch thick in the relief; a
clear end run out the whole pitch into a wider bore's wall beyond the
crest, and not with flat ends; a taper pipe thread into a relief with a
floor; a thin Shell following a thread that ends at a relief above a
shoulder), with `geometry.thread.1`–`3` (the countersink, short cone,
chamfer run-out and
undercut cases).

#### A face at its crest

**Within micrometres of the crest.** A modelled straight thread with flat
crests (not the rounded Whitworth profile, not a taper pipe thread) whose
face lies a little on the material's side of its crest (a bore a little
inside an internal thread's minor diameter, a shaft a little outside an
external thread's major diameter) takes the face as its crest: nothing
between the face and the crest is cut away, and the face's pieces stay
between the grooves. "A little" is at most 0.006 mm in radius, and at
most half of how far the grooves reach past the crest (a twentieth of a
pitch, less where a flank clearance narrows the tooth), so that the
grooves still cut through the face; the crests then lie at most that far
off the profile's. Further in, the thread cuts the face down to the
crest, and a face beyond the crest (a bore wider than the minor diameter)
gets the band up to it. A bore of 66.376 mm under M68x1.5 (minor diameter
66.3762 mm), as entered or as `fit_faces` and Auto Fix round it (within
0.0005 mm of the crest's diameter, `thread_fit.rs`), is taken so, and its
body meshes for STL, 3MF and OBJ. The shell of a threaded body
(`threaded_shell`) takes the same crest. The model's `CREST_ON_FACE`
(1e-6 mm) is separate: the `threads` query measures such a face as it
was before the thread, the same cylinder.

**Cut just beyond the crest.** A face that lies on the material's side
of the crest further than that is cut down to the crest. Where that cut
ends against the body (a blind bore's flat floor, the shoulder an
external thread runs up to), its end is a ring on the body's end face as
thin as the face lay beyond the crest, beside the grooves' ends. The
thread makes that ring and the grooves' ends in the same plane one face
with the body's end face, which then reaches the crest as for a bore
drilled to it; the face keeps the body face's names. So the mesh of a
ring 0.007 to 0.01 mm thin is closed (watertight STL) and the floor
triangulates. Ends that the cut runs out through (a through bore, a free
shaft) and a thread that ends inside its face are cut as they are.

Code: `face_on_crest`, `groove_past`, `profile_steps`, `cut_beyond_crest`
and `with_crest_cut_ends_joined` in `geometry/src/thread.cpp` (after the
thread's faces are cut, with `detail::join_same_surfaces_near` on the
thread's own planes square to its axis at an end of its face). Tests:
`geometry.thread_near_crest.offsets` (M68x1.5 in a blind bore 0.0001 to
0.005 mm inside the crest: valid bodies that keep the bore's pieces and
mesh closed),
`geometry.thread_near_crest.controls` (the exact crest, wider bores,
M20x2.5, M30x1.5, a through and a relieved bore, an external thread at a
shoulder, a blind bore and a shaft 0.01 mm beyond the crest cut to it),
`geometry.thread_near_crest.shell`, and
`cli.thread_near_crest_stl` (a bore entered and fitted with `fit_faces`,
written to STL and read back closed, and to STEP).

#### A thread's fit to its face: warnings

A thread whose size does not suit its face, or a modelled thread that cut
through the material behind its face, is made all the same, with a
warning that says what happened (the feature's `warnings`, yellow in the
timeline, and the Thread panel's message while it previews). Neither is
a refusal. Lengths are shown in the design's length unit, the face by its
reference:

- The size far from the face's diameter (cosmetic or modelled; not a
  tapering taper pipe thread, whose faces are cut to its cone): an
  external thread's major diameter, or an internal thread's minor one (the
  bore of a tapped hole), further from the face's diameter than the
  classes' tolerance (taken as a quarter of a pitch) plus 0.5 mm plus
  twice a `radial_clearance`. The profile's diameters are the given
  `diameters` or the size's. "M80x2 (Ø80 mm) on face F45:side(c21) (Ø87.1
  mm): the face's diameter is 7.1 mm larger than the thread's major
  diameter"; inside, "M8x1.25 (Ø8 mm, minor Ø6.647 mm) on face
  F6:side(c1) (Ø5 mm): the hole's diameter is 1.647 mm smaller than the
  thread's minor diameter".
- The thread cut through the wall behind the face (modelled, not
  tapering): the material behind the face, measured on the body before
  the thread along the radius (`segment_crossings`) at the middle, a
  quarter and three quarters of the thread's part, in four directions
  round the axis, from the face to where the material ends, is no
  thicker than the thread's cut (from the face to the profile's root: an
  external thread's minor diameter, an internal thread's major one, each
  moved by `radial_clearance`) at every direction that finds the face at
  one of those places (a cross hole under the thread thins the wall at
  some directions only and does not warn). The thickest of those walls
  is named: "M80x2 (Ø80 mm) on face F45:side(c21) (Ø87.1 mm): the thread
  cut through the 3.5 mm wall behind the face" (a ring threaded down to a
  root inside its bore is gone along the thread). A body the thread left
  in more solids than it was, or none, is named where no wall told why:
  "M10x1.5: the thread cut body F2.b0 into 2 pieces", "M10x1.5: the
  thread left nothing of body F2.b0".

### Fitting the face to the thread

A face whose diameter is too far from the thread's (the first warning
above) is fitted by changing what sets its diameter to the thread's crest
diameter: the minor diameter on a hole, the major diameter on a shaft.
The thread's evaluation finds what sets it
(`core/model/src/features/thread/fit.rs`) and keeps it with the result
(`thread_fits`, also in the result store); `auto_fix` and `add_feature`
with `fit_faces` change it (`core/model-commands/src/document/thread_fit.rs`).

- **What sets the diameter:** a Hole's wall, the hole's `diameter` (a
  simple hole: not tapped, tapered, a clearance or a press-fit hole); a
  Cylinder's round side, its `diameter`; the side an Extrude or a Cut
  makes of a sketch circle or arc, or a Revolve of a sketch line along
  its axis, the one driving dimension of the sketch that moves the
  curve's radius or its distance from the axis (each active driving
  dimension is tried with its value moved a little and the sketch solved
  again: a diameter or a radius dimension, a distance from a point or a
  line on the axis, a linear diameter, ...), whose value is then solved
  for. The sketch's other geometry follows as its constraints and
  dimensions say: a wall dimensioned 3 mm from the bore's line moves out
  with it.
- **No source:** a face of an imported body, one a fillet or a boolean
  made, a face whose diameter comes from several dimensions or from none,
  or one moved after it was made: the warning ends `; the hole has to be
  changed by hand (<why>)` (`the shaft` on a shaft), and Auto Fix is not
  offered for it. A face of a projected curve (a reference curve of the
  sketch, which follows the model geometry it was projected from) says
  so: `the face follows an edge projected into Sketch50: draw and
  dimension the curve instead, or change the geometry it was projected
  from`.
- **The expression keeps its form:** one number of the dimension's
  expression is solved for, the one that carries most of its value, in
  its own unit and with as few decimals as give the value within half a
  micrometre (M76x2's minor diameter 73.8349 mm: `72/2` becomes
  `73.835/2`; `1 in` becomes `1.25 in`); an expression no number of which
  can give it becomes the plain value. The value is worked out from the
  face's diameter as the geometry measured it and the dimension's slope
  (a diameter 1, a radius or a distance from the axis 2), so that the
  sketch solver's last digits do not reach it.
- **A named parameter:** a dimension whose value is a parameter's name
  (`bore`) or whose expression uses one (`bore/2`, the parameter that
  carries most of it): when nothing else uses the parameter it is
  changed, its own expression keeping its form. When other places use it
  (other slots of the definitions, other parameters' expressions), the
  fit is not silent: `shared` `parameter` changes the parameter (the
  result says in how many other places it is used), `shared` `own` gives
  the dimension a value of its own in its place (a new dimension
  parameter where the slot named the parameter); without `shared` the
  fit is left, and `auto_fix`'s `choices` names the parameter.
- **Checked before it is taken,** as Auto Fix's reference fixes: a fit
  that would make a feature that built fail, or after which the face
  still does not fit, is not taken, with the reason.
- `add_feature` of a thread with `"fit_faces": true` (and `shared`) adds
  the thread and fits its faces in one undo step (`Add Thread1`); its
  result has `fitted` (as `auto_fix`'s) and `fit_left` (`face` and its
  `reason` or `choice`). The same in a preview (`fit_faces`, `shared`): it
  shows what moves with the face. A preview of a thread whose faces do
  not fit has `thread_fits`: each `face` (its name, for agents), `body`,
  `diameter`, `needed` (mm), `internal`, `fixable`, and `reason` (why
  not), `source` (the feature that sets it) or `choice` (`parameter`,
  `others`).

Tests: `core/model-tests/features-holes/src/thread_autofix_tests.rs` (a Hole,
an extruded circle, a revolved line and its wall; a named parameter used
elsewhere, both choices; a face of a projected curve; `fit_faces` and its
undo; the previews), `features::thread::fit::tests`,
`document::thread_fit::tests` (the expressions), and `cli.thread_fit_reported`
on a reported design (`tools/cli/thread-fit-reported-test.cmake`, under
`MITCAD_MITCAD_REPORTED`: a revolved bore of `72/2` under an M76x2 thread; as
saved the fit is refused because a chamfer on the step between the bore and
the thread's crest would fail; without that chamfer the bore becomes
`73.835/2`, nothing newly fails, the 3 mm wall stays).

### Threads on drawings

A drawing view draws a cosmetic thread by ISO 6410 (its crest and root
lines, the line across its end); the convention replaces the lines that
lie on a thread's crests or roots, within a tenth of its depth (0.162 mm
on an M40x3). That tolerance is the convention's, distinct from the
Thread feature's fit allowance (`ThreadFit::diameter_warning`).

#### A thread's lines as a dimension's pick

A dimension on a thread's lines (the `drawn` kind `thread`, its clicks,
Auto's thread dimension and its words) and the thread lines' pens: [Picks
on drawing views](drawing-annotations.md#picks-on-drawing-views), [Picks
of drawn lines](drawing-annotations.md#picks-of-drawn-lines), [Radii and
diameters](drawing-annotations.md#radii-and-diameters) and [Drawing
settings that annotations
follow](drawing-annotations.md#drawing-settings-that-annotations-follow).

Code: `core/model-api/src/drawing_annotations/thread_picks.rs` (`resolve`,
`nearest`, `threaded`, `designation`), `Drawn::Thread` and its checks in
`core/model/src/drawing/annotate_def.rs`, `value_text_as` in
`core/model-api/src/annotations.rs`, `ThreadInput::pen_source` in
`core/model-drawing/src/convention.rs`, `pickWords` in
`app/drawings/DrawingWorkspace.cpp`. Tests:
`core/model-tests/drawing-views/src/thread_dimension_tests.rs` (mock
kernel: Auto on a shaft's M10x1.5 root line from the side and on its root
circle end on, on a bore's M40x3 root line, the face itself, the Diameter
type, a new size and the thread removed, the custom thread and its
`M40`), the convention test
`a_threads_crests_take_the_edges_and_the_bodys_pen_and_its_roots_stay_thin`,
`a_taper_threads_dimension_measures_its_major_diameter_at_the_gauge_plane`
(mock kernel, an R 1/8), and `cli.drawing_thread_dimension` (real kernel:
an M40x3 in a bore at its minor diameter, 25 long from the bore's opening
and ending inside it, in a section through the axis whose part a line
style draws extra wide, and end on: the section's roots, Auto on a root
and end on, the end line's pen in the `drawing` query (which the sheet and
File › Print draw), in the PDF (its line width) and in the DXF (its
layer); the same thread in a bore of 36, not drawn, with the warning).

The line across a thread's end, which a view draws from the side where no
face ends the thread (a tapped hole's or a Thread feature's thread ending
inside its bore, a shaft's ending short of the shaft's end), is a pick too
(the `drawn` kind `thread_end` with the end of the thread's
axis): a Linear dimension from a face's line to it reads the thread's
length and follows it when the thread changes; Auto on it alone makes the
thread's dimension. Gone with the thread, or where a face now ends it, the
dimension is broken, saying so. Code: `seen_thread`, `resolve_end`,
`end_alone` and `nearest_end` in `thread_picks.rs`, `Drawn::ThreadEnd` in
`annotate_def.rs`. Tests: `core/model-tests/drawing-views/src/thread_end_5472_tests.rs`
(mock kernel: a shaft's M10x1.5 ending short of the shaft's end, Linear
and Auto from the block's side to its end line, a new length, the thread
removed, the end the block's side ends, a bore's thread dashed where a
wall hides it) and `cli.drawing_thread_dimension` (real kernel: the
section's end line picked and a Linear of 25 from the mouth's face line).

#### A thread whose face does not fit it

A cosmetic thread whose face does not fit it (an M40x3 in a bore of 36:
its minor diameter 36.752, 0.376 mm off the bore's lines, more than the
tolerance) is not drawn, and the view says why (`drawing` query: the
view's `warnings`, and the sheet's `warnings` as `view 1: …`): `thread
M40x3 not drawn: the hole's Ø36 does not match the thread's minor
diameter Ø36.75`, an external thread's `the shaft's Ø9.5 does not match
the thread's major diameter Ø10`, the diameters in the sheet's units as
its dimensions write them (three decimals in mm where two would read the
same). Only for a cosmetic thread that the view draws nothing of, and
only on evidence that its face does not fit it
(`convention::with_threads_noted`, a `ThreadMiss`): seen from the side
(or at a slant), lines of its body straight along its axis, of one
diameter off its crest and its root by more than the tolerance, from one
thread's depth beyond its crest on the material's side to its root,
running over at least half its length; seen end on, circles of its body
about its axis there going half the way round or more. No warning for a
thread the view does not draw for another reason: hidden in a view
without hidden edges (no lines), behind a section's plane, a
cross-section (no thread conventions), a Flat Pattern, another body's
lines, a taper pipe thread, a modelled thread; a detail whose circle or a
break that leaves none of those lines gives none either. A bore that fits
(a custom 40x3.7 thread, whose minor diameter is about 35.995, or an
M40x3 on a bore of 36.752) draws the thread and warns of nothing. The
application shows the view's warnings in the view's panel and the
sheet's in the message band, as for the other view warnings.

A straight curve along a thread's axis (a bore's or a shaft's outline the
kernel gives as a polyline or a spline) is taken as a line: on a crest's
or root's radius it is the thread's line (left out within the thread,
its span drawn where it runs on past it), off them it stays; it is not
taken for a piece of helix.

Code: `ThreadMiss`, `with_threads_noted`, `misfit_along`,
`misfit_end_on`, `Axial::straight_along` in
`core/model-drawing/src/convention.rs`; `placed_threads` and
`thread_not_drawn` in `core/model-api/src/drawing.rs`; the view's warning
in `evaluate_views` (`core/model-api/src/drawings.rs`). Tests: the
convention tests `a_bore_that_does_not_fit_its_thread_is_noted_and_its_lines_stay`,
`a_bore_that_fits_its_thread_draws_it_without_a_note`; on the mock kernel
`core/model-tests/drawing-views/src/thread_dimension_tests.rs` (the
custom thread and its `M40`, the M40x3 on the bore of 36 with details on
and off the bore).

### Modelled threads: traces and switches

<!-- mcp: internal -->

Switches that change the geometry a definition gives without changing the
definition (compare with the result store off, `MITCAD_RESULT_STORE=off`):

- `MITCAD_THREAD_JOIN_ARCS=0` (`ThreadOptions::join_arcs`,
  `geometry/src/thread_options.hpp`) leaves a rounded profile's crests'
  and roots' arcs a face a turn. By default a thread with `whole_faces`
  joins them as the flanks are, rational B-spline pieces of one surface
  (`same_surface` and `join_surface_pieces` with `rational`,
  `geometry/src/face_join.cpp`; the thread's `thread-trace:` line then
  names `whole=arcs`); the switch compares the import
  with and without that join in one build. The joined arcs keep the body's
  volume, area and centre of mass as measured: the measure integrates a
  B-spline face span by span between its own knots, also along a helix of
  high degree. The geometry kernel's offset of a body carrying them, as an
  imported thread's sizing offsets another face of the body, ends as soon
  as with the arcs a face a turn (OCCT port patch 5517: the corner of a
  split crease is searched near its vertex first, not over a joined arc's
  whole surface).
- `MITCAD_THREAD_WHOLE=0` (`ThreadOptions::whole`) leaves every modelled
  thread a face a turn, `whole_faces` or not: the import with and without
  whole faces, for the operations after the threads.

Traces:

- Each modelled thread's line of its phases (`thread-trace: <feature>
  faces=<n> total=… … whole=<pieces>-><faces> whole=<s> check=<s>`,
  `ThreadTrace` in `geometry/src/thread.cpp`; `whole=invalid(<sets>)` for
  a set whose joined faces would not be valid) is given under the
  import's trace (`MITCAD_IMPORT_TRACE`) and under `MITCAD_BOOLEAN_TRACE`;
  the lines per face and per batch are the booleans' trace's. The designs
  test (`tools/cli/f3d-designs.cmake`) sums them into a line of its own
  per design with modelled threads: `f3d designs: <id>: <n> threads in
  <t> cs, their whole faces <w> cs, their checks <c> cs`.
- Under `MITCAD_IMPORT_TRACE` every join of a face's pieces
  (`join_surface_pieces`: the threads' whole faces and the roundings
  along a thread) gives `geometry: whole faces:` lines: each joined
  face's surface (rational or not, its degrees, poles and knots, and how
  many of its inner knots keep the degree's multiplicity, joints where it
  is not smooth), the runs of edges joined and kept (a curve rational,
  past its tolerance, on a seam) and the seconds of the faces, the edges
  and the check; a group that does not join and a result that is not
  valid are named.
- The pattern face copy's trace lines (`face-copy:`) give the seconds of
  its steps: the features' changes found (`feature_changes`), the copies
  placed and found reaching the body, united, and cut from it. How much
  of each removed copy lies inside the body takes a boolean of the copy
  and the whole body per copy; it is measured only under
  `MITCAD_BOOLEAN_TRACE`, so that the import's trace adds no boolean per
  copy to a pattern's time (the line gives `None` for the share).

Tests: `geometry.thread_whole_faces` (`test_rounded_arcs_joined`: the
rounded G 1 thread with its arcs joined is valid, of the same volume and
area as a face a turn, every piece's name found, its groove faces 7).
Each case's whole body also keeps the centre of mass of a face a turn,
within 1e-4 of its size.
`test_join_pieces_checked`: an internal thread's pieces through a plate,
joined with `pieces_checked` as the thread joins them, give the faces of
the join checked in full, and the body is valid under OCCT's whole check.
The trace lines change no result.

## Clearance holes by screw size

The clearance holes and the screw head recesses of the ISO metric screw
sizes M1.6 to M24 (the sizes of MitCad's fastener tables) and of the
Unified inch screws ([Inch sizes](#inch-sizes)), which the Hole panel's
Hole Tap Type Clearance fills its fields from
(`core/model-leaves/src/features/hole_sizes.rs`,
`core/model-leaves/data/hole_sizes.json`, `core/model-api/src/hole_sizes.rs`).
The data file has one section per standard, each naming it:

- ISO 273 (ISO 20273): the clearance hole of the fine, medium and coarse
  series; the panel's Fit Normal is the medium series.
- DIN 974-1, series 1: the counterbore for an ISO 4762 socket head
  without a washer; its depth is ISO 4762's head height k plus an
  allowance (0.2 mm for M1.6 to M2.5, 0.4 mm for M3 to M6, 0.6 mm for M8
  to M20, 0.8 mm for M24). A counterdrill takes the counterbore's
  diameter and depth, its cone 90°.
- ISO 10642: the theoretical head diameter dk of the 90° countersunk
  socket head (M3 to M20), and ISO 15065: the countersink diameter for
  the heads of ISO 7721 (M1.6 to M10). A size's countersink is the larger
  of the two, so that either head is at or just below the face; M24 has
  none.
- A tapped hole's countersink: 1.1 times the thread's major diameter,
  rounded to 0.1 mm and at least 0.1 mm over it, at 90°.

For printed parts:

- ISO 4032 (hexagon regular nuts, style 1): the nut's width across flats
  s and its height m (max), M1.6 to M24, the same values as MitCad's nut
  library. A [nut pocket](#hole) is the nut with a clearance on both:
  MitCad's own default of 0.3 mm, or the query's `nut_clearance`.
- ISO 4035 (thin nuts), M3 to M12: `thin_nut` (`across_flats`, `height`)
  and `thin_nut_pocket` (`across_flats` and `depth` with the query's
  `nut_clearance`).
- Heat-set threaded inserts, M2 to M10 and the inch 1/4 and 3/8: the hole
  diameter is the hole size ruthex publishes for its threaded inserts
  (its drill bit set for threaded inserts and its inserts' size charts:
  M2 3.2 mm, M2.5 and M3 4 mm, M4 5.6 mm, M5 6.4 mm, M6 8 mm, M8 9.6 mm,
  M10 12 mm, 1/4-20 8 mm, 3/8-16 11.9 mm); the insert's length is that of
  ruthex's standard insert of the size (RX-M2x4, RX-M2.5x5.7, RX-M3x5.7,
  RX-M4x8.1, RX-M5x9.5, RX-M6x12.7, RX-M8x12.7, RX-M10x12.7,
  RX-1/4-20x12.7, RX-3/8-16x12.7); the hole's depth is the length plus
  MitCad's own allowance of 1 mm for the plastic the insert displaces. The
  Fit: Normal is the published hole; Fine (an inch insert's Close) 0.1 mm
  smaller on the diameter, a firmer grip in a soft material; Coarse
  (Loose) 0.1 mm larger, for a stiff material or a printer whose holes
  come out small: MitCad's own allowances, the same for every size. Other
  inserts need other holes: type the values in ([Heat-set insert
  holes](#heat-set-insert-holes-and-hole-presets)).
- Rivet nuts, M4 to M10: [Rivet nut holes](#rivet-nut-holes).

Licences: every number of the table is MitCad's own data under the MIT
licence (`core/model-leaves/data/hole_sizes.json`, each section naming its
source): dimensions tabulated from the standards named (ISO 273, DIN
974-1 with ISO 4762's head heights, ISO 10642, ISO 15065, ISO 4032,
ISO 4035, ASME B18.2.8, ASME B18.3) and from the makers' published
product dimensions. These are facts; no text, table layout or drawing of
a source is copied. The clearances and allowances (a counterbore's depth
allowance, the tapped countersink's factor, the nut pocket's clearance,
the insert hole's depth allowance, an inch counterbore's depth rule and
an inch counterdrill's 90° cone) are MitCad's own choices.

| Query | Fields | Result |
|---|---|---|
| `hole_sizes` | `size` (`M6`, case and spaces ignored; an inch size as written, [Inch sizes](#inch-sizes); every size of `family` when left out), `family` (`metric` when left out, `inch` or `all`; ignored with `size`), `major` (a thread's major diameter, mm), `thread` (a tapped hole's thread as `thread_sizes` names it: `standard`, `iso_metric` when left out, `size` (`6`) and `designation` (`M6x1`, optional)), `nut_clearance` (mm, 0 or more; 0.3 when left out) | `sizes` (smallest first; with `family` `all` the metric sizes, then the inch ones): `size`, `family` (`metric`, `inch`), `diameter` (the thread's nominal d; an inch size's basic major diameter), `clearance` (`fine`, `normal`, `coarse`), `counterbore` (`diameter`, `depth`), `counterdrill` (`diameter`, `depth`, `angle` 90), `countersink` (`diameter`, `angle` 90, an inch size's 82; left out for M24), `iso_10642_head` and `iso_15065` (the two diameters a metric countersink is the larger of, where the standard has the size); a metric size's `nut` (`across_flats`, `height`: ISO 4032's), `nut_pocket` (`across_flats`, `depth`: the nut with the clearance), from M3 to M12 `thin_nut` and `thin_nut_pocket` (ISO 4035's), in the insert series `insert` (`diameter`, `depth`, `length`: the hole and the insert; `fits`: `fine`, `normal`, `coarse`, the hole of each Fit; an inch size's too, 1/4 and 3/8), with a rivet nut `rivet_nut` ([Rivet nut holes](#rivet-nut-holes)); `fits` (`fit`, `title`: `fine` Fine, `normal` Normal, `coarse` Coarse), `default_fit` (`normal`), `default_size` (`M6`), `family` (the standard of its `fits` and `default_size`: the size's, else `inch` for `family` `inch`, else `metric`), `families` (`family`, `title` Metric or Inch, `fits` with their titles: Fine, Normal, Coarse or Close, Normal, Loose, and `default_size`: `M6`, `1/4`), `nut_clearance` (the clearance used), `standards` (the sections' titles: `clearance`, `counterbore`, `countersink_head`, `countersink`, `nut`, `insert` naming the insert's source, `rivet_nut`, and `inch` with `clearance`, `counterbore`, `countersink_head`); with `major` also `tapped_countersink` (`diameter`, `angle` 90); with `thread` also `tapped_countersink` (from the size's major diameter unless `major` is given; 90° also for an inch thread), `thread_size` (the screw size of an ISO metric size's nominal diameter, `6` is `M6`, or of a Unified size the inch screw (`1/4` for 1/4-20 UNC: the counterbore 7/16 in, 1/4 in deep), as an entry of `sizes`: a tapped hole's counterbore and counterdrill; left out for a size the table lacks (`5.5`, `#12`, `9/16`) and for the other standards) and `thread_bore` (the designation's basic minor diameter D1, the tapped hole's bore; left out without a designation the standard has). A size neither standard has is refused with both lists (`no clearance hole for the screw size M7: the metric sizes are M1.6, …; the inch sizes are #0, …`), and so are a `major` not greater than zero and a negative `nut_clearance` |

Lengths are millimetres, angles degrees. A hole stores the values the
panel filled in as plain values, and names its size and fit in
`clearance` ([hole](#hole)); the table does not change a hole later.

### Inch sizes

The table has inch screws beside the metric ones: the Unified screw
sizes `#0`, `#1`, `#2`, `#3`, `#4`, `#5`, `#6`, `#8`, `#10`, `1/4`,
`5/16`, `3/8`, `7/16`, `1/2`, `5/8`, `3/4`, `7/8`, `1`, `1 1/8`, `1 1/4`,
`1 3/8` and `1 1/2` (named as the thread table names the Unified sizes,
with a space), in the data file's section `inch` in inches, given in
millimetres (times 25.4, to a nanometre):

- ASME B18.2.8: the clearance hole of the close, normal and loose fit
  (the minimum diameter, the nominal drill's; 1 1/4: 1.281, 1.344 and
  1.438 in). They are stored and answered as `fine`, `normal` and
  `coarse`, the same three series as ISO 273's; `close` and `loose` are
  read as `fine` and `coarse`.
- ASME B18.3, drill and counterbore sizes for socket head cap screws:
  the counterbore's diameter; its depth is the head's height H (max), so
  that the tallest head is flush with the face (1 1/4: 2 in, 1 1/2:
  2 3/8 in). A counterdrill takes the counterbore's diameter and depth,
  its cone 90° as a metric one's. The table has no 1 1/8 and 1 3/8, so
  those two have no `counterbore` and `counterdrill` in their entry (the
  Hole panel then leaves the counterbore empty and marks it, as for M24's
  countersink).
- ASME B18.3, hexagon socket flat countersunk head cap screws: the head's
  diameter A (max, theoretical sharp), the countersink at 82° in which
  the largest head is flush with the face (1 1/4: 2.438 in).
- ASME B18.3's counterbore table goes on past B18.2.8's end with `1 3/4`
  (2 3/4 in) and `2` (3 1/8 in). They are not clearance sizes (no
  clearance hole, so `size` `1 3/4` is refused), but a tapped hole's
  Unified thread of the size takes their counterbore and counterdrill
  (`thread_size` without `clearance`).

An inch entry has `size`, `diameter`, `clearance`, `counterbore`,
`counterdrill` and `countersink`, no nut; `insert` for 1/4 and 3/8.

A size is read as written (`size` of the `hole_sizes` query and a
clearance hole's `clearance.size`): with its pitch (`1/4-20`, `1 1/8-7`,
`1-1/8-7`, `#10-24`), its series or class (`1/4-28 UNF`, `1/4-20
UNC-2B`), its unit (`1/4"`, `1 1/8 in`) and a dash in place of the space
(`1-1/8`); `1-8` is the size 1 with its pitch. A size names its own
standard; `family` is then ignored. A hole keeps the size as written: a
definition with `"clearance": {"size": "1/4-20"}` is saved with
`1/4-20`. The Hole panel reads the size's standard and table name from
the query (`hole_sizes` with that `size`: Inch, `1/4`), so the hole opens
as Inch, 1/4 with its fit, the stored values the size gives counted as
following it; OK keeps `1/4-20` while Screw Size is still 1/4 and names
the size chosen otherwise ([app/COMMANDS.md](../../../../app/COMMANDS.md),
Hole: Inch clearance holes).

Code: `core/model-leaves/data/hole_sizes.json` (`inch`: `sizes`, `thread_sizes`
and the rows over 1 in), `core/model-leaves/src/features/hole_sizes.rs`
(`InchSize` with optional `clearance`, `counterbore` and `countersink`,
`ScrewFamily`, `clearance_lookup`, `inch_of_thread`,
`inch_thread_sizes`, `inch_name`), `core/model-api/src/hole_sizes.rs`
(`inch_json`), `app/commands/HoleSizes.cpp` (`holeSizeName`,
`loadScrewSize`, `savedScrewSize`).

Tests: `features::hole_sizes::tests`
(`core.model`; among them
`a_tapped_hole_takes_the_screw_size_of_its_thread`,
`a_clearance_size_is_metric_or_inch`),
`core/model-tests/features-holes/src/hole_size_tests.rs` (the query for
M2, M6 and M24, a tapped M6x1's `thread_size` and `thread_bore`; a
clearance hole with a counterbore, a typed value kept, the refusals;
`inch_screws_have_their_clearance_holes_and_head_recesses`,
`an_inch_clearance_hole_keeps_its_size_through_save_and_overrides`),
`core/model-tests/features-holes/src/nut_pocket_insert_tests.rs`,
`tools/cli/tests/f1_hole.json` (the volumes of M6 clearance holes
counterbored, Normal and Fine, and countersunk, through a 60 x 40 x 20
block), ctest `app.unit` (`app/tests/hole_sizes.cpp`,
`pitchWrittenTests`).

## Plastic part features

Molded plastic parts' features (`core/model/src/features/plastic.rs`):
a Boss, a Lip, a Groove, a Snap Fit and a Rest, each on a face of one body
which it joins (a groove cuts it), and the plastic rules they take their
defaults from. The application's Plastic Feature panel makes them all
([app/COMMANDS.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands)).

A boss, a snap fit and a rest stand on `point` of `face` of `body`: put on
the face's plane for a planar face, else the face's point nearest to it.
They grow along `direction` ([x, y, z]; default: out of the face). The
tools start a little inside the material (5 % of their height, 0.001 to
0.5 mm) so that they overlap the body; sizes are measured at the face,
and a draft (`draft_angle`, radians or an angle expression) narrows the
walls from there. Values left out take the defaults below.

Tests: `core/model-tests/parts/src/plastic_tests.rs` (mock kernel),
`cli.plastic` (`tools/cli/tests/plastic.json`: analytic volumes, round
rims, the rules' defaults and warnings, refusals; a lip on a hollow
ball's rim whose inner wall is the cone tangent to the ball, a lip's and
a groove's leaning walls measured, a groove through a frustum's leaning
wall, a boss's hole cone and drafted, turned ribs measured, ribs up to a
wall and short of it), the `.solidcraft` test design `plastic`
(`cli.import_solidcraft`) and `tools/ui-plastic-test.sh`. The snap
fit's options have their own ([snap_fit](#snap_fit)).

### plastic_rule

```json
{"type": "plastic_rule", "rule_name": "ABS (1.5mm)", "material": "ABS Plastic",
 "thickness": 1.5, "draft_angle": "2 deg", "clearance": 0.1, "min_thickness": 1.2,
 "max_thickness": 3.5}
```

A molded part's design values; it changes no body. `thickness` is the
nominal wall; `nominal_radius` (default half the thickness), `clearance`
(0.1 mm), `knife_edge` (1 mm), `reveal_height` (0.5 mm),
`thickness_variation` (0.15 times the thickness), `draft_angle` (2
degrees), `min_draft_angle` (0.5 degrees), `min_thickness` and
`max_thickness` (no limit without). A boss, rest or groove names one by
its uid in `rule`: a left-out `draft_angle` of a boss or rest and a
left-out `gap` of a groove are the rule's draft and clearance (a lip
names one too, for its side draft; the side draft of a lip or groove and
a boss's rib and hole drafts take the rule's draft when their flag asks
for it), and the feature warns when its draft is below the rule's
`min_draft_angle`, or a wall (a boss's around its hole, a hollow rest's)
is outside the rule's thicknesses. A suppressed rule is not used (a
warning says so); a failed one fails the features that name it. Refused:
a thickness not above 0, negative values, drafts of 85 degrees or more, a
smallest thickness above the largest. The Thickness analysis takes its
limits from the plastic rules ([construction-measure.md](construction-measure.md),
"Thickness analysis").

### boss

```json
{"type": "boss", "body": "F1.b0", "face": "F1:top", "point": [30, 30, 3],
 "diameter": 10, "height": 12, "hole_diameter": 4, "hole_depth": 10,
 "draft_angle": "1 deg", "fillet": 1, "ribs": 4, "rib_thickness": 1.5,
 "rib_length": 6, "rib_offset": 2, "rule": "F2"}
{"type": "boss", "body": "F50.b0", "face": "F51:offset(F50:bottom)", "point": [1830, 30, 2],
 "diameter": 10, "height": 12, "hole_diameter": 4, "hole_draft_angle": "1 deg",
 "ribs": 3, "rib_thickness": 1.5, "rib_angle": "30 deg", "rib_draft": true,
 "rib_ends": [{"end": "wall"}, {"end": "wall", "short": 3}], "rule": "F2"}
```

A round post `diameter` across at the face, `height` high, narrowing by
its draft (default the rule's, else none). `ribs` (0 to 64, rounded; a
count in a length slot, as pattern quantities) stand round it from half
its radius out to `rib_length` past its wall (default its radius),
`rib_thickness` thick (default 0.3 times its radius), their tops
`rib_offset` below its top; the first along the direction × X (× Y for
a direction near X: +Y on a face facing up). `fillet` rounds the root
where the post meets the face (the post's wall only). The hole of
`hole_diameter` runs `hole_depth` down from the top (default: to the
face), straight. Faces: the post `side(c1)` and its top `end(r{c1})`, rib
k's sides `side(c<10+4k>…)`, the hole's wall `side(c2)` and its bottom
`start(r{c2})`, the root's rounds `fillet(<edge>)`. Refused: a draft that
closes the post before its top, a hole not inside the top. A boss cannot
be patterned or mirrored (its hole cuts after its post joins).

Its ribs and its hole have drafts and ends of their own (each left out:
none, the ribs at their length):

- `rib_angle` (an angle, default 0): the first rib's angle about the axis
  from the boss's x axis (the direction × X above) towards its y axis
  (the direction × x); the others follow it evenly. Rib k is the k-th
  from it.
- `rib_draft_angle`: the ribs lean by it, thinner towards their tops
  (their sides and their outer ends; `rib_thickness` and `rib_length` are
  measured at the face). `rib_draft: true` without an angle takes the
  rule's draft. Refused: a draft that closes them before their tops.
- `hole_draft_angle`: the hole narrows towards its bottom by it
  (`hole_diameter` is the top's; a negative angle widens it).
  `hole_draft: true` without an angle takes the rule's draft. Refused: a
  draft that closes it before its bottom, or takes it through the post's
  wall.
- `rib_ends`: where each rib ends, entry k for rib k (entries past the
  ribs are not used; a rib without one ends at its length):
  `{"end": "length"}` at `rib_length`, or `{"end": "wall", "short": 3}`
  up to the wall or face of the body it meets first along its length,
  `short` (default 0, not negative) before it. Such a rib is the
  kernel's rib (`Kernel::rib`, as the Rib feature with Extend Ends
  builds it): from its top edge down to the face (To Next), its outer end
  continued until it meets the body's faces across its whole thickness
  and height, so that it fills up to a slanted or curved wall, and moved
  back `short` along its length; its inner end cut back to the post's
  wall; leaning by the ribs' draft. A rib that meets no face keeps its
  length, and the boss warns. Its faces are the rib's inside
  `rib<k>(…)`: `F5:rib0(F5:wall1)`, `F5:rib0(F5:side(c11))` (its top).

A draft of a rib or the hole below the rule's smallest draft is a warning,
as the post's.

### lip, groove

```json
{"type": "lip", "body": "F17.b0", "face": "F18:offset_cap(F17:top)", "width": 1, "height": 2}
{"type": "groove", "body": "F20.b0", "face": "F21:offset_cap(F20:top)", "width": 1,
 "depth": 2, "gap": 0.1, "outside": true, "rule": "F2"}
```

A band along a planar rim face: along its largest opening (an inner loop
with no material over the face just inside it: the open end of a shelled
body), or along its outer edge with `outside`. A lip raises the band
`width` into the face and `height` up. A groove cuts it `width + gap` into
the face and `depth + gap` down, `gap` defaulting to the rule's clearance
(else 0), the cutter reaching as far past the edge so that none of its
walls lies on the body's. Corners stay sharp; lines and arcs stay lines
and arcs. Faces (`Kernel::rim_band`): `band_side(<edge>)` along the
offset into the face and `band_edge(<edge>)` along the face's edge they
follow, `band_top` and `band_bottom`. Refused: a face that is not planar,
one with no inner loop, one whose inner loops are the feet of features
standing on it ("not an opening"), one with two openings alike in size
(the second more than half the first's area), a band that does not fit.

Its two walls (left out, both rise along the face's normal):

```json
{"type": "lip", "body": "F34.b0", "face": "F37:offset_cap(F36:bottom)", "width": 1,
 "height": 2, "tangent": true, "draft_angle": "3 deg"}
{"type": "groove", "body": "F42.b0", "face": "F43:offset_cap(F42:top)", "width": 1,
 "depth": 2, "tangent": true, "side_draft": true, "rule": "F2"}
```

- `tangent`: the wall along the edge (`band_edge`) goes on from the face
  beside the edge (the body's other face there: a shelled body's inside
  wall along the opening, its outside wall along the outer edge) along
  that face's tangent, at right angles to the edge, instead of rising
  straight: a plane beside a plane, a cone beside a surface of
  revolution about the opening's axis, a ruled wall beside any other. A
  groove's cutter keeps its free side beyond that wall at every depth, so
  that it opens a groove through a wall that leans out or bulges below
  the rim. A lip that follows the face starts at the rim face (no overlap
  below it). Lines meet in mitred corners; at a sharp corner a curved
  edge's wall goes on along its end tangent.
- `draft_angle`: the other wall (`band_side`) leans by it about the rim
  face's plane, narrowing a lip towards its top and a groove towards its
  bottom, so that a groove of a lip's draft takes the lip (with the gap);
  `width` is measured at the rim face. `side_draft: true` without an
  angle takes the rule's draft (a lip names its rule in `rule` as a
  groove does).
- Refused in words, the rim face painted (and the face beside it where it
  is the cause): a draft that closes the lip before its top or the groove
  before its bottom, a band whose walls meet (a face beside it that leans
  into the band), a face beside the rim that runs along the rim face, a
  sharp corner where a curved edge's wall would have to be cut back,
  `side_draft` with neither an angle nor a rule.

### snap_fit

```json
{"type": "snap_fit", "body": "F15.b0", "face": "F15:top", "point": [20, 20, 4],
 "hook": [1, 0, 0], "length": 15, "thickness": 1.5, "width": 6,
 "catch_depth": 1, "catch_length": 3}
```

A cantilever arm `thickness` across (away from `hook`), `width` wide
(centred on the point) and `length` up from the face, its face on the
hook's side on the point; the catch at its tip sticks out `catch_depth`
towards `hook` (across the direction) over `catch_length` (shorter than
the arm), a triangle from its foot out to the tip. Faces `side(c1)` …
`side(c6)` round its side profile (c1 the arm's foot, c2 its face on the
hook's side, c3 and c4 the catch, c5 the tip, c6 its back), its ends
`start(…)` and `end(…)`. It can be patterned and mirrored, unless it has a
`mating_face`.

It also takes these fields, each of them optional:

```json
{"type": "snap_fit", "body": "F8.b0", "face": "F8:top", "point": [420, 8, 4],
 "square_to": {"body": "F8.b0", "face": "F8:side1"}, "length": 15,
 "thickness": 1.5, "width": 6, "catch_depth": 1, "catch_length": 3,
 "rule": "F10", "mating_face": {"body": "F9.b0", "face": "F9:side3"}}
```

| Field | Meaning |
|---|---|
| `square_to` | in place of `hook` (one of the two is needed): a face `{"body", "face"}` the catch points square out of, its normal taken across the arm (a curved face's nearest to the arm); followed by its topological name |
| `flip` | true: the catch points the other way |
| `other_side` | true: the arm stands on the other side of the wall and grows away from it, against the direction; `point` stays on `face` |
| `fit_foot` | true: the foot reaches a curved or leaning wall everywhere across the width and the thickness; without it the foot is flat, as in snap fits saved before, and a strongly curved wall leaves a gap under its ends. The application writes it where the wall is not flat, for the other side and with a direction of its own |
| `rule` | a plastic rule before it: its clearance is the window's, and an arm (`thickness`) outside its walls is a warning |
| `mating_face` | a flat face `{"body", "face"}` of another body of the component, facing the catch and reached by it: the window the catch goes into is cut into that body |
| `window_through` | true: the window goes through the wall behind the face; else `catch_depth` and the clearance deep, from the face |
| `clearance` | round the catch on every side of the window: added on both sides of `catch_length` and of `width`, and to the depth; default the rule's, else 0 |

The foot is found by crossing lines along the arm with the body, a grid of
them over the foot (`core/model/src/features/plastic/foot.rs`,
`Kernel::segments_crossings`): the arm starts just below the lowest place
of the wall under it. The window's walls are the feature's faces
`side(c21)` … `side(c24)`, its bottom `end(…)`; a wall it splits gives
bodies of the feature's own. The feature changes both bodies.

Refused in words, the face painted where one is the cause: neither `hook`
nor `square_to`, or both; a `square_to` face that lies across the arm; a
wall too curved or too thin for the foot, which would come out on its
other side; a mating face that is not flat, is of the same body, does not
face the catch or lies where the catch does not meet it. The catch itself
must go into the face, inside the face's edges: a face parallel to the arm
lies less than `catch_depth` from it, and on a leaning or turned face some
part of the catch's triangle, across its `width`, passes through. A catch
that only touches the face is refused, and neither `clearance`, the rule's
nor `window_through` makes it longer. No body is changed then.

Tests: `core/model-tests/parts/src/snap_fit_6982_tests.rs` (mock kernel),
`foot.rs`'s own, `cli.snap_fit_6982` (`tools/cli/tests/snap_fit_6982.json`:
analytic volumes), `cli.snap_fit_8061` (where the catch meets its mating
face), `tools/ui-snap-fit-test.sh`.

### rest

```json
{"type": "rest", "body": "F10.b0", "face": "F10:top", "point": [430, 30, 3],
 "along": [1, 0, 0], "width": 10, "length": 20, "height": 4,
 "draft_angle": "2 deg", "thickness": 1, "rule": "F2"}
```

A pad centred on the point: round (`width` the diameter) or, with
`length`, a rectangle `length` along `along` (default the direction × X,
as a boss's first rib) and `width` across; `height` high, narrowing
by its draft (default the rule's, else none), solid or with `thickness` a
wall (thinner than half its width). Faces: its walls `side(c1)` …
`side(c4)` (round: `side(c1)`), its hollow's `side(c5)` … (`side(c2)`),
its top `end(…)`. Refused: a draft that closes it (or its wall) before its
top. It can be patterned and mirrored.

## Gears

A `gear` feature (`core/model/src/features/gear.rs` the definition and
its placement, `gear_profile.rs` the teeth, the kernel's `gear_sweep` and
`gear_cone` (`geometry/include/mitcad/geometry/gear.hpp`) the solids,
`gear_loft` a spiral bevel gear's and a throated worm wheel's,
`api/gears.rs` the query and the command) makes a gear with involute or
cycloidal teeth from parameters. The application's Gear panel makes them
([app/COMMANDS.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands)).
Placed by picked geometry: [Placement by picked
geometry](#placement-by-picked-geometry); on a shaft: [Seats on
shafts](#seats-on-shafts); made as a drive: [Gear Drive](#gear-drive).

Tests: `features::gear_profile`, `features::gear_profile::cycloid`
(cycloidal teeth meshing without interference),
`features::gear_profile::worm` (a worm and its wheel meshing without
interference, a throated wheel and its worm too at zero backlash in
planes across its face), `features::gear_profile::lantern` (a lantern
gear and its driver meshing without interference at zero backlash, the
flank the pins' radius from their path),
`features::gear_profile::hypocycloid` (a hypocycloid disc rolling in its
pins without interference at zero backlash, the outline the pins' radius
from their path, its pin ring clear of the lobes),
`features::gear_profile::spherical` (bevel pairs on the spherical involute
meshing without interference at zero backlash, spiral pairs of opposite
hands on every sphere, the sections' turn), `features::gear::tests` (a
worm's faces a quarter turn at most) and `features::gear_tests`,
`features::seat_tests` (seated on shafts), `tools/cli/tests/gears.json`
(spur gears) and a script per kind beside it, each in a small model:
`gears_helical`, `gears_internal`, `gears_rack`, `gears_bevel`,
`gears_bore` (bores, keyways, hubs, seats on shafts), `gears_cycloid`,
`gears_cycloid_internal`, `gears_worm` (a worm making its wheel),
`gears_crown`, `gears_lantern`, `gears_hypocycloid`, `gears_spiral_bevel`,
`gears_worm_throated`; `tools/cli/tests/gears_link.json`,
`tools/ui-gear-test.sh`, `tools/ui-gear-kinds-test.sh`.

### gear

```json
{"type": "gear", "kind": "helical", "plane": "xy", "center": [0, 0], "module": 2, "teeth": 20,
 "face_width": 10, "helix_angle": "20 deg", "backlash": 0.1,
 "bore": {"type": "plain", "diameter": 8}, "keyway": true, "hub": {"diameter": 20, "length": 8},
 "operation": "new_component"}
```

| Field | Value |
|---|---|
| `kind` | `spur`, `helical`, `herringbone`, `ring` (internal), `rack`, `bevel` (straight, or spiral with `spiral_angle`), `worm`, `worm_wheel`, `crown`, `lantern`, `hypocycloid_disc` |
| `plane`, `center` | where the gear's axis meets its plane (the plane's normal), in the plane's coordinates; a rack's start. Not with `mesh_with` |
| `at` | placed by picked geometry instead of `plane` and `center` ([The `at` placement](#the-at-placement)) |
| `angle` | turns the gear about its axis (tooth 1 centred on the plane's x axis without it; a rack about its start). Not with `mesh_with` |
| `module`, `teeth` | the normal module (mm) and the number of teeth (a whole number, at least 5; a rack's at least 1) |
| `pressure_angle` | the normal pressure angle, 20 degrees without it (10 to 35) |
| `face_width` | along the axis (a bevel gear's along its pitch cone, less than half its cone distance) |
| `helix_angle`, `left_handed` | helical and herringbone gears (needed), helical rings and racks (optional): up to 45 degrees, right-handed unless `left_handed` |
| `gap` | a herringbone gear's gap between its halves, a groove a quarter module below the roots |
| `rim` | a ring gear's rim outside its roots, a crown gear's disc below its roots (needed); a lantern gear's discs' thickness (a pin's diameter without it); a hypocycloid disc pair's pin ring's wall outside its pins (a pin's diameter without it; only with `pair`) |
| `height`, `length` | a rack's height from its back to its tips (needed), its length (at least, and without it, teeth times the pitch) |
| `shaft_angle`, `mate_teeth`, `pair` | a bevel gear's shaft angle (90 degrees), its mate's teeth (its own) and whether it makes the mate too; a worm's `pair` makes its wheel of `mate_teeth` (needed); a crown gear's `mate_teeth` are its pinion's (needed), its `pair` makes the pinion; a lantern gear's driver's `mate_teeth` are the lantern gear's pins (needed); a hypocycloid disc's `pair` makes its pin ring of its own |
| `backlash` | mm at the pitch circle: a tooth is thinner (a ring's space wider) by half of it, so two gears with the same value mesh with it (at most a quarter of the pitch); usually the [printed fit parameter](printing.md#printed-fit-parameters) `gear_backlash` |
| `profile_shift` | x in modules, away from the axis (-1 to 0.8; a ring's teeth outwards) |
| `bore` | `{"type": "plain", "diameter": d}` or `{"type": "thread", "thread": {"designation": "M8x1.25"}}` (the size's minor diameter, its tap drill; `standard` as a thread's): spur, helical, herringbone, bevel, worm, crown and lantern gears and hypocycloid discs, through the gear and its hub |
| `keyway` | a DIN 6885-1 (form A) keyway in a plain bore of 6 to 230 mm: the hub's width and depth for the bore's diameter, at the gear's `angle` |
| `hub` | `diameter` (optional: without it the bore plus a 2 mm wall all round, or half the root diameter without a bore, at least 4 mm), `length`: on the end face (a bevel gear's back) |
| `mesh_with` | `{"gear": "F3", "angle": <angle>, "position": <length>}`: in the plane of an earlier gear feature of the same component, at their mesh's centre distance in the direction `angle` from its centre (from its plane's x axis), or `position` along a rack from the middle of its teeth, turned so that the teeth engage; `toward` and a placed gear's mesh: [Meshes and belts from placed parts](#meshes-and-belts-from-placed-parts) |
| `seat` | on a shaft instead of `plane` and `center` ([Seats on shafts](#seats-on-shafts)): spur, helical, herringbone and single bevel gears, not with `mesh_with`; a gear meshing with a seated one lies in its plane. Without `bore` the bore is plain, the shaft's diameter plus `bore_clearance`, and follows the shaft; a `thread` bore stays the thread's; a plain `bore` of its own is refused on a body's shaft |
| `bore_clearance` | mm added to the shaft's diameter for a seated gear's plain bore (0 without it; a printed fit 0.2, say: the [printed fit parameter](printing.md#printed-fit-parameters) `shaft_bore_clearance`); only with `seat` or `at` and without `bore` |
| `tooth_form` | `involute` (without it) or `cycloid`: spur, helical, herringbone and ring gears and racks; not with `pressure_angle` or a `profile_shift` other than 0; `lantern`: a spur gear that drives a lantern gear, with `mate_teeth`, not with `pressure_angle` or a `profile_shift` other than 0; `spherical_involute`: a bevel gear's teeth on the spherical involute instead of Tredgold's approximation (a bevel gear's `involute`), not with a `profile_shift` other than 0 |
| `throated` | a throated (enveloping) worm wheel (`gear_profile::worm::Throated`): its `mate_teeth` its worm's starts (1 without them); a worm's with `pair` makes its wheel so. Its face width less than the worm's root diameter |
| `spiral_angle`, `left_handed` | a spiral bevel gear's spiral angle (0 up to less than 60 degrees; straight teeth without it) and its hand (right-handed unless `left_handed`, which a bevel gear takes only with a spiral angle); its teeth on the spherical involute, its pair's mate of the other hand, not with a `profile_shift` other than 0 |
| `addendum_rolling_diameter`, `dedendum_rolling_diameter` | a cycloid gear's rolling circles (mm, in the transverse section): the circle whose cycloid makes the addendum flanks and the one that makes the dedendum flanks; 7.5 modules each without them (the pitch radius of 15 teeth). Only with `tooth_form: cycloid` |
| `lead_angle` | a worm's and a worm wheel's lead angle (needed, 1 to 45 degrees). A worm's `module` is its axial module (its wheel's transverse module), its `teeth` its starts (1 to 8), its `face_width` its length along its axis; a wheel's helix angle is the lead angle, its hand (`left_handed`) its worm's |
| `mate_face_width` | a worm pair's wheel's face width (half the worm's outside diameter without it); a crown gear pair's pinion's (the crown's `face_width` and two modules without it) |
| `pin_diameter` | a lantern gear's pins' diameter and its driver's (the same; half the circular pitch, pi m / 2, without it); a hypocycloid disc's pins' (as a lantern gear's) |
| `eccentricity` | a hypocycloid disc's centre from its pin ring's (mm; 0.35 modules without it, less than half the module) |
| `output_holes`, `output_circle`, `output_pin_diameter` | a hypocycloid disc's output holes: their number (at least 2; none without it or with 0), the diameter of the circle of their centres and the output pins' diameter (each hole the pin and twice the eccentricity across); without them the circle 0.55 of the way out to a module inside the valleys and the pins leaving a hole 0.7 of the room there |
| `operation`, `participants` | as an extrusion's |
| `drive` | written by [Gear Drive](#gear-drive) on a drive's first gear: `def` (the drive's definition), `made` (the features it made), `roles` (each made feature's role, `Sun`, `Planet 2 Joint`, `Housing Bore 1`, …, by which `edit_gear_drive` keeps it), `contact_set` (its name or null). It changes nothing of the gear; `gear_drive` and `edit_gear_drive` read it |

Values are parameters: numbers in mm (radians for angles; `teeth`
unitless) or names and expressions.

- **Worms** (`kind: worm`, `worm_wheel`, `gear_profile/worm.rs`): the
  worm is an involute helicoid worm (ZI), a helical gear whose teeth are
  its starts z1 and whose helix angle is 90 degrees less the lead angle
  gamma: axial pitch pi m, lead z1 pi m, pitch diameter z1 m / tan(gamma),
  normal module m cos(gamma), the pressure angle the normal one, heights
  in the normal module (addendum 1, dedendum 1.25). Its section has
  involute flanks from the root to the tip circle and arcs between (the
  thread half the axial pitch thick at the pitch circle less half the
  backlash), swept along its axis by the lead, a quarter turn a step at
  most (faces `tip(k)`, `flank_a(k)`, `flank_b(k)`, `root(k)` in pieces,
  the caps `start` and `end`), so that a boolean with a wheel beside it,
  as the pair's interference check, meets only the faces near it.
  Refused in words: roots below the base circle (a lead angle too large
  for the starts), threads that come to a point or close their spaces.
  The wheel has plain-face teeth: an involute helical gear of the worm's
  normal module and pressure angle whose helix angle is the lead angle,
  of the worm's hand; the pair is a crossed helical pair at 90 degrees,
  in point contact without interference. A worm's `pair` makes its wheel
  beside it towards its plane's x axis, its middle plane through the
  worm's axis (its caps `wheel_start` and `wheel_end`). A throated
  (enveloping) wheel (`throated`, `gear_profile::worm::Throated`) wraps
  round its worm of `mate_teeth` starts: each plane of the wheel square to
  its axis meets the worm's thread along a curve the worm's turn moves
  along its axis as a rack, r2 per radian of the wheel, rolling on the
  wheel's pitch circle; the wheel's section there is what that rack
  leaves (each flank point where its normal passes through the pitch
  point, below them the path of the thread's tip edge), cut by the worm
  without backlash with its threads carried on to 1.25 normal modules
  beyond its pitch circle (the roots then clear the worm's tips as a plain
  wheel's do), thinner by half the backlash. Its tips lie on the throat,
  the torus about the worm's axis a quarter normal module outside the
  worm's roots (`throat_radius` r1 - m_n): in the middle plane a plain
  wheel's tip, higher towards the faces up to the outside diameter, the
  throat diameter and a normal module (the turned rim's edge: further out
  the throat would rise above where the teeth come to a point). 13
  sections from face to face are lofted (`gear_loft`); tooth 1 lies in
  the middle plane where a plain wheel's does, so a worm meets it as a
  plain wheel. The undercut of few teeth (the hob's sharp tip edge
  reaching below the line of action's end: 20 teeth at 20 degrees are
  undercut a little in the middle planes) is cut into the flank as a spur
  gear's is: the tip edge's path up to where it meets the flank. Refused
  in words: a face width of the worm's root diameter or more, an undercut
  that leaves no flank, teeth that come to a point; a worm of other starts
  than the wheel's.
- **Crown gears** (`kind: crown`, `gear_profile/crown.rs`): a face gear
  of `teeth` z2 for a straight spur pinion of `mate_teeth` z1 (fewer than
  z2) of the same `module` and `pressure_angle`, its axis crossing the
  crown's at 90 degrees in the crown's pitch plane. The crown's teeth are
  what the pinion leaves as the two turn together: in the pinion's
  transverse plane at c from the crown's axis they roll as a rack on a
  gear of rolling radius c z1 / z2, the contact on the line through that
  pitch point tangent to the pinion's base circle, and each contact point
  turned back by the crown's turn is a point of the crown's flank, an
  exact closed form (at the pitch radius m z2 / 2 the basic rack's flank;
  inwards steeper and the tooth wider, outwards leaning and narrowing to a
  point). Heights from the pitch plane: tips at 1 m, roots at -1.25 m;
  below where the pinion's tips end their contact the flank runs straight
  down. The teeth run `face_width` along the radius from the inner radius
  where the crown's tips meet the pinion's flanks just above its
  involute's start (its root fillet below), and must keep a top land of
  0.1 m at their outer end; refused in words: too long a face (with the
  longest one), a pinion whose undercut reaches where the teeth come to a
  point (about eight teeth or fewer at 20 degrees, whatever the ratio; a
  12-tooth pinion leaves room), as many teeth as the pinion. The gear is
  a disc of the teeth's outer radius, `rim` thick, its back on the plane,
  and on it each tooth lofted through planar sections square to its
  middle (about two a module, the flanks cubic B-splines within 1e-7 mm)
  and cut to its length by the cylinders of the inner and outer radius.
  Faces: `tip(k)`, `flank_a(k)` and `foot_a(k)` on the clockwise side of
  tooth k, `flank_b(k)`, `foot_b(k)` on the other, `toe` and `heel` (the
  teeth's inner and outer ends), `root`, `outside`, `back`. A bore and a
  hub (on the back) as a spur gear's, within a module of the teeth's inner
  end. Its `pair` makes the pinion over it along its plane's x axis (caps
  `pinion_start`, `pinion_end`), 2 m wider than the teeth are long unless
  `mate_face_width` is given.
- **Lantern gears** (`kind: lantern`, `tooth_form: lantern`,
  `gear_profile/lantern.rs`): a lantern gear has `teeth` z round pins of
  `pin_diameter` d on its pitch circle (radius R = m z / 2, a circular
  pitch pi m apart; the pins must not touch), `face_width` long between
  two discs `rim` thick and a module outside the pins: one disc from
  `-rim` to the plane, the other beyond the pins, the pins reaching into
  each disc to its middle (faces `pin(k)`, `disc_a`, `disc_b`, `end_a`,
  `face_a`, `face_b`, `end_b`). No pressure angle, profile shift or
  backlash; a bore and a hub (on the second disc's end) as a spur gear's,
  within a module of the pins' inside. Its driver is a spur gear with
  `tooth_form: lantern` for the lantern's pins (`mate_teeth`) and
  `pin_diameter`: as the pitch circles roll on each other, a pin's centre
  traces relative to the driver the epicycloid of the lantern's pitch
  circle rolling outside the driver's (radius r), and the driver's flank
  is the parallel curve of that epicycloid at d / 2 and half the
  backlash, the envelope of the pin's circles (a cubic B-spline within
  1e-7 mm). Near the pitch circle the epicycloid bends more tightly than
  the pin is round (its radius of curvature 4 R (r + R) / (r + 2 R)
  sin(r t / 2 R) at the line of centres' angle t is less than d / 2) and
  the parallel curve loops back: there the space is a slot of straight
  sides (`foot_a(k)`, `foot_b(k)`) d / 2 and half the backlash from its
  middle, down to roots (`root(k)`) a quarter module below the pin, and
  the flank (`flank_a(k)`, `flank_b(k)`) starts where the regular part of
  the parallel curve leaves the slot (the pin runs within micrometres of
  the slot's side before it). The teeth reach out to where they are a
  quarter module wide (`tip(k)`); a pin touches a tooth from the line of
  centres to its tip, which must last a pitch at least (the
  `contact_ratio`, refused in words below 1: more teeth, more pins or
  thinner pins). Either gear may drive. Refused in words: pins that
  touch, pins too thick for the driver's teeth (a tooth narrower than the
  top land at its root), fewer than 5 pins, a lantern gear's backlash,
  pressure angle or tooth form, lantern teeth on another kind than spur.
- **Hypocycloid discs** (`kind: hypocycloid_disc`,
  `gear_profile/hypocycloid.rs`): the disc of a cycloidal drive. It has
  `teeth` z lobes (at least 5) and rolls in N = z + 1 round pins of
  `pin_diameter` d on the pin circle (radius R = m N / 2, the pins a
  circular pitch pi m apart, as a lantern gear's of N pins), its centre the
  `eccentricity` e from the ring's. As its centre circles the ring's axis
  once the disc turns back by 1 / z of a turn, so its rolling circle
  (radius e z) rolls inside the ring's (e N), and relative to the disc a
  pin's centre traces the curtate epitrochoid R (cos t, sin t) - e (cos N t,
  sin N t). The outline is the parallel curve of that path inside it at
  d / 2 and half the backlash (cubic B-splines within 1e-7 mm: `flank_a(k)`
  from the valley before lobe k to its tip, `flank_b(k)` from its tip on;
  lobe 1's tip at the gear's `angle`; caps `start` and `end`), swept
  `face_width` along the axis; its tips lie at R + e - d / 2, its valleys
  at R - e - d / 2. Every pin touches the disc at once without backlash.
  `output_holes` (faces `hole(k)`, hole 1 on lobe 1's direction) take
  output pins on a part turning about the ring's axis; each hole is the
  output pin and 2 e across, so that the pin rolls round its inside as the
  disc runs. A bore and a hub (on the end face) stay inside the holes, or
  a module inside the valleys without them. Its `pair` makes a pin ring of
  its own (a second solid, as wide as the disc): its centre e from the
  disc's, back along the valley before lobe 1, which then faces pin 1; the
  pins' inner halves (`pin(k)`) stand out of its inside (`seat(k)`), which
  is the pin circle, or clear of the lobes by a quarter module where they
  reach past it, and its outside (`ring`, caps `ring_start`, `ring_end`)
  lies `rim` (a pin's diameter without it) outside the pins. Refused in
  words: an eccentricity of 0 or of half the module or more (the lobes
  would come to points), pins that touch, pins rounder than the path's
  tightest convex bend (the outline would cut into itself; the message
  gives the thickest pins), a pin ring whose pins the lobes pass by more
  than half a pin's radius, output holes that reach the lobes (a module
  inside the valleys), the centre or each other, a bore reaching the
  holes, a hub covering them, a tooth form, pressure angle, profile shift
  or helix angle, a rim without `pair`, eccentricity or output holes on
  another kind.
- **Cycloidal teeth** (`tooth_form: cycloid`, `gear_profile/cycloid.rs`):
  the flanks are what a point of a rolling circle traces rolling on the
  pitch circle. An external gear's addendum flank is the epicycloid of its
  addendum circle rolling outside the pitch circle, its dedendum flank the
  hypocycloid of its dedendum circle rolling inside; a ring gear's
  addendum flank (inside its pitch circle) the hypocycloid of its addendum
  circle, its dedendum flank the epicycloid of its dedendum circle; a
  rack's flanks the cycloids of its circles rolling on its reference line
  (the addendum circle on the tips' side). Heights as the involute teeth's
  (addendum 1 m, dedendum 1.25 m), a tooth half the pitch thick at the
  pitch circle less half the backlash, root and tip arcs (a rack's lines)
  without fillets; the flanks are cubic B-splines within 1e-7 mm. A
  dedendum circle of the pitch radius makes radial dedendum flanks, a
  smaller one flanks that spread towards the root, a larger one flanks
  that narrow. Refused in words: an addendum circle that does not reach
  the tips (at most 1 m across; a ring's dedendum circle its roots,
  1.25 m), a dedendum circle that does not fit between the root and the
  pitch circle, teeth that come to a point below their tips, spaces that
  close above the roots. Faces: `tip(k)`, `flank_a(k)` (the addendum
  flank) and `dedendum_a(k)` (the dedendum flank) on the clockwise side of
  tooth k, `flank_b(k)` and `dedendum_b(k)` on the other, `root(k)` after
  it.
- **Teeth:** the ISO 53 basic rack (profile A): addendum 1 m, dedendum
  1.25 m, root fillet 0.38 m (smaller where it does not fit). An external
  tooth is what that rack leaves rolling on the pitch circle: the flank is
  the involute of the base circle (a cubic B-spline within 1e-7 mm), the
  root the envelope of the rack's tip fillet, which also cuts the undercut
  of small tooth counts (below 17 at 20 degrees) into the flank. Helical
  teeth have the transverse rack's section (heights in the normal module)
  turned along the axis by the helix (a screw motion of the section's
  curves within about 1e-7 mm; the volume is the section's area times the
  width). An internal gear's space is an external tooth's shape with a
  circular root fillet, its tips at the base circle at least. A rack has
  straight flanks. A straight bevel gear follows Tredgold's approximation
  (ISO 23509 nomenclature): the virtual spur gear of z / cos(delta) teeth
  on the back cone, wrapped onto it, the teeth ruled to the apex and
  trimmed by the back and front cones; its pitch angle delta from the
  teeth, the mate's teeth and the shaft angle. With `tooth_form:
  spherical_involute` (`gear_profile/spherical.rs`) its teeth lie on the
  spherical involute of the base cone (sin delta_b = sin delta cos alpha),
  exact for a pair of the same pressure angle, the root the envelope of
  the tip fillet of the generating crown gear (the basic rack's heights,
  0.38 m fillet), which also cuts the undercut of few teeth; heights and
  sizes fall to the toe towards the apex. Without the field a bevel gear
  has Tredgold's form; the Gear panel writes it for a new one. A spiral
  bevel gear (`spiral_angle`) always has these teeth, turned about the
  axis along the face by tan(beta) ln(R / R_m) / sin(delta) at the
  distance R from the apex (R_m the mean cone distance, where the teeth
  are not turned), so that they run at the spiral angle beta to the pitch
  cone's generators everywhere (a logarithmic spiral on the developed
  pitch cone); its teeth are lofted through planar sections square to the
  axis (a section for every 0.05 radians the teeth turn, 4 to 41) and cut
  by the blank. A left-hand spiral turns counterclockwise from the toe to
  the heel seen from the apex; `pair` makes the mate of the other hand.
- **Faces:** tooth k (from 1, counter-clockwise about the axis) has
  `tip(k)`, `flank_a(k)` and `fillet_a(k)` on its clockwise side,
  `flank_b(k)` and `fillet_b(k)` on the other, `root(k)` after it (a
  rack's `root(0)` before its first tooth); the caps `start`, `end`, a
  herringbone gear's halves `#k` pieces; `rim`, `back`, `end_a`, `end_b`
  (a rack's back and ends), `back`, `front`, `back_cone`, `front_cone`
  (a bevel gear's), `bore`, `keyway_a`, `keyway_top`, `keyway_b`, `hub`,
  `hub_end`, `groove`.
- **Meshes:** the gears must share the module, the pressure angle and the
  helix angle; external helical gears have opposite hands, a ring and its
  pinion or a rack and its pinion the same. The centre distance takes the
  profile shifts' working pressure angle; a rack's reference line lies
  r + x m from its pinion's axis. A bevel gear meshes only through `pair`;
  two rings or two racks do not mesh. Cycloidal teeth mesh only with
  cycloidal teeth, without the pressure angle, when each gear's addendum
  circle is the other's dedendum circle (the circle rolls on both pitch
  circles and traces both flanks); the centre distance is the pitch
  radii's sum (a ring's: their difference, the pitch diameters then at
  least the pinion's two circles' diameters apart, or its tips foul the
  ring's). A worm meshes only with a worm wheel of its module, pressure
  angle, lead angle and hand, at 90 degrees and r1 + r2: a worm meshing a
  wheel lies in the wheel's middle plane in the direction
  `mesh_with.angle` from its axis, its length's middle on the line of
  centres, its frame's x axis towards the wheel; a wheel meshing a worm
  lies in the direction `mesh_with.angle` from the worm's axis (from its
  plane's x axis), its middle plane through the worm's axis; each turned
  so that the wheel's tooth lies in a space between the threads. They are
  placed by their mesh alone (not by `at`), and `link_gears` couples them
  by their teeth. Gear Pair does not make them (their axes cross). A crown
  gear meshes only with a spur gear of its module, pressure angle and
  pinion teeth, without profile shift and with involute teeth: a pinion
  meshing a crown gear lies along the crown's radius in the direction
  `mesh_with.angle`, its axis its pitch radius above the crown's pitch
  plane, its face centred on the crown's teeth, its frame's x axis
  towards the crown's back; a crown gear meshing a pinion lies in the
  direction `mesh_with.angle` about the pinion's axis (from its plane's x
  axis), its axis crossing the pinion's under the middle of the pinion's
  face, its frame's x axis along the pinion's axis; each turned so that
  the crown's tooth lies in the pinion's space. They too are placed by
  their mesh alone; Gear Pair makes crown pairs by its `kind: crown`
  ([Gear Pair](#gear-pair)). A lantern gear meshes only with a spur gear
  with lantern teeth made for its module, pins and pin diameter, on
  parallel axes as external gears do, r + R apart; the driver is no wider
  than the pins are long between the discs, and its tips stay outside the
  lantern's bore (and its keyway's depth). Placed by `at` and turned by
  the mesh, a driver not between the discs along the axes warns (`the
  driver does not lie between the lantern gear's discs along their axes:
  its teeth run into a disc`). Gear Pair makes lantern pairs (`tooth_form:
  lantern`). A hypocycloid disc meshes only with a lantern gear of its
  module, its lobes and one more as pins and its pin diameter, its pins at
  least as long between the discs as the disc is wide, and not when the
  disc makes its own pin ring: a disc meshing a lantern gear lies the
  eccentricity from the lantern's centre in the direction
  `mesh_with.angle`, a lantern gear meshing a disc the eccentricity from
  the disc's centre in that direction, in the mate's plane; each turned so
  that the lobes lie between the pins (the disc turned back by the
  direction's angle from pin 1 over z, a valley facing pin 1 when its
  centre lies towards it). Their `centre_distance` is the eccentricity,
  their `ratio` the disc's lobes (the drive's reduction: the input's turns
  to one of the disc in fixed pins). They are placed by their mesh alone,
  `link_gears` does not link them (the disc's centre circles the ring's
  axis), and Gear Pair does not make them. A gear's result keeps its
  frame as the mount `gear` (x, y and the axis as columns).
- **Joints and links:** gears made as components (`new_component`) turn
  on joints of their occurrences; `link_gears` couples two meshed gears'
  joints.

The `.f3d` and `.solidcraft` imports can map their files' gears onto the
definition; it is kept in the design file as it is.

| Query | Fields | Result |
|---|---|---|
| `gear_values` | `uid` (a gear feature) or `def` (a definition as `add_feature` takes it, without `type`; [printed fit parameters](printing.md#printed-fit-parameters) named in it are evaluated at their defaults) | `kind`, `module`, `teeth`, `transverse_module`, `pressure_angle`, `circular_pitch`; `bore_diameter` (given, or a seated or placed gear's from its shaft at the timeline marker, with `shaft_diameter` and the `seat` as `seat_frame` gives it); `hub_diameter` (given or worked out) and `computed` (`["hub_diameter"]` when worked out); `pitch_diameter`, `base_diameter`, `outside_diameter`, `root_diameter`, `tooth_thickness` (at the pitch circle), `undercut`, `form_diameter` (where the involute starts), `helix_angle`, `lead` (external gears); a ring's `inside_diameter`, `space_width`; a rack's `pitch_line_length`, `length`; a bevel gear's `pitch_angle`, `cone_distance`, `virtual_teeth`, `mate_teeth`, `mate_pitch_angle`, `shaft_angle`, `ratio` (its mate's teeth to its own), `mean_cone_distance`, `tooth_form` (`spherical_involute` for such teeth and a spiral bevel gear's), a spiral bevel gear's `spiral_angle` and `hand` (`left` or `right`), `outside_diameter` where its tips meet the back cone; cycloidal teeth's `tooth_form`, `addendum_rolling_diameter` and `dedendum_rolling_diameter` (listed in `computed` when worked out), without `pressure_angle`, `base_diameter`, `undercut` and `form_diameter`; a worm's `module` (axial), `normal_module`, `axial_pitch` (also `circular_pitch`), `starts`, `lead`, `lead_angle`, `diameter_factor`, `thread_thickness` (axial, at the pitch circle), with its pair `mate_teeth`, `mate_pitch_diameter`, `mate_outside_diameter`, `mate_face_width` (in `computed` when worked out), `centre_distance` and `ratio`; a worm wheel's `module` (transverse), `normal_module`, `lead_angle` and `helix_angle` (both the lead angle); a throated one's `throated`, `worm_starts`, `throat_diameter` (its tips in the middle plane), `outside_diameter` (at its faces), `root_diameter` (in the middle plane), `throat_radius` and `centre_distance` (its worm's), without `base_diameter`, `undercut` and `form_diameter`; a crown gear's `pitch_diameter`, `tooth_thickness`, `inside_diameter` and `outside_diameter` (the teeth's ends), `max_face_width` (the longest its pinion allows), `height` (its back to its tips), `mate_teeth`, `mate_pitch_diameter`, `mate_outside_diameter`, `mate_axis_height` (the pinion's axis above its back), `ratio`, with its pair `mate_face_width` (in `computed` when worked out), without `transverse_module`; a lantern gear's `pins`, `pitch_diameter` (the pins' circle), `pin_diameter`, `inside_diameter` (inside the pins), `outside_diameter` (the discs'), `rim` (the discs' thickness), `length` (its pins and discs along the axis), `pin_diameter` and `rim` in `computed` when worked out, without `transverse_module` and `pressure_angle`; a lantern gear's driver's `tooth_form`, `pitch_diameter`, `outside_diameter`, `root_diameter`, `tooth_thickness` (at the pitch circle), `mate_teeth` (the pins), `mate_pitch_diameter`, `pin_diameter` (in `computed` when worked out), `contact_ratio` (in pitches), without `transverse_module` and `pressure_angle`; a hypocycloid disc's `lobes` (also `teeth`), `pins`, `pin_circle_diameter`, `pin_diameter`, `eccentricity`, `outside_diameter` (its tips'), `root_diameter` (its valleys'), `ratio` (its lobes), with output holes `output_holes`, `output_circle_diameter`, `output_pin_diameter` and `output_hole_diameter`, with its pair `centre_distance` (the eccentricity), `rim` (the ring's wall), `mate_outside_diameter` and `mate_inside_diameter` (the pin ring's), `pin_diameter`, `eccentricity`, `output_circle_diameter`, `output_pin_diameter` and `rim` in `computed` when worked out, without `transverse_module` and `pressure_angle`; `section_area` (the transverse section's, without bore and hub); with `mesh_with` `centre_distance` (a crown gear's mesh: `pitch_plane_distance`, the pinion's axis from the crown's pitch plane), `mate`, `ratio`, `pitch_radii`; `error` when the values make no gear |
| `gear_link` | `gear` | `command`: the `add_motion_link` `link_gears` would run, or `reason` why it cannot |

| Command | Fields | Result |
|---|---|---|
| `link_gears` | `gear` (a gear with `mesh_with`), `name` (optional) | as `add_motion_link`: a motion link between the joints the two gears' components' occurrences turn on (a rack's slides on), the mate's joint driving: `gear` (`internal` with a ring) by their pitch radii, or `rack_pinion` by the pinion's; `reverse` when a joint's axis runs against its gear's. Refused when a gear has no such joint, a joint's axis is not along its gear's, or the two are linked already, and for a hypocycloid disc and its pin ring (the disc's centre circles the ring's axis, which no joint's turn follows) |

## Pulleys

A `pulley` feature (`core/model/src/features/pulley.rs` the definition,
its placement and the belt, `pulley_profile.rs` the grooves, the kernel's
`gear_sweep` the solids, `api/pulleys.rs` the query) makes a timing belt
pulley, a smooth idler or a toothed idler from parameters. The
application's Pulley panel makes them
([app/COMMANDS.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands)).
Placed by picked geometry: [Placement by picked
geometry](#placement-by-picked-geometry); on a shaft: [Seats on
shafts](#seats-on-shafts); a pair for a belt: [Belt Drive](#belt-drive).
Tests: `features::pulley_profile` and `features::pulley_tests`,
`features::seat_tests` (seated on shafts), `tools/cli/tests/pulleys.json`,
`tools/ui-pulley-test.sh`.

### pulley

```json
{"type": "pulley", "kind": "toothed", "profile": "gt2_2mm", "plane": "xy", "center": [0, 0],
 "angle": 0, "teeth": 20, "belt_width": 6, "clearance": 1, "pitch_correction": 0,
 "flanges": {"sides": "both", "diameter": 18, "thickness": 1},
 "hub": {"diameter": 16, "length": 7},
 "bore": {"type": "plain", "diameter": 5}, "keyway": false,
 "set_screws": {"count": 2, "thread": {"designation": "M3x0.5"}, "position": 3.5},
 "operation": "new_component"}
```

| Field | Value |
|---|---|
| `kind` | `toothed` (a pulley), `idler` (smooth, for the belt's back or as a tensioner), `toothed_idler` (teeth on a bearing bore) |
| `profile` | `gt2_2mm`, `gt2_3mm`, `htd_3m`, `htd_5m`, `t5`, `xl`: needed with teeth; optional for an `idler` (the belt's pitch, and the check that two pulleys share a belt) |
| `plane`, `center` | where the axis meets its plane (the plane's normal), in the plane's coordinates. Not with `belt_with` |
| `at` | placed by picked geometry instead of `plane` and `center` ([The `at` placement](#the-at-placement)) |
| `angle` | turns the pulley about its axis: tooth 1 is centred on the plane's x axis without it; the keyway and the first set screw lie in this direction. Not with `belt_with` (refused: `belt_with.angle` places the pulley, its teeth then start on that plane's x axis) |
| `teeth` | the toothed kinds' number of teeth: whole, from the profile's minimum (12 for HTD 5M, 10 for the others) to 1000 |
| `diameter` | an `idler`'s running diameter (instead of `teeth`) |
| `belt_width`, `clearance` | mm; the toothed (running) width is `belt_width + clearance`, the clearance 1 mm without it |
| `pitch_correction` | mm added to the outside diameter (a pitch-diameter correction, e.g. for backlash), at most a quarter of the pitch either way; 0 without it. The belt's values keep the nominal pitch diameter |
| `flanges` | `sides` (`none`, `one`, `both`; `both` without it), `diameter` (more than the outside diameter; optional: without it the outside diameter plus, all round, the profile's groove depth and 1 mm, MitCad's default; the outside diameter plus 2 mm without a profile), `thickness`. One flange lies on the plane's side, away from the hub |
| `hub` | `diameter` (optional: without it the bore (a seated pulley's too) plus a wall all round of 2 mm, or of a set screw's tap drill when that is more; half the root diameter without a bore, at least two walls), `length`: after the toothed part and the second flange, away from the plane |
| `bore` | `{"type": "plain", "diameter": d}` or `{"type": "thread", "thread": {"designation": "M8x1.25"}}` (the size's minor diameter, its tap drill), through the whole pulley; it stays 0.5 mm inside the groove bottoms (an idler's running face) with its keyway |
| `keyway` | a DIN 6885-1 (form A) keyway in a plain bore of 6 to 230 mm, at the pulley's `angle` |
| `set_screws` | `count` (1 to 4, 90 degrees apart from `angle`), `thread` (a tap drill of that size, radial from the axis through the hub; listed as cosmetic threads by `threads`), `position` (mm from the hub's outer end along the axis; the hub's middle without it). Needs a hub |
| `belt_with` | `{"pulley": "F3", "center_distance": 80, "angle": <angle>}`: in the plane of an earlier pulley feature of the same component, at `center_distance` from its centre in the direction `angle` (from its plane's x axis; 0 without it), for one belt round both. The two share the belt profile (an idler without one takes the other's); their pitch circles must not overlap. A pulley placed on its own shaft has a [belt check](#belt-drive) instead |
| `belt_check` | `{"pulley": "F3"}`: the belt with an earlier pulley feature checked, kept with the definition ([Belt Drive](#belt-drive)); it places nothing and changes no geometry |
| `seat` | on a shaft instead of `plane` and `center` ([Seats on shafts](#seats-on-shafts)): the pulley's plane (where its first flange starts) at the seat's offset along the shaft, running along the shaft from it; not with `belt_with` (a pulley running with a seated one lies in its plane). Without `bore` the bore is plain, the shaft's diameter plus `bore_clearance`, and follows the shaft (a `keyway` in it too); a `thread` bore stays the thread's; a plain `bore` of its own is refused on a body's shaft |
| `bore_clearance` | mm added to the shaft's diameter for a seated pulley's plain bore (0 without it; a printed fit 0.2, say: the [printed fit parameter](printing.md#printed-fit-parameters) `shaft_bore_clearance`); only with `seat` or `at` and without `bore` |
| `operation`, `participants` | as an extrusion's |

Values are parameters: numbers in mm (radians for angles; `teeth` and
`set_screws.count` unitless) or names and expressions, as for gears.

- **Diameters:** the pitch diameter is z p / pi (the belt's pitch line);
  the outside diameter is the pitch diameter less twice the profile's
  pitch line offset (PLD), plus `pitch_correction`; the root diameter is
  the outside diameter less twice the groove's depth.

  | Profile | Pitch | PLD | Groove |
  |---|---|---|---|
  | `gt2_2mm` | 2 mm | 0.254 | round: 0.764 deep, 1.494 wide, bottom radius 0.555, tip radius 0.15 |
  | `gt2_3mm` | 3 mm | 0.381 | round: 1.169 deep, 2.31 wide, bottom radius 0.85, tip radius 0.25 |
  | `htd_3m` | 3 mm | 0.381 | round: 1.289 deep, 2.27 wide, bottom radius 0.86, tip radius 0.3 |
  | `htd_5m` | 5 mm | 0.5715 | round: 2.199 deep, 3.781 wide, bottom radius 1.49, tip radius 0.43 |
  | `t5` | 5 mm | 0.425 | straight-sided: 1.75 at the bottom, 1.25 deep, 50 degrees, bottom radius 0.4, tip radius 0.6 |
  | `xl` | 5.08 mm | 0.254 | straight-sided: 1.32 at the bottom, 1.65 deep, 50 degrees, bottom radius 0.41, tip radius 0.64 |

- **Grooves:** our own construction around the published belt
  dimensions (the sources per profile are in `pulley_profile.rs`); one
  fixed groove per profile, not generated by the belt's motion. A round
  groove has a bottom arc centred on its axis and straight flanks tangent
  to it through the corners its width and depth give; a straight-sided
  groove a flat bottom with fillets and flanks at half its included
  angle; both have tip fillets tangent to the flanks and the outside
  circle. Too few teeth for a groove's width leave no land and are
  refused.
- **Faces:** tooth k (from 1, counter-clockwise about the axis) has
  `tip(k)` (its land on the outside circle), `tip_fillet_a(k)`,
  `flank_a(k)` and `root_fillet_a(k)` (straight-sided grooves) on its
  clockwise side, `tip_fillet_b(k)`, `flank_b(k)`, `root_fillet_b(k)` on
  the other, `root(k)` the groove bottom after it; an idler's `running`;
  the caps `start`, `end`; `flange_a`, `flange_a_end`, `flange_a_inner`,
  `flange_b`, `flange_b_inner`, `flange_b_end`; `hub`, `hub_start`,
  `hub_end`; `bore`, `keyway_a`, `keyway_top`, `keyway_b`; `set_screw(k)`.
- **Mount frame:** the result keeps its frame as the mount `bore` (x, y
  and the axis as columns, the origin on the axis on its plane), as a
  library pulley's: joints and joint origins take it as
  `{"mount": "F3:mount(bore)"}` (a plane, the axis or its origin); a
  joint origin there with a `mount` (kind `hole`) is a mount frame of the
  design for Place Part ([Mount frames](linked-designs.md#mount-frames)).
- **Belts:** the open belt round two pulleys of pitch radii R and r (an
  idler's running radius), C apart: L = 2 C cos(t) + pi (R + r) +
  2 t (R - r), sin(t) = (R - r) / C. It wraps pi - 2 t of the smaller
  pulley and pi + 2 t of the larger. A belt body is not made.

| Query | Fields | Result |
|---|---|---|
| `pulley_values` | `uid` (a pulley feature) or `def` (a definition as `add_feature` takes it, without `type`; [printed fit parameters](printing.md#printed-fit-parameters) named in it are evaluated at their defaults); `belt_lengths` (optional: catalogue belt lengths in mm) | `kind`, `tooth_width` (the toothed width), `length` (along the axis); `bore_diameter` (given, or a seated or placed pulley's from its shaft at the timeline marker, with `shaft_diameter` and the `seat` as `seat_frame` gives it); `flange_diameter` and `hub_diameter` (given or worked out, with flanges and a hub) and `computed` (those worked out, so that a panel shows them as computed until one is typed); with a profile `profile`, `pitch`, `pitch_line_offset`, `min_teeth`; the toothed kinds' `teeth`, `pitch_diameter`, `outside_diameter`, `root_diameter`; an idler's `diameter` (and `outside_diameter`); `section_area` (the toothed or running section's, without bore and flanges); with `belt_with` `center_distance`, `mate` (the other pulley's uid), `belt_length` (the belt's pitch length), `wrap_angles` (on the smaller and the larger pulley), `belt_teeth` (belt_length / pitch, with a profile), `teeth_in_mesh` (whole teeth on the smaller toothed pulley), `catalogue_length` (the nearest of `belt_lengths`, only when given); with a kept `belt_check` (by `uid`, as built) `belt_check`: `belt_check`'s answer for the two pulleys with `pulley`, or `{"pulley", "error"}` when the check cannot be made (not built, other components, not parallel, no shared belt), its catalogue `belt_lengths` of the query, else the library's or whole teeth as `belt_drive`'s; `error` when the values make no pulley or no belt |

## Seats on shafts

A part that sits on a round shaft or in a round hole is placed by it
instead of by a plane and a centre (`core/model/src/features/seat.rs`
the definition and its one resolver, `api/seats.rs` the query): a
[pulley](#pulley), a [gear](#gear) with a bore, and a [printable
bearing](printing.md#printable-bearings) take a `seat`, and the
application's panels take it with the same inputs (Shaft, Offset, Flip,
Bore Clearance; `app/commands/SeatInputs.hpp`).

```json
{"type": "pulley", "kind": "toothed", "profile": "gt2_2mm", "teeth": 20, "belt_width": 6,
 "seat": {"shaft": {"body": "F2.b0", "face": "F2:side(c1)"}, "offset": 3, "flip": false,
          "near": [4, 0, 28], "link": {"source": "O1", "target": ""}},
 "bore_clearance": 0.2, "operation": "new_body"}
```

| Field | Value |
|---|---|
| `shaft` | a circular edge (a shaft's end edge, a hole's rim) or a cylindrical face (a shaft's side, a hole's wall) of a body. An edge must end a cylindrical face of its radius on its axis; another edge or face of a body is refused with its name. Or an axis on its own, with the rules of `at`'s `axis` ([The `at` placement](#the-at-placement)): an origin or construction axis, a sketch line, circle or arc, a fixed axis or a mount frame's axis; it has no diameter, so a pulley's or gear's bore stays its own and a plain `bore` is allowed, and it takes no `link` (`an axis of its own takes no link: only a body's shaft is another component's`) |
| `link` | the shaft's body is another component's (a BUILD shaft, a library part): the occurrence link `{"source": <path to the shaft's component>, "target": <path the feature's component is seen at>}` as a sweep's `body_links` take it ([Geometry of other components](sketch-projections.md#geometry-of-other-components)); the shaft is read in its component and moved by the placements at the feature's point of the timeline, so the part follows when the shaft's occurrence moves |
| `offset` | mm along the axis from the end measured from; 0 without it. A parameter |
| `flip` | measured from the shaft's other end, the part facing back along the shaft |
| `near` | where a face was picked (mm, in the coordinates of the shaft's component, as a pick gives it): the end of the face nearer it is the end measured from, wherever the shaft's occurrence moves; the face's low end along its axis without it. An edge is its own end |

- **The seat:** the end measured from (the picked edge, or the face's end
  nearer `near`; `flip` the other end of the cylindrical face), the axis
  from that end into the shaft (into the hole), the origin `offset` along
  it and the shaft's (hole's) diameter. The part's plane goes through the
  origin normal to the axis (its x axis as a plane's without one:
  [References to geometry](core.md#references-to-geometry)) and the part runs
  along the axis from it: a pulley at offset 0 starts at the shaft's end
  and runs along the shaft; flipped it starts at the other end and runs
  back. A hole picked at its rim gives the axis into the hole: a part at
  offset `depth` sits `depth` below the face, flush at 0.
- **Bores:** a seated pulley or gear without `bore` has a plain bore of
  the shaft's diameter plus `bore_clearance` (a keyway goes into it); it
  follows the shaft's diameter. The wall rules of a too large bore apply
  to it (a pulley's 0.5 mm to the groove bottoms, a gear's module to its
  roots). A threaded bore stays its thread's tap drill.
- **Belts and meshes:** a pulley or gear on a shaft can be the first of a
  belt pair (`belt_with`) or a mesh (`mesh_with`): the second lies in its
  plane. The second is not seated itself.
- **Recompute:** the seat reads the shaft's body (and, with `link`, the
  occurrences' placements); a shaft made thicker, longer or moved
  rebuilds the part, and a shaft face or edge that no longer resolves
  fails it with the reason (`seat: …`).
- **Copies, moves and reparents** carry the seat's link like a sweep's
  `body_links`; the occurrences a feature refers to and the design policy
  see it.

| Query | Fields | Result |
|---|---|---|
| `seat_frame` | `seat` (as a feature takes it), `component` (the seated feature's; the active one without it) | where the seat puts a part at the timeline marker, in that component's coordinates: `origin`, `axis` (unit, into the shaft or hole), `end` (the end measured from), `diameter` (null on an axis on its own), `length` (the cylindrical face's along the axis), `hole` (a hole's wall); an error when the shaft is not round or does not resolve |

`pulley_values` and `gear_values` resolve a definition's seat the same way
(`bore_diameter`, `shaft_diameter`, `seat`). Tests: `features::seat`
(the frame), `features::seat_tests` (pulleys and gears on the mock
kernel), `tools/cli/tests/pulleys.json`, `tools/cli/tests/gears_bore.json`,
`tools/ui-pulley-test.sh`, `tools/ui-gear-test.sh`.

## Placement by picked geometry

A part is placed by what the user picks in the view: a shaft or an axis,
a point, or a point on a face measured from two of its edges
(`core/model/src/features/place_at.rs` the definition and its one
resolver, `features/drives.rs` the Gear Pair and Belt Drive arithmetic,
`api/drives.rs` the queries and commands below). The placement is kept
as references (topological names, sketch entity ids, construction
features), never as coordinates, so the part follows when the geometry it
was placed by moves. Relations between parts (a gear meshing with
another, a belt round two pulleys) come after the parts: Gear Pair and
Belt Drive work from two placements and a ratio.

Tests: `features::place_at` (the frames of the three forms, offsets from
two lines, flip, align and angle), `features::place_at_tests` (pulleys,
gears, coils and holes placed by a shaft, an origin or construction
axis, a sketch point and an origin plane's offsets on the mock kernel;
the part following a longer shaft and a moved sketch plane; the plane
and centre, seat and mesh forms building as they are; a gear turned by its
mesh on its own axis; the warnings of axes pointing opposite ways; the
pairs on a shaft in another component's occurrence), `features::drives`
(Belt Drive meeting the ratio first; the Gear Pair candidates: an exact,
a profile shift and a helix case, undercut flagged and shifted out; the
Belt Drive candidates, their sizes, travel and the library's belts,
checked against the parts library's file; a huge `max_teeth` stopping
where the pulleys no longer fit), `api::drives` (the queries, the axial
warning, a belt check kept with a pulley, an absurd `max_teeth`
refused).

### The `at` placement

[Pulleys](#pulley), [gears](#gear), [printable
bearings](printing.md#printable-bearings), [coils](sweeps-surfaces.md#coil) and the primitives
[box, cylinder, cone, sphere and torus](solid-features.md#box-cylinder-cone-sphere-torus) take
`at` instead of `plane` and `center` (a box's `corner`); a
[hole](#hole) takes it as its placement `{"type": "at", "at": {...}}`.
The other forms (`plane` and `center`, `seat`, `belt_with`, `mesh_with`,
the hole's placements) stay as they are.

```json
{"type": "pulley", "kind": "toothed", "profile": "gt2_2mm", "teeth": 20, "belt_width": 6,
 "at": {"axis": {"body": "F2.b0", "face": "F2:side(c1)"}, "offset": 3, "near": [4, 0, 28]},
 "bore_clearance": 0.2, "operation": "new_component"}
{"type": "gear", "kind": "spur", "module": 1, "teeth": 30, "face_width": 8,
 "at": {"axis": "F5", "offset": 10, "angle": "4 deg"}, "bore": {"type": "plain", "diameter": 8},
 "operation": "new_component"}
{"type": "cylinder", "diameter": 10, "height": 20, "operation": "join",
 "at": {"point": {"sketch": "F1", "point": "p3"}}}
{"type": "box", "length": 30, "width": 20, "height": 10, "operation": "new_body",
 "at": {"face": {"body": "F2.b0", "face": "F2:end(r{c5})"},
        "edge1": {"body": "F2.b0", "edge": "E{...}"}, "offset1": 12,
        "edge2": {"body": "F2.b0", "edge": "E{...}"}, "offset2": 8,
        "align": {"body": "F2.b0", "edge": "E{...}"}}}
{"type": "hole", "placement": {"type": "at", "at": {"face": "xy", "offset1": 20, "offset2": 15}},
 "diameter": 6, "extent": {"type": "through_all"}}
```

`at` is one of three forms, by the field it has: `axis`, `point` or
`face`.

| Field | Value |
|---|---|
| `axis` | **On an axis.** A shaft or a hole: a circular edge or a cylindrical face of a body, resolved as a [seat](#seats-on-shafts) is (the end measured from, the axis into the shaft or hole, its diameter). Or an axis on its own: an origin axis (`"x"`, `"y"`, `"z"`), a construction axis (`"F5"`), a sketch line, a sketch circle or arc (the axis through its centre normal to the sketch), a fixed axis; the part is measured from the axis's origin point (a construction axis's origin, a line's start) along its direction, and the axis has no diameter |
| `point` | **At a point.** A sketch point (`{"sketch": "F1", "point": "p3"}`), a sketch circle's or arc's centre (`{"sketch": "F1", "curve": "c4"}`), a vertex, a construction point (`"F6"`), the origin (`"origin"`) or a circular edge (its centre). The axis is the normal of the point's sketch, a circular edge's axis, or the normal of `plane` |
| `plane` | with `point` only: an origin plane, a construction plane or a planar face whose normal is the axis (outward for a face) and whose frame gives the x axis. Needed for a vertex, a construction point and the origin; it overrides a sketch's or an edge's own |
| `face` | **On a face.** A planar face of a body, an origin plane or a construction plane: the point lies in its plane, the axis is its normal (a face's outward normal) |
| `edge1`, `offset1`, `edge2`, `offset2` | with `face`: two lines (straight edges, sketch lines, origin or construction axes; not parallel to each other, not along the normal) and the point's distances from them in the face's plane, mm (values, signed: negative on the other side). The positive side of each line is the side of the face's middle on a body face, the side of `near` on a plane (needed there). Without the edges, on an origin plane only: `offset1` along the plane's x axis and `offset2` along its y axis from the origin (the origin axes are the references) |
| `near` | where the pick was, mm, in the feature's component's coordinates: on an axis that is a cylindrical face, the end nearer it is the end measured from (as a seat's `near`); on a plane (not a body face) with edges, the side of each line it lies on is the positive side |
| `offset` | mm along the axis (a value): from the end measured from (`axis`), from the point (`point`, `face`); 0 without it |
| `flip` | the axis turned round: `axis` measures from the other end of the shaft and runs back (as a seat's `flip`); `point` and `face` put the part on the other side (a face: into it) |
| `angle` | turns the part about its axis (a value, radians), after `align` |
| `align` | a line (a straight edge, a sketch line, an origin or construction axis): the part's x axis along its direction, put square to the axis; or a planar face (a shaft's flat; also an origin or construction plane): the x axis along its normal (a face's outward), put square to the axis, so that a set screw or a keyway turns to the flat. Refused when the line runs along the axis, or the face lies square to it (`the face to align to lies square to the placement's axis`) |
| `align_side` | with `align`: a direction (`[x, y, z]`) the part's y axis points toward; a line's own direction is reversed where its y would point away, so that a part placed from a face's far edge grows into the face. Without it a line is taken as it runs. Refused without `align` |

- **The frame.** Every form resolves into a frame: its origin (the point
  the part is placed at), its normal (the part's axis) and its x axis.
  `axis`: a seat's frame, x as a plane's without one ([References to
  geometry](core.md#references-to-geometry)); `point`: the frame of the point's
  sketch (or of `plane`) moved to the point, an edge's x as a plane's
  without one; `face`: the face's plane frame moved to the point. Then
  `flip`, `offset`, `align` and `angle` in that order. A part runs along
  the normal from the origin as it runs from its plane without `at` (a
  pulley's first flange, a gear's teeth, a box's height, a coil's
  turns): the frame is the plane, its origin the centre (a box's
  corner).
- **Bores.** On a shaft or in a hole (`axis` on a body's face or edge) a
  pulley or gear without `bore` has the plain bore of the shaft's
  diameter plus `bore_clearance`, following the shaft, and a bearing
  without a size takes the size that fits ([Seats on
  shafts](#seats-on-shafts)). A `bore` given is kept (also a plain one,
  which a `seat` on a body's shaft refuses). An axis on its own, a point
  and a face have no diameter: the part keeps the bore it is given (none
  without one), and a bearing needs its `size` or dimensions.
- **Holes.** One hole at the frame's origin: along the axis into the
  shaft or hole for `axis`, against the normal (into the face) for
  `point` and `face`; the hole's own `flip` turns it round.
- **What it takes.** `at` is refused together with `plane`, a `center`
  or `corner` other than the origin, `seat`, `belt_with` and a bearing's
  `groove`. A gear's `mesh_with` goes with it ([Meshes and belts from
  placed parts](#meshes-and-belts-from-placed-parts)). A rack keeps its
  plane and centre (`at` refused); so does a bevel `pair`. The
  references are of the feature's own component: a shaft of another
  component (a BUILD shaft, a library part) is a `seat` with its `link`.
- **Recompute.** The placement reads what it refers to: a shaft made
  longer, a sketch moved, a face or an edge moved, an offset edited
  rebuild the part where its references now are; a reference that no
  longer resolves fails the feature with the reason (`at: ...`).
- **Values.** `offset`, `offset1`, `offset2` and `angle` are values
  (parameters, as a feature's other fields): slots `at.offset`,
  `at.offset1`, `at.offset2`, `at.angle` (a hole's `placement.at.…`).
- `gear_values` and `pulley_values` give a placed part's bore from its
  `at` as from a seat (`shaft_diameter`, `seat` for an axis form), and
  `bearing_values` its fitting size.

| Query | Fields | Result |
|---|---|---|
| `place_frame` | `at` (as a feature takes it) | where the placement puts a part at the timeline marker: `origin`, `x_axis`, `y_axis`, `axis` (the normal); with an `axis` form also `seat` (as `seat_frame` gives it; `diameter` null on an axis on its own); an error with the reason when a reference does not resolve. A construction point offset from a face takes its base from the same face form (`origin`) and its normal (`axis`) ([construction-measure.md](construction-measure.md), "Construction points offset from a face and at coordinates") |

### Meshes and belts from placed parts

- **`mesh_with` on a placed gear.** A gear with `at` and `mesh_with` lies
  where its placement puts it; `mesh_with` only turns it so that its teeth
  engage the other gear's (the direction between the two axes takes the
  place of `mesh_with.angle`, which it refuses, as it refuses the gear's
  own `angle`). The axes must be parallel (else the feature fails); when
  their distance differs from the mesh's centre distance by more than
  0.001 mm the gear is made and warns (`the axes are 40.05 mm apart, the
  mesh needs 40 mm`). Each gear is built from its placement along its own
  axis, so on axes that point opposite ways the two grow apart: the gear
  is made and warns (`the gear's axis points the opposite way from its
  mate's: …; flip one so that both point the same way`). Not with a rack.
- **`mesh_with.toward`.** For a gear placed by its mate (no `at`), the
  direction from the mate's centre may be picked instead of typed:
  `{"gear": "F3", "toward": <reference>}` with a point (a vertex, a
  sketch point, a construction point, a circular edge's centre) or an
  axis (a shaft or hole picked as its face, a construction axis, a
  sketch circle): the direction towards where it meets the mate's plane.
  Not with `angle` or `position`.
- **Belts are a check.** A pulley is placed on its own shaft, axis or
  point; the belt round two placed pulleys is checked by `belt_check`
  ([Belt Drive](#belt-drive)), not made. A pulley's `belt_with` places it
  by the other pulley instead.

### Gear Pair

The `gear_pair` query takes two placements (the gears' axes) and a
ratio and lists the gears that fit. The centre distance `a` is the
axes' distance (they must be parallel). It goes through the standard
modules (ISO 54 series I from 1 mm up, and below 1 mm the DIN 780 series
1 values 0.3 to 0.9; `second_series` adds ISO 54 series II) and, for
each, through the tooth counts `z1` from `min_teeth` up with `z2` the
whole numbers nearest `z1 * ratio`, within `ratio_tolerance`. Each
candidate fits in one of three ways:

- `exact`: `m (z1 + z2) / 2 = a` (within 1e-6 mm), spur teeth;
- `profile_shift`: spur teeth whose centre distance with the profile
  shifts' working pressure angle is `a`: `inv(aw) = inv(alpha) +
  2 tan(alpha) (x1 + x2) / (z1 + z2)`, `cos(aw) = m (z1 + z2) cos(alpha)
  / (2 a)`. A positive sum goes more to the gear with fewer teeth, a
  negative one more to the other (each gear's share in proportion to the
  other gear's teeth, or to its own when negative); each `x` within
  `max_profile_shift` and -1 to 0.8;
- `helix`: helical teeth whose helix angle makes `a` exact: `cos(beta) =
  m (z1 + z2) / (2 a)`, beta from 5 degrees to `max_helix_angle`; the
  first gear right-handed, the second left-handed.

**Undercut.** A gear of `z` teeth with profile shift `x` is undercut by
the basic rack when `z < 2 (1 - x) / sin²(alpha)` (17.1 teeth at 20
degrees without a shift), a helical gear by its virtual teeth `z /
cos³(beta)`: it needs at least `x = 1 - z sin²(alpha) / 2`. An undercut
gear of any fit gets that shift, taken from the other gear so that their
sum (and the centre distance) stays, when both shifts stay within
`max_profile_shift` and -1 to 0.8 and the other gear stays free of
undercut; an `exact` or `helix` pair so has shifts of sum zero. Each
candidate's `undercut` (`[first, second]`) says whether a gear is still
undercut.

Best fits come first: the pairs free of undercut before the others; then
the ratio's deviation in steps of 0.5 % (the ratio is what is asked, and
deviations within one step are of equal quality), so that pairs meeting
the ratio come before those missing it, shifted or helical if need be;
within a step `exact`, `profile_shift`, `helix`; then the pairs needing
no correction against undercut (`corrected` false) before the corrected
ones, then the fewer teeth in all (stronger and cheaper gears of a
larger module), then the smaller shifts and helix angle, then the larger
module, then the smaller deviation. The modules start at 0.5 mm by
default (MitCad's practical least; `modules` asks for smaller ones).

**Crown pairs** (`kind: crown`, `features/drives.rs` `crown_pairs`): the
crown gear on the first axis (its back where the first placement puts
it), its spur pinion on the second, whose axis must be square to the
first and cross it (within 1e-3 mm) in front of the crown's back. `ratio`
is the pinion's teeth to the crown's (less than 1: "2 : 1" with the
crown's axis first). The pinion's axis lies its pitch radius above the
crown's pitch plane, which lies the dedendum above the crown's rim: the
rim takes up the height h of the crossing above the back, `h - 1.25 m -
m z1 / 2`, at least one module. For each module the pinion tooth counts
from the largest that leaves that rim down (60 at most) give a crown of
the teeth nearest `z1 / ratio`, within `ratio_tolerance`; kept where the
crown's teeth can be made at `face_width` (10 mm without it) and only the
best of the module: the ratio's deviation in steps of 0.5 %, then the
thinnest rim. The pairs with the pinion free of undercut come first, then
the deviation, the fewer teeth, the larger module. The pinion is placed
by its mesh (`mesh_with.angle` the candidate's `mesh_angle`, the
direction of the second axis from the crown's), along the crown's radius
over its teeth, not by its own placement.

| Query | Fields | Result |
|---|---|---|
| `gear_pair` | `first`, `second` (`at` placements of the two gears, or `{"seat": …}`, below), `ratio` (z2 / z1, the first gear's speed over the second's; more than 0); optional `kind` (`spur` or `helical`; both without it; `crown`, below), `pressure_angle` (radians, 20 degrees), `modules` (`[min, max]` mm; from 0.5 mm without it), `second_series` (false), `min_teeth` (12, at least 5), `max_teeth` (200), `ratio_tolerance` (relative, 0.02), `max_profile_shift` (0.5), `max_helix_angle` (radians, 30 degrees, at most 45), `limit` (20), `tooth_form` (`cycloid`: exact and helix fits only, no profile shifts, the counts the default rolling circles make; not with `pressure_angle` or `max_profile_shift`; `lantern`: exact fits only, the fewer teeth a `lantern` gear's pins of the default diameter and the other its driver, `kind: spur` with `tooth_form: lantern` and `mate_teeth`, kept where the driver's teeth can be made and its contact ratio is 1 at least; `min_teeth` 6 without it; not with `kind: helical`, `pressure_angle` or `max_profile_shift`) | `center_distance` (`a`), `axial_offset` (the second placement's origin from the first's along the first's axis: the gears' planes should overlap), `warning` (when the second axis points the opposite way from the first: `the second axis points the opposite way from the first: the gears would be built from their placements in opposite directions; flip one, or pick its shaft nearer its other end, so that both point the same way`, and then no other, since `axial_offset` is measured from the wrong end; else when `axial_offset` is 0.0005 mm or more: `the second placement lies 5 mm along the axis from the first: put the gears in one plane so that they mesh across their face width`), `candidates`: `module`, `teeth` (`[z1, z2]`), `ratio` (z2 / z1), `ratio_deviation` (relative: ratio / asked - 1), `fit`, `undercut` (`[bool, bool]`), `corrected` (shifts against undercut added to the fit's own: an `exact` pair so is "exact, corrected"), `profile_shift` (`[x1, x2]`, when either is not 0), `helix_angle` (with `helix`), `first` and `second` (the gear fields to merge into each gear's definition: `kind`, `module`, `teeth`, `pressure_angle` (`tooth_form` instead for cycloidal teeth), `profile_shift`, `helix_angle`, `left_handed` as they apply); an error when the axes are not parallel or meet. With `kind: crown` (Crown pairs above; optional `face_width`, the crown's teeth's length along its radius, 10 mm; not with `tooth_form`, `max_profile_shift`, `max_helix_angle` or a `seat` for the second): `pinion_axis_height` (h), `mesh_angle` (radians), `candidates` with `module`, `teeth` (`[crown, pinion]`), `ratio` (pinion / crown), `ratio_deviation`, `fit` (`exact`), `undercut` (`[false, pinion]`), `corrected` (false), `rim`, `max_face_width`, `mesh_angle`, `first` (`kind: crown`, `module`, `teeth`, `mate_teeth`, `rim`, `face_width`, `pressure_angle`) and `second` (`kind: spur`, `module`, `teeth`, `face_width` (the crown's and two modules), `pressure_angle`); an error when the axes are not square, do not meet, or cross behind the crown's back. `face_width` is refused without `kind: crown` |

The placements are resolved at the timeline marker in the coordinates of
their references (the active component's for its own geometry), as
`seat_frame` resolves a seat. A shaft in another component's occurrence
is given as a seat with its occurrence link, as a part's definition takes
it: `{"seat": {"shaft": <its face or edge>, "link": {"source": "O1"},
"near": [x, y, z], "offset": 3}}` ([Seats on shafts](#seats-on-shafts);
only `seat` beside it). It resolves as `seat_frame` does for the active
component, the shaft moved by the occurrences' placements, so the
distance is the one the view shows.

| Command | Fields | Result |
|---|---|---|
| `add_gear_pair` | `first`, `second` (gear definitions as `add_feature`'s `def` takes them, without `type`, usually each with its `at` and a candidate's fields; the first may sit on a shaft of another component's occurrence by its `seat` with the `link`), optional `component`, `names` (`[first, second]`), `mesh_angle` (a crown gear's pinion, without `at`, placed by the mesh in that direction from the crown, `mesh_with.angle`; refused when the first is not a crown gear) | `uids`, `names`: both gears added in one undo step (`Add Gear Pair`), computed once, or, when either is refused, neither, the undo and redo steps staying as they were; the second gets `mesh_with: {"gear": <the first>}`, which turns it to engage (it must not have a `mesh_with` of its own, and since a gear on a `seat` is not placed by a mesh too, it is placed by `at` on geometry of its own component) |

The same pair can be made with two `add_feature`s and `merge_undo`
([Undo, revisions and the saved state](documents.md#undo-revisions-and-the-saved-state)):
read `undo_depth`, add the first gear, add the second with `mesh_with`
naming the first, merge back to the depth.

### Belt Drive

The `belt_drive` query takes two placements (the pulleys' axes), a ratio
and a belt profile and lists the tooth counts that fit, each with the
catalogue belts that go round them and the tension travel each needs:
the change of the centre distance from the axes' distance `C` to the
distance at which that belt fits (positive: the axes must move apart).
The belt's pitch length at a centre distance is the open belt's of
[pulley](#pulley); the distance for a belt length is found from it.
The catalogue (`catalogue` in the answer):

- `given`: the pitch lengths of `belt_lengths`;
- `library` (without `belt_lengths`): the closed belts of the parts
  library (`tools/libraries/profiles/linear-belts.json`, each with its
  supplier's page there; the answer's belts name their part as
  `library`, with its `name` and the belt's `width` in mm): GT2 2 mm 200,
  280, 400 and 852 mm; HTD 3M 225, 255 and 351 mm; HTD 5M 255, 355 and
  575 mm. No other belt data is assumed;
- `whole_teeth` (the profiles the library has no closed belts of, GT2
  3 mm, T5 and XL, or with `whole_teeth`): every whole number of belt
  teeth, lengths `n * pitch`. The nearest is then at most one pitch of
  travel away (a pitch of belt length is about half a pitch of centre
  distance), so the travel says little: the size of the pulleys decides.

Verdict. Each belt has a `fit` from its travel: `ok` within 0.5 mm either
way (it goes on as the axes are; MitCad's default), `tensioner` when it
fits further apart (longer than the path: the axes move apart by the
travel, or a tensioner takes up the slack), `short` when it fits only
closer (shorter than the path: the axes must move closer by the travel).
A candidate's and `belt_check`'s `fit` is its first belt's.

Sizes. The smaller pulley has at least `min_teeth_in_mesh` (6) teeth in
mesh, and each pulley at least `min_teeth`, by default MitCad's
recommended teeth (our defaults above the profile's least teeth, so that
the belt is not bent round the smallest pulley a groove allows; not a
standard's values):

| Profile | Least teeth (a pulley's limit) | Belt Drive's default `min_teeth` |
|---|---|---|
| `gt2_2mm` | 10 | 16 |
| `gt2_3mm` | 10 | 16 |
| `htd_3m` | 10 | 14 |
| `htd_5m` | 12 | 14 |
| `t5` | 10 | 12 |
| `xl` | 10 | 12 |

A `min_teeth` given goes down to the least teeth, never below.

Order. The ratio is what is asked: the smallest ratio deviation
(`ratio_deviation`, relative: ratio / asked - 1, as Gear Pair's) first,
deviations within the same 0.5 % step counting as one, so that pairs
meeting the ratio come before those missing it within `ratio_tolerance`;
then the smallest travel, travels within the same 0.5 mm step counting
as one; among them the smaller pulleys first (the smaller pulley's
teeth), then the smaller ratio deviation, then the smaller travel.

**A belt check kept with a pulley.** A pulley may keep its belt with an
earlier pulley feature checked: `"belt_check": {"pulley": "F3"}` in its
definition. It places nothing and changes no geometry; it is a relation
the design keeps (saved and loaded with the definition, a reference to
the other pulley by its uid as `belt_with`'s, so a rename does not break
it and the other pulley is not deleted under it). `pulley_values` of the
pulley (by `uid`, as built) then has `belt_check` ([pulley](#pulley)).

| Query | Fields | Result |
|---|---|---|
| `belt_drive` | `first`, `second` (`at` placements, or seats with their link as `gear_pair`'s), `ratio` (z2 / z1), `profile` (`gt2_2mm`, `gt2_3mm`, `htd_3m`, `htd_5m`, `t5`, `xl`); optional `belt_lengths` (catalogue pitch lengths, mm), `whole_teeth` (false), `min_teeth` (the table above), `max_teeth` (150; at most 1000: a larger one, meant as "no limit", is refused with `max_teeth must be at most 1000 teeth, got …`; the search stops anyway at the first tooth count whose pulleys no longer fit between the axes), `min_teeth_in_mesh` (6), `ratio_tolerance` (0.02), `belts` (the nearest belts per candidate, 3), `limit` (20) | `center_distance` (`C`), `axial_offset`, `warning` (as `gear_pair`'s: the axes pointing opposite ways, else `… put the pulleys in one plane so that they run in one belt's plane`), `catalogue` (`given`, `library` or `whole_teeth`), `candidates`: `teeth` (`[z1, z2]`), `ratio`, `ratio_deviation`, `pitch_diameters`, `belt_length` (the pitch length at `C`), `teeth_in_mesh` (on the smaller pulley), `belts` (`length`, `teeth`, `center_distance`, `travel`, `fit`, and for a library belt `library`, `name`, `width`; the smallest travel first), `travel` and `fit` (the first belt's), `first` and `second` (`kind`: `toothed`, `profile`, `teeth`); an error when the axes are not parallel |
| `belt_check` | `pulleys` (two pulley features of one component, as built), optional `belt_lengths`, `whole_teeth` (false), `belts` (3) | the same check for a pair of pulleys already made, from their axes as built (their mount frames `bore`): `center_distance`, `axial_offset`, `warning` (as `belt_drive`'s, the opposite axes included), `belt_length`, `belt_teeth`, `wrap_angles`, `teeth_in_mesh`, `catalogue`, `belts` with their `travel` and `fit`, `fit` (the first belt's); an error when the pulleys share no belt (different profiles, overlapping pitch circles) or their axes are not parallel |

| Command | Fields | Result |
|---|---|---|
| `add_belt_drive` | `first`, `second` (pulley definitions without `type`, each with its placement and a candidate's fields), optional `component`, `names` | `uids`, `names`: both pulleys added in one undo step (`Add Belt Drive`), computed once; when either is refused nothing of the pair is made and the undo and redo steps stay as they were |

## Gear Drive

A gear drive (`core/model-api/src/gear_drives.rs`) is a planetary set, a
gear train, a rack and pinion, a bevel pair, a worm drive or a crown
drive made as one placed assembly in one undo step from one definition,
of the model's own content: a component of its own (the frame the shafts
sit in, placed in the active component by `transform`), and in it each
moving member a component of its own whose body a [`gear`](#gear)
feature makes (the carrier's a `cylinder`), each on a joint of the
drive's component, and motion links between the joints that keep the
teeth in mesh; with `housing`, a closed casing round them. Driving one
joint (`drive_joint`, Animate Joint, a motion study) turns the whole
drive. The application's Build › Gear Drive makes and edits them
([app/COMMANDS.md](../../../../app/COMMANDS-2.md#gear-drive-mitcad2608)).

```json
{"cmd": "add_gear_drive", "drive": {"type": "planetary", "module": 1, "face_width": 8,
 "sun_teeth": 18, "planet_teeth": 30, "planets": 3, "fixed": "ring", "planet_bore": 6}}
{"cmd": "add_gear_drive", "drive": {"type": "gear_train", "module": 2, "face_width": 10,
 "teeth": [20, 40, 15, 45], "compound": true, "bore": 8}, "name": "Reducer"}
{"cmd": "add_gear_drive", "drive": {"type": "rack_pinion", "module": 2, "face_width": 10,
 "pinion_teeth": 20, "rack_teeth": 30}}
{"cmd": "add_gear_drive", "drive": {"type": "bevel_pair", "module": 2, "face_width": 8, "teeth": [20, 30]}}
{"cmd": "add_gear_drive", "drive": {"type": "worm_drive", "module": 2, "face_width": 10,
 "wheel_teeth": 30, "housing": true}}
{"cmd": "add_gear_drive", "drive": {"type": "gear_train", "module": 2, "face_width": 10,
 "teeth": [20, 40, 30], "housing": true, "housing_wall": 5, "housing_clearance": 2}}
{"cmd": "add_gear_drive", "drive": {"type": "crown_drive", "module": 2, "face_width": 4,
 "pinion_teeth": 20, "crown_teeth": 40, "housing": true}}
```

The definition (`drive`): lengths in mm, angles in radians, tooth
counts whole numbers.

| Field | Value |
|---|---|
| `type` | `planetary`, `gear_train`, `rack_pinion`, `bevel_pair`, `worm_drive` ([Worm drive](#worm-drive): its fields), `crown_drive` ([Crown drive](#crown-drive): its fields) |
| `module`, `face_width` | the gears' normal module and face width (needed) |
| `pressure_angle` | 20 degrees without it (10 to 35) |
| `helix_angle` | helical teeth (up to 45 degrees; not a bevel pair's, a worm drive's or a crown drive's), the hands set so that every mesh works: a planetary set's sun right-handed, its planets and ring left-handed; a train's gears alternating, a compound stage's driving gear right-handed and its driven gear left-handed; a rack and its pinion right-handed. Spur teeth without it |
| `backlash` | as a gear's, on every gear |
| `contact_set` | true: a contact set of the drive's members ([Motion studies and contact sets](assemblies.md#motion-studies-and-contact-sets)), so that a motion stops where teeth would pass through each other |
| `sun_teeth`, `planet_teeth`, `planets` | a planetary set's (needed); the ring's teeth are `sun_teeth + 2 planet_teeth` |
| `fixed` | the member a planetary set holds still: `ring` (default), `sun` or `carrier` |
| `sun_bore`, `planet_bore` | plain bores; a planet bore also puts pins of its diameter on the carrier, through the planets |
| `rim` | the ring's rim outside its roots, 3 modules without it; a crown drive's crown gear's disc below its roots |
| `carrier_thickness` | twice the module, at least 3 mm, without it |
| `teeth` | a gear train's gears in order (2 to 24), a bevel pair's two |
| `compound` | a gear train's teeth in pairs, one stage each: the driven gear of a stage and the driving gear of the next on one shaft |
| `stage_gap` | between a compound train's stages along the shafts, the module without it |
| `bore` | a plain bore through a train's gears, or the pinion (a rack and pinion's, a crown drive's), or a worm drive's wheel |
| `pinion_teeth`, `rack_teeth`, `rack_height` | a rack and pinion's: the rack's teeth the pinion's without them, its height from its back to its tips 4 modules |
| `shaft_angle` | a bevel pair's, 90 degrees without it |
| `housing`, `housing_wall`, `housing_clearance` | every type: a closed casing ([Housing](#housing)) |

A field another type takes is refused (`the drive's type takes no
sun_teeth`).

**What it makes.** In the drive's component, in its coordinates:

- **Planetary:** the sun on its xy plane about the z axis; the planets
  evenly round it meshing with it (planet k at k turns / n from the x
  axis), their phases those of their meshes; the carrier, a disc below
  the gears (a quarter module, at least 0.5 mm, below; reaching a
  quarter of a planet's root diameter past their axes); the ring meshing
  with the first planet, its teeth then in mesh with every planet. Each
  member turns on a revolute joint about its axis: the sun, the carrier
  and the ring on the drive's own geometry, each planet on the carrier;
  the fixed member's joint is rigid. The links follow the carrier: ring
  fixed, the sun at `1 + zr/zs` times the carrier (`ratio`) and each
  planet at `-(zr/zp)` on the carrier (`gear`, `internal`, `reverse`:
  the ring turns back against the carrier); sun fixed, the ring at
  `1 + zs/zr` times the carrier and each planet at `zs/zp` (`gear`,
  `reverse`); carrier fixed, each planet at `-(zs/zp)` times the sun and
  the ring at `zp/zr` times the first planet (`gear`, `internal`).
- **Gear train:** the gears along the x axis, each meshing with the one
  before, each on a revolute joint of its own shaft; a compound train's
  stage s stands `s (face_width + stage_gap)` along z, its driving gear
  on the shaft of the stage before's driven gear, held to it by a rigid
  joint. A `gear` link per mesh.
- **Rack and pinion:** the pinion about the z axis on a revolute joint
  (on the axis a placement picked); the rack meshing with it below it
  (towards -y), along the x axis, its teeth towards the pinion and
  centred on it, on a slider along its length; a `rack_pinion` link of
  the pinion's pitch radius (the rack slides that far per radian).
- **Bevel pair:** one `gear` feature with `pair` (its back on the xy
  plane, its apex along z), its two gears each moved into a component of
  its own (`components_from_bodies`); each turns on a revolute joint
  whose axis points towards the apex, the second at `-(z1/z2)` times the
  first (`gear`).
- **Worm drive** and **crown drive**: below.

The joints' origins are fixed planes on the members' axes as built
(`{"origin", "normal", "x_axis"}`), the same on both sides, so every
joint and link is at 0 where the drive is made, the teeth in mesh.
Members are named `Sun`, `Planet 1`, …, `Carrier`, `Ring`, `Gear 1`, …,
`Pinion`, `Rack`, `Bevel Gear 1`, `Bevel Gear 2`, `Worm`, `Wheel`,
`Crown`, `Housing` (with ` (2)` when the name is taken), their joints
`Sun Joint`, `Shaft 1 Joint`, …, their links `Planet 1 Mesh`, `Stage 1
Mesh`, `Rack Mesh`, `Worm Mesh`, `Crown Mesh`, ….

**Refused in words** (the command, and `error` of `gear_drive_values`):
a planetary set whose planets cannot be spaced evenly (`the planets
cannot be spaced evenly: the sun's and the ring's teeth together must
divide by the number of planets`), whose planets touch each other (the
distance of neighbouring planets' axes not more than a planet's tip
diameter), a bore reaching its gear's tooth roots, tooth counts that are
not whole numbers of at least 5 (a rack's 1), a compound train of an odd
number of gears, a bevel pair's face width of half its cone distance or
more, and the worm and crown drives' refusals below. A gear, joint or
link that fails refuses the drive with its failure; nothing of the drive
stays then, and the undo and redo steps are as they were.

**Kept with the drive.** The drive's first gear (the sun, the first
gear of a train, the pinion, the bevel pair, the worm drive's and the
crown drive's first gear) keeps the definition, the features made, their
roles and the contact set's name as its `drive`. `gear_drive` gives them
back for a component of the drive or of one of its members;
`edit_gear_drive` changes the drive in place from the new definition, one
undo step, keeping the ids of what it still makes ([Edit in
place](#edit-in-place)). A copy of a drive keeps the original's record
and is refused by `edit_gear_drive`.

| Command | Fields | Result |
|---|---|---|
| `add_gear_drive` | `drive` (above), `name` (the drive's component; after its type without it, `Planetary Drive`, `Gear Train`, `Rack and Pinion`, `Bevel Pair`, `Worm Drive`, `Crown Drive`), `transform` (its placement in the active component, as `create_component`'s) | `component`, `occurrence`, `name`, `feature` (the first gear), `members` (`name`, `component`, `occurrence`, `feature`), `joints` and `links` (`name`, `uid`), `input` (the joint to drive: the sun's with the ring fixed or the carrier fixed, the ring's with the sun fixed, the first shaft's, the pinion's, the first bevel gear's, the worm's, a crown drive's pinion's), `contact_set`, `made`, `values` (as `gear_drive_values`), `housing` with a housing ([Housing](#housing)); one undo step `Add Gear Drive` |
| `edit_gear_drive` | `component` (the drive's component or one of its members, uid or name), `drive` | as `add_gear_drive`; one undo step `Edit Gear Drive` ([Edit in place](#edit-in-place)) |

| Query | Fields | Result |
|---|---|---|
| `gear_drive_values` | `drive` | `type`; a planetary set's `ring_teeth`, `centre_distance`, `ratios` (`ring_fixed`: sun turns per carrier turn `1 + zr/zs`; `sun_fixed`: ring turns per carrier turn `1 + zs/zr`; `carrier_fixed`: sun turns per ring turn `-zr/zs`, negative as they turn opposite ways), `fixed`, `input`, `output`, `ratio` (the fixed member's), `pitch_diameters` (`sun`, `planet`, `ring`), `outside_diameter` (the ring's); a gear train's `ratio` (input turns per output turn, negative when the output turns the other way), `centre_distances`, `shafts`, `pitch_diameters`; a rack and pinion's `pitch_diameter`, `travel_per_turn`, `rack_teeth`, `rack_length`; a bevel pair's `ratio`, `pitch_angles`, `shaft_angle`, `cone_distance`, `pitch_diameters`; a worm drive's `ratio` (`z2/z1`, worm turns per wheel turn), `centre_distance`, `lead_angle`, `pitch_diameters` (`worm`, `wheel`), `worm_outside_diameter` and `worm_length`; a crown drive's `ratio` (`z2/z1`, pinion turns per crown gear turn), `pitch_diameters` (`pinion`, `crown`), `crown_inside_diameter` and `crown_outside_diameter` (where its teeth begin and end), `max_face_width`, `pinion_axis_height` (above the crown gear's back: rim, dedendum and the pinion's pitch radius) and `pinion_face_width`; with a housing `housing` (`wall`, `clearance`); or `error` with the refusal in words |
| `gear_drive` | `component` (the drive's or a member's, uid or name) | `component`, `name`, `occurrence` (the drive's), `feature` (the first gear), `drive` (the definition), `made`, `contact_set`, `values`; refused for a component in no drive |

Tests: `gear_drives` (the values and refusals, each type's output,
`a_worm_drive_gives_its_ratio_and_centre_distance`,
`a_crown_drive_gives_its_ratio_and_where_its_pinion_lies`;
`core.model-api`), `core/model-tests/joints/src/gear_drive_tests.rs`
(mock kernel: each type's components, joints and links; a planetary set
driven from its sun keeping every mesh, the ratios at the joints; one
undo step; `gear_drive` and `edit_gear_drive`; a refusal leaving nothing),
`core/model-tests/joints/src/gear_drive_2827_tests.rs` (mock kernel:
every type's housing clear of every member's body by its clearance with
a bore at each shaft; the members and the housing listed with the drive
in the list, the structured view and the Cut List; an edit keeping every
member's, joint's and link's id with a hole in the sun following it, a
fourth planet added and dropped again; a worm drive driven from its
worm, right- and left-handed),
`core/model-tests/joints/src/gear_drive_2932_tests.rs` (mock kernel: a
crown drive in a housing, the pinion driving the crown gear by half, the
pitch points under the pinion's axis moving together; an edit
keeping the sun's driven value and its expression, the output kept and
the input scaled by the new ratio when the sun is held or the driven
shaft is gone, a rack's slide kept, undone; a right- and a left-handed
worm turning the wheel the way the twist of their sweep pushes the
teeth), `tools/cli/tests/gear_drive.json` (OCCT: a planetary set with its
contact set driven by its carrier through more than a tooth without
contact, the sun's and planets' angles by the ratios),
`tools/cli/tests/worm_drive.json` (ctest `cli.worm_drive`, OCCT: a worm
drive in a housing, changed in place to 40 teeth keeping its ids, its
worm driven a quarter turn turning the wheel a fortieth back),
`tools/cli/tests/crown_drive.json` (ctest `cli.crown_drive`, OCCT: a
crown drive in a housing without interference, the pinion driven a
quarter turn, changed in place to 44 crown teeth keeping its ids and the
pinion's driven value), the Linux UI test
`tools/ui-build-gear-drive-angled-test.sh` with
`tools/ui-scripts/build-gear-drive-worm.mitcad-ui` and
`tools/ui-scripts/build-gear-drive-crown.mitcad-ui`.

### Worm drive

`"type": "worm_drive"`: a worm and its wheel at 90 degrees, both
[`gear`](#gear) features (`worm` and `worm_wheel`) made as components of
their own. Its fields:

| Field | Value |
|---|---|
| `module` | the worm's axial module, the wheel's transverse one |
| `face_width` | the wheel's; less than the worm's outside diameter |
| `starts` | the worm's, a whole number from 1 to 8; 1 without it |
| `wheel_teeth` | the wheel's (needed), a whole number of at least 5 |
| `lead_angle` | 1 to 45 degrees; a worm 10 modules across without it (`atan(starts / 10)`) |
| `worm_length` | along its axis, `(11 + 0.06 wheel_teeth)` modules without it |
| `left_handed` | true: the worm and the wheel left-handed |
| `bore`, `worm_bore` | the wheel's and the worm's plain bores |

`pressure_angle` and `backlash` as for the other types; a `helix_angle`
is refused (`a worm drive takes no helix angle: …`). The worm's and the
wheel's own checks as gears refuse too (their threads, their bores),
before anything is made. In the drive's component: the wheel (`Wheel`)
on the xy plane about the z axis, the worm (`Worm`) meshing with it
towards -y at the centre distance (`mesh_with`, angle -90 degrees), its
axis along x through the wheel's middle plane, the middle of its length
across the wheel's axis; each on a revolute joint (`Wheel Joint`, `Worm
Joint`), and a `ratio` link `Worm Mesh` from the wheel's joint to the
worm's of `-z2/z1` (`z2/z1` left-handed): a right-handed worm turning
forward about its axis turns the wheel back about its own. The input is
the worm's joint.

**Worm turn direction.** A right-handed worm's thread is a right-handed
helix about the worm's axis (the twist its sweep gives the kernel is
`+2 pi` per lead): turned forward by an angle, the thread at any fixed
place round the worm moves back along the axis by the angle over that
twist, and pushes the wheel's teeth at the mesh with it. The `Worm Mesh`
link's `-z2/z1` (`z2/z1` left-handed) turns the wheel exactly so: the
wheel's pitch point at the mesh moves along the worm's axis as far as
the thread, right- and left-handed.

### Crown drive

`"type": "crown_drive"`: a straight spur pinion and a crown gear whose
axes cross at 90 degrees, both [`gear`](#gear) features (`spur` and
`crown`) made as components of their own. Its fields:

| Field | Value |
|---|---|
| `module`, `pressure_angle`, `backlash` | as for the other types |
| `face_width` | the crown gear's teeth's length along its radius; the crown gear's own check refuses one longer than its teeth can be before they come to a point (`… make the face width at most … mm`) |
| `pinion_teeth` | the pinion's (needed), a whole number of at least 5 |
| `crown_teeth` | the crown gear's (needed), a whole number of at least 5, more than the pinion's |
| `rim` | the crown gear's disc below its roots, three modules without it |
| `bore`, `crown_bore` | the pinion's and the crown gear's plain bores |

A `helix_angle` is refused (`a crown drive has straight teeth: …`); the
crown gear's and the pinion's own checks as gears refuse too (too few
pinion teeth for the crown gear's teeth, a bore reaching the teeth),
before anything is made. In the drive's component: the crown gear
(`Crown`) on the xy plane about the z axis, its back on the plane and
its teeth up; the pinion (`Pinion`, two modules longer than the crown
gear's teeth, a module past each of their ends) meshing with it towards
-y (`mesh_with`, angle -90 degrees), its axis along the crown gear's
radius at its pitch radius above the crown gear's pitch plane, its own
axis pointing out along the radius. Each is on a revolute joint
(`Crown Joint`, `Pinion Joint`), and a `ratio` link `Crown Mesh` from
the crown gear's joint to the pinion's of `z2/z1` (the crown gear's
teeth over the pinion's): the pinion's pitch circle rolls on the crown
gear's, so the crown gear turning forward about its axis turns the
pinion forward about its own. The input is the pinion's joint.

### Housing

`housing: true` (every type) makes a closed casing in the drive's
component, a component of its own (`Housing`, its body a `box`) held by
a rigid joint (`Housing Joint`) on the drive's own geometry:

- its inside (a `box` cut, `Housing Inside`) is the axis-aligned box, in
  the drive's coordinates, round the room every member takes, grown by
  `housing_clearance` (the module, at least 1 mm, without it): each gear
  a cylinder along its axis over its face width out to its tips (a ring
  to its rim, a worm wheel to its pitch radius and a module, a worm to
  its threads along its length), the carrier a disc, a rack a box from
  its back to its tips a module past each end, a bevel gear a cylinder
  from its back to its apex out to where its teeth reach on its back
  (its virtual gear's tip circle carried along the cone onto the plane
  the teeth are cut from), at least three modules past its pitch circle,
  a crown gear from its back to its tips and a module round its teeth's
  outer ends, a crown drive's pinion along its face out to its tips;
- its walls are `housing_wall` thick (twice the module, at least 3 mm,
  without it); a rack's casing is open at both ends of its travel;
- a bore (`Housing Bore 1`, …, a `cylinder` cut) along each shaft: the
  sun's and the carrier's, each shaft of a train (a compound train's
  shared shafts once), the pinion's, the wheel's and the worm's through
  both walls they meet; a bevel gear's from the apex out through the
  wall behind its back only; a crown drive's behind the crown gear's back
  and out along the pinion's axis, each through that one wall. Its
  diameter is the shaft's gear's bore, or a third of its root diameter
  (of the smaller root on a compound train's shared shaft) without one.

The result's `housing`: `name`, `component`, `occurrence`, `feature`,
`inside` and `outside` (`min`, `max`, in the drive's coordinates) and
`bores` (`point`, `axis`, `diameter`, `through`); `gear_drive_values`
gives `housing` (`wall`, `clearance`). `housing_wall` or
`housing_clearance` without `housing` is refused.

### The lists

Each component placed in a drive's component (its gears, the carrier,
the rack, the housing) has `gear_drive` (`component`, `name`: the
drive's) in the `parts_list` query's rows, in every view, and so in the
Cut List's `other` rows (`build_cut_list`); the structured view lists
them under the drive's component. The drive's own row has none.

### Edit in place

The first gear's `drive` record keeps each made feature's role (`roles`:
`Sun`, `Planet 2`, `Pin 1`, `Sun Joint`, `Planet 1 Mesh`, `Housing Bore
2`, …; a record without roles has its features' names, a bevel pair's
two moves `Bevel Gear 1` and `Bevel Gear 2` by their order).
`edit_gear_drive` builds the drive again from the new definition, but
each step whose role the drive made before (a feature of the same type in
the same component) edits that feature (`edit_feature`) instead of adding
one: the gears, the carrier, the pins, the housing's features, the joints
(their kind and origins; their driven values are kept, below) and the
links (their couplings) keep their ids, the members their components,
occurrences and names, so features built on a member (a hole in a gear, a
sketch on its face, a joint to it) follow the change. A bevel pair keeps
its two moves. Steps of new roles (a fourth planet, a housing turned on)
are added; the features of roles the new definition does not make (the
fourth planet again, a housing turned off, another type's members) are
deleted afterwards, the latest first, and the edit is refused in words
when another feature uses one (`the changed drive leaves out a part that
other features use: …`). The contact set is made again. One undo step,
`Edit Gear Drive`.

**Driven values kept.** `edit_gear_drive` keeps where the drive was
driven to (`drive_joint`, its joints' positions). After the drive is
built again (the joints edited and added at their rest, a link added by
the edit without an offset, as the members are made in mesh), each joint
of a role the edit keeps is driven again to its values, for the motions
it still has: a number as the value it had, an expression naming
parameters as that expression (driven by `sun_angle` it still follows
`sun_angle`); the joints linked to it follow by the new ratios. When none
of the driven values fits a kept joint (the driven member is held still
now, such as the sun of a planetary set changed from the ring fixed to
the sun fixed, or gone, such as the last shaft of a train made shorter),
the drive's output stays where it was: its joint (the carrier's, the
ring's with the carrier fixed, the last shaft's, the rack's, the second
bevel gear's, the wheel's, the crown gear's) is driven to the value the
output had, and the input's joint is driven to where that puts it, the
old value scaled by the new ratio. The driven joints are set before the
contact set is made again, so they are not stopped at a contact. A joint
the edit holds still (a planetary set's sun when the sun becomes the
fixed member) loses the links of the drive that moved it and that the
new definition no longer makes (the sun's link to the carrier) just
before it is changed, instead of at the end with the other features the
edit leaves out: a joint is not made rigid while a link still turns it.

## Shaft splines

Spline teeth cut into a cylindrical face (`features/shaft_spline.rs`):
on a shaft an external spline, in a bore an internal one; involute by
ISO 4156 or DIN 5480, straight-sided by ISO 14. A bore's spline can take
an external spline's sizes (`mate`), of its own component or of another
one (`mate_link`). The command is Shaft Spline in Solid › Create ›
Machine Elements.

Tests: `core.model` (`shaft_spline/profile/tests.rs`: ISO 4156 24z x 2.5m
and DIN 5480 25x1.25x18 diameters and teeth measured within 1e-6 mm,
mating outlines clear, every ISO 14 row and ISO 286 deviation against the
standards' values), `core/model-tests/parts` (`shaft_spline_tests.rs`,
also a hub component mating a shaft component's spline),
`cli.shaft_splines` (real kernel: mates without a clash, also across two
rotated components), the UI test `shaft-spline`.

### shaft_spline

```json
{"type": "shaft_spline", "body": "F1.b0", "face": "F1:side0", "standard": "iso_4156",
 "module": 2.5, "teeth": 24, "fit": "f", "length": 30, "run_out": 4, "near": [31, 0, 39]}
{"type": "shaft_spline", "body": "F3.b0", "face": "F4:side0", "mate": "F2"}
{"type": "shaft_spline", "body": "F3.b0", "face": "F4:side0", "mate": "F2",
 "mate_link": {"source": "O1", "target": "O2"}}
{"type": "shaft_spline", "body": "F9.b0", "face": "F9:side0", "standard": "din_5480",
 "reference_diameter": 25, "module": 1.25, "teeth": 18}
{"type": "shaft_spline", "body": "F14.b0", "face": "F14:side0", "standard": "iso_14", "size": "6x23x26"}
```

| Field | Value |
|---|---|
| `body`, `face` | the body and its cylindrical face, a shaft's side or a bore's wall |
| `near` | the pick (mm): the spline starts at the face's end nearer it (else its low end) |
| `flip` | start from the face's other end |
| `standard` | `iso_4156`, `din_5480` or `iso_14`; not with `mate` |
| `module` | ISO 4156 and DIN 5480 (mm) |
| `teeth` | ISO 4156 and DIN 5480: a whole number from 6 to 100 |
| `reference_diameter` | DIN 5480: d_B (mm) |
| `pressure_angle` | ISO 4156: 30 (default), 37.5 or 45 degrees |
| `root` | ISO 4156: `flat` (the default at 30 degrees, which alone has it) or `fillet` |
| `size` | ISO 14: keys x minor x major diameter, `6x23x26`, light or medium series |
| `fit` | the external spline's: `h` (default), `f`, `e` or `d`; a bore's is H |
| `length` | along the axis (mm); default the rest of the face |
| `offset` | from the end started from (mm); default 0 |
| `run_out` | past `length` (mm): the spaces' depth falls on a cone to nothing; default 0 |
| `angle` | tooth 1's angle about the axis; default 0; not with `mate` |
| `mate` | an external spline feature: its standard, sizes and angle |
| `mate_link` | the mate is another component's: the occurrence paths from the root to its component (`source`) and to this feature's (`target`, left out in the root), as a seat's `link` |

**Sizes.** All diameters are of the basic profile; z teeth, module m.

- **ISO 4156:** pitch diameter m z, base diameter m z cos α; the teeth
  and the spaces π m / 2 wide at the pitch circle. External major and
  minor diameter m (z + 1) and m (z - 1.5) at 30 degrees with a flat root,
  m (z - 1.8) with a fillet root, m (z + 0.9) and m (z - 1.4) at 37.5,
  m (z + 0.8) and m (z - 1.2) at 45 degrees; internal m (z + 1.5), m (z +
  1.8), m (z + 1.4), m (z + 1.2) and m (z - 1), m (z - 0.9), m (z - 0.8).
  Root fillets 0.2 m (flat root) and 0.4 m, 0.3 m, 0.25 m (fillet root).
- **DIN 5480:** pitch diameter m z, 30 degrees, profile shift x m = (d_B -
  m z - 1.1 m) / 2, which must lie from -0.05 to 0.45 (one or two tooth
  counts for a size; others are refused with the counts that fit); teeth
  and hub spaces π m / 2 + 2 x m tan 30° wide at the pitch circle; shaft
  d_B - 0.2 m and d_B - 2.2 m, hub d_B and d_B - 2 m; root fillets 0.16 m.
- **ISO 14:** N keys of width B parallel to their middle from the minor
  diameter d to the major diameter D, sharp corners; the light series
  6x23x26 to 10x112x120 and the medium series 6x11x14 to 10x112x125 with
  their B (each row checked against the standard's table).
- **Fit:** the deviation of `f`, `e` or `d` is ISO 286's fundamental
  deviation of a shaft (tabulated up to 500 mm; checked against ISO
  286-1's table): an involute spline's teeth are that much thinner at the
  pitch circle (each flank half of it), its major and minor diameters
  smaller by it over tan α; a straight-sided spline's width, minor and
  major diameters each smaller by the deviation of their own size.

**Geometry.** Involute flanks are B-splines within 1e-7 mm of the base
circle's involute, radial below the base circle; each root corner is a
fillet of the standard's radius tangent to flank and root circle, or one
full round where two do not fit. Tooth 1 (a bore's space 1) lies `angle`
from the x axis a plane square to the axis has without one, the axis taken
the way whose first non-zero coordinate is positive, so a mate's spaces lie
on its shaft's teeth whichever end each starts from.

**Mating another component's spline.** A hub and its shaft are usually
two components. With `mate_link` the bore's spline takes the sizes of the
shaft component's spline and its angle from where the two are assembled:
every spline keeps the frame `spline` in its result (its `mounts`: on the
axis where it starts, x through tooth 1, z along the axis); the mate's
frame is moved into the hub's component by the placements at this point
of the timeline (`placement(target)⁻¹ · placement(source)`, as linked
geometry, `links.rs`) and tooth 1's direction there is measured about the
bore's axis, so the spaces lie on the shaft's teeth in the assembly. The
hub's spline follows a change of the shaft's spline (its sizes, its tooth
count, its angle) and a move of either occurrence. Deleting the shaft's
spline takes the mating spline with it as any reference does (alone it is
refused, naming it); a mate that is suppressed or failed, an occurrence
that no longer leads to the mate's component, a mate of another component
without `mate_link`, and a shaft whose axis lies across the bore where
they are assembled fail the hub's spline on the timeline, in words. The
link follows the occurrences when features move into a new component or a
component is reparented, as other links do. Replace Component of the shaft
finds the mate again on the replacement or lists it as not found, and Save
Component as Design of the hub writes the mate's standard, sizes and angle
into its spline ([Linked designs](linked-designs.md#replace-component);
`document/replace_component/picks.rs`, `document/spline_mate.rs`).

- A shaft wider than the major diameter is turned down to it, a thinner
  one refused; a bore narrower than the internal minor diameter is turned
  out to it, a wider one refused.
- The run-out's roots rise on a cone from the root circle to the shaft's
  surface (in a bore, fall from the major circle to the bore's).
- The body keeps its id. Faces: `tip(k)`, `root(k)` (inside, tips on the
  minor circle), `flank_a(k)`, `flank_b(k)` (clockwise side first, seen
  along the axis), `form_a/b(k)` below the base circle, `fillet_a/b(k)`,
  the ends `start`, `end`, a run-out's cone `side0`.
- A [hole callout](drawing-annotations.md#hole-callouts-and-the-reference-look) on a spline's
  face writes `EXT 24z x 2.5m x 30P x f ISO 4156` (`INT`, `H` in a bore,
  `R` a fillet root), `DIN 5480 W 25x1.25x18 e` (hub `N`), `ISO 14 6x23x26 f`.

**Refused, in words:** fields a standard needs or does not take, sizes
with `mate`, values outside the standards (angle, root, teeth, DIN 5480
counts, ISO 14 sizes), a fit in a bore, a mate that is no external spline
or a mating spline on a shaft, `mate_link` without `mate`, a face not
round, lengths not greater than zero, negative offsets or run-outs,
pointed teeth.

## Turn Threading from the thread table

CAM's Threading on a lathe (`turn_thread`) takes a standard thread from
MitCad's thread table (the one the Thread and Hole features use), cuts
tapered threads along their cone and takes the depth from the thread's
form and a partial-profile insert's tip. Code:
`core/model-cam/src/cam/threading.rs`, `core/model-cam/src/document/cam/turning.rs`,
`core/cam/src/turning/ops.rs` (`thread`), `core/model-api/src/threads.rs`
and `cam.rs`; the panel in `app/cam/MainWindowCamTurning.cpp`
([app/COMMANDS.md](../../../../app/COMMANDS.md), the section of the same
name). The operation's other fields: `turn_thread` in
[manufacturing.md](manufacturing.md).

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"tool": 1,
  "kind": {"type": "turn_thread", "pitch": 1.8143, "diameter": 36.657,
           "z_start": -2, "z_end": -62.467,
           "thread": {"standard": "npt", "designation": "1/2-14 NPT"}}}}
```

- **`turn_thread`** takes `diameter_end` (optional, X2: the crest
  diameter at `z_end`; `diameter` is X1 at `z_start`) and `thread`
  (optional, `{"standard", "designation"}` as `thread_sizes` names them:
  the standard thread the values were filled from); both written only
  when set. X2 not X1 is a tapered thread: every pass follows the cone
  from the run-in (three leads before Z Start, on the cone too) to Z End,
  written as moves (G32 on the Fanuc turning dialect, G33 with the lead
  along the move on LinuxCNC; G76 cuts straight, so no cycle), and after
  each pass the tool comes away along X at Z End to the clearance beyond
  the larger end (inside the smaller one in a bore) and only then goes
  back along Z, never across the cone. A cone that changes its diameter
  by twice its length or more is refused (the lead is along Z).
- **The values left out:** Z Start, Z End and X1 from the face input;
  with `thread`: X2 left out on a taper pipe thread (NPT, ISO 7-1's R and
  Rc) is 1:16 on the diameter from the X1 in use over the Z span in use,
  larger towards the chuck outside and smaller into a bore, so a face's
  or an edited X1 keeps its taper; a straight standard, or no `thread`,
  is straight. A taper pipe thread with Z End left out and no face runs
  its standard length (NPT's L2, ISO 7-1's gauge length) from Z Start. An
  X2, a depth or any other value given wins.
- **The depth left out:** with `thread`, the form's at the pitch in use:
  0.6134 P outside and 0.5413 P inside on the 60-degree profile (ISO
  metric, Unified, tyre valve, forming screw), 2H/3 = 0.6403 P on the
  55-degree Whitworth profile (BSW, BSF, G, R, Rc, Rp), 0.8 P on NPT, 0.5 P
  plus ISO 2901's crest clearance on a trapezoidal thread. A threading
  tool's `shape.tip_radius` (optional, a partial-profile insert's tip
  radius; none: a full-profile insert) corrects it by `(r_std - r)(1/sin(a/2) -
  1)`, `r_std` the full profile's root radius (H/6 outside and H/8 inside
  on the 60-degree profile, the Whitworth root, NPT's 0.033 P flat): deeper
  for a sharper tip, shallower for a blunter one. Without `thread` a
  full-profile insert takes 0.6134 P outside and 0.5413 P inside whatever
  its angle (a manual 55-degree insert too); a partial-profile insert's
  tip, on an operation that takes up the correction (below), is corrected
  as an ISO thread's for a 60-degree insert (about 0.7578 P - r outside,
  0.6495 P - r inside) and as a Whitworth thread's for a 55-degree one.
- **Insert Tip Radius**: `turn_thread`'s `tip_radius` (optional, a length
  or an expression, 0 or more; 0 a sharp tip) is the insert's tip radius
  for this operation in place of the tool's `shape.tip_radius`, which the
  tool library keeps; written only when set. Below 0 it is refused, at
  `cam_operation_add` and `_edit` and again at Generate should a
  parameter take it there, even with the depth given: "The Insert Tip
  Radius must be zero or more."
- **`tip_corrected`** (optional) says whether the depth left out without
  `thread` is corrected for a partial-profile insert's tip. A new
  operation (`cam_operation_add`, a kind changed into Threading) takes
  `true` when it is left out; `cam_operation_edit` keeps what the
  operation had when it is left out; a `tip_radius` given sets it `true`,
  and it stays when the radius is cleared. An operation stored without
  it reads as `false`: without `thread`, with the depth left out and a
  partial-profile tool, it is cut from the pitch alone, on reopening,
  regenerating and editing its other values, until it is given an Insert
  Tip Radius (or `tip_corrected: true`), so that its program stays as it
  was. `false` given keeps the pitch-only depth on a new operation too.
- **Refused at Generate, in words:** a size the table does not have ("The
  thread's size is not in the thread table."), an `Rp` thread outside ("Rp
  1/2 is an internal thread; use R 1/2 for a shaft"), a multi-start thread ("The
  thread has more than one start: Threading cuts single-start threads."),
  the `custom` standard, and a depth left out for a
  partial-profile insert whose angle is not the thread's or on a
  trapezoidal thread (its correction is not known: "give the thread's
  depth"), or without `thread` of an angle other than 60 and 55 degrees
  ("A partial-profile insert's depth is known for 60 and 55-degree
  inserts: choose the thread's standard or give the thread's depth.").

| Query | Arguments | Result |
|---|---|---|
| `cam_thread_standard` | `standard` (as `thread_sizes`; `iso_metric` when left out), `designation`, `inside` (false), `length` (the length X2 is worked out over; a taper pipe thread's standard length when left out), `pitch` (the pitch the depth is for; the standard's when left out), `tool_angle` (the tool's included angle; the form's when left out), `tip_radius` (a partial-profile insert's); without `designation`, a thread typed without a standard: `pitch` needed ("Give the thread's pitch."), `tool_angle` 60 when left out | A standard thread's numbers as Threading's panel fills them: `designation`, `form` (`iso`, `whitworth`, `npt`, `trapezoidal`), `angle` (the form's), `pitch`, `diameter` (X1: the major diameter outside, the basic minor diameter inside, `d - P` for a trapezoidal nut; a taper pipe thread's at its small end outside and its opening inside), `diameter_end` (X2 over `length`), `length` (none for a straight thread given none), `taper` (the change of the diameter per mm along the axis: 0.0625, or 0), `full_depth` (a full-profile insert's at `pitch`), `depth` (the depth the generation takes when it is left out) or, when the generation would refuse it, `depth_problem` (why, in words: also a `tip_radius` below 0, the other numbers still given). Without `designation` only `full_depth` and `depth` or `depth_problem` at `pitch`, as the generation takes them without a standard (Threading's panel passes the tip the operation's depth takes). Refused in words: a size not in the table, a multi-start thread, `custom`, a `length` not above zero |
| `cam_turn_face` | `setup` (a lathe setup), `input` (`{"kind": "face", "body", "face", "occurrence"}`), `inside` (false), `sub_spindle` (false: the main spindle's work coordinates) | The face in the setup's work coordinates as the generation measures a threaded face for the values left out, and as the panel fills Z Start, Z End and X1 from it: `z_start` (towards the face), `z_end` (towards the chuck), `diameter` (the largest outside, the smallest in a bore); `thread` when the model has one on the face ([The threads CAM reads from the design](manufacturing.md#the-threads-cam-reads-from-the-design)). Refused in words: a setup not on a lathe, a body not in the design, a face not on the turned profile |

Tests: `core/model-cam/src/cam/threading.rs` (the forms' depths, the tip
correction, X1 and X2 of standard threads, refusals; without a standard
at 60 and 55 degrees and refused at others, the effective tip),
`core/cam/src/turning/threading_2782_tests.rs` (a taper outside and in a
bore along its cone, coming away along X before going back along Z; a
straight thread keeping its cycle; a steep cone refused),
`core/model-tests/cam/src/threading_2782_tests.rs` (the queries' numbers
and refusals; the face's values as the generation takes them and a size
after the face; the depths of the metric, Whitworth, NPT and trapezoidal
forms, a partial-profile insert's, an explicit depth winning, a straight
thread typed with a 55-degree tool keeping its depth and G76; the
automatic taper over a 60.467 mm span from an X1 of its own, posted on
both turning dialects and read back, an explicit X2 winning, the
standard length; a taper in a bore),
`core/model-tests/cam/src/threading_3641_tests.rs` (a 1/2-13 UNC case,
the operation's tip in place of the tool's, zero and below zero, the
pitch-only query agreeing with Generate, an operation without
`tip_corrected` keeping its program byte for byte until it takes up the
correction), `tools/ui-cam-threading-2782-test.sh` (the panel: both fill
orders, an edited Z span and X1, an explicit X2, reopened, generated, a
bore face) and `tools/ui-cam-threading-3641-test.sh` (the field's
placeholder for both tools, typed, saved, reopened and cleared, in
Floating and Docked).

## Holes of hardware fused into a sheet

Convert to Sheet Metal keeps the mounting hole of hardware fused into the
sheet where the body has a trace of it, and warns where it has none:
[sheet_convert](sheet-metal.md#convert-to-sheet-metal-walls-that-meet-items-set-aside-and-countersinks).

## A modelled thread that does not fit its face

A modelled thread's size is its own: when a change makes its face too
wide (a hole not narrower than the size's major diameter) or too thin (a
shaft not thicker than the size's minor diameter, each limit moved
outwards by `radial_clearance`), the thread fails, and its message says
so in words, with the diameters in the design's length unit: "the
thread's size M12x1.75 does not fit its hole: the hole is Ø14 mm, not
narrower than the size's major diameter Ø12 mm; the size does not
follow the hole, so choose one that fits" (on a shaft: "does not fit its
shaft: the shaft is Ø…, not thicker than the size's minor diameter Ø…").
A cosmetic thread is made and warns as in [A thread's fit to its face:
warnings](#a-threads-fit-to-its-face-warnings).

Tests: `a_modelled_thread_in_a_hole_wider_than_its_size_says_so_in_words`
(`core/model-tests/features-holes/src/thread_fit_tests.rs`: a tapped
hole of a parameter made wider than M12x1.75).

## Holes that end on their object

A hole up to an object takes `"follow": true` in its extent:

```json
{"type": "hole", "…": "…", "flat": true,
 "extent": {"type": "to_object", "object": {"type": "face", "body": "F2.b0",
            "face": "F7:side(…)"}, "follow": true}}
```

The hole then ends on the object, a plane or a planar face continued past
its edges, instead of flat where its axis meets it: it runs past the
object and is cut off by it, its end face (`hole<i>.tip`) lying on the
object even where the object is not square to the hole (a drafted wall),
so no wedge is left under it. There is no drill point. Only round,
straight holes (simple, counterbore, countersink, counterdrill) end so:
"a hole that ends on its object is round and straight: no press fit,
taper, print shape, nut pocket or print bridging", and "a hole ends on
its target only where the target is a plane or a planar face".

The `.ipt` import writes a flat hole up to a planar face so
(`core/import/docs/ipt.md`).

Tests: `geometry.suite.hole` (`test_follow_target`: a hole down to a plane
tilted 10 degrees, its end on the plane) and the import's
`a_flat_hole_up_to_a_face_ends_on_it`.

## Taper pipe threads measured on their cone

Even a cosmetic tapering taper pipe thread (`taper`) cuts its cone out
of the face along its part (`<feature>:thread_taper(<face>)`). What is
left of the face at the marker lies past the cone, and the original
face's name stays on it; over a whole face the cone can take the face
entirely. So the `threads` query does not measure such a thread on the
face at the marker: its `start` and `end` lie over the cone, not on the
plain bore or shaft past it.

- **The face as it was.** As for a thread with an undercut, the query
  measures a cosmetic tapering thread on the face as it was before the
  thread: a thread feature's on the body before it (`thread_taper` is
  among the faces that show the thread was made there), a tapped hole's
  on the wall the hole measured before threading it (`ThreadedWall`,
  kept for a cosmetic tapering thread too, with the end of the wall's
  axis the hole starts at, `start_high`). A tapped hole's part is
  measured from that start, as the hole asks the kernel for it.
- **Copies.** A mirror's or a pattern's copy of the face, which the
  query lists with the thread (`F7:inst1(F3:hole0.wall)`), has its cone
  cut too, and what is left of it lies past the cone. It gets the
  original's span carried over: what is left of the copy at the marker
  is the image of what is left of the original, its cylinder's axis the
  image of the original's, so each of `start` and `end` keeps its place
  along that axis, and `taper_from_end` is the original's. A copy whose
  leftover piece has another length or radius than the original's (no
  image of it) is measured on itself. A copy of another size: [Taper
  threads on copies of another size](#taper-threads-on-copies-of-another-size).
- **Where it starts.** A tapering thread's entry has `taper_from_end`:
  true when it starts at `end`, where its `start_major_diameter` and
  `start_minor_diameter` are, false at `start`. As the kernel takes it:
  the end its part is measured from; over the whole face its one free
  end (no material of the body before the thread just past it, read
  with `points_inside`), else a tapped hole's start or a thread
  feature's `location`.
- **The view's rings** follow the cone: from the end it starts at, at
  the crest's start diameter (an internal thread's minor one, an
  external one's major one), narrowing into a hole and widening along
  a shaft by `taper` per length, on the face where the cone has reached
  it.
- **Drawing views** read the same `start` and `end`, so their thread
  lines and callouts lie over the cone too. Which end the thread starts
  at they take from the radii of its cut cone in the view's lines
  (`model-drawing`'s `convention.rs`); where those do not tell, from
  `taper_from_end`, not from a face that ends the thread (the opening of
  a bore it starts away from). Its lines start there from its start
  diameters, and a dimension of it measures the major diameter at its
  gauge plane, an internal thread's at that end. A pick of the line
  across one of its ends (`thread_end`) still names the query's `start`
  or `end`.

Straight threads, modelled ones (straight or tapered) and every thread that
does not taper are measured as before; `taper_from_end` is only on tapering
threads. The mock kernel takes a partial cosmetic tapering thread's part off
the face, as the OCCT facade does. Tests:
`cosmetic_taper_pipe_threads_span_their_cone` in
`core/model-tests/features-profile`; the copies in
`core/model-tests/features-holes`'s `taper_thread_copies_5546_tests.rs`
(mirrored, the body of a tapped hole mirrored: a tapering hole has no tool
body to repeat as a feature); a drawing view in
`core/model-tests/drawing-views`'s `taper_thread_span_5546_tests.rs` (Low End
and High End: the roots over the cone, from where the thread starts, the
dimension's extension lines from there).

## Cosmetic threads on a sheet shown flat

While a sheet-metal body is shown flat (its Flat Pattern item `shown` and
`valid`: the view shows the developed solid in the folded body's place),
the `threads` query also gives each of its threads where the Flat
Pattern puts it: `flat` with its `start` and `end` on the developed solid, in the body's coordinates as `start` and `end`
are. The thread's axis is carried with the planar panel whose material
it crosses, as that panel is laid out flat (`FlatPattern::placed_axis`:
its chart coordinates and depth on the folded panel give the same point
of the developed panel), so a tapped hole square to a flange lies at the
hole in the flat sheet. `flat` is null where the Flat Pattern has no
place for the thread: the material around it (5 % past a tapped hole's
wall, inside a shaft's) is not all on one planar panel (a thread on a
bend, or across a panel's edge), it runs along the sheet, or the pattern
is laid flat by triangulation, whose points have no exact place. A body not shown flat (no Flat Pattern, one not shown or
not valid) has no `flat`, and its threads are as before.

```json
{"query": "threads", "cosmetic": true}
```

```json
[{"feature": "F5", "body": "F3.b0", "face": "F5:hole0.wall", "start": [5, 10, 10],
  "end": [3, 10, 10], "flat": {"start": [12.654866776461628, 10, -2],
  "end": [12.654866776461628, 10, 0]}}]
```

(the other fields of a thread left out). The view draws a thread's rings
on a body shown flat from `flat` (none where it is null), at every
placement of the body, and from `start` and `end` on a folded body; its
log line `Cosmetic thread rings …` ends `, on the Flat Pattern` for rings
drawn there. Modelled threads, punched forms on the Flat Pattern,
drawings' Flat Pattern views and the Flat Pattern's geometry and DXF are
unchanged. A body developed by Unfold in the timeline is measured on the
body at the marker, as before: its threads are where their faces are
found there.

Code: `core/model/src/sheet/flat.rs` (`placed_axis`),
`core/model/src/document/flat_patterns.rs` (`flat_shown_axis`),
`core/model/src/document/threads.rs` (`threads_json_of`), `app/MainWindow.cpp`
(`showThreads`; `BodyDisplay::flat` in `app/OcctViewer.hpp`). Tests:
`cli.sheet_flat_cosmetic_thread_5757` (a tapped hole through a flange: no
`flat` without a Flat Pattern, with one not shown or hidden again; shown
with the base fixed, at the hole in the flat sheet; with the flange
fixed, where it is; null for a hole whose thread's material reaches the
flange's edge) and `tools/ui-sheet-flat-thread-rings-test.sh` (the
view's rings on the flat sheet while shown, on the folded hole while
hidden).

## Tapped holes in an unfolded sheet

Unfold and Refold rebuild a sheet body from its sheet: the walls of a
hole cut into the sheet are then named by the sheet's curves the hole
made (`F4:sheet_side0(F7:sheet_curve(0))`), not as the hole named them
(`F7:hole0.wall`). Where none of a tapped hole's own walls is on a body
the hole cut, the `threads` query lists its thread on each internal
cylindrical wall of that body along a sheet curve of the hole, measured
on the body at the marker: where the flange lies flat after an Unfold,
on the folded hole again after a Refold, never in a place the body no
longer has.

- **From where the hole started.** The thread starts at the end of the
  wall nearer the face the hole was placed on (`face` and
  `face_offsets` placements: a panel's `sheet_front` or `sheet_back`
  keeps its name through Unfold and Refold); for other placements, at
  the front or back of the wall's panel that the hole's start lay on
  as the hole left the body. A part along the wall is measured from
  there, as on the hole's own wall.
- **After a join.** Where a Combine joins the sheet into another body, the
  thread is listed on that body, on the wall it has there, from the side
  the hole started on.
- **On a copy.** A mirrored or patterned copy of the sheet has the thread on
  its own hole, from the side the hole started on, also once a sheet
  feature builds the copy again and where it was made of a sheet built
  again.
- **What is not listed.** A modelled thread, a tapering one or one with
  a recess: the sheet does not keep their faces.

Test: `cli.sheet_unfold_tapped_hole`
(`tools/cli/tests/sheet_unfold_tapped_hole.json`, an M6x1 cosmetic
tapped hole in the flange of the contract L, folded, unfolded with the
base fixed, refolded and rolled back to the Unfold); a join and
copies: `cli.sheet_cut_wall_names`.

## Copies of a cosmetic taper pipe thread

A cosmetic tapering thread over the whole face (no `length`: Full
Length) has a cone wider than the face all along, which takes all of
the face: only the cone's face is left. So is the copy of the face that
a mirror, a pattern, a `move` with `copy` or a `derive` makes. The
`threads` query still lists each such copy, named by the copy of the
face (`F7:inst1(F3:hole0.wall)`), as it lists the copies of a partial
thread:

- **Found by its cone.** The query looks for the copies of the thread's
  cone on the bodies at the marker: the copied cone
  (`<copier>:inst<k>(<thread>:thread_taper(<face>))`, where a mirror or
  pattern of the body or of a tapped hole's faces, a `move` with `copy`
  or a `derive` copied it) or the cone of the thread the mirror or
  pattern repeated on the copy of the face
  (`<copier>:thread_taper(<copier>:inst<k>(<face>))`), through copies of
  copies. Which copies carry the thread is decided as for any copy: a
  tapped hole's always, a thread feature's where the mirror or pattern
  repeats it, or where any of them copies a body after it.
- **Its span through the cones.** The copy's cone is the image of the
  original's: its apex the image of the original's apex, its axis
  (where the radius grows) the image of the original's (`face_cone`).
  Each of the original's `start` and `end` keeps its distance from the
  apex along the axis, and `taper_from_end` is the original's; the rest
  of the entry is the original's. A copy whose cone has another angle,
  or the material on the other side, is no image of the original's and
  is not listed; neither is one whose cone is not at the marker. A copy of
  another size: [Taper threads on copies of another
  size](#taper-threads-on-copies-of-another-size).
- **The cone among its name's pieces.** Every face the thread's cut
  leaves of its tool carries the cone's name: where the cone meets a
  hole's closed end, a flat ring of the tool's end stays beside the
  cone, and the name has pieces (`<thread>:thread_taper(<face>)#0` and
  `#1`, a body's copy `<copier>:inst<k>(<thread>:thread_taper(<face>)#1)`).
  The cones are measured on the piece that lies on a cone.

A copy of a partial thread, of a straight or a modelled thread, is listed as
before; one scaled whole with its hole or body has the thread's length and
offset scaled with it, a tapering one's span the original's scaled ([Pattern
increments](solid-features.md#pattern-increments-boundary-and-overrides)).
Tests: `core/model-tests/features-holes`'s
`taper_thread_whole_copies_5554_tests.rs` (an Rc 3/4 Full Length in a hole 22
deep: a thread feature mirrored with its hole, a tapped hole's body mirrored
and patterned; each copy's `start`, `end` and `taper_from_end` the image of
the original's).

## Recognize Threads

A thread modelled as real grooves in a body (a supplier's STEP part, a
tapped set screw hole) is plain geometry: a drawing view draws every
groove. `recognize_threads` finds such threads in a body and matches each
to a size of the thread table; `convert_threads` turns the picked ones
into cosmetic threads, so that Thread Symbols draws them by the
convention (`core/model-leaves/src/thread_recognition.rs`,
`core/model-commands/src/document/thread_conversion.rs`). In the application:
Recognize Threads… in the Browser's menu of an imported body.

```json
{"query": "recognize_threads", "body": "F1.b0"}
→ {"body": "F1.b0", "threads": [
    {"index": 0, "status": "matched", "convertible": true,
     "standard": "iso_metric", "designation": "M6x1",
     "sizes": [{"standard": "iso_metric", "designation": "M6x1", "major_diameter": 6.0,
                "minor_diameter": 4.917468, "pitch": 1.0}],
     "internal": true, "right_handed": true, "pitch": 1.0, "lead": 1.0, "starts": 1,
     "major_diameter": 6.0, "minor_diameter": 4.917468, "flank_angle": 60.0,
     "start": [6.0, 0, 0], "end": [15.0, 0, 0], "direction": [1, 0, 0],
     "length": 9.0, "turns": 9.0, "faces": ["F1:import(7)", "F1:import(8)"],
     "problems": []}]}
{"cmd": "convert_threads", "body": "F1.b0", "threads": [{"index": 0}]}
{"cmd": "convert_threads", "body": "F1.b0",
 "threads": [{"index": 1, "standard": "unified", "designation": "1/4-20 UNC"}]}
→ {"body": "F1.b0", "converted": [{"index": 0, "conversion": "F2", "thread": "F3",
    "standard": "iso_metric", "designation": "M6x1", "internal": true}]}
```

| Query | Fields | Result |
|---|---|---|
| `recognize_threads` | `body` (uid) | `body`; `threads`, each: `index` (what the command names it by), `status` (`matched`: one size fits clearly best; `ambiguous`: several fit about as well, one must be chosen; `unmatched`: none fits), `convertible` (matched and without problems), `standard` and `designation` (the matched size, else null), `sizes` (the sizes that fit, closest first: `standard`, `designation`, `major_diameter`, `minor_diameter`, `pitch`), `internal`, `right_handed`, `pitch`, `lead`, `starts`, `major_diameter` and `minor_diameter` (measured on its faces, mm), `flank_angle` (degrees, or null), `start`, `end` and `direction` (its span on the axis), `length`, `turns`, `faces` (its flanks, crests and roots and its grooves' ends: the pieces of a split face each), `problems` (why it cannot be converted as it is, in words, the geometry's refusal among them); changes nothing; takes about as long as converting the threads, and a cancel stops it; asked again while the body stays as it is, it does not try the conversions that can be made again, and `convert_threads` takes the first thread's from the try |

| Command | Fields | Result |
|---|---|---|
| `convert_threads` | `body` (uid), `threads`: each `index`, with `standard` (default `iso_metric`) and `designation` of one of its `sizes` when it is ambiguous or another of its sizes is wanted | `body`, `converted`: each `index`, `conversion` and `thread` (the features made), `standard`, `designation`, `internal`; one undo step `Convert Threads` |

- **Recognition.** Each face of the body is sampled (its mesh's
  vertices, the surface's normals). A thread's flanks are helicoids: a
  screw motion (a turn about an axis with an advance along it) carries
  them along themselves, so every normal is square to the motion's
  velocity. The motion fitted to a face's normals gives the axis, the
  lead and the hand; a surface of revolution (an annular groove, a
  fillet) fits with no advance and is no thread, and a plane, a cylinder
  or a prism fits none. Faces of one motion that follow each other along
  the axis are one thread (a face split at its seam or per turn too);
  a coaxial cylinder inside the thread's span and radii (a flat crest or
  root) belongs to it, and so do the grooves' ends where a thread
  stops inside its bore or on its shaft, between the thread's radii: flat
  ones at an end of the flanks (planes square to the axis that face back
  along the thread, or planes through the axis), and the cone the grooves
  run out along, which faces back along the thread too. A chamfer or a
  countersink where the thread starts, a shoulder that faces away from the
  thread, the walls of a slot across the turns, a cross
  bore, a bore's floor and a flat cut off the axis do not. The plain bore
  or shaft beside a thread (a face on the crests' cylinder that runs on
  past the thread, also by less than a turn, also as one face with the
  last crest) is no part of it either: the thread's span
  (`start`, `end`, `length`) is that of its flanks, roots and groove ends.
- **Measurements** in the axis's frame: the largest and smallest radius,
  the span, the side (the normals point out of the material: towards the
  axis in a hole), the flank angle (the normals' radial over axial part
  on the flanks, the median), the starts (the profile over one lead
  repeats every lead / starts) and whether it tapers.
- **Sizes.** ISO metric, unified, Whitworth, trapezoidal and tyre valve
  sizes (not the taper pipe threads, forming screws or custom sizes) fit
  when the starts are the same, the pitch is within 1 % (and 0.003 mm),
  the flank angle within 2 degrees, and the diameters within what
  tolerance classes and modelling allow: a hole's roots from 0.05 P below
  to 0.3 P past the major diameter and its crests from 0.1 P below to
  0.4 P past the minor one; a shaft's crests from 0.3 P below to 0.05 P
  past the major diameter and its roots from 0.45 P below to 0.15 P past
  the minor one (each with 0.05 mm more). The size whose major diameter
  and pitch are closest is the match when no other one is within a pitch
  of it; otherwise the thread is ambiguous and its sizes are listed. A
  hole's G size is followed by the Rp of the same size, whose profile and
  diameters are the same: the G stays the match, the Rp can be chosen
  instead (`standard` `iso_parallel`).
- **Problems** keep a thread from being converted: less than one full
  turn modelled, not all the way round its axis, tapering, grooves too
  shallow or too deep for its pitch, flanks that could not be measured,
  faces that do not lie on one helix, a face without a name. A thread
  without any of these has its conversion tried on the body, which stays as
  it is: one the command would refuse because the grooves cannot be
  replaced has that reason as its problem (`the thread's grooves cannot be
  replaced by a plain face: a face beside the grooves would be lost`) and
  is not `convertible`. An ambiguous thread has it when none of its sizes
  can be made. The query therefore takes about as long as converting every
  thread it lists.
- **The conversion** of each picked thread adds a `thread_conversion`
  feature (below), which replaces the grooves by the plain face, and a
  cosmetic Thread of the size on that face (`<conversion>:plain`), in
  the body's component at the timeline marker, all in one undo step.
  The plain face joins a plain stretch of the bore or shaft beside the
  thread where one runs on past it; the cosmetic Thread then covers the
  thread's span only: its `length` and `offset` from the
  face's low end (`location` `low_end`), measured on the face as the
  conversion left it. An end of the span within a tenth of a pitch (at
  least 0.05 mm) of the face's end takes the face's end; a thread over
  the whole face has no `length`.
  When the geometry refuses a conversion, or a picked thread has a
  problem, no certain size or a size that does not fit it, the command is
  refused and nothing changes. When the cosmetic Threads fail after the
  conversions, or a cancel stops the command, the conversions go too: the
  design, Undo and Redo are as before it. The imported base feature stays as it
  was; deleting the two features or undoing brings the grooves back. A
  body of a component placed several times is converted once, for every
  placement.

Tests: `core.model`'s `thread_recognition_tests.rs` (helicoids of the
basic profile about tilted axes, a face per turn: an M6x1 hole, a
left-hand M10x1.5 shaft, a flat crest's cylinder taken in, annular
grooves and plain bores not taken, less than a turn said, UNC and BSW
alike without a measured flank angle, a pitch no size has, a plain
stretch shorter than a turn beside the thread left out, the grooves'
flat ends and run-out cones taken in, and a floor, a flat, a shoulder
facing away, a slot's walls and a chamfer not); `thread_conversion.rs`'s
own tests (the cosmetic thread's part of its plain face; a conversion that
would lose a face of the part said by the query and refused by the
command; a cosmetic thread that fails or is cancelled after the conversion
leaves Redo as it was); the real
kernel's `core.thread_recognition.*` (`core/tests/test_thread_recognition.cpp`:
a hub's tapped radial hole into its bore, a shaft's thread and a
component placed twice, each modelled, exported to STEP and imported:
recognised, converted, drawn, undone, recomputed and reopened, the hub's
projected and section views drawing the thread once and a view with
Thread Symbols off keeping it off; plain bores and annular grooves not
taken; `stretch` and `short_stretch`: a bore tapped over 12 of its 20 mm
and over 19.4, the thread its own length, the cosmetic thread over its
span only, one undo step; `partial`, `partial_step` and `run_out`: a rod
threaded over 12 of its 30 mm; `shank8`, `shank10`, `shank12` and
`stepped12`: a thread beside a thinner, an equal and a thicker shank;
`tapped`, `countersunk`, `blind` and `counterbore`: holes; `refused`: a
thread that cannot be converted).

### thread_conversion

```json
{"type": "thread_conversion", "body": "F1.b0", "faces": ["F1:import(7)", "F1:import(8)"],
 "origin": [6.0, 0, 0], "direction": [1, 0, 0], "length": 9.0, "diameter": 4.917468,
 "groove_diameter": 6.0}
```

| Field | Value |
|---|---|
| `body` | the body |
| `faces` | the thread's faces: flanks, crests and roots, and the grooves' ends inside the material |
| `origin`, `direction` | the axis where the span starts, and its unit direction to where it ends |
| `length` | the span along the axis (mm) |
| `diameter` | the plain face's: an internal thread's minor diameter (the tapped hole's bore), an external one's major diameter (mm) |
| `groove_diameter` | how far the grooves reach from it: an internal thread's roots, an external one's (mm) |

The faces are replaced by the cylinder of `diameter` about the axis as
Replace Face replaces faces with a face of any surface type: the region
between them and the cylinder, closed by the neighbouring faces continued
along their surfaces, is added or taken away, so a cross bore, a chamfer
and every other face beside the grooves stay. Beside a shank as thick as
the thread the plain face continues the shank's cylinder; beside a thicker
one it ends at the shoulder. The new face is
`<feature>:plain` (pieces `#k`). Where the thread's crests, or else a
face of the body beside it (the plain stretch of the bore or shaft),
lie on a cylinder about the axis within 0.01 mm of that
diameter, the plain face takes that cylinder exactly and continues them
without a step. It fails, and the body stays as it was,
when the new face would not be one cylinder of that diameter about the
axis, when a face beside the grooves would go, or when the volume would
change by more than the band between the two diameters holds along the
span. Its values are measured, not sizes of the user's: none becomes a
parameter.

## Sketch holes started on a face

A hole's `sketch_points` placement takes `start`, the plane its holes
start on instead of the sketch's: a planar face, an origin plane or a
construction plane, as any plane reference. So a sketch below several
bodies places the holes of each, one hole feature per face:

```json
{"type": "hole", "diameter": 6, "extent": {"type": "distance", "depth": 8},
 "placement": {"type": "sketch_points", "sketch": "F3", "points": ["p1", "p2"],
               "start": {"body": "F1.b0", "face": "F1:top"}},
 "participants": ["F1.b0"]}
```

- Each point (also with `"all": true`) is carried along the sketch's
  normal onto the start's plane, continued past a face's edges, and its
  hole starts there; the hole's depth and its recesses are measured from
  there. The holes stay linked to the sketch and to the start: a point
  moved in the sketch moves its hole, a face that moves takes the holes'
  starts with it.
- The holes stand square to the start. They go against a face's outward
  normal, into its body, whichever way the sketch faces. An origin or a
  construction plane has no material side: from it they go against its
  normal on the side of the sketch's, the way they go from the sketch's
  plane. `flip` turns them round.
- `start` does not choose the bodies cut: `participants` (or `cut_scope`)
  does, every body the holes reach when left out. The Hole panel puts the
  picked face's body there.
- A start that stands square to the sketch fails the hole: `the hole's
  start stands square to its sketch, so the sketch's points never meet
  it: pick a face or a plane that lies across the sketch's normal`. A
  reference that is no plane is refused (`… is not a plane or a planar
  face`).
- Without `start` (holes saved before) the holes start on the sketch's
  plane, and it is not written.

Code: `core/model/src/features/hole.rs` (`HolePlacement::SketchPoints`'s
`start`, `start_normal`, `carried`). The application's side:
[app/COMMANDS.md](../../../../app/COMMANDS.md) "Hole From Sketch started
on a face". Tests:
`core/model-tests/features-holes/src/hole_start_object_6134_tests.rs`,
`cli.hole_start_object` (`tools/cli/tests/hole_start_object.json`).

## Shaft grooves

Grooves cut into a cylindrical face, a shaft's side or a bore's wall, to
the size a standard gives for its diameter: the groove of a retaining
ring, the keyway of a parallel key, or a ring groove of given sizes. The
size is read from the tables again at each recompute, so the groove
follows the shaft. The command is Shaft Groove in Solid › Create ›
Machine Elements.

| Standard | For | Sizes |
|---|---|---|
| `din_471` | retaining rings on shafts | 86 shafts from 3 to 300 mm |
| `din_472` | retaining rings in bores | 88 bores from 8 to 300 mm |
| `din_6799` | E-clips on shafts | 18 groove diameters from 0.8 to 30 mm, for shafts from 1 to 42 mm |
| `din_6885_1` | parallel keys, in the shaft and in the hub | 26 keys, for diameters over 6 up to 500 mm |
| `asme_b17_1` | square inch keys, in the shaft and in the hub | 13 keys, for diameters over 5/16 up to 6 1/2 in |

The tables are `core/model-leaves/data/shaft_grooves.json`. Each section names
its two sources and the rows left out: a row stands there only when both
sources agree and, for DIN 471 and DIN 472, when its groove's diameter
follows its depth. The keyway of a [gear's](#gear) and a
[pulley's](#pulley) bore is read from the same table.

### shaft_groove

```json
{"type": "shaft_groove", "body": "F1.b0", "face": "F1:side0", "kind": "retaining_ring",
 "near": [12.5, 0, 60]}
{"type": "shaft_groove", "body": "F1.b0", "face": "F1:side0", "kind": "retaining_ring",
 "standard": "din_6799", "size": 24, "offset": "Bearing + 2 mm", "offset_to": "far_side"}
{"type": "shaft_groove", "body": "F1.b0", "face": "F1:side0", "kind": "keyway", "offset": 5,
 "length": 32, "fit": "tight"}
{"type": "shaft_groove", "body": "F3.b0", "face": "F4:side0", "kind": "keyway", "mate": "F2",
 "mate_link": {"source": "O1", "target": "O2"}}
{"type": "shaft_groove", "body": "F1.b0", "face": "F1:side0", "kind": "custom", "width": 3,
 "diameter": 20}
```

| Field | Value |
|---|---|
| `body`, `face` | the body and its cylindrical face, a shaft's side or a bore's wall |
| `near` | the pick (mm): `offset` is measured from the face's end nearer it (else its low end) |
| `flip` | measure from the face's other end |
| `kind` | `retaining_ring`, `keyway` or `custom` (a ring groove of a given `width` and `diameter`) |
| `standard` | a ring's `din_471` (the default on a shaft), `din_472` (in a bore) or `din_6799`; a keyway's `din_6885_1` (the default) or `asme_b17_1`; not with `custom` or `mate` |
| `size` | a ring's nominal diameter (`din_6799`: the groove's), a key's width (mm); left out, the size for the face's diameter; not with `custom` or `mate` |
| `offset` | from the end to the groove (mm); default the standard's smallest margin, 0 for a keyway and a `custom` groove |
| `offset_to` | a ring's: `near_side` (default) or `far_side`, the wall `offset` runs to; the default offset has the groove's width more to the far side |
| `width` | the groove's width (mm) in place of the table's |
| `diameter` | a ring groove's bottom diameter (mm) in place of the table's |
| `depth` | a keyway's depth (mm) from the round surface's highest point, in place of the table's |
| `length` | a keyway's length (mm), round ends included; default on a shaft the longest standard key that fits from `offset` (the rest of the face where none does or the standard has no lengths), in a bore the rest of the face |
| `ends` | a shaft's keyway: `round` (form A, the default) or `square` (form B) |
| `angle` | a keyway's angle about the axis, from the direction a [spline's](#shaft_spline) tooth 1 is measured from; default 0; not with `mate` |
| `fit` | a keyway's `normal` (default), `tight` or `free`: the width's tolerance class a hole callout writes (N9, P9, H9 on a shaft; JS9, P9, D10 in a bore); the model is nominal |
| `mate` | in a bore: a shaft's keyway, whose standard, size, width and side this one takes |
| `mate_link` | the mate is another component's: the occurrence paths, as a spline's |
| `size_parameter`, `length_parameter` | the feature's own parameters (below); made by the document, left out when it is added |

**The size.** DIN 471 and DIN 472 have a ring for exact diameters: the
face's may differ by 0.01 mm. DIN 6799's clips each fit a range of shafts,
and the ranges overlap: of the clips that fit, the one with the largest
groove diameter is taken, whose groove weakens the shaft least (a 28 mm
shaft takes 24). A key fits diameters over one limit up to and including
the next. A diameter the table lacks fails the feature and names the
nearest sizes (`DIN 471 has no ring for a 23 mm shaft. The nearest sizes
are 22 mm and 24 mm: change the shaft, select a Size or use Custom Ring
Groove.`); it builds again when the diameter has a size. A given `size`
stays when the shaft changes, with a warning when it is not for that
diameter.

**The keyway's depth** is DIN 6885-1's t1 in a shaft and t2 in a hub.
ASME B17.1 puts half the key's height into each, measured from the key's
side: from the round surface's highest point that is H/2 + a in a shaft
and H/2 - a + 0.005 in in a hub, a the height of the arc over the key's
width.

**Own parameters.** The feature sets the read-only parameters
`ring_size1` or `key_size1`, the size it found, and `key_length1`, a
keyway's length (`size_parameter` and `length_parameter` in its
definition). Other values can use them, and a ring or a key placed on the
groove follows them ([Mount frames](linked-designs.md#mount-frames)). A
`custom` groove has none.

**The shape.** The body keeps its id. A ring groove's faces are `wall_a`
(nearer the end measured from), `bottom` and `wall_b`; a keyway's
`side_a`, `side_b`, `end_a`, `end_b` and `bottom`. A keyway that reaches
an end of the face is open there. The result has the frame `groove` (its
`mounts`): a ring groove's lies on the axis at the far wall, z out of that
wall into the groove; a keyway's in the middle of its bottom, z out of
the material, x along the axis. With `mate`, the shaft's keyway's frame is
moved to where the two components are assembled, as a [spline's
mate](#shaft_spline) is, and the hub's keyway lies on it.

**A mating keyway when components change.** Replace Component of the shaft
finds the mate again on the replacement, a keyway for a keyway: a ring's
groove or a keyway that mates itself is no counterpart. Without one the
mate is listed as not found, and the hub's keyway fails in words (`the
component it mates with has no such keyway: pick the shaft's keyway`) until
it is given another mate. Save Component as Design of the hub writes the
mate's `standard`, the `size` its keyway found, its typed `width` (unless
the hub's keyway has one) and the `angle` the two have where they are
assembled into the hub's keyway as its own values, and lists the mate among
the references (`kind` `mate`). It is refused, naming the hub's keyway,
when the shaft's keyway has no result. Save Component as Design of the
shaft with `replace` is refused while a hub outside it mates with its
keyway ([Linked designs](linked-designs.md#replace-component);
`document/replace_component/picks.rs`, `document/spline_mate.rs`).

**Warnings,** the groove is built: a `size` for another diameter; a ring
groove nearer to an end of the face than the standard's smallest margin; a
shaft's keyway shorter than the shortest standard key of its width.

**Refused, in words:** a field the kind does not take; a `custom` groove
without its width and bottom diameter; a key's standard for a ring or a
ring's for a key; a shaft's standard in a bore or a bore's on a shaft; a
size the table lacks, with the nearest; a groove that starts before or
runs past the end of its face; a bottom not below the shaft's surface or
not outside the bore's; a keyway as wide as the shaft, or as deep as its
middle, or too short for its round ends; `ends` in a bore; a `mate` on a
shaft, or one that is no shaft's keyway, or that is no longer there; a
face that is not round; lengths not greater than zero and negative
offsets.

A [hole callout](drawing-annotations.md#hole-callouts-and-the-reference-look)
on a groove's face writes its designation, then its width and its bottom's
diameter or its depth: `DIN 471 - 25` and `1.3 H13 × Ø23.9 h12`; `DIN
6885-1 - 8 × 7 × 32` and `8 N9 ↧ 4 +0.2/0`. A given value has no tolerance,
a `custom` groove one line (`3 × Ø20`).

### shaft_groove_sizes

| Query | Fields | Result |
|---|---|---|
| `shaft_groove_sizes` | `face` (`{"body", "face"}`, a shaft's side or a bore's wall) and optionally its `component` (the active one without it); or `diameter` (mm) and `hole` (a bore's; default false). Optional `kind` and `standard`: only those | what the standards have for it: `diameter`, `hole`, `length` (the face's; null for a `diameter`), `standards` and `fits` (the width's tolerance class of each `fit`) |

Each of `standards` is one that applies to a shaft or a bore as given:
`standard`, `name` (`DIN 471`), `kind`, `by_diameter` (the size a groove
without `size` takes, or null), `message` (null, or why there is none, as
the feature fails) and `sizes`, all of the standard's:

- a ring's: `size`, `label`, `from` and `to` (the diameters it is for),
  `ring_thickness`, `width` and `width_tolerance`, `diameter` (the
  groove's bottom) and `diameter_tolerance`, `margin`;
- a key's: `size`, `label` (`8`, an inch key's `1/4 in`), `over` and `to`
  (the diameters it is for), `height`, `width`, `depth` (at the diameter
  asked for) and `depth_tolerance`, `lengths` (the standard's).

Code: `core/model/src/features/shaft_groove.rs` (the feature, its
messages and the callout's lines),
`core/model-leaves/src/features/shaft_groove/tables.rs` (the tables),
`core/model/src/document/grooves.rs` (parts placed on a groove),
`core/model-api/src/shaft_grooves.rs` (the query). Tests:
`shaft_groove::tables::tests` (the rows against their depths and the
second source), `core/model-tests/parts/src/shaft_groove_tests.rs`,
`core/model-tests/joints/src/mount_groove_tests.rs`,
`core/model-tests/drawing-views/src/shaft_groove_callout_tests.rs`,
`cli.shaft_grooves` (real kernel: volumes and diameters, a hub's keyway
over its shaft's with a key between them) and the UI test `shaft-groove`.

## Parallel internal pipe threads Rp

ISO 7-1 has two internal pipe threads for its one external thread, the
taper `R`: the taper `Rc` and the parallel `Rp`. The `standard`
`iso_parallel` is the parallel one, `Rp 1/16` to `Rp 6`, in a `hole`'s
`thread` and in a [thread](#thread) feature on a hole's wall:

```json
{"type": "hole", "…": "…",
 "thread": {"standard": "iso_parallel", "designation": "Rp 1/2", "modeled": true}}
```

- **Sizes:** the gauge plane's diameters of ISO 7-1, the same as `Rc`'s
  there, along the whole thread: `Rp 1/2` has the major diameter 20.955,
  the pitch diameter 19.793 and the minor diameter 18.631 mm at 14 threads
  per inch, on the 55-degree profile (modelled with flat crests and roots,
  as `G` and `Rc`). A tapped hole's bore is the minor diameter; `taper` is
  refused, and there is no tap drill to choose.
- **Inside only.** On a shaft it fails with the thread to use: "Rp 1/2 is
  an internal thread; use R 1/2 for a shaft". The `thread_sizes` query
  gives the standard `"internal_only": true`; the Thread panel does not
  offer it once a shaft is picked, nor Threading (turning) while its Side
  is Outside.
- **Class:** none in the standard; `class` is left out or `Standard`, the
  panels' label for a standard without classes. A hole callout does not
  write that label: `Rp 1/2`, and `1/2-14 NPT` or `Rc 1/2` likewise.
- `Rp` and `G` (ISO 228-1, `whitworth`) have the same basic diameters.
  `G` threads seal with a gasket or a ring, not on the thread; `Rp` seals
  on it with a taper `R` screwed in.

Code: `core/model-leaves/src/features/thread_table.rs` (`IsoParallel`,
`check_side`, `NO_CLASS`). Tests:
`core/model-tests/features-holes/src/parallel_pipe_thread_6297_tests.rs`,
`a_hole_of_a_parallel_pipe_thread_is_called_out_as_rp` in
`core/model-tests/drawing-views/src/hole_callout_tests.rs`,
`cli.parallel_pipe_thread` (`tools/cli/tests/parallel_pipe_thread.json`),
step 4 of `tools/ui-scripts/thread-size.mitcad-ui`.

## Finer metric pitches of ISO 261

Where the pitches of ISO 261's table are not fine enough, its clause 5.4
provides for finer ones. The ISO metric sizes (`iso_metric`; `thread`,
`hole`, hole callouts, `cam_thread_standard`, `thread_sizes`) have 64 of
them:

| Pitch (mm) | Sizes |
|---|---|
| 0.5 | M6 to M12, M14 to M18, M20, M22 |
| 0.75 | M12, M14 to M18, M20, M22, M24 to M28, M30, M32, M33 |
| 1 | M26, M32, M33, M38, M39, M40, M45, M48, M50, M52, M55, M56, M60, M64, M68, M72, M76 |
| 1.5 | M85 to M130 (each size listed), M140, M150 |
| 2 | M160, M170, M180, M190, M200 |

- **The rule:** on the table's own diameters but 35 mm and those added
  later ([Third choice and lock nut
  threads](#third-choice-and-lock-nut-threads)), each of 0.5, 0.75,
  1, 1.5, 2 and 3 mm that is finer than the size's finest pitch of ISO
  261's table, up to Table 1's largest diameter for the pitch: 0.5 mm to
  22, 0.75 mm to 33, 1 mm to 80, 1.5 mm to 150, 2 mm to 200, 3 mm to 300
  mm (at 3 mm every size has it already). `M24x0.5`, `M35x0.75`,
  `M160x1.5` and `M220x2` are not sizes: use a `custom` thread.
- They are sizes like the others: the same basic profile (`M10x0.5`: minor
  diameter 9.458734, pitch diameter 9.675240 mm) and classes. The size
  alone (`M10`) is still the first pitch.
- **What was there before stays as it was.** A scaled copy of a tapped
  hole (`size_step`) takes one of them only when the hole's own thread is
  one: M50x1 at 45 mm is M45x1, M50x0.75 at 45 mm M45x1.5 as before. A
  `custom` thread without a designation is named by its numbers (`50x1`)
  at these sizes too.

Code: `core/model-leaves/data/threads.json` (`clause_5_4` names them in each
size), `core/model-leaves/src/features/thread_table.rs` (`addition`). Tests:
that file's, `core/model-tests/features-holes/src/clause_5_4_threads_7006_tests.rs`,
steps 1 and 4
of `tools/ui-scripts/thread-size.mitcad-ui`.

## Holes to the next space

A hole with the extent `{"type": "to_next"}` (Extents: **To Next** in the
Hole panel) goes through the first material along its axis and ends in the
space behind it: in a bore that crosses it, between two flanges, or past the
bodies where nothing is behind.

```json
{"type": "hole", "…": "…", "extent": {"type": "to_next"}}
```

- The first material is the nearest solid piece the hole would take out of
  its participants. The hole runs until the whole of it is out of that
  piece, also where the wall it leaves by is round and the hole's rim meets
  it deeper than its axis does; the material on the far side of the space
  stays.
- It has no depth: the hole follows the bore or the wall when they move.
  Each position has its own end.
- The end is flat and lies in the space, halfway to the next material, so it
  leaves no mark on a body. There is no drill point.
- Any kind of hole takes it (counterbores, taps, press fits, print shapes).
- "To Next finds no material ahead of the hole": nothing of the participants
  lies along the axis. A hole into a sheet body (`surface` bodies) takes a
  distance or `through_all`.
- A hole callout gives the length of its wall as its depth.

The `.sldprt` import gives a through hole that ends in a bore so.

Code: `depth_to_next` in `geometry/src/hole.cpp`, `HoleExtent::ToNext`
(`core/model/src/features/hole.rs`). Tests: `geometry.suite.hole`
(`test_to_next`).

## Taper threads on copies of another size

A cosmetic tapering thread on a copy that a pattern makes in another size
is listed by the `threads` query at the size the copy takes (an Rc 3/4 at
50 %: Rc 1/4), with its `start` and `end` where the copy's own cone was cut,
over the whole face or a part of it. The name of the copy's cone tells how the cone
came there:

- **Copied with its body** (`F7:inst1(F4:thread_taper(F3:hole0.wall))`, a
  body patterned with a Size per Step or a `scale`): the cone was scaled with
  everything else. `start` and `end` keep their distances from the cone's
  apex times the factor, and `radius` is the original's times it.
- **Cut again on the copy** (`F5:thread_taper(F5:inst1(F3:hole0.wall))`, a
  pattern or mirror of the hole and its Thread feature): the copy of the
  hole may have another diameter or depth, by a Size per Step or by a table
  pattern's row, and is then no image of the original. The pattern keeps
  each face it cuts such a cone into as it was before (`threaded_walls`, as
  a tapped hole keeps its own), and the thread is measured on that. The cone
  is that of the size the copy takes ([Thread features on copies of another
  size](#thread-features-on-copies-of-another-size)): on a hole built again
  as deep as the original it may meet the wall before the thread's end, and
  `end` is the thread's. Over the whole face, the end it
  starts at (`taper_from_end`) is the wide end of an internal cone, the
  narrow one of an external cone.

A copy of such a copy (its body mirrored or patterned after it) has that
copy's span carried over. A copy of the original's size is listed as
before. Tests: `core/model-tests/features-patterns`'s
`copied_threads_6736_tests.rs`; on the real kernel `cli.copied_threads`
(`tools/cli/copied-threads-test.py`: a hole patterned with its thread and a
body, at 50 % and 100 %, whole and 15 mm long, each thread against the ends
of its cone).

## Thread features on copies of another size

A pattern or mirror that repeats a `thread` feature together with the
feature it is on, and scales the copies (a `size_step`, a `scale`), cuts the
thread again on each copy at the size the copy takes, as a tapped hole's copy
has it ([`size_step`](solid-features.md#pattern-increments-boundary-and-overrides)): the size of
the thread's series at or below its major diameter times the copy's factor, a
custom thread's major diameter times the factor at its own pitch. This holds
for a cosmetic thread (what the `threads` query lists, and the cone of a
tapering one) and for a modelled one.

```json
[{"cmd": "add_feature", "def": {"type": "thread", "modeled": true,
  "faces": [{"body": "F1.b0", "face": "F2:hole0.wall"}],
  "thread": {"designation": "M10", "class": "6H"}}},
 {"cmd": "add_feature", "def": {"type": "rectangular_pattern",
  "objects": {"type": "features", "features": ["F2", "F3"]},
  "direction1": {"axis": "x", "quantity": 2, "distance": 25, "size_step": 80},
  "distance_type": "spacing"}}]
```

The copy is an M8 thread in a hole 0.8 times as wide.

- **Lengths along the axis** (`length`, `offset`, a fade's and an undercut's
  given ones): the feature's own on the wall of a hole that is built again
  with its own depth, times the factor on a face scaled whole (a boss, a
  hole of a `scale` about the centre of mass, a mirror's image).
- **Diameters:** a given `chamfer_diameter` and undercut diameter are
  multiplied by the factor. Given profile `diameters` are the original
  size's, so the copy has its own size's. The clearances stay as given.
- **No such thread:** a copy that no size of the series is small enough for
  has its hole or boss without the thread, and the pattern warns `copy <n> is
  left without its thread: its thread has no standard size as small as the
  scaled copy in the same series`. So has a copy that the size cannot be
  modelled on (a series with few sizes, whose next one is too small for the
  hole), with that reason.
- The pattern refuses a thread alone: `a thread is scaled only together with
  the feature it is on: add that feature to the pattern`. Fillets, chamfers
  and drafts among the features are refused with a scale as before.
- `compute` `optimized` cuts such copies as `adjust` does; it would copy the
  thread's own faces scaled, to a pitch no size has.

A copy of the original's size has the original's thread, as before. A body
patterned with a scale is scaled with its modelled threads.

Code: `core/model/src/features/dressup_copies.rs` (`Moved::thread_scale`),
`ThreadScale` in `core/model/src/features/thread.rs`,
`Document::copied_thread`. Tests: `core/model-tests/features-patterns`'s
`scaled_thread_features_6741_tests.rs`; on the real kernel
`cli.scaled_thread_features` (`tools/cli/scaled-thread-features-test.py`).

## A thread patterned alone

A pattern or mirror of a cosmetic Thread feature without the feature that
made its face (a Table Pattern and a pattern at points too) puts the thread
on the faces at the places its own face goes to, such as the other holes of
an earlier pattern of the plain hole. Those faces are named by what made them
(`F4:inst1(F3:hole0.wall)`), which does not tell of the thread, so the
pattern keeps each with its result: the thread, the body, the face, and the
face's cylinder as it was before the thread (`placed_threads`, not in any
answer), and on a copy of another size what the thread was scaled by.

The `threads` query lists the thread on each of them under the Thread
feature, with its size, class, hand, part and end chamfers. What the thread
took of a face, by an end chamfer, an undercut or a tapering thread's cone,
is named by the pattern (`F6:thread_taper(F4:inst1(F3:hole0.wall))`); a
tapering thread or one with an undercut is measured on the face as it was. A
later pattern or mirror of the body, or of its faces, copies the thread with
them, and so do a `move` with `copy` and a `derive` of the body; one of the
hole's features alone does not. A face that already has the
thread (its hole was patterned with it) is listed once, and one that another
Thread feature threads itself under that feature only. With `"compute":
"optimized"` a straight cosmetic thread alone is put on the faces the same
way (it makes no faces to copy but those of its ends).

[Print appearances](printing.md#print-appearances) read the same faces: their
kind `threads` takes them, what the thread made of them and their copies with
the body.

A mirror or pattern of the hole, its pattern, the Thread feature and the
thread's own pattern together threads every copy of the holes. The copies of
the holes are named by the hole's pattern (`F7:inst1(F4:inst1(F3:hole0.wall))`)
and those of the thread by its own (F6), so no body has the face by the name
the thread's copy looks for: each threaded face without a copy of its name is
then looked for at its place too, a modelled thread's as a cosmetic one's. A
cosmetic thread is listed there as above. A copy with no face at its place
either is left out with a warning, as before.

With a Size per Step or a `scale`, that pattern or mirror threads each copy at
the size the copy takes, as one of a hole and its thread does, and the
`threads` query lists that size there: an M10 at 80 % as M8, an Rc 3/4 at
50 % as Rc 1/4 with the start diameters of its cone. A thread's length and
offset stay their own on a hole, which is built again, and are scaled on a
boss, which is scaled whole. The copies of the body after that take their
size from the thread's own, by both factors. A copy that no size of the
series is small enough for is left without its thread, with a warning, and
is not listed.

Code: `thread_copy` and `keep_placed` in
`core/model/src/features/dressup_copies.rs`, `threads_put_by_place`
(`"optimized"`) in `core/model/src/features/pattern.rs`,
`core/model/src/document/threads.rs`, `carry_placed` in
`core/model/src/document/copied_holes.rs`. Tests:
`core/model-tests/features-patterns`'s `placed_threads_6742_tests.rs`; on the
real kernel `cli.placed_threads` (`tools/cli/placed-threads-test.py`: an M10
and an Rc 3/4, whole and 15 mm long, over four holes by a Rectangular and a
Table Pattern). The four features mirrored or patterned:
`repeated_placed_threads_6745_tests.rs` and `cli.repeated_placed_threads`
(`tools/cli/repeated-placed-threads-test.py`). At another size:
`scaled_copy_at_place` in `dressup_copies.rs`, `ThreadOf::put_at` in
`threads.rs`; `scaled_placed_threads_7129_tests.rs` and
`cli.scaled_placed_threads` (`tools/cli/scaled-placed-threads-test.py`).

## A custom thread's own profile diameters

A modelled custom thread has two sets of diameters. `custom.major` and
`custom.pitch` are its size: its name, its callouts and its axial pitch.
`diameters` is the profile that is cut (its minor diameter, its major one
and the pitch diameter between them), calculated from the size when left
out. A thread that gives them needs no calculated profile, so a pitch too
coarse for one is no fault there: one turn of 30 mm over a rod 20 mm across
with a root of 10 mm is

```json
{"cmd": "add_feature", "def": {"type": "thread",
  "faces": [{"body": "F2.b0", "face": "F2:side0"}],
  "thread": {"standard": "custom"},
  "custom": {"designation": "M20x30", "major": 20, "pitch": 30},
  "diameters": {"major": 20, "minor": 10, "pitch": 15}, "modeled": true}}
```

and `custom.major` 35 cuts the same solid. The checks of such a thread:

- every size finite and greater than zero, and the diameters growing from
  the minor to the pitch to the major one;
- the flanks, half a pitch wide at the pitch diameter and at the basis's
  angle, reach the major and the minor diameter before they meet ("the
  thread's flanks meet before its major diameter: ...");
- the clearances leave the given profile its core and its crests;
- the fit warning compares the face with the given diameters, and a
  `shell` keeps clear of the given root.

Without `diameters` the calculated profile still needs its core: the same
size at 20 mm is refused ("... is too coarse for its diameter of 20 mm: the
60-degree profile leaves no core ..."). The default end chamfer of a custom
thread goes past the root that is cut, the given one where there is one. A
root so near the axis that nothing of the shaft's end would be left asks for
a `chamfer_diameter`.

**The `threads` query** lists the size's `major_diameter`, `minor_diameter`,
`pitch_diameter` and `pitch` as before, the middle two null where the size's
calculated profile has no core. A thread feature that gives its diameters
also has

```json
"profile": {"major_diameter": 20, "minor_diameter": 10, "pitch_diameter": 15}
```

so that the basic size and the geometry stay apart. Where `minor_diameter`
is null, the view's cosmetic rings and the drawing's thread lines take the
profile's.

**The `thread_profile` query** (`major` and `pitch` in mm; `basis` as a
custom thread's, ISO metric when left out; `internal`, false when left out)
gives the calculated profile of a custom size: `major_diameter`,
`minor_diameter` and `pitch_diameter`, the last two null where the pitch
leaves no core. The Thread panel starts a profile of its own from them.

**The `thread_chamfer` query** takes the optional `diameters` (`major`,
`minor` and `pitch`, mm) for `custom`: the default chamfer goes past that
profile's root.

Code: `ThreadData::custom_with_profile` and `has_core`
(`core/model-leaves/src/features/thread_table.rs`), `CustomSize::data_for`,
`check_diameters` and `check_flanks` (`core/model/src/features/thread.rs`),
`core/model/src/document/threads.rs`, `core/model-api/src/threads.rs`. Tests:
`core/model-tests/features-holes`'s
`explicit_profile_threads_7288_tests.rs`; on the real kernel
`cli.explicit_profile_thread_7288`. The Thread panel:
`app/command-notes/thread-profile.md`.

## Third choice and lock nut threads

The thread table (`thread`, `hole`, hole callouts, `cam_thread_standard`,
`thread_sizes`) has every diameter and pitch of ISO 261:1998's table, the
trapezoidal sizes of ISO 2902 and ISO 2904 up to 300 mm, and the
trapezoidal threads of rolling bearings' lock nuts and sleeves (ISO 2982).
Of them, these came after the first table:

| Standard | Sizes |
|---|---|
| `iso_metric` | M58, M62, M65 and M75 at 4, 3, 2 and 1.5 mm; M70 at 6, 4, 3, 2 and 1.5; M78x2, M82x2; M135 and M145 at 6, 4, 3 and 2; M155, M165, M175, M185, M195, M205, M215, M225, M235 and M245 at 6, 4 and 3; M210 and M230 at 8, 6, 4 and 3; M255, M265, M275, M285 and M295 at 6 and 4; M270 and M290 at 8, 6 and 4 |
| `iso_metric`, 8 mm pitch | M125, M130, M140, M150, M160, M170, M180, M190, M200, M220, M240, M250, M260, M280, M300 |
| `trapezoidal` | Tr85 to Tr200 every 5 mm and Tr210 to Tr300 every 10 mm, three pitches each, the preferred one first (`Tr100x12`, `Tr100x4`, `Tr100x20`) |
| `trapezoidal`, lock nuts and sleeves | `Tr210x4`, `Tr220x4`, `Tr230x4`, `Tr240x4`, `Tr250x4`, `Tr260x4`, `Tr280x4`, `Tr300x4`; Tr320 to Tr500 every 20 mm at 5 mm (`Tr320x5`) |

- **No coarse pitch, no bare size.** The new ISO metric diameters and
  Tr320 to Tr500 have no coarse or preferred pitch in their standards:
  `M65` fails ("M65 has no coarse pitch: give its pitch too"), `M65x2` is
  the thread. `thread_sizes` marks such a size `"pitch_required": true`.
  The sizes that were there before keep their first pitch for the size
  alone: `M125` is `M125x6`, and `M125x8` is the last of its size.
- **What was there before stays as it was.** A scaled copy of a thread
  that the table had before (`size_step`, Scale) never takes one of these
  sizes: M64x2 at 65 mm stays M64x2. A copy of one of them takes the
  nearest pitch of the size: M65x2 at 62 mm is M62x2. A `custom` thread
  without a designation keeps its numbers for its name (`65x2`) at these
  sizes, and a design's custom thread stays custom.
- Bearing sleeves above 500 mm (Tr530x6 to Tr1060x8) are not sizes: use a
  `custom` thread based on `trapezoidal`.

```json
{"cmd": "add_feature", "def": {"type": "thread",
  "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
  "thread": {"designation": "M65x2", "class": "6g"}}}
```

Code: `core/model-leaves/data/threads.json` (`later` names the added
pitches in each size, `no_coarse` marks a size without a coarse pitch),
`core/model-leaves/src/features/thread_table.rs` (`addition`,
`needs_pitch`). Tests: that file's,
`core/model-tests/features-holes/src/clause_5_4_threads_7006_tests.rs`,
step 1 of `tools/ui-scripts/thread-size.mitcad-ui`.
