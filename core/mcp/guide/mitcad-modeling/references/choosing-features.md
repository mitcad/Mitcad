# Choosing features

<!-- SPDX-License-Identifier: MIT -->

Read this when several features could make the same shape. Choose the
construction whose editable dimensions and references explain its
purpose. Look up the chosen feature with `model_reference` for its
actual fields, operations and restrictions; this table is a decision
guide, not a replacement for the reference.

## Common choices

| Need | Prefer | Reason and boundary |
|---|---|---|
| Simple rectangular or round stock | `box`, `cylinder`, `sphere` or `torus` | A primitive keeps a few dimensions direct. Place it through references and parameterized offsets. |
| A section with related edges or openings | `sketch` followed by `extrude` | Constraints describe the section; the extrusion describes its depth. |
| A turned shape with steps or a groove | A constrained profile and `revolve` | The radial section expresses diameters and axial distances together. A plain cylinder is enough for simple stock. |
| A drilled, counterbored, countersunk or tapped hole | `hole` | It records hole intent, placement, size and extent. Use a sketch cut for a nonstandard opening it cannot express. |
| Thread specification for a manufactured item | Cosmetic `thread` | Retains the designation without expensive helical geometry. Choose its face and length deliberately. |
| Thread geometry required in an exported mesh | Modeled `thread` | Set the modeled option after checking the reference and intended process. A cosmetic thread does not cut a mesh thread. |
| A constant arbitrary section following a route | `sweep` | Section and path express the result; guides and orientation are explicit choices. |
| A round tube following a route | `pipe` | Directly describes the path and circular section, including wall size when hollow. |
| A hose, cable, wire, flat cable or strip laid through the model | `flex` | Stores the item and a few nodes; the route between them is found on every recompute, around the bodies and within the bend radius, and follows when the model changes. Use `pipe` for a rigid tube whose path is the design. |
| A regular helix or spring | `coil` | Radius, pitch and turns express the helix. Use a sweep when the section or path needs its extra control. |
| A changing section | `loft` | Several profiles describe the change; choose correspondence and rails deliberately. |
| An airfoil wing, fin, blade or strut with straight taper, sweep, dihedral and twist, in one panel or several | `wing` | Chords, angles and profile ratios are values, so no section sketch, plane or loft is needed. One feature has all the panels (`sections`), the wingtip and, with `symmetry` `both`, the two halves; do not make a wing per panel or mirror a half. Change its panels with `edit_wing_sections`. A panel's edges follow an ellipse with `chord_distribution` `elliptical`, and `alignment` keeps the wingtip's end on a line of the wing. `loft` between airfoil sketches for any other curved planform. |
| The ribs and spars of a wing | `wing_structure` on the `wing` | Its ribs and spars follow the wing, each with its number, material and name, and the spars' openings are in the ribs. Do not section the wing, loft or cut ribs by hand. Give single ribs their own values with `overrides`, read `wing_structure_info` for the ribs' keys and for what does not fit, and say that these checks are of geometric fit, not of strength. Leading and trailing edge stock (`edges`), sheeting, D-boxes and hollow shells (`skins`), openings that make ribs lighter (`lightening`), detachable joints (`joints`), ailerons and flaps (`controls`) are lists of the same feature: the ribs make room for them by themselves. `wing_production` lists the parts to make with their stock and mass. |
| A fan with what it turns in: axial in a square frame, ducted with a stator, or a blower with a spiral housing | `fan` | Ask `fan_start` for a definition by kind and size, add it with a plane and change its values: they fit each other as they come. Rotor, housing and lid are bodies 0, 1 and 2 whatever is left out. Read it back with `fan`, the blades with `propeller_blade`. |
| A propeller, or an open rotor with equal blades on a hub | `propeller` | Stations along the radius give each blade its round root, chords, profiles and twist (a constant pitch or blade angles); hub, bore, tip and handedness are values. Read it back with `propeller_blade`; it makes geometry and rates no performance or strength. |
| A screw post on a housing | `boss` | Combines a round post, hole and optional ribs/draft. A boss cannot itself be patterned or mirrored: use separate bosses or a construction from supported features for repetition. |
| A plain post or custom reinforcement | Sketch plus `extrude`, or `rib` / `web` | Use an explicit construction when the boss options do not describe the shape. |
| Symmetry of solid geometry | `mirror` | A feature, body or component mirror keeps 3D symmetry explicit. |
| Symmetry inside a profile | `sketch.mirror` | The section's copied geometry follows its symmetry axis. |
| A feature adding or removing material immediately | The feature's operation, such as the operation of `extrude` | Join or cut the intended participants directly instead of creating unnecessary temporary bodies. |
| Boolean work between existing bodies | `combine` | Select target, tools, operation and whether tools remain. Verify the remaining bodies. |
| Move a body or create a positioned body copy | `move` | Transforms bodies; a copy is distinct geometry, not an occurrence of a shared component. |
| Edit selected faces locally | `move_face` | A deliberate shape edit, not an assembly placement or a substitute for changing the source dimension. |
| Set the distance between two flat faces, from an edge's midpoint or a vertex to a flat face, or from an edge's midpoint to an edge of the same flat face, or a bore's or boss's radius, on a body whose sketch is not there (an imported solid) | `linear_dimension`, `radial_dimension` | They hold the size, not the change, over earlier edits. Where the body has its own sketch dimension or parameter, change that instead. |
| Set the radius of a rounding a body already has, also an imported one | `rounding_radius` | The faces beside it stay; the radius holds over earlier edits. Where the design has the `fillet` itself, change its radius instead. |
| Place an assembly item | `move_occurrence` or a joint | Move an occurrence for placement; use a joint for a lasting assembly relation or motion. |
| Regular copies along directions, an axis or a path | `rectangular_pattern`, `circular_pattern` or `path_pattern` | Quantity, spacing or angle express the repetition. Choose feature, body or component objects consciously. |
| Copies at individual reference points | `pattern_at_points` | Each target adds a translated copy; originals remain. Its automatic or explicit anchor determines placement. |
| Copies whose places and sizes come from rows of a design table | `table_pattern` | Row k is copy k; `variables` set parameters per copy (`{"W": "Pocket_W"}`). Adding a row adds a copy; the original stays. |
| Rounding that defines the profile | `sketch.fillet` | The section carries tangent arcs and radius dimensions. |
| Finishing solid edges | `fillet` or `chamfer` | Keep finishing late and avoid making later features depend on its faces. |

## Bodies, components and occurrences

Keep one manufactured item in a component unless its purpose calls for
several bodies. Several bodies in one component are not automatically
independent assembly items. Occurrences of one component share geometry;
a body copy has no such meaning.

Create or activate the intended component before adding its sketches and
features. Check `components` and `document` for the active component and
the occurrence tree and placements. Use `instances` for placed bodies:
`bodies` reports component-local geometry while an occurrence places it
in the design.

Honor `policy` and `sketch_supports` results. Do not relax restrictions
just because they refuse a shortcut. Choose an allowed reference or
explain why the design structure needs an explicit policy decision.

## Typical plans

- **Turned part:** named diameters and axial lengths, an origin-based
  constrained half-section, `revolve`, functional holes or grooves, then
  edge finishing and threads. Check the axis and radial sizes.
- **Plate or bracket:** a section tied to the origin, `extrude`, holes
  located from functional references, then finishing. Use sheet-metal
  features for a folded sheet that needs a flat pattern. A step in a sheet
  is one `sheet_jog` along a sketch line, not two `sheet_fold`s: it takes
  the offset between the faces and keeps the sheet's length.
- **Housing:** outer shape, `shell` with the intended opening, posts or
  `boss`, mating lip/groove and clearance, then finishing. Place details
  from stable base geometry rather than shell edge indices.
- **Tube or handle:** a dimensioned connected route, `pipe` for a round
  section or `sweep` for a custom one, referenced attachments, then
  finishing. A changing section calls for `loft`, not many cylinders.
- **Hose or cable:** a `flex` feature with an `item` (its section,
  wall and `bend_radius`; a built-in type is taken afterwards with
  `flex.set_item` and its `type`, such as `hose-10`) and two or more
  nodes in order. Start at a pipe's end where there is one: the
  `end_ports` query gives its `ref`, which the first node takes as its
  `port`. Put the nodes that must lie on the model on faces (`on`, with
  `at` a point near where the item should touch) and leave the others
  free; a few nodes are enough, the route between them is found. Then
  read the `flex` query: `length`, the `runs` on faces, and `problems`
  with their `places`. A problem is a warning, not a failure: move a
  node (`flex.move_node`), add one where the route should go
  (`flex.add_node`) or give the item more room, until none is left.
  The `flex_items` query lists every item with its length for a cut
  list; `length_parameter` names the driven parameter an expression
  can use.
- **Frame of slot profiles:** `build_place` each profile on another's side
  or end, so that its length and place follow. Join them with a library's
  connection, not with hand-made screws and holes: ask `build_preview` of
  the placement for `meets`, give that as the `junction` of
  `library_build_candidates`, and name one of its `connections` as
  `connection` of `build_place` (`both_ends` joins the other end too).
  The `refused_connections` say why one does not fit. Later, read
  `build_junctions` and use `build_connect` with `replace`, or
  `disconnect`; list the junctions with the same `alike` text in
  `junctions` to change them in one step. `build_cut_list` gives every
  hole and the supplier's `codes` for the ends; the holes listed under
  `own` have no code and must be made by hand.
- **Spring:** choose `coil` dimensions and section; check pitch, turns,
  axis and end requirements. Do not construct each turn independently.

## Fillets, lofts and booleans

These constructions fail or mislead more often than others:

- **Fillets:** round the edges of named faces (a set's `faces`) or
  listed `edges` rather than every edge (`all_edges`): one edge the
  radius cannot round fails the whole fillet, and every edge is the
  likeliest set to contain one.
- **Smooth lofts** follow curves through their sections, which can dip
  below or bulge beyond the sections between them. Where an end must be
  exact, extend the end sections past it and trim the loft with a `box`
  cut, its face never on a plane a section lies in. Give every section
  as many edges, starting at matching points: sections of different
  edge counts are matched by the kernel, not by you. Use `ruled` where
  straight spans between the sections are wanted.
- **Booleans:** join the large bodies of one item with `combine` before
  cutting or joining details into them; `combine`'s target is one body.
  A cut can split a body into several, so list `bodies` after every cut.

Read [sketches](sketches.md) before making a profile or route and
[verification](verification.md) after each stage. If a feature cannot
preserve a requested detail, revise the construction and keep the detail
in scope.
