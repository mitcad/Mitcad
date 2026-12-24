# .solidcraft import

Part of [mitcad-import-solidcraft](../README.md); the other imports'
documents are indexed in [core/import](../../import/README.md#documents).

SolidCraft designs (mitcad#450) are read by `core/solidcraft` (plain JSON
or the container; every file format upgraded to 63, SolidCraft 0.45.0's,
by SolidCraft's own steps, `third_party/solidcraft`, mitcad#1331 and
mitcad#1994 and mitcad#2153; a released format has every change of its number, a design
saved while changes were pending only those it lists) and built again as
MitCad features by `core/import-solidcraft` on the `Kernel` trait. A
SolidCraft drawing (`solidcraft-drawing/N`, a file of its own) is refused
with a message saying so.

A design a newer SolidCraft saved (a format past 63, or changes in its
`format_pending` this import does not know) opens with a warning
(mitcad#1994, as SolidCraft's own `newer_file.rs` opens one): "Saved by a
newer SolidCraft (format 64; this import reads SolidCraft designs up to
format 63): what this import reads came in, features it cannot read are
placeholders with the reason, and what it does not know is left out.
Features may build differently from the newer SolidCraft, which can give a
known option a new meaning." It is the first warning of the result's
notices and the report's `newer` (`format`, `reads_up_to`,
`unknown_changes`, `left_out`, `warning`). What the reader reads is read: a
feature of a kind it does not know is a placeholder ("saved by a newer
SolidCraft: a `…` feature, which this import does not know"); a section of
the design it does not know or cannot read, and a parameter it cannot read,
are left out and named in `left_out`. A field it does not know inside a
feature is not named (the reader cannot tell it from a field it ignores).
Only a file that is not a design is refused.
The file keeps definitions only, not bodies: nothing is checked against
stored results, and nothing falls back to them. A feature that does not
map or fails is a suppressed placeholder with the reason, and the timeline
goes on. Command, options and report: [reference/import-export.md](../../model-api/src/reference/import-export.md#solidcraft-import).

| SolidCraft | MitCad |
|---|---|
| parameters, sketch dimensions' and feature inputs' parameters | parameters of the same names and expressions; a dimension's or input's is its slot's (`params.rs`). The formula marker, one `=` at the start of an expression (`=width / 2`), is dropped as SolidCraft drops it (mitcad#4365); a `=` anywhere else is an error |
| sketch (`sketch.rs`): lines, circles, arcs, ellipses, splines (control or fit points; a control spline's own knots and weights, format 49), conics; constraints and dimensions | `sketch`: the same curves (a conic as a rational quadratic spline, a control spline with its knots and weights), constraints and dimensions; an angle as the sector between the rays; a line's angle from the x axis as a horizontal or vertical relation for a level or upright line of a fixed value, else as the angle between the line and the sketch's own x axis (see [Line angles and profiles by curves](#line-angles-and-profiles-by-curves-mitcad4447)); a point placed by expressions by signed distances from the origin. Left out: pattern relations, arc sweeps, a line's angle of a formula that lies along the x axis now, slot overall lengths, the distances to a circle's edge from a line, a point or another circle (formats 28 and 36), constraints of a kind a later format brings. A link that projects a face, an edge or a vertex, or intersects a face, is a linked projection that follows its source ([Sketch links to faces, edges and vertices](#sketch-links-to-faces-edges-and-vertices-mitcad5634)); the curves of other links stay fixed where they are. Offsets (mitcad#3980, `sketch_offsets.rs`): an offset of lines and arcs, or of one circle, is the sketch's offset record with its distance the file's parameter (see [Sketch offsets](#sketch-offsets-mitcad3980)); a driven distance (format 80) is read by a driven dimension; offsets of splines, ellipses and conics and those whose outline lost a corner arc at its distance are left out with the reason; an outline's corner roles (none retired) and profiles of an offset's outline are read (mitcad#3985). Equation curves (format 44) keep their formulas as the sketch's equation curves (mitcad#2237): explicit without `x`, parametric with it, closed on a periodic spline, their points fixed and placed by the formulas; a curve whose variable takes the unit of its range (format 46, `variable_unit` `range`) keeps its formulas as they are, with MitCad's `variable_unit` the range's unit (`length` or `angle`, mitcad#2264): MitCad's variable carries the unit rather than the import rewriting the formulas for a plain number (`t^2 / 10 mm` stays as written). An explicit curve over an angle range stays the spline it placed, with the reason |
| origin, explicit, placed, offset, angled (about a line, or an edge or round face of the model: format 39), construction (by feature id, format 40), flipped, face, midplane, two-edge, axis and point (format 47), through a point (format 36), three-point, tangent, along-path and perpendicular planes (`planes.rs`) | origin planes, construction planes (fixed for an explicit plane, a placed one and a turn about a line outside the plane; a perpendicular one an `angle` plane a quarter turn about its line from the plane, so it follows both, mitcad#3969; `offset_through_point`, `edge_and_point`, an angle plane's line the edge or face), a face; a sketch's own frame in the plane. A tangent plane turned from a reference plane (format 48) is not mapped |
| extrude (distance, two sides, symmetric per side or in total, through all, to and from an object, start offset, taper and its corner rule, format 49; a Join To Object that keeps the body it runs to apart, format 49 and every design before format 40); thin extrude along open chains and closed loops of sketch curves (centre, inside, outside, two sides; mitcad#463) | `extrude`; through all with a second distance (any direction, every format) MitCad's signed `two_sides`, side 1 through all the way Direction gives, side 2 the second distance the other way (a negative one turned over), the taper on both (GitHub mitcad/Mitcad#1533); a negative saved distance turns a through-all side over (`flip`), the second side then going the other way from it, except in a design that takes the side from Direction alone (`through_all_by_direction`, which designs before format 52 get as they are read, as SolidCraft's format 76 gives it them; mitcad#4458); a symmetric through all goes both ways whatever the sign; a thin one with `thin.curves` and no profiles: inside is side 2 (the area a closed chain encloses, the side an open one bends toward), outside side 1, two sides `both` (the outside thickness on side 1); in a design saved before format 40, a join keeping the body it runs to apart joins its targets (none: its component's bodies) but that one, and is a new body with a note when that leaves none (mitcad#1603); one that SolidCraft saved with that field itself (format 49 on) joins its targets, that body among them when it is one, as SolidCraft does (mitcad#5520); an extrusion, revolution, loft or sweep whose targets are bodies of another component is built in that component (see [Features on other components' bodies](#features-on-other-components-bodies-and-captured-positions-mitcad5520)); the taper's corner rule is MitCad's own, with a note |
| revolve (angle, two angles, symmetric, full, to an object; the newer convention's turn towards the sketch normal; about a construction axis, format 31, or an edge or round face of the model, format 39) | `revolve`, its axis the construction axis or the edge or face where MitCad finds it |
| fillet (constant, chord, curvature, variable, spline radius; only the picked edges, format 49), chamfer (equal, two distances, distance and angle, the first face the one facing up; only the picked edges) | `fillet`, `chamfer` (one per body; `tangent_chain` as the file's); a spline radius (mitcad#464) one `fillet` per edge, as the file rounds them one at a time, its `spline` size from the edge's end nearest the file's start point. A fillet whose corners are set back by distances of their own is not mapped |
| box, cylinder, sphere, torus; cone (format 40) | `box`, `cylinder`, `sphere`, `torus` and `cone` (mitcad#2239: its `radius`, `top_radius` and `height` the file's, a negative height the other way with the base kept) on the plane across their axis through their point; a join, cut or intersection changes the bodies the feature's `participants` name (mitcad#2875; none or `*`: every body). A cylinder placed by distances from edges (format 41) is not mapped |
| combine, pattern (rectangular, circular about a fixed line, an origin of expressions (format 48), a construction axis (format 31) or an edge or round face (format 39), along sketch curves: one or a chain, mitcad#464; flipped from the path's end), mirror, move (turn then move), scale, align (points and normals; the turn after the move, format 50), split, split face, offset/delete/replace face, remove. The copied features of a pattern or mirror are feature ids (format 40) | `combine` (built in its target's component, its tools of other components linked, mitcad#5520), `rectangular_pattern`, `circular_pattern` (the axis the construction axis or the edge or face, else fixed where the origin's expressions put it now, with a note), `path_pattern`, `mirror`, `move` (a rotate and a translate), `scale`, `align` (its `angle`), `split_body`, `split_face`, `offset_face`, `delete_face`, `replace_face`, `remove_body`. An align by planes (format 29), by frames (format 50) or along some axes only (format 46) is not mapped |
| hole (at a point on a face or at sketch points; simple, drilled, counterbore, countersink, the last two with a drill point, format 36; depth, through all, to an object; a cosmetic or modelled tapped thread with its depth and hand, formats 36 and 49), thread (length; the end it starts from; form, hand and starts; modelled with its end chamfers and runout, format 49) | `hole`, `thread`. A cosmetic tapped thread is a note (the hole keeps its diameter); a modelled one MitCad's tapped `thread` (ISO metric, Unified, G, Rc, Rp, NPT; its depth the thread's `length`, its ends `flat`, the bore the size's minor diameter, with notes). A thread's form is MitCad's standard (metric, trapezoidal, `bspp` Whitworth, `bspt` ISO taper, `rp` ISO parallel, NPT), left-hand `right_handed: false`, its starts `starts`, its chamfered tips `chamfer` (`start`, `both`) at MitCad's default size, its runout left out with a note; a modelled thread's `ends` `run_out` (mitcad#1302): SolidCraft runs its groove a pitch past an end of the face through what lies there (a cone or countersink too) and stops it square at an end inside the face. Not mapped: a hole placed by distances from edges (format 35), a thread up to a face or plane, of the acme, buttress or square forms, or of both hands |
| shell, draft, loft (ruled), sweep (orientation, twist, end scale, one or two rails; mitcad#464; the rails' points where they cross the plane square to the path, mitcad#469), pipe, coil, rib and web | `shell`, `draft`, `loft`, `sweep`, `pipe`, `coil`, `rib`, `web`. A loft along guide rails (format 28) and a coil whose section is a sketch's profile (format 36) are not mapped |
| emboss (from the sketch plane, or wrapped onto the cylindrical wall its face picks; deboss) | `emboss` (mitcad#458): the wall found by its persistent name or at its point, `sink` for a deboss |
| construction plane, axis, point | `construction_plane`, `construction_axis`, `construction_point` |
| import (STEP), mesh import | `base` features of the bodies the kernel reads |
| body transfer (bodies by name, from one component into another; `imports.rs`) | `body_transfer` in the destination, linked at the components' first placements (mitcad#465) |
| components, occurrences (placements, grounded), joints (rigid, revolute, slider, cylindrical, pin slot, planar, ball; `assembly.rs`); joint origins on faces, circles, frames, points (with their x, format 28) and edges (with a fixed z, format 38) | components, occurrences, `joint` where it holds at the file's placements (driven at the file's values, else free), else `as_built_joint`; relations (format 28) have no counterpart, noted |
| sheet rules, base flange, edge flange (inside, outside, middle; material outside and tangent, format 37; heights from the outer or the inner virtual sharp, format 37), hem, fold, unfold, refold (`sheet.rs`) | `sheet_rules`, `sheet_face`, `sheet_flange` (outside `edge`, material outside `outside`, tangent `side_tangent`; the length `outer` or `inner`; a hem a 180-degree flange), `sheet_fold`, `sheet_unfold`, `sheet_refold`. A flange whose heights are measured from the tangent line, and a path flange (format 36), are not mapped |
| contact sets (occurrences, suppressed; contact off, all contact; `assembly.rs`) | contact sets of the occurrences' paths (mitcad#454): suppressed as in the file, all of them with contact off; all contact a set `All Contact` of every occurrence |
| motion studies (steps, keys: joint, value index, `[step, value]` points; `assembly.rs`) | motion studies: a key on the `joint` feature the file's joint became, the index the kind's motion in SolidCraft's order (cylindrical and pin slot: the turn first); keys of joints that came in as `as_built_joint` or not at all left out with a note |
| contour flange, convert to sheet metal, perforation (`sheet.rs`, mitcad#461) | `sheet_contour` (the material right of travel, left with `flip`; the width against the normal with `reverse`), `sheet_convert` (the face and edges at its points; rules of the thickness the file takes from the body: a plate's volume over its face's area, a shell's wall, else the rule's), `sheet_perforate` (the newest sheet without a body; the holes cut through the sheet, the grid in its first panel's axes); a field bounded by a sketch's profiles (format 48) is not mapped |
| motion links (`a`/`ia`, `b`/`ib`, `ratio`, coupling: gear, rack and pinion, screw by their sizes as numbers, expressions or picked circle centres, cam by its sketch or picked edges, knife, roller or flat follower and tip; `assembly.rs`) | `motion_link` features (mitcad#466) between the `joint` (or `as_built_joint`) features the file's joints became, the value indices as the kinds' motions; a plain link a `ratio`; a screw's pitch its lead; a cam's sketch profile the sketch's curves, its picked edges the planar face of the cam whose plane holds them; the offset MitCad's own (`as_built`: the joints stay where the file places the parts). A link whose joints did not come in, that does not fit or that would move the parts is left out with a note (the report's `links`) |
| bounding solid (`bodies`, none: every body; `margin`, 0 when the file has none; mitcad#460) | `bounding_solid` over the same bodies (none: every body of the feature's component, with a note when bodies of other components are left out), the margin its input's parameter; the box named as the file names it (its stored body name, else `Bounding`, made unique). The box is that of the exact geometry, where SolidCraft bounds the display mesh: on curved bodies the file's box can be a little smaller |
| boundary fill (tools, a point in each cell, operation, `remove_tools`; `features.rs`) | `boundary_fill` (mitcad#457): the same tools and points; a join, cut or intersection works on the feature's participants (`*` or none: all bodies of its component), the tools it removes left out of them. Two points in one cell fill it once (the file makes two bodies there); a join of cells that touch no participant fails (the file adds them to its first body as lumps of their own) |
| cell grid (field profiles, shape, sides, dot grid, size, web, angle, anchor, clip, keep-out clip, snap inset, margin, depth or through all, direction, targets; `features.rs`, mitcad#2238) | `cell_grid` with the same profiles, shape, sides (`rows` for the dot grid), size, web, angle, edge cells (`clip`), a keep-out clip other than the field's as the keep-outs' own edge cells (`keepout_clip`, the loops nested in the field; mitcad#4775), depth (a symmetric one is the file's total: half to each side) or through all, direction and targets; the anchor a fixed point where its expressions put it now (a note when they are not numbers). Notes: snapped edge cells are cut along the cells' own lines where the file also moves straight field edges onto the lattice's lines; a snap inset is left out; a margin comes in with whole cells only, as the file uses it (with snapped keep-out edge cells it is kept from the keep-outs too, a note) |
| mesh conversion (`imports.rs`, mitcad#462) | `mesh_convert` of the body by its name, the tolerance its input's parameter (the body keeps its name) |
| patch (sketch regions; a closed loop of a body's edges picked by points, its continuity and points; `surfaces.rs`), stitch, thicken (one side or symmetric, new body or joined, cut or intersected with its targets; mitcad#456) | `patch` (a region's surface body each; the loop the named edges at the picks, or the body's opening the picks lie on, by the faces it runs along; single edges' continuity where they have names; the crown left out with a note), `stitch` (the first body keeps its name; a tolerance of 0 MitCad's own precision), `thicken` (the surfaces stay) |
| surface extrude, surface revolve, surface sweep (profiles, none without a selection; curves; `surface_modelling.rs`, mitcad#455) | `extrude`, `revolve`, `sweep` with `surface` and `curves`, mapped as the solid ones (extent, angles turned towards the sketch normal, path); a sweep of curves with a twist, an end scale or rails is not mapped (MitCad sweeps curves without them) |
| surface loft (sections: a profile or curves of a sketch; end continuity, crown) | `loft` with `surface`: `profile` or `curves` sections, ruled between two sections and smooth through more; continuity and crown beyond G0 left out with a note; a mix of profile and curve sections, sections on a body's edges and guide rails (format 28) are not mapped |
| offset surface (faces picked, or a body; chain; tolerance), ruled surface (edges picked, mode, angle, direction, flip, corners, the face beside), extend (edges picked, distance, mode, neighbours) | `offset_surface` (the faces at the picks; every face of the body without; the tolerance not needed: the offset is exact), `ruled_surface`, `extend_surface`: picked edges are the named edges at the picks or, on an open boundary (free edges, which have no names), the opening the picks lie on with the faces the picked edges bound; an extend up to a plane, a face or the bounds is not mapped, one without `neighbours` notes that its sides follow the surface |
| surface trim (a plane, a tool face picked or sketch curves with a direction; keep points; a mutual trim `with`), surface untrim (the face picked; holes, all or picked; outer; in place), unstitch, reverse normal (faces picked, none: every face) | `trim_surface` (the plane as a reference, the face at its pick, the sketch's curves; every keep point), `untrim_surface`, `unstitch`, `reverse_normal`; a mutual trim, a trim by every curve of a sketch and an untrim of some of a face's holes are not mapped |
| surface blend (two chains of edges picked on bodies; continuity and bulge per end; align; stitch), boundary patch (two to four curves of a sketch; orders; crown), network (curves one way and crossing: sketch curves, edges picked, a point; continuity; new body or join), match (a face picked or the first; the target's edges picked; order), fair (faces picked or every face; strength, iterations, keep edges, tolerance) | `blend_surface` (each end's chain from its picks, its continuity up to G2 and bulge; the alignment points and the seam points (format 28) left out with a note; a stitched blend sewn into the first body, which keeps its name), `boundary_surface` (three or four curves a loop, two a loft of them: the curves lie in the sketch's plane, so every order holds; a crowned patch is not mapped), `boundary_surface` with `u` and `v` (a joined one followed by a `stitch` named `<name> Join` into the body of its first curve on edges; continuity on network curves is not mapped), `match_surface` (one face; several are not mapped), `fair_surface` (the tolerance its input's parameter); G3 is not mapped. Free edges picked on a surface are the opening the pick lies on, the faces the picked edges bound and the picks (`at`) |
| boss, lip and groove, snap fit, rest (`plastic.rs`, mitcad#459); the plastic rule assigned to the feature's body, else the active one (a design's own rule before the library's, `third_party/solidcraft/plastic.rs`) | `boss`, `lip` or `groove` (the file's height a groove's depth), `snap_fit`, `rest`, each at its pick's face with the file's direction; the rule a `plastic_rule` feature (every expression, `Thickness` its own thickness parameter) made before the first feature that needs it, named in their `rule`. A snap fit with a base below the face or as a body of its own is not mapped |
| 3D curves of a sketch: drawn points, lines, arcs and fit splines; a linked curve's exact pieces; format 58's 3D relations and dimensions (`spatial.rs`, mitcad#2157) | a 3D sketch (`spatial_sketch`) on the component's XY plane: the sketch itself when it has nothing else, else `<name> 3D` right after it ([below](#3d-curves-and-frame-members-mitcad2157)) |
| frame members (format 35; `locate` and standard sizes, format 56; `frames.rs`, mitcad#2157) | one `pipe` per line for a round bar or tube along its centre, else per line a construction plane `along_path` at the line's start, the section sketched on it and a `sweep` along the line ([below](#3d-curves-and-frame-members-mitcad2157)) |
| frame members' end caps (format 52; `end_caps.rs`, mitcad#2243) | one `end_cap` per end on the member body's planar end face on the end's plane, its body `<member> End Cap` ([Formats 51 to 57](#formats-51-to-57-solidcraft-041-to-0430-mitcad1994)); test `frame-end-caps` |
| Repair Part (format 49) | none: a placeholder with the reason (MitCad has no such feature) |
| point clouds (formats 43, 45; a container's `points_blob`) | point cloud items of the root (`add_point_cloud`, mitcad#2240): name, file, points from the origin, colours, placement (a rigid `transform`), light bulb; a colouring other than the file's, filters, segments, triangles and other properties left out with one note; an entry that cannot be read left out with a note saying why |
| appearances (`appearances`: `bodies` by name, `faces` (a body, a point on the face, the face's name), `components` by id; each a look's name, sRGB bytes and opacity; `appearances.rs`, mitcad#4191) | document appearances, one per colour and opacity, named by the file's name of the look (`Custom` by its colour as SolidCraft names a colour without a name: `Custom(204,51,51)`, `Custom(210,226,240,0.35)`); a body gets its own look, else its component's (the bodies the component owns itself, as in SolidCraft); a face its own on the body's face nearest the file's point (within 5 % of the body's size, as SolidCraft finds it), by MitCad's topological name. A body without a look keeps MitCad's (the file stores no default colour). Colours of bodies that did not come in and faces not found are named in the report's notes |
| physical materials (`materials` per body, `user_materials`), and the colours a material gives a body without a look | not mapped: the bodies keep MitCad's default material |
| display and browser state (the `render-*` changes, browser views and nested groups, print faces, identification colours, history visibility, timeline folders' joints; formats 35 to 47) | read and ignored |

The feature kinds of format 27 all have MitCad counterparts; the path
flanges and Repair Part of the later formats have none and
are placeholders with the reason (the cone of format 40 is MitCad's Cone
since mitcad#2239, frame end caps are end caps since mitcad#2243).

## Formats 51 to 57 (SolidCraft 0.41 to 0.43.0, mitcad#1994)

| Group | Change (format) | MitCad |
|---|---|---|
| Holes and threads | `bridged-counterbore` (51) | the counterbore's bridge layers are MitCad's stepped `print_bridging`, with a note: MitCad's layers are the print's layer height and only where the counterbore opens toward the print bed |
| | `hole-direction-own-faces` (51) | nothing saved: a hole drills along the file's direction |
| | `thread-continuous-flanks` (52), `thread-single-face-selection` (57) | read and ignored (how the faces are named, the dialog) |
| | `hole-sketch-plane-start` (53) | holes at sketch points start at the sketch's plane; an older design's hole at points of a sketch on a derived plane (`old_surface_start`) has a note: the file moves a point inside a body back to the body's surface |
| | `hole-thread-class` (57) | read and ignored (a drawing's callout) |
| | `linked-cosmetic-threads` (57) | read and ignored (a linked import's records) |
| | `thread-multiple-faces` (57) | one `thread` per face, on the body `target_bodies` names; the others named `<name> (2)`, … |
| Extrude, revolve, sweep, fillet | `two-sided-extrude-fixed-sides` (51) | a two-sided extrude of entered distances is MitCad's signed `two_sides` (Direction fixes the sides, a sign turns its own side over); an older design's (`second_follows_first`) the unsigned sides, flipped where its first distance sends side one now |
| | `revolve-axis-origin-expressions` (51) | the fixed axis where its origin's expressions put it now, with a note |
| | `fillet-turn` (51) | a swept turn round a sharp side edge is a note: the rounds meet as MitCad's fillet makes them |
| | `transferred-profile-frame` (51) | nothing saved |
| | `revolve-axis-sketch` (52) | the axis line in the sketch the file names |
| | `two-sided-cut-cap-names` (52) | a cap named `top` or `bottom` is found by its height over the sketch, else at its pick |
| | `sweep-path-on-body-edges` (53) | the sweep's path is the body's edges at the picks (`path_body`, `path_edges`) |
| | `extrude-to-object-keeps-picked-placements` (57) | the extrude runs to its object where the components stand; a note where they stood elsewhere when the object was picked |
| | `sweep-walls-named-along-the-path` (57) | read (the step drops sketch links' names; the import fixes linked curves where they are) |
| Sketches and 3D wires | `intersection-curve-sketch-curves` (51), `sketch-link-construction-point` (52), `sketch-vertex-link-names` (55) | linked curves fixed where they are, as before; since mitcad#5634 a link to a face, an edge or a vertex follows it ([Sketch links to faces, edges and vertices](#sketch-links-to-faces-edges-and-vertices-mitcad5634)), a vertex found by its point |
| | `sketch-point-along` (51) | the point on its curve (a coincidence), its share along the curve left out with a note |
| | `3d-wire-point-nodes` (52) | a reference to a 3D curve's node (`w3:1`) is the 3D sketch's point, a 3D curve of one piece its curve and, as a path, the typed 3D path (mitcad#2157) |
| | `sketch-text-vertical-align` (52) | texts are left out, as before |
| | `sketch3d-profiles` (52) | a patch of 3D sketch loops is a placeholder |
| | `spline-tangent-handles` (55) | a fit spline's dragged tangent handles are left out with a note |
| | `split-face-loops` (55) | a split face along joined loops: `extend` off |
| Planes and references | `plane-at-angle-direction-only` (51) | the plane turns about the axis direction projected onto the base, through the pivot (a point, the origin, a vertex or a snap point) or the base's origin, fixed where it is now |
| | `nested-face-name` (52) | face names that hold another's in parentheses (`F5:blend(…)`, `F3:inner(…)`) read as the older form |
| | `component-origin-datums` (52) | a component's origin plane, axis or point: this component's own where it is its own, else fixed where the placement puts it now, with a note |
| | `construct-snap-points` (55) | a snap point (mitcad#3967, `snaps.rs`) is a point reference that follows edits: on an edge, a circle's or arc's centre or a straight edge's middle is that edge (MitCad resolves a circular edge to its centre, a straight one to its middle); on a face, its circular edge whose centre (a cylinder's or cone's end circle, a hole's edge), or its straight edge whose middle, lies at the snapped point within the import's 0.01 mm; a sketch circle's or arc's centre is the sketch's centre point. Anything else (a sphere's or torus's centre, an arc's middle, a sketch line's middle, an edge or face not found) is the snapped point, fixed where it is now, with a note. A turn's pivot on a snap point is where the file snapped it, fixed with a note |
| | `plane-at-angle-follows-named-axis` (57) | the construction axis the plane turns about |
| | `saved-face-points` (57) | read and ignored (a model cache) |
| Frames, sheet metal, primitives | `frame-end-caps` (52) | an `end_cap` feature per end (mitcad#2243): on the member body's planar end face on the end's plane, its outer section (a closed section's outer loop, mitcad#2270, a disc for a round one; an open one's the rectangle round it with its corner rounds) the file's thickness thick, set in by its offset or ratio, its corners chamfered, outward or inward with the member cut back; its body `<member> End Cap` |
| | `frame-member-locate` and `frame-standard-sizes` (56) | read: the profile point `locate` from the profile's own origin; a standard size by the dimensions saved with it, its name what the members are named after (mitcad#2157) |
| | `sheet-flange-segments` (52) | a flange whose edge is split into stretches is a placeholder |
| | `box-centred` (54) | MitCad's box from the corner its center and size give now, its height both ways (`symmetric`), with a note |
| Assemblies, placement and patterns | `component-origin-visibility`, `joint-captured-positions`, `joint-constraint-tag` (52) | read and ignored |
| | `joint-origin-inside` (52) | the joint origin's path goes down through the occurrences it is inside |
| | `joint-plane-and-axis-snaps` (52) | an origin on an origin or explicit plane, a world axis or a fixed line: a point there with the plane's normal or the axis as z; other planes and axes fail with the reason |
| | `solid-move-origin` (55) | the move turns about its point, where its expressions put it now |
| | `occurrence-move-expressions` (56), `placement-expressions` (57) | placed where the file saved them, a note naming them |
| | `pattern-names-by-source` (56) | read (copies are named in the order of the stored names) |
| | `move-copy-placements` (57) | a move whose copies take their sources' placements in another component is a placeholder |
| New feature kinds | `cell-grid-feature` (56), `cell-grid-*` (57) | `cell_grid` (mitcad#2238), see the table of features above |
| | `point-cloud-*` (51) | the points and colours come in as point cloud items (mitcad#2240); segments, triangles, properties and the file to reload from are named in one note as not mapped |
| | `notes` (52) | named in the report as not mapped |
| | `configuration-row-ids` (53), `linked-configuration` (57) | read and ignored (configurations are not mapped) |
| | `blend-definition-faces`, `plugin-data-namespace` (55) | read and ignored |
| Display only | `canvas-lock`, `cpu-output-presentation`, `embedded-surface-textures`, `glass-material-models` (51), `opus-quality`, `render-indirect-clamp`, `render-quality-controls` (52) | read and ignored | Options MitCad has not are named in each row
(such a feature is a placeholder with the reason). What a join makes of
pieces that touch only along an edge or at a point (`touching`, format 49)
is MitCad's own. A join with no body to join (no targets or participants,
or only `*`, and no body in its component yet: an extrude, revolve, loft,
sweep, pipe, coil or primitive) is a new body, as SolidCraft makes it,
with the note "a new body: it has no body to join" (mitcad#4408); a join
with bodies there, or with targets it names, joins them, and a cut or an
intersection with no body fails as before.
Body transfers between components are `body_transfer`
features in their destinations (mitcad#465; the file's recorded
conversion kept as the feature's `transform` only where the components'
placements give another). Exploded views are read and kept by
`core/solidcraft` and named in the report as not mapped.

## Formats 58 to 63 (SolidCraft 0.44.0 to 0.45.0, mitcad#2153)

The steps of these formats (`third_party/solidcraft/README.md`) run on an
older design as it opens; a design of format 63 opens as it is.

| Group | Change (format) | MitCad |
|---|---|---|
| Extrude, fillet, move, rib, split | `extrude-from-slanted-face` (58) | From Object on a slanted flat face starts on the face, as MitCad's start object does; an older design's extrude (`from_level`) keeps it with a note: the file starts on a plane parallel to the sketch at the level where the face meets the middle of the profiles |
| | `extrude-one-sided-direction` (59) | read and ignored (a cap's answer to `start`) |
| | `fillet-edge-radii` (60) | `fillet` with a set per edge of its own constant radius (each radius its input's parameter, `Edge radius`), one fillet per body; with any other option (tangent chains, a fit, corners, setbacks or a turn of their own) it fails, as SolidCraft refuses it |
| | `move-rotate-about-edge` (58) | the move's `rotate` about the edge or round face where MitCad finds it on every recompute, turned the file's way |
| | `rib-extend-ends` (58) | the rib's `extend_ends` |
| | `split-planar-tool` (58) | nothing to do: MitCad's split by a face extends a flat face to its plane |
| | `pattern-placements` (58) | a pattern of bodies where a placement of their component shows them is a placeholder |
| | `sweep-path-across-sketches` (63) | a sweep whose path joins curves of several sketches is a placeholder (MitCad's sweep path is curves of one sketch) |
| | `surface-sweep-exact-spline-path` (58) | a surface sweep along a 3D sketch curve sweeps along the 3D curve itself (mitcad#2157); an older design's (`spline_as_samples`, the lines between the spline's samples in the file) with a note |
| | `bounding-solid-side-margins` (58) | six margins of one expression are MitCad's one margin (the first side's input parameter); six of their own a placeholder |
| | `bounding-solid-contents` (63) | a component's envelope is MitCad's bounding solid of no bodies (the component's own) where the component has no subcomponents; else a placeholder |
| Planes and references | `plane-at-angle-axis-origin-expressions` (59) | the axis where its origin's expressions put it now, with a note (a placement, not an input) |
| | `sketch-reference-placements` (58) | a construction plane of another component is where that component stands now, with a note where it stood elsewhere when picked; linked curves fixed where they are, as before |
| | `projected-curve-edge-names`, `closed-control-splines`, `freeform-chain-offsets` (63); `sketch-3d-constraints`, `sketch-3d-dimensions`, `sketch-3d-relations`, `whole-profile-holes-share-a-curve` (58) | linked curves fixed where they are (since mitcad#5634 a link to a face or an edge follows it, found by its face's or edge's name, [Sketch links to faces, edges and vertices](#sketch-links-to-faces-edges-and-vertices-mitcad5634)); 3D curves and their relations and dimensions as the 3D sketch of [3D curves and frame members](#3d-curves-and-frame-members-mitcad2157); a trimmed offset of a chain with a spline, an ellipse or a conic (`freeform_chain_offsets`) is left out with the reason, as an offset of one such curve is ([Sketch offsets](#sketch-offsets-mitcad3980)); the rest of a sketch as before |
| Sheet metal | `sheet-hem-gap` (62) | a hem's inside radius is half its gap (the space between its leg and the face it folds over); a hem without a gap takes half its rule's `hem_gap` (SolidCraft's default 0.01 mm without a rule). An older design's gaps are doubled by the step, so its hems keep the radius their gap gave them, and a rule without `hem_gap` gives `0.02 mm` |
| | `sheet-edge-names`, `sheet-face-names` (62) | a base flange's `F<b>:top`, `F<b>:bottom` and `F<b>:side:<line>` translate to the sheet's panel surfaces and the wall along that line, the pick telling top from bottom; edges between them so too. Flanges' own names (`F<f>:far:…`) and a converted sheet's are found at their picks |
| | `sheet-surface-convert`, `sheet-recognize` (62) | Recognize Sheet Metal of a plate from a picked face (an older design's conversion of a plate becomes one) is MitCad's `sheet_convert` of the plate, its thickness the plate's as before, with a note; other recognitions (the largest face, faces left out, bend edges) and Convert to Sheet Metal of a whole body from its faces are placeholders. A conversion of picked faces with more than one face, with engravings or with the material `outside` is a placeholder |
| | `sheet-rule-material` (63) | read and ignored (a label) |
| Imports and assemblies | `import-records`, `import-record-copies`, `import-record-paint`, `import-record-meshes` (60 to 63) | an import kept as B-rep records is a placeholder |
| | `step-import-solid-items` (58) | read and ignored (the STEP text's bodies come in as the kernel reads them) |
| | `joint-lateral-offsets` (58) | a joint's offsets along its first origin's x and y are left out with a note (MitCad's joint offset is along z) |
| | `rigid-groups` (62) | named in the report as not mapped; the parts stay where the file places them |
| | `occurrence-bom-type`, `bom-item-numbers`, `bom-suppressed-parts` (59), `link-inherited-metadata` (63) | read and ignored (bills of materials, linked properties) |
| No geometry | `drawings` (59) | a plain JSON design's drawings named in the report as not mapped |
| | `names-count-characters` (58), `named-view-roll-and-up` (59), `plugin-data-documents` (60), `canvas-anchor` (63) | read and ignored |

## Designs past format 63 (mitcad#2875)

A design of format 64 or later is read as
format 63 with the newer-design warning above, which stays as it is: the
fields the later formats add are not read, and a feature that depends on
them may build differently. What such a design (an enclosure of boxes,
cylinders, fillets, chamfers, holes, patterns and a sketch text, saved at
format 74) needs, and every format has:

- **Primitives' bodies.** A box, cylinder, sphere, torus or cone that
  joins, cuts or intersects changes the bodies its `participants` name
  (SolidCraft takes them for a primitive, which has no `targets`), so a
  join of a lid's post that overlaps the base leaves the base apart.
  Without `participants`, or with `*`, it reaches every body, as before.
- **Text in "all profiles".** A sketch's text is its letters' outlines,
  imported as fixed curves; the text itself (its words and font) is left
  out and named in the sketch's record. A selection of every profile
  (`{"type": "all"}`) takes each letter with its counters (the holes of
  o, e, P) as holes and leaves the counters themselves out, as
  SolidCraft's `without_text_counters` does: a region bounded by a text's
  outlines alone that lies inside an odd number of larger such regions is
  a counter. Without that, an engraving would cut the letters filled in.
- **`fillet-auto-turn` (68).** A fillet's `turn: "auto"` (rounds swept
  round a sharp side edge where that builds, mitred elsewhere) is a note:
  the rounds meet as MitCad's fillet makes them.
- **`split-pieces-by-their-cut-faces` (70).** Its step marks the features
  of older designs `least_face_piece_order`, the order of pieces this
  import already names; nothing changes.

The reported design itself came in with two failures more, fixed for
every format (mitcad#3220; test `cli.solidcraft_enclosure_reported` on the
design, `format-74-pattern-flush-root` for both):

- **A pattern or mirror of a primitive.** A box or cylinder that does not
  stand on an origin plane is placed on a hidden construction plane the
  import adds; the pattern copied that plane with the box and failed ("a
  construction plane has no tool body"). The import's hidden helpers are
  now left out of a pattern's or mirror's features (kept only when the
  feature made nothing else).
- **An edge named after a flush face.** Where a join leaves two features'
  faces in one plane (a post's side flush with a wider shank's), the
  joined face keeps one name: SolidCraft's the one feature's, MitCad's
  maybe the other's. A fillet whose edge the file names after the post's
  side found no edge between the named faces and fell back to its pick,
  which lay where the edge was before an edit. When the named faces have
  no edge between them, the faces of their bodies that lie in their planes
  (within 0.01 mm, facing the same way) stand for them, the pick choosing
  among the edges between those.

The fields format 64 to 74 add that the import does not read (a fillet's
or chamfer's `edge_refs`, the boxes and directions of its picked edges)
stay covered by the newer-design warning; the names and picks it reads
place the edges.

## Reference forms of formats 64 to 80 (mitcad#3969)

The construction references these formats add are read and resolved as
MitCad construction geometry of the same definitions, whatever format the
design has (test `format_80_reference_forms_come_in` on
`format-80-reference-forms`, its forms checked against the planes and
points SolidCraft builds; `format_80_forms_on_splines_chains_and_axes_come_in`
on `format-80-more-forms` and `a_plane_lying_along_an_edge_faces_out_of_the_material`
on `format-80-lying-on-edge`, mitcad#3981;
`unresolved_reference_forms_are_placeholders_with_their_reasons`
on `format-80-unresolved-forms`):

| Change (format) | SolidCraft | MitCad |
|---|---|---|
| `plane-square-to-line` (64) | `PlaneRef::SquareToLine`: through a point, square to a straight edge, sketch line or axis | a straight edge or sketch line: a hidden `normal_at_point` plane on it at the point, and the plane `offset_through_point` of it through the point (exact also where the line ends short of the point); the X, Y or Z axis (or this component's origin axis): the origin plane square to it `offset_through_point`; another component's origin axis: a fixed plane square to where its placement puts it, moved through the point, with a note. A construction axis, a round face's or a round edge's axis: MitCad's `normal_to_line` plane through the point, its normal along that axis, so it follows the axis (mitcad#3981, [reference/construction-measure.md](../../model-api/src/reference/construction-measure.md#plane-lying-along-path-and-plane-normal-to-line)); the side it faces is the axis's direction as MitCad reads it (a round edge's or face's axis along its largest component) |
| `point-at-average-of-points` (67) | a point at the average of two or more points | MitCad's `construction_point` `average` of the same points ([reference/construction-measure.md](../../model-api/src/reference/construction-measure.md#point-at-the-average-of-points)) |
| `plane-at-angle-through-axis` (74) | `through_axis`: the base brought onto the axis (moved along its normal, tilted by the least turn), then turned about it | MitCad's `angle` plane about the line from the base, which brings its plane onto the line the same way (the same plane, also where the axis lies off the base); the sketch's frame SolidCraft's. Without `through_axis` a turn about a line outside the plane stays fixed, as before |
| `plane-at-angle-from-one-line` (78) | the `sketch_plane` reference (the plane a sketch lies on, found again), a perpendicular base through the sketch line | the plane the MitCad sketch lies on (an origin plane, a construction plane or a face); the perpendicular base an `angle` plane a quarter turn about the line from it, the plane at an angle an `angle` plane from that, so it follows the sketch's plane and the line |
| `along-path-chain` (80) | `chain` on Plane and Point Along Path: an edge with the edges that continue it smoothly, a sketch curve with the curves of its sketch that do | the path of the chain in walking order: from the far end behind the picked edge or curve, through it, to the far end ahead (a closed chain from the picked one's start). Edges: the group of the kernel's tangent chains that holds the edge; sketch curves: walked in the file's sketch within 2 degrees, of the picked curve's kind (drawn or construction), infinite lines and centerlines left out, with drawn ones the sketch's 3D curves, as SolidCraft walks them; a fit spline's and a 3D curve's ends and directions are read from the MitCad sketch's curve, which runs through the same points (mitcad#3981), the others' from the file's points. A chain of 3D curves is the 3D sketch's path of them, running through the first the way the walk does. A chain that branches is a placeholder, as SolidCraft refuses it; so is one that runs from the sketch's curves on into its 3D curves, as one MitCad path takes the curves of one sketch (`PathRef` in `core/model/src/features/geom_ref.rs`) |
| `plane-along-path-orientation` (80) | `lie_along`: the plane holds the path's tangent and stands square to the path's own plane, facing out of the way the path turns in all | MitCad's `lying_along_path` plane on the same path at the same position (mitcad#3981, [reference/construction-measure.md](../../model-api/src/reference/construction-measure.md#plane-lying-along-path-and-plane-normal-to-line)), which works the plane out from the path on every recompute as SolidCraft does: the path's turn read along it, and on an edge of the model the face beside the edge within 60 degrees of the plane's normal deciding the side, out of the material. Any path the import takes: a sketch's lines, arcs, conics, ellipses and splines (MitCad's sketch paths run along ellipses and splines since mitcad#3981), a 3D curve, an edge, a chain of them. A straight path is a placeholder, as SolidCraft refuses it ("a straight path turns in no plane for the plane to lie in") |
| `driven-sketch-offset-distance` (80) | an offset's `offset_distance` constraint with `driven`: the distance other constraints set | a driven dimension reads it: MitCad's offset record has no distance that other relations set, so an offset of one line, arc or circle is held by its relations (parallel to its source, or round its centre) and the dimension, whose reference is the file's parameter; an offset of several curves keeps each curve to its source the same way and names the one distance they share as left out (mitcad#3980, [Sketch offsets](#sketch-offsets-mitcad3980)) |

The documented base stays format 63: format 64 alone brings changes this
import does not read (among them `align-face-identity`,
`cell-grid-raised`, `emboss-on-any-face`, `extrude-symmetric-offset`,
`feature-profile-frame`, the frame members' automatic corners, pairs and
turns, `projected-profile-boundaries`), so a design past 63 still opens
with the newer-design warning; the rows above are read in it.

The forms that MitCad finds on edges of the model are checked with OCCT
(mitcad#3979): `format-80-edge-reference-forms` (ctest
`cli.import_solidcraft`) mirrors a block on a plane square to one of its
edges through a point past the edge's end, and on a plane halfway along
the tangent chain of a rounded bar's top edges (a line, a half circle and
a line), and checks where the copies land, which places each plane.

## Sketch offsets (mitcad#3980)

A sketch's associative offsets (`offsets`, SolidCraft's `OffsetChain`: the
source curves in the order the chain is walked, the curves the offset made
in the same order, the signed distance, and the `offset_distance`
constraint that names one of its curves) come in as MitCad's own
(`sketch_offsets.rs`):

- **Driving.** An offset of lines and arcs that run end to end, or of one
  circle, is the sketch's offset record (`offsets`, [the sketch's
  offsets](../../model-api/src/reference/README.md)), built as MitCad's Offset
  builds one: each line parallel to its source at a `line_distance`, each
  arc or circle round its source's centre (`concentric` where the file
  gives it a centre of its own) with a construction line across the gap
  (the record's `helpers`) whose `length` is the distance. All of them are
  the file's parameter (`d3 = 10 mm`; a negative one by its size), so the
  offset's curves follow their sources and the distance: an edit of a
  source's dimension or of the offset's parameter moves them. The side is
  the file's: where the made curve lies of the first source curve, the way
  MitCad walks the chain (`left`). SolidCraft pins the ends of a driving
  offset's curves (`fixed` points); the record holds them now, so they
  are not fixed (a `fix` constraint and a linked point stay fixed). A
  parallel the file keeps between a curve and its source is not repeated.
- **Driven** (`driven-sketch-offset-distance`, format 80). MitCad's offset
  record has no distance that other relations set: its `distance` is a
  parameter that places its curves (`SketchOffset::distance`,
  `core/sketch/src/offset.rs`, held by driving dimensions). A driven offset
  is no record: of one line, arc or circle the sketch's relations hold it
  as exactly (parallel to its source, or round its centre) and a driven
  dimension across the gap reads the distance, its reference the file's
  parameter. For every driven dimension the import makes the file's
  parameter as a user parameter before the sketch is added, which the
  sketch then takes as its reference (the model takes no other name; one
  that does not exist yet gets a `d<n>` of the model's own). Of several
  curves each curve follows its source the same way and the one distance
  they share is named as left out in the sketch's record.
- **Left out**, named in the sketch's record with the count ("an offset
  is left out of the sketch") and the `offset_distance` constraint
  (`k3 (offset_distance)`), the curves where the file solved them: an
  offset whose outline lost a corner arc at its distance (a retired role
  of its `topology`; one with none retired comes in, mitcad#3985), one
  of curves other than lines and arcs or of a circle with other curves,
  one whose curves do not run end to end or do not lie at its distance
  from their sources (0.01 mm), and the offsets of a spline, an ellipse or
  a conic (`freeform_offsets`, and the trimmed `freeform_chain_offsets` of
  format 63): MitCad offsets such a curve by a spline it computes itself
  (a derived offset, its own pieces and points), not the curve the design
  has, which other curves may join at its points.

Tests: `a_driving_sketch_offset_comes_in_as_an_offset_record` and
`a_driven_sketch_offset_distance_is_read_by_a_driven_dimension` in
`src/tests.rs` (a circle's offset as in cloud report #1428's sketch, and a
chain of two lines).

### Outlines, profiles and refused sketches (mitcad#3985)

| File | MitCad |
|---|---|
| the corner roles of a newer format's offset outline (`topology`), none retired | the roles' curves are the offset's, in the chain's order, as any other offset's (a closed outline of lines and arcs, its arcs about their sources' centres); an outline with a retired role (a corner arc whose offset vanished at the distance, its neighbours meeting past it on points of their own) stays left out with the reason, as above |
| `offset_distance` with `reverse` (a positive value on the side of a negative distance) | read; the side is where the file's curves lie, the distance the parameter's value |
| a profile of offset boundaries (`offset_boundaries`, an outline's `topology` id) | the profile whose outer loop the outline's curves are (what lies inside it its holes, as the sketch has them): of the profiles bounded by all of them, the smallest; before, the feature was refused |
| a sketch that the solver refuses with its offset records | made again with every offset left out ("an offset with which the sketch's relations do not solve as MitCad's offset"), the rest of its relations kept, rather than without any relation |

Tests: `src/sketch_offsets_tests.rs` (the mock kernel: a closed slot
outline with corner roles and `reverse`, following its parameter; what
stays left out with its reason) and the design
`sketch-offset-band.solidcraft.json` (ctest `solidcraft.designs`: the
band between a slot and its offset outline, picked as the outline's
profile, extruded on the geometry kernel).

## 3D curves and frame members (mitcad#2157)

**3D curves** (`spatial.rs`). A sketch's 3D curves (SolidCraft's
`wires`, `crates/sketch/src/wire.rs`) become one 3D sketch on its
component's XY plane, the points in component coordinates: a curve in
world coordinates (`space` `world`, the default) through the inverse of
the component's placement (its first occurrence's, with a note when the
component has more). A sketch with nothing but 3D curves (no planar curve
or point but the origin, no pattern, offset or equation, links only of
3D curves) is the 3D sketch itself, with its name; one with planar
geometry too keeps its planar sketch and gets the 3D sketch right after
it, `<name> 3D`.

| SolidCraft | MitCad |
|---|---|
| a drawn point (one fit point) | a point |
| a drawn line (two fit points) | `line` |
| an exact arc (`arc`: centre, normal, start, end; its fit points start, through, end) | `arc` (centre, start, end, normal); the through point only where a relation names it, a point on the arc |
| a fit spline (more fit points; one ending where it starts: closed) | `fitted_spline` through the fit points, with a note: MitCad fits its own cubic through them, where the file's curve is a centripetal Catmull-Rom curve |
| a linked curve's exact pieces (`exact`): lines, circles, ellipses, polylines, splines, rational splines | fixed curves: lines, arcs (their normals held by `normal_along`), a full circle and every ellipse as an exact rational quadratic `spline`, a polyline's segments as lines, a piece of a spline cut out of it by knot insertion |
| a linked curve known only by its points (projected onto a face, iso curves), an intersection curve | left out with a note |

Ends that meet (within 1e-6 mm) share one point; in a sketch whose curves
were joined by relations (format 58's `wires_joined`) only its coincident
relations join them, so a joint deleted in the file stays apart. A
design before format 58 has no 3D relations: every drawn point is fixed
where the file has it.

**3D relations and dimensions** (`wire_constraints`, format 58, read by
`mitcad_solidcraft::sketch::WireConstraint`; a format-58 design opens
without the newer-design warning since mitcad#2153):

| SolidCraft | MitCad's 3D sketch |
|---|---|
| `coincident` | one point |
| `point_on_line` | `point_on` where the point lies between the line's ends, else a construction line from the line's start to it held `parallel` to the line |
| `fix` | `fix`; with `exprs`, `offset` dimensions from a point attached to the origin, an expression's coordinate its expression, another its number (mitcad#1912) |
| `along_axis` | `align` with the sense the line has |
| `distance` | a line's `length` between its ends, else a construction line's |
| `axis_distance` | `offset` along the axis (negated where `reversed`) |
| `angle` | `angle` (180° less it where one line is reversed) |
| `radius` | `radius` |
| `parallel`, `perpendicular`, `equal` | the same |
| `collinear` | `parallel` and the second line's start on the first's line |
| `tangent` | `tangent` at the arc's end |
| `on_plane` | `on_plane` of the frame plane (`xy`: `z`) |
| `plane_distance` | `offset` from the origin point along the plane's normal |
| `parallel_to_plane`, `plane_angle`, a kind of a later format | left out with a note naming its kind; the curves stay where the file solved them |

A driving dimension's value is its parameter (`d3 = expression`, the
file's name), a driven one is driven. A relation to the world's axes or
planes in a component placed elsewhere is left out with the reason. When
the relations do not solve, the 3D sketch comes in with every point fixed
and a note. A reference to a 3D curve's node (format 52) is the 3D
sketch's point; a sweep's or pipe's path and rails along 3D curves are the
typed 3D path.

**Frame members** (`frames.rs`, SolidCraft's `eval_frame.rs` and
`frame.rs`). The lines: those named (`lines`, planar lines or straight 3D
curves), else every planar line that is not construction, a centre line
or linked, and every unlinked 3D curve that runs straight (within
0.001 mm), each with a length. The profile's axes are SolidCraft's: its y
up towards +Z as far as the line allows, x across (x × y along the line;
a vertical line's x is +X), turned by `angle` about the line and mirrored
across its y axis by `mirror`; the profile point on the line is `locate`
from the profile's own origin, else the `anchor` (the bounding box's
centre for `origin` and `center` of a built-in profile, its centroid,
a corner or an edge's middle).

- A `round_bar` or `round_tube` whose line runs through its centre: one
  `pipe` per line, `section` `circular`, `size` the diameter and
  `thickness` the wall, each the file's input with its parameter (shared
  by the feature's pipes), square at both ends of its line.
- Every other section (`bar`, `rect_tube`, `angle`, `channel` with or
  without tapered flanges, `i_beam`, a sketch's profiles, a round one off
  its centre): per line a hidden construction plane `along_path` at
  fraction 0 of the line, a sketch on it (`<feature> Section`, hidden)
  whose frame is the member's (the profile point at the line's start) and
  a `sweep` (`orientation` `perpendicular`, a new body) of its material
  along the line. A built-in profile is drawn fixed at its dimensions now
  (SolidCraft's defaults for radii it leaves out), with a note; a sketch's
  profiles are a copy of that sketch with its relations and dimensions
  (their parameters the sketch's), mirrored where the member is, all of
  them the material as nested loops alternate (an outline, a hole, an
  island). A turn given by an expression of parameters is fixed at its
  value, with a note.

Each member follows its line: the plane, the section and the sweep run
along the line's current geometry (a 3D sketch's dimension changed moves
them; after a change of the line's direction the section keeps its turn
from the plane's own x axis). Members are features `<name>`, `<name>
(2)`, …; their bodies are named as the file names them: `names` by line,
else `body_name` or the profile's description (`Rect Tube 40x40x3`, a
standard size's name, the profile sketch's name), `(2)`, `(3)`, … where
taken. A member whose line or section does not build is left out with a
note, the others stay; end caps (`frame_end_cap`, mitcad#2243) are `end_cap`
features on the members' end faces ([formats 51 to 57](#formats-51-to-57-solidcraft-041-to-0430-mitcad1994)), and
Rotate Member turns are not in the formats this import reads.

A reported design (mitcad#2175, GitHub #526's reduced pipe network): a
format-63 file of three sketches of nothing but 3D lines whose ends stop
short of each other (`wires_joined` without relations) and three round
tube members that name their inputs' parameters (`param_names`) and their
bodies by line. It comes in whole: three 3D sketches with every point
fixed where the file has it, one `pipe` per line with each member's
diameter and wall as the parameters the file names, every feature
parametric and every body valid. The reporter's earlier release read it
before formats 58 to 63 (mitcad#2153) and frame members (mitcad#2157)
were read, hence its newer-design warning, partial sketches and
placeholders. Its test is the ctest `cli.solidcraft_pipe_network_reported`
(the file under `MITCAD_MITCAD_REPORTED`, skipped without it); the same
shape written by hand is
`frames_tests::a_pipe_network_of_format_63_comes_in_whole`.

References (`refs.rs`, `names.rs`): SolidCraft resolves a pick by its
persistent name first, by the point only when the name finds nothing; the
points stay where the face was when it was picked, so a design saved after
a parameter change keeps picks off their faces. The import translates the
names it can into the faces they may mean and takes the one nearest the
pick, else the face or edge at the pick (within 0.05 mm, the picks of
curved faces lying on their triangles). The faces and edges found are
then MitCad's topological names, which follow later edits.

Tests: see [reference/import-export.md](../../model-api/src/reference/import-export.md#solidcraft-import).
The test designs (`core/solidcraft/tests/designs`) are written by hand;
their expected values are worked out from SolidCraft's definitions
(`core/solidcraft/tests/designs/README.md`). SolidCraft itself is not built
or run for them.

## Line angles and profiles by curves (mitcad#4447)

**A line's angle from the x axis** (`line_angle`, the signed angle of the
line's direction from the sketch's +X). A level or upright line of a
fixed value stays a horizontal or vertical relation. Any other is an
angle dimension between the line (from its start to its end) and the
sketch's own x axis, which the import adds as MitCad's sketches have it
(mitcad#500: a fixed construction line from a fixed point at the origin
along x, its far end fixed, both marked as the x axis; the file's origin
point when it is fixed, else one made; one per sketch). The dimension
measures the sector between the two rays, the size of the signed angle:
a parameter of -45 deg is `abs(d11)`, 45 deg; a driven one is a driven
dimension. A line whose angle is a formula and lies along the axis now
has no sector and is left out with its reason.

**A profile picked by its curves** (`{"type": "curves", "loops": …}`)
whose loop no longer bounds one profile exactly (`curve_loops.rs`): other
curves cut the region it was picked as (a line across a rectangle), or a
curve of it is gone. SolidCraft then picks by its `fallback_loop`
(`crates/doc/src/profile_refs.rs`), and so does the import:

1. Every curve of the loop is still drawn and they close a loop on their
   own: every profile of the sketch inside that loop that one of its
   curves bounds, whose union is the region that was picked; an island
   inside stays a hole.
2. Otherwise the profile whose outer loop shares the most of the loop's
   curves, at least half of them; a tie goes to the one with the fewest
   curves the loop does not have, and a tie left after that is not
   guessed: the feature fails, as before.

A loop of lines, arcs and circles may name a curve more than once (the
pieces a circle was cut into): the repeats are one curve. A loop with an
offset's curves of lines, arcs and circles takes step 1 only; one with
the curve of an offset of a spline, an ellipse or a conic, or another
loop that names a curve twice, keeps its exact meaning. Picks by index,
by points, by whole boundaries and every profile are unchanged.

The reported design (GitHub mitcad/Mitcad#1531, SolidCraft's fixture
`cradle-trough-fill-union.sc`, format 35) fills a cradle's trough with an
extrude picked by a rectangle's four lines that two upright lines cross:
step 1 takes the three pieces between them. Its sketch's seven line
angles at 45 and 135 degrees come in as angles from the x axis. With
mitcad#4414's order of profiles by index it is one body of SolidCraft's
310877.49 mm3, every extrude parametric: the ctest
`cli.solidcraft_cradle_trough_reported` (the file under
`MITCAD_MITCAD_REPORTED`, skipped without it). Tests:
`tests::a_curve_loop_cut_by_other_curves_picks_the_pieces_inside_it` and
`tests::a_line_angle_is_an_angle_from_the_x_axis`.

## Picks on other components and whole-face profiles (mitcad#4893)

A reported design (cloud report #1859, format 89) builds a component's
first construction planes and sketches, and sketches of the root, on
faces of another component's bodies; its extrudes on face sketches pick
their profiles as the whole face. Both failed: the planes and sketches
with "no face at …: no body", the extrudes with "unknown variant
`linked_faces`". Read from SolidCraft's sources at upstream commit
71c04c695ea5 (14.12.2026):

- **Picks on other components' bodies.** SolidCraft builds a
  component's construction geometry and sketch planes on the model as
  that component sees it: every other component's bodies moved into its
  frame through both placements, and in the root every placement of
  every component (`construction_state`, `state_in_frame` in
  `crates/doc/src/eval.rs`); a pick that names no body takes the nearest
  face of any of those bodies (`face_at` there). The import looks for a
  pick that names no body on the feature's own component's bodies first,
  as before; when none of them has a face, edge or vertex within reach
  (0.05 mm), on the bodies of the other components where each of their
  occurrences places them, the pick taken from the feature's component's
  coordinates into theirs (`refs.rs`). A pick that names a body, or that
  lies on the own component's bodies, resolves as before. The feature
  then links the body ([Geometry of other
  components](../../model-api/src/reference/sketch-projections.md#geometry-of-other-components),
  mitcad#100): a construction plane, axis or point by its `links`, an
  extrusion or revolution by its `object_links`, a sketch on such a face
  by its `plane_link`, each `{"source": <the occurrence path>}` with the
  own component seen at its first path. So it follows edits of the body
  and moves of either occurrence. The Import Report notes on the feature
  that a face, edge or vertex it picks is on a body of another component.
  Other features that pick another component's body (a fillet, a shell)
  are refused by MitCad as before: a feature changes its own component's
  bodies only.
- **Whole-face profiles.** The table row below; the selection is found
  in `curve_loops.rs` (`linked_faces`).

| Change (format) | SolidCraft | MitCad |
|---|---|---|
| `face-extrude-whole-face` (76) | a face extrude's profiles saved as `{"type": "linked_faces", "links": [<link ids>]}`: the face projections of its sketch, every profile inside the faces their outlines bound found again on each evaluation (`linked_face_indices`, `linked_face_regions` in `crates/doc/src/profile_refs.rs`) | every profile of the sketch inside those faces: a projection's curves alone make regions, those inside no other of them are the face with its holes, and a profile whose inside point lies in one of the faces is taken (a curve drawn across the face takes all its pieces). A link that is not a face projection of the sketch, or a face whose outline did not come in or makes no profile, fails the feature with the reason. Every feature that takes a profile selection reads it (extrude, revolve, sheet and surface features) |

Tests (mock kernel):
`tests::picks_on_another_components_body_link_it_and_follow_its_edits`
(a construction plane and a sketch of a second component and of the
root on a first component's face, placed apart, follow a change of the
body's height), `tests::a_pick_on_the_own_components_body_stays_there`,
`tests::a_linked_faces_selection_takes_every_profile_inside_the_face`.
The reported design itself was not attached when this was written; its
narrow test is a follow-up.

## Named picks on other components' faces (mitcad#5088)

A reported design (GitHub mitcad/Mitcad#1686, format 91, saved by a
SolidCraft newer than this import reads) is built of four components
that stand on each other's faces: a board, a button whose first plane
lies on the board's post, a cover plate on a plane over the button, and
a second plate on a root plane over the button, coincident with the
cover plate. 0.89.0, which did not have mitcad#4893, failed 27 of its 35
features: its first planes found no body, its whole-face profile was not
read, and the rest followed. With mitcad#4893 those picks are found on
the other components' bodies.

One pick was still taken from the wrong body: the second plate's extrude
runs up to the cover plate's start face (its name, `F21:start`, is the
cover plate's extrude's) and keeps that body apart, joining its own. The
second plate's own start face lies at the same place, and a pick that
names no body is looked for on the own component's bodies first, so the
import took the own face: the extrude kept its own plate apart, joined
nothing and became a body of its own. SolidCraft looks a pick up by its
name first, and a name holds the feature that made the face, which makes
faces only in its own component. So a face pick whose name the import
translates and which no body of the own component has is now looked for
by that name on the other components' bodies, where their occurrences
place them, before the point decides (`names.rs`, `face_named`;
`refs.rs`, `named_face_elsewhere`): of the faces of that name the one
nearest the pick, kept as a pick on another component's body and linked
as mitcad#4893 links one. A pick on a face the own component's bodies
have by its name, a pick that names a body, and a pick without a name
(or with one the import does not translate) resolve as before. Format
91's `anchor` beside a face pick (the body, its component and its
occurrence path as SolidCraft saved them) is read and not used: the
name and the point find the same face.

Tests:
`tests::a_named_pick_on_another_components_face_is_not_taken_by_an_own_face_there`
(mock kernel: two components' coincident plates, planes of the second
and of the root picked on either plate's top by name, and one by the
point alone) and the reported design itself, the ctest
`cli.solidcraft_stacked_components_reported` (the file under
`MITCAD_MITCAD_REPORTED`, skipped without it): its four bodies valid,
none of its 35 features failed or unmapped, the picks on other
components' faces linked, every timeline feature computing.

The design's first run on dev showed two more causes, each failing a
chain of features:

- Two dimensions are written with their decimal comma first (`,8`,
  `,2m`); SolidCraft solved them as 0.8 mm and 200 mm (the values the
  file keeps beside them). The expression reader took a comma only after
  a digit, so the parameters had no value and the sketch that uses one
  failed, then the extrude of it, the sketch on that extrude's face, its
  cut, the chamfer and the cut on its edges and faces, and the mirrors of
  those. A comma outside parentheses, followed by a digit and not right
  after a number, a name or `)`, now starts a number as a point does
  (`mitcad_solidcraft::expr`); inside a function's parentheses it still
  separates arguments.
- The second plate's sketch is on a construction plane of the root.
  MitCad's sketch uses another component's plane only through a
  `plane_link` (as a construction plane, axis or point uses another
  component's datum through `datum_links`), so the model refused it, and
  the second plate's first body, its extrude up to the cover plate (with
  no body of its own to join) and the mirror of its last extrude
  followed. A construction plane, axis or point the import takes from
  another component (a plane reference by feature, an axis or point by
  name) is now kept for the feature being mapped (`refs.rs`,
  `datum_elsewhere`) and linked when the feature is added
  (`with_datum_links`): a sketch's `plane_link`, a construction
  feature's `datum_links`, each naming the first path to the datum's
  component (none for the root). The Import Report notes it: "a
  construction plane, axis or point it uses is in another component,
  linked there so it follows that datum and its component's placement".
  Other features that use another component's datum are left as before;
  the model says which one they cannot use.

Tests: `expr::tests::a_number_may_start_with_its_decimal_comma`,
`tests::a_components_sketch_on_a_root_plane_links_the_plane` (a
component placed 3 mm lower: its sketch on the root's plane at z 5 is at
z 8 in the component, its plane 1 mm above it at z 9), and the reported
design's ctest, which also checks the sketch's note and that the second
plate's extrude joins its own plate.

## Features on other components' bodies and captured positions (mitcad#5520)

A reported design (cloud report #2132, format 91) is a turning mount: a
round base, a mount of two side boards that turns on it by a revolute
joint, a handle cut and rounded in a component of its own and then joined
into the mount's body by a Combine of the root, and a tube that turns
between the boards by a second revolute joint, with thirteen captured
positions. 0.91.0 brought five bodies in and failed the handle's cut, its
three fillets, the tube's cut, the Combine, two cuts of the mount and the
first joint, and left the captured positions as placeholders. Read from
SolidCraft's sources at upstream commit fda3f6c04b4c (18.12.2026): the
change files of `crates/doc/src/format/` up to v91 (v69
`capture-position-timeline`, v91 `cut-part-scope`), `CaptureStepper` and
`apply_traced_with` in `crates/doc/src/eval.rs`,
`compute_capture_position_step` in `crates/doc/src/assembly.rs`, `motion`,
`flip_of` and `Snap` in `crates/doc/src/joints.rs`.

- **A join To Object that keeps the body it runs to apart.** A part of
  the mount runs up to a face of a mirrored part of the same body and
  names that body as its target, with `to_body_apart` (format 49). SolidCraft keeps
  that body out of what the join reaches besides its targets; a target
  still takes the tool (`boolean_targets`, and the `to_body` of its
  extrude). The import took the field as designs saved before format 40
  have it (their upgrade step sets it): the body kept apart even as a
  target, so the part became a body of its own (mitcad#1603). It took the
  name the handle's body has in the file, and every later feature named
  the bodies one off: the handle's cut and fillets and the tube's cut
  found another component's body, the mount's cuts found nothing to cut
  where the part was. That reading now holds for designs saved before
  format 40 only; one saved with the field joins its targets.
- **Features on other components' bodies** (`hosts.rs`). SolidCraft lets
  a feature change any body: its tool, drawn in the feature's component,
  is moved into the target's frame where the design shows both
  (`tool_frame`). A MitCad feature changes only its own component's
  bodies, so the import builds such a feature in its targets' component at
  the same place of the timeline: an extrusion, revolution, loft or sweep
  whose named targets are bodies of another component with its profiles
  kept in its sketch's component through a profile `link`
  ([Sketch profiles of another
  component](../../model-api/src/reference/sketch-projections.md#sketch-profiles-of-another-component)),
  its picks linked where their bodies are; targets in several components
  make one feature per component, the first named as the file names it,
  the others `<name> (2)`, `<name> (3)`. A Combine is built in its
  target's component, and a tool of another component is linked there
  (`tool_links`) and taken away as the file takes it. The Import Report
  notes on the feature: "built in component …, not in component … as the
  file has it: the bodies it changes are there, and a MitCad feature
  changes only its own component's bodies; its sketch stays in component
  …, its profiles linked from there". Features whose targets are their own
  component's bodies map as before.
- **Captured positions** (`captures.rs`). The table below. SolidCraft
  builds its timeline from the placements before the first captured
  position and applies each at its place, the joints placing the
  occurrences they hold from the grounded ones out. A joint makes
  `T_B · F_b = T_A · F_a · M(q) · Flip`: a revolute's change from `q` to
  `q'` turns the side that moves about A's frame's z axis, A's side by
  `q − q'` and B's by `q' − q`; a slider's moves it along that axis. The
  import does the same: the occurrences start where the file builds its
  first feature (each joint set back to its `base_values`, an occurrence
  only the captured positions move at its `base_transform`), the features
  before a captured position are mapped with the occurrences there (picks
  on other components' bodies, sketches and planes on them, a Combine's
  tools), and the joints come in after the timeline as before, holding
  where the last captured position leaves the occurrences, where the file
  saved them. In the reported design the mount stands unturned while the
  handle is cut and joined into it, as it stood when those were made.
- **The first joint.** Its origin on the mount is a circle's centre: the
  file's pick is the centre itself, off the round face the snap names, so
  the face at the pick was the end face, which is not round, and the
  joint failed with no placeholder. A joint origin's face or edge is now
  found by the name the snap saves (`face`, `edge`) first, as SolidCraft
  finds it, then by the pick (`assembly.rs`).

| Change (format) | SolidCraft | MitCad |
|---|---|---|
| `capture-position-timeline` (69) | `capture_position` features: `moves` (an `occurrence`, its `space`, a `translate` of three expressions, a turn by `rotation`, or `angle` about `rotate_axis` through `origin`; each composed onto where the occurrence stands, a world move into its parent's coordinates) and `joints` (a joint's `values`, within its limits); an occurrence's `base_transform` and a joint's `base_values` where they stood before | a `capture_position` of the occurrences it names or moves (of its component, the grounded ones left out) at the placements it leaves them in, in their parents' coordinates; one translation of one occurrence no joint places, along its parent's axes, a `move_occurrence` whose `translate_xyz` distances are the file's expressions with their parameters. A move of an occurrence the joints place is taken back by them, as in the file, with a note; a joint the file does not have is named and left out, and a captured position that then places nothing is a placeholder with the reason. A design whose captured joint values need an axis given only on the parts' geometry (the replay reads it from a side whose origin is a frame or a point with its z), a kind other than revolute, slider and cylindrical, a joint no grounded part holds, a loop of joints or a moved occurrence inside another component is built with every occurrence where the file saved it, as before; its captured positions are placeholders with the reason and the report says so |
| `join-to-body-apart` (49) | a Join To Object's `to_body_apart`: the body it runs to is not joined besides the targets; designs before format 40 get it as they are read | designs before format 40: as before (mitcad#1603); later ones: the targets, that body among them when it is one |
| `face-pick-body` (91), `cut-part-scope` (91) | a face reference's `body`; a cut's `*component:<id>` participants | read as before: the name and the point find the face; a cut that names no body reaches its own component's bodies |

What was left of the reported design's failures and why:

- The mount's second cut is sketched on the part's side face: with the
  part a body of its own it found nothing of the mount's body to cut. It
  follows from the join above.
- The side boards are sketched on a plane through a point, its base the
  YZ plane. SolidCraft's plane through a point keeps its base's axes,
  moved along the base's normal through the point (`plane_through_point`,
  `crates/kernel/src/datum.rs`); the import gave a sketch on it MitCad's
  frame of the plane instead, whose axes on a YZ plane lie the other way,
  so the boards came in a quarter turn about the plane's normal, lying
  along y up to 618 mm instead of standing up to that height, and the
  notch at their top had nothing to cut. A plane through a point now
  carries its base's frame moved through the point (`planes.rs`,
  `PlaneRef::ThroughPoint`), and a sketch on it is drawn in those axes.
- The mount's first cut, a round notch at the top of the side boards,
  and the part between the boards are sketched on the boards' faces. The
  file saved those sketches' planes 40 mm from where the faces are now
  (an edit of the boards' distance from the middle came later); SolidCraft
  finds an attached sketch's plane on its face again each time it
  evaluates (`resolve_face_anchor_noted`, `crates/doc/src/face_anchor.rs`)
  and keeps the saved plane only as a record. The import took the saved
  plane, so the notch was cut between the boards, where nothing is ("the
  extrusion does not cut into any participant body"), and the part
  between them started 40 mm from its board. A sketch attached to a face
  (with its `anchor`) now lies on the face where the face is now: its
  saved plane moved along the face's normal onto the face, its place in
  the plane and its axes as saved, with a note when it moved by more than
  the import's tolerance (0.01 mm). A saved plane at an angle to the face,
  and a face sketch without an anchor, stay as before
  (`planes.rs`, `on_face`).
- Left as it was then, done by mitcad#5634 ([Sketch links to faces,
  edges and vertices](#sketch-links-to-faces-edges-and-vertices-mitcad5634)):
  the part between the boards is drawn against curves the sketch projects
  from the board's face, which the import left fixed where the file saved
  them ("left out of the sketch: a link to geometry"). Those were saved
  before the same edit, so the part stood about 20 mm along the board from
  where SolidCraft puts it now, and the second cut, sketched on its side,
  with it.
- The handle's fillets name the handle's body by its name in the file,
  which was the mount's part then, and pick edges of the handle's cut,
  which failed with it.

Tests: `hosts_tests::a_cut_on_another_components_body_is_built_there_and_follows_its_sketch`
(a cut of one component on another component's box, built in the box's
component with its profile linked, the box cut where the sketch is, and
again after the sketch's plane moves 2 mm),
`hosts_tests::a_root_combine_of_a_components_bodies_is_built_in_that_component`
(a root Combine of a component's two bodies, and one whose tool is a body
of a third component, linked and taken away),
`hosts_tests::a_join_to_its_target_saved_with_the_body_apart_joins_it`
(format 63 joins, format 39 keeps it apart as mitcad#1603),
`hosts_tests::captured_positions_move_occurrences_and_set_joint_values`
(a move of a free occurrence with its parameter, a revolute joint's value,
the occurrences starting where the file builds its first feature and
ending where it saved them, a joint the file does not have),
`hosts_tests::a_sketch_attached_to_a_face_lies_on_the_face_where_it_is_now`
(a sketch saved 40 mm below the face it is attached to lies on the face,
its place and axes in the plane kept; one without an anchor keeps its
saved plane),
`hosts_tests::a_sketch_on_a_plane_through_a_point_keeps_the_base_planes_axes`
(a sketch on a YZ plane through a point drawn in the YZ plane's axes at
the point's distance), and the reported design's ctest `cli.solidcraft_turning_mount_reported` (the file
under `MITCAD_MITCAD_REPORTED`, skipped without it).

## Sketch links to faces, edges and vertices (mitcad#5634)

Read from SolidCraft's sources at upstream commit a72bc5dfed91
(18.12.2026): `Link`, `LinkKind` and `LinkSource` in
`crates/sketch/src/link.rs`, `refresh_links` and
`refresh_sketch_links_with` in `crates/doc/src/project.rs`. A sketch's
link keeps what it refers to (a face, an edge or a vertex of a body by the
body's name, a point on it, and the face's, edge's or vertex's persistent
name), how it brings the geometry in (`kind`: `project` along the
sketch's normal, `intersect` where the sketch's plane cuts it, `include`,
`text`), and the curves and points it made last. SolidCraft finds the
source again every time it evaluates the sketch, by its name first, then
by its point, and puts the link's curves where the source is now; the
saved curves are only what the last evaluation gave. A design saved after
an edit that moved the source may keep them where it was.

The import kept every link's curves fixed where the file saved them ("left
out of the sketch: a link to geometry (its curves are fixed where they
are)"). It now maps a link to a MitCad linked projection
([Projections stored in a
sketch](../../model-api/src/reference/sketch-geometry.md#projections-stored-in-a-sketch),
`sketch_links.rs`):

| SolidCraft link | MitCad |
|---|---|
| `project` of a `face`, an `edge` or a `vertex` | a projection of the face (its boundary edges), the edge or the vertex, the source found as a pick is: a face or an edge by its name (`face_name`, `edge_name`) on the named body, the one nearest the point among those the name means, else the one at the point; a vertex at the point |
| `intersect` of a `face` | the face's section by the sketch's plane (`section`) |
| a source on a body of another component | linked through the body's occurrence (`link`, [Geometry of other components](../../model-api/src/reference/sketch-projections.md#geometry-of-other-components)), each component at its first path; the point taken into the body's coordinates as the sketch's component sees the body, or as it is when the link saved the placement it reads (`placement`, whose point is the body's own) |
| the link's points and curves | the projection's entities with their ids, where the file saved them, `reference`; each follows the source's current curve of its kind most like it (`by_geometry`), and what is constrained to them follows, keeping its side |

Every other link keeps its curves fixed where the file has them, with the
note it had: a text, a link of 3D curves, `include`, a whole body, an
axis, a plane, another sketch's curve or point, a link that is `frozen` or
`lost`, a link with a curve other than a line, an arc or a circle, and a
link whose source the import does not find. A sketch that does not
evaluate with its links following their sources comes in with all of them
fixed, and its note says so with the reason.

A link whose saved curves no longer match its source's (a face that lost
or gained edges since the file saved them, such as the blends of a fillet
taken away later) cannot follow curve by curve: its arcs would tear from
the curves they share points with, and the evaluation would keep them
where the file has them. SolidCraft lays such a link's curves anew from
the source each time it evaluates the sketch, so the import does the
same right after the sketch comes in: Project Again
([`sketch.project_again`](../../model-api/src/reference/sketch-projections.md#project-again))
projects the source's curves as they are now and carries what the sketch
ties to the old curves and points over to the new ones (an old curve to
the new one of its kind that covers it, a curve's point to the new
curve's point in the same role). The ids the import keeps of the file's
points and curves follow the new ones. Relations that cannot be carried
over stay on the saved curves, which then stay as construction
references, and the sketch's note names them.

In the reported turning mount (cloud report #2132, mitcad#5520) the part
between the side boards is sketched on a board's inner face, against that
face's projected outline: its corner 15 mm from the end of the board's
bottom edge. The file kept the projected outline from before an edit of
the boards' distance from the middle, the bottom edge's end 157.03 mm from
the middle, where SolidCraft now finds it 177.35 mm from it. Following the
face, the part stands 162.35 mm to 142.35 mm from the middle, where the
file's own faces of it are saved, and the second cut, sketched on its
side, with it.

Tests: `sketch_links_tests::a_projected_face_that_a_later_edit_moves_is_followed`
(a box's top face projected, the curves saved where it was before the box
grew; they and a circle held 5 mm from them follow the face, and again
after the box's length changes; a link whose source is not found keeps its
curves and its note),
`sketch_links_tests::a_projected_face_of_another_component_is_followed_through_its_occurrence`
(the face of a body of another component, linked through its occurrence),
`sketch_links_tests::a_link_whose_saved_curves_no_longer_match_its_face_is_projected_again`
(the saved outline has a cut corner the face no longer has: projected
again, a point held 15 mm from the bottom edge's end stands 15 mm from
its end now), and the reported design's ctest `cli.solidcraft_turning_mount_reported`
(the part's projected bottom edge and corner, and the second cut's sketch
plane, within 0.01 mm of where SolidCraft puts them).
