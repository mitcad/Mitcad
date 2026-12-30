<!-- SPDX-License-Identifier: MIT -->
# Wings and wing structures

The shared model of the Wing feature's outer shape and of Wing Structure
(mitcad#7196): the definitions, the identities, the conventions and which code
has what. It is for those who work on these tools or build another one on the
evaluated wing. The airfoils are in [airfoils.md](airfoils.md); the commands
for agents and scripts in
[solid-features.md](../core/model-api/src/reference/solid-features.md).

| Code | What it has |
|---|---|
| `core/wing/` (`mitcad_wing`) | The evaluated wing: pure geometry, no kernel, no parameters |
| `core/model/src/features/wing.rs`, `wing/` | The Wing feature: definition, section edits, solids |
| `core/model/src/features/wing_structure.rs`, `wing_structure/` | The Wing Structure feature |
| `core/model/src/document/wing_structures.rs` | What the document makes of a structure's bodies: names, folders, components, materials, the reference wing |
| `core/model-api/src/wings.rs` | `wing_info`, `wing_sections` |
| `core/model-api/src/wing_structures.rs` | `wing_structure_info` |
| `app/commands/WingCommand.cpp`, `WingStructureCommand.cpp` | The panels |

## Axes

All lengths are millimeters, all angles radians inside and degrees where a
person reads them. A wing's own coordinates are those of the root's plane:

- `x` along the root's chord, towards the trailing edge;
- `y` up through the section;
- `z` along the span, from the root (0) outwards, never negative.

The origin is the root's quarter chord. Every station lies parallel to the
root's plane, so neighboring panels share one section and meet without a gap
at any dihedral. A span is the **projected** one, along `z`.

A half stands on one side of the root's plane: side 0 along the plane's
normal, side 1 (mirrored) against it. The same numbers describe both; only
the feature turns `z` into `+z` or `-z` along the normal. A negative span in a
definition is side 1.

## The Wing definition

The fields of a single panel are as they always were, and a design that has
them opens, computes and is saved unchanged:

`plane`, `center`, `at`, `links`, `operation`, `participants`, `span`,
`root_chord`, `tip_chord`, `sweep_angle`, `dihedral_angle`,
`incidence_angle`, `twist_angle`, `twist_axis_ratio`, `root_profile`,
`tip_profile`, `trailing_edge`.

New fields, each left out when it has its default:

```json
{"type": "wing", "plane": "xy", "root_chord": "300 mm", "incidence_angle": "2 deg",
 "root_profile": {"type": "naca_four_digit", "…": "…"},
 "root_name": "Root",
 "sections": [
   {"id": "p1", "name": "Inner", "station_name": "Station 1",
    "span": "400 mm", "sweep_angle": "0 deg", "sweep_reference_ratio": "25 %",
    "dihedral_angle": "2 deg", "chord": "260 mm", "incidence_angle": "2 deg",
    "twist_axis_ratio": "25 %", "profile": {"type": "naca_four_digit", "…": "…"},
    "trailing_edge": {"type": "sharp"}},
   {"id": "p2", "span": "350 mm", "twist_angle": "-2 deg", "profile": "previous"},
   {"id": "p3", "span": "250 mm", "profile": "root"}],
 "wingtip": {"type": "rounded", "extension": "20 mm", "separate_body": true},
 "symmetry": "both",
 "bodies": "joined",
 "operation": "new_body"}
```

- **A section** is a panel and the station at its outer end; its `name` is the
  panel's, by which its body, the table of the sections and every message
  call it (*Panel 2* without one). The inner end is the section before it, or
  the root. `sections` takes the place of `span`, `tip_chord`, `sweep_angle`,
  `dihedral_angle`, `twist_angle` and `tip_profile`: a definition with both
  is refused, one with neither too.
- **Left out in a section:** `chord` is the chord of the station before,
  `sweep_angle`, `dihedral_angle` and `twist_angle` are 0,
  `sweep_reference_ratio` is 0.25, `twist_axis_ratio` and `trailing_edge` are
  the wing's, `profile` is `"previous"`.
- **`profile`** is `"previous"`, `"root"` or an airfoil of its own.
- **The angular driver.** A section has `incidence_angle` (the station's own
  incidence) or `twist_angle` (its incidence less that of the station
  before), or neither (no twist). Both at once are refused.
- **`sweep_reference_ratio`**: the point of the chord whose line has the
  sweep angle, 0 the leading and 1 the trailing edge, 0.25 by default.
- **`chord_distribution`**: `{"type": "linear"}` (the default, not kept) or
  `{"type": "elliptical"}`, below.
- **Signs.** All spans have one sign.
- **`symmetry`**: `"half"` (default), `"mirrored"` (the other side) or
  `"both"`.
- **`bodies`**: `"joined"` (default: one solid), `"halves"` (only with
  `both`) or `"panels"`. The last two only with the operations New Body and
  New Component.

### Identities

- A section's `id` is `p` and a number from 1 to 499 that is not used again
  within the feature while it is in the list. A single panel in the old fields is `p1`.
- **Parameters.** The slots of `p1` are the old fields' (`span`, `tip_chord`,
  `sweep_angle`, `dihedral_angle`, `twist_angle`, `tip_profile.…`), so that a
  wing that gets a second section keeps its parameters, their names and what
  uses them. What `p1` has beside them and every other section's slots are
  `sections[p2].span`, `sections[p1].incidence_angle`,
  `sections[p2].profile.thickness_ratio`,
  `sections[p2].trailing_edge.thickness`,
  `sections[p2].chord_distribution.start_ratio`. A wingtip's are
  `wingtip.extension`, `wingtip.alignment.chord_ratio` and so on.
- **Faces.** `upper`, `lower`, `trailing_edge` of `p1` and `root`, `tip` as
  always. Other panels' are `upper(p2)`, `lower(p2)`, `trailing_edge(p2)`.
  `tip` is the outermost flat end, whichever section it ends. The mirrored
  half of `both` adds `m`: `upper(m)`, `upper(p2,m)`, `tip(m)`; a mirrored
  half alone has the plain names. A wingtip's faces are `wingtip_upper`,
  `wingtip_lower`, `wingtip_trailing_edge`, `wingtip_side` (a rounded cap's
  one surface), with `(m)` on the mirrored half; the flat end of a tip that
  has one is `tip`. A guided wingtip and a winglet have the first three and
  `tip`; a guided one whose curves meet has no `tip`. A separate body's flat
  ends are `end(p2)` (its outer end) and `start(p2)`, a separate wingtip's inner one `wingtip_base`; the wing under a
  separate wingtip ends in `end(pN)` of its last panel, as `tip` is the
  wingtip's. In the code the key is `RoleKey::Panel(PanelKey)`: `p2`, `p2,m` or
  `m`.
- **Bodies.** `b0` is the joined solid, or the first half. The mirrored half
  is `b500000`. Separate panels are `b<number>` and `b<500000 + number>`,
  separate wingtips `b499000` and `b999000`. Several bodies are named after the
  feature and what they are: `Wing1 Panel 2` (with the panel's own name when it
  has one), `Wing1 Wingtip`, the mirrored half's with `(mirrored)`. They are in
  a body folder with the wing's name, which follows a rename of the wing; a
  body moved to another folder stays there.

### Chord distribution

A panel's chord goes from the chord `cA` of its inner end to `cB` of its outer
end evenly along the projected span (linear) or along an arc of an ellipse
(elliptical). With `s` from 0 to 1 the share of the panel's span, the arc runs
from its wide end (`t = 0`) to its narrow end (`t = 1`):

- a panel that narrows outwards has `t = s`, so
  `c(s)² = (1 − s²) cA² + s² cB²`: it leaves the inner end evenly and narrows
  ever faster towards the outer one;
- one that widens outwards is the same seen from its outer end: `t = 1 − s`,
  `c(s)² = (1 − t²) cB² + t² cA²`;
- equal end chords give a constant chord.

`start_ratio` and `end_ratio` (both or neither, each 0 % to 100 % and
different) say where on the arc the inner and the outer end are, `tA` and
`tB`. Then `t = tA + s (tB − tA)` and
`c(s)² = cA² + (t² − tA²) / (tB² − tA²) · (cB² − cA²)`; left out they are 0 %
and 100 % on a panel that narrows, 100 % and 0 % on one that widens. A split
writes them: at the share `σ` the parts have `tA … tS` and `tS … tB` with
`tS = tA + σ (tB − tA)`, and are the panel to the last digit. Their end chords
can be edited as any other's.

What stays as it is on a linear panel: the end chords, the stations' places,
the incidence and the point it turns about (both change evenly along the
span), and the line at `sweep_reference_ratio`, which is straight. Every other
line along the chord bends: the leading and the trailing edge take the bend by
their distance from that point. The profile on a chord of 1 changes evenly
along the span (on a linear panel it is the blend of the two end sections at
their own sizes), its trailing edge with it. Where a split comes to lie
between two trailing edges of one own thickness on chords of different length,
the profile there is a stored one, as between two different profiles.

The solid, `Wing::section`, `Wing::surface`, the ribs, spars and checks all
have this one outline. A panel with it goes on past its last station along its
own tangent there. No chord is ever zero: a closed end is the wingtip's.

### Panel transitions

A section's `transition` says what is at the station between its panel and the
next one outwards; left out it is `break`, which is not kept. On the last
section it does nothing until another panel comes after it.

| `transition` | At the station |
|---|---|
| `break` | an edge; both panels are what they are alone |
| `tangent` | the inner panel stays as it is, and the outer one starts in its direction |
| `smooth` | both panels bend, to one direction and one curvature |

The values that change along the span (the quarter chord's place, the chord,
the incidence, the twist axis and the section's points at their own size) are
then each a cubic of the place on the panel. At an edge and at the wing's ends
its second derivative is zero; at a tangent transition the outer panel takes
the inner one's slope; at a smooth one slope and second derivative are the
same on both sides. The stations stay where they are, with their chords,
incidences and profiles. A panel with an edge at its inner end and an edge or
a tangent transition at its outer end stays the straight one it was.

- An elliptical chord distribution on either side of a transition is refused:
  it has its own course.
- Insert and Split of a panel that bends are refused: two panels in its place
  would have another shape. Set its transitions to a break first.
- A chord that falls steeply goes on falling past a tangent transition; where
  the section would be lost, the wing is refused.

### Section edits

`mitcad_model::features::wing::sections::apply(def, edit, values)` works on
any stage of a definition whose values are inputs (`WingDef<ValueInput>`) and
gives the new definition. The command `edit_wing_sections` (a stored wing) and
the query `wing_sections` (a panel's unsaved definition) both use it.

| `op` | What it does |
|---|---|
| `add` | A section outside the last: the last's span and angles, no chord of its own (it follows the last station's); profile `previous` |
| `insert` `section` | A section before `section`, straight on between its ends at half its span: the shape stays (as `split` at 50 %) |
| `split` `section` `at_ratio` | The panel in two at that share of its span; left out: 50 % |
| `remove` `section` | The section goes; the outer ones move in. The next one takes over the profile and the chord it followed |
| `duplicate` `section` | A copy after it, with inputs of its own |
| `rename` `section` `name` / `station_name` | The names; `"section": "root"` the root's |
| `move` `section` `to` | Its place in the order, 0 next to the root; every section keeps its shape and size |
| `copy_profile` `section` `from` | An own profile with the values of another station's |
| `reset_profile` `section` `profile` | `previous` or `root` |

A split keeps the shape within the section tolerance (0.000 002 of the
chord): the new station has the evaluated chord, incidence, pivot and place.
A profile that both ends share stays shared (`previous`); a blend of two
profiles becomes a stored section (`AirfoilProfile::File` with the blend's
curves and their knots, so that nothing is fitted again), as no code names it.
Its trailing edge is part of it: the new station's is `standard`. The surviving section, the outer part, keeps
its id; the new one is the inner part. A span's formula stays a formula:
`HalfSpan * 0.6` split at 25 % is `(HalfSpan * 0.6) * 0.25` and
`(HalfSpan * 0.6) * 0.75`.

Further rules of the edits:

- A new section's id is the highest number in the list and one, or the lowest
  free one when that is over 499.
- A definition in the old fields becomes one with `sections` when it is
  edited, its panel `p1`; the slots, and so the parameters, stay. Only the
  rename of the root leaves the old fields.
- What an edit does not change is written back byte for byte, a percentage
  too. A copied value takes the formula, not the parameter that has it: of a
  parameter of the wing's own its expression, without `Name =`, so that the
  copy gets a parameter of its own.
- A split writes a formula's share as a product and works a plain number out.
  The outer part keeps a `Name =`.
- The stored section of a blend already has its trailing edge: the section's
  `trailing_edge` is then `standard`.
- **No section that stays changes its own shape or size.** After a `remove` the
  next section, where its profile is `previous` or its chord left out, takes
  over those of the removed one, with their inputs. After a `move` every
  section that would follow another station than before gets what it had as its
  own: `root`, or a copy of the profile or the chord. A trailing edge that is
  left out is the wing's in every place, so nothing takes it over. A twist and
  an incidence stay as they were written.

**Names in an edit.** A value can name its parameter (`Span = 800 mm`) and
others can use the name; in a stored wing every value is such a parameter
(`sections/names.rs`).

- A split makes the span and the twist of the outer part smaller. Every other
  value of the wing that uses one of them keeps its value and its link: with
  the split at 25 %, `Span / 4` becomes `(Span / 0.75) / 4`, and `Span` alone
  `Span / 0.75`. In a stored wing the formula of the value's own parameter is
  rewritten so.
- When something outside the wing uses that parameter (another feature, a
  parameter that is no value of the wing, a drawing, a configuration), the
  split is refused in words that name it. A user parameter used in both
  places can be split: the panel then has a share of it.
- The result of a split is evaluated and compared: every other value, every
  station and the new one have to be what they were, or the split is refused.
- The model reads the values from the root outwards, and a name has to be
  given before it is used. When the value that gave one is gone after an edit
  or comes later than a use, the first value that is only the name gives it
  (`C1` becomes `C1 = 240 mm`); a formula before that one, or every formula
  when there is none, gets the value itself: `C1 * 0.8` becomes
  `(240 mm) * 0.8`. A stored wing's parameter needs none of this: it stays
  as long as a formula uses it.

**The query `wing_sections`** takes a definition (`def`, with or without
`type`) or a wing (`uid`), and the fields of the edit beside it, and answers
`{"def": {…}, "section": "p4"}`. `section` is what to select next: the new
section of `add`, `insert`, `split` and `duplicate`, the neighbor of a removed
one, else the one edited. With both, `uid` is the wing being edited, whose
parameters the values name. A refusal is a sentence.

**The query `wing_info`** (`def`, `uid` or both) answers in mm, mm² and
radians:

```json
{"half_span": 1000, "half_span_with_tip": 1012, "wingspan": 2024, "planform_area": 480000,
 "stations": [{"id": "root", "name": "Root", "at": 0, "point": [0, 0, 0], "chord": 300,
               "incidence_angle": 0, "twist_angle": null, "profile": "NACA 2412",
               "outline": [[225, 0.4, 0], "…"]}],
 "panels": [{"id": "p1", "name": "Panel 1", "start": 0, "end": 400,
             "outline": [[-75, 0, 0], "…"], "station": [[225, 0.4, 400], "…"]}],
 "mirrored_panels": []}
```

Points are in the component's coordinates, with the plane as it is at the
timeline's marker. A panel's `outline` is closed: the inner section, the trailing edge, the
outer section, the leading edge, 49 points, and 73 with the bent edges of an
elliptical chord distribution or of a transition; `developed_half_span` and
`developed_wingspan` are measured along the wing as seen from the front, a
winglet's length with them; `station` is the closed outer section, 38
points. `mirrored_panels` is there with `both`, whose `panels` and
`stations` are the first half's; a `mirrored` half's are on its own side.
`planform_area` counts every half, without the wingtips. Values that make no
wing give only `error`, a sentence; a plane that is not found gives `error`
beside the numbers, and null in place of the points.

### Wingtips

The tip starts at the last station, whose complete outline it takes. Its
`extension` is measured along `z` and comes on top of the panels' spans. All
its values are optional but `type`.

| `type` | Shape | Values |
|---|---|---|
| `flat` | The plane end of the last panel (default) | |
| `beveled` | The last panel goes on to a plane end at an angle | `extension` (the farthest point's, default 10 % of the chord), `rotation_angle` (of the end about the chord, positive: the upper edge is the longer, default 30°) |
| `rounded` | From the upper to the lower surface in a half ellipse at every point of the chord, as deep as the section is thick there | `extension` (at the thickest point; default: half the greatest thickness, a half circle) |
| `elliptical` | The section shrinks along an ellipse to a point | `extension` (default 25 % of the chord), `termination_ratio` (that point's place on the chord, default 50 %), `offset` (moved aft), `height` (moved up) |
| `raked` | A swept panel of its own to a smaller end | `extension` (default 25 % of the chord), `sweep_angle` (the quarter chord's, default 45°), `chord_ratio` (the end's chord over the station's, default 50 %), `height`, `rotation_angle` (the end's incidence less the station's), `leading_edge_radius`, `trailing_edge_radius` (the end's corners seen from above) |
| `pointed` | Straight lines to a point | `extension` (default 50 % of the chord), `termination_ratio` (default 50 %), `offset`, `height` |
| `guided` | Between two curves of the design | `leading_guide`, `trailing_guide`, `profile` |
| `winglet` | Bent up or down round a radius | `height`, `cant_angle`, `sweep_angle`, `toe_angle`, `chord`, `profile`, `twist_angle`, `junction_radius` |

`rounded` and `elliptical` leave the panel along its own surface lines, so
they are tangent to it on tapered, swept and twisted panels too. The panels'
chords stay greater than zero for every type.

- `beveled` is refused where its end would cut into the last panel: on a
  section thicker than about 17 % with the default values.
- `rounded`: each half ellipse goes round the middle between the two points
  with one curve parameter, and is as many times deeper than their distance's
  half as the extension is than the greatest half thickness.
- `elliptical`: every section parallel to the root is that of the panel gone on
  straight, shrunk towards the end point's line by the ellipse.
- `elliptical`, `rounded` and `beveled` follow the last panel gone on straight,
  so they are refused where its chord would run out before the tip's end. An
  elliptical panel narrows fastest at its outer end: from the chord `c₀` to
  `c₁` over the span `L` on a whole arc, the chord runs out
  `c₁² L / (c₀² − c₁²)` past the last station. From 240 mm to 24 mm over 400 mm
  that is 4.0 mm, and the elliptical tip's default extension is 6 mm. What
  helps: a shorter `extension`, a larger end chord (at 48 mm it is 16.7 mm, the
  default 12 mm), a longer panel, a linear chord distribution, or a `pointed`
  or `raked` tip, which do not follow the panel.
- `raked`: the leading edge and the end of the chord run straight, and every
  section is the station's own on the chord between them. With corner radii
  the chord is what the two edges, seen from above with their arcs, leave of
  it; the shape stays. Where only the leading corner is round, the trailing
  edge's two sides arrive at the end along the end itself. Without a rotation
  that face is plane; with one its lines across bow inwards, so that it has a
  normal up to the end. It is the same surface.

### Guided wingtips

`leading_guide` starts at the last station's leading edge and
`trailing_guide` at the end of its chord, both within 0.01 mm. Each is a path
as a sweep's: curves of a sketch or a 3D sketch, edges or a curve feature. A
curve on either side of the root's plane guides both halves, and its direction
does not matter.

Every section is parallel to the root and has its chord from the one curve to
the other, so the curves give the chord, the sweep, the height and the
incidence; the thickness goes with the chord.

- **The curves end apart**, at one distance from the root: there the tip has a
  flat end with `profile`.
- **They meet in a point**: the tip closes there and has no flat end.

`profile` is `"previous"` (the last station's, the default), `"root"`, an
airfoil of its own or a sketch's closed profile
(`{"sketch": "F2", "region": "r…"}`). A drawn one lies in a plane parallel to
the root, in the wing's own component, without holes, its trailing edge aft;
its size, angle and place are the curves' to give.

Refused in words: curves that cross, that start elsewhere, that turn back
towards the root, that have a corner, or that end at different distances. The
values of the definition do not have the curves, so this is found when the
wing is computed: the feature then fails with the reason.

### Winglets

A winglet goes on from the last station round a bend and then straight. Its
sections turn with it: each lies in a plane of its own, square to the winglet
as seen from the front.

| Value | Meaning | Left out |
|---|---|---|
| `height` | the length from the last station to the tip along the winglet, the bend with it, as seen from the front | the last chord |
| `cant_angle` | 0 straight outwards, 90° up, negative down; -90° to 90° | 90° |
| `sweep_angle` | the quarter chord line's, positive aft | 30° |
| `toe_angle` | the incidence where the bend ends; positive turns the leading edge to the wing's upper side | 0° |
| `chord` | the tip's | half the last chord |
| `profile` | the tip's, as a guided wingtip's | the last station's |
| `twist_angle` | the tip's incidence less the toe | 0° |
| `junction_radius` | the smallest radius of the bend | 15 % of the last chord |

The bend turns by `3t² - 2t³` of its angle, so it starts and ends without a
jump in curvature, and is `1.5 · radius · angle` long. The angle is the
greater of the cant and the cant less the last panel's dihedral. At the last
station the winglet leaves along the wing's own surface.

`developed_length` in `wing_info` is the `height`; `projected_span` and
`projected_height` are how far the tip's quarter chord is outwards of the last
station and above it.

Refused in words: a bend without a radius, one longer than the winglet, one so
tight that the section would run into itself, and trailing edges at the two
ends that do not fit together.

The ribs and spars of a Wing Structure end at the last station: they do not go
into a guided tip or a winglet.

### Tip alignment

`wingtip.alignment` puts the tip's end on the line that a point of the chord
has in the last panel, gone on past the last station. `elliptical` and
`pointed` tips have it for their end point, `raked` ones for the point at the
same share of the end's chord. `flat`, `beveled` and `rounded` ones have no
such point and refuse it.

`{"type": "leading_edge"}` (0 %), `"quarter_chord"` (25 %), `"mid_chord"`
(50 %), `"trailing_edge"` (100 %) or `{"type": "custom", "chord_ratio":
"30 %"}`, 0 % to 100 %. Left out, the tip is as described above, and so is
every design without it.

- The line is seen from above, along the root's `y`: the point's `x` over `z`.
  On a linear panel without a twist it is straight; on any other its tangent
  at the last station goes on.
- **End point** (`elliptical`, `pointed`): `x` is the line's at the tip's end,
  plus `offset`; the way up is as without an alignment, plus `height`.
  `termination_ratio` says the same thing another way and is refused beside an
  alignment.
- **`raked`:** the aligned point of the end's chord is on the line, whatever
  `chord_ratio` and `rotation_angle` are. `sweep_angle` is then measured from
  that line in the plane seen from above, positive aft, and is 0 when left
  out; together with the line's own angle it has to be less than 90°.
- The last station, its profile and the panels' `sweep_reference_ratio` are
  not touched. Nothing is stored but the choice, so the tip follows every edit
  of the panel, the profile and the extension.

`wing_info` answers `tip_alignment` with it:
`{"chord_ratio": 0.25, "line": [[x, y, z], …], "end_point": [x, y, z]}`: the
line through the last panel and on to the tip's end, without `offset`,
`height` and `sweep_angle`, and the point that the tip has there with them. A
panel's `chord_distribution` is `"linear"` or `"elliptical"`.

**Reported** (`wing_info`): the nominal half span (the panels'), the half span
with the tip, and the overall projected wingspan (twice it for both halves).

## The Wing Structure definition

```json
{"type": "wing_structure", "source": "F1",
 "panels": ["p1", "p2"], "sides": "both", "source_use": "reference",
 "skin": {"upper_allowance": "1.5 mm", "lower_allowance": "1.5 mm"},
 "ribs": [
   {"id": "r1", "name": "Ribs", "panels": ["p1"],
    "distribution": {"type": "max_spacing", "spacing": "100 mm"},
    "root_rib": true, "tip_rib": true, "boundary_ribs": true,
    "doubled": ["p1"], "double_gap": "0 mm",
    "start_offset": "0 mm", "end_offset": "0 mm",
    "exclude": [{"rib": "p1.2", "of": 6, "between": ["root", "p1"], "share": 0.333333}],
    "extra": [{"id": "x1", "panel": "p1", "distance": "130 mm"}],
    "thickness": "2 mm", "material": "wood_balsa",
    "orientation": {"type": "root"},
    "chord_start_ratio": "0 %", "chord_end_ratio": "100 %",
    "leading_edge_setback": "0 mm", "trailing_edge_setback": "0 mm",
    "clearance": "0 mm", "mode": "flat"}],
 "overrides": [
   {"rib": "r1:root", "thickness": "3 mm", "material": "plywood_birch"},
   {"rib": "r1:p1.3", "of": 6, "between": ["root", "p1"], "share": 0.5,
    "cutouts": [{"spar": "s1", "type": "none"}]}],
 "spars": [
   {"id": "s1", "name": "Main Spar",
    "section": {"type": "tube", "diameter": "12 mm", "wall": "1 mm"},
    "start": {"panel": "p1", "at_ratio": "0 %", "chord_ratio": "30 %"},
    "end": {"panel": "p2", "at_ratio": "100 %", "chord_ratio": "30 %"},
    "vertical": {"reference": "middle", "offset": "0 mm"},
    "rotation_angle": "0 deg",
    "path": {"type": "per_panel"},
    "clearance": "0.15 mm", "cutout": {"type": "hole"}, "material": "carbon_fiber"}],
 "minimum_material": "2 mm",
 "output": "bodies"}
```

`source` is an earlier Wing of the same component. The structure reads its
definition and values, not its body, so a wing that is hidden, or cut by a
later feature, gives the same ribs.

### Panels and sides

`panels` left out: all. The chosen ones are ordered from the root. `sides`
left out: those the source has; `"first"` or `"mirrored"` of a source with
both halves takes one.

`source_use`: `"reference"` (default) or `"physical"`. A wing that some
computed structure uses as its reference occupies the volume of that
structure: its bodies are left out of mass, bills of materials and of every
output that names no bodies, whether they are shown or not
(`Document::is_reference_body`). `"physical"` counts it as any body. An
answer that covers every body but these says so in `left_out` (`body`,
`name`, `reason`, `reference`, and `reference_of`, the structure's name when it
is in the design). The application says it wherever it writes a file without
the wing, in the same sentence (`app/files/LeftOutWings.hpp`): Left out:
"Wing1", the reference of "Wing Structure1". A body that is named is measured and written as any other.
A print plate prints and analyses such a wing only by an item of its own, not
with an occurrence it is placed in (`Document::left_off_plates`).

What takes all the bodies of the design, a component or a sheet, and whether
the reference is among them. The bodies a user or an agent names always are.
A component that places nothing else stands for the reference where the table
says "in if alone" (`Document::physical_instances_in`).

| Place | Reference | Why |
|---|---|---|
| Mass, center of mass, Properties, a component's body count | out | the structure and the air are its volume |
| Parts list, bill of materials, cut and shop lists, a component's Kind, a nested part's name | out | nobody makes it |
| A drawing's parts list, and its title block's material and mass | out | one sheet, one count |
| A drawing's views, section and DXF of what is shown | in | they draw what is visible |
| Export, Export Pack's design and component rows, glTF, URDF, the visible and display state choices | out | a file of parts to make |
| Export Pack's row of the wing itself | in | named |
| Save as Single Body, Save as Mesh | in if alone | it would fill the structure |
| Print plates, 3D Print, purge volumes, build volume, filament change preview, a printing service's check | out | not printed, unless a plate has it |
| Print and surface analyses, symmetry, `compare_step`, `mesh_body` without bodies | out | they check what is made |
| Interference, contact sets, hanging cables | out | parts and cables go between the ribs |
| Minimum distance to a component, obstacles of an accessibility analysis | in if alone; out of the obstacles when none are given | as above |
| CAM setup without bodies, fixtures, Nest Parts' first choice, a service's only body | out | neither stock nor holder |
| New simulation study | out; in for flow | the structure carries the load, the air flows round the wing |
| The wall behind a mounting hole | out | the screw goes into the structure |
| `bodies`, `instances`, design report, design diff, section analysis, web page, views, motion | in, marked in the queries | they show what is there |
| Unused materials and appearances | in | its own are in use |
| Links, more placements of a component, saving a component | in, with the mark | it stays a reference there |
| Copies: Copy and Paste of bodies, Paste New of a component that is pasted as its bodies, Move/Copy with Copy, Mirror and patterns of bodies, Derive | in; a reference only when the same command copies a body of its structure too, into the same instance | copied alone the wing is a body as any other |
| Joins, cuts, joint faces, outside sizes, room beside the bodies | in | modeling with the shape that is there |

A design that links this one takes the mark with the bodies: a linked base
feature's body has `reference` (`BaseBody::reference`), and a component linked
with options has it from its part's evaluation (`Extras::wing_bodies`). It
is saved with the link, kept by a link whose file is not there, read again
with it, and taken further by a design that links that one. A link saved
before it has none, and its bodies count as any body until it is read again.

Beside the mark the wing and the bodies of its structure have one text, `wing`
(`WingMark::wing`), which says that they belong together and differs for each
placement. `copy_bodies` goes by it: a copied wing has `reference` when a body
of its structure is copied with it from the same placement, and `paste_bodies`
keeps it only while one is among the bodies it is given
(`document/body_paste.rs`).

A copy that a feature makes has no mark of its own. `is_reference` follows it
to the body it was made from, which the feature's definition or result
(`Output::made_from`) tells, and looks for a body of the structure among the
bodies that the same feature copies. It therefore follows a later change of
`source_use` and of what is copied. One wing copied by one feature and its ribs
by another make the copied wing a body as any other: copy them together. A
piece that a Split Body cuts off a reference wing is a body as any other too.

Cases to know: Discard History of a component whose structure has the
output Components keeps the wing a reference there, but a later Copy and Paste
does not find that the parts belong to it, and pastes the wing as a body as any
other. So does a paste from a link saved before `wing` was stored, until the
link is read again.

The mirror of a component whose structure has the output Components has the
wing as a body as any other: its parts are in components of their own.

### Ribs

A **stretch** is what a distribution divides: each panel with
`boundary_ribs`, else all of the group's neighboring panels together. The
offsets shorten the first stretch's start and the last one's end.

| `distribution.type` | Ribs in a stretch |
|---|---|
| `count` (`count`) | That many, the stretch's two ends among them, evenly spaced |
| `spacing` (`spacing`) | From the start at that distance, and the end |
| `max_spacing` (`spacing`) | `ceil(length / spacing)` even intervals, a remainder under a millionth of the spacing ignored |
| `positions` (`positions`: `{id, distance \| ratio}`) | Only at these places, measured over all of the group's panels |

An `extra` rib is one more, in its `panel`, at a `distance` from the panel's
inner end or a `ratio` of its span; its ids and the positions' are numbered
together. Ribs at one place are one rib: of a group the boundary's before one
inside, and that before an extra one; of two groups the earlier one's, unless
they have different parts of the chord. `root_rib`, `tip_rib` and `boundary_ribs`
(true when left out) say whether the ends and the shared boundaries have
theirs. `doubled` names boundaries (`root`, `tip`, a section's id) that have
two, one on each side with `double_gap` between.

**Where the thickness lies.** A rib is centered on its place; the root's and
the tip's lie inside the wing, and one nearer to an end of the structure's
panels than half its thickness moves in as far. With both halves the root rib
is one, centered on the root's plane, unless doubled.

**Rib keys** say where a rib comes from, never its place in a list:
`r1:root`, `r1:tip`, `r1:p1` (the boundary outside `p1`), `r1:p1.3` (the
third rib inside the stretch that starts with `p1`), `r1:x1` (an extra or a
position), and `+` after the outer one of a doubled pair. On the mirrored
half the key ends in `:m`; an override, an exclusion and an extra are for
both halves unless their key says one.

**Overrides** (`overrides`) and **ribs left out** (`exclude`) stay with the
rib they were made for, and never move to another one silently. Beside the
key, one inside a stretch is stored with its place in the stretch it was in:

| Key | |
|---|---|
| `of` | The intervals the stretch had |
| `between` | Its two ends: `root`, or the id of the section whose outer end it is. The last one is named by its section too, never `tip` |
| `share` | The rib's share of the way between them, more than 0 and less than 1 |

| Now | The rib meant |
|---|---|
| An end is another one or gone: the panel split or removed, `boundary_ribs` changed | None: unresolved |
| The same ends and the same `of` | The one with the same number, also when the span or an offset changed |
| The same ends, another `of` | The one at `share`, within a millionth of the stretch: 3 of 6 is 4 of 8, and 5 of 6 at a spacing of 100 mm on 600 mm is none of those at 250 mm. No rib there: unresolved |

An unresolved one is told, with its place where it is known: the feature
warns, and the panel offers to choose a rib or to remove the values. It stays
in the definition and is used again when its rib comes back.

Who writes a definition need not know the three keys. A key alone means the
rib as the structure reads now, and the feature is stored with the rest filled
in (`DocState::settle_structure`), as is one whose rib is found by its number.
An entry in `exclude` is then the object above, else a text, `"p1.2"`. `of`
alone, as designs had it first, is taken while it is the number there is now;
with another one the rib is unresolved, for the ends are not known. `between`
or `share` without the others is refused. Whoever gives an override to another
rib changes all of them, or leaves the three out. The key of a boundary, the
root, the tip or an extra rib has none of them; without its boundary, extra or
group it is unresolved as well.

Two overrides for one rib are refused, told by the ribs they mean now: 3 of 6
and 3 of 12 are two ribs, 3 of 6 and 6 of 12 are one. Two unresolved ones are
the same only when their keys, `of` and `between` are. When two such are one
rib later, both are used, the later one over the other, and a finding says so.
A rib left out twice is left out.

The slots of an override's values tell such two apart as well:
`overrides[r1:p1.3/6/root-p1].thickness` is that of 3 of 6 between the root and
`p1`, and `overrides[r1:root].thickness` that of a rib with none of the three
keys. In an edit, an override sent by its key alone takes over the parameters
of the only one stored with that key, unless that one is sent too
(`parts::take_over`).

**Orientation.** `root` (parallel to the root), `span` (square to the panel's
quarter chord line, on an elliptical panel to the straight one between its
ends, so that a panel's ribs are parallel; at a boundary to the mean of the
two), `spar` with `spar` (square to that spar, which is `straight`, or `per_panel`: then to its
piece in the rib's panel) and `angle` with `angle` (turned about `y` from the
root's plane, positive: the trailing edge goes outwards).

**Half ribs** are `chord_start_ratio` and `chord_end_ratio`.

**The envelope.** A rib fits inside the wing less the skin. The allowance is a
true three-dimensional distance, square to the wing's surface: the outline is
where the rib's plane cuts the surface offset by it. In the plane the distance
is therefore larger where the surface leans, and it is not the section scaled
down. The upper and the lower allowance are independent, and a rib group or an
override can have its own. Where the two offset surfaces meet in front of the
trailing or behind the leading edge the outline ends there; with unequal
allowances a short line (`nose`) joins them in front. The clearance is all
round: on top of the allowances, the setbacks and a trailing edge that is not
sharp. Where nothing is left the section has collapsed, which is an error that
says so. The wing itself is never changed.

- `flat`: the outline in the rib's middle plane, extruded to a constant
  thickness with two parallel plane faces. On a tapered wing it stands out of
  the envelope on one face by a little; `wing_structure_info` gives how much
  (`edge_excess`, the corners at the trailing edge among it).
- `conforming`: the envelope itself between the rib's two faces, through the
  whole thickness: a surface through its sections in the two faces and at a
  panel boundary between them. Where the envelope is straight between them,
  the surface is too. Where it bends (a panel that twists or whose chord goes
  along an ellipse, a skin on a tapered one) the surface goes through two more
  sections, and through more again in halves, until it is within 0.000 004 of
  the chord (0.001 mm on 300 mm), and so are the ends of a rib that is cut off
  at a share of the chord. `deviation` in `mitcad_wing` says how near it is;
  only the edge at a panel boundary under a skin can be farther off, by some
  hundredths of the allowance.

### Spars

| `section.type` | Values |
|---|---|
| `rod` | `diameter` |
| `tube` | `diameter`, `wall` |
| `rectangle` | `width` (along the chord), `height` |
| `square_tube` | `width`, `wall` |
| `rectangular_tube` | `width`, `height`, `wall` |
| `upper_cap`, `lower_cap` | `width`, `thickness`, against the envelope's upper or lower surface |
| `web` | `thickness`, `lower_margin`, `upper_margin` from the envelope's surfaces |

`start` and `end` have `panel`, `at_ratio` or `at_distance` within it, and
`chord_ratio` or `chord_distance` from the leading edge. `vertical.reference`
is `chord`, `camber`, `middle` (halfway between the surfaces at that point),
`upper` or `lower`, with an `offset` upwards.

| `path.type` | The axis |
|---|---|
| `straight` | One line from the start to the end |
| `per_panel` | A line in every panel, between the points at its two stations; one body for each panel, cut off at the stations |
| `follow` | Through the wing at every section, bent where it is; `follow_sweep`, `follow_dihedral`, `follow_twist` (true when left out) let go of one |
| `custom` | A curve of a sketch, a 3D sketch or edges (`curves`, as a sweep's path) |

Caps and webs lie against the envelope: they take no `offset`, no `rotation`
and no `custom` path. A cap is flat, its two outer edges on the surface. When
both ends have a `chord_distance` the member keeps to distances between them,
else to shares of the chord. A member that follows a twisting panel bends so
often that it is within 0.005 mm of the wing's line, and so are the outer
corners of a cap or a web on a panel whose chord goes along an ellipse. With
`straight` and `per_panel` they are straight there too: they lie against the
surface at their ends and under it between them, and `follow` bends them with
it. A positive `rotation` raises the edge towards the leading edge.

A `custom` path is the body's own curve. Openings, checks and the cuts in
conforming ribs take it as a line through points of it that is nowhere more
than 0.0005 mm from it, with as many points as that needs: a clearance is
short by no more than that. The answer's `axis` has fewer, within 0.002 mm.

A straight member stays straight through every edit: when it leaves the
envelope it is reported, not bent.

**Cutouts.** `cutout.type` is `hole` (default: through, enclosed),
`slot_above`, `slot_below`, `recess_upper`, `recess_lower` or `none`. The
opening is the member's own section grown by `clearance` on every side; the
member keeps its nominal size. A slot goes out of the rib up or down in its
plane, a recess square to the member's outer side. In a flat rib the opening
clears the member through the rib's whole thickness, also when it runs askew;
where it runs so little askew that this would give the outline an edge
shorter than about 0.01 mm, the opening is wider by less than that instead.
In a conforming rib it is the clearance volume itself; a recess for a member
with corners (a cap, a bar) is that volume with its outer side moved out of
the rib, so that its floor and its sides go along the member from face to
face, and so is a slot that a member's sides go straight up or down along.
Where the members of a `per_panel` spar meet in such a rib at an angle, each
one's clearance volume goes on straight through the whole rib: the opening is
the two together, the clearance away from both members everywhere and without
a step at the bend. (For a bar whose two differ at the bend by 0.001 mm or less
they are made to meet there, wider by no more than that. Where the edges of a
bar's two pass each other within about 0.01 mm of a face of the rib, that face
keeps the short edge: without it the opening would be wider along a whole side
of the bar.)
Every other slot and recess is as in a flat rib. An override's `cutouts`
change the type or the clearance for one rib.

**Body numbers.** Rib: `group × 1 000 000 + side × 500 000 + panel × 1000 +
n`, where `n` is 0 for a boundary, 1 to 399 for a rib inside, 400 more for a
doubled rib's partner; the root and the tip have the panel 0 with `n` 0 and
1, extras the panel 0 with `n` 10 + the number of the extra. Spar: `side ×
500 000 + spar × 1000 + panel` (panel 0 for one body). A joined structure is
`b0`; when it stays in several solids, `b0` is the one with the lowest of the
numbers its parts would have, and each other one has the lowest of its own
parts'. It has a material when all its parts have the same one. Ids are `r1` to `r999`, `s1` to `s499`, `x1` to `x389`.

**Faces** are named by what they are, with the number of the body they were
made for as the key, so that a joined structure tells them apart too. A
rib's are `inner(1001003)` and `outer(…)`, and its edge's have the outline's
names: `upper(…)`, `lower(…)`, `trailing_edge(…)`, `nose(…)`, `front(…)`,
`rear(…)`. The faces of its opening for the spar 1 have `opening1_` before
them, the same in a flat rib and in a conforming one, so that what refers to
one holds when the mode changes: `opening1_round(…)` for a round member, and
`opening1_front(…)`, `opening1_lower(…)`, `opening1_rear(…)` and
`opening1_upper(…)`, the member's own names, for one with corners. A hole that
a member goes through askew has straight pieces between its two ends in a flat
rib: `opening1_side(…)` and `opening1_side2(…)`, and a second round one,
`opening1_round2(…)`; in a conforming rib it follows the member and has none, and what clears a
second piece of the spar in the same rib has a 2 behind its names there:
`opening1_round2(…)`, `opening1_front2(…)`. A
member's are `start(…)`, `end(…)` and `side(…)`, or `front(…)`, `lower(…)`,
`rear(…)`, `upper(…)` of one with corners, with `bore_` before those inside a
tube; the second straight piece of a bent one adds its number: `side2(…)`.

### Output

`output`: `"bodies"` (default), `"components"` (a component for each body, as
Components from Bodies makes them, kept in step with the structure) or
`"joined"` (what touches becomes one solid; the rest stays separate).

Ribs are named `<group> 1`, `<group> 2`, … from the root (`Rib 1` for a group
without a name), spars by their name, with the panel's for one of several;
the mirrored half's end in `(mirrored)`. A rib and its mirror image have the
same number, also when the root's is one for both halves: the mirrored ones
start with 2 then. The names follow the definition
until a person gives one. Ribs and spars are in the body folders
`<feature> Ribs` and `<feature> Spars`. A body's material is its
override's, else its group's or spar's, else what any body has; a material
set on the body itself goes before. Among the built-in ones are
`wood_balsa`, `wood_spruce`, `plywood_birch` and `carbon_fiber`; an id that
is no material of the design is refused when it is given. A design that links
this one takes these materials with the bodies (`with_materials` in
`document/wing_structures.rs`), and takes the new ones when it reads the file
again.

With `"components"` a rib that goes takes its component with it. One that has
got features, components or drawings of its own is not thrown away: the edit is
refused in words.

### Checks

Each finding has a kind, a sentence, the rib and the spar it is about, and
places to highlight.

| Kind | |
|---|---|
| `envelope` | A member leaves the envelope |
| `surface_exit` | An opening breaks through the outline although it is a `hole`, or on a side where a slot or a recess is closed |
| `little_material` | Less than `minimum_material` (left out: 2 mm) between an opening and the outline or another opening, all round but where a slot or a recess is open |
| `overlapping_openings` | Two openings of a rib run into each other |
| `spar_interference` | Two spars' members run through each other; one in the bore of the other does not |
| `disconnected` | A cutout parts a rib |
| `past_end` | A leaning rib goes past the end of the wing |
| `panel_transition` | A `per_panel` spar passes a panel that the structure leaves out, and its pieces end apart (`amount`: the gap). Or two pieces with corners are turned against each other at a station by the wing's twist: a corner of one lies more than a tenth of the thinner side from the other's (`amount`: how far) |
| `unresolved_override` | An override or a rib left out whose rib is gone, two overrides for one rib, or an override's opening for a spar that is gone |

A hole that lies wholly in another spar's is not made, and has no findings: a
joiner in a tube.

**From one panel to the next** nothing else can go wrong without being told.
Two pieces of a `per_panel` spar start and end in the same point of the wing's
one section at the station, so they are never beside each other. A bend
between them is no fault: both are cut off in the station's plane, and the
opening there is the hull of both. Caps and webs lie against the same surface
on both sides, so their sizes do not jump. A straight or a following member is
one body: where it does not suit the next panel it leaves the envelope, which
is `envelope`. That two different spars end at one station does not say that
they belong together, so nothing is said of them.

They are warnings: the structure is there to be looked at. A wall that does
not fit its tube, a collapsed section, a termination outside its panel and a
formula that is not valid are errors, and leave the design as it was: also
those that only show in the wing (a skin thicker than it, a panel it does not
have), which are worked out without the kernel before anything changes. When a
later edit of the wing or of a parameter makes a structure impossible, that
edit stands and the structure's feature fails. All of them are about geometric
fit. None says that a wing is strong enough, and the panel and the guide say
that.

### What the panel asks

`wing_structure_info` takes `uid`, a Wing Structure of the timeline, or `def`,
a definition that is no feature yet; with both, `uid` is the one being edited.
It works everything out on the evaluated wing, without the kernel. Lengths are
in mm, points in the component's coordinates. For values that make no
structure the answer has only `error`, a sentence, with `error_detail` and
`places` where there are some, and what of the definition it is about: `spars`
(ids, as in a finding), `ribs` (the ids of rib groups) and `rib` (one rib's
key), each only where it is about one. The sentence does not repeat them, and
nobody reads them out of it: the crate's error is a `Refusal`, the sentence
with their numbers. A spar's own path of edges is known in a `def` once a
preview or the feature has been computed.

| Field | |
|---|---|
| `counts` | `ribs`, `spars` (their bodies), `openings` |
| `sides` | `both`, `first` or `mirrored` |
| `ribs[]` | `key`, `name`, `body` (its number), `group`, `mirrored`, `panel` (not of the root's and the tip's), `of`, `between` and `share` (of a rib inside a stretch: what an override of it is stored with), `at` (from the root's plane), `thickness`, `material`, `mode`, `plane` (`origin`, `x_axis`, `y_axis`, `normal`), `edge_excess`, `outline` (a closed line) and `openings[]` (`spar`, `type`, `outline`) |
| `spars[]` | `id`, `name`, `material`, `section` (the nominal sizes), `cutout`, `clearance`, `opening` (the section's sizes with the clearance on both sides) and `members[]`, its bodies: `key` (`s1`, `s1:p2`, `s1:m`), `name`, `body`, `mirrored`, `panel` (of one of several) and `axis` (a line) |
| `findings[]` | `kind`, `message`, `rib` (a key), `spars` (ids), `places` (`{"kind": "point", "at": […]}`) and `amount` in mm where there is one |
| `unresolved[]` | `rib` as the override names it, `of`, and `choices`, the keys of the ribs it can be given to; `excluded: true` for a rib that was left out, with its group in `rib` |
| `note` | That these are checks of geometric fit, and no proof of strength |

A rib and a member of a computed feature have `uid`, their body, unless the
structure is joined.

## The evaluated wing

`mitcad_wing` is the one place that knows where the surface is. Features,
queries and later tools (skins, ailerons, joiners) use it instead of the
wing's body.

```rust
pub struct Station {            // one end of a panel, all values resolved
    pub name: String,
    pub chord: f64, pub incidence: f64, pub pivot_ratio: f64,
    pub profile: AirfoilProfile<f64>, pub trailing_edge: TrailingEdge<f64>,
}
pub struct PanelSpec {
    pub number: u32,            // of its id
    pub name: String,
    pub span: f64,              // > 0
    pub sweep: f64, pub sweep_reference_ratio: f64, pub dihedral: f64,
    pub chord_law: ChordLaw,    // Linear or Elliptical { arc: Option<[f64; 2]> }
    pub outer: Station,
}
pub struct WingSpec { pub root: Station, pub panels: Vec<PanelSpec>, pub tip: TipSpec }

impl Wing {
    pub fn new(spec: &WingSpec) -> Result<Wing, String>;
    pub fn spec(&self) -> &WingSpec;
    pub fn half_span(&self) -> f64;             // the panels'
    pub fn overall_half_span(&self) -> f64;     // with the tip
    pub fn panels(&self) -> &[Panel];           // number, name, start, end (z)
    pub fn stations(&self) -> &[StationPlace];  // z, x, y, chord, incidence, pivot_ratio
    pub fn planform_area(&self) -> f64;         // of this half, without the tip
    pub fn panel_at(&self, z: f64) -> usize;    // the inner one at a boundary
    pub fn section(&self, z: f64) -> Result<AirfoilSection, String>;
    pub fn placement(&self, z: f64) -> Placement<f64>;
    /// A point of the upper or lower surface with its derivatives; `u` is the
    /// section curves' parameter (0 the leading, 1 the trailing edge). Past
    /// either end of the panel, an inner one's too, it is the panel's own
    /// surface gone on straight along its lines there.
    pub fn surface(&self, panel: usize, side: Side, u: f64, z: f64) -> SurfacePoint; // at, du, dz
    /// The points at a share of the chord: upper, lower, camber, chord_line.
    pub fn at(&self, z: f64, chord_ratio: f64) -> ChordPoint;
    /// The chord's own, without looking for the surfaces.
    pub fn chord_point(&self, z: f64, chord_ratio: f64) -> [f64; 3];
    pub fn thickness(&self, z: f64) -> Result<f64, String>;  // the greatest one
    /// What a panel split at this share of its span gets there; `arcs` are
    /// the `start_ratio` and `end_ratio` of the two parts of an elliptical one.
    pub fn split_values(&self, panel: usize, share: f64) -> Result<SplitStation, String>;
    /// The line an aligned tip's end is on: its `ratio` of the chord, the `line`
    /// through the last panel and on to the tip's reach, the tip's `end_point`.
    pub fn tip_alignment(&self) -> Option<TipAlignment>;
    /// Faces that close, with their volume: `Whole`, `Panels`, `Panel(number)`, `Tip`.
    pub fn shell(&self, piece: Piece) -> Result<Shell, String>;
    /// Along the wing as seen from the front, a winglet's length with it.
    pub fn developed_half_span(&self) -> f64;
    /// A winglet's stations and lengths.
    pub fn winglet(&self) -> Option<&Winglet>;
}
```

- `flow.rs` has the cubics of panels with a transition (`ChordLaw::Joined`),
  `guided.rs` and `winglet.rs` those two wingtips, `loft.rs` the skin through
  as many exact sections as keep it within the tolerance.
- All stations of a wing are fitted on one knot vector, so that neighbors
  share the same curve to the last bit.
- `law.rs` has the chord along an arc of an ellipse. Such a panel's faces are
  splines through exact sections, as a twisted one's, closer together where the
  chord bends more: about 14 where it narrows to a half, 35 to a tenth and 64
  to a fiftieth. 100 are the most and reach to about a two-thousandth; a panel
  that narrows further is refused.
- `shell.rs` gives the outer shape as B-spline patches and plane caps for
  `Kernel::patch_body`, `patch_regions` and `stitch`; `tips.rs` the wingtips'.
  A face's `Role` says what it is. The outermost flat end is `Tip`, also of
  `Panels` and of the last `Panel` on a wing with a flat tip; where a wingtip
  goes on from it, or another panel, it is `End(number)`. The first panel's
  inner end is `Root`, the others' `Start(number)`, a wingtip's `TipBase`. A
  wingtip's trailing edge is a plane cap where it is exactly plane, else a
  patch.
  A single panel with a flat tip and one side is still the kernel's loft, so that
  old designs keep their geometry to the last bit.
- `envelope.rs` has the offset surfaces and a plane's outline in them,
  `layout.rs` the ribs' places, keys and overrides, `spars.rs` the members'
  axes and sections, `openings.rs` the openings through a thickness,
  `checks.rs` the findings, `refusal.rs` an error with what it is about.

## Speed

A flat rib in a plane is computed from the evaluated wing, its openings are
part of its outline, and the kernel only extrudes it: no Boolean operation.
Only open slots, recesses and conforming ribs are cut. A member and a rib
whose boxes are apart are never compared. The evaluated wing is kept for the
source's values, so that an edit of the structure does not compute it again.

## Edge stock, skins, openings, joints and control surfaces

The rest of a Wing Structure (mitcad#7785): the lists `edges`, `skins`,
`lightening`, `joints` and `controls` of the definition. Their fields are in
[solid-features.md](../core/model-api/src/reference/solid-features.md#wing-edges-skins-joints).
A definition without them gives the same bodies, numbers and names as before.

### Who makes room for whom

One rule goes through all of it: **the larger counts, nothing is added.** A rib
ends where the farthest of these ends: its setback, the seat of the edge stock
with its clearance, the wall in front of a control surface. It lies under the
larger of its allowance and the thickness of the skins over it. So a design
that had a setback for a strip gets the strip without another cut.

| Part | What makes room |
|---|---|
| Edge stock | The ribs, over their whole thickness: on a swept or tapered wing the seat is the farther one of the rib's two faces. Skins lie over the stock |
| Skin over the whole chord | Ribs, spars and stock move in, square to the surface |
| Skin over a part of the chord | The ribs get a seat as deep as the skin, from its start to its end; behind it they reach the surface again. A spar that lies against the surface moves in along its whole length by the most any skin takes over it |
| Joiner, sleeve, pin | The ribs, by openings as for a spar. Spars, stock and skins end at the joint. A joiner does not cut a spar: `joiner_fit` tells of one in its way |
| Control surface | Ribs, skins and stock end in front of the hinge line. What of the stock is behind it belongs to the surface |
| Hinge | Recesses in the ribs, the spars and the surface, where a leaf or a barrel goes |
| Lightening opening | Nothing: it takes what is left, or is left out and told |

### The outer shape

No part changes the wing's surface. Fitted and triangular stock, sheeting,
shells and control surfaces are pieces of the wing itself, bounded by its own
sections: `level.rs` makes a body from sections at several places along the
span, close enough together that it is within the tolerance of the ribs that
follow the wing. A bar, a rod and a sketched section are cut off at the
surface. A sheet's inside is the surface offset square to itself, not a smaller
section. A sheet over a part of the chord keeps to the surface of its own panel
up to the station: only its seat in the ribs has to meet it, and that is made
from the same surface. A rib has a seat for each panel it goes into, past its
own faces, and none for one it only touches at a joint.

Toward the trailing edge the wing gets thinner than two sheets. There the
insides of the upper and the lower one meet between the surfaces, and a
straight line from that place to the middle of the trailing edge parts them
(`skins.rs::strip`), so that no material counts twice.

A bar, a rod or a sketched section fills the wing's contour when no more than
0.1 mm of the nose or the tail stays without stock (`edges.rs::UNFILLED`): a
round one never reaches the last hundredths of a cambered nose. More than that
is told as `edge_conflict`.

### Joints

A joint parts the structure into detachable **sections**, numbered from the
root. The boundary has two ribs, spars are divided there also when they are
`straight` or `follow`, and `joined` unites what is in one section, never two.
A joint at the root of a wing with two halves gives each half its own root rib
and one joiner that goes through both; it is a body of the first half. The
direction in which the outer section leaves is the joiner's in the outer side.
An `angled` joiner is bent at the joint and lies along the panel on each side;
a `straight` one is along the mean of the two. The two pieces of a bent one
meet in the plane halfway between their directions, where both have the same
section, and not in the joint's own: there one would stand out past the other.
Its sleeves end in the joint's plane, where the wing comes apart.

### Control surfaces and motion

The hinge line is straight between its two places on the chord. The surface's
nose has two bevels that meet at the hinge line. `control_travel` compares the
surface with what is round it in its neutral place, at both ends of its travel
and between them.

In a panel with dihedral the hinge line leans by the panel's angle while the
surface's ends are cut square to the span. So a turned surface moves along the
span, and needs an `end_clearance` until it has left the wing's thickness:
about 1.3 mm at 8 degrees for a surface 55 mm deep in a wing of 12 % thickness.
With less, `control_travel` tells that it runs into the wing beside its end. A
new control surface in the panel starts with 1 mm.

The surfaces, the leaves on them and the pins are bodies that a revolute joint
of the assembly can turn; its axis is `hinge_line`. An aileron's sides go
against each other, a flap's together: `motion.ratio`.

### Numbers and names

A part's body number is `1 000 000 000 + class × 100 000 000 + side ×
50 000 000 + number × 100 000 + panel × 100 + piece`, the class 1 for edge
stock, 2 for skins, 3 for joints and 4 for control surfaces. The piece is 1 for
an upper and 2 for a lower sheet; of a joint 0 the joiner, 1 and 2 the sleeves,
from 3 the pins; of a control surface 0 itself and `1 + 3 × hinge` its first
leaf, then the other one and the pin. The number depends on nothing but the
part's place in the definition, so a later feature, a name or a material stays
with it. They are in the body folders `<feature> Edge Stock`, `<feature>
Skins`, `<feature> Joints` and `<feature> Control Surfaces`.

### The parts for the workshop

`wing_production` (`core/model-api/src/wing_production.rs`) reads the bodies of
the structure's last result: nothing of it is stored, so nothing in it can be
old. The mark is the part's key with its side. The side is left for the half
along the root plane's normal, seen from the seat with the leading edge
forward. A flat rib and a web are cut from their outline; a rib that follows
the wing, a bent skin, a bar and what is printed are written as solids, with
the reason. A sheet's grain is as given: along the chord in a rib, along the
span elsewhere.

### The wing in an aircraft study

`core/model/src/simulation/linked_wing.rs` makes the surface of an aircraft
study from the evaluated wing, never from the parts' bodies: ribs have no
airfoil section to read. The stations are the panels' ends and the places
between them where the edges leave a straight line by more than 0.5 % of the
chord. A wingtip counts by its outline seen from above. One that rises by more
than half its reach is left out, and the study says so: the calculation has no
surface that stands up.

The study keeps the feature, not its bodies. `document/linked_wings.rs` asks
the last evaluation which bodies there are, so that a structure with another
number of ribs is whole and each part counts once. The results' key has the
versions of the wing and the structure in it.

A value of a wing in a parameter (`features/wing_values.rs`) belongs to its
place in the timeline, as every measured parameter: the wing cannot depend on
itself. The mass reads the density of each body's material, and a material
edit makes only what read it again.

### Known limits

- In the mouth of a sleeve an `angled` joiner has a little less room than its
  clearance: for less than half its height the one side is still on the other
  side's line. A rod of 8 mm bent by 6 degrees has 0.06 of 0.1 mm there. The
  sockets in the ribs keep the clearance.
- `interference` cannot always be computed for a rib and the skin that lies on
  it, whose faces are one surface made twice: the pair is then in `uncomputed`.
- A spar under a partial skin moves in along its whole length, not only where
  the skin is.
- A flat rib under a skin over the whole chord stands into it by its
  `edge_excess`, as it stands out of the envelope without one: a tenth of a
  millimeter for 2 mm at 8 degrees of dihedral. A `conforming` rib does not.
- Where two panels meet at an angle, a rib that follows the wing or a sheet
  over the whole chord is off by about a hundredth of a millimeter in the last 0.2 mm before the
  boundary: the offset surface has its bend there.
- A lightening opening in a rib that follows the wing keeps a wider edge, by as
  much as the wing narrows across the rib.
- An aircraft study does not count what a winglet does to lift, drag and
  stability.
- The checks are of geometric fit. They do not say that a wing is strong
  enough.
